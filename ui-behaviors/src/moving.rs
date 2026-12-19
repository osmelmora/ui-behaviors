//! Moving items in two dimensions, as stickers on a board, nodes on a canvas or windows on a
//! desktop, as vercel's `createMove`
//! (`packages/core/src/foundation/direct-manipulation/move.ts`). A pointer drags one item, or
//! its group, through a draft offset that the host draws. Only the drop hands the new
//! positions to the app, as one [`Commit`]. Escape and a cancel put the items back.
//!
//! No WAI-ARIA pattern covers moving items in two dimensions. The keys follow vercel:
//!
//! - Alt with an arrow nudges the focused item's group by [`Options::step`], and Alt with Shift
//!   and an arrow by [`Options::large_step`], ten steps by default. The arrows move along the
//!   board's axes whatever the layout direction, since positions are physical. A disabled item
//!   takes no nudge, and the key goes on to the host.
//! - A press drags an item once the pointer travels [`THRESHOLD`] points, so a click stays a
//!   click. The offset counts from the press, divided by the scale the host draws the board at.
//!   A release moves every dragged item by the offset, and a cancel puts them back.
//! - A group, such as the selection when it holds the item, moves with it. A drag reads it once,
//!   when the pointer passes the threshold, and a nudge at each key. Disabled items stay behind.
//!
//! A drop and a nudge land each position on the grid of [`Options::step`], then inside the
//! item's [`Bounds`]. [`Move::move_by`] and [`Move::move_to`] move items from code, land them
//! on whole units, and keep the bounds. A move that changes no position commits nothing.
//!
//! The app owns the positions, as a [`Board`]: its items in order, each with its position and
//! its bounds. The move keeps keys only and reads the board on every call. The app takes or
//! refuses each [`Commit`], and the host says [`Commit::said`] only when it takes it. The host
//! words the [`Message`], as vercel's `moveMessage` does in English: "Lemon moved to 148, 76.",
//! or "2 items moved to 140, 60." for a group, and says it assertively.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Move::draft`] gives it for the host to draw. Vercel keeps it in
//!   the primitive's state and writes `translate`, `--move-x` and `--move-y` to the elements.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - The host handles the pointer's events, such as capture, the click a release sends, pointer
//!   types and buttons. Escape ends a drag through [`Move::end`] with [`DragEnd::Cancel`].
//!   Vercel's drag listens for Escape itself once the drag has started. A press while a drag is
//!   still open cancels that drag first, as vercel's drag session does for a release it missed.
//! - A [`Commit`] lists the moved items with their new positions. Vercel's `set` gets every
//!   position on the board. The app applies them in one change either way.
//! - A key the board doesn't hold takes no part, in a group, in [`Move::move_by`] and in
//!   [`Move::move_to`]. Vercel moves it from 0, 0 and adds it to the positions. A group lists
//!   each key once, where vercel counts a repeated key again in its message.
//! - A step that isn't finite and above 0 counts as 1, a large step that isn't counts as ten
//!   steps, and a scale that isn't counts as 1. Vercel divides by them as given.
//! - [`Move::press_scaled`] keeps the item under the pointer when the scale changes during a
//!   drag. Vercel divides all of the travel by the scale now.
//! - An item's name is its [`Collection::label`]. Vercel reads its `label` option, else the key.
//!
//! Every call costs O(n) in the board's items or less, plus O(m) in the group. A nudge, a press,
//! the pickup and the drop each build one index of the board, and a drag's other moves cost O(1).
//! The draft shares the group it reads at the pickup, so cloning the move costs O(1) in the group.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD, scale_or_1};
use crate::geometry::Point;
use crate::{Collection, Item, KeyName, KeyPress};

/// The box an item's position stays in, as vercel's `bounds`. For an item that stays on the
/// board, it is the board's size minus the item's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// The least x.
    pub min_x: f64,
    /// The least y.
    pub min_y: f64,
    /// The greatest x. A position goes no further right, even when this is less than
    /// [`min_x`](Self::min_x).
    pub max_x: f64,
    /// The greatest y. A position goes no further down, even when this is less than
    /// [`min_y`](Self::min_y).
    pub max_y: f64,
}

/// How far the keys nudge, and the grid a drop lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The grid a dropped or nudged position lands on, and how far Alt with an arrow nudges.
    /// Default: 1. A step that isn't finite and above 0 counts as 1.
    pub step: f64,
    /// How far Alt with Shift and an arrow nudges. `None`, or a value that isn't finite and
    /// above 0, nudges ten steps.
    pub large_step: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            step: 1.0,
            large_step: None,
        }
    }
}

/// The app's items with their positions, in the units the positions use, usually points.
///
/// For a `Vec<T>` or `[T]`, implement [`Piece`] on `T` instead.
pub trait Board: Collection {
    /// Where the item at `index` is.
    fn position(&self, index: usize) -> Point;

    /// The box the item at `index` stays in. Default: none.
    fn bounds(&self, index: usize) -> Option<Bounds> {
        let _ = index;
        None
    }
}

