use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{
    Cursor, Cx, Drag, El, ElementInfo, KeyEvent, LiveRegion, Phase, Tx, col, el, row, text,
};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::reorder::MessageKind;
use ui_behaviors::transfer::{Change, ItemKey, Lists, Message, Outcome};
use ui_behaviors::{Collection, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

type Model<L, K> = ui_behaviors::Transfer<L, K>;

/// The state of lists the user moves items between, for the app to store. It holds the
/// [`ui_behaviors::Transfer`] and what the adapter keeps for a pointer drag.
pub struct TransferState<L, K> {
    model: Model<L, K>,
    capture: Option<Capture<L, K>>,
}

impl<L: Clone + Eq + Hash, K: Clone + Eq + Hash> TransferState<L, K> {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model<L, K>) -> Self {
        TransferState {
            model,
            capture: None,
        }
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model<L, K> {
        &self.model
    }
}

impl<L: Clone + Eq + Hash, K: Clone + Eq + Hash> Default for TransferState<L, K> {
    fn default() -> Self {
        TransferState::new(Model::new())
    }
}

struct Capture<L, K> {
    id: DragId,
    key: K,
    pressed: Option<Rc<Rects<L, K>>>,
    start_rect: Option<Rect>,
    travel: [f32; 2],
}

/// One item, for the kit's renderer.
#[non_exhaustive]
pub struct TransferItemView<'a, L, K> {
    /// The item's key.
    pub key: &'a K,
    /// The list it shows in now.
    pub list: &'a L,
    /// Its label, which names the item.
    pub label: Cow<'a, str>,
    /// Its place in that list, from 0.
    pub position: usize,
    /// It can't be picked up.
    pub disabled: bool,
    /// It is picked up.
    pub moving: bool,
    /// A pointer drags it. It stays where it would drop, and a copy follows the pointer.
    pub dragging: bool,
    /// This is the copy that follows the pointer, which takes no input and isn't read.
    pub preview: bool,
}

/// One list, for the kit's renderer.
#[non_exhaustive]
pub struct TransferListView<'a, L> {
    /// The list's key.
    pub key: &'a L,
    /// Its label, which names the list.
    pub label: Cow<'a, str>,
    /// How many items it shows now.
    pub total: usize,
}

type ItemRender<S, L, K> = Rc<dyn for<'a> Fn(&S, &TransferItemView<'a, L, K>, El) -> El>;
type HandleRender<S, L, K> = Rc<dyn for<'a> Fn(&S, &TransferItemView<'a, L, K>) -> El>;
type HandleWords<S, L, K> = Rc<dyn for<'a> Fn(&S, &TransferItemView<'a, L, K>) -> String>;
type ListRender<S, L> = Rc<dyn for<'a> Fn(&S, &TransferListView<'a, L>, El) -> El>;
type MessageWords<S, L, K> = Rc<dyn Fn(&S, &Message<L, K>, &str, &str) -> String>;
type OnTransfer<S, L, K> = Rc<dyn Fn(&mut S, Change<L, K>, &mut Tx) -> bool>;

struct Rects<L, K> {
    lists: HashMap<L, Rect>,
    items: HashMap<K, Rect>,
}

