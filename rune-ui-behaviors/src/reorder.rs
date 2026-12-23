use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, col, el, row, text};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::reorder::{Layout, Message, MessageKind, Outcome, Reason, columns_of};
use ui_behaviors::{
    Collection, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect, Reorder as Model,
};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;
use crate::placed::{Placed, Places, at_places, floating, origin, read_placed};

/// A reorderable list's state for the app to store. It holds the [`ui_behaviors::Reorder`] and
/// what the adapter keeps for a pointer drag.
pub struct ReorderState<K> {
    model: Model<K>,
    capture: Option<Capture<K>>,
    /// When focus left the item the keys held. The press that moved focus reaches its own handle
    /// next, at the same time, and starts no drag, as in vercel: the list moves under it.
    left_at: Option<f64>,
}

impl<K: Clone + Eq + Hash> ReorderState<K> {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model<K>) -> Self {
        ReorderState {
            model,
            capture: None,
            left_at: None,
        }
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model<K> {
        &self.model
    }
}

struct Capture<K> {
    id: DragId,
    key: K,
    press_rects: Option<Places<K>>,
    start_rect: Option<Rect>,
    travel: [f32; 2],
}

/// One item, for the kit's renderer.
#[non_exhaustive]
pub struct ReorderItemView<'a, K> {
    /// The item's key.
    pub key: &'a K,
    /// Its label, which names the item.
    pub label: Cow<'a, str>,
    /// Its place in the order shown now, from 0.
    pub position: usize,
    /// It can't be picked up. Other items move past it.
    pub disabled: bool,
    /// It is picked up, by itself or with its group.
    pub moving: bool,
    /// A pointer drags it. It stays where it would drop, and a copy follows the pointer.
    pub dragging: bool,
    /// This is the copy that follows the pointer, which takes no input and isn't read.
    pub preview: bool,
}

type ItemRender<S, K> = Rc<dyn for<'a> Fn(&S, &ReorderItemView<'a, K>, El) -> El>;
type HandleRender<S, K> = Rc<dyn for<'a> Fn(&S, &ReorderItemView<'a, K>) -> El>;
type HandleWords<S, K> = Rc<dyn for<'a> Fn(&S, &ReorderItemView<'a, K>) -> String>;
type MessageWords<S, K> = Rc<dyn Fn(&S, &Message<K>, &str) -> String>;
type Group<S, K> = Rc<dyn Fn(&S, &K) -> Vec<K>>;
type OnReorder<S, K> = Rc<dyn Fn(&mut S, Vec<K>, Reason, &mut Tx) -> bool>;

