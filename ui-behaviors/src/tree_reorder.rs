//! Moving items within a tree, as vercel's `createTreeReorder`
//! (`packages/core/src/foundation/drag-and-drop/tree-reorder.ts`): an outline, folders of
//! files, a hierarchy of pages. The tree is a flat list of rows in reading order, each with its
//! depth ([`Row`]), so an item and the rows under it are one block. An item picked up with the
//! keyboard or dragged with a pointer moves with its block through a draft, which the host
//! renders as it moves: up and down between the rows that show, and in and out of levels. Only
//! the drop hands the new rows to the app, as one [`Commit`].
//!
//! No WAI-ARIA pattern covers moving tree items. The keys follow vercel:
//!
//! - Space or Enter picks an item up with every row under it. A disabled item can't be picked
//!   up, and others move past it.
//! - While an item is up, Up and Down move it one row among the rows that show, and Home and
//!   End move it to either end. Right moves it in a level and Left moves it out one, swapped
//!   right to left. Space or Enter drops it, Escape puts it back, and Tab puts it back and lets
//!   focus move on, as does focus that goes anywhere else ([`TreeReorder::focus_left`]). Every
//!   other key is swallowed while an item is up.
//! - Up, Down, Home and End keep the item at the depth it aims for, which is the depth it had at
//!   the pickup or where Left and Right last put it, as near as the rows around it allow. So an
//!   item moved through a deeper branch comes back out at that depth.
//! - A press drags an item once the pointer travels [`THRESHOLD`] points, so a click stays a
//!   click. The item goes after every other row whose middle the pointer passed
//!   ([`drop_index`]), and one level in for every [`TreeReorder::indent`] points the pointer
//!   went right of the press, or left in a window laid out right to left. A release drops it,
//!   and a cancel puts it back.
//!
//! A move never changes another row's parent ([`depth_range`]). The item goes no deeper than a
//! child of the row above it, and no shallower than the row below it, which would adopt it.
//! Where the row below is deeper, the item goes in as deep. With a maximum depth
//! ([`TreeReorder::with_max_depth`]), no row of the block goes deeper than it, so a block can be
//! too deep to go above a deeper row at all. Up and Down step past such a place, and a drag over
//! one leaves the item where it last fit.
//!
//! Rows under a collapsed row ([`Nested::collapsed`]) don't show and take no part in a move. Up
//! and Down pass over them, and an item moved into a collapsed row goes after its children.
//! Hovering a collapsed row doesn't expand it, as in vercel.
//!
//! What a reader hears at each step is a [`Message`]. The host words it, as vercel's
//! `treeReorderMessage` does in English, and says it assertively.
//!
//! The app owns the rows. The tree reorder keeps keys only and reads the rows on every call.
//! Rows the app changes mid-move rebase the move: the item's block is the rows under it now, and
//! a block the user moved stays under the parent the user gave it, wherever the app moved that
//! parent. There it goes after the nearest sibling that was before it, else before the next one
//! that was after it, else first. With that parent gone, it stays before the row it was before,
//! at the depth the user gave it as near as fits there. Where the maximum depth lets it go
//! nowhere near, it shows where the app has it. Each call that takes `&mut self` rebases first
//! and keeps the result. [`TreeReorder::moving`], [`TreeReorder::rows`] and
//! [`TreeReorder::shown`] rebase what they return and keep nothing, so a host that renders rows
//! the app changed calls [`TreeReorder::rebase`] then. A picked-up item the app removes ends the
//! move at the rebase that finds it gone, and the item put back starts no move.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`TreeReorder::rows`] gives the rows to render. A drop hands the
//!   app a [`Commit`] at once, and the draft ends there. Vercel keeps the draft until a
//!   controlled value arrives, since its owner applies the value later.
//! - A move rebases at the next call that keeps it. Two changes to the rows between such calls
//!   rebase as one, where vercel rebases at each change.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - Which rows take part comes from the rows: a row under a collapsed row doesn't show
//!   ([`TreeReorder::shown`]). Vercel counts the rows that have an element, which the app
//!   renders by the same rule. The picked-up item always shows, with the rows under it unless
//!   one of them is collapsed, even when the move puts it under a collapsed row, so the host
//!   keeps it and its focus. In vercel the app decides whether it renders.
//! - Hit testing reads the rects the host passes for each row, as the host last laid them out.
//!   A row that shows but has no rect, such as one the host didn't build, takes no part in a
//!   drag: the block goes after every row with a rect the pointer passed and before every other
//!   one, and keeps its place among the rows with no rect between them.
//! - The indent and the maximum depth are set once ([`TreeReorder::with_indent`],
//!   [`TreeReorder::with_max_depth`]). Vercel reads its `indent` and `maxDepth` options at each
//!   step.
//! - The host handles the pointer's events, such as capture, the click a release sends, pointer
//!   types, buttons and an event already handled. Escape ends a drag through
//!   [`TreeReorder::end`] with [`DragEnd::Cancel`]. A press while a drag is still open cancels
//!   that drag first, as vercel's drag session does for a release it missed. A press while the
//!   keyboard holds an item starts nothing, as in vercel.
//! - The drag preview, vercel's `preview` option, and auto-scrolling are the host's.
//! - [`Outcome::said`] is the last message of a call, as vercel's announcer keeps the latest of
//!   one turn.
//! - The host says when focus leaves the picked-up item ([`TreeReorder::focus_left`]). Vercel
//!   listens for it, and only once a key picked an item up, not code.
//! - [`Outcome::focus`] names the item a keyboard step leaves focus on. The host knows which of
//!   its elements in the item had focus, such as its handle.
//! - An item's name is its [`Collection::label`]. Vercel reads its `label` option, else the
//!   element's text.
//! - [`TreeReorder::place`] and [`TreeReorder::move_item`] return what the call did, where
//!   vercel's `place` and `move` return whether the rows changed.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::RangeInclusive;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD};
use crate::geometry::{Point, Rect};
use crate::reorder::{MessageKind, Reason, drop_index};
use crate::{Collection, Item, KeyName, KeyPress, LayoutDirection};

