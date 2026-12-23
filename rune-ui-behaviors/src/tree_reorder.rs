use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, col, el, row, text};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::reorder::MessageKind;
use ui_behaviors::tree_reorder::{Commit, Message, Nested, Outcome, Row, TreeReorder as Model};
use ui_behaviors::{Collection, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;
use crate::placed::{Placed, Places, at_places, floating, origin, read_placed};
use crate::reorder::places_from_elements;

/// A reorderable tree's state for the app to store. It holds the
/// [`ui_behaviors::TreeReorder`] and what the adapter keeps for a pointer drag.
pub struct TreeReorderState<K> {
    model: Model<K>,
    capture: Option<Capture<K>>,
    /// When focus left the item the keys held. The press that moved focus reaches its own handle
    /// next, at the same time, and starts no drag, as in vercel: the list moves under it.
    left_at: Option<f64>,
}

impl<K: Clone + Eq + Hash> TreeReorderState<K> {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model<K>) -> Self {
        TreeReorderState {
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

/// One row, for the kit's renderer.
#[non_exhaustive]
pub struct TreeReorderRowView<'a, K> {
    /// The row's key.
    pub key: &'a K,
    /// Its label, which names the row.
    pub label: Cow<'a, str>,
    /// Its level, from 1. Indent the row by it.
    pub level: usize,
    /// Whether the rows under it show, `None` for a row with no rows under it. Draw a chevron
    /// by it.
    pub expanded: Option<bool>,
    /// It can't be picked up. Other rows move past it.
    pub disabled: bool,
    /// It is picked up, by itself or as a row under the item picked up.
    pub moving: bool,
    /// A pointer drags it. It stays where it would drop, and a copy of the picked-up row follows
    /// the pointer.
    pub dragging: bool,
    /// This is the copy that follows the pointer, which takes no input and isn't read.
    pub preview: bool,
}

type RowRender<S, K> = Rc<dyn for<'a> Fn(&S, &TreeReorderRowView<'a, K>, El) -> El>;
type HandleRender<S, K> = Rc<dyn for<'a> Fn(&S, &TreeReorderRowView<'a, K>) -> El>;
type HandleWords<S, K> = Rc<dyn for<'a> Fn(&S, &TreeReorderRowView<'a, K>) -> String>;
type MessageWords<S, K> = Rc<dyn Fn(&S, &Message<K>, &str, Option<&str>) -> String>;
type OnMove<S, K> = Rc<dyn Fn(&mut S, &Commit<K>, &mut Tx) -> bool>;