/// A list the user reorders, over the rows `C` in the app's root state `S`, its state a
/// [`ReorderState`] the app stores. The rows are the order. The adapter shows them in the order
/// [`ui_behaviors::Reorder::order`] gives, and a drop hands the new order to
/// [`Reorder::on_reorder`]. A cheap descriptor: build it where needed, in `view` and in a
/// handler.
///
/// The list is a `list` named by the app, and each item a `listitem` named by its label, with
/// its place and the list's size. Each item holds a handle, a `button` named "Reorder" and the
/// item's label unless the app says otherwise. Every handle is a Tab stop with real focus, and
/// `ui-behaviors` owns its keys ([`ui_behaviors::reorder`]). Space or Enter picks the item up,
/// the arrows along the list, Home and End move it, Space or Enter drops it, Escape puts it
/// back, and Tab puts it back and moves on. Every other key is swallowed while an item is up.
/// Focus stays on the moved item's handle, with its ring, and a scroll area that holds the item
/// scrolls just far enough to show it, also when Escape puts it back. A key with Alt, ⌘ or
/// Control moves nothing, and before a pickup it reaches the app.
///
/// Focus that reaches anything outside the picked-up item, as a press on a field or another
/// item's handle takes it, puts the item back and stays where it went. The press on that
/// handle drags nothing, and an assistive Click on it picks up its own item. A pointer's drag
/// goes on wherever focus goes.
///
/// A press on the handle, or anywhere on the item with [`Reorder::drag_whole_item`], drags the
/// item once the pointer travels 3 points. A press on a handle focuses it, without the ring,
/// as a browser's press focuses a button. A press on the item off its handle takes focus from
/// where it was, as a press on any content that takes no focus does. The item stays in the list
/// where it would drop, painting [`ReorderItemView::dragging`], and a copy of it follows the
/// pointer, raised, inert and out of the accessibility tree. A release drops the item. Escape, a
/// window blur, a modal opening or the item leaving the view cancel the drag, as Rune ends it with
/// a cancelled release. A press while a drag is still open cancels that drag first. Touch drags at
/// once. A drag scrolls a scroll area around the list, or the list itself, once the app [turns that
/// on](crate#scrolling-while-dragging).
///
/// What a reader hears at each step is said assertively: "Picked up Apple, position 2 of 4.",
/// "Apple, position 3 of 4.", "Dropped Apple at position 3 of 4." and "Moved Apple back to
/// position 2 of 4.", vercel's words, which [`Reorder::message`] replaces. A drop the app
/// refuses says the item moved back.
///
/// The app may change its rows while an item is up. The move follows each change the view
/// shows, as [`ui_behaviors::Reorder::rebase`] says, and an item the app removes ends its move
/// for good. While an item is up or pressed, the list holds an empty, inert element out of the
/// accessibility tree, keyed by every row's key as the view drew them, whose `on_mount` rebases
/// the move on those rows when they change. A change no view shows, such as one the app's own
/// `on_mount` callbacks make and undo in one frame, leaves the move as it is.
///
/// Each item's element key is `scope/row/` followed by its key's `Display` text, and its
/// handle's `scope/handle/` followed by it, as in every adapter in this crate. Keys must display
/// uniquely.
///
/// An assistive Click on a handle focuses it, with the ring, and does what Space does, so the
/// arrows then move the item it picked up. A disabled item's handle reads as disabled and stays a
/// Tab stop.
///
/// The handle takes `on_key`, `on_drag`, `on_press`, `aria_disabled`, `focus_return` and the
/// grab cursor. With [`Reorder::drag_whole_item`] the item takes `on_drag` and the cursor too.
/// The item takes `position_in_set`. The kit's looks set none of those. The item also adds to
/// `on_focus_within_change`, after a handler the kit's look gave it.
///
/// Where this differs from vercel:
///
/// - The keys are on a handle `button` in a `list`, the form vercel's docs give for items with
///   controls in them. Vercel's examples also make the whole item the one focus target, an
///   `option` in a `listbox` with roving focus, which this adapter doesn't build.
/// - The copy that follows the pointer is the kit's look built again, in an inert element of no
///   size at the list's top left corner, keyed `scope/origin`, so the list's clip clips it.
///   Vercel clones the element into the top layer. The copy is raised, so on the page it
///   stacks under every popup the window's [`Layer`](crate::Layer) mounts and over one the app
///   draws without it. In a popup it stacks over them all.
/// - Vercel's drag with a `preview` scrolls near a scroll area's edge unless the app opts out.
///   Here the app turns that on.
/// - A key that moves the item scrolls it into view, and so does Escape. Vercel's code scrolls
///   for a drag only.
/// - Vercel's default drag moves the item itself with the pointer (`--drag-x`). The adapter
///   always floats a copy, as vercel's `preview` option does.
/// - A press on blank space takes focus from the handle and leaves the item up, as in vercel.
///   Vercel then puts it back once focus reaches any control. Rune tells an element where focus
///   went only as focus leaves it or enters it, so here the item waits for focus to reach
///   another item of the list.
/// - An item that focus left glides back with Rune's layout motion, where Escape and Tab put it
///   back at once, as vercel does each time. Rune lets no focus handler ask for that.
/// - A release away from the last move reaches the drag as a move to that point, then the
///   release: Rune marks neither apart from a move the user made. So the release drops where
///   that point lands, and a press released past the threshold with no move before it drags.
///   A browser fires a `pointermove` before such a `pointerup` too.
pub struct Reorder<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    item: ItemRender<S, C::Key>,
    handle: HandleRender<S, C::Key>,
    handle_label: HandleWords<S, C::Key>,
    whole_item: bool,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, ReorderState<C::Key>>,
    reorder: Option<OnReorder<S, C::Key>>,
    message: MessageWords<S, C::Key>,
    group: Option<Group<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            reorder: self.reorder.clone(),
            message: self.message.clone(),
            group: self.group.clone(),
        }
    }
}

