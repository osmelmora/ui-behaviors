use std::borrow::Cow;
use std::fmt::Display;
use std::hash::Hash;
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, PhysicalInput, Tx, el};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::resize::{Boxes, Commit, Handle, Options, Reason};
use ui_behaviors::{Rect, Resize as Model};

use crate::js;
use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::placed::{origin, read_over_content, within_threshold};

/// Boxes' resize state for the app to store: the [`ui_behaviors::Resize`], and whether Shift is
/// held as the pressed handle last heard it. Rune hands every handler in a frame the modifiers
/// held at the frame's end, so a pointer move and a release of Shift in one frame would read as
/// a move without Shift. Only the focused element hears each change in order, as vercel reads
/// Shift from each pointer sample. So a pointer move reads the Shift its handle heard last, at a
/// press that left focus on it or at a change it heard since, while focus stays on it. Otherwise
/// it reads the modifiers held at the end of its frame: on a handle the kit's look sets
/// `keyboard_focus_only`, which a press doesn't focus, on a box dragged whole, and once focus
/// leaves the handle.
pub struct ResizeState<K> {
    model: Model<K>,
    shift: Option<bool>,
}

impl<K: Clone + Eq + Hash> ResizeState<K> {
    /// Wraps `model`, with no press.
    pub fn new(model: Model<K>) -> Self {
        ResizeState { model, shift: None }
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model<K> {
        &self.model
    }

    /// Keys and drops from now on use `options`, as [`ui_behaviors::Resize::set_options`]. A
    /// drag in progress keeps going.
    pub fn set_options(&mut self, options: Options) {
        self.model.set_options(options);
    }
}

/// One box, for the kit's renderer.
#[non_exhaustive]
pub struct ResizeBoxView<'a, K> {
    /// The box's key.
    pub key: &'a K,
    /// Its label, which names the box.
    pub label: Cow<'a, str>,
    /// Where the adapter draws it: the draft while a pointer drags one of its handles, else
    /// where the app holds it.
    pub rect: Rect,
    /// It can't be resized or moved, by key or by pointer.
    pub disabled: bool,
    /// The handle a pointer drags on it, as vercel's `dragging` and `data-resizing`.
    pub dragging: Option<Handle>,
}

/// One handle, for the kit's renderer.
#[non_exhaustive]
pub struct ResizeHandleView<'a, K> {
    /// The key of the box the handle is on.
    pub key: &'a K,
    /// The edge or corner it drags, or [`Handle::Move`] for the Move handle.
    pub handle: Handle,
    /// Its box can't be resized.
    pub disabled: bool,
    /// A pointer drags it.
    pub dragging: bool,
}

type BoxRender<S, K> = Rc<dyn for<'a> Fn(&S, &ResizeBoxView<'a, K>) -> El>;
type HandleRender<S, K> = Rc<dyn for<'a> Fn(&S, &ResizeHandleView<'a, K>) -> El>;
type HandleWords<S, K> = Rc<dyn Fn(&S, &K, Handle) -> String>;
type MessageWords<S, K> = Rc<dyn Fn(&S, &Commit<K>, &str) -> String>;
type Scale<S> = Rc<dyn Fn(&S) -> f64>;
type OnResize<S, K> = Rc<dyn Fn(&mut S, K, Rect, Reason, &mut Tx) -> bool>;

const DEFAULT_GRIP_POINTS: f32 = 12.0;