/// One item of a plain `Vec<T>` or `[T]`, which then is a [`Board`] with no conversion.
pub trait Piece: Item {
    /// Where the item is.
    fn position(&self) -> Point;

    /// The box the item stays in. Default: none.
    fn bounds(&self) -> Option<Bounds> {
        None
    }
}

impl<T: Piece> Board for [T] {
    fn position(&self, index: usize) -> Point {
        self[index].position()
    }

    fn bounds(&self, index: usize) -> Option<Bounds> {
        self[index].bounds()
    }
}

impl<T: Piece> Board for Vec<T> {
    fn position(&self, index: usize) -> Point {
        self[index].position()
    }

    fn bounds(&self, index: usize) -> Option<Bounds> {
        self[index].bounds()
    }
}

/// The items a pointer drags and how far, as vercel's `MoveDraft`. The host draws each of
/// `keys` moved by `offset` from its position, and every other item where it is. A clone shares
/// `keys`, so it costs O(1) in the group. Through that [`Arc`], a draft is `Send` and `Sync`
/// exactly when `K` is both.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft<K> {
    /// The items that move, in the group's order: the item pressed and its group.
    pub keys: Arc<[K]>,
    /// How far they move, in the board's units: the pointer's travel since the press divided
    /// by the scale.
    pub offset: Point,
}

/// Why positions changed, as vercel's `MoveReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A pointer dropped the items (vercel's `drag`).
    Drag,
    /// Alt with an arrow nudged them (vercel's `move-key`).
    Key,
    /// The app moved them ([`Move::move_by`], [`Move::move_to`]; vercel's `imperative`).
    Code,
}

/// What a reader hears once the app takes a move, as data, like vercel's `MoveMessage`. The host
/// words it and says it assertively. Vercel's English is "Lemon moved to 148, 76.", with
/// "2 items" for the name when 2 items move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Message<K> {
    /// The group's first item, which names the move as vercel's first key does: the first of
    /// [`Commit::positions`], even when its bounds hold it where it was.
    pub key: K,
    /// How many items move together: all of [`Commit::positions`], those their bounds hold too.
    pub count: usize,
    /// Where that first item is now.
    pub at: Point,
}

/// New positions for the app to take, in one change.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit<K> {
    /// Every item that moves, with its new position, in the group's order. An item held at its
    /// bounds is listed too, at the place it keeps.
    pub positions: Vec<(K, Point)>,
    /// Why the positions changed.
    pub reason: Reason,
    /// What a reader hears once the app takes the positions. A refused change says nothing.
    pub said: Message<K>,
}

/// What a key did ([`Move::on_key`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The key was the move's, so the host stops it there.
    pub handled: bool,
    /// A nudge that changes a position.
    pub commit: Option<Commit<K>>,
}

