//! Reordering a list or a grid, as vercel's `createReorder`
//! (`packages/core/src/foundation/drag-and-drop/reorder.ts`). An item picked up with the
//! keyboard or dragged with a pointer moves through a draft order, which the host renders as it
//! moves. Only the drop hands the new order to the app, as one [`Commit`]. A group, such as the
//! selection, moves with the item as one block.
//!
//! No WAI-ARIA pattern covers reordering. The keys follow vercel, which follows what sortable
//! lists commonly use:
//!
//! - Space or Enter picks an item up. A disabled item can't be picked up, and others move past
//!   it.
//! - While an item is up, the arrows along the list move it one place, Home and End move it to
//!   either end, and in a grid Up and Down move it a row. A row up from the first row or down
//!   from the last stays put. Space or Enter drops it, Escape puts it back, and Tab puts it back
//!   and lets focus move on, as does focus that goes anywhere else ([`Reorder::focus_left`]).
//!   Every other key is swallowed while an item is up.
//! - A press drags an item once the pointer travels [`THRESHOLD`] points, so a click stays a
//!   click. The item goes after every other item whose middle the pointer passed
//!   ([`drop_index`], [`grid_drop_index`]). A release drops it, and a cancel puts it back.
//!
//! What a reader hears at each step is a [`Message`]. The host words it, as vercel's
//! `reorderMessage` does in English, and says it assertively.
//!
//! The app owns the order, which is its rows in display order. The reorder keeps keys only and
//! reads the rows on every call. Rows the app changes mid-move rebase the move. An item the app
//! removes leaves the draft, an item the app adds joins it, and a block the user moved keeps as
//! many items before it as it followed there that the rows still hold. Each call that takes
//! `&mut self` rebases first and keeps the result. [`Reorder::moving`] and [`Reorder::order`]
//! rebase what they return and keep nothing, so a host that renders rows the app changed calls
//! [`Reorder::rebase`] then. A picked-up item the app removes ends the move at the rebase that
//! finds it gone, and the item put back starts no move.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Reorder::order`] gives the order to render. A drop hands the
//!   app a [`Commit`] at once, and the draft ends there. Vercel keeps the draft until a
//!   controlled value arrives (`settleDraft`), since its owner applies the value later. A host
//!   here applies the commit in the same call.
//! - A move rebases at the next call that keeps it. Two changes to the rows between such calls
//!   rebase as one, where vercel rebases at each change.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - Hit testing reads the rects the host passes for each item, as the host last laid them out.
//!   Vercel reads each bound element's `getBoundingClientRect`. A grid's columns come from the
//!   host too ([`columns_of`]).
//! - An item with no rect, such as one the host didn't build, takes no part: the block goes
//!   after every item with a rect the pointer passed and before every other one, and keeps its
//!   place among the items with no rect between them. Vercel counts only its bound items, and
//!   moves the block by that count in the whole order.
//! - A pickup gathers a group before its first hit test, as vercel's does. The host laid the
//!   items out before the gather, so that test reads each item in the rect of the place the
//!   gathered order puts it, which is exact when the items are the same size. Vercel's list
//!   renders the gathered order before it reads the rects.
//! - The host handles the pointer's events, such as capture, the click a release sends, pointer
//!   types, buttons and an event already handled. Escape ends a drag through [`Reorder::end`] with
//!   [`DragEnd::Cancel`]. A press while a drag is still open cancels that drag first, as
//!   vercel's drag session does for a release it missed. A press while the keyboard holds an
//!   item starts nothing, as in vercel.
//! - HTML drag events, the drag image, vercel's `--drag-x` and `--drag-y`, the preview's copy
//!   of the element and auto-scrolling are the host's ([`crate::drag::edge_velocity`]).
//! - [`Outcome::said`] is the last message of a call. A press that starts a drag and moves the
//!   item in one call says the move, as vercel's announcer keeps the latest of one turn.
//! - The host says when focus leaves the picked-up item ([`Reorder::focus_left`]). Vercel
//!   listens for it, and only once a key picked an item up, not code.
//! - [`Outcome::focus`] names the item a keyboard step leaves focus on. Vercel's `keepFocus`
//!   also finds which element inside the item had focus, such as its handle. The host knows
//!   which of its elements that is.
//! - An item's name is its [`Collection::label`]. Vercel reads its `label` option, else the
//!   element's text.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD};
use crate::geometry::{Point, Rect};
use crate::roving::{Orientation, Step};
use crate::{Collection, KeyName, KeyPress, LayoutDirection};

