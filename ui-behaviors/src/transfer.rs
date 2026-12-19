//! Moving items between lists, as vercel's `createTransfer`
//! (`packages/core/src/foundation/drag-and-drop/transfer.ts`), such as cards across a kanban
//! board's columns. It is a reorder across lists, with the rules of [`crate::reorder`]. An item
//! picked up with the keyboard or dragged with a pointer moves through a draft of every list,
//! which the host renders as it moves. Only the drop hands the new lists to the app, as one
//! [`Commit`]. A group, such as the selection, moves with the item as one block, as vercel's
//! `group` option has it.
//!
//! The lists run top to bottom, and the app gives them in the order Left and Right go through
//! them ([`Lists`]). The keys follow vercel:
//!
//! - Space or Enter picks an item up. A disabled item can't be picked up.
//! - While an item is up, Up and Down move it one place in its list, and Home and End to either
//!   end. Left and Right move it to the next list before or after its own that takes it, at the
//!   same place, or that list's end when it is shorter. Right to left swaps Left and Right.
//!   With Alt, ⌘ or Control, Left and Right move nothing, and Up, Down, Home and End still move,
//!   as in vercel's transfer. Space or Enter drops it, Escape puts it back, and Tab puts it back
//!   and lets focus move on, as does focus that goes anywhere else ([`Transfer::focus_left`]).
//!   Every other key is swallowed while an item is up.
//! - A press drags an item once the pointer travels [`THRESHOLD`] points, so a click stays a
//!   click. The item goes to the list whose rect holds the pointer, else the nearest one, and
//!   there after every other item whose middle the pointer is below. A release drops it, and a
//!   cancel puts it back.
//!
//! A list that doesn't take the item ([`Lists::accepts`]) is passed over by Left and Right, and a
//! drag over it leaves the item where the last move showed it. Moving within its own list never
//! asks.
//!
//! The group that moves with the item picked up comes from the host at the pickup
//! ([`Transfer::on_key`], [`Transfer::drag_to`], [`Transfer::grab`]), and can hold items of
//! several lists. They gather into one block where the picked-up item is, in the app's order of
//! the lists and their items, and the block moves as one from there. An item of the group that
//! is disabled, or that the picked-up item's list doesn't take, stays behind. A list takes the
//! block only when it takes every item of it that it doesn't hold, and Left, Right and a drag
//! pass over it otherwise. [`Lists::accepts`] is asked one item at a time, so a list with room
//! for one more takes a block of three, as in vercel. An app with such a limit refuses the
//! [`Commit`] that overfills it.
//!
//! What a reader hears at each step is a [`Message`], which names the list the item is in. The
//! host words it, as vercel's `transferMessage` does in English, and says it assertively.
//!
//! The app owns the lists. The transfer keeps keys only and reads the lists on every call. Lists
//! the app changes mid-move rebase the move, as vercel's draft does. Before the user moves the
//! item, the draft is the app's lists with the group gathered again, and an item gathered into
//! the picked-up item's list isn't asked again. The drop asks: when that list no longer takes it,
//! the drop puts the block back and commits nothing. After the user moves it, the block stays in
//! the list the user moved it to, with as many items before it as it followed there that the
//! list still holds. An item of the group the app removes leaves the block. A picked-up item the
//! app removes ends the move, and so does a list the block was moved to that the app removes or
//! that stops taking an item of the block, though its items stay as they were.
//! [`Transfer::shown`] shows the app's lists from then on, and the next call that takes
//! `&mut self` ends the move ([`Transfer::rebase`]).
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Transfer::shown`] gives the lists to render. A drop hands the
//!   app a [`Commit`] at once, and the draft ends there. Vercel keeps the draft until a
//!   controlled value arrives, since its owner applies the value later.
//! - A move rebases at each call, on the lists and [`Lists::accepts`] as they are then. Two
//!   changes between calls rebase as one, where vercel rebases at each change to its state.
//! - [`Change::from`] is the list the app's lists hold the item in when it drops. Vercel keeps
//!   the list from before an app change that leaves its draft as it shows, such as the app moving
//!   the item to where the draft has it.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - Hit testing reads the rects the host passes for each list and item, as the host last laid
//!   them out. Vercel reads each bound element's `getBoundingClientRect`. A list with no rect
//!   takes no part, as vercel skips a list whose element left the page. Of two lists as near to
//!   the pointer, the first in the app's order wins. Vercel's first bound wins.
//! - An item with no rect, such as one the host didn't build, takes no part. The item goes after
//!   every item with a rect it is below and before every other one, and keeps its place among the
//!   items with no rect between them, as in [`crate::reorder`]. Vercel gives such an item a middle
//!   of 0, so the pointer is always below it.
//! - A move to a list the app's lists don't hold does nothing. Vercel's `moveTo` adds that list
//!   to the value.
//! - The host handles the pointer's events, such as capture, the click a release sends, pointer
//!   types, buttons and an event already handled. Escape ends a drag through [`Transfer::end`]
//!   with [`DragEnd::Cancel`]. A press while a drag is still open cancels that drag first, as
//!   vercel's drag session does for a release it missed. A press while the keyboard holds an item
//!   starts nothing, as in vercel.
//! - HTML drag events, the copy that follows the pointer and auto-scrolling are the host's
//!   ([`crate::drag::edge_velocity`]).
//! - [`Outcome::said`] is the last message of a call. A press that starts a drag and moves the
//!   item in one call says the move, as vercel's announcer keeps the latest of one turn.
//! - The host says when focus leaves the picked-up item ([`Transfer::focus_left`]). Vercel
//!   listens for it, and only once a key picked an item up, not code.
//! - [`Outcome::focus`] names the item a keyboard step leaves focus on. Vercel also finds which
//!   element inside the item had focus, and gives it focus again after a pointer drop moved the
//!   item to another list. The host knows its elements, and keeps focus on the one it rebuilt.
//! - An item's name is its [`Collection::label`] and a list's its [`Lists::label`]. Vercel reads
//!   its `label` and `listLabel` options, else the item's text and the list's key.
//! - Vercel's `accepts`, `disabled` and `order` options are [`Lists::accepts`],
//!   [`Collection::disabled`] and the order of [`Lists`].
//! - [`Transfer::move_item`]'s [`Change::index`] is where the item lands, the index asked for
//!   clamped to the list. Vercel's `move` hands its `set` the index asked for, so a move to index 6
//!   of a list that ends up holding two items says 6 there and 1 here.
//! - The group is an argument of each call that can pick an item up, read once at the pickup.
//!   Vercel reads its `group` option there.
//! - A move asks whether a list takes the block of the app's lists as they are, not of the
//!   draft's, as the rebase after it does, so no move is said that the next call undoes. Vercel's
//!   `moveTo` asks of the draft's lists. A drop asks the same of the list the block is in.
//! - A drag's pickup gathers the group before its first hit test, as vercel's does. The host laid
//!   the items out before the gather, so that test reads each item in the rect of the place it
//!   takes in its list once gathered, which is exact when the items are the same size, and an
//!   item past the end of what its list drew has none. Vercel's list renders the gathered lists
//!   before it reads the rects.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD};
use crate::geometry::{Point, Rect};
use crate::reorder::{Layout, MessageKind, Reason, landing};
use crate::{Collection, KeyName, KeyPress, LayoutDirection};

/// The app's lists, in the order Left and Right go through them, each holding its items in
/// display order. An item's key is unique across every list. Like a [`Collection`], it is read by
/// index on every call.
pub trait Lists {
    /// A list's identity, stable across changes. Cheap to clone and hash.
    type List: Clone + Eq + Hash + Debug;
    /// The items one list holds.
    type Items: Collection + ?Sized;

    /// How many lists there are now.
    fn len(&self) -> usize;

    /// Whether there are no lists.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The key of the list at `index`.
    fn list(&self, index: usize) -> Self::List;

    /// The items of the list at `index`.
    fn items(&self, index: usize) -> &Self::Items;

    /// What a reader hears for the list at `index`.
    fn label(&self, index: usize) -> Cow<'_, str>;

    /// Whether `list` takes `item` from another list, like a column at its limit. Vercel's
    /// `accepts`. The default takes every item.
    fn accepts(&self, item: &ItemKey<Self>, list: &Self::List) -> bool {
        let _ = (item, list);
        true
    }
}

/// The key of an item of `C`.
pub type ItemKey<C> = <<C as Lists>::Items as Collection>::Key;

/// What a reader hears after a step, as data, like vercel's `TransferMessage`. The host words it,
/// and names the item and the list by their labels. Vercel's English is "Picked up Boots, Closet,
/// position 2 of 3.", "Boots, Bag, position 3 of 3.", "Dropped Boots in Bag, position 3 of 3."
/// and "Moved Boots back to Closet, position 2 of 3.", with "3 items" for the name when 3 items
/// move together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message<L, K> {
    /// What happened.
    pub kind: MessageKind,
    /// The item picked up.
    pub key: K,
    /// How many items move together, the picked-up one included.
    pub count: usize,
    /// The list the item is in. A pickup, a move and a drop read it in the draft, and a cancel in
    /// the app's lists.
    pub list: L,
    /// The item's place in that list, from 1.
    pub position: usize,
    /// How many items that list has.
    pub total: usize,
}

/// What a drop changes, as vercel's `set` gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change<L, K> {
    /// Every list with its items in their new order, in the app's order of the lists.
    pub lists: Vec<(L, Vec<K>)>,
    /// The item picked up.
    pub key: K,
    /// The list it was in.
    pub from: L,
    /// Every item that moved, the picked-up one included, each with the list it was in, in the
    /// app's order of the lists and their items. Vercel's `moved`.
    pub moved: Vec<(K, L)>,
    /// The list it is in now.
    pub to: L,
    /// Its place in `to`, from 0.
    pub index: usize,
    /// Why the lists changed.
    pub reason: Reason,
}

/// New lists for the app to take. The app moves its items to `change.lists`, or keeps them, and
/// the host says `landed` or `refused` by what the app did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit<L, K> {
    /// What changes.
    pub change: Change<L, K>,
    /// What a reader hears once the app takes the change.
    pub landed: Message<L, K>,
    /// What a reader hears when the app keeps its lists, which puts the item back where it was.
    /// `None` for [`Reason::Code`], which vercel says nothing for.
    pub refused: Option<Message<L, K>>,
}

/// What a call did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<L, K> {
    /// The key was the transfer's, so the host stops it there. Only [`Transfer::on_key`] sets it,
    /// and every other call leaves it `false`.
    pub handled: bool,
    /// What a reader hears now. `None` when the call commits, since the [`Commit`] carries what
    /// it says.
    pub said: Option<Message<L, K>>,
    /// A drop that changes the lists.
    pub commit: Option<Commit<L, K>>,
    /// The item to keep focus on, with its ring, after a keyboard step moved it or put it back.
    pub focus: Option<K>,
}

impl<L, K> Default for Outcome<L, K> {
    fn default() -> Self {
        Outcome {
            handled: false,
            said: None,
            commit: None,
            focus: None,
        }
    }
}

impl<L, K> Outcome<L, K> {
    fn swallowed() -> Self {
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    }

    fn swallowing(self) -> Self {
        Outcome {
            handled: true,
            ..self
        }
    }
}

/// What [`Transfer::press`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed<L, K> {
    /// The press's token for [`Transfer::drag_to`] and [`Transfer::end`]. `None` when the press
    /// starts nothing, because the keyboard holds an item or the point isn't finite.
    pub id: Option<DragId>,
    /// What a reader hears when the press cancels a drag whose release was missed.
    pub outcome: Outcome<L, K>,
}

/// The move in progress, as the lists are now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moving<L, K> {
    /// The item picked up.
    pub key: K,
    /// Every item moving together, the picked-up one included, in the order they show.
    pub keys: Vec<K>,
    /// The list it was in when picked up, or the one the app since moved it to.
    pub from: L,
    /// Every list as it shows now, the moving item included, in the app's order of the lists.
    pub lists: Vec<(L, Vec<K>)>,
    /// A pointer drags it, rather than the keyboard moving it.
    pub pointer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft<L, K> {
    shown: Moving<L, K>,
    placed_by_user: bool,
}

/// Moves between the app's lists. It holds the move in progress, if any, and the pointer's
/// press. `L` is a list's key and `K` an item's. The app's lists are the value, and every call
/// reads them as they are.
#[derive(Clone, Debug)]
pub struct Transfer<L, K> {
    draft: Option<Draft<L, K>>,
    drags: DragSession<K, ()>,
}

impl<L: Clone + Eq + Hash, K: Clone + Eq + Hash> Default for Transfer<L, K> {
    fn default() -> Self {
        Transfer::new()
    }
}

impl<L: Clone + Eq + Hash, K: Clone + Eq + Hash> Transfer<L, K> {
    /// Nothing picked up.
    pub fn new() -> Self {
        Transfer {
            draft: None,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// An item is picked up, or a press is open. A host measures the lists and the items for the
    /// hit tests while this holds.
    pub fn is_active(&self) -> bool {
        self.draft.is_some() || !self.drags.is_idle()
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The move in progress, rebased on `lists`. O(n) in the items of every list.
    pub fn moving<C>(&self, lists: &C) -> Option<Moving<L, K>>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let draft = self.draft.clone()?;
        rebased(draft, board_of(lists), lists).map(|draft| draft.shown)
    }

    /// Every list to show, with its items in order. They are the draft's while an item moves,
    /// else the app's. O(n) in the items of every list.
    pub fn shown<C>(&self, lists: &C) -> Vec<(L, Vec<K>)>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        match self.moving(lists) {
            Some(moving) => moving.lists,
            None => board_of(lists),
        }
    }

    /// A key pressed on item `on`, in a window laid out in `dir`, which swaps Left and Right right
    /// to left. `group` gives what moves with `on`, such as the selection when it holds `on`. It
    /// runs once, only when this call picks `on` up, and an empty group moves `on` alone. The
    /// pickup reads the lists as `group` leaves them, and picks nothing up when `on` is gone from
    /// them. O(n) in the items of every list, times the lists Left or Right passes over.
    pub fn on_key<C>(
        &mut self,
        lists: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
        group: impl FnOnce(&K) -> Vec<K>,
    ) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        let modified = press.mods.alt || press.mods.primary || press.mods.secondary;
        let Some(draft) = &self.draft else {
            if modified || !matches!(press.key, KeyName::Space | KeyName::Enter) {
                return Outcome::default();
            }
            return (self.lift(lists, on, group, false))
                .map_or_else(Outcome::default, Outcome::swallowing);
        };
        if draft.shown.pointer {
            return Outcome::swallowed();
        }
        let Some((list, index)) = block_at(&draft.shown) else {
            return Outcome::swallowed();
        };
        let across = match (press.key, dir) {
            (KeyName::Left, LayoutDirection::LeftToRight)
            | (KeyName::Right, LayoutDirection::RightToLeft) => Some(Across::Back),
            (KeyName::Right, LayoutDirection::LeftToRight)
            | (KeyName::Left, LayoutDirection::RightToLeft) => Some(Across::On),
            _ => None,
        };
        let moved = match press.key {
            KeyName::Tab => return self.put_back(lists, false),
            KeyName::Space | KeyName::Enter => return self.land(lists, Reason::Key).swallowing(),
            KeyName::Escape => return self.put_back(lists, true).swallowing(),
            KeyName::Up => self.step_to(lists, list, index.saturating_sub(1)),
            KeyName::Down => self.step_to(lists, list, index + 1),
            KeyName::Home => self.step_to(lists, list, 0),
            KeyName::End => self.step_to(lists, list, usize::MAX),
            _ => match across {
                Some(across) if !modified => self.across(lists, list, index, across),
                _ => None,
            },
        };
        moved.unwrap_or_default().swallowing()
    }

    /// A pointer pressed item `on` at `at`. A drag starts once it travels [`THRESHOLD`] points,
    /// and picks `on` up with its group ([`Transfer::drag_to`]). A press while a drag is still
    /// open cancels that drag. O(n) in the items of every list.
    pub fn press<C>(&mut self, lists: &C, on: &K, at: Point) -> Pressed<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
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
            Some(_) => self.put_back(lists, false),
            None => Outcome::default(),
        };
        Pressed {
            id: Some(began.id),
            outcome,
        }
    }

    /// The pointer of press `id` moved to `at`. Once past the threshold the press picks its item
    /// up with what `group` gives, as [`Transfer::on_key`] does, and the block goes where the
    /// pointer is, by `list_rect` of each list and `item_rect` of each item, where the host last
    /// laid them out, or `None` for one it didn't. `group` runs once, only when this call picks
    /// the item up, and the pickup reads the lists as `group` leaves them. An item that can't be
    /// picked up, or that `group` removes, ends the press. O(n) in the items of every list, and
    /// one rect call per list and per item of the list the pointer is in.
    pub fn drag_to<C>(
        &mut self,
        lists: &C,
        id: DragId,
        at: Point,
        list_rect: impl Fn(&L) -> Option<Rect>,
        item_rect: impl Fn(&K) -> Option<Rect>,
        group: impl FnOnce(&K) -> Vec<K>,
    ) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        let picked = match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => return Outcome::default(),
            DragMove::Activated { data, .. } => data.clone(),
            DragMove::Moved { .. } => return self.track(lists, at, list_rect, item_rect),
        };
        let laid_out = board_of(lists);
        let Some(lifted) = self.lift(lists, &picked, group, true) else {
            self.drags.abort();
            return Outcome::default();
        };
        // Each gathered list's rows take the slots its own list was laid out in, matched by the
        // list's key, since `group` may have changed the app's lists or their order.
        let place: HashMap<K, K> = (self.draft.iter())
            .flat_map(|draft| draft.shown.lists.iter())
            .filter_map(|(list, shown)| {
                let (_, laid) = laid_out.iter().find(|(l, _)| l == list)?;
                Some(shown.iter().cloned().zip(laid.iter().cloned()))
            })
            .flatten()
            .collect();
        let rect = |k: &K| place.get(k).and_then(&item_rect);
        let moved = self.track(lists, at, list_rect, rect);
        Outcome {
            said: moved.said.or(lifted.said),
            ..lifted
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release drops the item
    /// where the last move showed it, and a cancel puts it back. A press released before the
    /// threshold was a click and does nothing. O(n) in the items of every list.
    pub fn end<C>(&mut self, lists: &C, id: DragId, end: DragEnd) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        match self.drags.end(id, end) {
            None | Some(DragOutcome::ReleasedBeforeSlop { .. }) => Outcome::default(),
            Some(DragOutcome::Committed { .. }) => self.land(lists, Reason::Drag),
            Some(DragOutcome::Cancelled { .. }) => self.put_back(lists, true),
        }
    }

    /// Picks `key` up with `group`, as Space does. Nothing when an item is already up, or `key` is
    /// in no list or is disabled. O(n) in the items of every list.
    pub fn grab<C>(&mut self, lists: &C, key: &K, group: &[K]) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        self.lift(lists, key, |_| group.to_vec(), false)
            .unwrap_or_default()
    }

    /// Moves the picked-up block to `index` among the other items of `list`, from 0, clamped to
    /// that list. Nothing when the block is there already, the app's lists don't hold `list`, or
    /// `list` doesn't take an item of the block it doesn't hold. Vercel's `moveTo`. O(n) in the
    /// items of every list.
    pub fn move_to<C>(&mut self, lists: &C, list: &L, index: usize) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        let Some(draft) = &self.draft else {
            return Outcome::default();
        };
        let Some(at) = draft.shown.lists.iter().position(|(l, _)| l == list) else {
            return Outcome::default();
        };
        self.step_to(lists, at, index).unwrap_or_default()
    }

    /// Drops the picked-up item where it is, as Space does. O(n) in the items of every list.
    pub fn drop_item<C>(&mut self, lists: &C) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        self.end_pointer();
        self.land(lists, Reason::Key)
    }

    /// Puts the picked-up item back where it was, as Escape does. O(n) in the items of every
    /// list.
    pub fn cancel<C>(&mut self, lists: &C) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        self.end_pointer();
        self.put_back(lists, true)
    }

    /// Focus went to something outside the picked-up item, so a move the keys made is put back
    /// and said, as Tab does, and asks for no focus. A pointer's move, or no move, is left
    /// alone. The host calls it when focus reaches another element, not when the window blurs or
    /// focus goes nowhere. O(n) in the items of every list.
    pub fn focus_left<C>(&mut self, lists: &C) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        self.rebase(lists);
        match &self.draft {
            Some(draft) if !draft.shown.pointer => self.put_back(lists, false),
            _ => Outcome::default(),
        }
    }

    /// Rebases the move on `lists` and keeps it, as every call here that takes `&mut self` does
    /// first. A host calls it when it sees the app's lists or what they accept change, so the move
    /// follows each change as vercel's does, and a move that change ends stays ended. O(n) in the
    /// items of every list.
    pub fn rebase<C>(&mut self, lists: &C)
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let pointer = draft.shown.pointer;
        self.draft = rebased(draft, board_of(lists), lists);
        if self.draft.is_none() && pointer {
            self.drags.abort();
        }
    }

    /// Moves `key` alone to `index` in `list` at once, like a "Move to Done" button. `None` when
    /// `key` is in no list, the app's lists don't hold `list`, `list` is another list that doesn't
    /// take `key`, or `key` is there already. A disabled item moves too, as in vercel. O(n) in the
    /// items of every list.
    pub fn move_item<C>(&self, lists: &C, key: &K, list: &L, index: usize) -> Option<Commit<L, K>>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let now = board_of(lists);
        let (from, _) = place_of(&now, key)?;
        let to = now.iter().position(|(l, _)| l == list)?;
        let keys = std::slice::from_ref(key);
        if !takes(lists, &now[to], keys) {
            return None;
        }
        let lists = transferred(&now, keys, to, index);
        if lists == now {
            return None;
        }
        let landed = message(MessageKind::Drop, key, &lists, 1)?;
        let index = place_of(&lists, key)?.1;
        Some(Commit {
            change: Change {
                key: key.clone(),
                from: now[from].0.clone(),
                moved: vec![(key.clone(), now[from].0.clone())],
                to: list.clone(),
                index,
                reason: Reason::Code,
                lists,
            },
            landed,
            refused: None,
        })
    }

    fn end_pointer(&mut self) {
        if self.draft.as_ref().is_some_and(|d| d.shown.pointer) {
            self.drags.abort();
        }
    }

    fn lift<C>(
        &mut self,
        lists: &C,
        key: &K,
        group: impl FnOnce(&K) -> Vec<K>,
        pointer: bool,
    ) -> Option<Outcome<L, K>>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        if self.draft.is_some() {
            return None;
        }
        let find =
            |key: &K| (0..lists.len()).find_map(|i| Some((i, lists.items(i).index_of(key)?)));
        let (list, at) = find(key)?;
        if lists.items(list).disabled(at) {
            return None;
        }
        let group = group(key);
        let (list, _) = find(key)?;
        let from = lists.list(list);
        let group: HashSet<&K> = group.iter().collect();
        let mut keys = Vec::new();
        for i in 0..lists.len() {
            let items = lists.items(i);
            for at in 0..items.len() {
                let k = items.key(at);
                let joins = group.contains(&k)
                    && !items.disabled(at)
                    && (i == list || lists.accepts(&k, &from));
                if k == *key || joins {
                    keys.push(k);
                }
            }
        }
        let now = gathered(&board_of(lists), list, key, &keys);
        let said = message(MessageKind::Grab, key, &now, keys.len())?;
        let focus = (!pointer && keys.len() > 1).then(|| key.clone());
        self.draft = Some(Draft {
            shown: Moving {
                key: key.clone(),
                keys,
                from,
                lists: now,
                pointer,
            },
            placed_by_user: false,
        });
        Some(Outcome {
            said: Some(said),
            focus,
            ..Outcome::default()
        })
    }

    fn step_to<C>(&mut self, lists: &C, list: usize, index: usize) -> Option<Outcome<L, K>>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let draft = self.draft.as_mut()?;
        let shown = &mut draft.shown;
        let to = &shown.lists.get(list)?.0;
        if !takes_now(lists, to, &shown.keys) {
            return None;
        }
        let next = transferred(&shown.lists, &shown.keys, list, index);
        if next == shown.lists {
            return None;
        }
        shown.lists = next;
        draft.placed_by_user = true;
        Some(Outcome {
            handled: false,
            said: message(
                MessageKind::Move,
                &shown.key,
                &shown.lists,
                shown.keys.len(),
            ),
            commit: None,
            focus: (!shown.pointer).then(|| shown.key.clone()),
        })
    }

    fn across<C>(
        &mut self,
        lists: &C,
        list: usize,
        index: usize,
        across: Across,
    ) -> Option<Outcome<L, K>>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let count = self.draft.as_ref()?.shown.lists.len();
        let next = |at: usize| match across {
            Across::Back => at.checked_sub(1),
            Across::On => Some(at + 1).filter(|&at| at < count),
        };
        let mut at = next(list);
        while let Some(to) = at {
            if let Some(moved) = self.step_to(lists, to, index) {
                return Some(moved);
            }
            at = next(to);
        }
        None
    }

    fn track<C>(
        &mut self,
        lists: &C,
        at: Point,
        list_rect: impl Fn(&L) -> Option<Rect>,
        item_rect: impl Fn(&K) -> Option<Rect>,
    ) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let Some(shown) = self.draft.as_ref().map(|d| &d.shown).filter(|s| s.pointer) else {
            return Outcome::default();
        };
        let nearest = (shown.lists.iter().enumerate())
            .filter_map(|(i, (list, _))| Some((i, distance(at, list_rect(list)?))))
            .fold(None, |best: Option<(usize, f64)>, (i, d)| match best {
                Some((_, nearest)) if nearest <= d => best,
                _ => Some((i, d)),
            });
        let Some((list, _)) = nearest else {
            return Outcome::default();
        };
        let moving: HashSet<&K> = shown.keys.iter().collect();
        let keys = &shown.lists[list].1;
        let others: Vec<&K> = keys.iter().filter(|k| !moving.contains(k)).collect();
        let now = (shown.keys.first()).and_then(|first| keys.iter().position(|k| k == first));
        let index = landing(&others, item_rect, at, Layout::Vertical, false, now);
        self.step_to(lists, list, index).unwrap_or_default()
    }

    fn land<C>(&mut self, lists: &C, reason: Reason) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        let count = shown.keys.len();
        let focus = (!shown.pointer).then(|| shown.key.clone());
        let Some((to, index)) = place_of(&shown.lists, &shown.key) else {
            return Outcome::default();
        };
        if !takes_now(lists, &shown.lists[to].0, &shown.keys) {
            // A list that stopped taking an item gathered into it before the user moved the
            // block, which a rebase doesn't ask again, takes no drop of it either.
            return Outcome {
                said: message(MessageKind::Cancel, &shown.key, &board_of(lists), count),
                focus,
                ..Outcome::default()
            };
        }
        let Some(landed) = message(MessageKind::Drop, &shown.key, &shown.lists, count) else {
            return Outcome::default();
        };
        let now = board_of(lists);
        if shown.lists == now {
            return Outcome {
                said: Some(landed),
                focus,
                ..Outcome::default()
            };
        }
        let member: HashSet<&K> = shown.keys.iter().collect();
        let moved = (now.iter())
            .flat_map(|(list, keys)| {
                let moving = keys.iter().filter(|k| member.contains(k));
                moving.map(move |k| (k.clone(), list.clone()))
            })
            .collect();
        Outcome {
            handled: false,
            said: None,
            commit: Some(Commit {
                refused: message(MessageKind::Cancel, &shown.key, &now, count),
                landed,
                change: Change {
                    to: shown.lists[to].0.clone(),
                    index,
                    key: shown.key,
                    from: shown.from,
                    moved,
                    reason,
                    lists: shown.lists,
                },
            }),
            focus,
        }
    }

    fn put_back<C>(&mut self, lists: &C, refocus: bool) -> Outcome<L, K>
    where
        C: Lists<List = L> + ?Sized,
        C::Items: Collection<Key = K>,
    {
        let Some(Draft { shown, .. }) = self.draft.take() else {
            return Outcome::default();
        };
        let count = shown.keys.len();
        Outcome {
            handled: false,
            said: message(MessageKind::Cancel, &shown.key, &board_of(lists), count),
            commit: None,
            focus: (!shown.pointer && refocus).then_some(shown.key),
        }
    }
}

#[derive(Clone, Copy)]
enum Across {
    Back,
    On,
}

fn board_of<C: Lists + ?Sized>(lists: &C) -> Vec<(C::List, Vec<ItemKey<C>>)> {
    (0..lists.len())
        .map(|i| {
            let items = lists.items(i);
            (
                lists.list(i),
                (0..items.len()).map(|at| items.key(at)).collect(),
            )
        })
        .collect()
}

fn place_of<L, K: Eq>(board: &[(L, Vec<K>)], key: &K) -> Option<(usize, usize)> {
    (board.iter().enumerate())
        .find_map(|(list, (_, keys))| Some((list, keys.iter().position(|k| k == key)?)))
}

/// The list the block shows in and its place among the other items there, from 0.
fn block_at<L, K: Eq>(shown: &Moving<L, K>) -> Option<(usize, usize)> {
    place_of(&shown.lists, shown.keys.first()?)
}

/// Whether `list` takes every one of `keys` it doesn't hold, vercel's `takes`.
fn takes<C: Lists + ?Sized>(
    lists: &C,
    (list, holds): &(C::List, Vec<ItemKey<C>>),
    keys: &[ItemKey<C>],
) -> bool {
    let holds: HashSet<&ItemKey<C>> = holds.iter().collect();
    (keys.iter()).all(|k| holds.contains(k) || lists.accepts(k, list))
}

/// Whether `list` takes every one of `keys` the app's lists don't hold in it now, as the next
/// rebase asks. `false` for a list the app's lists don't hold.
fn takes_now<C: Lists + ?Sized>(lists: &C, list: &C::List, keys: &[ItemKey<C>]) -> bool {
    let Some(at) = (0..lists.len()).find(|&i| lists.list(i) == *list) else {
        return false;
    };
    let holds = lists.items(at);
    (keys.iter()).all(|k| holds.index_of(k).is_some() || lists.accepts(k, list))
}

/// `board` with `keys` taken out and put in `list` at `index` among the rest, clamped, as one
/// block in the order of `keys`. Vercel's `transferred`.
fn transferred<L: Clone, K: Clone + Eq + Hash>(
    board: &[(L, Vec<K>)],
    keys: &[K],
    list: usize,
    index: usize,
) -> Vec<(L, Vec<K>)> {
    let moving: HashSet<&K> = keys.iter().collect();
    let mut next: Vec<(L, Vec<K>)> = (board.iter())
        .map(|(l, held)| {
            let rest = held.iter().filter(|k| !moving.contains(k)).cloned();
            (l.clone(), rest.collect())
        })
        .collect();
    if let Some((_, held)) = next.get_mut(list) {
        let at = index.min(held.len());
        held.splice(at..at, keys.iter().cloned());
    }
    next
}

/// `board` with `keys` gathered into one block where `key` is in `list`. Vercel's `gathered`.
fn gathered<L: Clone, K: Clone + Eq + Hash>(
    board: &[(L, Vec<K>)],
    list: usize,
    key: &K,
    keys: &[K],
) -> Vec<(L, Vec<K>)> {
    let Some((_, held)) = board.get(list).filter(|_| keys.len() > 1) else {
        return board.to_vec();
    };
    let member: HashSet<&K> = keys.iter().collect();
    let at = held.iter().position(|k| k == key).unwrap_or_default();
    let before = held[..at].iter().filter(|k| !member.contains(k)).count();
    transferred(board, keys, list, before)
}

fn rebased<C>(
    draft: Draft<C::List, ItemKey<C>>,
    now: Vec<(C::List, Vec<ItemKey<C>>)>,
    lists: &C,
) -> Option<Draft<C::List, ItemKey<C>>>
where
    C: Lists + ?Sized,
{
    let Draft {
        shown,
        placed_by_user,
    } = draft;
    let (home, _) = place_of(&now, &shown.key)?;
    let from = now[home].0.clone();
    let member: HashSet<&ItemKey<C>> = shown.keys.iter().collect();
    let keys: Vec<ItemKey<C>> = (now.iter().flat_map(|(_, held)| held))
        .filter(|k| member.contains(k))
        .cloned()
        .collect();
    let shown_lists = match placed_by_user {
        false => gathered(&now, home, &shown.key, &keys),
        true => {
            let (list, at) = block_at(&shown)?;
            let list = &shown.lists[list];
            let to = now.iter().position(|(l, _)| *l == list.0)?;
            if !takes(lists, &now[to], &keys) {
                return None;
            }
            let present: HashSet<&ItemKey<C>> = now[to].1.iter().collect();
            let index = list.1[..at].iter().filter(|k| present.contains(k)).count();
            transferred(&now, &keys, to, index)
        }
    };
    Some(Draft {
        shown: Moving {
            keys,
            from,
            lists: shown_lists,
            ..shown
        },
        placed_by_user,
    })
}

fn message<L: Clone, K: Clone + Eq>(
    kind: MessageKind,
    key: &K,
    board: &[(L, Vec<K>)],
    count: usize,
) -> Option<Message<L, K>> {
    let (list, at) = place_of(board, key)?;
    let (list, keys) = &board[list];
    Some(Message {
        kind,
        key: key.clone(),
        count,
        list: list.clone(),
        position: at + 1,
        total: keys.len(),
    })
}

fn distance(at: Point, rect: Rect) -> f64 {
    let dx = (rect.x - at.x).max(at.x - rect.right()).max(0.0);
    let dy = (rect.y - at.y).max(at.y - rect.bottom()).max(0.0);
    dx.hypot(dy)
}