impl<S: 'static, C> Reorder<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the list and prefixes its items' and handles' keys; unique in the window. A
    /// debug build panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or
    /// `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, ReorderState<C::Key>>) -> Self {
        Reorder {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                reorder: None,
                message: Rc::new(|_, message, label| words(message, label)),
                group: None,
            },
            item: Rc::new(|_, item, handle| {
                row()
                    .gap(8.0)
                    .child(handle)
                    .child(text(item.label.to_string()))
            }),
            handle: Rc::new(|_, _| el().size(16.0, 16.0)),
            handle_label: Rc::new(|_, item| format!("Reorder {}", item.label)),
            whole_item: false,
        }
    }

    /// The kit's look for one item, around `handle`, the handle the adapter built, which it
    /// places. It paints [`ReorderItemView::moving`], [`ReorderItemView::dragging`] and
    /// [`ReorderItemView::disabled`]. The copy that follows the pointer is this look too, with
    /// [`ReorderItemView::preview`]. Default: the handle, then the label as text.
    pub fn item(
        mut self,
        render: impl for<'a> Fn(&S, &ReorderItemView<'a, C::Key>, El) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// The kit's look for one item's handle. Default: an empty 16-point square.
    pub fn handle(
        mut self,
        render: impl for<'a> Fn(&S, &ReorderItemView<'a, C::Key>) -> El + 'static,
    ) -> Self {
        self.handle = Rc::new(render);
        self
    }

    /// Each handle's accessible name. Default: "Reorder" and the item's label.
    pub fn handle_label(
        mut self,
        words: impl for<'a> Fn(&S, &ReorderItemView<'a, C::Key>) -> String + 'static,
    ) -> Self {
        self.handle_label = Rc::new(words);
        self
    }

    /// A press anywhere on the item drags it, not only on its handle. The keys stay on the
    /// handle, and the handle drags too: Rune hands a press to the innermost element under the
    /// pointer that takes focus, a press or a drag, which over the handle is the handle.
    pub fn drag_whole_item(mut self) -> Self {
        self.whole_item = true;
        self
    }

    /// What moves with an item picked up, such as the selection when it holds the item. Read
    /// once, at the pickup, with the [`ReorderState`] in `S` as it was before the key or the
    /// pointer move that picks the item up, a pending press included. Default: the item alone.
    /// Disabled items stay behind.
    pub fn group(mut self, group: impl Fn(&S, &C::Key) -> Vec<C::Key> + 'static) -> Self {
        self.wiring.group = Some(Rc::new(group));
        self
    }

    /// The words a reader hears for `message`, with `label` the picked-up item's label.
    /// Default: vercel's English, as [`Reorder`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<C::Key>, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with every key in its new order when a drop changes it, and why. The app reorders
    /// its rows to it and returns `true`, or keeps them and returns `false`, which a reader
    /// hears as the item moving back. Without it, nothing reorders.
    pub fn on_reorder(
        mut self,
        reorder: impl Fn(&mut S, Vec<C::Key>, Reason, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.reorder = Some(Rc::new(reorder));
        self
    }

    /// The list named `name`, holding its items in the order to show. `dir` is the window's
    /// layout direction, which lays the list out and reads its arrows. A vertical list
    /// is a column, a horizontal one a row, and a grid a row that wraps. `cx` pins `S` to the
    /// view's root state.
    ///
    /// A build with no item up or pressed reads no layout, so scrolling runs no view, and costs
    /// O(n) in the items.
    ///
    /// A press reads, once, the list's rect with `Tx::read_layout` and every element of the
    /// last presented frame with `Tx::read_elements`, and places each item in the window from
    /// the list's rect, as `rune::memo::window_layout` does, in a popover a scroll flipped too.
    /// Rune runs both reads after the press's handler and before the next input's, so a press, a
    /// move and a release that reach the adapter before the next frame drop the item where the
    /// pointer was. The read places no item when it can't place every item exactly: when no
    /// element keyed `scope` holds the list, or when the list or a scroll area in it draws under
    /// a scale other than 1 and has scrolled an item. An item's own scale doesn't stop it. A move
    /// then waits for a build to read the rects, so a drag that ends before the next frame
    /// commits nothing. The kit's look doesn't anchor an item apart from the list with
    /// `El::anchored`, which the read can't see. It costs O(n) in the items, and Rune lists every
    /// element in the window once and scans them once for the list's key.
    ///
    /// While an item is picked up or pressed, every build reads each item's rect with
    /// `rune::memo::window_layout`, so the view runs again when an item moves or the list
    /// scrolls. Rune answers a read it hasn't seen before from the last frame, so a press runs
    /// the view once. A build also copies every row's key into the rects it reads and
    /// into the element that rebases the move, and keys that element by a hash of them. The cost
    /// is O(n) in the items per build.
    ///
    /// A pointer move hit-tests the items with the rects of the last read: the read of the build
    /// that made the move's handler, else the press's. Until a build reads them again, an item
    /// the app kept stays at the rect it was drawn at, and one the app added has none. Only the
    /// drag's own moves change places: the moving items take the drawn places they hold now, and
    /// the items they passed shift into the places they left. So a move in a frame with no new
    /// layout finds the items where the moves before it in that frame put them, exactly for items
    /// of one size. A move costs O(n) in the items.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str, dir: LayoutDirection) -> El {
        let (rows, state) = (self.wiring.lens.read)(s);
        let moving = state.model.moving(rows);
        let order = state.model.order(rows);
        let keys = self.wiring.keys;
        let measured = state.model.is_active();
        let index: HashMap<C::Key, usize> = (0..rows.len()).map(|i| (rows.key(i), i)).collect();
        let rects: Option<Places<C::Key>> = measured.then(|| {
            let drawn = order.iter().filter(|k| index.contains_key(k));
            let read = drawn.map(|k| {
                let rect = rune::memo::window_layout(&keys.row(k));
                (k.clone(), rect.map(Rect::from_xywh_f32))
            });
            Rc::new(read.collect())
        });
        let tops: Vec<f64> = (rects.iter())
            .flat_map(|rects| rects.iter().filter_map(|(_, rect)| *rect))
            .map(|r| r.y)
            .collect();
        let columns = columns_of(&tops);
        let moving_keys: HashSet<&C::Key> = moving.iter().flat_map(|m| &m.keys).collect();
        let pointer = moving.as_ref().is_some_and(|m| m.pointer);
        let total = order.len();
        let mut items = Vec::with_capacity(total + 1);
        for (position, key) in order.iter().enumerate() {
            let Some(&at) = index.get(key) else {
                continue;
            };
            let moves = moving_keys.contains(key);
            let view = ReorderItemView {
                key,
                label: rows.label(at),
                position,
                disabled: rows.disabled(at),
                moving: moves,
                dragging: moves && pointer,
                preview: false,
            };
            items.push(self.item_element(s, &view, total, dir, columns, &rects));
        }
        let mut list = match state.model.layout() {
            Layout::Vertical => col(),
            Layout::Horizontal => row(),
            Layout::Grid => row().flex_wrap(),
        }
        .key(keys.owner())
        .role("list")
        .label(name)
        .dir(rune_dir(dir))
        .children(items);
        if measured {
            let copy = self.preview(s, state, &index);
            list = list
                .child(origin(keys).children(copy))
                .child(self.rebase_on_drawn_rows(rows));
        }
        list
    }

    fn rebase_on_drawn_rows(&self, rows: &C) -> El {
        let drawn = DrawnKeys((0..rows.len()).map(|i| rows.key(i)).collect());
        let mut hasher = DefaultHasher::new();
        drawn.0.hash(&mut hasher);
        let lens = self.wiring.lens;
        let key = self
            .wiring
            .keys
            .part(&format!("rebase/{:016x}", hasher.finish()));
        el().key(key)
            .absolute(0.0, 0.0)
            .inert()
            .a11y_hidden()
            .on_mount(move |s: &mut S, tx: &mut Tx| {
                let (rows, state) = (lens.split)(s);
                let read = |model: &Model<C::Key>| (model.is_active(), model.moving(rows));
                let before = read(&state.model);
                state.model.rebase(&drawn);
                if read(&state.model) == before {
                    tx.live_only();
                }
            })
    }

    fn item_element(
        &self,
        s: &S,
        view: &ReorderItemView<'_, C::Key>,
        total: usize,
        dir: LayoutDirection,
        columns: NonZeroUsize,
        rects: &Option<Places<C::Key>>,
    ) -> El {
        let keys = self.wiring.keys;
        let handle_key = handle_key(keys, view.key);
        let (on_key, on) = (self.wiring.clone(), view.key.clone());
        let mut handle = (self.handle)(s, view)
            .key(handle_key.clone())
            .role("button")
            .label((self.handle_label)(s, view))
            .focusable(true)
            .focus_return(handle_key)
            .cursor(Cursor::Grab)
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.key(s, &on, ev, tx, dir, columns)
                },
            ));
        let drag = {
            let (wiring, on, rects) = (self.wiring.clone(), view.key.clone(), rects.clone());
            move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                wiring.drag(s, &on, d, tx, dir, rects.as_ref())
            }
        };
        handle = handle.on_drag(drag.clone()).touch_drags_at_once();
        handle = match view.disabled {
            true => handle.aria_disabled(true),
            false => {
                let (wiring, on) = (self.wiring.clone(), view.key.clone());
                handle.on_press(move |s: &mut S, tx: &mut Tx| {
                    if tx.press_point().is_none() && !tx.by_keys() {
                        wiring.assistive_click(s, &on, tx, dir, columns);
                    }
                })
            }
        };
        let wiring = self.wiring.clone();
        let mut item = (self.item)(s, view, handle)
            .key(keys.row(view.key))
            .role("listitem")
            .label(view.label.to_string())
            .position_in_set(view.position + 1, total)
            .chain_on_focus_within_change(move |s: &mut S, _, tx: &mut Tx| {
                wiring.focus_moved(s, tx)
            });
        if self.whole_item {
            item = item
                .on_drag(drag)
                .touch_drags_at_once()
                .cursor(Cursor::Grab);
        }
        item
    }

    fn preview(
        &self,
        s: &S,
        state: &ReorderState<C::Key>,
        index: &HashMap<C::Key, usize>,
    ) -> Option<El> {
        let (rows, _) = (self.wiring.lens.read)(s);
        let capture = state.capture.as_ref()?;
        let start = capture.start_rect?;
        let moving = state.model.moving(rows).filter(|m| m.pointer)?;
        let &at = index.get(&moving.key)?;
        let view = ReorderItemView {
            key: &moving.key,
            label: rows.label(at),
            position: moving.order.iter().position(|k| *k == moving.key)?,
            disabled: false,
            moving: false,
            dragging: false,
            preview: true,
        };
        let copy = (self.item)(s, &view, (self.handle)(s, &view));
        floating(self.wiring.keys, copy, start, capture.travel)
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn group_of(&self, s: &S, on: &C::Key) -> Vec<C::Key> {
        self.group
            .as_ref()
            .map(|group| group(s, on))
            .unwrap_or_default()
    }

    /// The app's callbacks that `step` runs read `s` with the model as it was before the step,
    /// and a panic in one leaves it so.
    fn with_model<R>(&self, s: &mut S, step: impl FnOnce(&mut Model<C::Key>, &C, &S) -> R) -> R {
        let (rows, state) = (self.lens.read)(s);
        let mut model = state.model.clone();
        let out = step(&mut model, rows, s);
        (self.lens.split)(s).1.model = model;
        out
    }

    fn key(
        &self,
        s: &mut S,
        on: &C::Key,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
        columns: NonZeroUsize,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            let (rows, state) = (self.lens.read)(s);
            return state.model.moving(rows).is_some();
        };
        self.key_press(s, on, &press, tx, dir, columns)
    }

    fn assistive_click(
        &self,
        s: &mut S,
        on: &C::Key,
        tx: &mut Tx,
        dir: LayoutDirection,
        columns: NonZeroUsize,
    ) {
        tx.focus(handle_key(self.keys, on), true);
        let (rows, state) = (self.lens.split)(s);
        if state.model.moving(rows).is_some_and(|m| m.key != *on) {
            let out = state.model.focus_left(rows);
            self.carry(s, out, tx);
        }
        let space = KeyPress {
            key: KeyName::Space,
            mods: Mods::NONE,
            repeat: false,
            now: tx.clock(),
        };
        self.key_press(s, on, &space, tx, dir, columns);
    }

    /// Puts the item the keys hold back once focus is on an element outside it. Focus that went
    /// nowhere leaves it up, and so does a step that moves the item to another place in the view,
    /// whose handle has focus again by the time Rune says focus left.
    fn focus_moved(&self, s: &mut S, tx: &mut Tx) {
        let (rows, state) = (self.lens.split)(s);
        let held = state.model.moving(rows).filter(|m| !m.pointer);
        let left = held
            .is_some_and(|m| tx.focused().is_some() && !tx.focus_within(&self.keys.row(&m.key)));
        if !left {
            return tx.live_only();
        }
        state.left_at = Some(tx.clock());
        let out = state.model.focus_left(rows);
        self.carry(s, out, tx);
    }

    fn key_press(
        &self,
        s: &mut S,
        on: &C::Key,
        press: &KeyPress<'_>,
        tx: &mut Tx,
        dir: LayoutDirection,
        columns: NonZeroUsize,
    ) -> bool {
        let out = self.with_model(s, |model, rows, s| {
            model.on_key(rows, on, press, dir, columns, |k| self.group_of(s, k))
        });
        let changed = out.said.is_some();
        let handled = self.carry(s, out, tx);
        if changed && !handled {
            keys::run_the_view::<S>(self.keys, tx);
        }
        handled
    }

    fn drag(
        &self,
        s: &mut S,
        on: &C::Key,
        d: &Drag,
        tx: &mut Tx,
        dir: LayoutDirection,
        build_rects: Option<&Places<C::Key>>,
    ) {
        let at = Point::from_f32(d.window_point());
        let (rows, state) = (self.lens.split)(s);
        match d.phase {
            Phase::Down if state.left_at.take() == Some(tx.clock()) => {}
            Phase::Down => {
                let pressed = state.model.press(rows, on, at);
                state.capture = pressed.id.map(|id| Capture {
                    id,
                    key: on.clone(),
                    press_rects: None,
                    start_rect: None,
                    travel: [0.0, 0.0],
                });
                if let Some(id) = pressed.id {
                    self.schedule_rect_store(id, tx);
                }
                self.carry(s, pressed.outcome, tx);
            }
            Phase::Move => {
                let (id, places) = match &state.capture {
                    Some(c) if c.key == *on => (c.id, build_rects.or(c.press_rects.as_ref())),
                    _ => return,
                };
                let Some(places) = places.cloned() else {
                    return;
                };
                let (order, block) = match state.model.moving(rows) {
                    Some(moving) => (moving.order, moving.keys),
                    None => (state.model.order(rows), Vec::new()),
                };
                let block: HashSet<&C::Key> = block.iter().collect();
                let now = at_places(&order, |k| block.contains(k), &places);
                let rect = |k: &C::Key| now.get(k).copied();
                let out = self.with_model(s, |model, rows, s| {
                    model.drag_to(rows, id, at, dir, rect, |k| self.group_of(s, k))
                });
                let state = (self.lens.split)(s).1;
                if let Some(capture) = state.capture.as_mut().filter(|c| c.id == id) {
                    capture.travel = [d.dx, d.dy];
                    capture.start_rect = capture.start_rect.or_else(|| rect(on));
                }
                self.carry(s, out, tx);
            }
            Phase::Up => {
                let Some(capture) = state.capture.take_if(|c| c.key == *on) else {
                    return;
                };
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let out = state.model.end(rows, capture.id, end);
                self.carry(s, out, tx);
            }
        }
    }

    fn schedule_rect_store(&self, id: DragId, tx: &mut Tx) {
        let (lens, keys) = (self.lens, self.keys);
        read_placed(tx, keys.owner(), move |s: &mut S, placed: &Placed<'_>| {
            let (rows, state) = (lens.split)(s);
            if let Some(capture) = state.capture.as_mut().filter(|c| c.id == id) {
                capture.press_rects = places_from_elements(keys, rows, placed);
            }
        });
    }

    fn carry(&self, s: &mut S, out: Outcome<C::Key>, tx: &mut Tx) -> bool {
        if out.said.is_some() || out.commit.is_some() {
            tx.instant();
        }
        if let Some(key) = &out.focus {
            tx.focus(handle_key(self.keys, key), true);
            tx.scroll_into_view(self.keys.row(key));
        }
        if let Some(message) = &out.said {
            self.say(s, message, tx);
        }
        if let Some(commit) = out.commit {
            let took = match &self.reorder {
                Some(reorder) => reorder(s, commit.order, commit.reason, tx),
                None => false,
            };
            let said = match took {
                true => Some(commit.landed),
                false => commit.refused,
            };
            if let Some(message) = &said {
                self.say(s, message, tx);
            }
        }
        out.handled
    }

    fn say(&self, s: &S, message: &Message<C::Key>, tx: &mut Tx) {
        let (rows, _) = (self.lens.read)(s);
        let label = match rows.index_of(&message.key) {
            Some(at) => rows.label(at).into_owned(),
            None => message.key.to_string(),
        };
        tx.announce((self.message)(s, message, &label), LiveRegion::Assertive);
    }
}