/// How the items run, which picks the arrows and how a drag finds its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Top to bottom. Up and Down move an item, and a drag compares the pointer's height with
    /// the items' middles.
    #[default]
    Vertical,
    /// Side by side. Left and Right move an item, swapped right to left, and a drag compares the
    /// pointer's x with the items' middles, from the right right to left.
    Horizontal,
    /// Rows that wrap, like a grid of photos. Left and Right move an item one place, swapped
    /// right to left, and Up and Down a row. A drag goes after every item on a row above the
    /// pointer and every item on its row whose middle it passed.
    Grid,
}

/// What happened, for the words a reader hears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    /// An item was picked up.
    Grab,
    /// The picked-up item moved a step.
    Move,
    /// The item was dropped where it is.
    Drop,
    /// The item went back where it was.
    Cancel,
}

/// What a reader hears after a step, as data, like vercel's `ReorderMessage`. The host words it, and
/// names the item by its label. Vercel's English is "Picked up Apple, position 2 of 4.",
/// "Apple, position 3 of 4.", "Dropped Apple at position 3 of 4." and "Moved Apple back to
/// position 2 of 4.", with "3 items" for the name when 3 items move together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message<K> {
    /// What happened.
    pub kind: MessageKind,
    /// The item picked up.
    pub key: K,
    /// How many items move together, the picked-up one included.
    pub count: usize,
    /// The picked-up item's place, from 1. A pickup, a move and a drop count it in the draft,
    /// and a cancel in the app's order.
    pub position: usize,
    /// How many items the list has.
    pub total: usize,
}

/// Why the order changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A pointer dropped the item.
    Drag,
    /// A key dropped the item.
    Key,
    /// The app moved it at once ([`Reorder::move_item`]).
    Code,
}

/// A new order for the app to take. The app reorders its rows to `order`, or keeps them, and
/// the host says `landed` or `refused` by what the app did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit<K> {
    /// Every key in its new order.
    pub order: Vec<K>,
    /// Why the order changed.
    pub reason: Reason,
    /// What a reader hears once the app takes the order.
    pub landed: Message<K>,
    /// What a reader hears when the app keeps its order, which puts the item back where it was.
    /// `None` for [`Reason::Code`], which vercel says nothing for.
    pub refused: Option<Message<K>>,
}

/// What a call did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the reorder's, so the host stops it there. Only [`Reorder::on_key`] sets it.
    pub handled: bool,
    /// What a reader hears now. `None` when the call commits, since the [`Commit`] carries what
    /// it says.
    pub said: Option<Message<K>>,
    /// A drop that changes the order.
    pub commit: Option<Commit<K>>,
    /// The item to keep focus on, with its ring, after a keyboard step moved it or put it back.
    pub focus: Option<K>,
}

impl<K> Default for Outcome<K> {
    fn default() -> Self {
        Outcome {
            handled: false,
            said: None,
            commit: None,
            focus: None,
        }
    }
}

impl<K> Outcome<K> {
    fn swallowed() -> Self {
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    }
}

/// What [`Reorder::press`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed<K> {
    /// The press's token for [`Reorder::drag_to`] and [`Reorder::end`]. `None` when the press
    /// starts nothing, because the keyboard holds an item or the point isn't finite.
    pub id: Option<DragId>,
    /// What a reader hears when the press cancels a drag whose release was missed.
    pub outcome: Outcome<K>,
}

