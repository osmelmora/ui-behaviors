//! Resizing boxes by their edges and corners, as a crop on an image, a window on a desktop or a
//! widget on a dashboard, as vercel's `createResize`
//! (`packages/core/src/foundation/direct-manipulation/resize.ts`). A pointer drags a [`Handle`],
//! or the box itself with [`Handle::Move`], through a draft box that the host draws. Only the
//! drop hands the new box to the app, as one [`Commit`]. Escape and a cancel put the box back.
//!
//! No WAI-ARIA pattern covers resizing a box. The keys follow vercel:
//!
//! - An arrow on a focused handle moves the handle's edges by [`Options::step`], and Shift with an
//!   arrow by [`Options::large_step`], ten steps by default. [`Handle::Move`] moves the whole
//!   box. An edge handle takes only the arrows along its own axis, so Left on the top edge isn't
//!   the resize's. Alt, ⌘ or Control with an arrow isn't the resize's either. The arrows move
//!   along the box's axes whatever the layout direction, since boxes are physical.
//! - On an edge handle, Home gives the box its least size and End its greatest, within its
//!   [`Limits`], as on a slider. Page Up and Page Down move the edge by the large step: the top
//!   and bottom edges the way the key points, and the side edges out for Page Up and in for Page
//!   Down. Shift changes none of them. End on an enabled box with no greatest size and no bounds
//!   isn't the resize's, so the page keeps it. A Page key whose large step overflows moves the
//!   edge as far as the limits let it, and with no limit that way it stays the resize's and
//!   changes nothing. These keys aren't a corner's or [`Handle::Move`]'s, and with
//!   Alt, ⌘ or Control they aren't the resize's either.
//! - A press drags a handle once the pointer travels [`THRESHOLD`] points, so a click stays a
//!   click. The offset counts from the press, divided by the scale the host draws the boxes at.
//!   Shift during a drag keeps the ratio the box had at the press, unless the box has its own
//!   [`Limits::aspect`]. Vercel's `fit` applies Shift to every handle, an edge too.
//! - A release rounds the draft's x, y, width and height to the grid of [`Options::step`], half
//!   up as JavaScript's `Math.round`, and commits it. A cancel commits nothing.
//!
//! [`resize_box`] is the geometry, as vercel's `resizeBox`. It keeps a box within its
//! [`Limits`]: inside its bounds, at least its least size, at most its greatest size, and at its
//! aspect ratio. A corner with a ratio follows the edge that moved further. An edge with a ratio
//! sets the other side about the box's middle. A key and [`Resize::resize_by`] go through it and
//! land where it says, off the grid too. [`Resize::resize_to`] sets a box as given. A change that
//! changes nothing commits nothing.
//!
//! The app owns the boxes, as [`Boxes`]: its items in order, each with its rect and its limits.
//! The resize keeps keys only and reads the boxes on every call but a pointer move. The app takes
//! or refuses each [`Commit`], and the host words it for a reader only when the app takes it, as
//! vercel's `resizeMessage` does in English: "Frame resized to 176 by 116." for an edge or a
//! corner, and "Frame moved to 72, 40." for [`Handle::Move`]. The host says it assertively.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Resize::draft`] gives it for the host to draw. Vercel keeps it
//!   in the primitive's state and writes `--resize-x`, `--resize-y`, `--resize-width` and
//!   `--resize-height` to the element. The host sets the cursor, the element's attributes and
//!   its touch behavior, which vercel's `handleAttrs` and `boxStyle` give as CSS.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - The host handles the pointer's events, such as capture, pointer types and buttons. Escape
//!   ends a drag through [`Resize::end`] with [`DragEnd::Cancel`]. A press while a drag is still
//!   open cancels that drag first, as vercel's drag session does for a release it missed.
//! - A drag reads the box's rect and limits once, at the press. Vercel reads the rect at the
//!   press and the limits at each pointer move.
//! - A [`Commit`] holds the one box that changes. Vercel's `set` gets every box. The app applies
//!   it in one change either way.
//! - A key the boxes don't hold takes no part. Vercel's `resizeTo` adds it to the boxes. A
//!   [`Resize::resize_by`] by an offset that isn't finite and a [`Resize::resize_to`] to a rect
//!   that isn't finite commit nothing, where vercel commits the `NaN`.
//! - A step that isn't finite and above 0 counts as 1, a large step that isn't counts as ten
//!   steps, a scale that isn't counts as 1, and an aspect that isn't counts as none. Vercel uses
//!   them as given, and keeps no ratio for an aspect of 0 even with Shift.
//! - [`Resize::press_scaled`] keeps the handle under the pointer when the scale changes during a
//!   drag. Vercel divides all of the travel by the scale now.
//! - A box's name is its [`Collection::label`]. Vercel reads its `label` option, else the key.
//! - Home, End and the Page keys on a disabled box are the resize's and change nothing, as its
//!   arrows are. Vercel passes them on.
//!
//! A key, a press, a drop, [`Resize::resize_by`] and [`Resize::resize_to`] each cost O(n) in the
//! boxes, to find the key. A drag's pointer moves cost O(1). A resize is `Send` and `Sync`
//! exactly when `K` is both.

use std::hash::Hash;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD, scale_or_1};
use crate::geometry::{Point, Rect};
use crate::moving::{arrow, snap_half_up};
use crate::{Collection, Item, KeyName, KeyPress};

/// The edge or corner a handle drags, by compass point, or the whole box, as vercel's
/// `ResizeHandle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    /// The top left corner (vercel's `nw`).
    NorthWest,
    /// The top edge (vercel's `n`).
    North,
    /// The top right corner (vercel's `ne`).
    NorthEast,
    /// The right edge (vercel's `e`).
    East,
    /// The bottom right corner (vercel's `se`).
    SouthEast,
    /// The bottom edge (vercel's `s`).
    South,
    /// The bottom left corner (vercel's `sw`).
    SouthWest,
    /// The left edge (vercel's `w`).
    West,
    /// The whole box, which moves and keeps its size (vercel's `move`).
    Move,
}

impl Handle {
    /// The eight edges and corners, clockwise from the top left corner, as vercel's frame
    /// example lists them.
    pub const EDGES_AND_CORNERS: [Handle; 8] = [
        Handle::NorthWest,
        Handle::North,
        Handle::NorthEast,
        Handle::East,
        Handle::SouthEast,
        Handle::South,
        Handle::SouthWest,
        Handle::West,
    ];

    fn west(self) -> bool {
        matches!(self, Handle::NorthWest | Handle::SouthWest | Handle::West)
    }

    fn east(self) -> bool {
        matches!(self, Handle::NorthEast | Handle::SouthEast | Handle::East)
    }

    fn north(self) -> bool {
        matches!(self, Handle::NorthWest | Handle::NorthEast | Handle::North)
    }

    fn south(self) -> bool {
        matches!(self, Handle::SouthWest | Handle::SouthEast | Handle::South)
    }
}

/// A width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// The width.
    pub w: f64,
    /// The height.
    pub h: f64,
}

impl Size {
    /// `w` wide and `h` high.
    pub const fn new(w: f64, h: f64) -> Self {
        Size { w, h }
    }
}

/// What [`resize_box`] keeps a box within, as vercel's `ResizeLimits`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// The area the box stays inside, such as the image a crop sits on. Default: none.
    pub bounds: Option<Rect>,
    /// The least size. Default: 1 by 1.
    pub min: Size,
    /// The greatest size. Default: none.
    pub max: Option<Size>,
    /// Width over height, kept while the box resizes, such as `16.0 / 9.0`. Without one, Shift
    /// during a drag keeps the ratio the box had at the press. A value that isn't finite and
    /// above 0 counts as none. Default: none.
    pub aspect: Option<f64>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            bounds: None,
            min: Size::new(1.0, 1.0),
            max: None,
            aspect: None,
        }
    }
}