/// Boxes the user resizes by their edges and corners, and moves where the app asks, over the
/// boxes `B` in the app's root state `S`, with its [`ResizeState`] stored by the app.
/// The boxes hold the rects, and each change the user makes reaches [`Resize::on_resize`] as one
/// change. A cheap descriptor: build it where needed, in `view` and in a handler.
///
/// The area is a `group` named by the app, holding the boxes in their order. Each box is a
/// `group` named by its label, placed at its rect from the area's top left corner, left to right
/// whatever the layout direction, and drawn at the draft while a pointer drags it. Each box
/// holds its handles ([`Resize::handles`]), each a `button` named as in vercel's example,
/// "Resize top right", and a Tab stop with real focus, after the Move handle where the app asks
/// for one ([`Resize::move_handle`]). `ui-behaviors` owns their keys ([`ui_behaviors::resize`]).
/// An arrow moves the handle's edges by the step, and Shift with an arrow by the large step. On
/// the Move handle it moves the box whole. An edge handle takes only the arrows along its axis,
/// and also Home and End, which give the box its least and greatest size, and Page Up and Page
/// Down, which move the edge by the large step. End on an enabled box with no greatest size and
/// no bounds, and every other key, reach the app. A disabled box and its handles read as disabled.
/// Its handles stay Tab stops, and their keys change nothing, as vercel's `keydown` takes its
/// arrows. While no drag is open, a press on a disabled box or its handles, a touch pan from
/// them and Escape go on to the app and the page.
///
/// A handle is a `button` as in vercel's example. No WAI-ARIA pattern covers resizing a box. The
/// APG's window splitter is a `separator` with one value, and a corner changes two. The button
/// has no press of its own, so an assistive Click does nothing, as a click on vercel's button
/// does nothing.
///
/// A press on a handle focuses it, without the ring, as a browser's press focuses a button. Once
/// the pointer travels 3 points the press drags the handle, and the box is drawn at the box the
/// handle makes from the pointer's travel over the area divided by [`Resize::scale`], within the
/// box's limits. So content that scrolls under a still pointer leaves the handle under it.
/// Shift held during the drag keeps the ratio the box had at the press, unless it has an aspect
/// of its own. A handle the press focuses reads Shift at the press and hears each change after
/// it while it holds focus, so the last move keeps the Shift it had even when Shift goes up in
/// the frame of the release. A handle without focus, such as one the kit's look sets
/// `keyboard_focus_only`, reads Shift as held at the end of each move's frame. A release
/// commits the box the last move drew, rounded to the step's grid. Escape, a window blur,
/// a modal opening or the handle leaving the view cancel the drag and put the box back, as Rune
/// ends it with a cancelled release. With [`Resize::movable`], a press on the box itself drags it
/// whole the same way, with vercel's `move` handle. That press takes focus away, as a browser's
/// press on an element that takes no focus does, unless it lands on the Move handle, which it
/// focuses as it does any handle. A press on any box or handle while a drag is still open
/// cancels that drag first, as in vercel. A box that turns disabled during its drag
/// keeps it to the release, and reads as disabled from then on. Touch drags at once. A drag scrolls
/// a scroll area around the boxes' area, or that area itself, once the app [turns that
/// on](crate#scrolling-while-dragging).
///
/// A drag's press costs O(n) in the boxes, each later pointer move O(1), and the release O(n),
/// before the next view draws the boxes. A view costs O(n) in the boxes times their handles.
///
/// What a reader hears after a change the app takes is said assertively: "Frame resized to 176
/// by 116." or "Frame moved to 72, 40.", vercel's words, which [`Resize::message`] replaces. A
/// refused change and a cancelled drag say nothing, as in vercel.
///
/// Each box's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate, and each handle's is the box's followed by `/` and vercel's compass
/// name for the handle: `nw`, `n`, `ne`, `e`, `se`, `s`, `sw` or `w`, and `move` for the Move
/// handle. Keys must display uniquely.
/// After the boxes the area holds an empty, inert element keyed `scope/origin`, out of the
/// accessibility tree, which a drag reads the area's place from.
///
/// The box takes `role`, `label`, `aria_disabled`, its absolute place and size and
/// `unmirrored`, and its handles as children after the kit's. A movable box with no Move handle
/// also takes the move cursor, `on_drag` and, enabled, touch drags at once. A handle takes
/// `role`, `label`, `focusable`, `on_key`, `on_physical_input`, `on_drag`, `aria_disabled`, its
/// absolute place and size, `unmirrored` and its cursor, and an enabled one touch drags at once.
/// A disabled box and its handles take no `on_drag`. The kit's look sets none of those. The area
/// takes no keys, so an `on_key` the app chains onto it hears each key a handle leaves.
///
/// Where this differs from vercel:
///
/// - The draft places and sizes the box with its absolute place and size. Vercel writes
///   `--resize-x`, `--resize-y`, `--resize-width` and `--resize-height`. The kit sees
///   [`ResizeBoxView::dragging`], vercel's `data-resizing`, and [`ResizeBoxView::rect`].
/// - The adapter places and sizes each handle, centered on the corner or on the middle of the
///   edge it drags, as [`Resize::grip`] says. Vercel leaves that to the app's CSS. The cursors
///   are Rune's `ResizeNs`, `ResizeEw`, `ResizeNesw`, `ResizeNwse` and `Move`, vercel's
///   `resizeCursors`.
/// - The box itself takes no keys, as in vercel's examples, which wire `keydown` to the handles
///   only.
/// - A window blur, a modal opening and the handle leaving the view cancel a drag, as Rune ends
///   it. Vercel's resize keeps a drag through a window blur. Escape also cancels a press still
///   within the threshold, which vercel's ignores until the drag starts.
/// - A touch on a box cancels a mouse drag still open, as Rune hands the pointer to the touch.
///   Vercel's mouse drag goes on to its release.
/// - The travel counts how far the area moved under the pointer, as in the
///   [`Move`](crate::Move) adapter.
/// - On a handle without focus, Shift pressed or released after a move in the move's frame counts
///   for that move, as Rune tells only the focused element of each change. Vercel reads Shift
///   from each pointer sample.
/// - [`Resize::move_handle`] is a `button` named "Move" that fills the box. Vercel's resize
///   examples move a box by pointer only. Its image cropper makes the crop itself the focusable
///   part whose arrows move it, named "Crop".
pub struct Resize<S, B: Boxes + ?Sized> {
    wiring: Wiring<S, B>,
    item: BoxRender<S, B::Key>,
    handle: HandleRender<S, B::Key>,
    handle_label: HandleWords<S, B::Key>,
    handles: &'static [Handle],
    grip: f32,
    movable: bool,
    move_handle: bool,
}