/// How far a drag goes sideways for each level, in points, unless
/// [`TreeReorder::with_indent`] says otherwise. Vercel's default `indent`.
pub const INDENT: f64 = 24.0;

/// The app's tree as rows in reading order, each with its depth: a [`Collection`] whose rows
/// nest. A row's children are the rows after it one level deeper, up to the next row as
/// shallow as it.
///
/// Laws, which the tree reorder trusts and never checks: the first row is at depth 0, and each
/// row is at most one level deeper than the row above it.
///
/// For a `Vec<T>` or `[T]`, implement [`NestedItem`] on `T` instead.
pub trait Nested: Collection {
    /// How deep row `index` is, 0 at the top level.
    fn depth(&self, index: usize) -> usize;

    /// Row `index` hides the rows under it. A row with no rows under it shows nothing either
    /// way. The default is `false`.
    fn collapsed(&self, index: usize) -> bool {
        let _ = index;
        false
    }
}

/// One row of a plain `Vec<T>` or `[T]` of [`Nested`] rows.
pub trait NestedItem: Item {
    /// How deep the row is, as [`Nested::depth`] says.
    fn depth(&self) -> usize;

    /// Whether the row hides the rows under it, as [`Nested::collapsed`] says.
    fn collapsed(&self) -> bool {
        false
    }
}

impl<T: NestedItem> Nested for [T] {
    fn depth(&self, index: usize) -> usize {
        self[index].depth()
    }

    fn collapsed(&self, index: usize) -> bool {
        self[index].collapsed()
    }
}

impl<T: NestedItem> Nested for Vec<T> {
    fn depth(&self, index: usize) -> usize {
        self[index].depth()
    }

    fn collapsed(&self, index: usize) -> bool {
        self[index].collapsed()
    }
}

/// One row of a tree in reading order: its key and how deep it is, from 0. Vercel's
/// `TreeReorderRow`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Row<K> {
    /// The row's key.
    pub key: K,
    /// How deep it is, 0 at the top level.
    pub depth: usize,
}

/// What a reader hears after a step, as data, like vercel's `TreeReorderMessage`. The host
/// words it and names the item and its parent by their labels. Vercel's English is "Picked up
/// Site, level 2 in Projects, position 1 of 2.", "Site, level 2 in Projects, position 2 of 2.",
/// "Dropped Site at level 2 in Projects, position 2 of 2." and "Moved Site back to level 2 in
/// Projects, position 1 of 2.", with no "in" part at the top level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message<K> {
    /// What happened.
    pub kind: MessageKind,
    /// The item picked up.
    pub key: K,
    /// The item's parent, `None` at the top level.
    pub parent: Option<K>,
    /// The item's level, from 1.
    pub level: usize,
    /// Its place among its siblings, from 1. A pickup, a move and a drop count it in the draft,
    /// and a cancel in the app's rows.
    pub position: usize,
    /// How many siblings it has, itself included.
    pub total: usize,
}

/// New rows for the app to take. The app changes its rows to `rows`, or keeps them, and the
/// host says `landed` or `refused` by what the app did. `parent` and `index` say where the item
/// went, for an app that stores a nested tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit<K> {
    /// Every row in its new order and depth.
    pub rows: Vec<Row<K>>,
    /// The item that moved.
    pub key: K,
    /// Its new parent, `None` at the top level.
    pub parent: Option<K>,
    /// Its place among the parent's children, from 0.
    pub index: usize,
    /// Why the rows changed.
    pub reason: Reason,
    /// What a reader hears once the app takes the rows.
    pub landed: Message<K>,
    /// What a reader hears when the app keeps its rows, which puts the item back where it was.
    /// `None` for [`Reason::Code`], which vercel says nothing for.
    pub refused: Option<Message<K>>,
}

