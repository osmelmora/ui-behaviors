//! One pointer drag at a time, from press to release or cancel. A widget keeps its own data
//! for the drag and the values a cancel puts back. With a slop, a press waits until the
//! pointer travels that far before the drag takes over, so a click stays a click.

use crate::geometry::Point;

/// One pointer gesture, minted by [`DragSession::begin`]. Pass a token only to the session
/// that minted it. Every session counts its tokens from the same start, so a session doesn't
/// recognize a token from another session as foreign. A token moves or ends nothing once its
/// gesture ends.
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
    next_id: u64,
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
            next_id: 0,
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
        self.next_id += 1;
        let id = DragId(self.next_id);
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