/// The move in progress, as the rows are now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moving<K> {
    /// The item picked up.
    pub key: K,
    /// Every key moving together, in list order, the picked-up one included.
    pub keys: Vec<K>,
    /// Every key in the order to show now, the moving ones included.
    pub order: Vec<K>,
    /// A pointer drags it, rather than the keyboard moving it.
    pub pointer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft<K> {
    shown: Moving<K>,
    placed_by_user: bool,
}

#[derive(Clone, Copy)]
enum Shift {
    Back(usize),
    Forward(usize),
    First,
    Last,
}

/// A list's reorder. It holds the move in progress, if any, and the pointer's press. `K` is the
/// rows' key. The app's rows are the order, and every call reads them as they are.
#[derive(Clone, Debug)]
pub struct Reorder<K> {
    layout: Layout,
    draft: Option<Draft<K>>,
    drags: DragSession<K, ()>,
}

impl<K: Clone + Eq + Hash> Default for Reorder<K> {
    fn default() -> Self {
        Reorder::new(Layout::default())
    }
}

impl<K: Clone + Eq + Hash> Reorder<K> {
    /// Nothing picked up, with items laid out as `layout` says.
    pub fn new(layout: Layout) -> Self {
        Reorder {
            layout,
            draft: None,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// How the items run.
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// An item is picked up, or a press is open. A host measures the items for the hit tests
    /// and a grid's rows while this holds.
    pub fn is_active(&self) -> bool {
        self.draft.is_some() || !self.drags.is_idle()
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The move in progress, rebased on `rows`, which it doesn't keep ([`Reorder::rebase`]). O(n)
    /// in the rows.
    pub fn moving<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<Moving<K>> {
        let draft = self.draft.clone()?;
        rebased(draft, &keys_of(rows)).map(|draft| draft.shown)
    }

    /// The order to show. It is the draft's while an item moves, else the rows'. O(n) in the
    /// rows.
    pub fn order<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<K> {
        match self.moving(rows) {
            Some(moving) => moving.order,
            None => keys_of(rows),
        }
    }

    /// A key pressed on item `on`, in a window laid out in `dir`. `columns` is how many items a
    /// grid's row holds ([`columns_of`]); a list ignores it. `group` gives what moves with `on`,
    /// such as the selection when it holds `on`. It runs once, only when this call picks `on`
    /// up, and an empty group moves `on` alone. Disabled keys stay behind. The pickup reads the
    /// rows as `group` leaves them, and picks nothing up when `on` is gone from them. O(n) in the
    /// rows.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
        columns: NonZeroUsize,
        group: impl FnOnce(&K) -> Vec<K>,
    ) -> Outcome<K> {
        self.rebase(rows);
        let modified = press.mods.alt || press.mods.primary || press.mods.secondary;
        let drops = matches!(press.key, KeyName::Space | KeyName::Enter);
        let Some(draft) = &self.draft else {
            if modified || !drops {
                return Outcome::default();
            }
            return self.lift(rows, on, group, false).unwrap_or_default();
        };
        if draft.shown.pointer {
            return Outcome::swallowed();
        }
        if press.key == KeyName::Tab {
            return Outcome {
                handled: false,
                ..self.put_back(rows, false)
            };
        }
        let shift = match modified {
            true => None,
            false => self.shift_of(press.key, dir, columns),
        };
        if let Some(shift) = shift {
            let block = &draft.shown;
            let Some(index) = block.order.iter().position(|k| *k == block.keys[0]) else {
                return Outcome::swallowed();
            };
            let places = block.order.len() + 1 - block.keys.len();
            let to = match shift {
                Shift::First => Some(0),
                Shift::Last => Some(places - 1),
                Shift::Back(step) => index.checked_sub(step),
                Shift::Forward(step) => index.checked_add(step).filter(|&to| to < places),
            };
            let Some(to) = to else {
                return Outcome::swallowed();
            };
            return Outcome {
                handled: true,
                ..self.step_to(to)
            };
        }
        match press.key {
            KeyName::Space | KeyName::Enter => self.land(rows, Reason::Key),
            KeyName::Escape => self.put_back(rows, true),
            _ => Outcome::swallowed(),
        }
    }

    /// A pointer pressed item `on` at `at`. A drag starts once it travels [`THRESHOLD`] points,
    /// and picks `on` up with its group, as [`Reorder::on_key`] does ([`Reorder::drag_to`]). A
    /// press while a drag is still open cancels that drag. O(n) in the rows.
    pub fn press<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        at: Point,
    ) -> Pressed<K> {
        self.rebase(rows);
        if self.draft.as_ref().is_some_and(|d| !d.shown.pointer) {
            return Pressed {
                id: None,
                outcome: Outcome::default(),
            };
        }
        let Some(began) = self.drags.begin(at, on.clone(), ()) else {
            return Pressed {
                id: None,
                outcome: Outcome::default(),
            };
        };
        let outcome = match began.interrupted {
            Some(_) => self.put_back(rows, false),
            None => Outcome::default(),
        };
        Pressed {
            id: Some(began.id),
            outcome,
        }
    }

    /// The pointer of press `id` moved to `at`, in a window laid out in `dir`. Once past the
    /// threshold the press picks its item up with what `group` gives, as [`Reorder::on_key`]
    /// does, and the item goes where the pointer is among the other items, by `rect` of each.
    /// `group` runs once, only when this call picks the item up, and the pickup reads the rows as
    /// `group` leaves them. `rect` gives where the host last laid an item out, or `None` for an
    /// item it didn't. An item that can't be picked up, or that `group` removes, ends the press.
    /// O(n) in the rows, and one `rect` call per item that isn't moving.
    pub fn drag_to<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        id: DragId,
        at: Point,
        dir: LayoutDirection,
        rect: impl Fn(&K) -> Option<Rect>,
        group: impl FnOnce(&K) -> Vec<K>,
    ) -> Outcome<K> {
        self.rebase(rows);
        let picked = match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => return Outcome::default(),
            DragMove::Activated { data, .. } => data.clone(),
            DragMove::Moved { .. } => {
                let index = self.index_at(at, dir, rect);
                return index.map(|to| self.step_to(to)).unwrap_or_default();
            }
        };
        let laid_out = keys_of(rows);
        let Some(lifted) = self.lift(rows, &picked, group, true) else {
            self.drags.abort();
            return Outcome::default();
        };
        let index = self.draft.as_ref().and_then(|draft| {
            let place: HashMap<&K, &K> = draft.shown.order.iter().zip(&laid_out).collect();
            self.index_at(at, dir, |k| place.get(k).and_then(|&laid| rect(laid)))
        });
        let moved = index.map(|to| self.step_to(to)).unwrap_or_default();
        Outcome {
            said: moved.said.or(lifted.said),
            ..lifted
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release drops the
    /// item where it is, and a cancel puts it back. A press released before the threshold was a
    /// click and does nothing. O(n) in the rows.
    pub fn end<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        id: DragId,
        end: DragEnd,
    ) -> Outcome<K> {
        self.rebase(rows);
        match self.drags.end(id, end) {
            None | Some(DragOutcome::ReleasedBeforeSlop { .. }) => Outcome::default(),
            Some(DragOutcome::Committed { .. }) => self.land(rows, Reason::Drag),
            Some(DragOutcome::Cancelled { .. }) => self.put_back(rows, true),
        }
    }