/// What a call did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the tree reorder's, so the host stops it there. Only
    /// [`TreeReorder::on_key`] sets it.
    pub handled: bool,
    /// What a reader hears now. `None` when the call commits, since the [`Commit`] carries what
    /// it says.
    pub said: Option<Message<K>>,
    /// A drop that changes the rows.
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

/// What [`TreeReorder::press`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed<K> {
    /// The press's token for [`TreeReorder::drag_to`] and [`TreeReorder::end`]. `None` when
    /// the press starts nothing, because the keyboard holds an item or the point isn't finite.
    pub id: Option<DragId>,
    /// What a reader hears when the press cancels a drag whose release was missed.
    pub outcome: Outcome<K>,
}

/// The move in progress, as the rows are now. Vercel's `TreeReorderDraft`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moving<K> {
    /// The item picked up.
    pub key: K,
    /// The item and every row under it, which move with it, in reading order.
    pub keys: Vec<K>,
    /// Every row as it shows now, the moving ones included, hidden ones too.
    pub rows: Vec<Row<K>>,
    /// A pointer drags it, rather than the keyboard moving it.
    pub pointer: bool,
}

/// One row that shows now, with what a reader hears about its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown<K> {
    /// The row's key.
    pub key: K,
    /// Its level, from 1.
    pub level: usize,
    /// Its place among its siblings, from 1.
    pub position: usize,
    /// How many siblings it has, itself included. Hidden siblings count.
    pub set_size: usize,
    /// Whether the rows under it show. `None` for a row with no rows under it.
    pub expanded: Option<bool>,
    /// It moves, as the picked-up item or a row under it.
    pub moving: bool,
    /// A pointer drags it, as the picked-up item or a row under it.
    pub dragging: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft<K> {
    shown: Moving<K>,
    placed_by_user: bool,
    aim: usize,
}

/// The places among the rows that show outside the moving block.
struct Slots {
    /// Those rows, by their index in the draft's rows.
    others: Vec<usize>,
    /// The block's place among them.
    slot: usize,
    /// The picked-up item's depth.
    depth: usize,
    /// The deepest the item can go with the rows under it.
    deepest: Option<usize>,
}

impl Slots {
    /// The depths the block fits at `slot`, empty where nothing does.
    fn range<K>(&self, rows: &[Row<K>], slot: usize) -> RangeInclusive<usize> {
        let depth = |&i: &usize| rows[i].depth;
        let above = slot.checked_sub(1).and_then(|i| self.others.get(i));
        let below = self.others.get(slot);
        fitting_depths(above.map(depth), below.map(depth), self.deepest)
    }
}

#[derive(Clone, Copy)]
struct Place {
    parent: Option<usize>,
    position: usize,
    set_size: usize,
}

/// A tree's reorder. It holds the move in progress, if any, and the pointer's press. `K` is the
/// rows' key. The app's rows are the tree, and every call reads them as they are.
#[derive(Clone, Debug)]
pub struct TreeReorder<K> {
    indent: f64,
    max_depth: Option<usize>,
    draft: Option<Draft<K>>,
    drags: DragSession<K, ()>,
}

impl<K: Clone + Eq + Hash> Default for TreeReorder<K> {
    fn default() -> Self {
        TreeReorder::new()
    }
}

impl<K: Clone + Eq + Hash> TreeReorder<K> {
    /// Nothing picked up, an indent of [`INDENT`] points, and no maximum depth.
    pub fn new() -> Self {
        TreeReorder {
            indent: INDENT,
            max_depth: None,
            draft: None,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// How far a drag goes sideways for each level, in points. A value that isn't finite and
    /// above 0 keeps the indent as it was.
    pub fn with_indent(mut self, points: f64) -> Self {
        if points.is_finite() && points > 0.0 {
            self.indent = points;
        }
        self
    }

    /// The deepest any row of a moving block can go, from 0. Vercel's `maxDepth`: 1 allows two
    /// levels. A block goes nowhere it would have to pass this to keep the row below it under its
    /// parent.
    pub fn with_max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth);
        self
    }

    /// How far a drag goes sideways for each level, in points.
    pub fn indent(&self) -> f64 {
        self.indent
    }

    /// The deepest any row of a moving block can go, `None` for no limit.
    pub fn max_depth(&self) -> Option<usize> {
        self.max_depth
    }

