use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::hash::Hash;
use std::rc::Rc;

use rune::{Cx, Drag, El, ElementInfo, LiveRegion, Phase, Picked, Tx, el};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::{Collection, Lasso as Model, Point, Rect};

use crate::js;
use crate::keys::Keys;
use crate::lens::Lens;

/// A lasso's state for the app to store. It holds the [`ui_behaviors::Lasso`] and what the
/// adapter keeps for a pointer drag. A `LassoState` is `Send` and `Sync` exactly when `K` is
/// both.
pub struct LassoState<K> {
    model: Model<K>,
    /// The pointer's point the rectangle is drawn to, in the surface's points.
    drawn_at: Option<Point>,
    taken: Option<Taken>,
}

impl<K: Clone + Eq + Hash> LassoState<K> {
    /// Wraps `model`, with no drag: a press the model holds open is cancelled and selects
    /// nothing, and its rectangle is dropped.
    pub fn new(mut model: Model<K>) -> Self {
        if let Some(id) = model.drag_id() {
            let _ = model.end(id, DragEnd::Cancel);
        }
        LassoState {
            model,
            drawn_at: None,
            taken: None,
        }
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model<K> {
        &self.model
    }
}

/// The last move of the open press. Rune moves a mouse drag still open to where a touch lands,
/// then sends the touch's press, in the same frame at the same window point, so that press puts
/// this move back.
struct Taken {
    id: DragId,
    window: [f32; 2],
    clock: f64,
    /// [`LassoState::drawn_at`] before this move.
    before: Option<Point>,
}

/// One item, for the kit's renderer.
#[non_exhaustive]
pub struct LassoItemView<'a, K> {
    /// The item's key.
    pub key: &'a K,
    /// Its label.
    pub label: Cow<'a, str>,
    /// The rectangle being drawn holds it: the rectangle touches it, or Shift at the press
    /// kept it from the selection. Vercel's `data-lassoed`.
    pub touched: bool,
}

type ItemRender<S, K> = Rc<dyn for<'a> Fn(&S, &LassoItemView<'a, K>) -> El>;
type RectangleRender<S> = Rc<dyn Fn(&S) -> El>;
type Selected<S, K> = Rc<dyn Fn(&S) -> Vec<K>>;
type Selectable<S, K> = Rc<dyn Fn(&S, &K) -> bool>;
type OnSelect<S, K> = Rc<dyn Fn(&mut S, Vec<K>, &mut Tx) -> bool>;
type MessageWords<S> = Rc<dyn Fn(&S, usize) -> String>;