impl<K> Default for Outcome<K> {
    fn default() -> Self {
        Outcome {
            handled: false,
            commit: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Grip<K> {
    key: K,
    /// The scale at the press, then at each move. `None` for a pointer in window points.
    scale: Option<f64>,
    draft: Option<Draft<K>>,
}

/// A board's moves: the options and the pointer's press, if any. `K` is the items' key. The
/// app's [`Board`] holds the positions, and every call reads it as it is.
///
/// A move is `Send` and `Sync` exactly when `K` is both, since its [`Draft`] shares its keys
/// through an [`Arc`]: a `Send` key that isn't `Sync`, such as one holding a `Cell`, keeps the
/// move on its thread.
#[derive(Clone, Debug)]
pub struct Move<K> {
    options: Options,
    drags: DragSession<Grip<K>, ()>,
}

impl<K: Clone + Eq + Hash> Default for Move<K> {
    fn default() -> Self {
        Move::new(Options::default())
    }
}

impl<K: Clone + Eq + Hash> Move<K> {
    /// No press, nudging and landing as `options` say.
    pub fn new(options: Options) -> Self {
        Move {
            options,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// How far the keys nudge, and the grid a drop lands on.
    pub fn options(&self) -> Options {
        self.options
    }

    /// Nudges and drops from now on use `options`. A drag in progress keeps going.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The items a pointer drags and how far. `None` until the press passes the threshold.
    pub fn draft(&self) -> Option<&Draft<K>> {
        self.drags.active_data()?.draft.as_ref()
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The item the open press is on, pending or dragging.
    pub fn pressed(&self) -> Option<&K> {
        self.drags.data().map(|grip| &grip.key)
    }

    /// A key pressed on item `on`. Alt with an arrow nudges what `group` gives, and is the
    /// move's even when nothing moves, as at a bound. `group` runs only then, and the
    /// board's disabled items in it stay behind. Any other key, or one on a disabled item, isn't
    /// the move's. O(n) in the board's items plus O(m) in the group.
    pub fn on_key<B: Board<Key = K> + ?Sized>(
        &self,
        board: &B,
        on: &K,
        press: &KeyPress<'_>,
        group: impl FnOnce(&K) -> Vec<K>,
    ) -> Outcome<K> {
        let Some((x, y)) = arrow(press.key) else {
            return Outcome::default();
        };
        if !press.mods.alt || board.index_of(on).is_some_and(|i| board.disabled(i)) {
            return Outcome::default();
        }
        let by = match press.mods.shift {
            true => self.large_step(),
            false => self.step(),
        };
        let keys = members(board, group(on), true);
        Outcome {
            handled: true,
            commit: self.commit(board, keys, Point::new(x * by, y * by), Reason::Key),
        }
    }

    /// A pointer pressed item `on` at `at`. A drag starts once it travels [`THRESHOLD`] points
    /// ([`Move::drag_to`]). A press while a drag is still open cancels that drag. `None` when
    /// `on` is disabled or `at` isn't finite, and the press starts nothing. O(n) in the board's
    /// items.
    pub fn press<B: Board<Key = K> + ?Sized>(
        &mut self,
        board: &B,
        on: &K,
        at: Point,
    ) -> Option<DragId> {
        self.begin(board, on, at, None)
    }

    /// [`Move::press`] for a host that counts the pointer's points from the board's origin, where
    /// it draws the board `scale` times its size. The item then stays under the pointer when the
    /// scale changes during the drag: the draft's offset is `at / scale` at the move less
    /// `at / scale` at the press. The threshold is [`THRESHOLD`] points at every scale. Give
    /// [`Move::drag_to`] points from the same origin.
    pub fn press_scaled<B: Board<Key = K> + ?Sized>(
        &mut self,
        board: &B,
        on: &K,
        at: Point,
        scale: f64,
    ) -> Option<DragId> {
        self.begin(board, on, at, Some(scale_or_1(scale)))
    }

    fn begin<B: Board<Key = K> + ?Sized>(
        &mut self,
        board: &B,
        on: &K,
        at: Point,
        scale: Option<f64>,
    ) -> Option<DragId> {
        let _ = self.drags.cancel_active();
        if board.index_of(on).is_some_and(|i| board.disabled(i)) {
            return None;
        }
        let grip = Grip {
            key: on.clone(),
            scale,
            draft: None,
        };
        Some(self.drags.begin(at, grip, ())?.id)
    }

    /// The pointer of press `id` moved to `at`, over a board the host draws `scale` times its
    /// size. Once past the threshold the press picks its item up with what `group` gives, and
    /// the draft's offset is the pointer's travel since the press divided by `scale`. `group`
    /// runs once, at that pickup, and the board's disabled items in it stay behind. O(n) in the
    /// board's items plus O(m) in the group at the pickup, and O(1) for every other move.
    pub fn drag_to<B: Board<Key = K> + ?Sized>(
        &mut self,
        board: &B,
        id: DragId,
        at: Point,
        scale: f64,
        group: impl FnOnce(&K) -> Vec<K>,
    ) {
        let scale = scale_or_1(scale);
        self.follow_scale(id, scale);
        let travel = |origin: Point, at: Point| {
            Point::new((at.x - origin.x) / scale, (at.y - origin.y) / scale)
        };
        match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => {}
            DragMove::Activated { origin, at, data } => {
                let keys = members(board, group(&data.key), true);
                data.draft = Some(Draft {
                    keys: keys.into_iter().map(|(key, _)| key).collect(),
                    offset: travel(origin, at),
                });
            }
            DragMove::Moved { origin, at, data } => {
                if let Some(draft) = &mut data.draft {
                    draft.offset = travel(origin, at);
                }
            }
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release moves every
    /// dragged item by the draft's offset, landed on the step's grid and inside its bounds. A
    /// cancel, a press released before the threshold and a draft that ends where it began commit
    /// nothing. O(n) in the board's items plus O(m) in the group.
    pub fn end<B: Board<Key = K> + ?Sized>(
        &mut self,
        board: &B,
        id: DragId,
        end: DragEnd,
    ) -> Option<Commit<K>> {
        let DragOutcome::Committed { data, .. } = self.drags.end(id, end)? else {
            return None;
        };
        let draft = data.draft?;
        if draft.offset == Point::default() {
            return None;
        }
        let keys = members(board, draft.keys.iter().cloned(), false);
        self.commit(board, keys, draft.offset, Reason::Drag)
    }

    /// Moves `keys` by `by` at once, as a "Nudge" button does, landed on whole units and inside
    /// their bounds. Disabled keys move too. `None` when no position changes. O(n) in the board's
    /// items plus O(m) in the keys.
    pub fn move_by<B: Board<Key = K> + ?Sized>(
        &self,
        board: &B,
        keys: &[K],
        by: Point,
    ) -> Option<Commit<K>> {
        let keys = members(board, keys.iter().cloned(), false);
        self.commit(board, keys, by, Reason::Code)
    }

    /// Moves `key` to `to` at once, as a "Center" button does, as [`Move::move_by`] moves it.
    /// `None` when `key` isn't on the board or its position doesn't change. O(n) in the board's
    /// items.
    pub fn move_to<B: Board<Key = K> + ?Sized>(
        &self,
        board: &B,
        key: &K,
        to: Point,
    ) -> Option<Commit<K>> {
        let at = board.position(board.index_of(key)?);
        let by = Point::new(to.x - at.x, to.y - at.y);
        self.move_by(board, std::slice::from_ref(key), by)
    }

    /// A press made with [`Move::press_scaled`] stays on its point of the content as the scale
    /// changes.
    fn follow_scale(&mut self, id: DragId, scale: f64) {
        if self.drags.id() != Some(id) {
            return;
        }
        let Some(pressed) = self.drags.data_mut().and_then(|grip| grip.scale.as_mut()) else {
            return;
        };
        let was = std::mem::replace(pressed, scale);
        if was != scale {
            self.drags.scale_origin(id, scale / was);
        }
    }

    fn step(&self) -> f64 {
        match self.options.step {
            step if step.is_finite() && step > 0.0 => step,
            _ => 1.0,
        }
    }

    fn large_step(&self) -> f64 {
        match self.options.large_step {
            Some(large) if large.is_finite() && large > 0.0 => large,
            _ => self.step() * 10.0,
        }
    }

    fn commit<B: Board<Key = K> + ?Sized>(
        &self,
        board: &B,
        keys: Vec<(K, usize)>,
        by: Point,
        reason: Reason,
    ) -> Option<Commit<K>> {
        let grid = match reason {
            Reason::Code => 1.0,
            Reason::Drag | Reason::Key => self.step(),
        };
        let mut changed = false;
        let positions: Vec<(K, Point)> = (keys.into_iter())
            .map(|(key, i)| {
                let was = board.position(i);
                let to = Point::new(
                    snap_half_up(was.x + by.x, grid),
                    snap_half_up(was.y + by.y, grid),
                );
                let to = within(to, board.bounds(i));
                changed |= to != was;
                (key, to)
            })
            .collect();
        if !changed {
            return None;
        }
        let (key, at) = positions.first().cloned()?;
        Some(Commit {
            said: Message {
                key,
                count: positions.len(),
                at,
            },
            positions,
            reason,
        })
    }
}

pub(crate) fn arrow(key: KeyName<'_>) -> Option<(f64, f64)> {
    Some(match key {
        KeyName::Up => (0.0, -1.0),
        KeyName::Down => (0.0, 1.0),
        KeyName::Left => (-1.0, 0.0),
        KeyName::Right => (1.0, 0.0),
        _ => return None,
    })
}

fn members<B: Board + ?Sized>(
    board: &B,
    keys: impl IntoIterator<Item = B::Key>,
    skip_disabled: bool,
) -> Vec<(B::Key, usize)> {
    let index: HashMap<B::Key, usize> = (0..board.len()).map(|i| (board.key(i), i)).collect();
    let mut seen = HashSet::new();
    (keys.into_iter())
        .filter_map(|key| {
            let i = *index.get(&key)?;
            let stays = skip_disabled && board.disabled(i);
            (!stays && seen.insert(key.clone())).then_some((key, i))
        })
        .collect()
}

pub(crate) fn snap_half_up(v: f64, grid: f64) -> f64 {
    let units = v / grid;
    let floor = units.floor();
    let rounded = match units - floor >= 0.5 {
        true => floor + 1.0,
        false => floor,
    };
    rounded * grid
}

fn within(p: Point, bounds: Option<Bounds>) -> Point {
    let Some(b) = bounds else {
        return p;
    };
    Point::new(p.x.max(b.min_x).min(b.max_x), p.y.max(b.min_y).min(b.max_y))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::Mods;

    #[derive(Clone, Copy, Debug)]
    struct Sticker {
        name: &'static str,
        at: Point,
        pinned: bool,
        bounds: Option<Bounds>,
    }

    impl Item for Sticker {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.name
        }
        fn label(&self) -> &str {
            self.name
        }
        fn disabled(&self) -> bool {
            self.pinned
        }
    }

    impl Piece for Sticker {
        fn position(&self) -> Point {
            self.at
        }
        fn bounds(&self) -> Option<Bounds> {
            self.bounds
        }
    }

    fn board(items: &[(&'static str, f64, f64)], bounds: Option<Bounds>) -> Vec<Sticker> {
        (items.iter())
            .map(|&(name, x, y)| Sticker {
                name,
                at: Point::new(x, y),
                pinned: false,
                bounds,
            })
            .collect()
    }

    fn bounds(max_x: f64, max_y: f64) -> Option<Bounds> {
        Some(Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x,
            max_y,
        })
    }

    fn at(board: &[Sticker], name: &str) -> Point {
        board.iter().find(|s| s.name == name).unwrap().at
    }

    fn take(board: &mut [Sticker], commit: &Commit<&'static str>) {
        for (key, to) in &commit.positions {
            board.iter_mut().find(|s| s.name == *key).unwrap().at = *to;
        }
    }

    fn step(step: f64) -> Move<&'static str> {
        Move::new(Options {
            step,
            large_step: None,
        })
    }

    fn key(key: KeyName<'static>, alt: bool, shift: bool) -> KeyPress<'static> {
        KeyPress {
            key,
            mods: Mods {
                alt,
                shift,
                ..Mods::NONE
            },
            repeat: false,
            now: 0.0,
        }
    }

    fn alt(arrow: KeyName<'static>) -> KeyPress<'static> {
        key(arrow, true, false)
    }

    fn alone(key: &&'static str) -> Vec<&'static str> {
        vec![*key]
    }

    fn drag(
        m: &mut Move<&'static str>,
        board: &[Sticker],
        on: &'static str,
        by: (f64, f64),
        scale: f64,
        group: impl Fn(&&'static str) -> Vec<&'static str>,
    ) -> DragId {
        let id = m.press(board, &on, Point::new(10.0, 10.0)).unwrap();
        for i in 1..=10 {
            let t = f64::from(i) / 10.0;
            let to = Point::new(10.0 + by.0 * t, 10.0 + by.1 * t);
            m.drag_to(board, id, to, scale, &group);
        }
        id
    }

    #[test]
    fn alt_with_an_arrow_nudges_by_a_step_below_1_and_lands_on_that_grid() {
        let mut stickers = board(&[("a", 4.5, 0.0)], None);
        let m = step(0.5);
        for arrow in [KeyName::Right, KeyName::Right, KeyName::Down] {
            let out = m.on_key(&stickers, &"a", &alt(arrow), alone);
            take(&mut stickers, &out.commit.unwrap());
        }
        assert_eq!(at(&stickers, "a"), Point::new(5.5, 0.5));
    }

    #[test]
    fn a_drag_commits_once_on_drop_and_alt_with_an_arrow_nudges() {
        let mut stickers = board(
            &[
                ("Cactus", 24.0, 28.0),
                ("Lemon", 108.0, 96.0),
                ("Rocket", 192.0, 20.0),
            ],
            bounds(216.0, 120.0),
        );
        let mut m = step(4.0);
        let id = drag(&mut m, &stickers, "Lemon", (40.0, -20.0), 1.0, alone);
        assert_eq!(
            m.draft(),
            Some(&Draft {
                keys: vec!["Lemon"].into(),
                offset: Point::new(40.0, -20.0),
            })
        );
        assert_eq!(at(&stickers, "Lemon"), Point::new(108.0, 96.0));
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("Lemon", Point::new(148.0, 76.0))]);
        assert_eq!(commit.reason, Reason::Drag);
        assert_eq!(
            commit.said,
            Message {
                key: "Lemon",
                count: 1,
                at: Point::new(148.0, 76.0),
            }
        );
        assert_eq!(m.draft(), None);
        take(&mut stickers, &commit);
        let out = m.on_key(&stickers, &"Lemon", &alt(KeyName::Down), alone);
        assert!(out.handled);
        let commit = out.commit.unwrap();
        assert_eq!(commit.positions, [("Lemon", Point::new(148.0, 80.0))]);
        assert_eq!(commit.reason, Reason::Key);
    }

    #[test]
    fn a_drop_lands_on_the_steps_grid() {
        let stickers = board(&[("Lemon", 108.0, 96.0)], None);
        let mut m = step(4.0);
        let id = drag(&mut m, &stickers, "Lemon", (41.0, -21.0), 1.0, alone);
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("Lemon", Point::new(148.0, 76.0))]);
    }

    #[test]
    fn selected_notes_move_together_and_the_pinned_note_stays() {
        let mut notes = board(
            &[
                ("plan", 20.0, 20.0),
                ("draft", 100.0, 60.0),
                ("ship", 180.0, 120.0),
            ],
            bounds(180.0, 140.0),
        );
        notes[2].pinned = true;
        let selected = |_: &&'static str| vec!["plan", "draft", "ship"];
        let mut m = step(20.0);
        let id = drag(&mut m, &notes, "draft", (40.0, 0.0), 1.0, selected);
        assert_eq!(*m.draft().unwrap().keys, ["plan", "draft"]);
        let commit = m.end(&notes, id, DragEnd::Commit).unwrap();
        assert_eq!(
            commit.positions,
            [
                ("plan", Point::new(60.0, 20.0)),
                ("draft", Point::new(140.0, 60.0)),
            ]
        );
        assert_eq!(commit.said.count, 2);
        take(&mut notes, &commit);
        let out = m.on_key(&notes, &"draft", &alt(KeyName::Down), selected);
        take(&mut notes, &out.commit.unwrap());
        assert_eq!(at(&notes, "plan"), Point::new(60.0, 40.0));
        assert_eq!(at(&notes, "draft"), Point::new(140.0, 80.0));
        assert_eq!(at(&notes, "ship"), Point::new(180.0, 120.0));
    }

    #[test]
    fn a_drag_follows_the_pointer_at_any_zoom_and_code_moves_land_on_whole_units() {
        let mut shapes = board(
            &[("circle", 40.0, 40.0), ("square", 168.0, 88.0)],
            bounds(224.0, 128.0),
        );
        let mut m = Move::default();
        let id = drag(&mut m, &shapes, "circle", (40.0, 0.0), 0.5, alone);
        let commit = m.end(&shapes, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("circle", Point::new(120.0, 40.0))]);
        take(&mut shapes, &commit);
        let center = m.move_to(&shapes, &"circle", Point::new(112.0, 64.0));
        let center = center.unwrap();
        assert_eq!(center.positions, [("circle", Point::new(112.0, 64.0))]);
        assert_eq!(center.reason, Reason::Code);
        take(&mut shapes, &center);
        let nudge = m
            .move_by(&shapes, &["circle"], Point::new(10.0, 0.0))
            .unwrap();
        assert_eq!(nudge.positions, [("circle", Point::new(122.0, 64.0))]);
        assert_eq!(at(&shapes, "square"), Point::new(168.0, 88.0));
    }

    #[test]
    fn a_press_within_the_threshold_drags_nothing_and_its_release_commits_nothing() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = Move::default();
        let id = drag(&mut m, &stickers, "a", (2.0, 0.0), 1.0, alone);
        assert_eq!(m.draft(), None);
        assert_eq!(m.pressed(), Some(&"a"));
        assert_eq!(m.end(&stickers, id, DragEnd::Commit), None);
        assert_eq!(m.drag_id(), None);
    }

    #[test]
    fn the_offset_counts_from_the_press_once_past_the_threshold() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = Move::default();
        let id = m.press(&stickers, &"a", Point::new(10.0, 10.0)).unwrap();
        m.drag_to(&stickers, id, Point::new(15.0, 10.0), 1.0, alone);
        assert_eq!(m.draft().unwrap().offset, Point::new(5.0, 0.0));
    }

    #[test]
    fn a_drag_reads_its_group_once_when_it_passes_the_threshold() {
        let stickers = board(&[("a", 0.0, 0.0), ("b", 0.0, 0.0)], None);
        let reads = Cell::new(0);
        let group = |_: &&'static str| {
            reads.set(reads.get() + 1);
            vec!["a", "b"]
        };
        let mut m = Move::default();
        let id = m.press(&stickers, &"a", Point::new(0.0, 0.0)).unwrap();
        m.drag_to(&stickers, id, Point::new(2.0, 0.0), 1.0, group);
        assert_eq!(reads.get(), 0, "within the threshold");
        for x in [10.0, 20.0, 30.0] {
            m.drag_to(&stickers, id, Point::new(x, 0.0), 1.0, group);
        }
        assert_eq!(reads.get(), 1);
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(
            commit.positions,
            [("a", Point::new(30.0, 0.0)), ("b", Point::new(30.0, 0.0))]
        );
    }

    #[test]
    fn a_cancel_puts_the_dragged_items_back() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = Move::default();
        let id = drag(&mut m, &stickers, "a", (40.0, 0.0), 1.0, alone);
        assert_eq!(m.end(&stickers, id, DragEnd::Cancel), None);
        assert_eq!(m.draft(), None);
        assert_eq!(m.end(&stickers, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_drag_that_ends_where_it_began_commits_nothing() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = Move::default();
        let id = drag(&mut m, &stickers, "a", (40.0, 0.0), 1.0, alone);
        m.drag_to(&stickers, id, Point::new(10.0, 10.0), 1.0, alone);
        assert_eq!(m.end(&stickers, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_drop_that_rounds_back_to_where_it_was_commits_nothing() {
        let stickers = board(&[("a", 8.0, 8.0)], None);
        let mut m = step(8.0);
        let id = drag(&mut m, &stickers, "a", (3.0, -3.0), 1.0, alone);
        assert!(m.draft().is_some());
        assert_eq!(m.end(&stickers, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_nudge_into_the_bounds_stops_there_and_one_at_the_bound_is_handled_with_no_commit() {
        let mut stickers = board(&[("a", 0.0, 116.0)], bounds(216.0, 120.0));
        let m = step(4.0);
        let out = m.on_key(&stickers, &"a", &key(KeyName::Down, true, true), alone);
        let commit = out.commit.unwrap();
        assert_eq!(commit.positions, [("a", Point::new(0.0, 120.0))]);
        take(&mut stickers, &commit);
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Down), alone);
        assert_eq!(
            out,
            Outcome {
                handled: true,
                commit: None,
            }
        );
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Left), alone);
        assert_eq!(out.commit, None, "already at the least x");
    }

    #[test]
    fn a_drop_past_the_bounds_lands_inside_them() {
        let stickers = board(&[("a", 200.0, 100.0)], bounds(216.0, 120.0));
        let mut m = step(4.0);
        let id = drag(&mut m, &stickers, "a", (100.0, 100.0), 1.0, alone);
        assert_eq!(m.draft().unwrap().offset, Point::new(100.0, 100.0));
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("a", Point::new(216.0, 120.0))]);
    }

    #[test]
    fn alt_with_shift_nudges_ten_steps_or_the_large_step() {
        let stickers = board(&[("a", 100.0, 100.0)], None);
        let shift = |arrow| key(arrow, true, true);
        let ten = step(4.0).on_key(&stickers, &"a", &shift(KeyName::Left), alone);
        assert_eq!(
            ten.commit.unwrap().positions,
            [("a", Point::new(60.0, 100.0))]
        );
        let large = Move::new(Options {
            step: 1.0,
            large_step: Some(16.0),
        });
        let out = large.on_key(&stickers, &"a", &shift(KeyName::Up), alone);
        assert_eq!(
            out.commit.unwrap().positions,
            [("a", Point::new(100.0, 84.0))]
        );
    }

    #[test]
    fn each_arrow_nudges_along_its_own_axis() {
        let stickers = board(&[("a", 10.0, 10.0)], None);
        let m = Move::default();
        let moved = |arrow| {
            let out = m.on_key(&stickers, &"a", &alt(arrow), alone);
            out.commit.unwrap().positions[0].1
        };
        assert_eq!(moved(KeyName::Up), Point::new(10.0, 9.0));
        assert_eq!(moved(KeyName::Down), Point::new(10.0, 11.0));
        assert_eq!(moved(KeyName::Left), Point::new(9.0, 10.0));
        assert_eq!(moved(KeyName::Right), Point::new(11.0, 10.0));
    }

    #[test]
    fn only_alt_with_an_arrow_is_the_moves() {
        let stickers = board(&[("a", 10.0, 10.0)], None);
        let m = Move::default();
        let read = Cell::new(false);
        let group = |k: &&'static str| {
            read.set(true);
            vec![*k]
        };
        for press in [
            key(KeyName::Down, false, false),
            key(KeyName::Down, false, true),
            alt(KeyName::Home),
            alt(KeyName::Text("a")),
        ] {
            assert_eq!(m.on_key(&stickers, &"a", &press, group), Outcome::default());
        }
        assert!(
            !read.get(),
            "the group isn't read for a key that isn't the move's"
        );
    }

    #[test]
    fn a_disabled_item_takes_no_nudge_and_no_press() {
        let mut stickers = board(&[("a", 10.0, 10.0)], None);
        stickers[0].pinned = true;
        let mut m = Move::default();
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Down), alone);
        assert_eq!(out, Outcome::default());
        assert_eq!(m.press(&stickers, &"a", Point::new(0.0, 0.0)), None);
        assert_eq!(m.drag_id(), None);
    }