    /// An item is picked up, or a press is open. A host measures the rows for the hit tests
    /// while this holds.
    pub fn is_active(&self) -> bool {
        self.draft.is_some() || !self.drags.is_idle()
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The move in progress, rebased on `rows`. O(n) in the rows.
    pub fn moving<C: Nested<Key = K> + ?Sized>(&self, rows: &C) -> Option<Moving<K>> {
        let draft = self.draft.clone()?;
        rebased(draft, &rows_of(rows), self.max_depth).map(|draft| draft.shown)
    }

    /// Every row to render, hidden ones included: the draft's while an item moves, else the
    /// app's. O(n) in the rows.
    pub fn rows<C: Nested<Key = K> + ?Sized>(&self, rows: &C) -> Vec<Row<K>> {
        match self.moving(rows) {
            Some(moving) => moving.rows,
            None => rows_of(rows),
        }
    }

    /// The rows that show now, in the order to render, each with its level, its place among its
    /// siblings and whether it is expanded. A row under a collapsed row doesn't show, except the
    /// picked-up item, which always shows. O(n) in the rows.
    pub fn shown<C: Nested<Key = K> + ?Sized>(&self, rows: &C) -> Vec<Shown<K>> {
        let moving = self.moving(rows);
        let all = match &moving {
            Some(moving) => moving.rows.clone(),
            None => rows_of(rows),
        };
        let collapsed = collapsed_of(rows);
        let block: HashSet<&K> = moving.iter().flat_map(|m| &m.keys).collect();
        let pointer = moving.as_ref().is_some_and(|m| m.pointer);
        let hidden = hidden(&all, &collapsed, &block);
        let places = places(&all);
        (all.iter().enumerate())
            .filter(|&(i, _)| !hidden[i])
            .map(|(i, row)| {
                let parent = all.get(i + 1).is_some_and(|next| next.depth > row.depth);
                let moves = block.contains(&row.key);
                Shown {
                    key: row.key.clone(),
                    level: row.depth + 1,
                    position: places[i].position,
                    set_size: places[i].set_size,
                    expanded: parent.then(|| !collapsed.contains(&row.key)),
                    moving: moves,
                    dragging: moves && pointer,
                }
            })
            .collect()
    }

    /// A key pressed on item `on`, in a window laid out in `dir`. O(n) in the rows.
    pub fn on_key<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        self.rebase(rows);
        let modified = press.mods.alt || press.mods.primary || press.mods.secondary;
        let Some((pointer, aim)) = self.draft.as_ref().map(|d| (d.shown.pointer, d.aim)) else {
            if modified || !matches!(press.key, KeyName::Space | KeyName::Enter) {
                return Outcome::default();
            }
            return self.lift(rows, on, false).unwrap_or_default();
        };
        if pointer {
            return Outcome::swallowed();
        }
        match press.key {
            KeyName::Tab => {
                return Outcome {
                    handled: false,
                    ..self.put_back(rows, false)
                };
            }
            KeyName::Space | KeyName::Enter => return self.land(rows, Reason::Key),
            KeyName::Escape => return self.put_back(rows, true),
            _ if modified => return Outcome::swallowed(),
            _ => {}
        }
        let collapsed = collapsed_of(rows);
        let Some(draft) = &self.draft else {
            return Outcome::swallowed();
        };
        let slots = slots(&draft.shown, &collapsed, self.max_depth);
        let fits = |&to: &usize| !slots.range(&draft.shown.rows, to).is_empty();
        let (slot, last) = (slots.slot, slots.others.len());
        let inward = match dir {
            LayoutDirection::LeftToRight => KeyName::Right,
            LayoutDirection::RightToLeft => KeyName::Left,
        };
        let (aim, depth) = (aim as i64, slots.depth as i64);
        let (to, depth, aims) = match press.key {
            KeyName::Up => ((0..=slot.saturating_sub(1)).rev().find(fits), aim, false),
            KeyName::Down => (((slot + 1).min(last)..=last).find(fits), aim, false),
            KeyName::Home => (Some(0), aim, false),
            KeyName::End => (Some(last), aim, false),
            KeyName::Left | KeyName::Right if press.key == inward => (Some(slot), depth + 1, true),
            KeyName::Left | KeyName::Right => (Some(slot), depth - 1, true),
            _ => return Outcome::swallowed(),
        };
        let Some(out) = to.and_then(|to| self.place_at(&collapsed, to, depth)) else {
            return Outcome::swallowed();
        };
        if let Some(draft) = self.draft.as_mut().filter(|_| aims) {
            let head = draft.shown.rows.iter().find(|r| r.key == draft.shown.key);
            draft.aim = head.map_or(draft.aim, |r| r.depth);
        }
        Outcome {
            handled: true,
            ..out
        }
    }