    /// Picks `key` up with `group`, as Space does. Nothing when an item is already up, or `key`
    /// isn't in the rows or is disabled. O(n) in the rows.
    pub fn grab<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        key: &K,
        group: &[K],
    ) -> Outcome<K> {
        self.rebase(rows);
        self.lift(rows, key, |_| group.to_vec(), false)
            .unwrap_or_default()
    }

    /// Moves the picked-up block to `index` among the other items, from 0, clamped to the
    /// list. O(n) in the rows.
    pub fn move_to<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        index: usize,
    ) -> Outcome<K> {
        self.rebase(rows);
        self.step_to(index)
    }

    /// Drops the picked-up item where it is, as Space does. O(n) in the rows.
    pub fn drop_item<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        self.end_pointer();
        self.land(rows, Reason::Key)
    }

    /// Puts the picked-up item back where it was, as Escape does. O(n) in the rows.
    pub fn cancel<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        self.end_pointer();
        self.put_back(rows, true)
    }

    /// Focus went to something outside the picked-up item, so a move the keys made is put back
    /// and said, as Tab does, and asks for no focus. A pointer's move, or no move, is left
    /// alone. The host calls it when focus reaches another element, not when the window blurs or
    /// focus goes nowhere. O(n) in the rows.
    pub fn focus_left<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        match &self.draft {
            Some(draft) if !draft.shown.pointer => self.put_back(rows, false),
            _ => Outcome::default(),
        }
    }

    /// Moves `key` to `index` among the other items at once, like a "Move to top" menu item.
    /// `None` when `key` isn't in the rows or is already there. O(n) in the rows.
    pub fn move_item<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        key: &K,
        index: usize,
    ) -> Option<Commit<K>> {
        let now = keys_of(rows);
        if !now.contains(key) {
            return None;
        }
        let order = moved_to(&now, std::slice::from_ref(key), index)?;
        let landed = message(MessageKind::Drop, key, &order, 1);
        Some(Commit {
            order,
            reason: Reason::Code,
            landed,
            refused: None,
        })
    }

    /// Rebases the move on `rows` and keeps it, as every call here that takes `&mut self` does
    /// first. A host calls it when it sees the app's rows change, so the move follows each
    /// change as vercel's does, and a move that change ends stays ended. O(n) in the rows.
    pub fn rebase<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let pointer = draft.shown.pointer;
        self.draft = rebased(draft, &keys_of(rows));
        if self.draft.is_none() && pointer {
            self.drags.abort();
        }
    }

    fn end_pointer(&mut self) {
        if self.draft.as_ref().is_some_and(|d| d.shown.pointer) {
            self.drags.abort();
        }
    }

    fn lift<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        key: &K,
        group: impl FnOnce(&K) -> Vec<K>,
        pointer: bool,
    ) -> Option<Outcome<K>> {
        if self.draft.is_some() {
            return None;
        }
        let at = rows.index_of(key)?;
        if rows.disabled(at) {
            return None;
        }
        let group = group(key);
        let at = rows.index_of(key)?;
        let group: HashSet<&K> = group.iter().collect();
        let keys: Vec<K> = (0..rows.len())
            .filter(|&i| i == at || (!rows.disabled(i) && group.contains(&rows.key(i))))
            .map(|i| rows.key(i))
            .collect();
        let order = gathered(&keys_of(rows), key, &keys);
        let said = message(MessageKind::Grab, key, &order, keys.len());
        let focus = (!pointer && keys.len() > 1).then(|| key.clone());
        self.draft = Some(Draft {
            shown: Moving {
                key: key.clone(),
                keys,
                order,
                pointer,
            },
            placed_by_user: false,
        });
        Some(Outcome {
            handled: true,
            said: Some(said),
            commit: None,
            focus,
        })
    }

    fn step_to(&mut self, index: usize) -> Outcome<K> {
        let Some(draft) = &mut self.draft else {
            return Outcome::default();
        };
        let block = &mut draft.shown;
        let Some(order) = moved_to(&block.order, &block.keys, index) else {
            return Outcome::default();
        };
        block.order = order;
        draft.placed_by_user = true;
        Outcome {
            handled: false,
            said: Some(message(
                MessageKind::Move,
                &block.key,
                &block.order,
                block.keys.len(),
            )),
            commit: None,
            focus: (!block.pointer).then(|| block.key.clone()),
        }
    }

    fn land<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, reason: Reason) -> Outcome<K> {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        let now = keys_of(rows);
        let count = shown.keys.len();
        let focus = (!shown.pointer).then(|| shown.key.clone());
        let landed = message(MessageKind::Drop, &shown.key, &shown.order, count);
        if shown.order == now {
            return Outcome {
                handled: true,
                said: Some(landed),
                commit: None,
                focus,
            };
        }
        let refused = message(MessageKind::Cancel, &shown.key, &now, count);
        Outcome {
            handled: true,
            said: None,
            commit: Some(Commit {
                order: shown.order,
                reason,
                landed,
                refused: Some(refused),
            }),
            focus,
        }
    }

    fn put_back<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, refocus: bool) -> Outcome<K> {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        let said = message(
            MessageKind::Cancel,
            &shown.key,
            &keys_of(rows),
            shown.keys.len(),
        );
        Outcome {
            handled: true,
            said: Some(said),
            commit: None,
            focus: (!shown.pointer && refocus).then_some(shown.key),
        }
    }

    fn shift_of(
        &self,
        key: KeyName<'_>,
        dir: LayoutDirection,
        columns: NonZeroUsize,
    ) -> Option<Shift> {
        let along = match (self.layout, key) {
            (Layout::Grid, KeyName::Up) => return Some(Shift::Back(columns.get())),
            (Layout::Grid, KeyName::Down) => return Some(Shift::Forward(columns.get())),
            (Layout::Vertical, _) => Orientation::Vertical,
            (Layout::Horizontal | Layout::Grid, _) => Orientation::Horizontal,
        };
        Some(match Step::from_key(key, along, dir)? {
            Step::Previous => Shift::Back(1),
            Step::Next => Shift::Forward(1),
            Step::First => Shift::First,
            Step::Last => Shift::Last,
        })
    }

    fn index_at(
        &self,
        at: Point,
        dir: LayoutDirection,
        rect: impl Fn(&K) -> Option<Rect>,
    ) -> Option<usize> {
        let shown = &self.draft.as_ref()?.shown;
        if !shown.pointer {
            return None;
        }
        let moving: HashSet<&K> = shown.keys.iter().collect();
        let others: Vec<&K> = shown.order.iter().filter(|k| !moving.contains(k)).collect();
        let reversed = self.layout != Layout::Vertical && dir == LayoutDirection::RightToLeft;
        let now = shown.order.iter().position(|k| *k == shown.keys[0])?;
        Some(landing(&others, rect, at, self.layout, reversed, Some(now)))
    }
}