struct DrawnKeys<K>(Vec<K>);

impl<K: Clone + Eq + Hash + Debug> Collection for DrawnKeys<K> {
    type Key = K;

    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, index: usize) -> K {
        self.0[index].clone()
    }

    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("")
    }
}

/// The window rect of every row the last presented frame drew, keyed and in the order it drew
/// them, as [`Placed::window`] gives it. `None` when it gives none for one of them, so a move
/// measures nothing rather than a place the pointer isn't over.
pub(crate) fn places_from_elements<C>(
    keys: Keys,
    rows: &C,
    placed: &Placed<'_>,
) -> Option<Places<C::Key>>
where
    C: Collection + ?Sized,
    C::Key: Display,
{
    let mut rows: HashMap<String, C::Key> = (0..rows.len())
        .map(|i| rows.key(i))
        .map(|key| (keys.row(&key), key))
        .collect();
    let mut places = Vec::with_capacity(rows.len());
    for e in placed.elements.iter().filter(|e| !e.exiting) {
        if let Some(key) = e.key.as_deref().and_then(|key| rows.remove(key)) {
            places.push((key, Some(placed.window(e)?)));
        }
    }
    Some(Rc::new(places))
}

fn handle_key(keys: Keys, key: &impl Display) -> String {
    keys.part(&format!("handle/{key}"))
}

fn words<K>(message: &Message<K>, label: &str) -> String {
    let at = format!("position {} of {}", message.position, message.total);
    let label = match message.count {
        0 | 1 => label.to_owned(),
        count => format!("{count} items"),
    };
    match message.kind {
        MessageKind::Grab => format!("Picked up {label}, {at}."),
        MessageKind::Move => format!("{label}, {at}."),
        MessageKind::Drop => format!("Dropped {label} at {at}."),
        MessageKind::Cancel => format!("Moved {label} back to {at}."),
    }
}