    /// A pointer pressed item `on` at `at`. A drag starts once it travels [`THRESHOLD`] points,
    /// and picks `on` up as [`TreeReorder::on_key`] does ([`TreeReorder::drag_to`]). A press
    /// while a drag is still open cancels that drag. O(n) in the rows.
    pub fn press<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        at: Point,
    ) -> Pressed<K> {
        self.rebase(rows);
        let nothing = || Pressed {
            id: None,
            outcome: Outcome::default(),
        };
        if self.draft.as_ref().is_some_and(|d| !d.shown.pointer) {
            return nothing();
        }
        let Some(began) = self.drags.begin(at, on.clone(), ()) else {
            return nothing();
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
    /// threshold the press picks its item up, as [`TreeReorder::on_key`] does. The item goes
    /// after every other row that shows whose middle the pointer passed, by `rect` of each, and
    /// one level in for every [`TreeReorder::indent`] points the pointer went right of the
    /// press, left right to left, as near as fits there. `rect` gives where the host last laid
    /// a row out, or `None` for a row it didn't. An item that can't be picked up ends the
    /// press. O(n) in the rows, and one `rect` call per row that shows and isn't moving.
    pub fn drag_to<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        id: DragId,
        at: Point,
        dir: LayoutDirection,
        rect: impl Fn(&K) -> Option<Rect>,
    ) -> Outcome<K> {
        self.rebase(rows);
        let Some(origin) = self.drags.origin() else {
            return Outcome::default();
        };
        let lifted = match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => return Outcome::default(),
            DragMove::Moved { .. } => None,
            DragMove::Activated { data, .. } => {
                let picked = data.clone();
                let Some(lifted) = self.lift(rows, &picked, true) else {
                    self.drags.abort();
                    return Outcome::default();
                };
                Some(lifted)
            }
        };
        let moved = self.track(rows, at, origin, dir, rect);
        match lifted {
            Some(lifted) => Outcome {
                said: moved.said.or(lifted.said),
                ..lifted
            },
            None => moved,
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release drops the
    /// item where the last move put it, and a cancel puts it back. A press released before the
    /// threshold was a click and does nothing. O(n) in the rows.
    pub fn end<C: Nested<Key = K> + ?Sized>(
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

    /// Picks `key` up, as Space does. Nothing when an item is already up, or `key` isn't in the
    /// rows or is disabled. O(n) in the rows.
    pub fn grab<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) -> Outcome<K> {
        self.rebase(rows);
        self.lift(rows, key, false).unwrap_or_default()
    }

    /// Moves the picked-up block to `slot` among the other rows that show, from 0 and clamped
    /// to them, at `depth` as near as fits there. It moves nothing where no depth fits. The depth
    /// Up and Down aim for stays. O(n) in the rows.
    pub fn place<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        slot: usize,
        depth: usize,
    ) -> Outcome<K> {
        self.rebase(rows);
        let depth = i64::try_from(depth).unwrap_or(i64::MAX);
        self.place_at(&collapsed_of(rows), slot, depth)
            .unwrap_or_default()
    }

    /// Drops the picked-up item where it is, as Space does. O(n) in the rows.
    pub fn drop_item<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        self.end_pointer();
        self.land(rows, Reason::Key)
    }

    /// Puts the picked-up item back where it was, as Escape does. O(n) in the rows.
    pub fn cancel<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        self.end_pointer();
        self.put_back(rows, true)
    }

    /// Focus went to something outside the picked-up item, so a move the keys made is put back
    /// and said, as Tab does, and asks for no focus. A pointer's move, or no move, is left
    /// alone. The host calls it when focus reaches another element, not when the window blurs or
    /// focus goes nowhere. O(n) in the rows.
    pub fn focus_left<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C) -> Outcome<K> {
        self.rebase(rows);
        match &self.draft {
            Some(draft) if !draft.shown.pointer => self.put_back(rows, false),
            _ => Outcome::default(),
        }
    }

    /// Moves `key` and the rows under it before the row `before`, or to the end for `None`, at
    /// `depth` as near as fits there, like an "Indent" menu item. Vercel's `move`. `None` when
    /// `key` or `before` isn't in the rows, `before` is under `key`, the block is there already,
    /// or no depth fits there. A disabled item moves too. O(n) in the rows.
    pub fn move_item<C: Nested<Key = K> + ?Sized>(
        &self,
        rows: &C,
        key: &K,
        before: Option<&K>,
        depth: usize,
    ) -> Option<Commit<K>> {
        let now = rows_of(rows);
        let depth = i64::try_from(depth).unwrap_or(i64::MAX);
        let next = placed_rows(&now, key, before, depth, self.max_depth)?;
        commit(next, key, Reason::Code, None)
    }

    /// Rebases the move on `rows` and keeps it, as every call here that takes `&mut self` does
    /// first. A host calls it when it sees the app's rows change, so the move follows each
    /// change as vercel's does. O(n) in the rows.
    pub fn rebase<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let pointer = draft.shown.pointer;
        self.draft = rebased(draft, &rows_of(rows), self.max_depth);
        if self.draft.is_none() && pointer {
            self.drags.abort();
        }
    }

    fn end_pointer(&mut self) {
        if self.draft.as_ref().is_some_and(|d| d.shown.pointer) {
            self.drags.abort();
        }
    }

    fn lift<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        key: &K,
        pointer: bool,
    ) -> Option<Outcome<K>> {
        if self.draft.is_some() {
            return None;
        }
        let at = rows.index_of(key)?;
        if rows.disabled(at) {
            return None;
        }
        let now = rows_of(rows);
        let keys = now[at..subtree_end(&now, at)]
            .iter()
            .map(|r| r.key.clone())
            .collect();
        let said = message(MessageKind::Grab, key, &now);
        let aim = now[at].depth;
        self.draft = Some(Draft {
            shown: Moving {
                key: key.clone(),
                keys,
                rows: now,
                pointer,
            },
            placed_by_user: false,
            aim,
        });
        Some(Outcome {
            handled: true,
            said,
            commit: None,
            focus: None,
        })
    }

    fn track<C: Nested<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        at: Point,
        origin: Point,
        dir: LayoutDirection,
        rect: impl Fn(&K) -> Option<Rect>,
    ) -> Outcome<K> {
        let Some(draft) = self.draft.as_ref().filter(|d| d.shown.pointer) else {
            return Outcome::default();
        };
        let collapsed = collapsed_of(rows);
        let Slots { others, slot, .. } = slots(&draft.shown, &collapsed, self.max_depth);
        let (measured, middles): (Vec<usize>, Vec<f64>) = (others.iter().enumerate())
            .filter_map(|(place, &i)| Some((place, rect(&draft.shown.rows[i].key)?.center().y)))
            .unzip();
        let passed = drop_index(&middles, at.y, false);
        let after_passed = passed.checked_sub(1).map_or(0, |last| measured[last] + 1);
        let before_next = measured.get(passed).copied().unwrap_or(others.len());
        let to = slot.clamp(after_passed, before_next);
        let sideways = match dir {
            LayoutDirection::LeftToRight => at.x - origin.x,
            LayoutDirection::RightToLeft => origin.x - at.x,
        };
        let levels = (sideways / self.indent + 0.5).floor() as i64;
        let depth = (draft.aim as i64).saturating_add(levels);
        self.place_at(&collapsed, to, depth).unwrap_or_default()
    }

    /// `None` when the step moves nothing, where vercel's `place` returns `false`.
    fn place_at(&mut self, collapsed: &HashSet<K>, slot: usize, depth: i64) -> Option<Outcome<K>> {
        let draft = self.draft.as_mut()?;
        let shown = &mut draft.shown;
        let slots = slots(shown, collapsed, self.max_depth);
        let to = slot.min(slots.others.len());
        let depth = fit(depth, &slots.range(&shown.rows, to))?;
        let before = slots.others.get(to).map(|&i| &shown.rows[i].key);
        let moved = moved_rows(&shown.rows, &shown.key, before, depth)?;
        shown.rows = moved;
        draft.placed_by_user = true;
        Some(Outcome {
            handled: false,
            said: message(MessageKind::Move, &shown.key, &shown.rows),
            commit: None,
            focus: (!shown.pointer).then(|| shown.key.clone()),
        })
    }

    fn land<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C, reason: Reason) -> Outcome<K> {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        let now = rows_of(rows);
        let focus = (!shown.pointer).then(|| shown.key.clone());
        if shown.rows == now {
            return Outcome {
                handled: true,
                said: message(MessageKind::Drop, &shown.key, &shown.rows),
                commit: None,
                focus,
            };
        }
        let refused = message(MessageKind::Cancel, &shown.key, &now);
        Outcome {
            handled: true,
            said: None,
            commit: commit(shown.rows, &shown.key, reason, refused),
            focus,
        }
    }

    fn put_back<C: Nested<Key = K> + ?Sized>(&mut self, rows: &C, refocus: bool) -> Outcome<K> {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        Outcome {
            handled: true,
            said: message(MessageKind::Cancel, &shown.key, &rows_of(rows)),
            commit: None,
            focus: (!shown.pointer && refocus).then_some(shown.key),
        }
    }
}