/// Lists the user moves items between, over the app's lists `C` in its root state `S`, the
/// state a [`TransferState`] the app stores. The adapter shows each list's items as
/// [`ui_behaviors::Transfer::shown`] gives them, and a drop hands the change to
/// [`Transfer::on_transfer`]. It is a cheap descriptor to build where needed, in `view` and in
/// a handler.
///
/// The lists stand side by side in a row, in the order of `C`. Each is a `list` named by its
/// [`Lists::label`], and each item a `listitem` named by its label, with its place and its list's
/// size. Each item holds a handle, a `button` named "Move" and the item's label unless the app
/// says otherwise. Every handle is a Tab stop with real focus, and `ui-behaviors` owns its keys
/// ([`ui_behaviors::transfer`]). Space or Enter picks the item up, Up and Down move it in its
/// list, Home and End to its ends, Left and Right to the next list that takes it, Space or Enter
/// drops it, Escape puts it back, and Tab puts it back and moves on. Every other key is
/// swallowed while an item is up. Focus stays on the moved item's handle, with its ring, in the
/// list it moved to. Left or Right with Alt, ⌘ or Control moves nothing, and before a pickup a
/// key with one of them reaches the app.
///
/// A press on the handle drags the item once the pointer travels 3 points, and focuses the
/// handle, without the ring, as a browser's press focuses a button. The item goes to the list
/// under the pointer, else the nearest one, painting [`TransferItemView::dragging`], and a copy
/// of it follows the pointer, raised, inert and out of the accessibility tree. Focus follows the
/// handle into the list it moves to. A release drops the item. Escape, a window blur, a modal
/// opening or the item leaving the view cancel the drag, as Rune ends it with a cancelled
/// release. A press while a drag is still open cancels that drag first. Touch drags at once.
///
/// What a reader hears at each step is said assertively: "Picked up Boots, Closet, position 2
/// of 3.", "Boots, Bag, position 3 of 3.", "Dropped Boots in Bag, position 3 of 3." and "Moved
/// Boots back to Closet, position 2 of 3.", vercel's words, which [`Transfer::message`] replaces.
/// A drop the app refuses says the item moved back.
///
/// The row of lists is keyed `scope`. Each item's element key is `scope/row/` followed by its
/// key's `Display` text, and its handle's `scope/handle/` followed by it, as in every adapter in
/// this crate. Item keys must display uniquely across every list, and list keys uniquely among
/// the lists. A list takes no key, and the kit keys nothing it wraps a list in
/// ([`Transfer::list`]). Rune ties a drag to the keys on the path to the element pressed, and a
/// key on a list would change that path when the item moves to another list, which cancels the
/// drag. Inside each list an inert element keyed `scope/list/` and the list's key's `Display`
/// text spans the list, out of the accessibility tree, which the adapter measures the list by.
/// The row holds an inert element keyed `scope/origin` too, which measures how far the row and
/// what holds it are scrolled.
///
/// A drag goes to the list whose box holds the pointer, as the window shows that box after the
/// row and what holds it scroll, and not as the list scrolls its items. So a list the kit makes
/// scroll (`list.scroll(..)` in [`Transfer::list`]) takes a drop anywhere over its viewport,
/// however far it is scrolled. A scroll the kit wraps around a list, rather than on it, doesn't
/// move where the adapter measures that list.
///
/// The app may change its lists, or what they accept, while an item is up. The move follows each
/// change the view shows, as [`ui_behaviors::Transfer::rebase`] says, and a change that ends the
/// move ends it for good. While an item is up or pressed, the row holds an empty, inert element
/// out of the accessibility tree, keyed by the lists as the view drew them and whether it drew
/// the move going on, whose `on_mount` rebases the move on what the view drew.
///
/// An assistive Click on a handle focuses it, with the ring, and does what Space does, so the
/// arrows then move the item it picked up. A disabled item's handle reads as disabled and stays a
/// Tab stop.
///
/// The handle takes `on_key`, `on_drag`, `on_press`, `aria_disabled`, `focus_return` and the
/// grab cursor. The item takes `position_in_set`. The kit's looks set none of those.
///
/// Where this differs from vercel:
///
/// - The keys are on a handle `button` in a `list`, as the [`Reorder`](crate::Reorder) adapter
///   has them. Vercel's examples make the whole item the one focus target, an `option` in a
///   `listbox` with roving focus, and drag it from anywhere on it.
/// - The copy that follows the pointer is the kit's look built again, as a child of the row of
///   lists, so the row's clip clips it. Vercel clones the element into the top layer. The copy is
///   raised, and Rune stacks raised elements in tree order, so it stacks under every popup the
///   window's [`Layer`](crate::Layer) mounts and over one the app draws without it.
/// - A drag scrolls nothing. Vercel's auto-scroll near a scroll area's edge is left out.
/// - A release away from the last move reaches the drag as a move to that point, then the
///   release, as in the [`Reorder`](crate::Reorder) adapter. So the release drops where that
///   point lands.
pub struct Transfer<S, C: Lists + ?Sized> {
    wiring: Wiring<S, C>,
    item: ItemRender<S, C::List, ItemKey<C>>,
    handle: HandleRender<S, C::List, ItemKey<C>>,
    handle_label: HandleWords<S, C::List, ItemKey<C>>,
    list: ListRender<S, C::List>,
}