/// A tree whose items the user moves before, after or into other items, over the rows `C` in
/// the app's root state `S`, its state a [`TreeReorderState`] the app stores. The rows are the
/// tree, each with its depth ([`Nested`]). The adapter shows the rows
/// [`ui_behaviors::TreeReorder::shown`] lists, and a drop hands the new rows to
/// [`TreeReorder::on_move`]. A cheap descriptor: build it where needed, in `view` and in a
/// handler.
///
/// The tree is a `tree` named by the app, and each row that shows a `treeitem` named by its
/// label, with its level, its place among its siblings and their count, and `expanded` when
/// rows are under it. A row under a collapsed row isn't built. The app owns which rows are
/// collapsed ([`Nested::collapsed`]) and draws what toggles them. Every `treeitem` is a child of
/// the tree, and no `group` holds a row's children, as in the [`Tree`](crate::Tree) adapter: a
/// row's nesting reads from its level, its place among its siblings and their count, which
/// ARIA allows for a tree.
///
/// The app may change its rows while an item is up. The move follows each change the view
/// shows, as [`ui_behaviors::TreeReorder::rebase`] says, and an item the app removes ends its
/// move for good. While an item is up or pressed, the tree holds an empty, inert element out of
/// the accessibility tree, keyed by every row's key and depth as the view drew them, whose
/// `on_mount` rebases the move on those rows when they change. A change no view shows, such as
/// one the app's own `on_mount` callbacks make and undo in one frame, leaves the move as it is.
///
/// Each row holds a handle, a `button` named "Reorder" and the row's label unless the app says
/// otherwise. Every handle is a Tab stop with real focus, and `ui-behaviors` owns its keys
/// ([`ui_behaviors::tree_reorder`]). Space or Enter picks the item up with the rows under it,
/// Up and Down move it among the rows that show, Home and End to either end, Right in a level
/// and Left out one (swapped right to left), Space or Enter drops it, Escape puts it back, and
/// Tab puts it back and moves on. Every other key is swallowed while an item is up. Focus stays
/// on the moved item's handle, with its ring, and a scroll area that holds the row scrolls just
/// far enough to show it, also when Escape puts it back. Before a pickup, Space or Enter with Alt,
/// ⌘ or Control picks nothing up and reaches the app. While an item is up, an arrow, Home or End
/// with one of them moves nothing, and Space, Enter, Escape and Tab with one do what they do
/// without it, as in vercel.
///
/// Focus that reaches anything outside the picked-up row, as a press on a field or another
/// row's handle takes it, puts the row back and stays where it went. The press on that
/// handle drags nothing, and an assistive Click on it picks up its own row. A pointer's drag
/// goes on wherever focus goes.
///
/// A press on the handle drags the item once the pointer travels 3 points. It goes after every
/// row whose middle the pointer passed, and one level in for every
/// [`ui_behaviors::TreeReorder::indent`] points the pointer went right of the press, left right
/// to left. A press on a handle focuses it, without the ring, as a browser's press focuses a
/// button. The rows stay in the tree where they would drop, painting
/// [`TreeReorderRowView::dragging`], and a copy of the picked-up row follows the pointer,
/// raised, inert and out of the accessibility tree. A release drops the item. Escape, a window
/// blur, a modal opening or the handle leaving the view cancel the drag, as Rune ends it with a
/// cancelled release. A press while a drag is still open cancels that drag first. Touch drags at
/// once. A drag scrolls a scroll area around the tree, or the tree itself, once the app [turns
/// that on](crate#scrolling-while-dragging).
///
/// What a reader hears at each step is said assertively: "Picked up Site, level 2 in Projects,
/// position 1 of 2.", "Site, level 2 in Projects, position 2 of 2.", "Dropped Site at level 2
/// in Projects, position 2 of 2." and "Moved Site back to level 2 in Projects, position 1 of
/// 2.", vercel's words, with no "in" part at the top level, which [`TreeReorder::message`]
/// replaces. A drop the app refuses says the item moved back.
///
/// Each row's element key is `scope/row/` followed by its key's `Display` text, and its handle's
/// `scope/handle/` followed by it, as in every adapter in this crate. Keys must display uniquely.
///
/// An assistive Click on a handle focuses it, with the ring, and does what Space does, so the
/// arrows then move the item it picked up. A disabled row's handle reads as disabled and stays a
/// Tab stop.
///
/// The handle takes `on_key`, `on_drag`, `on_press`, `aria_disabled`, `focus_return` and the
/// grab cursor. The row takes `level`, `position_in_set` and `expanded`. The kit's looks set none
/// of those. The row also adds to `on_focus_within_change`, after a handler the kit's look gave
/// it.
///
/// Where this differs from vercel:
///
/// - The keys and the drag are on a handle `button` in each `treeitem`, as the [`Reorder`]
///   adapter's are. Vercel's example makes the whole row the one focus target with roving focus
///   and drags it from anywhere on the row, which this adapter doesn't build.
/// - A drop that puts the item under a collapsed row hides it with the rows under that row, and
///   Rune hands focus to the next handle in the tree, else the one before it. Vercel leaves what
///   renders to the app. An app that keeps the item in view expands its new parent in
///   [`TreeReorder::on_move`].
/// - The copy that follows the pointer is the kit's look of the picked-up row built again, in
///   an inert element of no size at the tree's top left corner, keyed `scope/origin`, so the
///   tree's clip clips it. Vercel's `preview` clones the element into the top layer. The copy is
///   raised, so on the page it stacks under every popup the window's [`Layer`](crate::Layer)
///   mounts. In a popup it stacks over them all.
/// - Vercel's drag with a `preview` scrolls near a scroll area's edge unless the app opts out.
///   Here the app turns that on.
/// - A key that moves the item scrolls it into view, and so does Escape. Vercel's code scrolls
///   for a drag only.
/// - A press on blank space takes focus from the handle and leaves the row up, as in vercel.
///   Vercel then puts it back once focus reaches any control. Rune tells an element where focus
///   went only as focus leaves it or enters it, so here the row waits for focus to reach
///   another row of the tree.
/// - A row that focus left glides back with Rune's layout motion, where Escape and Tab put it
///   back at once, as vercel does each time. Rune lets no focus handler ask for that.
/// - A release away from the last move reaches the drag as a move to that point, then the
///   release, as in the [`Reorder`] adapter.
///
/// [`Reorder`]: crate::Reorder
pub struct TreeReorder<S, C: Nested + ?Sized> {
    wiring: Wiring<S, C>,
    row: RowRender<S, C::Key>,
    handle: HandleRender<S, C::Key>,
    handle_label: HandleWords<S, C::Key>,
}

