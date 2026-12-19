//! Drawing a connection from one port to another, as vercel's `createConnect`
//! (`packages/core/src/foundation/canvas/connect.ts`): wiring nodes in an editor, relating columns
//! of a schema, matching words to meanings. A pointer drags a loose line out of a port and it
//! snaps to the nearest port that can take it. A press on a port starts a line whose end the
//! arrows choose, and a second press connects.
//!
//! An open [`Draft`] holds the ports that can take its line, filtered once by the app's rule when
//! it starts, with their rects. Every later step picks from that list, so a pointer move measures
//! nothing.
//!
//! The rules follow vercel:
//!
//! - A port never takes a line from itself. A port no other port can take a line from starts
//!   nothing.
//! - A drag's line snaps to the port that can take it whose center is nearest the pointer, within
//!   the radius, the first of two equals. Its loose end is then that port's center. A release
//!   there connects, and a release elsewhere lets go.
//! - A line started by a press points at no port at first. An arrow points it at the nearest port
//!   that can take it in the arrow's direction from the port it points at, or from its source, by
//!   [`nearest_in_direction`]. An arrow with nothing that way leaves it.
//! - Escape lets go of a line started by a press.
//! - [`Outcome::said`] gives what a reader hears: each step of a line started by a press, and a
//!   connection the app took. A drag's targets and a drag let go say nothing.
//!
//! # Differences from vercel
//!
//! - A press starts a line and a second press on a port that can take it connects, for a pointer
//!   that doesn't drag and a reader's press action as for Enter and Space. Vercel leaves the start
//!   to the app's own keys, and connects only on Enter, Space or a drag's release.
//! - A press on a port that can't take the line lets go, and the host starts again from that port.
//! - The host reads the ports' places once, when a line starts. Vercel reads them again at each
//!   arrow. The rule is read once too, where vercel asks it again at each arrow.
//! - A port that leaves while a line is drawn leaves the draft through [`Connect::retain`].
//! - Tab is the host's. Vercel's lets go of a line started by a key.
//!
//! A start costs O(n) in the ports, and so do a pointer move, an arrow, a press and
//! [`Connect::retain`]. [`Connect::role`] costs O(n) for a port that isn't the source or the
//! target.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::connect::{By, Connect, Message, Outcome};
//! use ui_behaviors::{KeyName, KeyPress, Mods, Rect};
//!
//! let port = |x| Rect::new(x, 0.0, 10.0, 10.0);
//! let mut connect = Connect::new();
//! let started = connect.start(("out", port(0.0)), [("in", port(100.0)), ("aux", port(200.0))]);
//! assert_eq!(started, Outcome::Started { from: "out", by: By::Press });
//!
//! let right = KeyPress { key: KeyName::Right, mods: Mods::default(), repeat: false, now: 0.0 };
//! let target = connect.on_key(&right);
//! assert_eq!(target.said(), Some(Message::Target { from: "out", to: "in" }));
//!
//! assert_eq!(connect.press(&"out"), Outcome::Connect { from: "out", to: "in", by: By::Press });
//! assert!(connect.draft().is_none());
//! ```

use crate::spatial::{SpatialStep, nearest_in_direction};
use crate::{KeyName, KeyPress, Point, Rect};

/// What started a line, which decides what a reader hears of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// A pointer drags it. Only the connection it makes is said.
    Drag,
    /// A press on its source started it: Enter, Space, a click, or a reader's press action. The
    /// arrows and a second press choose its end, and every step is said.
    Press,
}

/// A port's part in the line being drawn, for its look.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The line starts here.
    Source,
    /// The line points here.
    Target,
    /// The line can end here.
    Candidate,
}

/// What a reader hears, by step, for the host to word. Vercel's English is "Connecting from
/// Prompt. Arrows choose a port, Enter connects, Escape cancels.", "To Answer.", "Connected Prompt
/// to Answer." and "Canceled.".
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message<K> {
    /// A press started a line from `from`.
    Start {
        /// The source.
        from: K,
    },
    /// The arrows pointed the line at `to`.
    Target {
        /// The source.
        from: K,
        /// The port it points at.
        to: K,
    },
    /// The app took the connection.
    Connect {
        /// The source.
        from: K,
        /// The port it ended on.
        to: K,
    },
    /// A line started by a press ended with no connection.
    Cancel {
        /// The source.
        from: K,
    },
}