struct Wiring<S, C: Lists + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, TransferState<C::List, ItemKey<C>>>,
    transfer: Option<OnTransfer<S, C::List, ItemKey<C>>>,
    message: MessageWords<S, C::List, ItemKey<C>>,
}

impl<S, C: Lists + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            transfer: self.transfer.clone(),
            message: self.message.clone(),
        }
    }
}

impl<S: 'static, C> Transfer<S, C>
where
    C: Lists + ?Sized + 'static,
    C::List: Display + 'static,
    ItemKey<C>: Display + 'static,
{
    /// `scope` keys the row of lists and prefixes its items' and handles' keys; unique in the
    /// window. A debug build panics on a scope that holds a `/` or ends in `-popup`, `-start`,
    /// `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, TransferState<C::List, ItemKey<C>>>) -> Self {
        Transfer {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                transfer: None,
                message: Rc::new(|_, message, label, list| words(message, label, list)),
            },
            item: Rc::new(|_, item, handle| {
                row()
                    .gap(8.0)
                    .child(handle)
                    .child(text(item.label.to_string()))
            }),
            handle: Rc::new(|_, _| el().size(16.0, 16.0)),
            handle_label: Rc::new(|_, item| format!("Move {}", item.label)),
            list: Rc::new(|_, _, list| list),
        }
    }

    /// The kit's look for one item, around `handle`, the handle the adapter built, which it
    /// places. It paints [`TransferItemView::moving`], [`TransferItemView::dragging`] and
    /// [`TransferItemView::disabled`]. The copy that follows the pointer is this look too, with
    /// [`TransferItemView::preview`]. Default: the handle, then the label as text.
    pub fn item(
        mut self,
        render: impl for<'a> Fn(&S, &TransferItemView<'a, C::List, ItemKey<C>>, El) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// The kit's look for one item's handle. Default: an empty 16-point square.
    pub fn handle(
        mut self,
        render: impl for<'a> Fn(&S, &TransferItemView<'a, C::List, ItemKey<C>>) -> El + 'static,
    ) -> Self {
        self.handle = Rc::new(render);
        self
    }

    /// Each handle's accessible name. Default: "Move" and the item's label.
    pub fn handle_label(
        mut self,
        words: impl for<'a> Fn(&S, &TransferItemView<'a, C::List, ItemKey<C>>) -> String + 'static,
    ) -> Self {
        self.handle_label = Rc::new(words);
        self
    }

    /// The kit's look for one list, around `list`, the `list` element the adapter built, a
    /// column of its items. It can size and paint it, and wrap it with a heading. It keys
    /// neither the list nor what it wraps it in, as [`Transfer`] says. An empty list needs a size
    /// for a drag to find it. Default: the list as built.
    pub fn list(
        mut self,
        render: impl for<'a> Fn(&S, &TransferListView<'a, C::List>, El) -> El + 'static,
    ) -> Self {
        self.list = Rc::new(render);
        self
    }

    /// The words a reader hears for `message`, with the item's label and the label of the list
    /// it names. Default: vercel's English, as [`Transfer`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<C::List, ItemKey<C>>, &str, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with what a drop changes: every list's items in their new order, the item, the
    /// list it left and the one it joined, and why. The app moves its items to it and returns
    /// `true`, or keeps them and returns `false`, which a reader hears as the item moving back.
    /// Without it, nothing moves.
    pub fn on_transfer(
        mut self,
        transfer: impl Fn(&mut S, Change<C::List, ItemKey<C>>, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.transfer = Some(Rc::new(transfer));
        self
    }

    /// The row of lists. `dir` is the window's layout direction, which lays the row out and reads
    /// Left and Right. `cx` pins `S` to the view's root state.
    ///
    /// A build with no item up or pressed reads no layout, so scrolling runs no view, and costs
    /// O(n) in the items of every list.
    ///
    /// A press reads, once, every element of the last presented frame with `Tx::read_elements`:
    /// each item's rect in the window, and each list's frame unscrolled plus how far the row and
    /// what holds it are scrolled. Rune runs that read after the press's handler and before the
    /// next input's, so a press, a move and a release that reach the adapter before the next frame
    /// drop the item where the pointer was. It costs O(n) in the items, and Rune lists every
    /// element in the window once for it.
    ///
    /// While an item is up or pressed, every build reads each item's rect with
    /// `rune::memo::window_layout`, each list's frame with `rune::memo::layout` and the row's
    /// scroll with both, so the view runs again when an item moves or a list or the row scrolls.
    /// Rune answers a read it hasn't seen before with nothing and runs the view again, so a press
    /// runs the view twice. Rune notes each such read after scanning the reads the build noted
    /// before it, so a build costs O(n²) in the items of every list. It also hashes every list's
    /// key and items' keys to key the element that rebases the move. A pointer move costs one map
    /// lookup per list and per item of the list under the pointer.
    pub fn view(&self, s: &S, _cx: &Cx<S>, dir: LayoutDirection) -> El {
        let (lists, state) = (self.wiring.lens.read)(s);
        let moving = state.model.moving(lists);
        let shown = state.model.shown(lists);
        let keys = self.wiring.keys;
        let rects = (state.model.is_active()).then(|| Rc::new(measure(keys, &shown)));
        let places = places(lists);
        let moving_key = moving.as_ref().map(|m| &m.key);
        let pointer = moving.as_ref().is_some_and(|m| m.pointer);
        let mut built = Vec::with_capacity(shown.len());
        for (at, (list, items)) in shown.iter().enumerate() {
            let mut children = Vec::with_capacity(items.len() + 1);
            children.push(frame(keys, list));
            for (position, key) in items.iter().enumerate() {
                let Some(&(home, row)) = places.get(key) else {
                    continue;
                };
                let moves = moving_key == Some(key);
                let view = TransferItemView {
                    key,
                    list,
                    label: lists.items(home).label(row),
                    position,
                    disabled: lists.items(home).disabled(row),
                    moving: moves,
                    dragging: moves && pointer,
                    preview: false,
                };
                children.push(self.item_element(s, &view, items.len(), dir, &rects));
            }
            let label = lists.label(at);
            let element = col()
                .role("list")
                .label(label.to_string())
                .children(children);
            let view = TransferListView {
                key: list,
                label,
                total: items.len(),
            };
            built.push((self.list)(s, &view, element));
        }
        let mut board = (row().key(keys.owner()).dir(rune_dir(dir)))
            .children(built)
            .child(origin(keys));
        if let Some(copy) = self.preview(s, state, &places, &shown) {
            board = board.child(copy);
        }
        if state.model.is_active() {
            board = board.child(self.rebaser(lists, moving.is_some()));
        }
        board
    }

    /// Rune runs an element's `on_mount` once per key, in the frame it mounts and before
    /// drawing, so a key made from what the view drew mounts it again in the frame that changes.
    /// It runs in tree order among the app's own `on_mount` callbacks, which may change the lists
    /// before it and change them back after, so it rebases on the lists as the view drew them.
    /// Rune runs the view again after a mount unless its handler calls `Tx::live_only`, which it
    /// does when the rebase leaves what the view reads of the move as it was.
    fn rebaser(&self, lists: &C, going: bool) -> El {
        let drawn = Drawn {
            lists: (0..lists.len())
                .map(|at| {
                    let items = lists.items(at);
                    (
                        lists.list(at),
                        DrawnItems((0..items.len()).map(|row| items.key(row)).collect()),
                    )
                })
                .collect(),
            going,
        };
        let mut hasher = DefaultHasher::new();
        drawn.hash(&mut hasher);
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
                let (lists, state) = (lens.split)(s);
                let read =
                    |model: &Model<C::List, ItemKey<C>>| (model.is_active(), model.moving(lists));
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
        view: &TransferItemView<'_, C::List, ItemKey<C>>,
        total: usize,
        dir: LayoutDirection,
        rects: &Option<Rc<Rects<C::List, ItemKey<C>>>>,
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
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx, dir));
        let (wiring, on, rects) = (self.wiring.clone(), view.key.clone(), rects.clone());
        handle = handle
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                wiring.drag(s, &on, d, tx, rects.as_ref())
            })
            .touch_drags_at_once();
        handle = match view.disabled {
            true => handle.aria_disabled(true),
            false => {
                let (wiring, on) = (self.wiring.clone(), view.key.clone());
                handle.on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    if tx.press_point().is_none() && !tx.by_keys() {
                        wiring.assistive_click(s, &on, tx, dir);
                    }
                })
            }
        };
        (self.item)(s, view, handle)
            .key(keys.row(view.key))
            .role("listitem")
            .label(view.label.to_string())
            .position_in_set(view.position + 1, total)
    }

    fn preview(
        &self,
        s: &S,
        state: &TransferState<C::List, ItemKey<C>>,
        places: &HashMap<ItemKey<C>, (usize, usize)>,
        shown: &[(C::List, Vec<ItemKey<C>>)],
    ) -> Option<El> {
        let (lists, _) = (self.wiring.lens.read)(s);
        let capture = state.capture.as_ref()?;
        let start = capture.start_rect?;
        let moving = state.model.moving(lists).filter(|m| m.pointer)?;
        let board = rune::memo::window_layout(self.wiring.keys.owner())?;
        let &(home, row) = places.get(&moving.key)?;
        let (list, position) = (shown.iter())
            .find_map(|(list, keys)| Some((list, keys.iter().position(|k| *k == moving.key)?)))?;
        let view = TransferItemView {
            key: &moving.key,
            list,
            label: lists.items(home).label(row),
            position,
            disabled: false,
            moving: false,
            dragging: false,
            preview: true,
        };
        let [dx, dy] = capture.travel;
        let x = start.x as f32 - board[0] + dx;
        let y = start.y as f32 - board[1] + dy;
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
    C: Lists + ?Sized + 'static,
    C::List: Display + 'static,
    ItemKey<C>: Display + 'static,
{
    fn with_model<R>(
        &self,
        s: &mut S,
        step: impl FnOnce(&mut Model<C::List, ItemKey<C>>, &C) -> R,
    ) -> R {
        let (lists, state) = (self.lens.split)(s);
        step(&mut state.model, lists)
    }

    fn key(
        &self,
        s: &mut S,
        on: &ItemKey<C>,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            let (lists, state) = (self.lens.read)(s);
            return state.model.moving(lists).is_some();
        };
        self.key_press(s, on, &press, tx, dir)
    }

    fn assistive_click(&self, s: &mut S, on: &ItemKey<C>, tx: &mut Tx, dir: LayoutDirection) {
        tx.focus(handle_key(self.keys, on), true);
        let space = KeyPress {
            key: KeyName::Space,
            mods: Mods::NONE,
            repeat: false,
            now: tx.clock(),
        };
        self.key_press(s, on, &space, tx, dir);
    }

    fn key_press(
        &self,
        s: &mut S,
        on: &ItemKey<C>,
        press: &KeyPress<'_>,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let out = self.with_model(s, |model, lists| model.on_key(lists, on, press, dir));
        self.carry(s, out, tx)
    }

    /// `measured` holds the rects the build that made this handler read, when an item was up or
    /// pressed then, and a move without them uses the rects its press read.
    fn drag(
        &self,
        s: &mut S,
        on: &ItemKey<C>,
        d: &Drag,
        tx: &mut Tx,
        measured: Option<&Rc<Rects<C::List, ItemKey<C>>>>,
    ) {
        let at = Point::from_f32(d.window_point());
        let state = (self.lens.split)(s).1;
        match d.phase {
            Phase::Down => {
                let pressed = self.with_model(s, |model, lists| model.press(lists, on, at));
                (self.lens.split)(s).1.capture = pressed.id.map(|id| Capture {
                    id,
                    key: on.clone(),
                    pressed: None,
                    start_rect: None,
                    travel: [0.0, 0.0],
                });
                if let Some(id) = pressed.id {
                    self.read_rects(id, tx);
                }
                self.carry(s, pressed.outcome, tx);
            }
            Phase::Move => {
                let Some(capture) = state.capture.as_ref().filter(|c| c.key == *on) else {
                    return;
                };
                let id = capture.id;
                let rects = measured.or(capture.pressed.as_ref()).cloned();
                let list_rect = |l: &C::List| rects.as_ref()?.lists.get(l).copied();
                let item_rect = |k: &ItemKey<C>| rects.as_ref()?.items.get(k).copied();
                let out = self.with_model(s, |model, lists| {
                    model.drag_to(lists, id, at, list_rect, item_rect)
                });
                let state = (self.lens.split)(s).1;
                if let Some(capture) = state.capture.as_mut().filter(|c| c.id == id) {
                    capture.travel = [d.dx, d.dy];
                    capture.start_rect = capture.start_rect.or_else(|| item_rect(on));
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
                let out = self.with_model(s, |model, lists| model.end(lists, capture.id, end));
                self.carry(s, out, tx);
            }
        }
    }

    /// Rune runs the read's callback after the handler, on a `Tx` no handler owns, so it only
    /// stores the rects, on press `id` while it is open.
    fn read_rects(&self, id: DragId, tx: &mut Tx) {
        let (lens, keys) = (self.lens, self.keys);
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], _: &mut Tx| {
            let (lists, state) = (lens.split)(s);
            let shown = state.model.shown(lists);
            if let Some(capture) = state.capture.as_mut().filter(|c| c.id == id) {
                capture.pressed = Some(Rc::new(read(keys, &shown, elements)));
            }
        });
    }

    fn carry(&self, s: &mut S, out: Outcome<C::List, ItemKey<C>>, tx: &mut Tx) -> bool {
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
            let took = match &self.transfer {
                Some(transfer) => transfer(s, commit.change, tx),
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

    fn say(&self, s: &S, message: &Message<C::List, ItemKey<C>>, tx: &mut Tx) {
        let (lists, _) = (self.lens.read)(s);
        let label = (0..lists.len())
            .find_map(|i| {
                let items = lists.items(i);
                Some(items.label(items.index_of(&message.key)?).into_owned())
            })
            .unwrap_or_else(|| message.key.to_string());
        let list = (0..lists.len())
            .find(|&i| lists.list(i) == message.list)
            .map(|i| lists.label(i).into_owned())
            .unwrap_or_else(|| message.list.to_string());
        tx.announce(
            (self.message)(s, message, &label, &list),
            LiveRegion::Assertive,
        );
    }
}

#[derive(Hash)]
struct Drawn<L, K> {
    lists: Vec<(L, DrawnItems<K>)>,
    going: bool,
}

#[derive(Hash)]
struct DrawnItems<K>(Vec<K>);

impl<K: Clone + Eq + Hash + Debug> Collection for DrawnItems<K> {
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

impl<L: Clone + Eq + Hash + Debug, K: Clone + Eq + Hash + Debug> Lists for Drawn<L, K> {
    type List = L;
    type Items = DrawnItems<K>;
    fn len(&self) -> usize {
        self.lists.len()
    }
    fn list(&self, index: usize) -> L {
        self.lists[index].0.clone()
    }
    fn items(&self, index: usize) -> &DrawnItems<K> {
        &self.lists[index].1
    }
    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("")
    }
    fn accepts(&self, _: &K, _: &L) -> bool {
        self.going
    }
}

fn places<C: Lists + ?Sized>(lists: &C) -> HashMap<ItemKey<C>, (usize, usize)> {
    (0..lists.len())
        .flat_map(|list| {
            let items = lists.items(list);
            (0..items.len()).map(move |row| (items.key(row), (list, row)))
        })
        .collect()
}

fn measure<L, K>(keys: Keys, shown: &[(L, Vec<K>)]) -> Rects<L, K>
where
    L: Clone + Eq + Hash + Display,
    K: Clone + Eq + Hash + Display,
{
    let origin = keys.part("origin");
    let scrolled = rune::memo::window_layout(&origin).zip(rune::memo::layout(&origin));
    let [dx, dy] = scrolled.map_or([0.0, 0.0], |(at, laid)| [at[0] - laid[0], at[1] - laid[1]]);
    let lists = (shown.iter())
        .filter_map(|(list, _)| {
            let [x, y, w, h] = rune::memo::layout(&frame_key(keys, list))?;
            Some((list.clone(), Rect::from_xywh_f32([x + dx, y + dy, w, h])))
        })
        .collect();
    let items = (shown.iter().flat_map(|(_, items)| items))
        .filter_map(|k| {
            let rect = rune::memo::window_layout(&keys.row(k))?;
            Some((k.clone(), Rect::from_xywh_f32(rect)))
        })
        .collect();
    Rects { lists, items }
}

/// The rects [`measure`] reads, from `elements`, which Rune lists from the last presented frame.
/// An element's `target` less its `scrolled` is where layout puts it in the window, and the
/// origin's `scrolled` is how far the row and what holds it are scrolled.
fn read<L, K>(keys: Keys, shown: &[(L, Vec<K>)], elements: &[ElementInfo]) -> Rects<L, K>
where
    L: Clone + Eq + Hash + Display,
    K: Clone + Eq + Hash + Display,
{
    let mut lists: HashMap<String, &L> = (shown.iter())
        .map(|(list, _)| (frame_key(keys, list), list))
        .collect();
    let mut items: HashMap<String, &K> = (shown.iter().flat_map(|(_, items)| items))
        .map(|k| (keys.row(k), k))
        .collect();
    let origin = keys.part("origin");
    let live = || elements.iter().filter(|e| !e.exiting);
    let [sx, sy] = live()
        .find(|e| e.key.as_deref() == Some(origin.as_str()))
        .map_or([0.0, 0.0], |e| e.scrolled);
    let mut rects = Rects {
        lists: HashMap::new(),
        items: HashMap::new(),
    };
    for e in live() {
        let Some(key) = e.key.as_deref() else {
            continue;
        };
        let [x, y, w, h] = e.target;
        if let Some(list) = lists.remove(key) {
            let rect = Rect::from_xywh_f32([x - sx, y - sy, w, h]);
            rects.lists.insert(list.clone(), rect);
        } else if let Some(item) = items.remove(key) {
            let [dx, dy] = e.scrolled;
            let rect = Rect::from_xywh_f32([x - dx, y - dy, w, h]);
            rects.items.insert(item.clone(), rect);
        }
    }
    rects
}

fn origin(keys: Keys) -> El {
    el().key(keys.part("origin"))
        .absolute(0.0, 0.0)
        .inert()
        .a11y_hidden()
}

fn frame(keys: Keys, list: &impl Display) -> El {
    el().key(frame_key(keys, list))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .a11y_hidden()
}

fn frame_key(keys: Keys, list: &impl Display) -> String {
    keys.part(&format!("list/{list}"))
}

fn handle_key(keys: Keys, key: &impl Display) -> String {
    keys.part(&format!("handle/{key}"))
}

fn words<L, K>(message: &Message<L, K>, label: &str, list: &str) -> String {
    let at = format!("{list}, position {} of {}", message.position, message.total);
    match message.kind {
        MessageKind::Grab => format!("Picked up {label}, {at}."),
        MessageKind::Move => format!("{label}, {at}."),
        MessageKind::Drop => format!("Dropped {label} in {at}."),
        MessageKind::Cancel => format!("Moved {label} back to {at}."),
    }
}