/// The index past the last row under `rows[index]`. Vercel's `subtreeEnd`. O(n) in the rows
/// under it.
pub fn subtree_end<K>(rows: &[Row<K>], index: usize) -> usize {
    let Some(head) = rows.get(index) else {
        return index;
    };
    let under = rows[index + 1..].iter();
    index + 1 + under.take_while(|r| r.depth > head.depth).count()
}

/// The depths a block can take between a row at depth `above` and one at depth `below`, `None`
/// for no row there, without changing anyone else's parent: no deeper than the row above's
/// child, and no shallower than the row below, which would adopt it. `max_depth` caps the
/// deepest, and the shallowest is never deeper than the deepest. So where the row below is deeper
/// than the cap, it gives the cap, though a block there would adopt that row, and [`TreeReorder`]
/// puts none there. Vercel's `depthRange`.
pub fn depth_range(
    above: Option<usize>,
    below: Option<usize>,
    max_depth: Option<usize>,
) -> RangeInclusive<usize> {
    let (min, max) = fitting_depths(above, below, max_depth).into_inner();
    min.min(max)..=max
}

/// [`depth_range`], but empty where nothing fits.
fn fitting_depths(
    above: Option<usize>,
    below: Option<usize>,
    max_depth: Option<usize>,
) -> RangeInclusive<usize> {
    let max = above.map_or(0, |d| d.saturating_add(1));
    let max = max_depth.map_or(max, |cap| max.min(cap));
    below.unwrap_or(0)..=max
}