struct Wiring<S, C: Nested + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, TreeReorderState<C::Key>>,
    on_move: Option<OnMove<S, C::Key>>,
    message: MessageWords<S, C::Key>,
}

impl<S, C: Nested + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            on_move: self.on_move.clone(),
            message: self.message.clone(),
        }
    }
}

impl<S: 'static, C> TreeReorder<S, C>
where
    C: Nested + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the tree and prefixes its rows' and handles' keys; unique in the window. A
    /// debug build panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or
    /// `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, TreeReorderState<C::Key>>) -> Self {
        TreeReorder {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                on_move: None,
                message: Rc::new(|_, message, label, parent| words(message, label, parent)),
            },
            row: Rc::new(|_, view, handle| {
                row()
                    .center_y()
                    .gap(8.0)
                    .pl(16.0 * view.level.saturating_sub(1) as f32)
                    .child(handle)
                    .child(text(view.label.to_string()))
            }),
            handle: Rc::new(|_, _| el().size(16.0, 16.0)),
            handle_label: Rc::new(|_, row| format!("Reorder {}", row.label)),
        }
    }

    /// The kit's look for one row, around `handle`, the handle the adapter built, which it
    /// places. It indents the row by [`TreeReorderRowView::level`] and paints
    /// [`TreeReorderRowView::expanded`], [`TreeReorderRowView::moving`],
    /// [`TreeReorderRowView::dragging`] and [`TreeReorderRowView::disabled`]. The copy that
    /// follows the pointer is this look too, with [`TreeReorderRowView::preview`]. Default: the
    /// row indented 16 points a level, the handle, then the label as text.
    pub fn row(
        mut self,
        render: impl for<'a> Fn(&S, &TreeReorderRowView<'a, C::Key>, El) -> El + 'static,
    ) -> Self {
        self.row = Rc::new(render);
        self
    }

    /// The kit's look for one row's handle. Default: an empty 16-point square.
    pub fn handle(
        mut self,
        render: impl for<'a> Fn(&S, &TreeReorderRowView<'a, C::Key>) -> El + 'static,
    ) -> Self {
        self.handle = Rc::new(render);
        self
    }

    /// Each handle's accessible name. Default: "Reorder" and the row's label.
    pub fn handle_label(
        mut self,
        words: impl for<'a> Fn(&S, &TreeReorderRowView<'a, C::Key>) -> String + 'static,
    ) -> Self {
        self.handle_label = Rc::new(words);
        self
    }

    /// The words a reader hears for `message`, with `label` the picked-up item's label and
    /// `parent` its parent's, `None` at the top level. Default: vercel's English, as
    /// [`TreeReorder`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<C::Key>, &str, Option<&str>) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with the new rows when a drop changes them, with the item that moved, its new
    /// parent and place, and why. The app changes its rows to [`Commit::rows`] and returns
    /// `true`, or keeps them and returns `false`, which a reader hears as the item moving back.
    /// Without it, nothing moves.
    pub fn on_move(
        mut self,
        on_move: impl Fn(&mut S, &Commit<C::Key>, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.on_move = Some(Rc::new(on_move));
        self
    }

    /// The tree named `name`, holding the rows that show in the order to show. `dir` is the
    /// window's layout direction, which lays the tree out and reads its arrows and a drag's
    /// sideways travel. `cx` pins `S` to the view's root state.
    ///
    /// A build with no item up or pressed reads no layout, so scrolling runs no view, and costs
    /// O(n) in the rows.
    ///
    /// A press reads, once, the tree's rect with `Tx::read_layout` and every element of the
    /// last presented frame with `Tx::read_elements`, and places each row in the window from
    /// the tree's rect, as `rune::memo::window_layout` does, in a popover a scroll flipped too.
    /// Rune runs both reads after the press's handler and before the next input's, so a press, a
    /// move and a release that reach the adapter before the next frame drop the item where the
    /// pointer was. The read places no row when it can't place every row exactly: when no
    /// element keyed `scope` holds the tree, or when the tree or a scroll area in it draws under
    /// a scale other than 1 and has scrolled a row. A row's own scale doesn't stop it. A move
    /// then waits for a build to read the rects, so a drag that ends before the next frame
    /// commits nothing. The kit's look doesn't anchor a row apart from the tree with
    /// `El::anchored`, which the read can't see. It costs O(n) in the rows, and Rune lists every
    /// element in the window once and scans them once for the tree's key.
    ///
    /// While an item is picked up or pressed, every build reads each row's rect with
    /// `rune::memo::window_layout`, so the view runs again when a row moves or the tree scrolls.
    /// Rune answers a read it hasn't seen before from the last frame, so a press runs the view
    /// once. A build also copies the key of every row that shows into the rects it
    /// reads, and every row's key and depth into the element that rebases the move, and keys
    /// that element by a hash of them. The cost is O(n) in the rows per build.
    ///
    /// A pointer move hit-tests the rows with the rects of the last read: the read of the build
    /// that made the move's handler, else the press's. Until a build reads them again, a row the
    /// app kept showing stays at the rect it was drawn at, and one the app added or showed has
    /// none. Only the drag's own moves change places: the moving rows take the drawn places they
    /// hold now, and the rows they passed shift into the places they left. So a move in a frame
    /// with no new layout finds the rows where the moves before it in that frame put them,
    /// exactly for rows of one height. A move costs O(n) in the rows.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str, dir: LayoutDirection) -> El {
        let (rows, state) = (self.wiring.lens.read)(s);
        let shown = state.model.shown(rows);
        let keys = self.wiring.keys;
        let measured = state.model.is_active();
        let index: HashMap<C::Key, usize> = (0..rows.len()).map(|i| (rows.key(i), i)).collect();
        let rects: Option<Places<C::Key>> = measured.then(|| {
            let drawn = shown.iter().filter(|line| index.contains_key(&line.key));
            let read = drawn.map(|line| {
                let rect = rune::memo::window_layout(&keys.row(&line.key));
                (line.key.clone(), rect.map(Rect::from_xywh_f32))
            });
            Rc::new(read.collect())
        });
        let mut items = Vec::with_capacity(shown.len() + 1);
        for line in &shown {
            let Some(&at) = index.get(&line.key) else {
                continue;
            };
            let view = TreeReorderRowView {
                key: &line.key,
                label: rows.label(at),
                level: line.level,
                expanded: line.expanded,
                disabled: rows.disabled(at),
                moving: line.moving,
                dragging: line.dragging,
                preview: false,
            };
            let handle = self.handle_element(s, &view, dir, &rects);
            let wiring = self.wiring.clone();
            let mut item = (self.row)(s, &view, handle)
                .key(keys.row(view.key))
                .role("treeitem")
                .label(view.label.to_string())
                .level(line.level as u32)
                .position_in_set(line.position, line.set_size)
                .chain_on_focus_within_change(move |s: &mut S, _, tx: &mut Tx| {
                    wiring.focus_moved(s, tx)
                });
            if let Some(open) = line.expanded {
                item = item.expanded(open);
            }
            items.push(item);
        }
        let mut tree = col()
            .key(keys.owner())
            .role("tree")
            .label(name)
            .dir(rune_dir(dir))
            .children(items);
        if measured {
            let copy = self.preview(s, state, &index);
            tree = tree
                .child(origin(keys).children(copy))
                .child(self.rebaser(rows));
        }
        tree
    }

    /// Rune runs an element's `on_mount` once per key, in the frame it mounts and before
    /// drawing, so a key made from the rows mounts it again in the frame they change. It runs in
    /// tree order with the app's own `on_mount` callbacks, which may change the rows before it
    /// and change them back after it, so it rebases on the rows this build drew.
    fn rebaser(&self, rows: &C) -> El {
        let drawn = Drawn(
            (0..rows.len())
                .map(|i| Row {
                    key: rows.key(i),
                    depth: rows.depth(i),
                })
                .collect(),
        );
        let mut hasher = DefaultHasher::new();
        drawn.0.hash(&mut hasher);
        let lens = self.wiring.lens;
        el().key(
            self.wiring
                .keys
                .part(&format!("rebase/{:016x}", hasher.finish())),
        )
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

    fn handle_element(
        &self,
        s: &S,
        view: &TreeReorderRowView<'_, C::Key>,
        dir: LayoutDirection,
        rects: &Option<Places<C::Key>>,
    ) -> El {
        let handle_key = handle_key(self.wiring.keys, view.key);
        let (on_key, on) = (self.wiring.clone(), view.key.clone());
        let drag = {
            let (wiring, on, rects) = (self.wiring.clone(), view.key.clone(), rects.clone());
            move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                wiring.drag(s, &on, d, tx, dir, rects.as_ref())
            }
        };
        let handle = (self.handle)(s, view)
            .key(handle_key.clone())
            .role("button")
            .label((self.handle_label)(s, view))
            .focusable(true)
            .focus_return(handle_key)
            .cursor(Cursor::Grab)
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx, dir),
            ))
            .on_drag(drag)
            .touch_drags_at_once();
        match view.disabled {
            true => handle.aria_disabled(true),
            false => {
                let (wiring, on) = (self.wiring.clone(), view.key.clone());
                handle.on_press(move |s: &mut S, tx: &mut Tx| {
                    if tx.press_point().is_none() && !tx.by_keys() {
                        wiring.assistive_click(s, &on, tx, dir);
                    }
                })
            }
        }
    }

    fn preview(
        &self,
        s: &S,
        state: &TreeReorderState<C::Key>,
        index: &HashMap<C::Key, usize>,
    ) -> Option<El> {
        let (rows, _) = (self.wiring.lens.read)(s);
        let capture = state.capture.as_ref()?;
        let start = capture.start_rect?;
        let moving = state.model.moving(rows).filter(|m| m.pointer)?;
        let &at = index.get(&moving.key)?;
        let head = moving.rows.iter().find(|r| r.key == moving.key)?;
        let view = TreeReorderRowView {
            key: &moving.key,
            label: rows.label(at),
            level: head.depth + 1,
            expanded: None,
            disabled: false,
            moving: false,
            dragging: false,
            preview: true,
        };
        let copy = (self.row)(s, &view, (self.handle)(s, &view));
        floating(self.wiring.keys, copy, start, capture.travel)
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Nested + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn key(
        &self,
        s: &mut S,
        on: &C::Key,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            let (rows, state) = (self.lens.read)(s);
            return state.model.moving(rows).is_some();
        };
        self.key_press(s, on, &press, tx, dir)
    }

    fn assistive_click(&self, s: &mut S, on: &C::Key, tx: &mut Tx, dir: LayoutDirection) {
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
        self.key_press(s, on, &space, tx, dir);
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
    ) -> bool {
        let (rows, state) = (self.lens.split)(s);
        let out = state.model.on_key(rows, on, press, dir);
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
                let shown = state.model.shown(rows);
                let block: HashSet<&C::Key> = (shown.iter())
                    .filter(|line| line.moving)
                    .map(|line| &line.key)
                    .collect();
                let order = shown.iter().map(|line| &line.key);
                let now = at_places(order, |k| block.contains(k), &places);
                let rect = |k: &C::Key| now.get(k).copied();
                if let Some(capture) = state.capture.as_mut() {
                    capture.travel = [d.dx, d.dy];
                    capture.start_rect = capture.start_rect.or_else(|| rect(on));
                }
                let out = state.model.drag_to(rows, id, at, dir, rect);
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
            let took = match &self.on_move {
                Some(on_move) => on_move(s, &commit, tx),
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
        let label = |key: &C::Key| match rows.index_of(key) {
            Some(at) => rows.label(at).into_owned(),
            None => key.to_string(),
        };
        let parent = message.parent.as_ref().map(label);
        let words = (self.message)(s, message, &label(&message.key), parent.as_deref());
        tx.announce(words, LiveRegion::Assertive);
    }
}

/// The rows a build drew, as every row's key and depth, which is all
/// [`ui_behaviors::TreeReorder::rebase`] reads of them.
struct Drawn<K>(Vec<Row<K>>);

impl<K: Clone + Eq + Hash + Debug> Collection for Drawn<K> {
    type Key = K;

    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, index: usize) -> K {
        self.0[index].key.clone()
    }

    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("")
    }
}

impl<K: Clone + Eq + Hash + Debug> Nested for Drawn<K> {
    fn depth(&self, index: usize) -> usize {
        self.0[index].depth
    }
}

fn handle_key(keys: Keys, key: &impl Display) -> String {
    keys.part(&format!("handle/{key}"))
}

fn words<K>(message: &Message<K>, label: &str, parent: Option<&str>) -> String {
    let within = parent.map(|p| format!(" in {p}")).unwrap_or_default();
    let at = format!(
        "level {}{within}, position {} of {}",
        message.level, message.position, message.total
    );
    match message.kind {
        MessageKind::Grab => format!("Picked up {label}, {at}."),
        MessageKind::Move => format!("{label}, {at}."),
        MessageKind::Drop => format!("Dropped {label} at {at}."),
        MessageKind::Cancel => format!("Moved {label} back to {at}."),
    }
}
