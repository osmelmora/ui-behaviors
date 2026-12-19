//! One pointer drag at a time, from press to release or cancel. A widget keeps its own data
//! for the drag and the values a cancel puts back. With a slop, a press waits until the
//! pointer travels that far before the drag takes over, so a click stays a click.
//!
//! [`THRESHOLD`] is that slop for a drag that moves items, and [`edge_velocity`] is how fast
//! such a drag scrolls an area it nears the edge of, as vercel's `dragThreshold` and
//! `createAutoScroll` (`packages/core/src/foundation/drag-and-drop`).

use crate::geometry::Point;

/// How far a press travels, in points, before it moves an item rather than clicks it, as
/// vercel's `dragThreshold`. Vercel waits for 3 points along either axis. A [`DragSession`] with this
/// slop waits for 3 points of distance, so a diagonal press drags a little sooner here.
pub const THRESHOLD: f64 = 3.0;

/// How far in from a scroll area's edge a drag starts scrolling it, in points, as vercel's
/// default `edge`.
pub const EDGE: f64 = 48.0;

/// How fast a drag scrolls at most, in points per frame, as vercel's default `speed`.
pub const EDGE_SPEED: f64 = 18.0;

/// How fast a drag at `at` scrolls an area that spans `start` to `end` along one axis, in points
/// per frame, as vercel's `createAutoScroll` steps it. It is negative toward the start, positive
/// toward the end, and 0 away from both edges. The band along each edge is `edge` deep, or a
/// third of the span when that is less. The speed grows from 0 at the band's inner side to
/// `speed` at the edge, and stays `speed` past it. It is 0 when a value isn't finite or the span
/// is empty. One call is a few comparisons.
pub fn edge_velocity(at: f64, start: f64, end: f64, edge: f64, speed: f64) -> f64 {
    let band = edge.min((end - start) / 3.0);
    if ![at, start, end, edge, speed].iter().all(|v| v.is_finite()) || band <= 0.0 {
        return 0.0;
    }
    if at < start + band {
        return -speed * ((start + band - at) / band).min(1.0);
    }
    if at > end - band {
        return speed * ((at - (end - band)) / band).min(1.0);
    }
    0.0
}

/// `scale`, or 1 for one that isn't finite and above 0.
pub(crate) fn scale_or_1(scale: f64) -> f64 {
    match scale.is_finite() && scale > 0.0 {
        true => scale,
        false => 1.0,
    }
}

/// One pointer gesture, minted by [`DragSession::begin`]. No two gestures share a token. A token
/// moves or ends nothing in a session that didn't mint it, unless that session is a clone made
/// while the gesture was open. It also moves or ends nothing in a session where its gesture has
/// ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DragId(u64);

/// How a drag ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEnd {
    /// Released. The gesture's values stand.
    Commit,
    /// Escape, a window blur or a cancelled touch. The values from before the press return.
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
struct Entry<D, R> {
    id: DragId,
    origin: Point,
    data: D,
    restore: R,
}

#[derive(Clone, Debug, PartialEq)]
enum State<D, R> {
    Idle,
    Pending(Entry<D, R>),
    Active(Entry<D, R>),
}

/// A widget's pointer drags. `D` is the widget's data for one drag, and `R` is what a cancel
/// puts back. At most one gesture is open at a time. A pending gesture is pressed but hasn't
/// moved the slop yet. An active one is dragging.
#[derive(Clone, Debug, PartialEq)]
pub struct DragSession<D, R> {
    slop: f64,
    state: State<D, R>,
}

/// A gesture that closed without a release. The widget puts `restore` back if the drag
/// changed anything.
#[derive(Clone, Debug, PartialEq)]
pub struct CancelledDrag<D, R> {
    /// The widget's data for the gesture.
    pub data: D,
    /// What the widget put aside at the press.
    pub restore: R,
    /// Whether the gesture had passed the slop.
    pub was_active: bool,
}