pub(crate) fn landing<K>(
    others: &[&K],
    rect: impl Fn(&K) -> Option<Rect>,
    at: Point,
    layout: Layout,
    reversed: bool,
    now: Option<usize>,
) -> usize {
    let (measured, rects): (Vec<usize>, Vec<Rect>) = (others.iter().enumerate())
        .filter_map(|(place, &k)| Some((place, rect(k)?)))
        .unzip();
    let passed = match layout {
        Layout::Grid => grid_drop_index(&rects, at, reversed),
        Layout::Vertical => {
            let middles: Vec<f64> = rects.iter().map(|r| r.center().y).collect();
            drop_index(&middles, at.y, false)
        }
        Layout::Horizontal => {
            let middles: Vec<f64> = rects.iter().map(|r| r.center().x).collect();
            drop_index(&middles, at.x, reversed)
        }
    };
    let after_passed = passed.checked_sub(1).map_or(0, |last| measured[last] + 1);
    let before_next = measured.get(passed).copied().unwrap_or(others.len());
    match now {
        Some(now) => now.clamp(after_passed, before_next),
        None => before_next,
    }
}

/// Where a dragged block goes among the other items along a line. It goes after every item whose
/// middle the pointer has passed. `middles` are the other items' middles along the line and `pointer`
/// the pointer's place on it. `reversed` counts the middles past the pointer instead, for a line
/// that runs right to left. Vercel's `dropIndex`. O(n) in the middles.
pub fn drop_index(middles: &[f64], pointer: f64, reversed: bool) -> usize {
    let passed = |&&middle: &&f64| match reversed {
        true => middle > pointer,
        false => middle < pointer,
    };
    middles.iter().filter(passed).count()
}