/// A surface on which a pointer draws a rectangle to select the items it touches, over the items
/// `C` in the app's root state `S`, its state a [`LassoState`] the app stores. The app holds the
/// selection, and each rectangle the user draws reaches [`Lasso::on_select`] as one change. A
/// cheap descriptor: build it where needed, in `view` and in a handler. It holds `Rc` closures, so
/// it is neither `Send` nor `Sync`.
///
/// The surface is a `group` named by the app, holding the items in the app's order, drawn by the
/// kit and laid out as the app lays out the surface. A press on the surface's own space draws a
/// rectangle once the pointer travels 3 points, from the press to the pointer. The rectangle is
/// out of the accessibility tree and takes no input. A press on an item, on the rectangle, or on
/// anything else inside the surface, draws nothing, as in vercel. Every selectable item the
/// rectangle touches, by vercel's `touches` ([`ui_behaviors::lasso`]), joins the selection the
/// rectangle shows. Shift held at the press starts it with the selection [`Lasso::selected`]
/// gives. The release asks the app to take that selection, once, an empty one too. A reader hears
/// "1 item selected." or "3 items selected.", vercel's words, which [`Lasso::message`] replaces,
/// said politely once the app takes it. A refused selection says nothing. Escape, a window blur, a
/// modal opening and the surface leaving the view let go and select nothing, as Rune ends the drag
/// with a cancelled release. A second press on the surface lets go of a press still open and
/// selects nothing for it, as vercel's drag session does for a release it missed, unless it lands
/// at the window point and in the frame of that press's last move: a touch that takes the pointer
/// from the mouse, or a second mouse press with no release between where the mouse moved in that
/// frame, as said below. A touch draws at once.
///
/// The items' semantics are the app's, as in vercel's example. The kit's look gives each item its
/// role, its name and its selected state from the app's selection, such as a `checkbox` and its
/// checked state, so a reader learns what a rectangle selected. Vercel's lasso is pointer only, so
/// the app gives the keyboard and assistive technology another way to the same selection, such as
/// a press on each checkbox that toggles it, which Space and a reader's Click run too. An item
/// with a press of its own takes the pointer's press, and no rectangle starts there.
///
/// A press asks Rune, with `Tx::element_at`, what it landed on, and reads every element of the
/// last presented frame with `Tx::read_elements` for each item's rect in the surface's points.
/// Rune runs both after the press's handler and before the next input's, so a press, a move and
/// a release that reach the adapter before the next frame select what the move touched. The press
/// costs O(n) in the items and O(m) in the selection, and Rune lists every element in the window
/// once. Each later pointer move and the release cost O(n + m) and read no layout, and so does a
/// build.
///
/// Each item's element key is `scope/row/` followed by its key's `Display` text, and the
/// rectangle's is `scope/lasso`, as in every adapter in this crate. Keys must display uniquely.
///
/// The surface takes `role`, `label`, `on_drag` and touch drags at once. Each item takes only
/// its key. The rectangle takes its key, its place and size, `unmirrored`, `inert` and
/// `a11y_hidden`.
///
/// Where this differs from vercel:
///
/// - The rectangle's corners are in the surface's points at each pointer sample, so a scroll
///   during the drag keeps the press's corner on the point pressed. Vercel measures every sample
///   from where the surface was at the press. On a surface drawn scaled, the threshold counts in
///   the surface's points.
/// - An item Rune didn't draw in the last frame it presented has no rect, and no rectangle
///   touches it. Vercel reads every item from the page.
/// - A window blur, a modal opening and the surface leaving the view cancel a drag, as Rune ends
///   it. Escape also cancels a press still within the threshold, which vercel's ignores until the
///   drag starts.
/// - Rune hands a frame's handlers only the frame's last modifiers, so Shift pressed or let go in
///   the frame of the press counts as it is at the frame's end. Vercel reads the press's own.
/// - A touch on the surface takes the pointer from a mouse press still open, as Rune hands it to
///   the touch. Rune first moves the mouse's drag to where the touch lands, then presses there,
///   in one frame at one window point. So the adapter puts the rectangle back where the mouse
///   left it, ends the mouse's press as a release there would, and then presses where the touch
///   lands. Rune doesn't say whether a drag comes from a mouse or a touch, so a touch elsewhere
///   moves the mouse's rectangle as the mouse would: off the surface the touch drags it and its
///   lift selects, and on an item with a press of its own the rectangle stays until the next
///   press on the surface. Vercel refuses the touch and keeps the mouse's rectangle to its
///   release.
/// - A second mouse press with no release between, as Rune sends for a mouse whose release it
///   lost, where the mouse moved in the same frame, puts that move back too, since Rune hands the
///   adapter the same move and press as for a touch that takes over. So the mouse's press ends
///   as a release there would, selecting what the rectangle the mouse showed touches, and the
///   second press then starts its own. Vercel's drag session lets go of the first press and
///   selects nothing for it.
/// - A release away from the last move reaches the lasso as a move to that point, then the
///   release: Rune marks neither apart from a move the user made. So the release selects what
///   the rectangle to that point touches, and a press released past the threshold with no move
///   before it selects too. A browser fires a `pointermove` before such a `pointerup` too.
pub struct Lasso<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    item: ItemRender<S, C::Key>,
    rectangle: RectangleRender<S>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, LassoState<C::Key>>,
    selected: Option<Selected<S, C::Key>>,
    selectable: Option<Selectable<S, C::Key>>,
    on_select: Option<OnSelect<S, C::Key>>,
    message: MessageWords<S>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            selected: self.selected.clone(),
            selectable: self.selectable.clone(),
            on_select: self.on_select.clone(),
            message: self.message.clone(),
        }
    }
}

