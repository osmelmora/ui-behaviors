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

/// A reorderable list's state for the app to store. It holds the [`ui_behaviors::Reorder`] and
/// what the adapter keeps for a pointer drag.
pub struct ReorderState<K> {
    model: Model<K>,
    capture: Option<Capture<K>>,
}

impl<K: Clone + Eq + Hash> ReorderState<K> {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model<K>) -> Self {
        ReorderState {
            model,
            capture: None,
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
type Rects<K> = Rc<HashMap<K, Rect>>;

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
/// Focus stays on the moved item's handle, with its ring. A key with Alt, ⌘ or Control moves
/// nothing, and before a pickup it reaches the app.
///
/// A press on the handle, or anywhere on the item with [`Reorder::drag_whole_item`], drags the
/// item once the pointer travels 3 points. A press on a handle focuses it, without the ring,
/// as a browser's press focuses a button. A press on the item off its handle takes focus from
/// where it was, as a press on any content that takes no focus does. The item stays in the list where it would
/// drop, painting [`ReorderItemView::dragging`], and a copy of it follows the pointer, raised, inert
/// and out of the accessibility tree. A release drops the item. Escape, a window blur, a modal
/// opening or the item leaving the view cancel the drag, as Rune ends it with a cancelled
/// release. A press while a drag is still open cancels that drag first. Touch drags at once.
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
/// The item takes `position_in_set`. The kit's looks set none of those.
///
/// Where this differs from vercel:
///
/// - The keys are on a handle `button` in a `list`, the form vercel's docs give for items with
///   controls in them. Vercel's examples also make the whole item the one focus target, an
///   `option` in a `listbox` with roving focus, which this adapter doesn't build.
/// - The copy that follows the pointer is the kit's look built again, as a child of the list,
///   so the list's clip clips it. Vercel clones the element into the top layer. The copy is
///   raised, and Rune stacks raised elements in tree order, so it stacks under every popup the
///   window's [`Layer`](crate::Layer) mounts and over one the app draws without it.
/// - A drag scrolls nothing. Vercel's auto-scroll near a scroll area's edge is left out.
/// - Vercel's default drag moves the item itself with the pointer (`--drag-x`). The adapter
///   always floats a copy, as vercel's `preview` option does.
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
    /// While an item is picked up or pressed, the view reads every item's rect with
    /// `rune::memo::window_layout`, so it runs again when an item moves or the list scrolls.
    /// It also copies every row's key into the element that rebases the move, and keys that
    /// element by a hash of them. The cost is O(n) in the items per build, and one map lookup
    /// per item for each pointer move.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str, dir: LayoutDirection) -> El {
        let (rows, state) = (self.wiring.lens.read)(s);
        let moving = state.model.moving(rows);
        let order = state.model.order(rows);
        let keys = self.wiring.keys;
        let measured = state.model.is_active();
        let rects: Rects<C::Key> = Rc::new(match measured {
            true => order
                .iter()
                .filter_map(|k| {
                    let rect = rune::memo::window_layout(&keys.row(k))?;
                    Some((k.clone(), Rect::from_xywh_f32(rect)))
                })
                .collect(),
            false => HashMap::new(),
        });
        let tops: Vec<f64> = order
            .iter()
            .filter_map(|k| rects.get(k))
            .map(|r| r.y)
            .collect();
        let columns = columns_of(&tops);
        let index: HashMap<C::Key, usize> = (0..rows.len()).map(|i| (rows.key(i), i)).collect();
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
        if let Some(copy) = self.preview(s, state, &index, measured) {
            list = list.child(copy);
        }
        if measured {
            list = list.child(self.rebase_on_drawn_rows(rows));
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
        rects: &Rects<C::Key>,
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
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                on_key.key(s, &on, ev, tx, dir, columns)
            });
        let drag = {
            let (wiring, on, rects) = (self.wiring.clone(), view.key.clone(), rects.clone());
            move |s: &mut S, d: &mut Drag, tx: &mut Tx| wiring.drag(s, &on, d, tx, dir, &rects)
        };
        handle = handle.on_drag(drag.clone()).touch_drags_at_once();
        handle = match view.disabled {
            true => handle.aria_disabled(true),
            false => {
                let (wiring, on) = (self.wiring.clone(), view.key.clone());
                handle.on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    if tx.press_point().is_none() && !tx.by_keys() {
                        wiring.assistive_click(s, &on, tx, dir, columns);
                    }
                })
            }
        };
        let mut item = (self.item)(s, view, handle)
            .key(keys.row(view.key))
            .role("listitem")
            .label(view.label.to_string())
            .position_in_set(view.position + 1, total);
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
        measured: bool,
    ) -> Option<El> {
        let (rows, _) = (self.wiring.lens.read)(s);
        let capture = state.capture.as_ref()?;
        let start = capture.start_rect?;
        let moving = state.model.moving(rows).filter(|m| m.pointer)?;
        let list = measured
            .then(|| rune::memo::window_layout(self.wiring.keys.owner()))
            .flatten()?;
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
        let [dx, dy] = capture.travel;
        let x = start.x as f32 - list[0] + dx;
        let y = start.y as f32 - list[1] + dy;
        let handle = (self.handle)(s, &view);
        let copy = (self.item)(s, &view, handle)
            .key(self.wiring.keys.part("preview"))
            .absolute(x, y)
            .unmirrored()
            .size(start.w as f32, start.h as f32)
            .raise()
            .inert()
            .a11y_hidden();
        Some(copy)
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
        let space = KeyPress {
            key: KeyName::Space,
            mods: Mods::NONE,
            repeat: false,
            now: tx.clock(),
        };
        self.key_press(s, on, &space, tx, dir, columns);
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
        self.carry(s, out, tx)
    }

    fn drag(
        &self,
        s: &mut S,
        on: &C::Key,
        d: &Drag,
        tx: &mut Tx,
        dir: LayoutDirection,
        rects: &Rects<C::Key>,
    ) {
        let at = Point::from_f32(d.window_point());
        let rect = |k: &C::Key| rects.get(k).copied();
        let (rows, state) = (self.lens.split)(s);
        match d.phase {
            Phase::Down => {
                let pressed = state.model.press(rows, on, at);
                state.capture = pressed.id.map(|id| Capture {
                    id,
                    key: on.clone(),
                    start_rect: None,
                    travel: [0.0, 0.0],
                });
                self.carry(s, pressed.outcome, tx);
            }
            Phase::Move => {
                let id = match &state.capture {
                    Some(capture) if capture.key == *on => capture.id,
                    _ => return,
                };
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

    fn carry(&self, s: &mut S, out: Outcome<C::Key>, tx: &mut Tx) -> bool {
        if out.said.is_some() || out.commit.is_some() {
            tx.instant();
        }
        if let Some(key) = &out.focus {
            tx.focus(handle_key(self.keys, key), true);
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