/// Where a dragged block goes among the other items of a grid that wraps in rows. It goes after
/// every item on a row above the pointer, and every item on the pointer's row whose middle it has
/// passed. `reversed` reads the rows right to left. Vercel's `gridDropIndex`. O(n) in the rects.
pub fn grid_drop_index(rects: &[Rect], point: Point, reversed: bool) -> usize {
    let before = |rect: &&Rect| {
        let middle = rect.center().x;
        let passed = match reversed {
            true => point.x < middle,
            false => point.x > middle,
        };
        point.y > rect.bottom() || (point.y >= rect.y && passed)
    };
    rects.iter().filter(before).count()
}

/// How many items a grid's first row holds, from the items' tops in order. It counts the tops
/// within one point of the first item's top, and is at least one. Vercel's `columnsOf`. O(n) in the tops.
pub fn columns_of(tops: &[f64]) -> NonZeroUsize {
    let first = tops.first().copied().unwrap_or_default();
    let count = tops
        .iter()
        .take_while(|&&top| (top - first).abs() < 1.0)
        .count();
    NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
}

/// `order` with the items of `keys` moved to `index` among the rest, as one block in the order
/// they have in `order`. `index` is clamped to the rest. `None` when the block is there already.
/// Vercel's `movedTo`. O(n) in the order.
pub fn moved_to<K: Clone + Eq + Hash>(order: &[K], keys: &[K], index: usize) -> Option<Vec<K>> {
    let member: HashSet<&K> = keys.iter().collect();
    let block: Vec<K> = order
        .iter()
        .filter(|k| member.contains(k))
        .cloned()
        .collect();
    let mut rest: Vec<K> = order
        .iter()
        .filter(|k| !member.contains(k))
        .cloned()
        .collect();
    let to = index.min(rest.len());
    if order.get(to..to + block.len()) == Some(&block[..]) {
        return None;
    }
    rest.splice(to..to, block);
    Some(rest)
}