struct Wiring<S, B: Boxes + ?Sized> {
    keys: Keys,
    lens: Lens<S, B, ResizeState<B::Key>>,
    on_resize: Option<OnResize<S, B::Key>>,
    message: MessageWords<S, B::Key>,
    scale: Option<Scale<S>>,
}

impl<S, B: Boxes + ?Sized> Clone for Wiring<S, B> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            on_resize: self.on_resize.clone(),
            message: self.message.clone(),
            scale: self.scale.clone(),
        }
    }
}

impl<S: 'static, B> Resize<S, B>
where
    B: Boxes + ?Sized + 'static,
    B::Key: Display + 'static,
{
    /// `scope` keys the area and prefixes its boxes' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, B, ResizeState<B::Key>>) -> Self {
        Resize {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                on_resize: None,
                message: Rc::new(|_, commit, label| words(commit, label)),
                scale: None,
            },
            item: Rc::new(|_, _| el()),
            handle: Rc::new(|_, _| el()),
            handle_label: Rc::new(|_, _, handle| named(handle)),
            handles: &Handle::EDGES_AND_CORNERS,
            grip: DEFAULT_GRIP_POINTS,
            movable: false,
            move_handle: false,
        }
    }

    /// The kit's look for one box, which the adapter places and sizes. It paints
    /// [`ResizeBoxView::dragging`] and [`ResizeBoxView::disabled`]. Default: an empty element.
    pub fn item(
        mut self,
        render: impl for<'a> Fn(&S, &ResizeBoxView<'a, B::Key>) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// The kit's look for one handle, which the adapter places and sizes. Default: an empty
    /// element.
    pub fn handle(
        mut self,
        render: impl for<'a> Fn(&S, &ResizeHandleView<'a, B::Key>) -> El + 'static,
    ) -> Self {
        self.handle = Rc::new(render);
        self
    }

    /// The handles on every box, in Tab order, such as only [`Handle::SouthEast`] for a window.
    /// [`Handle::Move`] in the list is left out: the box itself is that handle
    /// ([`Resize::movable`]), or [`Resize::move_handle`] puts it first. Default:
    /// [`Handle::EDGES_AND_CORNERS`].
    pub fn handles(mut self, handles: &'static [Handle]) -> Self {
        self.handles = handles;
        self
    }

    /// How thick each handle is, in points: a square on a corner, and a strip along an edge
    /// between the corners' squares. Along a side shorter than twice the grip, the edge's handle
    /// is a square on the side's middle instead, so no handle shrinks away on a small box. Where
    /// handles overlap, the later one in [`Resize::handles`] takes the press. Default: 12.
    pub fn grip(mut self, points: f32) -> Self {
        self.grip = points;
        self
    }

    /// A press on a box drags it whole, with vercel's `move` handle, as in vercel's examples.
    /// Default: off.
    pub fn movable(mut self) -> Self {
        self.movable = true;
        self
    }

    /// Puts a Move handle first in each box: a `button` and a Tab stop that fills the box under
    /// its other handles, whose arrows move the box by the step, or by the large step with Shift,
    /// and whose drag moves it whole. So a keyboard user can move a box. It turns on
    /// [`Resize::movable`], and the handle takes the box's press, so content the kit draws in the
    /// box takes none. [`Resize::handle`] draws it, where [`ResizeHandleView::handle`] is
    /// [`Handle::Move`], and [`Resize::handle_label`] names it, "Move" by default. The keys it
    /// leaves, such as Home or `+`, reach the app. Default: off.
    pub fn move_handle(mut self) -> Self {
        self.movable = true;
        self.move_handle = true;
        self
    }

    /// The name a reader hears for `handle` on box `key`. Default: vercel's example, "Resize "
    /// followed by "top left", "top", "top right", "right", "bottom right", "bottom", "bottom
    /// left" or "left", and "Move" for the Move handle.
    pub fn handle_label(mut self, words: impl Fn(&S, &B::Key, Handle) -> String + 'static) -> Self {
        self.handle_label = Rc::new(words);
        self
    }

    /// How many window points one unit of a box takes, like a canvas's zoom. A drag divides the
    /// pointer's travel by it, so the edge keeps up with the pointer on an area the app draws
    /// scaled. [`Resize::view`] reads it, so it is the one the area is drawn at. Default: 1.
    ///
    /// On the plane of a [`Viewport`](crate::Viewport), pass its zoom:
    /// `.scale(|s| s.view.zoom())`. A wheel that pans the canvas during a drag leaves the edge
    /// behind until the pointer's next move. A zoom leaves it under the pointer, where the area's
    /// top left corner is the point the app scales about, as at the plane's corner.
    pub fn scale(mut self, scale: impl Fn(&S) -> f64 + 'static) -> Self {
        self.wiring.scale = Some(Rc::new(scale));
        self
    }

    /// The words a reader hears for `commit`, with `label` the label of [`Commit::key`].
    /// Default: vercel's English, as [`Resize`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Commit<B::Key>, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with a box's key and new rect when a drop or a key changes it, and why. The app
    /// sets it and returns `true`, or keeps the box and returns `false`, which a reader hears
    /// nothing for. Without it, nothing changes.
    pub fn on_resize(
        mut self,
        on_resize: impl Fn(&mut S, B::Key, Rect, Reason, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.on_resize = Some(Rc::new(on_resize));
        self
    }

    /// The area named `name`, holding the boxes at their rects. The app sizes the area, and
    /// draws it scaled where it passes [`Resize::scale`]. `cx` pins `S` to the view's root state.
    /// O(n) in the boxes times their handles.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str) -> El {
        let (boxes, state) = (self.wiring.lens.read)(s);
        let draft = state.model.draft();
        let pressed = state.model.pressed();
        let items: Vec<El> = (0..boxes.len())
            .map(|i| {
                let key = boxes.key(i);
                let dragged = draft.filter(|d| d.key == key);
                let view = ResizeBoxView {
                    rect: dragged.map_or_else(|| boxes.rect(i), |d| d.rect),
                    dragging: dragged.map(|d| d.handle),
                    key: &key,
                    label: boxes.label(i),
                    disabled: boxes.disabled(i),
                };
                let held = pressed.filter(|p| *p.0 == key).map(|p| p.1);
                self.box_element(s, &view, held)
            })
            .collect();
        el().key(self.wiring.keys.owner())
            .role("group")
            .label(name)
            .children(items)
            .child(origin(self.wiring.keys))
    }

    /// `held` is the handle an open drag pressed on this box. Rune cancels the drag of an element
    /// that turns disabled, or whose parent does, so neither reads as disabled until the release.
    fn box_element(&self, s: &S, view: &ResizeBoxView<'_, B::Key>, held: Option<Handle>) -> El {
        let at = view.rect;
        let moves = self.move_handle.then_some(Handle::Move);
        let handles = (moves.into_iter())
            .chain(self.handles.iter().copied().filter(|&h| h != Handle::Move))
            .map(|handle| self.handle_element(s, view, handle, held == Some(handle)));
        let mut item = (self.item)(s, view)
            .key(self.wiring.keys.row(view.key))
            .role("group")
            .label(view.label.to_string())
            .absolute(at.x as f32, at.y as f32)
            .size(at.w as f32, at.h as f32)
            .unmirrored()
            .children(handles);
        if view.disabled && held.is_none() {
            item = item.aria_disabled(true);
        }
        if !self.movable || self.move_handle {
            return item;
        }
        item = item.cursor(Cursor::Move);
        if view.disabled && held != Some(Handle::Move) {
            return item;
        }
        self.draggable(s, item, view.key, Handle::Move)
    }

    fn handle_element(
        &self,
        s: &S,
        on: &ResizeBoxView<'_, B::Key>,
        handle: Handle,
        held: bool,
    ) -> El {
        let view = ResizeHandleView {
            key: on.key,
            handle,
            disabled: on.disabled,
            dragging: on.dragging == Some(handle),
        };
        let at = grip_rect(handle, on.rect, self.grip);
        let (on_key, key) = (self.wiring.clone(), on.key.clone());
        let (hears, heard_on) = (self.wiring.clone(), on.key.clone());
        let grip = (self.handle)(s, &view)
            .key(handle_key(self.wiring.keys, on.key, handle))
            .role("button")
            .label((self.handle_label)(s, on.key, handle))
            .focusable(true)
            .absolute(at.left, at.top)
            .size(at.width, at.height)
            .unmirrored()
            .cursor(cursor(handle))
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                on_key.key(s, &key, handle, ev, tx)
            })
            .on_physical_input(move |s: &mut S, input: &PhysicalInput, _: &mut Tx| {
                hears.hear(s, &heard_on, handle, input);
                false
            });
        if on.disabled && !held {
            return grip.aria_disabled(true);
        }
        self.draggable(s, grip, on.key, handle)
    }

    fn draggable(&self, s: &S, el: El, key: &B::Key, handle: Handle) -> El {
        let (on_drag, key) = (self.wiring.clone(), key.clone());
        let drawn_at = self.wiring.scale.as_ref().map_or(1.0, |scale| scale(s));
        el.touch_drags_at_once()
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                on_drag.drag(s, &key, handle, drawn_at, d, tx)
            })
    }
}