/// The box `handle` makes from `from` when its edges move by `by`, within `limits`, as a drag of
/// that handle makes it. [`Handle::Move`] moves the box inside its bounds and keeps its size, its
/// least and greatest size and its ratio. Every other handle moves its own edges, and the edges
/// across stay put. A corner with a ratio follows the edge that moved further, and the height
/// where a side of 0 leaves that undefined, as vercel's comparison does. An edge with a ratio sets
/// the other side about the box's middle, so that side needs room both ways. Where the least size
/// and the room left disagree, the least size wins, and with a ratio the room wins. A few
/// comparisons.
pub fn resize_box(from: Rect, handle: Handle, by: Point, limits: &Limits) -> Rect {
    let area = limits.bounds;
    let left = area.map_or(f64::NEG_INFINITY, |a| a.x);
    let top = area.map_or(f64::NEG_INFINITY, |a| a.y);
    let right = area.map_or(f64::INFINITY, Rect::right);
    let bottom = area.map_or(f64::INFINITY, Rect::bottom);
    if handle == Handle::Move {
        return Rect {
            x: clamp_greatest_wins(from.x + by.x, left, left.max(right - from.w)),
            y: clamp_greatest_wins(from.y + by.y, top, top.max(bottom - from.h)),
            ..from
        };
    }
    let min = limits.min;
    let max = limits
        .max
        .unwrap_or(Size::new(f64::INFINITY, f64::INFINITY));
    let (west, east) = (handle.west(), handle.east());
    let (north, south) = (handle.north(), handle.south());
    let anchor_x = if west { from.right() } else { from.x };
    let anchor_y = if north { from.bottom() } else { from.y };
    let room_x = max.w.min(if west {
        anchor_x - left
    } else {
        right - anchor_x
    });
    let room_y = max.h.min(if north {
        anchor_y - top
    } else {
        bottom - anchor_y
    });
    let mut w = match (west, east) {
        (true, _) => from.w - by.x,
        (_, true) => from.w + by.x,
        _ => from.w,
    };
    let mut h = match (north, south) {
        (true, _) => from.h - by.y,
        (_, true) => from.h + by.y,
        _ => from.h,
    };
    match ratio(limits.aspect) {
        Some(ratio) => {
            let across = west || east;
            let along = north || south;
            let width_leads = match (across, along) {
                (true, true) => (w / from.w - 1.0).abs() >= (h / from.h - 1.0).abs(),
                (across, _) => across,
            };
            if !width_leads {
                w = h * ratio;
            }
            let middle = from.center();
            let fit_y = match along {
                true => room_y,
                false => 2.0 * (middle.y - top).min(bottom - middle.y).min(max.h / 2.0),
            };
            let fit_x = match across {
                true => room_x,
                false => 2.0 * (middle.x - left).min(right - middle.x).min(max.w / 2.0),
            };
            w = clamp_greatest_wins(w, min.w.max(min.h * ratio), fit_x.min(fit_y * ratio));
            h = w / ratio;
        }
        None => {
            w = clamp_greatest_wins(w, min.w, min.w.max(room_x));
            h = clamp_greatest_wins(h, min.h, min.h.max(room_y));
        }
    }
    let x = match (west, east) {
        (true, _) => anchor_x - w,
        (_, true) => anchor_x,
        _ => from.x + (from.w - w) / 2.0,
    };
    let y = match (north, south) {
        (true, _) => anchor_y - h,
        (_, true) => anchor_y,
        _ => from.y + (from.h - h) / 2.0,
    };
    Rect::new(x, y, w, h)
}

fn clamp_greatest_wins(v: f64, least: f64, greatest: f64) -> f64 {
    v.max(least).min(greatest)
}

fn ratio(aspect: Option<f64>) -> Option<f64> {
    aspect.filter(|r| r.is_finite() && *r > 0.0)
}

/// How far the keys move an edge, and the grid a drop lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The grid a dropped box lands on, and how far an arrow moves an edge. Default: 1. A step
    /// that isn't finite and above 0 counts as 1.
    pub step: f64,
    /// How far Shift with an arrow moves an edge. `None`, or a value that isn't finite and above
    /// 0, moves ten steps.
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

/// The app's boxes, in the units the boxes use, usually points.
///
/// For a `Vec<T>` or `[T]`, implement [`Resizable`] on `T` instead.
pub trait Boxes: Collection {
    /// Where the box at `index` is and how big it is.
    fn rect(&self, index: usize) -> Rect;

    /// What the box at `index` stays within. Default: [`Limits::default`].
    fn limits(&self, index: usize) -> Limits {
        let _ = index;
        Limits::default()
    }
}

/// One box of a plain `Vec<T>` or `[T]`, which then is [`Boxes`] with no conversion.
pub trait Resizable: Item {
    /// Where the box is and how big it is.
    fn rect(&self) -> Rect;

    /// What the box stays within. Default: [`Limits::default`].
    fn limits(&self) -> Limits {
        Limits::default()
    }
}

impl<T: Resizable> Boxes for [T] {
    fn rect(&self, index: usize) -> Rect {
        self[index].rect()
    }

    fn limits(&self, index: usize) -> Limits {
        self[index].limits()
    }
}

impl<T: Resizable> Boxes for Vec<T> {
    fn rect(&self, index: usize) -> Rect {
        self[index].rect()
    }

    fn limits(&self, index: usize) -> Limits {
        self[index].limits()
    }
}

/// The box a pointer is changing, as vercel's `ResizeDraft`. The host draws box `key` at `rect`
/// instead of where the app holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft<K> {
    /// The box.
    pub key: K,
    /// The handle the pointer drags.
    pub handle: Handle,
    /// Where the box shows now, before the drop rounds it to the step's grid.
    pub rect: Rect,
}

/// Why a box changed, as vercel's `ResizeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A pointer dropped a handle (vercel's `drag`).
    Drag,
    /// An arrow on a handle (vercel's `resize-key`).
    Key,
    /// The app changed it ([`Resize::resize_by`], [`Resize::resize_to`]; vercel's `imperative`).
    Code,
}

/// A new box for the app to take, in one change. It is also what a reader hears once the app
/// takes it, as vercel's `ResizeMessage`: "resized to" the width by the height, or "moved to"
/// x, y for [`Handle::Move`].
#[derive(Clone, Debug, PartialEq)]
pub struct Commit<K> {
    /// The box that changes.
    pub key: K,
    /// Its new rect.
    pub rect: Rect,
    /// The handle that changed it.
    pub handle: Handle,
    /// Why it changed.
    pub reason: Reason,
}

/// What a key did ([`Resize::on_key`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The key was the resize's, so the host stops it there.
    pub handled: bool,
    /// A change that changes the box.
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
    draft: Draft<K>,
    /// The scale at the press, then at each move. `None` for a pointer in window points.
    scale: Option<f64>,
    from: Rect,
    limits: Limits,
}

/// The boxes' resizes: the options and the pointer's press, if any. `K` is the boxes' key. The
/// app's [`Boxes`] hold the rects, and every call but a pointer move reads them as they are.
#[derive(Clone, Debug)]
pub struct Resize<K> {
    options: Options,
    drags: DragSession<Grip<K>, ()>,
}

impl<K: Clone + Eq + Hash> Default for Resize<K> {
    fn default() -> Self {
        Resize::new(Options::default())
    }
}