impl<S: 'static, C> Lasso<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the surface and prefixes its items' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, LassoState<C::Key>>) -> Self {
        Lasso {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                selected: None,
                selectable: None,
                on_select: None,
                message: Rc::new(|_, count| words(count)),
            },
            item: Rc::new(|_, item| el().child(rune::text(item.label.to_string()))),
            rectangle: Rc::new(|_| el()),
        }
    }

    /// The kit's look for one item. It gives the item's role, name and selected state, and paints
    /// [`LassoItemView::touched`]. Default: the label as text.
    pub fn item(
        mut self,
        render: impl for<'a> Fn(&S, &LassoItemView<'a, C::Key>) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// The kit's look for the rectangle, which the adapter places and sizes. Default: a plain
    /// element, which draws nothing.
    pub fn rectangle(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.rectangle = Rc::new(render);
        self
    }

    /// The selection now, which a rectangle drawn with Shift starts with, read at each press.
    /// Default: none.
    pub fn selected(mut self, selected: impl Fn(&S) -> Vec<C::Key> + 'static) -> Self {
        self.wiring.selected = Some(Rc::new(selected));
        self
    }

    /// Whether a rectangle can select the item, read for every item at each press. Default:
    /// every item.
    pub fn selectable(mut self, selectable: impl Fn(&S, &C::Key) -> bool + 'static) -> Self {
        self.wiring.selectable = Some(Rc::new(selectable));
        self
    }

    /// The words a reader hears once the app takes a selection of `count` items. Default:
    /// vercel's English, "1 item selected." or "3 items selected.". Empty words say nothing.
    pub fn message(mut self, words: impl Fn(&S, usize) -> String + 'static) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with the new selection when a rectangle is released. The app takes it and returns
    /// `true`, or keeps its selection and returns `false`, which a reader hears nothing for.
    /// Without it, nothing is selected.
    pub fn on_select(
        mut self,
        on_select: impl Fn(&mut S, Vec<C::Key>, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.on_select = Some(Rc::new(on_select));
        self
    }

    /// The surface named `name`, holding its items and, while one is drawn, the rectangle. The
    /// app sizes the surface and lays the items out on it. `cx` pins `S` to the view's root
    /// state. O(n) in the items.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str) -> El {
        let (items, state) = (self.wiring.lens.read)(s);
        let model = &state.model;
        let keys = self.wiring.keys;
        let children: Vec<El> = (0..items.len())
            .map(|i| {
                let key = items.key(i);
                let view = LassoItemView {
                    touched: model.touches(&key),
                    key: &key,
                    label: items.label(i),
                };
                (self.item)(s, &view).key(keys.row(&key))
            })
            .collect();
        let wiring = self.wiring.clone();
        let mut surface = el()
            .key(keys.owner())
            .role("group")
            .label(name)
            .touch_drags_at_once()
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| wiring.drag(s, d, tx))
            .children(children);
        if let Some(draft) = model.draft() {
            let rectangle = (self.rectangle)(s)
                .key(keys.part(RECTANGLE))
                .absolute(draft.left as f32, draft.top as f32)
                .size(
                    (draft.right - draft.left) as f32,
                    (draft.bottom - draft.top) as f32,
                )
                .unmirrored()
                .inert()
                .a11y_hidden();
            surface = surface.child(rectangle);
        }
        surface
    }
}