/// What a step did, for the host to carry out.
#[must_use = "an outcome says what to announce and whether to connect"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome<K> {
    /// Not the draft's input: nothing changed, and a key goes on to other handlers.
    Ignored,
    /// The draft took the input and stays open with nothing to say: an arrow with no port that
    /// way, a pointer move that snaps to no new port, or a press on the source with no target. A
    /// key stops here.
    Held,
    /// A line starts from `from`.
    Started {
        /// The source.
        from: K,
        /// What started it.
        by: By,
    },
    /// The line points at `to` now.
    Target {
        /// The source.
        from: K,
        /// The port it points at.
        to: K,
        /// What started the line.
        by: By,
    },
    /// The line ends on `to`, and the draft is gone. The host asks the app to connect the two.
    Connect {
        /// The source.
        from: K,
        /// The port it ends on.
        to: K,
        /// What started the line.
        by: By,
    },
    /// The line ends with no connection, and the draft is gone.
    LetGo {
        /// The source.
        from: K,
        /// What started the line.
        by: By,
    },
}

impl<K: Clone> Outcome<K> {
    /// What a reader hears for this outcome, by vercel's rules: every step of a line a press
    /// started, and a connection whatever started it. The host says [`Message::Connect`] only once
    /// the app takes the connection. `None` for a drag's target, a drag let go, and an outcome
    /// with nothing to say.
    pub fn said(&self) -> Option<Message<K>> {
        let (from, press) = match self {
            Outcome::Ignored | Outcome::Held => return None,
            Outcome::Started { from, by }
            | Outcome::Target { from, by, .. }
            | Outcome::Connect { from, by, .. }
            | Outcome::LetGo { from, by } => (from.clone(), *by == By::Press),
        };
        match self {
            Outcome::Started { .. } if press => Some(Message::Start { from }),
            Outcome::Target { to, .. } if press => Some(Message::Target {
                from,
                to: to.clone(),
            }),
            Outcome::Connect { to, .. } => Some(Message::Connect {
                from,
                to: to.clone(),
            }),
            Outcome::LetGo { .. } if press => Some(Message::Cancel { from }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Way {
    Press,
    /// The radius is in the units of the rects, and the pointer is where the drag's pointer is,
    /// snapped or not.
    Drag {
        radius: f64,
        pointer: Point,
    },
}

/// The line being drawn.
#[derive(Clone, Debug)]
pub struct Draft<K> {
    from: K,
    from_rect: Rect,
    /// Never empty, and never holds `from`.
    can_take: Vec<(K, Rect)>,
    /// An index into `can_take`.
    to: Option<usize>,
    at: Point,
    way: Way,
}

impl<K> Draft<K> {
    /// The source.
    pub fn from(&self) -> &K {
        &self.from
    }

    /// The port the line points at, if any.
    pub fn to(&self) -> Option<&K> {
        self.to.map(|i| &self.can_take[i].0)
    }

    /// The line's loose end: the center of the port it points at, else the pointer of a drag, else
    /// the source's center.
    pub fn at(&self) -> Point {
        self.at
    }

    /// The line to draw, from the source's center to [`Draft::at`], in the units of the rects.
    pub fn line(&self) -> (Point, Point) {
        (self.from_rect.center(), self.at)
    }

    /// What started the line.
    pub fn by(&self) -> By {
        match self.way {
            Way::Press => By::Press,
            Way::Drag { .. } => By::Drag,
        }
    }

    fn outcome(&self, f: impl FnOnce(K, By) -> Outcome<K>) -> Outcome<K>
    where
        K: Clone,
    {
        f(self.from.clone(), self.by())
    }
}

/// Lines drawn between ports: the one being drawn, if any. `K` is the ports' key. The app holds
/// the connections it makes, and the host gives each port's rect at each start, all in one space
/// whatever its origin and scale.
#[derive(Clone, Debug)]
pub struct Connect<K> {
    draft: Option<Draft<K>>,
}

impl<K> Default for Connect<K> {
    fn default() -> Self {
        Connect { draft: None }
    }
}

impl<K: Clone + Eq> Connect<K> {
    /// No line.
    pub fn new() -> Self {
        Connect::default()
    }

    /// The line being drawn.
    pub fn draft(&self) -> Option<&Draft<K>> {
        self.draft.as_ref()
    }

    /// A press on `from`, with its rect, starts a line that points at no port, for the arrows and a
    /// second press to end. `can_take` is every port the app's rule lets the line end on, with its
    /// rect. The source and a rect that isn't finite are left out of it. A line that is open goes,
    /// with nothing said for it. [`Outcome::Ignored`], changing nothing, when no port is left or
    /// the source's rect isn't finite.
    pub fn start(
        &mut self,
        from: (K, Rect),
        can_take: impl IntoIterator<Item = (K, Rect)>,
    ) -> Outcome<K> {
        let at = from.1.center();
        self.open(from, can_take, at, Way::Press)
    }

    /// A pointer drags a line out of `from` from `at`, as [`Connect::start`] starts one, and snaps
    /// to a port within `radius` of it, as [`Connect::drag_to`] does. A radius that isn't positive
    /// snaps to nothing. [`Outcome::Ignored`] for an `at` that isn't finite too, and an ignored
    /// start leaves the line that is open as it was.
    pub fn start_drag(
        &mut self,
        from: (K, Rect),
        can_take: impl IntoIterator<Item = (K, Rect)>,
        at: Point,
        radius: f64,
    ) -> Outcome<K> {
        if !at.is_finite() {
            return Outcome::Ignored;
        }
        let way = Way::Drag {
            radius,
            pointer: at,
        };
        let started = self.open(from, can_take, at, way);
        if started != Outcome::Ignored {
            let _ = self.drag_to(at);
        }
        started
    }

    fn open(
        &mut self,
        (from, from_rect): (K, Rect),
        can_take: impl IntoIterator<Item = (K, Rect)>,
        at: Point,
        way: Way,
    ) -> Outcome<K> {
        let can_take: Vec<(K, Rect)> = (can_take.into_iter())
            .filter(|(key, rect)| *key != from && rect.is_finite())
            .collect();
        if can_take.is_empty() || !from_rect.is_finite() {
            return Outcome::Ignored;
        }
        let draft = Draft {
            from,
            from_rect,
            can_take,
            to: None,
            at,
            way,
        };
        let started = draft.outcome(|from, by| Outcome::Started { from, by });
        self.draft = Some(draft);
        started
    }

    /// The pointer of a drag is at `at`. The line snaps to the port that can take it whose center is
    /// nearest `at`, within the drag's radius, the first of two equals, and its loose end goes to
    /// that center, else to `at`. [`Outcome::Target`] when it snaps to a port it didn't point at,
    /// else [`Outcome::Held`]. [`Outcome::Ignored`] when no drag is open. A point that isn't finite
    /// changes nothing.
    pub fn drag_to(&mut self, at: Point) -> Outcome<K> {
        let Some(draft) = self.draft.as_mut() else {
            return Outcome::Ignored;
        };
        let Way::Drag { radius, .. } = draft.way else {
            return Outcome::Ignored;
        };
        if !at.is_finite() {
            return Outcome::Held;
        }
        draft.way = Way::Drag {
            radius,
            pointer: at,
        };
        let nearest = (draft.can_take.iter().enumerate())
            .map(|(i, (_, rect))| (i, rect.center().distance(at)))
            .filter(|&(_, distance)| radius > 0.0 && distance <= radius)
            .reduce(|best, next| if next.1 < best.1 { next } else { best })
            .map(|(i, _)| i);
        let was = std::mem::replace(&mut draft.to, nearest);
        draft.at = nearest.map_or(at, |i| draft.can_take[i].1.center());
        match nearest {
            Some(to) if was != Some(to) => {
                let to = draft.can_take[to].0.clone();
                draft.outcome(|from, by| Outcome::Target { from, to, by })
            }
            _ => Outcome::Held,
        }
    }

    /// A key on a port while a line started by a press is open. An arrow, with Shift or without,
    /// points the line at the nearest port that can take it in the arrow's direction, from the port
    /// it points at, else from the source, by [`nearest_in_direction`], and its loose end goes to
    /// that port's center: [`Outcome::Target`], or [`Outcome::Held`] when no port lies that way.
    /// Escape lets go. [`Outcome::Ignored`] for every other key, an arrow or Escape with Alt or a
    /// primary or secondary modifier, and every key while no such line is open. Enter and Space
    /// are the port's press, [`Connect::press`].
    pub fn on_key(&mut self, press: &KeyPress<'_>) -> Outcome<K> {
        let mods = press.mods;
        let pressing = matches!(
            self.draft,
            Some(Draft {
                way: Way::Press,
                ..
            })
        );
        if !pressing || mods.primary || mods.alt || mods.secondary {
            return Outcome::Ignored;
        }
        if press.key == KeyName::Escape {
            return self.let_go();
        }
        let (Some(SpatialStep::Toward(arrow)), Some(draft)) =
            (SpatialStep::from_key(press), self.draft.as_mut())
        else {
            return Outcome::Ignored;
        };
        let here = draft.to.map_or(draft.from_rect, |i| draft.can_take[i].1);
        let others = (draft.can_take.iter().enumerate())
            .filter(|&(i, _)| draft.to != Some(i))
            .map(|(i, (_, rect))| (i, *rect));
        let Some(to) = nearest_in_direction(here, others, arrow) else {
            return Outcome::Held;
        };
        draft.to = Some(to);
        draft.at = draft.can_take[to].1.center();
        let to = draft.can_take[to].0.clone();
        draft.outcome(|from, by| Outcome::Target { from, to, by })
    }

    /// A press on `port`, by Enter, Space, a click or a reader's press action, while a line started
    /// by a press is open. On a port that can take the line it connects there, and on the source it
    /// connects to the port the line points at, or holds while it points at none. On any other port
    /// it lets go, and the host starts a line from that port. [`Outcome::Ignored`] while no such
    /// line is open, so the host starts one from `port`.
    pub fn press(&mut self, port: &K) -> Outcome<K> {
        let Some(draft) = self.draft.as_ref() else {
            return Outcome::Ignored;
        };
        if !matches!(draft.way, Way::Press) {
            return Outcome::Ignored;
        }
        let to = match draft.from == *port {
            true => draft.to,
            false => draft.can_take.iter().position(|(key, _)| key == port),
        };
        match (to, draft.from == *port) {
            (Some(to), _) => self.connect(to),
            (None, true) => Outcome::Held,
            (None, false) => self.let_go(),
        }
    }

    /// The pointer of a drag comes up: it connects to the port the line points at, else lets go.
    /// [`Outcome::Ignored`] while no drag is open.
    pub fn release(&mut self) -> Outcome<K> {
        let Some(draft) = self.draft.as_ref() else {
            return Outcome::Ignored;
        };
        match (draft.way, draft.to) {
            (Way::Press, _) => Outcome::Ignored,
            (Way::Drag { .. }, Some(to)) => self.connect(to),
            (Way::Drag { .. }, None) => self.let_go(),
        }
    }

    /// Lets go of the line, as Escape, a cancelled drag or focus leaving the ports does.
    /// [`Outcome::Ignored`] while no line is open.
    pub fn let_go(&mut self) -> Outcome<K> {
        match self.draft.take() {
            Some(draft) => draft.outcome(|from, by| Outcome::LetGo { from, by }),
            None => Outcome::Ignored,
        }
    }

    /// Keeps the ports `keep` takes and drops the others from the line being drawn, as when the
    /// app removes ports. A line started by a press that points at a dropped port points at none,
    /// and its loose end goes back to the source's center. A drag's line snaps again from its
    /// pointer, as [`Connect::drag_to`] does, and its loose end goes back to the pointer when no
    /// port is near. Dropping the source or the last port that can take the line lets go.
    /// [`Outcome::Held`] when the line stays open, and [`Outcome::Ignored`] while none is.
    pub fn retain(&mut self, keep: impl Fn(&K) -> bool) -> Outcome<K> {
        let Some(draft) = self.draft.as_mut() else {
            return Outcome::Ignored;
        };
        if !keep(&draft.from) {
            return self.let_go();
        }
        let to = draft.to.map(|i| draft.can_take[i].0.clone());
        draft.can_take.retain(|(key, _)| keep(key));
        if draft.can_take.is_empty() {
            return self.let_go();
        }
        let pointed = to.is_some();
        draft.to = to.and_then(|to| draft.can_take.iter().position(|(key, _)| *key == to));
        if pointed && draft.to.is_none() {
            match draft.way {
                Way::Press => draft.at = draft.from_rect.center(),
                Way::Drag { pointer, .. } => {
                    let _ = self.drag_to(pointer);
                }
            }
        }
        Outcome::Held
    }

    /// `port`'s part in the line being drawn, for its look. `None` while no line is open, and for a
    /// port the line can't end on.
    pub fn role(&self, port: &K) -> Option<Role> {
        let draft = self.draft.as_ref()?;
        if draft.from == *port {
            return Some(Role::Source);
        }
        if draft.to() == Some(port) {
            return Some(Role::Target);
        }
        (draft.can_take.iter().any(|(key, _)| key == port)).then_some(Role::Candidate)
    }

    fn connect(&mut self, to: usize) -> Outcome<K> {
        let Some(mut draft) = self.draft.take() else {
            return Outcome::Ignored;
        };
        let to = draft.can_take.swap_remove(to).0;
        draft.outcome(|from, by| Outcome::Connect { from, to, by })
    }
}