impl<K: Clone + Eq + Hash> Resize<K> {
    /// No press, moving edges and landing drops as `options` say.
    pub fn new(options: Options) -> Self {
        Resize {
            options,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// How far the keys move an edge, and the grid a drop lands on.
    pub fn options(&self) -> Options {
        self.options
    }

    /// Keys and drops from now on use `options`. A drag in progress keeps going.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The box a pointer is changing. `None` until the press passes the threshold.
    pub fn draft(&self) -> Option<&Draft<K>> {
        self.drags.active_data().map(|grip| &grip.draft)
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The box and the handle the open press is on, pending or dragging.
    pub fn pressed(&self) -> Option<(&K, Handle)> {
        let draft = &self.drags.data()?.draft;
        Some((&draft.key, draft.handle))
    }

    /// A key pressed on `handle` of box `on`. An arrow moves the handle's edges by the step, and
    /// Shift with an arrow by the large step, within the box's limits. On an edge handle, Home
    /// and End give the box its least and greatest size, and Page Up and Page Down move the edge
    /// by the large step, as the [module](self) says. The key is the resize's even when nothing
    /// changes, as at a limit or on a disabled box. An arrow across an edge handle's axis, End
    /// with no greatest size and no bounds, a key with Alt, ⌘ or Control, and any other key
    /// aren't. O(n) in the boxes.
    pub fn on_key<B: Boxes<Key = K> + ?Sized>(
        &self,
        boxes: &B,
        on: &K,
        handle: Handle,
        press: &KeyPress<'_>,
    ) -> Outcome<K> {
        let mods = press.mods;
        if mods.alt || mods.primary || mods.secondary {
            return Outcome::default();
        }
        if let Some(pages) = size_key(press.key, handle) {
            return self.size(boxes, on, handle, pages);
        }
        let Some((x, y)) = arrow(press.key) else {
            return Outcome::default();
        };
        let vertical_edge = matches!(handle, Handle::East | Handle::West);
        let horizontal_edge = matches!(handle, Handle::North | Handle::South);
        if (x != 0.0 && horizontal_edge) || (y != 0.0 && vertical_edge) {
            return Outcome::default();
        }
        let by = match mods.shift {
            true => self.large_step(),
            false => self.step(),
        };
        Outcome {
            handled: true,
            commit: self.fit(boxes, on, handle, Point::new(x * by, y * by), Reason::Key),
        }
    }

    /// A pointer pressed `handle` of box `on` at `at`. A drag starts once it travels
    /// [`THRESHOLD`] points ([`Resize::drag_to`]). A press while a drag is still open cancels
    /// that drag. `None` when the boxes don't hold `on`, `on` is disabled or `at` isn't finite,
    /// and the press starts nothing. O(n) in the boxes.
    pub fn press<B: Boxes<Key = K> + ?Sized>(
        &mut self,
        boxes: &B,
        on: &K,
        handle: Handle,
        at: Point,
    ) -> Option<DragId> {
        self.begin(boxes, on, handle, at, None)
    }

    /// [`Resize::press`] for a host that counts the pointer's points from the boxes' origin,
    /// where it draws the boxes `scale` times their size. The handle then stays under the pointer
    /// when the scale changes during the drag: it moves by `at / scale` at the move less
    /// `at / scale` at the press. The threshold is [`THRESHOLD`] points at every scale. Give
    /// [`Resize::drag_to`] points from the same origin.
    pub fn press_scaled<B: Boxes<Key = K> + ?Sized>(
        &mut self,
        boxes: &B,
        on: &K,
        handle: Handle,
        at: Point,
        scale: f64,
    ) -> Option<DragId> {
        self.begin(boxes, on, handle, at, Some(scale_or_1(scale)))
    }

    fn begin<B: Boxes<Key = K> + ?Sized>(
        &mut self,
        boxes: &B,
        on: &K,
        handle: Handle,
        at: Point,
        scale: Option<f64>,
    ) -> Option<DragId> {
        let _ = self.drags.cancel_active();
        let i = boxes.index_of(on)?;
        if boxes.disabled(i) {
            return None;
        }
        let from = boxes.rect(i);
        let grip = Grip {
            draft: Draft {
                key: on.clone(),
                handle,
                rect: from,
            },
            scale,
            from,
            limits: boxes.limits(i),
        };
        Some(self.drags.begin(at, grip, ())?.id)
    }

    /// The pointer of press `id` moved to `at`, over boxes the host draws `scale` times their
    /// size, with Shift held when `keep_ratio`. Once past the threshold the draft is the box its
    /// handle makes ([`resize_box`]) from the rect at the press, moved by the pointer's travel
    /// since the press divided by `scale`. With `keep_ratio` and no aspect of its own, the box
    /// keeps the ratio it had at the press. O(1).
    pub fn drag_to(&mut self, id: DragId, at: Point, scale: f64, keep_ratio: bool) {
        let scale = scale_or_1(scale);
        self.follow_scale(id, scale);
        let (origin, at, grip) = match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => return,
            DragMove::Activated { origin, at, data } | DragMove::Moved { origin, at, data } => {
                (origin, at, data)
            }
        };
        let by = Point::new((at.x - origin.x) / scale, (at.y - origin.y) / scale);
        let mut limits = grip.limits;
        if keep_ratio && ratio(limits.aspect).is_none() {
            limits.aspect = Some(grip.from.w / grip.from.h);
        }
        grip.draft.rect = resize_box(grip.from, grip.draft.handle, by, &limits);
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release rounds the
    /// draft's x, y, width and height to the step's grid and commits it, a box that turned
    /// disabled during the drag too. A cancel, a press released before the threshold, a box the
    /// boxes no longer hold and a draft that rounds to the box as it is commit nothing. O(n) in
    /// the boxes.
    pub fn end<B: Boxes<Key = K> + ?Sized>(
        &mut self,
        boxes: &B,
        id: DragId,
        end: DragEnd,
    ) -> Option<Commit<K>> {
        let DragOutcome::Committed { data, .. } = self.drags.end(id, end)? else {
            return None;
        };
        let Draft { key, handle, rect } = data.draft;
        let step = self.step();
        let to = Rect::new(
            snap_half_up(rect.x, step),
            snap_half_up(rect.y, step),
            snap_half_up(rect.w, step),
            snap_half_up(rect.h, step),
        );
        let i = boxes.index_of(&key)?;
        commit(boxes, i, key, handle, to, Reason::Drag)
    }

    /// Moves `handle`'s edges of box `key` by `by` at once, as a "Grow" button does, within the
    /// box's limits and off the grid too. `None` when the boxes don't hold `key`, `key` is
    /// disabled, `by` isn't finite or the box doesn't change. O(n) in the boxes.
    pub fn resize_by<B: Boxes<Key = K> + ?Sized>(
        &self,
        boxes: &B,
        key: &K,
        handle: Handle,
        by: Point,
    ) -> Option<Commit<K>> {
        match by.is_finite() {
            true => self.fit(boxes, key, handle, by, Reason::Code),
            false => None,
        }
    }

    /// Sets box `key` to `to` at once, as a "Maximize" button does, with no limit and a disabled
    /// box too, as vercel's `resizeTo` does. The app checks those first where it needs to.
    /// `handle` names the change for a reader, and vercel's default is [`Handle::SouthEast`].
    /// `None` when the boxes don't hold `key`, `to` isn't finite or the box doesn't change. O(n)
    /// in the boxes.
    pub fn resize_to<B: Boxes<Key = K> + ?Sized>(
        &self,
        boxes: &B,
        key: &K,
        to: Rect,
        handle: Handle,
    ) -> Option<Commit<K>> {
        if !to.is_finite() {
            return None;
        }
        let i = boxes.index_of(key)?;
        commit(boxes, i, key.clone(), handle, to, Reason::Code)
    }

    fn fit<B: Boxes<Key = K> + ?Sized>(
        &self,
        boxes: &B,
        key: &K,
        handle: Handle,
        by: Point,
        reason: Reason,
    ) -> Option<Commit<K>> {
        let i = boxes.index_of(key)?;
        if boxes.disabled(i) {
            return None;
        }
        let to = resize_box(boxes.rect(i), handle, by, &boxes.limits(i));
        commit(boxes, i, key.clone(), handle, to, reason)
    }

    /// Home, End or a Page key moved edge `handle` of box `on` by `pages` large steps along its
    /// axis, infinite for Home and End. A disabled box takes the key and changes nothing. On an
    /// enabled box that takes no largest size from its limits, End has nowhere to go and leaves
    /// the key to the page. A Page key stays the resize's even where its move overflows with no
    /// limit to stop it, and changes nothing then.
    fn size<B: Boxes<Key = K> + ?Sized>(
        &self,
        boxes: &B,
        on: &K,
        handle: Handle,
        pages: f64,
    ) -> Outcome<K> {
        let handled = |commit| Outcome {
            handled: true,
            commit,
        };
        let Some(i) = boxes.index_of(on).filter(|&i| !boxes.disabled(i)) else {
            return handled(None);
        };
        let by = pages * self.large_step();
        let by = match handle {
            Handle::North | Handle::South => Point::new(0.0, by),
            _ => Point::new(by, 0.0),
        };
        let to = resize_box(boxes.rect(i), handle, by, &boxes.limits(i));
        match (to.is_finite(), pages.is_finite()) {
            (true, _) => handled(commit(boxes, i, on.clone(), handle, to, Reason::Key)),
            (false, true) => handled(None),
            (false, false) => Outcome::default(),
        }
    }

    /// A press made with [`Resize::press_scaled`] stays on its point of the content as the scale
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
}

/// How far Home, End, Page Up or Page Down moves an edge handle's edge along its axis, in large
/// steps: infinite for Home and End, so the limits stop it at the least or greatest size. `None`
/// for any other key, and on a corner or [`Handle::Move`].
fn size_key(key: KeyName<'_>, handle: Handle) -> Option<f64> {
    let (outward, vertical) = match handle {
        Handle::North => (-1.0, true),
        Handle::South => (1.0, true),
        Handle::West => (-1.0, false),
        Handle::East => (1.0, false),
        _ => return None,
    };
    Some(match (key, vertical) {
        (KeyName::Home, _) => -outward * f64::INFINITY,
        (KeyName::End, _) => outward * f64::INFINITY,
        (KeyName::PageUp, true) => -1.0,
        (KeyName::PageDown, true) => 1.0,
        (KeyName::PageUp, false) => outward,
        (KeyName::PageDown, false) => -outward,
        _ => return None,
    })
}

fn commit<B: Boxes + ?Sized>(
    boxes: &B,
    i: usize,
    key: B::Key,
    handle: Handle,
    rect: Rect,
    reason: Reason,
) -> Option<Commit<B::Key>> {
    (boxes.rect(i) != rect).then_some(Commit {
        key,
        rect,
        handle,
        reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mods;

    #[derive(Clone, Copy, Debug)]
    struct Frame {
        name: &'static str,
        rect: Rect,
        locked: bool,
        limits: Limits,
    }

    impl Item for Frame {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.name
        }
        fn label(&self) -> &str {
            self.name
        }
        fn disabled(&self) -> bool {
            self.locked
        }
    }

    impl Resizable for Frame {
        fn rect(&self) -> Rect {
            self.rect
        }
        fn limits(&self) -> Limits {
            self.limits
        }
    }

    const FRAME: Rect = Rect::new(68.0, 40.0, 136.0, 96.0);

    fn frame_limits() -> Limits {
        Limits {
            bounds: Some(Rect::new(0.0, 0.0, 272.0, 176.0)),
            min: Size::new(60.0, 40.0),
            ..Limits::default()
        }
    }

    fn video_limits(aspect: Option<f64>) -> Limits {
        Limits {
            bounds: Some(Rect::new(0.0, 0.0, 272.0, 176.0)),
            min: Size::new(96.0, 54.0),
            max: Some(Size::new(256.0, 144.0)),
            aspect,
        }
    }

    fn one(name: &'static str, rect: Rect, limits: Limits) -> Vec<Frame> {
        vec![Frame {
            name,
            rect,
            locked: false,
            limits,
        }]
    }

    fn take(boxes: &mut [Frame], commit: &Commit<&'static str>) {
        boxes
            .iter_mut()
            .find(|b| b.name == commit.key)
            .unwrap()
            .rect = commit.rect;
    }

    fn step(step: f64) -> Resize<&'static str> {
        Resize::new(Options {
            step,
            large_step: None,
        })
    }

    fn key(key: KeyName<'static>, mods: Mods) -> KeyPress<'static> {
        KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        }
    }

    fn plain(arrow: KeyName<'static>) -> KeyPress<'static> {
        key(arrow, Mods::NONE)
    }

    fn shift(arrow: KeyName<'static>) -> KeyPress<'static> {
        let mods = Mods {
            shift: true,
            ..Mods::NONE
        };
        key(arrow, mods)
    }

    fn drag(
        r: &mut Resize<&'static str>,
        boxes: &[Frame],
        on: &'static str,
        handle: Handle,
        by: (f64, f64),
        scale: f64,
        keep_ratio: bool,
    ) -> DragId {
        let id = r.press(boxes, &on, handle, Point::new(10.0, 10.0)).unwrap();
        for i in 1..=10 {
            let t = f64::from(i) / 10.0;
            let to = Point::new(10.0 + by.0 * t, 10.0 + by.1 * t);
            r.drag_to(id, to, scale, keep_ratio);
        }
        id
    }

    fn moved(handle: Handle, dx: f64, dy: f64, limits: &Limits) -> Rect {
        resize_box(FRAME, handle, Point::new(dx, dy), limits)
    }

    #[test]
    fn each_handle_moves_its_own_edges_and_the_edges_across_stay_put() {
        let free = Limits::default();
        let cases = [
            (Handle::NorthWest, (58.0, 30.0, 146.0, 106.0)),
            (Handle::North, (68.0, 30.0, 136.0, 106.0)),
            (Handle::NorthEast, (68.0, 30.0, 146.0, 106.0)),
            (Handle::East, (68.0, 40.0, 146.0, 96.0)),
            (Handle::SouthEast, (68.0, 40.0, 146.0, 106.0)),
            (Handle::South, (68.0, 40.0, 136.0, 106.0)),
            (Handle::SouthWest, (58.0, 40.0, 146.0, 106.0)),
            (Handle::West, (58.0, 40.0, 146.0, 96.0)),
        ];
        for (handle, (x, y, w, h)) in cases {
            let outward = |west: bool, east: bool| match (west, east) {
                (true, _) => -10.0,
                (_, true) => 10.0,
                _ => 0.0,
            };
            let dx = outward(handle.west(), handle.east());
            let dy = outward(handle.north(), handle.south());
            assert_eq!(
                moved(handle, dx, dy, &free),
                Rect::new(x, y, w, h),
                "{handle:?}"
            );
        }
        assert_eq!(
            moved(Handle::Move, 10.0, -10.0, &free),
            Rect::new(78.0, 30.0, 136.0, 96.0)
        );
    }

    #[test]
    fn an_edge_handle_ignores_the_offset_across_its_axis() {
        let free = Limits::default();
        assert_eq!(
            moved(Handle::North, 30.0, -10.0, &free),
            moved(Handle::North, 0.0, -10.0, &free)
        );
        assert_eq!(
            moved(Handle::East, 10.0, 30.0, &free),
            moved(Handle::East, 10.0, 0.0, &free)
        );
    }

    #[test]
    fn a_handle_grows_up_to_its_bounds_and_shrinks_down_to_its_least_size() {
        let limits = frame_limits();
        let grown = |handle, d| moved(handle, d, d, &limits);
        assert_eq!(
            grown(Handle::SouthEast, 200.0),
            Rect::new(68.0, 40.0, 204.0, 136.0)
        );
        assert_eq!(
            grown(Handle::NorthWest, -200.0),
            Rect::new(0.0, 0.0, 204.0, 136.0)
        );
        assert_eq!(
            grown(Handle::SouthEast, -200.0),
            Rect::new(68.0, 40.0, 60.0, 40.0)
        );
        assert_eq!(
            grown(Handle::NorthWest, 200.0),
            Rect::new(144.0, 96.0, 60.0, 40.0)
        );
        assert_eq!(
            grown(Handle::NorthEast, 200.0),
            Rect::new(68.0, 96.0, 204.0, 40.0)
        );
        assert_eq!(
            grown(Handle::SouthWest, -200.0),
            Rect::new(0.0, 40.0, 204.0, 40.0)
        );
    }

    #[test]
    fn a_handle_stops_at_the_greatest_size() {
        let limits = Limits {
            max: Some(Size::new(150.0, 100.0)),
            ..frame_limits()
        };
        assert_eq!(
            moved(Handle::SouthEast, 40.0, 20.0, &limits),
            Rect::new(68.0, 40.0, 150.0, 100.0)
        );
        assert_eq!(
            moved(Handle::West, -40.0, 0.0, &limits),
            Rect::new(54.0, 40.0, 150.0, 96.0)
        );
    }

    #[test]
    fn the_move_handle_keeps_the_size_and_stays_inside_the_bounds() {
        let limits = frame_limits();
        assert_eq!(
            moved(Handle::Move, 500.0, 500.0, &limits),
            Rect::new(136.0, 80.0, 136.0, 96.0)
        );
        assert_eq!(
            moved(Handle::Move, -500.0, -500.0, &limits),
            Rect::new(0.0, 0.0, 136.0, 96.0)
        );
        let tiny = Limits {
            min: Size::new(500.0, 500.0),
            ..limits
        };
        assert_eq!(
            moved(Handle::Move, 4.0, 0.0, &tiny),
            Rect::new(72.0, 40.0, 136.0, 96.0),
            "a move keeps the size whatever the least size"
        );
    }

    #[test]
    fn the_room_left_wins_over_the_least_size_with_a_ratio_and_loses_without_one() {
        let video = Rect::new(200.0, 43.0, 60.0, 90.0);
        let by = Point::new(60.0, 0.0);
        let ratio = resize_box(video, Handle::East, by, &video_limits(Some(16.0 / 9.0)));
        assert_eq!(
            ratio.w, 72.0,
            "72 points of room, under the least width of 96"
        );
        let free = resize_box(video, Handle::East, by, &video_limits(None));
        assert_eq!(free.w, 96.0);
    }

    #[test]
    fn a_corner_with_a_ratio_follows_the_edge_that_moved_further() {
        let video = Rect::new(56.0, 43.0, 160.0, 90.0);
        let limits = video_limits(Some(16.0 / 9.0));
        let wider = resize_box(video, Handle::SouthEast, Point::new(32.0, 0.0), &limits);
        assert_eq!(wider, Rect::new(56.0, 43.0, 192.0, 108.0));
        let taller = resize_box(video, Handle::SouthEast, Point::new(0.0, 18.0), &limits);
        assert_eq!(taller, Rect::new(56.0, 43.0, 192.0, 108.0));
        let smaller = resize_box(video, Handle::SouthEast, Point::new(-200.0, 0.0), &limits);
        assert_eq!(smaller, Rect::new(56.0, 43.0, 96.0, 54.0));
    }

    #[test]
    fn a_corner_from_a_side_of_0_lets_the_height_lead_as_vercels_comparison_with_nan_does() {
        let limits = Limits {
            aspect: Some(0.25),
            ..Limits::default()
        };
        let no_width = Rect::new(20.0, 60.0, 0.0, 4.0);
        let down = resize_box(no_width, Handle::SouthEast, Point::new(0.0, 4.0), &limits);
        assert_eq!(down, Rect::new(20.0, 60.0, 2.0, 8.0));
        let no_height = Rect::new(20.0, 60.0, 4.0, 0.0);
        let right = resize_box(no_height, Handle::SouthEast, Point::new(4.0, 0.0), &limits);
        assert_eq!(right, Rect::new(20.0, 60.0, 1.0, 4.0));
    }

    #[test]
    fn an_edge_with_a_ratio_sets_the_other_side_about_the_middle() {
        let video = Rect::new(56.0, 43.0, 160.0, 90.0);
        let limits = video_limits(Some(16.0 / 9.0));
        let east = resize_box(video, Handle::East, Point::new(32.0, 0.0), &limits);
        assert_eq!(east, Rect::new(56.0, 34.0, 192.0, 108.0));
        let south = resize_box(video, Handle::South, Point::new(0.0, 18.0), &limits);
        assert_eq!(south, Rect::new(40.0, 43.0, 192.0, 108.0));
        let at_the_left = Rect::new(0.0, 16.0, 224.0, 126.0);
        let north = resize_box(at_the_left, Handle::North, Point::new(0.0, -20.0), &limits);
        assert_eq!(
            north, at_the_left,
            "the top edge can't grow the width about a middle with no room to its left"
        );
    }

    #[test]
    fn a_ratio_holds_vercels_video_within_its_limits_and_shift_moves_the_large_step() {
        let mut video = one(
            "Video",
            Rect::new(56.0, 43.0, 160.0, 90.0),
            video_limits(Some(16.0 / 9.0)),
        );
        let mut r = Resize::new(Options {
            step: 1.0,
            large_step: Some(16.0),
        });
        let moves = [
            (
                Handle::Move,
                (-56.0, -27.0),
                Rect::new(0.0, 16.0, 160.0, 90.0),
            ),
            (
                Handle::SouthEast,
                (64.0, 0.0),
                Rect::new(0.0, 16.0, 224.0, 126.0),
            ),
            (
                Handle::East,
                (200.0, 0.0),
                Rect::new(0.0, 7.0, 256.0, 144.0),
            ),
        ];
        for (handle, by, rect) in moves {
            let id = drag(&mut r, &video, "Video", handle, by, 1.0, false);
            let commit = r.end(&video, id, DragEnd::Commit).unwrap();
            assert_eq!(commit.rect, rect, "{handle:?}");
            take(&mut video, &commit);
        }
        let out = r.on_key(&video, &"Video", Handle::SouthEast, &shift(KeyName::Left));
        let commit = out.commit.unwrap();
        assert_eq!(commit.rect, Rect::new(0.0, 7.0, 240.0, 135.0));
        assert_eq!(commit.reason, Reason::Key);
        take(&mut video, &commit);
        video[0].limits.aspect = None;
        let out = r.on_key(&video, &"Video", Handle::SouthEast, &shift(KeyName::Up));
        assert_eq!(out.commit.unwrap().rect, Rect::new(0.0, 7.0, 240.0, 119.0));
    }

    #[test]
    fn a_corner_drag_commits_once_on_drop_and_escape_puts_it_back() {
        let frame = one("Frame", FRAME, frame_limits());
        let mut r = step(4.0);
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 20.0),
            1.0,
            false,
        );
        assert_eq!(
            r.draft(),
            Some(&Draft {
                key: "Frame",
                handle: Handle::SouthEast,
                rect: Rect::new(68.0, 40.0, 176.0, 116.0),
            })
        );
        assert_eq!(r.end(&frame, id, DragEnd::Cancel), None);
        assert_eq!(r.draft(), None);
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 20.0),
            1.0,
            false,
        );
        assert_eq!(
            r.end(&frame, id, DragEnd::Commit),
            Some(Commit {
                key: "Frame",
                rect: Rect::new(68.0, 40.0, 176.0, 116.0),
                handle: Handle::SouthEast,
                reason: Reason::Drag,
            })
        );
        assert_eq!(r.drag_id(), None);
    }

    #[test]
    fn a_drop_rounds_x_y_width_and_height_to_the_steps_grid() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = step(4.0);
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::NorthWest,
            (-41.0, -21.0),
            1.0,
            false,
        );
        assert_eq!(r.draft().unwrap().rect, Rect::new(27.0, 19.0, 177.0, 117.0));
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(28.0, 20.0, 176.0, 116.0));
    }

    #[test]
    fn a_half_rounds_up_as_javascripts_math_round_does() {
        let frame = one("Frame", Rect::new(0.0, 0.0, 10.0, 10.0), Limits::default());
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::Move,
            (-5.0, 5.0),
            2.0,
            false,
        );
        assert_eq!(r.draft().unwrap().rect, Rect::new(-2.5, 2.5, 10.0, 10.0));
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(-2.0, 3.0, 10.0, 10.0));
        assert_eq!(commit.handle, Handle::Move);
    }

    #[test]
    fn a_drag_on_a_zoomed_desktop_follows_the_pointer_and_a_locked_window_takes_none() {
        let window = |name, rect, locked| Frame {
            name,
            rect,
            locked,
            limits: Limits {
                bounds: Some(Rect::new(0.0, 0.0, 360.0, 220.0)),
                min: Size::new(100.0, 60.0),
                ..Limits::default()
            },
        };
        let mut desktop = vec![
            window("Mail", Rect::new(20.0, 20.0, 160.0, 100.0), false),
            window("Notes", Rect::new(200.0, 100.0, 140.0, 100.0), true),
        ];
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &desktop,
            "Mail",
            Handle::SouthEast,
            (30.0, 15.0),
            0.75,
            false,
        );
        let commit = r.end(&desktop, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(20.0, 20.0, 200.0, 120.0));
        take(&mut desktop, &commit);
        let at = Point::new(0.0, 0.0);
        assert_eq!(r.press(&desktop, &"Notes", Handle::SouthEast, at), None);
        assert_eq!(r.drag_id(), None);
        let grow = r.resize_by(&desktop, &"Mail", Handle::SouthEast, Point::new(40.0, 40.0));
        let grow = grow.unwrap();
        assert_eq!(grow.rect, Rect::new(20.0, 20.0, 240.0, 160.0));
        assert_eq!(grow.reason, Reason::Code);
        take(&mut desktop, &grow);
        let full = Rect::new(0.0, 0.0, 360.0, 220.0);
        let maximize = r
            .resize_to(&desktop, &"Mail", full, Handle::SouthEast)
            .unwrap();
        assert_eq!(maximize.rect, full);
        assert_eq!(maximize.reason, Reason::Code);
    }

    #[test]
    fn shift_during_a_drag_keeps_the_ratio_the_box_had_at_the_press() {
        let frame = one(
            "Frame",
            Rect::new(20.0, 20.0, 160.0, 100.0),
            Limits::default(),
        );
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 0.0),
            1.0,
            true,
        );
        assert_eq!(r.draft().unwrap().rect, Rect::new(20.0, 20.0, 200.0, 125.0));
        r.drag_to(id, Point::new(50.0, 10.0), 1.0, false);
        assert_eq!(
            r.draft().unwrap().rect,
            Rect::new(20.0, 20.0, 200.0, 100.0),
            "letting go of Shift drops the ratio"
        );
        r.drag_to(id, Point::new(50.0, 10.0), 1.0, true);
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(20.0, 20.0, 200.0, 125.0));
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::East,
            (40.0, 0.0),
            1.0,
            true,
        );
        assert_eq!(
            r.draft().unwrap().rect,
            Rect::new(20.0, 7.5, 200.0, 125.0),
            "an edge with Shift sets the height about the middle, as vercel's fit does"
        );
        let _ = r.end(&frame, id, DragEnd::Cancel);
    }

    #[test]
    fn a_boxs_own_aspect_wins_over_shift() {
        let limits = Limits {
            aspect: Some(2.0),
            ..Limits::default()
        };
        let frame = one("Frame", Rect::new(20.0, 20.0, 160.0, 100.0), limits);
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 0.0),
            1.0,
            true,
        );
        assert_eq!(r.draft().unwrap().rect, Rect::new(20.0, 20.0, 200.0, 100.0));
        let _ = r.end(&frame, id, DragEnd::Cancel);
    }

    #[test]
    fn a_press_within_the_threshold_drags_nothing_and_its_release_commits_nothing() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (2.0, 0.0),
            1.0,
            false,
        );
        assert_eq!(r.draft(), None);
        assert_eq!(r.pressed(), Some((&"Frame", Handle::SouthEast)));
        assert_eq!(r.end(&frame, id, DragEnd::Commit), None);
        assert_eq!(r.drag_id(), None);
    }

    #[test]
    fn the_offset_counts_from_the_press_once_past_the_threshold() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let id = r
            .press(&frame, &"Frame", Handle::East, Point::new(10.0, 10.0))
            .unwrap();
        r.drag_to(id, Point::new(15.0, 10.0), 1.0, false);
        assert_eq!(r.draft().unwrap().rect, Rect::new(68.0, 40.0, 141.0, 96.0));
    }

    #[test]
    fn a_drag_that_ends_where_it_began_commits_nothing() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = step(4.0);
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 0.0),
            1.0,
            false,
        );
        r.drag_to(id, Point::new(11.0, 9.0), 1.0, false);
        assert!(r.draft().is_some());
        assert_eq!(
            r.end(&frame, id, DragEnd::Commit),
            None,
            "it rounds back to 136 by 96"
        );
    }

    #[test]
    fn arrows_move_each_handles_edges_by_a_step_and_shift_by_ten() {
        let frame = one("Frame", FRAME, frame_limits());
        let r = step(4.0);
        let keyed = |handle, press: KeyPress<'static>| {
            let out = r.on_key(&frame, &"Frame", handle, &press);
            assert!(out.handled, "{handle:?} {:?}", press.key);
            out.commit.unwrap().rect
        };
        assert_eq!(
            keyed(Handle::SouthEast, plain(KeyName::Right)),
            Rect::new(68.0, 40.0, 140.0, 96.0)
        );
        assert_eq!(
            keyed(Handle::SouthEast, plain(KeyName::Down)),
            Rect::new(68.0, 40.0, 136.0, 100.0)
        );
        assert_eq!(
            keyed(Handle::NorthWest, plain(KeyName::Left)),
            Rect::new(64.0, 40.0, 140.0, 96.0)
        );
        assert_eq!(
            keyed(Handle::NorthWest, plain(KeyName::Up)),
            Rect::new(68.0, 36.0, 136.0, 100.0)
        );
        assert_eq!(
            keyed(Handle::North, plain(KeyName::Down)),
            Rect::new(68.0, 44.0, 136.0, 92.0)
        );
        assert_eq!(
            keyed(Handle::West, plain(KeyName::Right)),
            Rect::new(72.0, 40.0, 132.0, 96.0)
        );
        assert_eq!(
            keyed(Handle::East, shift(KeyName::Right)),
            Rect::new(68.0, 40.0, 176.0, 96.0)
        );
        assert_eq!(
            keyed(Handle::Move, plain(KeyName::Up)),
            Rect::new(68.0, 36.0, 136.0, 96.0)
        );
        assert_eq!(
            keyed(Handle::Move, shift(KeyName::Left)),
            Rect::new(28.0, 40.0, 136.0, 96.0)
        );
    }

    #[test]
    fn an_edge_handle_takes_only_the_arrows_along_its_axis() {
        let frame = one("Frame", FRAME, Limits::default());
        let r = Resize::default();
        for (handle, across) in [
            (Handle::North, [KeyName::Left, KeyName::Right]),
            (Handle::South, [KeyName::Left, KeyName::Right]),
            (Handle::East, [KeyName::Up, KeyName::Down]),
            (Handle::West, [KeyName::Up, KeyName::Down]),
        ] {
            for arrow in across {
                let out = r.on_key(&frame, &"Frame", handle, &plain(arrow));
                assert_eq!(out, Outcome::default(), "{handle:?} {arrow:?}");
            }
        }
    }

    #[test]
    fn alt_command_control_and_other_keys_arent_the_resizes() {
        let frame = one("Frame", FRAME, Limits::default());
        let r = Resize::default();
        let held = [
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ];
        for mods in held {
            let out = r.on_key(
                &frame,
                &"Frame",
                Handle::SouthEast,
                &key(KeyName::Right, mods),
            );
            assert_eq!(out, Outcome::default(), "{mods:?}");
        }
        for other in [KeyName::Home, KeyName::Escape, KeyName::Text("a")] {
            let out = r.on_key(&frame, &"Frame", Handle::SouthEast, &plain(other));
            assert_eq!(out, Outcome::default(), "{other:?}");
        }
    }

    const SIZE_KEYS: [KeyName<'static>; 4] = [
        KeyName::PageUp,
        KeyName::PageDown,
        KeyName::Home,
        KeyName::End,
    ];

    #[test]
    fn home_end_and_the_page_keys_on_each_edge_size_the_box_within_its_bounds() {
        let frame = one("Frame", FRAME, frame_limits());
        let r = step(4.0);
        let cases = [
            (
                Handle::East,
                [(68.0, 40.0, 176.0, 96.0), (68.0, 40.0, 96.0, 96.0)],
                [(68.0, 40.0, 60.0, 96.0), (68.0, 40.0, 204.0, 96.0)],
            ),
            (
                Handle::West,
                [(28.0, 40.0, 176.0, 96.0), (108.0, 40.0, 96.0, 96.0)],
                [(144.0, 40.0, 60.0, 96.0), (0.0, 40.0, 204.0, 96.0)],
            ),
            (
                Handle::North,
                [(68.0, 0.0, 136.0, 136.0), (68.0, 80.0, 136.0, 56.0)],
                [(68.0, 96.0, 136.0, 40.0), (68.0, 0.0, 136.0, 136.0)],
            ),
            (
                Handle::South,
                [(68.0, 40.0, 136.0, 56.0), (68.0, 40.0, 136.0, 136.0)],
                [(68.0, 40.0, 136.0, 40.0), (68.0, 40.0, 136.0, 136.0)],
            ),
        ];
        for (handle, pages, ends) in cases {
            let [up, down] = pages;
            let [home, end] = ends;
            for (key, (x, y, w, h)) in SIZE_KEYS.into_iter().zip([up, down, home, end]) {
                let out = r.on_key(&frame, &"Frame", handle, &plain(key));
                let commit = out.commit.expect("a change");
                assert_eq!(commit.rect, Rect::new(x, y, w, h), "{key:?} on {handle:?}");
                assert_eq!((commit.handle, commit.reason), (handle, Reason::Key));
                assert!(out.handled);
                let out = r.on_key(&frame, &"Frame", handle, &shift(key));
                assert_eq!(
                    out.commit.unwrap().rect,
                    commit.rect,
                    "Shift changes nothing"
                );
            }
        }
    }

    #[test]
    fn the_page_keys_move_the_large_step_and_stop_at_the_least_size() {
        let frame = one("Frame", FRAME, frame_limits());
        let r = Resize::new(Options {
            step: 4.0,
            large_step: Some(16.0),
        });
        let out = r.on_key(&frame, &"Frame", Handle::East, &plain(KeyName::PageUp));
        assert_eq!(out.commit.unwrap().rect, Rect::new(68.0, 40.0, 152.0, 96.0));
        let least = one("Frame", Rect::new(68.0, 40.0, 60.0, 96.0), frame_limits());
        let out = r.on_key(&least, &"Frame", Handle::East, &plain(KeyName::PageDown));
        assert_eq!(
            out,
            Outcome {
                handled: true,
                commit: None,
            }
        );
    }

    #[test]
    fn end_reaches_the_greatest_size_where_there_is_one_and_else_is_the_pages() {
        let limits = Limits {
            max: Some(Size::new(150.0, 100.0)),
            ..Limits::default()
        };
        let capped = one("Frame", FRAME, limits);
        let r = Resize::default();
        let end = |boxes: &[Frame], handle| r.on_key(boxes, &"Frame", handle, &plain(KeyName::End));
        let out = end(&capped, Handle::West);
        assert_eq!(out.commit.unwrap().rect, Rect::new(54.0, 40.0, 150.0, 96.0));
        let out = end(&capped, Handle::South);
        assert_eq!(
            out.commit.unwrap().rect,
            Rect::new(68.0, 40.0, 136.0, 100.0)
        );
        let free = one("Frame", FRAME, Limits::default());
        for handle in [Handle::North, Handle::East, Handle::South, Handle::West] {
            assert_eq!(end(&free, handle), Outcome::default(), "{handle:?}");
        }
        let out = r.on_key(&free, &"Frame", Handle::East, &plain(KeyName::Home));
        assert_eq!(out.commit.unwrap().rect, Rect::new(68.0, 40.0, 1.0, 96.0));
        let out = r.on_key(&free, &"Frame", Handle::North, &plain(KeyName::PageUp));
        assert_eq!(
            out.commit.unwrap().rect,
            Rect::new(68.0, 30.0, 136.0, 106.0)
        );
    }

    #[test]
    fn a_page_key_whose_large_step_overflows_goes_as_far_as_the_limits_and_stays_the_resizes() {
        let free = one("Frame", FRAME, Limits::default());
        let r = step(f64::MAX);
        let page = |key| r.on_key(&free, &"Frame", Handle::East, &plain(key));
        let held = Outcome {
            handled: true,
            commit: None,
        };
        assert_eq!(page(KeyName::PageUp), held, "no greatest size to stop at");
        let down = page(KeyName::PageDown);
        assert!(down.handled);
        assert_eq!(down.commit.unwrap().rect, Rect::new(68.0, 40.0, 1.0, 96.0));
    }

    #[test]
    fn home_and_end_on_an_edge_with_a_ratio_set_the_other_side_about_the_middle() {
        let video = one(
            "Video",
            Rect::new(56.0, 43.0, 160.0, 90.0),
            video_limits(Some(16.0 / 9.0)),
        );
        let r = Resize::default();
        let keyed = |key| {
            let out = r.on_key(&video, &"Video", Handle::East, &plain(key));
            out.commit.unwrap().rect
        };
        assert_eq!(
            keyed(KeyName::End),
            Rect::new(56.0, 27.25, 216.0, 121.5),
            "216 points of room right of it, and 144 high fits about its middle"
        );
        assert_eq!(keyed(KeyName::Home), Rect::new(56.0, 61.0, 96.0, 54.0));
        let out = r.on_key(&video, &"Video", Handle::South, &plain(KeyName::End));
        let rect = out.commit.unwrap().rect;
        assert_eq!((rect.y, rect.h), (43.0, 133.0), "down to the bounds");
    }

    #[test]
    fn a_corner_and_the_move_handle_leave_home_end_and_the_page_keys_to_the_page() {
        let frame = one("Frame", FRAME, frame_limits());
        let r = Resize::default();
        for handle in [Handle::NorthWest, Handle::SouthEast, Handle::Move] {
            for key in SIZE_KEYS {
                let out = r.on_key(&frame, &"Frame", handle, &plain(key));
                assert_eq!(out, Outcome::default(), "{key:?} on {handle:?}");
            }
        }
        let held = [
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ];
        for mods in held {
            for k in SIZE_KEYS {
                let out = r.on_key(&frame, &"Frame", Handle::East, &key(k, mods));
                assert_eq!(out, Outcome::default(), "{k:?} with {mods:?}");
            }
        }
    }

    #[test]
    fn an_arrow_at_a_limit_is_handled_and_commits_nothing() {
        let frame = one("Frame", Rect::new(68.0, 40.0, 204.0, 136.0), frame_limits());
        let r = step(4.0);
        let out = r.on_key(&frame, &"Frame", Handle::SouthEast, &plain(KeyName::Right));
        assert_eq!(
            out,
            Outcome {
                handled: true,
                commit: None,
            }
        );
    }

    #[test]
    fn a_disabled_box_takes_no_change_and_its_arrows_are_still_the_resizes() {
        let mut frame = one("Frame", FRAME, Limits::default());
        frame[0].locked = true;
        let mut r = Resize::default();
        let out = r.on_key(&frame, &"Frame", Handle::SouthEast, &plain(KeyName::Right));
        assert_eq!(
            out,
            Outcome {
                handled: true,
                commit: None,
            }
        );
        for key in [KeyName::PageUp, KeyName::Home, KeyName::End] {
            let out = r.on_key(&frame, &"Frame", Handle::West, &plain(key));
            let held = Outcome {
                handled: true,
                commit: None,
            };
            assert_eq!(out, held, "{key:?}, unlike vercel, which passes it on");
        }
        assert_eq!(
            r.press(&frame, &"Frame", Handle::SouthEast, Point::default()),
            None
        );
        let by = Point::new(4.0, 4.0);
        assert_eq!(r.resize_by(&frame, &"Frame", Handle::SouthEast, by), None);
        let to = Rect::new(0.0, 0.0, 10.0, 10.0);
        let set = r.resize_to(&frame, &"Frame", to, Handle::SouthEast);
        assert_eq!(
            set.unwrap().rect,
            to,
            "resize_to sets a disabled box as vercel's does"
        );
    }

    #[test]
    fn a_press_on_a_disabled_box_still_cancels_an_open_drag() {
        let mut boxes = one("a", FRAME, Limits::default());
        boxes.push(Frame {
            name: "b",
            locked: true,
            ..boxes[0]
        });
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &boxes,
            "a",
            Handle::SouthEast,
            (40.0, 0.0),
            1.0,
            false,
        );
        assert_eq!(r.press(&boxes, &"b", Handle::Move, Point::default()), None);
        assert_eq!(r.draft(), None);
        assert_eq!(r.end(&boxes, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_box_that_turns_disabled_during_its_drag_keeps_it_to_the_drop() {
        let mut frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let id = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 20.0),
            1.0,
            false,
        );
        frame[0].locked = true;
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(68.0, 40.0, 176.0, 116.0));
    }

    #[test]
    fn a_change_that_changes_nothing_commits_nothing() {
        let frame = one("Frame", FRAME, Limits::default());
        let r = Resize::default();
        assert_eq!(
            r.resize_to(&frame, &"Frame", FRAME, Handle::SouthEast),
            None
        );
        let still = Point::new(0.0, 0.0);
        assert_eq!(
            r.resize_by(&frame, &"Frame", Handle::SouthEast, still),
            None
        );
    }

    #[test]
    fn a_key_the_boxes_dont_hold_takes_no_part() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let to = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(r.resize_to(&frame, &"gone", to, Handle::SouthEast), None);
        let by = Point::new(4.0, 4.0);
        assert_eq!(r.resize_by(&frame, &"gone", Handle::SouthEast, by), None);
        assert_eq!(
            r.press(&frame, &"gone", Handle::SouthEast, Point::default()),
            None
        );
    }

    #[test]
    fn a_change_from_code_that_isnt_finite_commits_nothing() {
        let frame = one("Frame", FRAME, Limits::default());
        let r = Resize::default();
        let by = Point::new(f64::NAN, 4.0);
        assert_eq!(r.resize_by(&frame, &"Frame", Handle::SouthEast, by), None);
        let to = Rect::new(0.0, 0.0, f64::INFINITY, 10.0);
        assert_eq!(r.resize_to(&frame, &"Frame", to, Handle::SouthEast), None);
    }

    #[test]
    fn a_press_while_a_drag_is_open_cancels_it() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let first = drag(
            &mut r,
            &frame,
            "Frame",
            Handle::SouthEast,
            (40.0, 0.0),
            1.0,
            false,
        );
        let second = r
            .press(&frame, &"Frame", Handle::Move, Point::new(60.0, 10.0))
            .unwrap();
        assert_eq!(r.draft(), None);
        assert_eq!(r.end(&frame, first, DragEnd::Commit), None);
        assert_eq!(r.drag_id(), Some(second));
        assert_eq!(r.pressed(), Some((&"Frame", Handle::Move)));
    }

    #[test]
    fn a_press_with_its_scale_stays_on_its_point_of_the_box_at_another_scale() {
        let frame = one("Frame", FRAME, Limits::default());
        let mut r = step(1.0);
        let at = Point::new(280.0, 200.0);
        let id = r.press_scaled(&frame, &"Frame", Handle::SouthEast, at, 2.0);
        let id = id.unwrap();
        let mut grown = |x, y, scale| {
            r.drag_to(id, Point::new(x, y), scale, false);
            let rect = r.draft().unwrap().rect;
            (rect.w - FRAME.w, rect.h - FRAME.h)
        };
        assert_eq!(grown(320.0, 200.0, 2.0), (20.0, 0.0));
        assert_eq!(grown(640.0, 400.0, 4.0), (20.0, 0.0));
        assert_eq!(grown(644.0, 408.0, 4.0), (21.0, 2.0));
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect.w, FRAME.w + 21.0);

        let id = r.press(&frame, &"Frame", Handle::East, at).unwrap();
        for (scale, by) in [(2.0, 20.0), (4.0, 10.0)] {
            r.drag_to(id, Point::new(320.0, 200.0), scale, false);
            let w = r.draft().unwrap().rect.w;
            assert_eq!(w, FRAME.w + by, "without it, the travel over the scale now");
        }
    }

    #[test]
    fn the_threshold_is_3_window_points_at_every_scale() {
        let frame = one("Frame", FRAME, Limits::default());
        for pressed_at in [4.0, 1.0] {
            let mut r = step(1.0);
            let at = Point::new(10.0 * pressed_at, 10.0 * pressed_at);
            let id = r.press_scaled(&frame, &"Frame", Handle::East, at, pressed_at);
            let id = id.unwrap();
            r.drag_to(id, Point::new(42.9, 40.0), 4.0, false);
            assert_eq!(r.draft(), None, "pressed at {pressed_at}");
            r.drag_to(id, Point::new(43.0, 40.0), 4.0, false);
            assert_eq!(r.draft().unwrap().rect.w, FRAME.w + 0.75);
        }
    }

    #[test]
    fn a_scale_a_step_or_an_aspect_that_isnt_above_0_counts_as_none() {
        let frame = one("Frame", FRAME, Limits::default());
        for bad in [0.0, -2.0, f64::NAN] {
            let mut r = step(bad);
            let id = drag(
                &mut r,
                &frame,
                "Frame",
                Handle::East,
                (5.4, 0.0),
                bad,
                false,
            );
            let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
            assert_eq!(commit.rect, Rect::new(68.0, 40.0, 141.0, 96.0));
            let out = r.on_key(&frame, &"Frame", Handle::East, &shift(KeyName::Right));
            assert_eq!(out.commit.unwrap().rect.w, 146.0, "ten steps of 1");
            let limits = Limits {
                aspect: Some(bad),
                ..Limits::default()
            };
            let east = resize_box(FRAME, Handle::East, Point::new(4.0, 0.0), &limits);
            assert_eq!(east, Rect::new(68.0, 40.0, 140.0, 96.0));
        }
    }

    #[test]
    fn a_key_with_a_ratio_lands_off_the_grid() {
        let video = one(
            "Video",
            Rect::new(56.0, 43.0, 160.0, 90.0),
            video_limits(Some(16.0 / 9.0)),
        );
        let r = step(4.0);
        let out = r.on_key(&video, &"Video", Handle::East, &plain(KeyName::Right));
        assert_eq!(
            out.commit.unwrap().rect,
            Rect::new(56.0, 41.875, 164.0, 92.25)
        );
    }

    #[test]
    fn a_drag_reads_the_rect_at_the_press() {
        let mut frame = one("Frame", FRAME, Limits::default());
        let mut r = Resize::default();
        let id = r
            .press(&frame, &"Frame", Handle::East, Point::new(10.0, 10.0))
            .unwrap();
        frame[0].rect.w = 50.0;
        r.drag_to(id, Point::new(20.0, 10.0), 1.0, false);
        let commit = r.end(&frame, id, DragEnd::Commit).unwrap();
        assert_eq!(commit.rect, Rect::new(68.0, 40.0, 146.0, 96.0));
    }
}