/// What [`DragSession::begin`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct Began<D, R> {
    /// The new gesture's token.
    pub id: DragId,
    /// Whether the gesture is active from the press, which it is with no slop.
    pub active: bool,
    /// The gesture the press cancelled.
    pub interrupted: Option<CancelledDrag<D, R>>,
}

/// What a move did ([`DragSession::update`]). `T` is the widget's data for the drag.
#[derive(Debug, PartialEq)]
pub enum DragMove<T> {
    /// Not the open gesture's token, or a point that isn't finite. Nothing changed.
    Ignored,
    /// Still within the slop of the press. The gesture stays pending.
    Pending,
    /// The move reached the slop, and the gesture is active from this move on.
    Activated {
        /// Where the press was.
        origin: Point,
        /// Where the pointer is now.
        at: Point,
        /// The widget's data for the gesture.
        data: T,
    },
    /// A move of an active gesture.
    Moved {
        /// Where the press was.
        origin: Point,
        /// Where the pointer is now.
        at: Point,
        /// The widget's data for the gesture.
        data: T,
    },
}

/// How a gesture ended ([`DragSession::end`]).
#[derive(Clone, Debug, PartialEq)]
pub enum DragOutcome<D, R> {
    /// Released before the slop. The press was a click, not a drag.
    ReleasedBeforeSlop {
        /// The widget's data for the gesture.
        data: D,
        /// What the widget put aside at the press.
        restore: R,
    },
    /// Released after the slop. The drag's values stand.
    Committed {
        /// The widget's data for the gesture.
        data: D,
        /// What the widget put aside at the press.
        restore: R,
    },
    /// Cancelled. The widget puts `restore` back.
    Cancelled {
        /// The widget's data for the gesture.
        data: D,
        /// What the widget put aside at the press.
        restore: R,
        /// Whether the gesture had passed the slop.
        was_active: bool,
    },
}

impl<D, R> Default for DragSession<D, R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D, R> DragSession<D, R> {
    /// No slop. Every press is active at once.
    pub fn new() -> Self {
        DragSession {
            slop: 0.0,
            state: State::Idle,
        }
    }

    /// A press stays pending until the pointer is `slop` away from it. `None` for a slop that
    /// isn't finite or is below zero.
    pub fn with_slop(slop: f64) -> Option<Self> {
        (slop.is_finite() && slop >= 0.0).then(|| DragSession {
            slop: if slop == 0.0 { 0.0 } else { slop },
            ..Self::new()
        })
    }

    /// How far the pointer travels before a press becomes a drag.
    pub fn slop(&self) -> f64 {
        self.slop
    }

    /// The open gesture's token, pending or active.
    pub fn id(&self) -> Option<DragId> {
        self.entry().map(|entry| entry.id)
    }

    /// No gesture is open.
    pub fn is_idle(&self) -> bool {
        matches!(self.state, State::Idle)
    }

    /// A gesture is pressed but within the slop.
    pub fn is_pending(&self) -> bool {
        matches!(self.state, State::Pending(_))
    }

    /// A gesture is dragging.
    pub fn is_active(&self) -> bool {
        matches!(self.state, State::Active(_))
    }

    /// Where the open gesture was pressed.
    pub fn origin(&self) -> Option<Point> {
        self.entry().map(|entry| entry.origin)
    }

    /// The open gesture's data, pending or active.
    pub fn data(&self) -> Option<&D> {
        self.entry().map(|entry| &entry.data)
    }

    /// The open gesture's data, pending or active, to change.
    pub fn data_mut(&mut self) -> Option<&mut D> {
        match &mut self.state {
            State::Idle => None,
            State::Pending(entry) | State::Active(entry) => Some(&mut entry.data),
        }
    }

    /// The active gesture's data. `None` while idle or pending.
    pub fn active_data(&self) -> Option<&D> {
        match &self.state {
            State::Active(entry) => Some(&entry.data),
            State::Idle | State::Pending(_) => None,
        }
    }