impl<S: 'static, B> Wiring<S, B>
where
    B: Boxes + ?Sized + 'static,
    B::Key: Display + 'static,
{
    fn key(&self, s: &mut S, on: &B::Key, handle: Handle, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let (boxes, state) = (self.lens.read)(s);
        let out = state.model.on_key(boxes, on, handle, &press);
        if let Some(commit) = out.commit {
            self.carry(s, commit, tx);
        }
        keys::show_ring(ev, tx);
        out.handled
    }

    fn pressed(&self, s: &S, on: &B::Key, handle: Handle) -> Option<DragId> {
        let (_, state) = (self.lens.read)(s);
        let model = &state.model;
        (model.pressed() == Some((on, handle))).then(|| model.drag_id())?
    }

    /// Whether `handle` on `on` holds focus as `tx` runs, so its `on_physical_input` hears each
    /// change of the modifiers until Rune hands it `FocusLost`. A box dragged whole without a
    /// Move handle hears none, as no element is keyed for it.
    fn holds_focus(&self, on: &B::Key, handle: Handle, tx: &Tx) -> bool {
        tx.focused() == Some(handle_key(self.keys, on, handle).as_str())
    }

    fn hear(&self, s: &mut S, on: &B::Key, handle: Handle, input: &PhysicalInput) {
        let (_, state) = (self.lens.split)(s);
        if state.model.pressed() != Some((on, handle)) {
            return;
        }
        state.shift = match input {
            PhysicalInput::Modifiers(mods) | PhysicalInput::Key { mods, .. } => Some(mods.shift),
            PhysicalInput::FocusLost => None,
        };
    }

    /// `scale` is the one the area was drawn at, as the place [`read_over_content`] reads is: a
    /// wheel may have zoomed since.
    fn drag(&self, s: &mut S, on: &B::Key, handle: Handle, scale: f64, d: &Drag, tx: &mut Tx) {
        tx.instant();
        match d.phase {
            Phase::Down => {
                let heard = self.holds_focus(on, handle, tx).then(|| tx.mods().shift);
                let (lens, on) = (self.lens, on.clone());
                read_over_content(tx, self.keys, d, move |s: &mut S, at| {
                    let (boxes, state) = (lens.split)(s);
                    let _ = state.model.press_scaled(boxes, &on, handle, at, scale);
                    state.shift = heard;
                });
            }
            Phase::Move => {
                let Some(id) = self.pressed(s, on, handle) else {
                    return;
                };
                let (_, state) = (self.lens.read)(s);
                if within_threshold(d) && state.model.draft().is_none() {
                    return;
                }
                let shift = state.shift.unwrap_or(tx.mods().shift);
                let lens = self.lens;
                read_over_content(tx, self.keys, d, move |s: &mut S, at| {
                    let (_, state) = (lens.split)(s);
                    state.model.drag_to(id, at, scale, shift);
                });
            }
            Phase::Up => {
                let Some(id) = self.pressed(s, on, handle) else {
                    return;
                };
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let (boxes, state) = (self.lens.split)(s);
                if let Some(commit) = state.model.end(boxes, id, end) {
                    self.carry(s, commit, tx);
                }
            }
        }
    }

    fn carry(&self, s: &mut S, commit: Commit<B::Key>, tx: &mut Tx) {
        tx.instant();
        let took = match &self.on_resize {
            Some(on_resize) => on_resize(s, commit.key.clone(), commit.rect, commit.reason, tx),
            None => false,
        };
        if !took {
            return;
        }
        let (boxes, _) = (self.lens.read)(s);
        let label = match boxes.index_of(&commit.key) {
            Some(at) => boxes.label(at).into_owned(),
            None => commit.key.to_string(),
        };
        tx.announce((self.message)(s, &commit, &label), LiveRegion::Assertive);
    }
}