    #[test]
    fn a_press_while_a_drag_is_open_cancels_it() {
        let stickers = board(&[("a", 0.0, 0.0), ("b", 50.0, 0.0)], None);
        let mut m = Move::default();
        let first = drag(&mut m, &stickers, "a", (40.0, 0.0), 1.0, alone);
        let second = m.press(&stickers, &"b", Point::new(60.0, 10.0)).unwrap();
        assert_eq!(m.draft(), None);
        assert_eq!(m.end(&stickers, first, DragEnd::Commit), None);
        assert_eq!(m.drag_id(), Some(second));
    }

    #[test]
    fn a_press_on_a_disabled_item_still_cancels_an_open_drag() {
        let mut stickers = board(&[("a", 0.0, 0.0), ("b", 50.0, 0.0)], None);
        stickers[1].pinned = true;
        let mut m = Move::default();
        let id = drag(&mut m, &stickers, "a", (40.0, 0.0), 1.0, alone);
        assert_eq!(m.press(&stickers, &"b", Point::new(60.0, 10.0)), None);
        assert_eq!(m.end(&stickers, id, DragEnd::Commit), None);
    }

    #[test]
    fn code_moves_land_on_whole_units_keep_the_bounds_and_move_disabled_keys() {
        let mut stickers = board(&[("a", 10.0, 10.0)], bounds(20.0, 20.0));
        stickers[0].pinned = true;
        let m = step(4.0);
        let by = m.move_by(&stickers, &["a"], Point::new(1.4, 30.0)).unwrap();
        assert_eq!(by.positions, [("a", Point::new(11.0, 20.0))]);
        let to = m.move_to(&stickers, &"a", Point::new(3.6, -5.0)).unwrap();
        assert_eq!(to.positions, [("a", Point::new(4.0, 0.0))]);
        assert_eq!(m.move_by(&stickers, &["a"], Point::new(0.2, 0.0)), None);
    }