const RECTANGLE: &str = "lasso";

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn drag(&self, s: &mut S, d: &Drag, tx: &mut Tx) {
        tx.instant();
        let at = Point::new(f64::from(d.x), f64::from(d.y));
        let (window, clock) = (d.window_point(), tx.clock());
        match d.phase {
            Phase::Down => {
                self.end_the_open_press(s, window, clock, tx);
                self.press(s, at, window, tx);
            }
            Phase::Move => {
                let (_, state) = (self.lens.split)(s);
                let Some(id) = state.model.drag_id() else {
                    return;
                };
                let before = state.drawn_at;
                state.model.drag_to(id, at);
                if at.is_finite() && state.model.draft().is_some() {
                    state.drawn_at = Some(at);
                }
                state.taken = Some(Taken {
                    id,
                    window,
                    clock,
                    before,
                });
            }
            Phase::Up => {
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let (_, state) = (self.lens.split)(s);
                state.taken = None;
                state.drawn_at = None;
                let Some(id) = state.model.drag_id() else {
                    return;
                };
                if let Some(keys) = state.model.end(id, end) {
                    self.carry(s, keys, tx);
                }
            }
        }
    }

    /// Rune hands the pointer to each press, so a press still open hears no release of its own.
    fn end_the_open_press(&self, s: &mut S, window: [f32; 2], clock: f64, tx: &mut Tx) {
        let (_, state) = (self.lens.split)(s);
        let taken = state.taken.take();
        state.drawn_at = None;
        let Some(id) = state.model.drag_id() else {
            return;
        };
        let takeover = taken.filter(|t| t.id == id && t.window == window && t.clock == clock);
        let end = match takeover.and_then(|t| t.before) {
            Some(before) => {
                state.model.drag_to(id, before);
                DragEnd::Commit
            }
            None => DragEnd::Cancel,
        };
        if let Some(keys) = state.model.end(id, end) {
            self.carry(s, keys, tx);
        }
    }

    /// Runs the app's `selected` and `selectable` here, in the press's handler, before the read
    /// of each item's rect: Rune runs a pick's callback, such as `read_elements`'s, on a `Tx`
    /// with clock 0 and no focus.
    fn press(&self, s: &S, at: Point, [wx, wy]: [f32; 2], tx: &mut Tx) {
        let shift = tx.mods().shift;
        let selected = self.selected.as_ref().map(|f| f(s)).unwrap_or_default();
        let (items, _) = (self.lens.read)(s);
        let keys = self.keys;
        let mut selectable = HashSet::new();
        let placed: Vec<(C::Key, String)> = (0..items.len())
            .map(|i| {
                let key = items.key(i);
                if self.selectable.as_ref().is_none_or(|f| f(s, &key)) {
                    selectable.insert(key.clone());
                }
                let element = keys.row(&key);
                (key, element)
            })
            .collect();
        let on_surface = Rc::new(Cell::new(false));
        let landed = Rc::clone(&on_surface);
        tx.element_at(
            wx,
            wy,
            move |_: &mut S, picked: Option<Picked>, _: &mut Tx| {
                let key = picked.as_ref().and_then(Picked::key);
                landed.set(key == Some(keys.owner()));
            },
        );
        let lens = self.lens;
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], _: &mut Tx| {
            if !on_surface.get() {
                return;
            }
            let drawn: HashMap<&str, &ElementInfo> = (elements.iter())
                .filter(|e| !e.exiting)
                .filter_map(|e| Some((e.key.as_deref()?, e)))
                .collect();
            let Some(surface) = drawn.get(keys.owner()) else {
                return;
            };
            let [ox, oy, _, _] = surface.rect;
            let k = surface.scale;
            let rects = placed.into_iter().filter_map(|(key, element)| {
                let [x, y, w, h] = drawn.get(element.as_str())?.rect;
                let rect = [(x - ox) / k, (y - oy) / k, w / k, h / k];
                Some((key, Rect::from_xywh_f32(rect)))
            });
            let (_, state) = (lens.split)(s);
            let selectable = |key: &C::Key| selectable.contains(key);
            let _ = state.model.press(at, shift, selected, rects, selectable);
        });
    }

    fn carry(&self, s: &mut S, keys: Vec<C::Key>, tx: &mut Tx) {
        let count = keys.len();
        let took = match &self.on_select {
            Some(on_select) => on_select(s, keys, tx),
            None => false,
        };
        if !took {
            return;
        }
        let words = (self.message)(s, count);
        if !words.is_empty() {
            tx.announce(words, LiveRegion::Polite);
        }
    }
}

fn words(count: usize) -> String {
    let noun = match count {
        1 => "item",
        _ => "items",
    };
    format!("{} {noun} selected.", js::number(count as f64))
}