/// The rows with `key` and the rows under it moved before the row `before`, or to the end for
/// `None`, at `depth`, the rows under it keeping their depths under it. `None` when `key` or
/// `before` isn't among the rows outside the block, or the block is there already. Vercel's
/// `movedRows`. O(n) in the rows.
pub fn moved_rows<K: Clone + Eq>(
    rows: &[Row<K>],
    key: &K,
    before: Option<&K>,
    depth: usize,
) -> Option<Vec<Row<K>>> {
    let from = rows.iter().position(|r| r.key == *key)?;
    let end = subtree_end(rows, from);
    let head = rows[from].depth;
    let block = rows[from..end].iter().map(|r| Row {
        key: r.key.clone(),
        depth: r.depth - head + depth,
    });
    let mut rest: Vec<Row<K>> = rows[..from].iter().chain(&rows[end..]).cloned().collect();
    let at = match before {
        None => rest.len(),
        Some(before) => rest.iter().position(|r| r.key == *before)?,
    };
    if depth == head && at == from {
        return None;
    }
    rest.splice(at..at, block);
    Some(rest)
}

fn placed_rows<K: Clone + Eq + Hash>(
    rows: &[Row<K>],
    key: &K,
    before: Option<&K>,
    depth: i64,
    max_depth: Option<usize>,
) -> Option<Vec<Row<K>>> {
    let from = rows.iter().position(|r| r.key == *key)?;
    let block: HashSet<&K> = rows[from..subtree_end(rows, from)]
        .iter()
        .map(|r| &r.key)
        .collect();
    let rest: Vec<&Row<K>> = rows.iter().filter(|r| !block.contains(&r.key)).collect();
    let at = match before {
        None => rest.len(),
        Some(before) => rest.iter().position(|r| r.key == *before)?,
    };
    let above = at.checked_sub(1).map(|i| rest[i].depth);
    let below = rest.get(at).map(|r| r.depth);
    let range = fitting_depths(above, below, block_max_depth(rows, &block, max_depth));
    moved_rows(rows, key, before, fit(depth, &range)?)
}

/// The depth in `range` nearest `depth`, `None` for an empty range.
fn fit(depth: i64, range: &RangeInclusive<usize>) -> Option<usize> {
    let (min, max) = (*range.start() as i64, *range.end() as i64);
    (min <= max).then(|| depth.clamp(min, max) as usize)
}

fn block_max_depth<K: Eq + Hash>(
    rows: &[Row<K>],
    block: &HashSet<&K>,
    max_depth: Option<usize>,
) -> Option<usize> {
    let max_depth = max_depth?;
    let mut depths = rows
        .iter()
        .filter(|r| block.contains(&r.key))
        .map(|r| r.depth);
    let head = depths.next()?;
    let deepest = depths.max().unwrap_or(head).max(head);
    Some(max_depth.saturating_sub(deepest - head))
}

fn rows_of<C: Nested + ?Sized>(rows: &C) -> Vec<Row<C::Key>> {
    (0..rows.len())
        .map(|i| Row {
            key: rows.key(i),
            depth: rows.depth(i),
        })
        .collect()
}

fn collapsed_of<C: Nested + ?Sized>(rows: &C) -> HashSet<C::Key> {
    (0..rows.len())
        .filter(|&i| rows.collapsed(i))
        .map(|i| rows.key(i))
        .collect()
}

fn hidden<K: Eq + Hash>(rows: &[Row<K>], collapsed: &HashSet<K>, block: &HashSet<&K>) -> Vec<bool> {
    let mut others_cut: Option<usize> = None;
    let mut block_cut: Option<usize> = None;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if others_cut.is_some_and(|d| row.depth <= d) {
            others_cut = None;
        }
        if block_cut.is_some_and(|d| row.depth <= d) {
            block_cut = None;
        }
        let in_block = block.contains(&row.key);
        let cut = match in_block {
            true => &mut block_cut,
            false => &mut others_cut,
        };
        let hides = cut.is_some();
        if !hides && collapsed.contains(&row.key) {
            *cut = Some(row.depth);
        }
        out.push(hides);
    }
    out
}