    #[test]
    fn a_half_rounds_up_as_javascripts_math_round_does() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let m = Move::default();
        let commit = m.move_by(&stickers, &["a"], Point::new(-2.5, 2.5)).unwrap();
        assert_eq!(commit.positions, [("a", Point::new(-2.0, 3.0))]);
    }

    #[test]
    fn a_group_that_names_a_key_twice_or_one_off_the_board_moves_each_item_once() {
        let stickers = board(&[("a", 0.0, 0.0), ("b", 0.0, 0.0)], None);
        let m = Move::default();
        let group = |_: &&'static str| vec!["b", "gone", "a", "b"];
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Right), group);
        let commit = out.commit.unwrap();
        assert_eq!(
            commit.positions,
            [("b", Point::new(1.0, 0.0)), ("a", Point::new(1.0, 0.0))]
        );
        assert_eq!(commit.said.key, "b", "the first item names the move");
        assert_eq!(commit.said.count, 2);
        assert_eq!(m.move_to(&stickers, &"gone", Point::new(5.0, 5.0)), None);
    }

    #[test]
    fn a_scale_or_a_step_that_isnt_above_0_counts_as_1() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        for scale in [0.0, -2.0, f64::NAN] {
            let mut m = step(0.0);
            let id = drag(&mut m, &stickers, "a", (5.4, 0.0), scale, alone);
            let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
            assert_eq!(commit.positions, [("a", Point::new(5.0, 0.0))]);
        }
    }

    #[test]
    fn a_press_with_its_scale_stays_on_its_point_of_the_board_at_another_scale() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = step(1.0);
        let id = m.press_scaled(&stickers, &"a", Point::new(280.0, 200.0), 2.0);
        let id = id.unwrap();
        let mut offset = |x, y, scale| {
            m.drag_to(&stickers, id, Point::new(x, y), scale, alone);
            m.draft().unwrap().offset
        };
        assert_eq!(offset(320.0, 200.0, 2.0), Point::new(20.0, 0.0));
        assert_eq!(offset(640.0, 400.0, 4.0), Point::new(20.0, 0.0));
        assert_eq!(offset(644.0, 408.0, 4.0), Point::new(21.0, 2.0));
        assert_eq!(offset(161.0, 102.0, 1.0), Point::new(21.0, 2.0));
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("a", Point::new(21.0, 2.0))]);
    }

    #[test]
    fn a_press_without_its_scale_divides_the_travel_by_the_scale_now() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = step(1.0);
        let id = m.press(&stickers, &"a", Point::new(280.0, 200.0)).unwrap();
        for (scale, x) in [(2.0, 20.0), (4.0, 10.0)] {
            m.drag_to(&stickers, id, Point::new(320.0, 200.0), scale, alone);
            assert_eq!(m.draft().unwrap().offset, Point::new(x, 0.0));
        }
    }

    #[test]
    fn the_threshold_is_3_window_points_at_every_scale() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        for pressed_at in [4.0, 1.0] {
            let mut m = step(1.0);
            let at = 10.0 * pressed_at;
            let id = m.press_scaled(&stickers, &"a", Point::new(at, at), pressed_at);
            let id = id.unwrap();
            m.drag_to(&stickers, id, Point::new(42.9, 40.0), 4.0, alone);
            assert_eq!(m.draft(), None, "pressed at {pressed_at}");
            m.drag_to(&stickers, id, Point::new(43.0, 40.0), 4.0, alone);
            assert_eq!(m.draft().unwrap().offset, Point::new(0.75, 0.0));
        }
    }

    #[test]
    fn a_press_s_scale_that_isnt_above_0_counts_as_1_and_another_press_changes_nothing() {
        let stickers = board(&[("a", 0.0, 0.0)], None);
        for bad in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            let mut m = step(1.0);
            let at = Point::new(10.0, 10.0);
            let ended = m.press_scaled(&stickers, &"a", at, 2.0).unwrap();
            let id = m.press_scaled(&stickers, &"a", at, bad).unwrap();
            m.drag_to(&stickers, ended, at, 8.0, alone);
            m.drag_to(&stickers, id, Point::new(30.0, 20.0), 2.0, alone);
            assert_eq!(m.draft().unwrap().offset, Point::new(5.0, 0.0));
        }
    }

    #[test]
    fn a_nudge_during_a_drag_moves_from_the_positions_the_drop_then_reads() {
        let mut stickers = board(&[("a", 0.0, 0.0)], None);
        let mut m = Move::default();
        let id = drag(&mut m, &stickers, "a", (40.0, 0.0), 1.0, alone);
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Down), alone);
        take(&mut stickers, &out.commit.unwrap());
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("a", Point::new(40.0, 1.0))]);
    }

    #[test]
    fn a_position_lands_on_the_grid_then_inside_bounds_off_the_grid() {
        let off_grid = Some(Bounds {
            min_x: 1.0,
            min_y: 0.0,
            max_x: 15.0,
            max_y: 15.0,
        });
        let m = step(4.0);
        let stickers = board(&[("a", 12.0, 4.0)], off_grid);
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Right), alone);
        assert_eq!(
            out.commit.unwrap().positions,
            [("a", Point::new(15.0, 4.0))]
        );
        let stickers = board(&[("a", 4.0, 4.0)], off_grid);
        let out = m.on_key(&stickers, &"a", &alt(KeyName::Left), alone);
        assert_eq!(out.commit.unwrap().positions, [("a", Point::new(1.0, 4.0))]);
        let mut m = step(4.0);
        let id = drag(&mut m, &stickers, "a", (30.0, 0.0), 1.0, alone);
        let commit = m.end(&stickers, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.positions, [("a", Point::new(15.0, 4.0))]);
    }

    #[test]
    fn the_groups_first_item_names_the_move_while_its_bound_holds_it() {
        let stickers = board(&[("a", 16.0, 8.0), ("b", 8.0, 8.0)], bounds(16.0, 16.0));
        let both = |_: &&'static str| vec!["a", "b"];
        let out = step(4.0).on_key(&stickers, &"b", &alt(KeyName::Right), both);
        let commit = out.commit.unwrap();
        assert_eq!(
            commit.positions,
            [("a", Point::new(16.0, 8.0)), ("b", Point::new(12.0, 8.0))]
        );
        assert_eq!(
            commit.said,
            Message {
                key: "a",
                count: 2,
                at: Point::new(16.0, 8.0),
            }
        );
    }
}