    /// A press at `origin` opens a gesture with the widget's `data` and its `restore`. If a
    /// gesture is still open, the press cancels it first and returns it in
    /// [`Began::interrupted`]. `None` for an origin that isn't finite, and nothing changes.
    #[must_use = "keep the token and put back an interrupted gesture's values"]
    pub fn begin(&mut self, origin: Point, data: D, restore: R) -> Option<Began<D, R>> {
        if !origin.is_finite() {
            return None;
        }
        let interrupted = self.cancel_active();
        let id = DragId(crate::token::mint());
        let entry = Entry {
            id,
            origin,
            data,
            restore,
        };
        let active = self.slop == 0.0;
        self.state = match active {
            true => State::Active(entry),
            false => State::Pending(entry),
        };
        Some(Began {
            id,
            active,
            interrupted,
        })
    }

    /// The pointer of gesture `id` moved to `at`. A pending gesture becomes active once `at`
    /// is at least the slop from the press.
    #[must_use = "a move reports the data to move with"]
    pub fn update(&mut self, id: DragId, at: Point) -> DragMove<&mut D> {
        if !at.is_finite() || self.id() != Some(id) {
            return DragMove::Ignored;
        }
        let activated = match std::mem::replace(&mut self.state, State::Idle) {
            State::Pending(entry) if entry.origin.distance(at) >= self.slop => {
                self.state = State::Active(entry);
                true
            }
            state => {
                self.state = state;
                false
            }
        };
        match &mut self.state {
            State::Idle => DragMove::Ignored,
            State::Pending(_) => DragMove::Pending,
            State::Active(Entry { origin, data, .. }) => {
                let origin = *origin;
                match activated {
                    true => DragMove::Activated { origin, at, data },
                    false => DragMove::Moved { origin, at, data },
                }
            }
        }
    }

    /// Ends gesture `id` and goes idle. `None` for a token that isn't the open gesture's.
    #[must_use = "a commit or a cancel hands back the values to keep or restore"]
    pub fn end(&mut self, id: DragId, end: DragEnd) -> Option<DragOutcome<D, R>> {
        if self.id() != Some(id) {
            return None;
        }
        let (Entry { data, restore, .. }, was_active) = self.close()?;
        Some(match (end, was_active) {
            (DragEnd::Commit, false) => DragOutcome::ReleasedBeforeSlop { data, restore },
            (DragEnd::Commit, true) => DragOutcome::Committed { data, restore },
            (DragEnd::Cancel, _) => DragOutcome::Cancelled {
                data,
                restore,
                was_active,
            },
        })
    }

    /// Cancels the open gesture, pending or active, without its token, and goes idle.
    #[must_use = "a cancel hands back the values to restore"]
    pub fn cancel_active(&mut self) -> Option<CancelledDrag<D, R>> {
        let (Entry { data, restore, .. }, was_active) = self.close()?;
        Some(CancelledDrag {
            data,
            restore,
            was_active,
        })
    }

    /// Drops the open gesture without a commit or a restore, as when the app replaces the
    /// values under it. Whether a gesture was open.
    pub fn abort(&mut self) -> bool {
        self.close().is_some()
    }

    /// Puts the press of gesture `id` at `by` times its place, for content whose points are
    /// counted from the content's origin and that is now drawn `by` times as large. The slop then
    /// counts points as they are now.
    pub(crate) fn scale_origin(&mut self, id: DragId, by: f64) {
        if let State::Pending(entry) | State::Active(entry) = &mut self.state
            && entry.id == id
        {
            entry.origin = Point::new(entry.origin.x * by, entry.origin.y * by);
        }
    }

    fn entry(&self) -> Option<&Entry<D, R>> {
        match &self.state {
            State::Idle => None,
            State::Pending(entry) | State::Active(entry) => Some(entry),
        }
    }

    fn close(&mut self) -> Option<(Entry<D, R>, bool)> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => None,
            State::Pending(entry) => Some((entry, false)),
            State::Active(entry) => Some((entry, true)),
        }
    }
}