fn words<K>(commit: &Commit<K>, label: &str) -> String {
    let r = commit.rect;
    match commit.handle {
        Handle::Move => {
            let (x, y) = (js::number(r.x), js::number(r.y));
            format!("{label} moved to {x}, {y}.")
        }
        _ => {
            let (w, h) = (js::number(r.w), js::number(r.h));
            format!("{label} resized to {w} by {h}.")
        }
    }
}

struct GripRect {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

fn grip_rect(handle: Handle, rect: Rect, grip: f32) -> GripRect {
    let (w, h) = (rect.w as f32, rect.h as f32);
    let (along_x, along_y) = ((w - grip).max(grip), (h - grip).max(grip));
    let (middle_x, middle_y, width, height) = match handle {
        Handle::NorthWest => (0.0, 0.0, grip, grip),
        Handle::North => (w / 2.0, 0.0, along_x, grip),
        Handle::NorthEast => (w, 0.0, grip, grip),
        Handle::East => (w, h / 2.0, grip, along_y),
        Handle::SouthEast => (w, h, grip, grip),
        Handle::South => (w / 2.0, h, along_x, grip),
        Handle::SouthWest => (0.0, h, grip, grip),
        Handle::West => (0.0, h / 2.0, grip, along_y),
        Handle::Move => (w / 2.0, h / 2.0, w, h),
    };
    GripRect {
        left: middle_x - width / 2.0,
        top: middle_y - height / 2.0,
        width,
        height,
    }
}

fn handle_key(keys: Keys, on: &impl Display, handle: Handle) -> String {
    format!("{}/{}", keys.row(on), compass_name(handle))
}

fn compass_name(handle: Handle) -> &'static str {
    match handle {
        Handle::NorthWest => "nw",
        Handle::North => "n",
        Handle::NorthEast => "ne",
        Handle::East => "e",
        Handle::SouthEast => "se",
        Handle::South => "s",
        Handle::SouthWest => "sw",
        Handle::West => "w",
        Handle::Move => "move",
    }
}

fn named(handle: Handle) -> String {
    let place = match handle {
        Handle::NorthWest => "top left",
        Handle::North => "top",
        Handle::NorthEast => "top right",
        Handle::East => "right",
        Handle::SouthEast => "bottom right",
        Handle::South => "bottom",
        Handle::SouthWest => "bottom left",
        Handle::West => "left",
        Handle::Move => return "Move".to_owned(),
    };
    format!("Resize {place}")
}

fn cursor(handle: Handle) -> Cursor {
    match handle {
        Handle::North | Handle::South => Cursor::ResizeNs,
        Handle::East | Handle::West => Cursor::ResizeEw,
        Handle::NorthEast | Handle::SouthWest => Cursor::ResizeNesw,
        Handle::NorthWest | Handle::SouthEast => Cursor::ResizeNwse,
        Handle::Move => Cursor::Move,
    }
}