fn slots<K: Eq + Hash>(
    shown: &Moving<K>,
    collapsed: &HashSet<K>,
    max_depth: Option<usize>,
) -> Slots {
    let block: HashSet<&K> = shown.keys.iter().collect();
    let hidden = hidden(&shown.rows, collapsed, &block);
    let head = shown.rows.iter().position(|r| r.key == shown.key);
    let others: Vec<usize> = (0..shown.rows.len())
        .filter(|&i| !hidden[i] && !block.contains(&shown.rows[i].key))
        .collect();
    let head = head.unwrap_or(shown.rows.len());
    Slots {
        slot: others.iter().filter(|&&i| i < head).count(),
        depth: shown.rows.get(head).map_or(0, |r| r.depth),
        deepest: block_max_depth(&shown.rows, &block, max_depth),
        others,
    }
}

fn places<K>(rows: &[Row<K>]) -> Vec<Place> {
    let mut open: Vec<usize> = Vec::new();
    let mut counts = vec![0; rows.len() + 1];
    let mut places = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        while open.last().is_some_and(|&j| rows[j].depth >= row.depth) {
            open.pop();
        }
        let parent = open.last().copied();
        let siblings = parent.map_or(0, |j| j + 1);
        counts[siblings] += 1;
        places.push(Place {
            parent,
            position: counts[siblings],
            set_size: 0,
        });
        open.push(i);
    }
    for place in &mut places {
        place.set_size = counts[place.parent.map_or(0, |j| j + 1)];
    }
    places
}

fn message<K: Clone + Eq>(kind: MessageKind, key: &K, rows: &[Row<K>]) -> Option<Message<K>> {
    let at = rows.iter().position(|r| r.key == *key)?;
    let place = places(rows)[at];
    Some(Message {
        kind,
        key: key.clone(),
        parent: place.parent.map(|p| rows[p].key.clone()),
        level: rows[at].depth + 1,
        position: place.position,
        total: place.set_size,
    })
}

fn commit<K: Clone + Eq>(
    rows: Vec<Row<K>>,
    key: &K,
    reason: Reason,
    refused: Option<Message<K>>,
) -> Option<Commit<K>> {
    let landed = message(MessageKind::Drop, key, &rows)?;
    Some(Commit {
        key: key.clone(),
        parent: landed.parent.clone(),
        index: landed.position - 1,
        reason,
        landed,
        refused,
        rows,
    })
}

/// Where the item at `was[at]` goes in `rest`, the app's rows now without its block, and at what
/// depth: after the nearest sibling before it that is still under their parent, else before the
/// next such sibling, else first under that parent. With that parent gone, it goes before the
/// next row that is still there, at the depth it had. Vercel's `anchorIn`, with its fallback.
fn anchor<K: Eq + Hash>(was: &[Row<K>], at: usize, rest: &[Row<K>]) -> (usize, usize) {
    let index: HashMap<&K, usize> = rest.iter().enumerate().map(|(i, r)| (&r.key, i)).collect();
    let (were, are) = (places(was), places(rest));
    let parent = were[at].parent;
    let parent_key = parent.map(|p| &was[p].key);
    let sibling = |i: usize| {
        let &now = index.get(&was[i].key)?;
        let stayed = are[now].parent.map(|p| &rest[p].key) == parent_key;
        (were[i].parent == parent && stayed).then_some(now)
    };
    if let Some(before) = (0..at).rev().find_map(sibling) {
        return (subtree_end(rest, before), rest[before].depth);
    }
    if let Some(after) = (at + 1..was.len()).find_map(sibling) {
        return (after, rest[after].depth);
    }
    let Some(parent_key) = parent_key else {
        return (0, 0);
    };
    if let Some(&parent) = index.get(parent_key) {
        return (parent + 1, rest[parent].depth + 1);
    }
    let mut later = was[subtree_end(was, at)..].iter();
    let next = later.find_map(|r| index.get(&r.key).copied());
    (next.unwrap_or(rest.len()), was[at].depth)
}

fn rebased<K: Clone + Eq + Hash>(
    draft: Draft<K>,
    now: &[Row<K>],
    max_depth: Option<usize>,
) -> Option<Draft<K>> {
    let Draft {
        shown,
        placed_by_user,
        aim,
    } = draft;
    let index = now.iter().position(|r| r.key == shown.key)?;
    let keys: Vec<K> = now[index..subtree_end(now, index)]
        .iter()
        .map(|r| r.key.clone())
        .collect();
    let rows = match placed_by_user {
        false => now.to_vec(),
        true => {
            let at = shown.rows.iter().position(|r| r.key == shown.key)?;
            let rest = [&now[..index], &now[index + keys.len()..]].concat();
            let (to, depth) = anchor(&shown.rows, at, &rest);
            let before = rest.get(to).map(|r| &r.key);
            placed_rows(now, &shown.key, before, depth as i64, max_depth)
                .unwrap_or_else(|| now.to_vec())
        }
    };
    Some(Draft {
        shown: Moving {
            keys,
            rows,
            ..shown
        },
        placed_by_user,
        aim,
    })
}