fn keys_of<C: Collection + ?Sized>(rows: &C) -> Vec<C::Key> {
    (0..rows.len()).map(|i| rows.key(i)).collect()
}

fn gathered<K: Clone + Eq + Hash>(order: &[K], key: &K, keys: &[K]) -> Vec<K> {
    if keys.len() < 2 {
        return order.to_vec();
    }
    let member: HashSet<&K> = keys.iter().collect();
    let at = order.iter().position(|k| k == key).unwrap_or_default();
    let before = order[..at].iter().filter(|k| !member.contains(k)).count();
    moved_to(order, keys, before).unwrap_or_else(|| order.to_vec())
}

fn rebased<K: Clone + Eq + Hash>(draft: Draft<K>, now: &[K]) -> Option<Draft<K>> {
    let Draft {
        shown,
        placed_by_user,
    } = draft;
    if !now.contains(&shown.key) {
        return None;
    }
    let member: HashSet<&K> = shown.keys.iter().collect();
    let keys: Vec<K> = now.iter().filter(|k| member.contains(k)).cloned().collect();
    let mut order = gathered(now, &shown.key, &keys);
    if placed_by_user {
        let present: HashSet<&K> = now.iter().collect();
        let at = shown.order.iter().position(|k| *k == shown.keys[0]);
        let before = shown.order[..at.unwrap_or_default()].iter();
        let index = before.filter(|k| present.contains(k)).count();
        if let Some(placed) = moved_to(&order, &keys, index) {
            order = placed;
        }
    }
    Some(Draft {
        shown: Moving {
            keys,
            order,
            ..shown
        },
        placed_by_user,
    })
}

fn message<K: Clone + Eq>(kind: MessageKind, key: &K, order: &[K], count: usize) -> Message<K> {
    Message {
        kind,
        key: key.clone(),
        count,
        position: order.iter().position(|k| k == key).map_or(0, |i| i + 1),
        total: order.len(),
    }
}
