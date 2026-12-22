use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, col, el, row, text};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::reorder::MessageKind;
use ui_behaviors::transfer::{Change, ItemKey, Lists, Message, Outcome};
use ui_behaviors::{Collection, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;
use crate::placed::{Placed, at_places, floating, origin, origin_key, read_placed};

type Model<L, K> = ui_behaviors::Transfer<L, K>;

/// The state of lists the user moves items between, for the app to store. It holds the
/// [`ui_behaviors::Transfer`] and what the adapter keeps for a pointer drag.
pub struct TransferState<L, K> {
    model: Model<L, K>,
    capture: Option<Capture<L, K>>,
    /// When focus left the item the keys held. The press that moved focus reaches its own handle
    /// next, at the same time, and starts no drag, as in vercel: the list moves under it.
    left_at: Option<f64>,
}

impl<L: Clone + Eq + Hash, K: Clone + Eq + Hash> TransferState<L, K> {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model<L, K>) -> Self {
        TransferState {
            model,
            capture: None,
            left_at: None,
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
    press_rects: Option<Rc<Rects<L, K>>>,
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
    /// It is picked up, by itself or with its group.
    pub moving: bool,
    /// How many items move together while it is picked up, it included, else 1. A kit can badge
    /// the copy that follows the pointer with it, as vercel's `--drag-count` does.
    pub count: usize,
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
type Group<S, K> = Rc<dyn Fn(&S, &K) -> Vec<K>>;
type OnTransfer<S, L, K> = Rc<dyn Fn(&mut S, Change<L, K>, &mut Tx) -> bool>;

struct Rects<L, K> {
    lists: HashMap<L, Rect>,
    items: HashMap<L, Vec<(K, Option<Rect>)>>,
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
/// list it moved to, and a scroll area that holds the item scrolls just far enough to show it,
/// also when Escape puts it back. Left or Right with Alt, ⌘ or Control moves nothing, and before a
/// pickup a key with one of them reaches the app.
///
/// Focus that reaches anything outside the picked-up item, as a press on a field or another
/// item's handle takes it, puts the item back and stays where it went. The press on that
/// handle drags nothing, and an assistive Click on it picks up its own item. A pointer's drag
/// goes on wherever focus goes.
///
/// A press on the handle drags the item once the pointer travels 3 points, and focuses the
/// handle, without the ring, as a browser's press focuses a button. The item goes to the list
/// under the pointer, else the nearest one, painting [`TransferItemView::dragging`], and a copy
/// of it follows the pointer, raised, inert and out of the accessibility tree. Focus follows the
/// handle into the list it moves to. A release drops the item. Escape, a window blur, a modal
/// opening or the item leaving the view cancel the drag, as Rune ends it with a cancelled
/// release. A press while a drag is still open cancels that drag first. Touch drags at once. A
/// drag scrolls a scroll area around the lists, the row of lists or a list, once the app [turns
/// that on](crate#scrolling-while-dragging).
///
/// A group, such as the selection, moves with the item picked up ([`Transfer::group`]). Its items
/// gather from every list into one block where the item is, in the app's order, and move as one,
/// as [`ui_behaviors::transfer`] says. Each paints [`TransferItemView::moving`], and focus stays on
/// the handle that picked them up.
///
/// What a reader hears at each step is said assertively: "Picked up Boots, Closet, position 2
/// of 3.", "Boots, Bag, position 3 of 3.", "Dropped Boots in Bag, position 3 of 3." and "Moved
/// Boots back to Closet, position 2 of 3.", with "3 items" for the name when 3 items move
/// together, vercel's words, which [`Transfer::message`] replaces. A drop the app refuses says
/// the item moved back.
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
/// what holds it are scrolled, and holds the copy that follows the pointer.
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
/// grab cursor. The item takes `position_in_set`. The kit's looks set none of those. The item also
/// adds to `on_focus_within_change`, after a handler the kit's look gave it.
///
/// Where this differs from vercel:
///
/// - The keys are on a handle `button` in a `list`, as the [`Reorder`](crate::Reorder) adapter
///   has them. Vercel's examples make the whole item the one focus target, an `option` in a
///   `listbox` with roving focus, and drag it from anywhere on it.
/// - The copy that follows the pointer is the kit's look built again, inside the row of lists, so
///   the row's clip clips it. Vercel clones the element into the top layer. The copy is raised,
///   so on the page it stacks under every popup the window's [`Layer`](crate::Layer) mounts and
///   over one the app draws without it. In a popup it stacks over them all.
/// - Vercel's drag scrolls near a scroll area's edge unless the app opts out. Here the app turns
///   that on.
/// - A key that moves the item scrolls it into view, and so does Escape. Vercel's code scrolls
///   for a drag only.
/// - A press on blank space takes focus from the handle and leaves the item up, as in vercel.
///   Vercel then puts it back once focus reaches any control. Rune tells an element where focus
///   went only as focus leaves it or enters it, so here the item waits for focus to reach
///   another item of the lists.
/// - An item that focus left glides back with Rune's layout motion, where Escape and Tab put it
///   back at once, as vercel does each time. Rune lets no focus handler ask for that.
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
    group: Option<Group<S, ItemKey<C>>>,
    message: MessageWords<S, C::List, ItemKey<C>>,
}

impl<S, C: Lists + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            transfer: self.transfer.clone(),
            group: self.group.clone(),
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
                group: None,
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

    /// What moves with an item picked up, such as the selection when it holds the item. Read
    /// once, at the pickup, with the [`TransferState`] in `S` as it was before the key or the
    /// pointer move that picks the item up, a pending press included. Default: the item alone.
    /// Items that are disabled, or that the picked-up item's list doesn't take, stay behind.
    pub fn group(mut self, group: impl Fn(&S, &ItemKey<C>) -> Vec<ItemKey<C>> + 'static) -> Self {
        self.wiring.group = Some(Rc::new(group));
        self
    }

    /// The words a reader hears for `message`, with the picked-up item's label and the label of
    /// the list it names. Default: vercel's English, as [`Transfer`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<C::List, ItemKey<C>>, &str, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with what a drop changes: every list's items in their new order, the picked-up
    /// item, the list it left and the one it joined, every item that moved with the list it left,
    /// and why. The app moves its items to it and returns `true`, or keeps them and returns
    /// `false`, which a reader hears as the items moving back. Without it, nothing moves.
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
    /// A press reads, once, the row's rect with `Tx::read_layout` and every element of the last
    /// presented frame with `Tx::read_elements`, and places each item and each list's frame in
    /// the window from the row's rect, as the build's reads do, in a popover a scroll flipped
    /// too. Rune runs both reads after the press's handler and before the next input's, so a
    /// press, a move and a release that reach the adapter before the next frame drop the item
    /// where the pointer was. The read places nothing when it can't place every item and list
    /// exactly: when no element keyed `scope` holds the row, or when the row or a scroll area in
    /// it draws under a scale other than 1 and has scrolled an item or a list. An item's own
    /// scale doesn't stop it. A move then waits for a build to read the rects, so a drag that
    /// ends before the next frame commits nothing. The kit's looks don't anchor an item or a list
    /// apart from the row with `El::anchored`, which the read can't see. It costs O(n) in the
    /// items, and Rune lists every element in the window once and scans them once for the row's
    /// key.
    ///
    /// While an item is up or pressed, every build reads each item's rect with
    /// `rune::memo::window_layout`, each list's frame with `rune::memo::layout` and the row's
    /// scroll with both, so the view runs again when an item moves or a list or the row scrolls.
    /// Rune answers a read it hasn't seen before from the last frame, so a press runs the view
    /// once. Rune notes each such read after scanning the reads the build noted before it, so a
    /// build costs O(n²) in the items of every list. It also copies every item's key into the rects
    /// it reads, and hashes every list's key and items' keys to key the element that rebases the
    /// move.
    ///
    /// A pointer move hit-tests the items with the rects of the last read: the read of the build
    /// that made the move's handler, else the press's. Until a build reads them again, an item
    /// the app kept in its list stays at the rect it was drawn at, and one the app added or moved
    /// to another list has none. Only the drag's own moves change places: the moving item takes
    /// the drawn place it holds now in its list, and the items it passed shift into the places
    /// it left. So a move in a frame with no new layout finds the items where the moves before it
    /// in that frame put them, exactly for items of one size. An item past the last place its
    /// list drew has no rect until a build reads one. A move costs O(n) in the items of every
    /// list.
    pub fn view(&self, s: &S, _cx: &Cx<S>, dir: LayoutDirection) -> El {
        let (lists, state) = (self.wiring.lens.read)(s);
        let moving = state.model.moving(lists);
        let shown = state.model.shown(lists);
        let keys = self.wiring.keys;
        let places = places(lists);
        let rects = (state.model.is_active())
            .then(|| Rc::new(measure(keys, &shown, |k| places.contains_key(k))));
        let block: HashSet<&ItemKey<C>> = moving.iter().flat_map(|m| &m.keys).collect();
        let pointer = moving.as_ref().is_some_and(|m| m.pointer);
        let mut built = Vec::with_capacity(shown.len());
        for (at, (list, items)) in shown.iter().enumerate() {
            let mut children = Vec::with_capacity(items.len() + 1);
            children.push(frame(keys, list));
            for (position, key) in items.iter().enumerate() {
                let Some(&(home, row)) = places.get(key) else {
                    continue;
                };
                let moves = block.contains(key);
                let view = TransferItemView {
                    key,
                    list,
                    label: lists.items(home).label(row),
                    position,
                    disabled: lists.items(home).disabled(row),
                    moving: moves,
                    count: if moves { block.len() } else { 1 },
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
        let copy = self.preview(s, state, &places, &shown);
        let mut board = (row().key(keys.owner()).dir(rune_dir(dir)))
            .children(built)
            .child(origin(keys).children(copy));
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
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx, dir),
            ));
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
                handle.on_press(move |s: &mut S, tx: &mut Tx| {
                    if tx.press_point().is_none() && !tx.by_keys() {
                        wiring.assistive_click(s, &on, tx, dir);
                    }
                })
            }
        };
        let wiring = self.wiring.clone();
        (self.item)(s, view, handle)
            .key(keys.row(view.key))
            .role("listitem")
            .label(view.label.to_string())
            .position_in_set(view.position + 1, total)
            .chain_on_focus_within_change(move |s: &mut S, _, tx: &mut Tx| {
                wiring.focus_moved(s, tx)
            })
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
            count: moving.keys.len(),
            dragging: false,
            preview: true,
        };
        let copy = (self.item)(s, &view, (self.handle)(s, &view));
        floating(self.wiring.keys, copy, start, capture.travel)
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Lists + ?Sized + 'static,
    C::List: Display + 'static,
    ItemKey<C>: Display + 'static,
{
    fn group_of(&self, s: &S, on: &ItemKey<C>) -> Vec<ItemKey<C>> {
        self.group
            .as_ref()
            .map(|group| group(s, on))
            .unwrap_or_default()
    }

    /// The app's callbacks that `step` runs read `s` with the model as it was before the step,
    /// and a panic in one leaves it so.
    fn with_model<R>(
        &self,
        s: &mut S,
        step: impl FnOnce(&mut Model<C::List, ItemKey<C>>, &C, &S) -> R,
    ) -> R {
        let (lists, state) = (self.lens.read)(s);
        let mut model = state.model.clone();
        let out = step(&mut model, lists, s);
        (self.lens.split)(s).1.model = model;
        out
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
        let (lists, state) = (self.lens.split)(s);
        if state.model.moving(lists).is_some_and(|m| m.key != *on) {
            let out = state.model.focus_left(lists);
            self.carry(s, out, tx);
        }
        let space = KeyPress {
            key: KeyName::Space,
            mods: Mods::NONE,
            repeat: false,
            now: tx.clock(),
        };
        self.key_press(s, on, &space, tx, dir);
    }

    /// Puts the item the keys hold back once focus is on an element outside it. Focus that went
    /// nowhere leaves it up, and so does a step that moves the item to another place in the view,
    /// whose handle has focus again by the time Rune says focus left.
    fn focus_moved(&self, s: &mut S, tx: &mut Tx) {
        let (lists, state) = (self.lens.split)(s);
        let held = state.model.moving(lists).filter(|m| !m.pointer);
        let left = held
            .is_some_and(|m| tx.focused().is_some() && !tx.focus_within(&self.keys.row(&m.key)));
        if !left {
            return tx.live_only();
        }
        state.left_at = Some(tx.clock());
        let out = state.model.focus_left(lists);
        self.carry(s, out, tx);
    }

    fn key_press(
        &self,
        s: &mut S,
        on: &ItemKey<C>,
        press: &KeyPress<'_>,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let out = self.with_model(s, |model, lists, s| {
            model.on_key(lists, on, press, dir, |k| self.group_of(s, k))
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
        on: &ItemKey<C>,
        d: &Drag,
        tx: &mut Tx,
        build_rects: Option<&Rc<Rects<C::List, ItemKey<C>>>>,
    ) {
        let at = Point::from_f32(d.window_point());
        let (lists, state) = (self.lens.split)(s);
        match d.phase {
            Phase::Down if state.left_at.take() == Some(tx.clock()) => {}
            Phase::Down => {
                let pressed = self.with_model(s, |model, lists, _| model.press(lists, on, at));
                (self.lens.split)(s).1.capture = pressed.id.map(|id| Capture {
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
                let (id, rects) = match &state.capture {
                    Some(c) if c.key == *on => (c.id, build_rects.or(c.press_rects.as_ref())),
                    _ => return,
                };
                let Some(rects) = rects.cloned() else {
                    return;
                };
                let (shown, block) = match state.model.moving(lists) {
                    Some(moving) => (moving.lists, moving.keys),
                    None => (state.model.shown(lists), Vec::new()),
                };
                let block: HashSet<&ItemKey<C>> = block.iter().collect();
                let moved = |k: &ItemKey<C>| block.contains(k);
                let now: HashMap<&ItemKey<C>, Rect> = (shown.iter())
                    .flat_map(|(list, items)| {
                        let places = rects.items.get(list).map_or(&[][..], Vec::as_slice);
                        at_places(items, moved, places)
                    })
                    .collect();
                let list_rect = |l: &C::List| rects.lists.get(l).copied();
                let item_rect = |k: &ItemKey<C>| now.get(k).copied();
                let out = self.with_model(s, |model, lists, s| {
                    let group = |k: &ItemKey<C>| self.group_of(s, k);
                    model.drag_to(lists, id, at, list_rect, item_rect, group)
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
                let out = self.with_model(s, |model, lists, _| model.end(lists, capture.id, end));
                self.carry(s, out, tx);
            }
        }
    }

    fn schedule_rect_store(&self, id: DragId, tx: &mut Tx) {
        let (lens, keys) = (self.lens, self.keys);
        read_placed(tx, keys.owner(), move |s: &mut S, placed: &Placed<'_>| {
            let (lists, state) = (lens.split)(s);
            let shown = state.model.shown(lists);
            if let Some(capture) = state.capture.as_mut().filter(|c| c.id == id) {
                capture.press_rects = places_from_elements(keys, &shown, placed).map(Rc::new);
            }
        });
    }

    fn carry(&self, s: &mut S, out: Outcome<C::List, ItemKey<C>>, tx: &mut Tx) -> bool {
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

fn measure<L, K>(keys: Keys, shown: &[(L, Vec<K>)], drawn: impl Fn(&K) -> bool) -> Rects<L, K>
where
    L: Clone + Eq + Hash + Display,
    K: Clone + Display,
{
    let origin = origin_key(keys);
    let scrolled = rune::memo::window_layout(&origin).zip(rune::memo::layout(&origin));
    let [dx, dy] = scrolled.map_or([0.0, 0.0], |(at, laid)| [at[0] - laid[0], at[1] - laid[1]]);
    let lists = (shown.iter())
        .filter_map(|(list, _)| {
            let [x, y, w, h] = rune::memo::layout(&frame_key(keys, list))?;
            Some((list.clone(), Rect::from_xywh_f32([x + dx, y + dy, w, h])))
        })
        .collect();
    let items = (shown.iter())
        .map(|(list, items)| {
            let read = (items.iter().filter(|k| drawn(k))).map(|k| {
                let rect = rune::memo::window_layout(&keys.row(k));
                (k.clone(), rect.map(Rect::from_xywh_f32))
            });
            (list.clone(), read.collect())
        })
        .collect();
    Rects { lists, items }
}

/// The rects [`measure`] reads, of every list and item the last presented frame drew, as
/// [`Placed::window`] gives them, each list's items keyed and in the order it drew them. A list's
/// frame is placed as the origin's scrolls carry it. `None` when it gives none for one of them,
/// so a move measures nothing rather than a place the pointer isn't over.
fn places_from_elements<L, K>(
    keys: Keys,
    shown: &[(L, Vec<K>)],
    placed: &Placed<'_>,
) -> Option<Rects<L, K>>
where
    L: Clone + Eq + Hash + Display,
    K: Clone + Display,
{
    let mut lists: HashMap<String, &L> = (shown.iter())
        .map(|(list, _)| (frame_key(keys, list), list))
        .collect();
    let mut items: HashMap<String, &K> = (shown.iter().flat_map(|(_, items)| items))
        .map(|k| (keys.row(k), k))
        .collect();
    let origin = origin_key(keys);
    let live = || placed.elements.iter().filter(|e| !e.exiting);
    let origin = live().find(|e| e.key.as_deref() == Some(origin.as_str()))?;
    let mut rects = Rects {
        lists: HashMap::new(),
        items: HashMap::new(),
    };
    let mut drawing = None;
    for e in live() {
        let Some(key) = e.key.as_deref() else {
            continue;
        };
        if let Some(list) = lists.remove(key) {
            let rect = placed.window_scrolled_as(e, origin)?;
            rects.lists.insert(list.clone(), rect);
            drawing = Some(list);
        } else if let Some(item) = items.remove(key) {
            let rect = placed.window(e)?;
            let places = rects.items.entry(drawing?.clone()).or_default();
            places.push((item.clone(), Some(rect)));
        }
    }
    Some(rects)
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
    let label = match message.count {
        0 | 1 => label.to_owned(),
        count => format!("{count} items"),
    };
    match message.kind {
        MessageKind::Grab => format!("Picked up {label}, {at}."),
        MessageKind::Move => format!("{label}, {at}."),
        MessageKind::Drop => format!("Dropped {label} in {at}."),
        MessageKind::Cancel => format!("Moved {label} back to {at}."),
    }
}
