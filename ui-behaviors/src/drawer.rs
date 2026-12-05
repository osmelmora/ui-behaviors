//! A drawer: a dialog that comes in from an edge of the window, rests on snap points, and
//! follows a drag along its axis that moves it between them or dismisses it. Its open phase,
//! focus and dismissal are a dialog's, kept in the window's [`Overlays`](crate::Overlays) under
//! [`policy`]. A [`Drawer`] keeps where it rests and the drag in progress, each for one
//! [`Session`](crate::popup::Session) of that popup.
//!
//! Positions are window points ([`Point`]), time is seconds on the host's clock, and an extent
//! is how much of the drawer shows from its edge, in points. The host measures the room along
//! the axis and the drawer's own size ([`Layout`]), and draws the drawer moved toward its edge
//! by its size less [`Drawer::extent`] ([`PhysicalSide::shift`]).
//!
//! This ports vercel's drawer and its sheet (`vercel-labs/ui` at `35162ea`: `drawer.ts`,
//! `drawer-api.ts`, `sheet-pointer.ts`, `sheet-axis.ts` and the gesture machine they drive).
//! A press waits for 4 points of travel with a mouse and 8 with a touch. A drag across the axis
//! is the page's. Along it the drawer follows the pointer, held back past its largest snap
//! point, and past its smallest one while it can't be dismissed. A release projects the
//! pointer's velocity to pick a snap point, or 0, which dismisses. Below 500 points a second
//! the nearest one wins. A faster release never lands behind its direction, and may pass snap
//! points. A refused dismissal comes back to the smallest snap point. A scroll area under the
//! pointer takes a drag that would scroll it first, and hands it to the drawer once it reaches
//! its start, as vercel's `handoff` follows iOS's `prefersScrollingExpandsWhenScrolledToEdge`
//! and Material's pre- and post-scroll rules. A drawer at its largest snap point pushed
//! further scrolls the area on. The handle steps between snap points without a drag
//! ([`Step`], [`handle_step`]).
//!
//! Where this differs from vercel:
//!
//! - The drawer rests on its target at once. Vercel settles there on a spring, so it also
//!   catches a drawer still moving under a new press, and nudges one that refused Escape.
//!   The motion is the host's to draw.
//! - A release while a scroll area scrolls rests on the largest snap point and leaves the area
//!   where it is. Vercel coasts the area on at the release velocity.
//! - A cancelled drag (Escape, the window losing focus) puts the drawer back where the press
//!   found it ([`Drawer::cancel`]). Vercel releases a cancelled pointer with no velocity.
//! - Snap points are fractions of the room, points, or the drawer's own size. Vercel also reads
//!   `rem`, and strings with units.
//! - The physics are vercel's iOS preset, fixed. Vercel takes overrides.
//! - A push away from the edge on a scroll area always grows the drawer before the area
//!   scrolls. Vercel's `expandOnScroll` can turn that off.
//! - The snap points are fixed for the drawer's life. Vercel moves to its default or first
//!   when new ones leave out where it rests, and follows a resize of its content.
//! - No `modalAbove` (a drawer modal only above a snap point), no `"trap-focus"` modality, no
//!   scroll-snap driver, outlets, dimming or theme color, and no Android back, which steps
//!   down a snap point.
//! - Focus on a control its snap point leaves unshown, however it got there, moves the drawer
//!   to the smallest snap point that shows the control, else to its largest
//!   ([`Drawer::reveal`]). Vercel moves to the largest only as focus enters a text field
//!   (`sheet-presentation.ts`), and otherwise scrolls only a scroll area to show the focused
//!   control.
//! - A snap point set or stepped to while a press waits to drag moves the drawer there, and the
//!   press drags from it. Vercel's settle there drops the press.
//! - A snap point set from code that isn't one of its own changes nothing. Vercel's drawer
//!   keeps the value as its snap point while its sheet stays where it rests.

use crate::geometry::Point;
use crate::popup::{
    DismissPolicy, Escape, FocusOnOpen, FocusReturn, InitialFocus, NonModalTab, OutsidePress,
    Popup, PopupKind, PopupPolicy, Scoped,
};
use crate::{KeyName, KeyPress, LayoutDirection};

/// The edge a drawer comes from. `Start` and `End` follow the layout direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The top edge.
    Top,
    /// The bottom edge, as a sheet.
    Bottom,
    /// The left edge, in either direction.
    Left,
    /// The right edge, in either direction.
    Right,
    /// The left edge left to right, the right edge right to left.
    Start,
    /// The right edge left to right, the left edge right to left.
    End,
}

/// The window edge a drawer is on, with [`Side::Start`] and [`Side::End`] resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalSide {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
    /// The left edge.
    Left,
    /// The right edge.
    Right,
}

impl Side {
    /// The window edge in `dir`. O(1).
    pub fn physical(self, dir: LayoutDirection) -> PhysicalSide {
        let rtl = dir == LayoutDirection::RightToLeft;
        match self {
            Side::Top => PhysicalSide::Top,
            Side::Bottom => PhysicalSide::Bottom,
            Side::Left => PhysicalSide::Left,
            Side::Right => PhysicalSide::Right,
            Side::Start if rtl => PhysicalSide::Right,
            Side::Start => PhysicalSide::Left,
            Side::End if rtl => PhysicalSide::Left,
            Side::End => PhysicalSide::Right,
        }
    }
}

impl PhysicalSide {
    /// Whether the drawer moves up and down: it is on the top or the bottom edge.
    pub fn is_vertical(self) -> bool {
        matches!(self, PhysicalSide::Top | PhysicalSide::Bottom)
    }

    /// The window offset that moves something `distance` points toward this edge. A drawer
    /// draws at its place against the edge, shifted by its size less its extent. O(1).
    pub fn shift(self, distance: f64) -> Point {
        match self {
            PhysicalSide::Top => Point::new(0.0, -distance),
            PhysicalSide::Bottom => Point::new(0.0, distance),
            PhysicalSide::Left => Point::new(-distance, 0.0),
            PhysicalSide::Right => Point::new(distance, 0.0),
        }
    }

    fn axis(self, at: Point) -> Axis {
        let toward = match self {
            PhysicalSide::Bottom | PhysicalSide::Right => 1.0,
            PhysicalSide::Top | PhysicalSide::Left => -1.0,
        };
        match self.is_vertical() {
            true => Axis {
                along: at.y * toward,
                across: at.x,
            },
            false => Axis {
                along: at.x * toward,
                across: at.y,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Axis {
    along: f64,
    across: f64,
}

/// A place a drawer can rest, measured from its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnapPoint {
    /// This fraction of the room along the axis: 0.5 is half the window's height for a bottom
    /// drawer.
    Fraction(f64),
    /// This many points.
    Points(f64),
    /// The drawer's own size.
    Content,
}

impl SnapPoint {
    fn extent(self, layout: &Layout) -> f64 {
        let extent = match self {
            SnapPoint::Fraction(fraction) => fraction * layout.room,
            SnapPoint::Points(points) => points,
            SnapPoint::Content => layout.size,
        };
        extent.min(layout.size)
    }
}

/// What the host laid out along the drawer's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The window edge the drawer is on.
    pub side: PhysicalSide,
    /// The room along the axis: the window's height for a top or a bottom drawer, its width
    /// for one on the side.
    pub room: f64,
    /// The drawer's own size along the axis. No snap point shows more of it.
    pub size: f64,
}

/// Where the drawer's handle moves it ([`Drawer::step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The next larger snap point, from the largest the smallest: a press on the handle.
    Cycle,
    /// The next larger snap point, staying at the largest.
    Expand,
    /// The next smaller snap point, staying at the smallest.
    Collapse,
    /// The smallest snap point.
    First,
    /// The largest snap point.
    Last,
}

/// What moved a drawer to another snap point, for the app's callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SnapReason {
    /// A drag released it there.
    Swipe,
    /// A press on its handle.
    HandlePress,
    /// A key on its handle.
    HandleKey,
    /// The app's own code ([`Drawer::set_snap_point`]).
    Programmatic,
    /// Focus moved to a control it left unshown ([`Drawer::reveal`]).
    Focus,
}

/// What a pointer is, for how far it travels before it drags ([`Drawer::press`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// A mouse: 4 points.
    Mouse,
    /// A finger or a pen: 8 points.
    Touch,
}

/// The scroll area under the pointer, along the drawer's axis, for [`Drawer::drag_to`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollEdges {
    /// It can't scroll further the way a pointer moving toward the drawer's edge scrolls it:
    /// scrolled to its top, for a bottom drawer.
    pub at_start: bool,
    /// It can't scroll further the other way.
    pub at_end: bool,
}

/// What a move did ([`Drawer::drag_to`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    /// How far to scroll the area under the pointer forward, away from the drawer's edge, in
    /// points, or back when negative. 0 unless the drawer is at its largest snap point and the
    /// pointer pushes on.
    pub scroll: f64,
}

/// What a release did ([`Drawer::release`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Release {
    /// No drag was open, or the press never travelled far enough to drag, or a scroll area
    /// took the gesture: the drawer didn't move.
    Still,
    /// It rests on `point`.
    Rest {
        /// The snap point.
        point: SnapPoint,
        /// It is another snap point than the one selected before the release: tell the app
        /// ([`SnapReason::Swipe`]).
        changed: bool,
    },
    /// The release dismisses it: close it for [`CloseReason::Swipe`], which the app allowed
    /// (`dismissible`).
    ///
    /// [`CloseReason::Swipe`]: crate::popup::CloseReason::Swipe
    Dismiss,
    /// The release would dismiss it, and the app refused (`dismissible` false). It rests on
    /// its smallest snap point, `point`. Tell the app as for any refused dismissal.
    Refused {
        /// The smallest snap point.
        point: SnapPoint,
        /// It is another snap point than the one selected before the release.
        changed: bool,
    },
}

/// The policy a drawer's popup opens under. A modal drawer is a dialog
/// ([`PopupKind::Dialog`]): Tab stays inside, an outside press and Escape dismiss it, and focus
/// opens on the host's own order and returns to the trigger. A non-modal one leaves the page
/// usable: focus opens on the drawer itself and moves in and out with the host's Tab, Escape
/// dismisses it only while focus is inside, an outside press leaves it open, and focus returns
/// to the trigger, as vercel's `modal={false}`.
pub fn policy(modal: bool) -> PopupPolicy {
    if modal {
        return PopupPolicy::preset(PopupKind::Dialog);
    }
    PopupPolicy::NonModal {
        dismiss: DismissPolicy {
            escape: Escape::DismissFromInside,
            outside_press: OutsidePress::Ignore,
            focus_out: false,
            window_blur: false,
        },
        tab: NonModalTab::Native,
        focus_on_open: FocusOnOpen::Fixed(InitialFocus::Surface),
        focus_return: FocusReturn::Always,
    }
}

/// The handle's step for `key` on a drawer on `side`: Home the smallest snap point, End the
/// largest, and the arrows along the axis a step out from the edge or back toward it, as
/// vercel's handle. `None` for any other key. Modifiers don't count. O(1).
pub fn handle_step(key: &KeyPress<'_>, side: PhysicalSide) -> Option<Step> {
    use PhysicalSide::{Bottom, Left, Right, Top};
    Some(match (key.key, side) {
        (KeyName::Home, _) => Step::First,
        (KeyName::End, _) => Step::Last,
        (KeyName::Up, Bottom) | (KeyName::Down, Top) => Step::Expand,
        (KeyName::Down, Bottom) | (KeyName::Up, Top) => Step::Collapse,
        (KeyName::Right, Left) | (KeyName::Left, Right) => Step::Expand,
        (KeyName::Left, Left) | (KeyName::Right, Right) => Step::Collapse,
        _ => return None,
    })
}

/// One drawer's resting place and drag. Snap points are few, so every operation that resolves
/// them is O(n log n) in their count and allocates; the rest is O(1).
#[derive(Clone, Debug)]
pub struct Drawer {
    side: Side,
    points: Vec<SnapPoint>,
    default: usize,
    snap: Scoped<Option<usize>>,
    next: Option<usize>,
    gesture: Scoped<Gesture>,
}

impl Drawer {
    /// A drawer on `side` that rests on `points`, in any order, and opens on the first. No
    /// points is one, [`SnapPoint::Content`].
    pub fn new(side: Side, points: Vec<SnapPoint>) -> Self {
        let points = match points.is_empty() {
            true => vec![SnapPoint::Content],
            false => points,
        };
        Drawer {
            side,
            points,
            default: 0,
            snap: Scoped::default(),
            next: None,
            gesture: Scoped::default(),
        }
    }

    /// Opens on `point` instead of the first snap point, when it is one of them.
    pub fn with_default(mut self, point: SnapPoint) -> Self {
        self.default = self.index(point).unwrap_or(self.default);
        self
    }

    /// The edge it comes from.
    pub fn side(&self) -> Side {
        self.side
    }

    /// Its snap points, as given.
    pub fn snap_points(&self) -> &[SnapPoint] {
        &self.points
    }

    /// Call as `popup` opens: it starts on the snap point set while it was closed, else its
    /// default. Calls in the same open change nothing. O(1).
    pub fn open(&mut self, popup: &Popup) {
        let session = popup.session();
        if popup.is_open() && self.snap.get(session).is_none() {
            self.snap = Scoped::new(session, self.next.take());
        }
    }

    /// Where it rests while `popup` is open, and where it opens next while closed. A snap point
    /// set in an open lasts for that open. O(1).
    pub fn snap_point(&self, popup: &Popup) -> SnapPoint {
        self.points[self.snap_index(popup)]
    }

    /// Moves it to `point`, as the app's own code does. While it is closed, it opens there
    /// next. A press that hasn't dragged yet drags from there. Returns whether the selected
    /// snap point changed: `false` for a point it doesn't have, the one it rests on or opens on
    /// next, or while a drag moves it. O(n) in the snap points.
    pub fn set_snap_point(&mut self, popup: &Popup, point: SnapPoint) -> bool {
        let Some(index) = self.index(point) else {
            return false;
        };
        if index == self.snap_index(popup) {
            return false;
        }
        if !popup.is_open() {
            self.next = Some(index);
            return true;
        }
        if self.is_dragging(popup) {
            return false;
        }
        self.snap = Scoped::new(popup.session(), Some(index));
        true
    }

    /// Moves it by its handle's `step` while `popup` is open and no drag holds it. Returns the
    /// snap point it moved to, or `None` when it stays.
    pub fn step(&mut self, popup: &Popup, step: Step, layout: &Layout) -> Option<SnapPoint> {
        if !popup.is_open() || self.is_dragging(popup) {
            return None;
        }
        let stops = stops(&self.points, layout);
        let count = stops.len();
        let at = stop_of(&stops, self.snap_index(popup))?;
        let to = match step {
            Step::First => 0,
            Step::Last => count - 1,
            Step::Cycle => (at + 1) % count,
            Step::Expand => (at + 1).min(count - 1),
            Step::Collapse => at.saturating_sub(1),
        };
        if to == at {
            return None;
        }
        let index = stops[to].name;
        self.snap = Scoped::new(popup.session(), Some(index));
        Some(self.points[index])
    }

    /// Moves it so that `reach` points of it show, measured from its inner edge (a bottom
    /// drawer's top): focus moved to a control that far in. It moves to the smallest snap point
    /// that shows that much, else to its largest. Returns the snap point it moved to, or `None`
    /// when it already shows that much, a press or a drag holds it, or `popup` is closed.
    pub fn reveal(&mut self, popup: &Popup, reach: f64, layout: &Layout) -> Option<SnapPoint> {
        let held = matches!(self.phase(popup), Some(phase) if phase != Phase::Idle);
        if !popup.is_open() || held || !reach.is_finite() {
            return None;
        }
        let stops = stops(&self.points, layout);
        let at = stop_of(&stops, self.snap_index(popup))?;
        if reach <= stops[at].extent + HALF_POINT {
            return None;
        }
        let to = stops
            .iter()
            .position(|stop| reach <= stop.extent + HALF_POINT)
            .unwrap_or(stops.len() - 1);
        if to == at {
            return None;
        }
        let index = stops[to].name;
        self.snap = Scoped::new(popup.session(), Some(index));
        Some(self.points[index])
    }

    /// How much of it shows from its edge while `popup` is open: where a drag holds it, else
    /// its snap point's extent. `None` while closed, or when `layout` leaves no snap point
    /// room.
    pub fn extent(&self, popup: &Popup, layout: &Layout) -> Option<f64> {
        if !popup.is_open() {
            return None;
        }
        if let Some(Phase::Dragging(drag)) = self.phase(popup) {
            return Some(drag.extent);
        }
        self.resting(popup, &stops(&self.points, layout))
    }

    /// Whether a drag moves it now, past the press's travel.
    pub fn is_dragging(&self, popup: &Popup) -> bool {
        matches!(self.phase(popup), Some(Phase::Dragging(_)))
    }

    /// A pointer went down on the open drawer at `at`, at `now`. It drags once it travels the
    /// `pointer`'s distance along the axis, from the snap point it rests on then. A press while
    /// a gesture is open, or while `layout` leaves no snap point room, does nothing.
    pub fn press(&mut self, popup: &Popup, at: Point, now: f64, pointer: Pointer, layout: &Layout) {
        let open = popup.is_open() && !matches!(self.phase(popup), Some(p) if p != Phase::Idle);
        let rests = self.resting(popup, &stops(&self.points, layout)).is_some();
        if !(open && rests && at.is_finite()) {
            return;
        }
        let at = layout.side.axis(at);
        let mut samples = Velocity::default();
        samples.add(now, at.along);
        self.gesture = Scoped::new(
            popup.session(),
            Gesture {
                phase: Phase::Pending {
                    origin: at,
                    slop: match pointer {
                        Pointer::Mouse => MOUSE_SLOP,
                        Pointer::Touch => TOUCH_SLOP,
                    },
                },
                samples,
            },
        );
    }

    /// The pointer moved to `at`, at `now`, over `scroll` (`None` off any scroll area).
    /// `dismissible` says whether the app lets a swipe dismiss it now: while it doesn't, the
    /// drawer is held back past its smallest snap point.
    pub fn drag_to(
        &mut self,
        popup: &Popup,
        at: Point,
        now: f64,
        scroll: Option<ScrollEdges>,
        layout: &Layout,
        dismissible: bool,
    ) -> Moved {
        let still = Moved { scroll: 0.0 };
        let stops = stops(&self.points, layout);
        let resting = self.resting(popup, &stops);
        let (Some(gesture), Some(band), Some(resting)) = (
            self.gesture_mut(popup),
            Band::new(&stops, dismissible),
            resting,
        ) else {
            return still;
        };
        if !at.is_finite() {
            return still;
        }
        let at = layout.side.axis(at);
        gesture.samples.add(now, at.along);
        let (phase, moved) = gesture.moved(at, scroll, band, resting);
        gesture.phase = phase;
        moved
    }

    /// The pointer went up at `now`. `dismissible` is as for [`Drawer::drag_to`]. The release's
    /// velocity comes from the press and the moves, so the host gives no move for the release.
    pub fn release(
        &mut self,
        popup: &Popup,
        now: f64,
        layout: &Layout,
        dismissible: bool,
    ) -> Release {
        let stops = stops(&self.points, layout);
        let Some(gesture) = self.gesture_mut(popup).map(std::mem::take) else {
            return Release::Still;
        };
        let (Phase::Dragging(drag), Some(band)) = (gesture.phase, Band::new(&stops, dismissible))
        else {
            return Release::Still;
        };
        if drag.scrolling_content {
            return self.rest(popup, &stops, stops.len() - 1, false);
        }
        let finger = gesture.samples.velocity(now);
        let velocity = -finger * band.shown_per_point(drag.extent);
        let mut candidates = Vec::with_capacity(stops.len() + 1);
        candidates.push(0.0);
        candidates.extend(stops.iter().map(|stop| stop.extent));
        let target = choose_target(drag.extent, velocity, &candidates);
        if dismissible {
            return match target {
                0 => Release::Dismiss,
                target => self.rest(popup, &stops, target - 1, false),
            };
        }
        let would_dismiss = choose_target(drag.finger_extent(), -finger, &candidates) == 0;
        match would_dismiss {
            true => self.rest(popup, &stops, 0, true),
            false => self.rest(popup, &stops, target.saturating_sub(1), false),
        }
    }

    /// The host cancelled the gesture: it rests on its snap point. O(1).
    pub fn cancel(&mut self, popup: &Popup) {
        if let Some(gesture) = self.gesture_mut(popup) {
            *gesture = Gesture::default();
        }
    }

    /// A stop that holds the selected snap point keeps it, as vercel keeps the alias the app
    /// chose.
    fn rest(&mut self, popup: &Popup, stops: &[Stop], to: usize, refused: bool) -> Release {
        let selected = self.snap_index(popup);
        let index = match stops[to].members.contains(&selected) {
            true => selected,
            false => stops[to].name,
        };
        self.snap = Scoped::new(popup.session(), Some(index));
        let (point, changed) = (self.points[index], index != selected);
        match refused {
            true => Release::Refused { point, changed },
            false => Release::Rest { point, changed },
        }
    }

    fn resting(&self, popup: &Popup, stops: &[Stop]) -> Option<f64> {
        stop_of(stops, self.snap_index(popup)).map(|at| stops[at].extent)
    }

    fn index(&self, point: SnapPoint) -> Option<usize> {
        self.points.iter().position(|p| *p == point)
    }

    fn snap_index(&self, popup: &Popup) -> usize {
        let chosen = match popup.is_open() {
            true => self
                .snap
                .get(popup.session())
                .copied()
                .flatten()
                .or(self.next),
            false => self.next,
        };
        chosen.unwrap_or(self.default)
    }

    fn phase(&self, popup: &Popup) -> Option<Phase> {
        self.gesture.get(popup.session()).map(|g| g.phase)
    }

    fn gesture_mut(&mut self, popup: &Popup) -> Option<&mut Gesture> {
        if !popup.is_open() || self.gesture.get(popup.session()).is_none() {
            return None;
        }
        Some(
            self.gesture
                .get_or_insert_with(popup.session(), Gesture::default),
        )
    }
}

/// The numbers a drawer's drag and release follow: vercel's iOS preset (`sheetPhysics.ios` in
/// `physics.ts`), fitted to iOS 26.5 system sheets. The band is UIScrollView's rubber band,
/// `(1 - 1 / (overshoot * c / d + 1)) * d` for `overshoot` points past an edge: UIKit's sheet
/// band stops near 23 points, and vercel fits `d` 24 and `c` 1.9 to its recording. A release
/// projects where it would stop as UIScrollView's `.fast` deceleration does
/// (`chooseSnapTarget` in `projection.ts`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Physics {
    /// The band's coefficient, `c`.
    pub band_coefficient: f64,
    /// The band's dimension in points, `d`: it stretches less than this.
    pub band_points: f64,
    /// The slowest release that flings, in points a millisecond. A slower one settles on the
    /// nearest snap point, or dismisses where 0 is nearer.
    pub fling_points_per_ms: f64,
    /// The share of its speed a fling keeps each millisecond.
    pub deceleration_per_ms: f64,
}

impl Physics {
    /// Vercel's iOS preset, the one every drawer follows.
    pub const IOS: Physics = Physics {
        band_coefficient: 1.9,
        band_points: 24.0,
        fling_points_per_ms: 0.5,
        deceleration_per_ms: 0.99,
    };
}

const PHYSICS: Physics = Physics::IOS;
const MOUSE_SLOP: f64 = 4.0;
const TOUCH_SLOP: f64 = 8.0;
const HALF_POINT: f64 = 0.5;
const SAME_STOP_POINTS: f64 = 1.0;
const EXTENT_STEPS_PER_POINT: f64 = 100.0;

#[derive(Clone, Debug)]
struct Stop {
    extent: f64,
    name: usize,
    members: Vec<usize>,
}

fn stops(points: &[SnapPoint], layout: &Layout) -> Vec<Stop> {
    let mut measured: Vec<(f64, usize)> = points
        .iter()
        .enumerate()
        .map(|(index, point)| (point.extent(layout), index))
        .filter(|(extent, _)| extent.is_finite() && *extent > 0.0)
        .collect();
    measured.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut stops: Vec<Stop> = Vec::with_capacity(measured.len());
    for (extent, index) in measured {
        match stops.last_mut() {
            Some(last) if extent - last.extent < SAME_STOP_POINTS => {
                last.members.push(index);
                last.name = last.name.max(index);
                last.extent = last.extent.max(extent);
            }
            _ => stops.push(Stop {
                extent: (extent * EXTENT_STEPS_PER_POINT).round() / EXTENT_STEPS_PER_POINT,
                name: index,
                members: vec![index],
            }),
        }
    }
    stops
}

fn stop_of(stops: &[Stop], index: usize) -> Option<usize> {
    stops.iter().position(|stop| stop.members.contains(&index))
}

#[derive(Clone, Copy, Debug, Default)]
struct Gesture {
    phase: Phase,
    samples: Velocity,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Pending {
        origin: Axis,
        slop: f64,
    },
    Dragging(Drag),
    Scrolling {
        last_along: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    extent: f64,
    anchor_along: f64,
    anchor_extent: f64,
    last_along: f64,
    scrolling_content: bool,
}

impl Drag {
    fn from(extent: f64, along: f64) -> Self {
        Drag {
            extent,
            anchor_along: along,
            anchor_extent: extent,
            last_along: along,
            scrolling_content: false,
        }
    }

    fn finger_extent(&self) -> f64 {
        self.anchor_extent + (self.anchor_along - self.last_along)
    }
}

impl Gesture {
    fn moved(
        &self,
        at: Axis,
        scroll: Option<ScrollEdges>,
        band: Band,
        resting: f64,
    ) -> (Phase, Moved) {
        let still = Moved { scroll: 0.0 };
        match self.phase {
            Phase::Idle => (Phase::Idle, still),
            Phase::Pending { origin, slop } => (
                self.leave_pending(origin, slop, at, scroll, band, resting),
                still,
            ),
            Phase::Scrolling { last_along } => {
                let toward_edge = at.along > last_along;
                match toward_edge && scroll.is_some_and(|s| s.at_start) {
                    true => (Phase::Dragging(Drag::from(resting, at.along)), still),
                    false => (
                        Phase::Scrolling {
                            last_along: at.along,
                        },
                        still,
                    ),
                }
            }
            Phase::Dragging(drag) => drag_on(drag, at, scroll, band),
        }
    }

    fn leave_pending(
        &self,
        origin: Axis,
        slop: f64,
        at: Axis,
        scroll: Option<ScrollEdges>,
        band: Band,
        resting: f64,
    ) -> Phase {
        let (dx, dy) = (at.across - origin.across, at.along - origin.along);
        if dx.abs().max(dy.abs()) < slop {
            return self.phase;
        }
        if dx.abs() > dy.abs() {
            return Phase::Idle;
        }
        if let Some(scroll) = scroll {
            let at_largest = resting >= band.largest - HALF_POINT;
            if handoff(dy < 0.0, scroll.at_start, at_largest) == Owner::Scroll {
                return Phase::Scrolling {
                    last_along: at.along,
                };
            }
        }
        let drag = Drag {
            last_along: at.along,
            ..Drag::from(resting, slop_crossed_at(origin.along, slop, dy))
        };
        let extent = band.constrain(drag.finger_extent());
        Phase::Dragging(Drag { extent, ..drag })
    }
}

fn slop_crossed_at(origin: f64, slop: f64, travel: f64) -> f64 {
    origin + travel.signum() * slop
}

fn drag_on(drag: Drag, at: Axis, scroll: Option<ScrollEdges>, band: Band) -> (Phase, Moved) {
    let outward = drag.last_along - at.along;
    let (anchor_along, anchor_extent) = match drag.scrolling_content {
        true => (drag.last_along, drag.extent),
        false => (drag.anchor_along, drag.anchor_extent),
    };
    let finger_extent = anchor_extent + (anchor_along - at.along);
    if let Some(scroll) = scroll {
        let scrolls_on = match outward > 0.0 {
            true => !scroll.at_end,
            false => !scroll.at_start,
        };
        if drag.scrolling_content && scrolls_on {
            let drag = Drag {
                last_along: at.along,
                ..drag
            };
            return (Phase::Dragging(drag), Moved { scroll: outward });
        }
        if outward > 0.0
            && finger_extent > band.largest
            && drag.extent <= band.largest
            && !scroll.at_end
        {
            let drag = Drag {
                extent: band.largest,
                anchor_along: at.along,
                anchor_extent: band.largest,
                last_along: at.along,
                scrolling_content: true,
            };
            let scroll = finger_extent - band.largest;
            return (Phase::Dragging(drag), Moved { scroll });
        }
    }
    let drag = Drag {
        extent: band.constrain(finger_extent),
        anchor_along,
        anchor_extent,
        last_along: at.along,
        scrolling_content: false,
    };
    (Phase::Dragging(drag), Moved { scroll: 0.0 })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Drawer,
    Scroll,
}

fn handoff(away_from_edge: bool, scroll_at_start: bool, at_largest: bool) -> Owner {
    match (away_from_edge, scroll_at_start, at_largest) {
        (false, true, _) | (true, _, false) => Owner::Drawer,
        _ => Owner::Scroll,
    }
}

#[derive(Clone, Copy, Debug)]
struct Band {
    smallest: f64,
    largest: f64,
    dismissible: bool,
}

impl Band {
    fn new(stops: &[Stop], dismissible: bool) -> Option<Band> {
        Some(Band {
            smallest: stops.first()?.extent,
            largest: stops.last()?.extent,
            dismissible,
        })
    }

    fn constrain(self, finger: f64) -> f64 {
        if finger > self.largest {
            return self.largest + rubber_band(finger - self.largest);
        }
        if self.dismissible {
            return finger.max(0.0);
        }
        match finger < self.smallest {
            true => self.smallest - rubber_band(self.smallest - finger),
            false => finger,
        }
    }

    fn shown_per_point(self, extent: f64) -> f64 {
        let overshoot = if extent > self.largest {
            extent - self.largest
        } else if !self.dismissible && extent < self.smallest {
            self.smallest - extent
        } else {
            0.0
        };
        match overshoot > 0.0 {
            true => rubber_band_slope(rubber_band_inverse(overshoot)),
            false => 1.0,
        }
    }
}

fn rubber_band(overshoot: f64) -> f64 {
    let (c, d) = (PHYSICS.band_coefficient, PHYSICS.band_points);
    match overshoot > 0.0 {
        true => (1.0 - 1.0 / (overshoot * c / d + 1.0)) * d,
        false => 0.0,
    }
}

fn rubber_band_inverse(shown: f64) -> f64 {
    let (c, d) = (PHYSICS.band_coefficient, PHYSICS.band_points);
    if shown <= 0.0 {
        return 0.0;
    }
    let ratio = (shown / d).min(0.999_999);
    (1.0 / (1.0 - ratio) - 1.0) * d / c
}

fn rubber_band_slope(overshoot: f64) -> f64 {
    let (c, d) = (PHYSICS.band_coefficient, PHYSICS.band_points);
    let base = overshoot * c / d + 1.0;
    c / (base * base)
}

fn choose_target(extent: f64, velocity: f64, candidates: &[f64]) -> usize {
    if velocity.abs() < PHYSICS.fling_points_per_ms {
        return nearest(candidates, extent);
    }
    let rate = PHYSICS.deceleration_per_ms;
    let projected = extent + (velocity * rate) / (1.0 - rate);
    let next = first_beyond(candidates, extent, velocity > 0.0);
    let target = nearest(candidates, projected);
    let behind = match velocity > 0.0 {
        true => candidates[target] <= extent + HALF_POINT,
        false => candidates[target] >= extent - HALF_POINT,
    };
    match (behind, next) {
        (true, Some(next)) => next,
        _ => target,
    }
}

fn nearest(candidates: &[f64], value: f64) -> usize {
    let mut best = 0;
    for (index, candidate) in candidates.iter().enumerate().skip(1) {
        if (candidate - value).abs() < (candidates[best] - value).abs() {
            best = index;
        }
    }
    best
}

fn first_beyond(candidates: &[f64], extent: f64, growing: bool) -> Option<usize> {
    match growing {
        true => candidates.iter().position(|c| *c > extent + HALF_POINT),
        false => candidates.iter().rposition(|c| *c < extent - HALF_POINT),
    }
}

const SAMPLES: usize = 20;
const HORIZON_MS: f64 = 70.0;
const STALE_AFTER_MS: f64 = 40.0;
const MAX_POINTS_PER_MS: f64 = 8.0;
const MICROSECONDS_PER_SECOND: f64 = 1_000_000.0;
const MICROSECONDS_PER_MS: f64 = 1000.0;

/// The pointer's speed from its recent samples, as vercel's tracker (`velocity.ts`): least
/// squares over the samples at most 70 ms older than the newest, of degree 2 with four samples
/// or more, else a line, and 0 once the newest is more than 40 ms old. A time in seconds counts
/// as the `f64` nearest its milliseconds rounded to the microsecond, as an event's `timeStamp`
/// reads, and an age is the `f64` difference of two such times, compared with `>` as vercel
/// compares it. A gap of exactly 40 or 70 ms between whole milliseconds (5070 to 5110) comes out
/// exact and still counts. One between fractional milliseconds can come out a hair longer
/// (24.04 to 64.04 is 40.00000000000001) and doesn't count, in vercel too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Velocity {
    times_ms: [f64; SAMPLES],
    positions: [f64; SAMPLES],
    count: usize,
    newest: usize,
}

impl Velocity {
    fn add(&mut self, seconds: f64, position: f64) {
        let time = to_ms(seconds);
        if self.count > 0 && time <= self.times_ms[self.newest] {
            return;
        }
        self.newest = match self.count {
            0 => 0,
            _ => (self.newest + 1) % SAMPLES,
        };
        self.times_ms[self.newest] = time;
        self.positions[self.newest] = position;
        self.count = (self.count + 1).min(SAMPLES);
    }

    fn velocity(&self, seconds: f64) -> f64 {
        if self.count < 2 {
            return 0.0;
        }
        let newest = self.times_ms[self.newest];
        if to_ms(seconds) - newest > STALE_AFTER_MS {
            return 0.0;
        }
        let mut times_ms = [0.0; SAMPLES];
        let mut positions = [0.0; SAMPLES];
        let mut n = 0;
        for age in (0..self.count).rev() {
            let index = (self.newest + SAMPLES - age) % SAMPLES;
            if newest - self.times_ms[index] > HORIZON_MS {
                continue;
            }
            times_ms[n] = self.times_ms[index];
            positions[n] = self.positions[index];
            n += 1;
        }
        let fitted = slope_at_newest(&times_ms[..n], &positions[..n]);
        fitted.clamp(-MAX_POINTS_PER_MS, MAX_POINTS_PER_MS)
    }
}

fn to_ms(seconds: f64) -> f64 {
    (seconds * MICROSECONDS_PER_SECOND).round() / MICROSECONDS_PER_MS
}

fn slope_at_newest(times_ms: &[f64], positions: &[f64]) -> f64 {
    if times_ms.len() < 2 {
        return 0.0;
    }
    if times_ms.len() < 4 {
        return linear_slope(times_ms, positions);
    }
    let newest = times_ms[times_ms.len() - 1];
    let (mut s0, mut s1, mut s2, mut s3, mut s4) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut x0, mut x1, mut x2) = (0.0, 0.0, 0.0);
    for (time, x) in times_ms.iter().zip(positions) {
        let t = time - newest;
        let t2 = t * t;
        s0 += 1.0;
        s1 += t;
        s2 += t2;
        s3 += t2 * t;
        s4 += t2 * t2;
        x0 += x;
        x1 += x * t;
        x2 += x * t2;
    }
    let determinant =
        s0 * (s2 * s4 - s3 * s3) - s1 * (s1 * s4 - s3 * s2) + s2 * (s1 * s3 - s2 * s2);
    if determinant.abs() < 1e-9 {
        return linear_slope(times_ms, positions);
    }
    let numerator = s0 * (x1 * s4 - s3 * x2) - x0 * (s1 * s4 - s3 * s2) + s2 * (s1 * x2 - x1 * s2);
    numerator / determinant
}

fn linear_slope(times_ms: &[f64], positions: &[f64]) -> f64 {
    let n = times_ms.len() as f64;
    let (mut mean_t, mut mean_x) = (0.0, 0.0);
    for (t, x) in times_ms.iter().zip(positions) {
        mean_t += t / n;
        mean_x += x / n;
    }
    let (mut covariance, mut variance) = (0.0, 0.0);
    for (t, x) in times_ms.iter().zip(positions) {
        let dt = t - mean_t;
        covariance += dt * (x - mean_x);
        variance += dt * dt;
    }
    match variance > 0.0 {
        true => covariance / variance,
        false => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mods;
    use crate::popup::{CloseReason, Input, Opener};

    const FRACTIONS: [SnapPoint; 3] = [
        SnapPoint::Fraction(0.25),
        SnapPoint::Fraction(0.5),
        SnapPoint::Fraction(1.0),
    ];

    fn opened() -> Popup {
        let mut popup = Popup::new(policy(true));
        popup.apply(Input::Open(Opener::Press));
        popup
    }

    fn closed(mut popup: Popup) -> Popup {
        popup.apply(Input::Close(CloseReason::Programmatic));
        popup
    }

    fn on(side: PhysicalSide, room: f64, size: f64) -> Layout {
        Layout { side, room, size }
    }

    struct Swipe {
        from: Point,
        by: Point,
        steps: usize,
        interval: f64,
    }

    fn swipe(d: &mut Drawer, p: &Popup, l: &Layout, s: Swipe, dismissible: bool) -> Release {
        d.press(p, s.from, 0.0, Pointer::Mouse, l);
        for step in 1..=s.steps {
            let t = step as f64 / s.steps as f64;
            let at = Point::new(s.from.x + s.by.x * t, s.from.y + s.by.y * t);
            d.drag_to(p, at, step as f64 * s.interval, None, l, dismissible);
        }
        d.release(p, s.steps as f64 * s.interval, l, dismissible)
    }

    fn down(from: f64, by: f64, steps: usize, interval: f64) -> Swipe {
        Swipe {
            from: Point::new(200.0, from),
            by: Point::new(0.0, by),
            steps,
            interval,
        }
    }

    fn sheet(points: Vec<SnapPoint>) -> (Drawer, Popup) {
        let mut drawer = Drawer::new(Side::Bottom, points);
        let popup = opened();
        drawer.open(&popup);
        (drawer, popup)
    }

    #[test]
    fn start_and_end_follow_the_layout_direction_and_the_rest_stay() {
        use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};
        let cases = [
            (Side::Start, Ltr, PhysicalSide::Left),
            (Side::Start, Rtl, PhysicalSide::Right),
            (Side::End, Ltr, PhysicalSide::Right),
            (Side::End, Rtl, PhysicalSide::Left),
            (Side::Left, Rtl, PhysicalSide::Left),
            (Side::Right, Rtl, PhysicalSide::Right),
            (Side::Top, Rtl, PhysicalSide::Top),
            (Side::Bottom, Rtl, PhysicalSide::Bottom),
        ];
        for (side, dir, edge) in cases {
            assert_eq!(side.physical(dir), edge, "{side:?} in {dir:?}");
        }
    }

    #[test]
    fn it_opens_at_its_first_snap_point_a_fraction_of_the_room() {
        let (drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.25));
        assert_eq!(drawer.extent(&popup, &layout), Some(200.0));
    }

    #[test]
    fn it_rests_at_its_own_size_without_snap_points_and_never_shows_more() {
        let (drawer, popup) = sheet(vec![]);
        assert_eq!(drawer.snap_points(), &[SnapPoint::Content]);
        let layout = on(PhysicalSide::Bottom, 800.0, 300.0);
        assert_eq!(drawer.extent(&popup, &layout), Some(300.0));
        let (drawer, popup) = sheet(vec![SnapPoint::Points(500.0)]);
        assert_eq!(drawer.extent(&popup, &layout), Some(300.0));
    }

    #[test]
    fn a_slow_drag_settles_on_the_nearest_snap_point_and_reports_it() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        let slow = down(760.0, -220.0, 20, 0.03);
        let points_per_ms = slow.by.y.abs() / (slow.steps as f64 * slow.interval * 1000.0);
        assert!(
            points_per_ms < PHYSICS.fling_points_per_ms,
            "{points_per_ms}"
        );
        let released = swipe(&mut drawer, &popup, &layout, slow, true);
        let point = SnapPoint::Fraction(0.5);
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: true
            }
        );
        assert_eq!(drawer.snap_point(&popup), point);
        assert_eq!(drawer.extent(&popup, &layout), Some(500.0));
    }

    #[test]
    fn a_drag_down_past_the_smallest_snap_point_dismisses_it() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(700.0, 320.0, 20, 0.03),
            true,
        );
        assert_eq!(released, Release::Dismiss);
    }

    #[test]
    fn a_short_fast_flick_down_dismisses_it_though_it_moved_less_than_half_its_size() {
        let (mut drawer, popup) = sheet(vec![SnapPoint::Fraction(0.5), SnapPoint::Fraction(1.0)]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(500.0, 80.0, 6, 0.008),
            true,
        );
        assert_eq!(released, Release::Dismiss);
    }

    #[test]
    fn the_same_distance_slowly_settles_back() {
        let (mut drawer, popup) = sheet(vec![SnapPoint::Fraction(0.5), SnapPoint::Fraction(1.0)]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(500.0, 80.0, 20, 0.04),
            true,
        );
        let point = SnapPoint::Fraction(0.5);
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: false
            }
        );
        assert_eq!(drawer.extent(&popup, &layout), Some(500.0));
    }

    #[test]
    fn a_fling_up_from_the_smallest_snap_point_can_pass_the_middle_one() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(750.0, -200.0, 5, 0.008),
            true,
        );
        let point = SnapPoint::Fraction(1.0);
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: true
            }
        );
    }

    #[test]
    fn a_short_drag_back_keeps_it_open_where_it_was() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(700.0, 20.0, 10, 0.03),
            true,
        );
        let point = SnapPoint::Content;
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: false
            }
        );
    }

    #[test]
    fn a_swipe_the_app_refuses_holds_back_and_comes_back_to_the_smallest_snap_point() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        for step in 1..=20 {
            let at = Point::new(200.0, 700.0 + 15.0 * f64::from(step));
            drawer.drag_to(&popup, at, f64::from(step) * 0.03, None, &layout, false);
            let shown = drawer.extent(&popup, &layout).unwrap();
            assert!(
                shown > 400.0 - PHYSICS.band_points && shown < 400.0,
                "{shown}"
            );
        }
        let released = drawer.release(&popup, 0.6, &layout, false);
        let point = SnapPoint::Content;
        assert_eq!(
            released,
            Release::Refused {
                point,
                changed: false
            }
        );
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
    }

    #[test]
    fn a_refused_swipe_from_a_larger_snap_point_comes_back_to_the_smallest() {
        let (mut drawer, popup) = sheet(vec![SnapPoint::Fraction(0.5), SnapPoint::Fraction(1.0)]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        assert!(drawer.set_snap_point(&popup, SnapPoint::Fraction(1.0)));
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(100.0, 900.0, 20, 0.03),
            false,
        );
        let point = SnapPoint::Fraction(0.5);
        assert_eq!(
            released,
            Release::Refused {
                point,
                changed: true
            }
        );
    }

    #[test]
    fn past_the_largest_snap_point_it_stretches_less_than_24_points() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 300.0), 0.5, None, &layout, true);
        let shown = drawer.extent(&popup, &layout).unwrap();
        assert!(shown > 400.0 && shown < 424.0, "{shown}");
        let released = drawer.release(&popup, 1.0, &layout, true);
        let point = SnapPoint::Content;
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: false
            }
        );
    }

    #[test]
    fn a_left_drawer_dragged_toward_the_left_dismisses() {
        let mut drawer = Drawer::new(Side::Left, vec![]);
        let popup = opened();
        let layout = on(PhysicalSide::Left, 800.0, 300.0);
        let left = Swipe {
            from: Point::new(200.0, 300.0),
            by: Point::new(-240.0, 0.0),
            steps: 20,
            interval: 0.03,
        };
        assert_eq!(
            swipe(&mut drawer, &popup, &layout, left, true),
            Release::Dismiss
        );
    }

    #[test]
    fn a_start_drawer_right_to_left_dragged_toward_the_right_dismisses() {
        let mut drawer = Drawer::new(Side::Start, vec![]);
        let popup = opened();
        let side = drawer.side().physical(LayoutDirection::RightToLeft);
        let layout = on(side, 800.0, 300.0);
        let right = Swipe {
            from: Point::new(600.0, 300.0),
            by: Point::new(240.0, 0.0),
            steps: 20,
            interval: 0.03,
        };
        assert_eq!(
            swipe(&mut drawer, &popup, &layout, right, true),
            Release::Dismiss
        );
    }

    #[test]
    fn a_top_drawer_dragged_up_dismisses_and_down_holds_back() {
        let (mut drawer, popup) = (Drawer::new(Side::Top, vec![]), opened());
        let layout = on(PhysicalSide::Top, 1000.0, 300.0);
        drawer.press(
            &popup,
            Point::new(200.0, 200.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 400.0), 0.5, None, &layout, true);
        assert!(drawer.extent(&popup, &layout).unwrap() < 324.0);
        drawer.cancel(&popup);
        let up = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(200.0, -240.0, 20, 0.03),
            true,
        );
        assert_eq!(up, Release::Dismiss);
    }

    #[test]
    fn a_press_that_never_travels_its_slop_moves_nothing() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 703.0), 0.1, None, &layout, true);
        assert!(!drawer.is_dragging(&popup));
        assert_eq!(drawer.release(&popup, 0.2, &layout, true), Release::Still);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.3,
            Pointer::Touch,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 707.0), 0.4, None, &layout, true);
        assert!(!drawer.is_dragging(&popup), "a touch waits for 8 points");
        drawer.drag_to(&popup, Point::new(200.0, 709.0), 0.5, None, &layout, true);
        assert!(drawer.is_dragging(&popup));
    }

    #[test]
    fn it_trails_the_pointer_by_the_slop() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 750.0), 0.1, None, &layout, true);
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0 - 46.0));
    }

    #[test]
    fn a_drag_across_the_axis_is_the_pages() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(240.0, 705.0), 0.1, None, &layout, true);
        drawer.drag_to(&popup, Point::new(240.0, 800.0), 0.2, None, &layout, true);
        assert!(!drawer.is_dragging(&popup));
        assert_eq!(drawer.release(&popup, 0.3, &layout, true), Release::Still);
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
    }

    #[test]
    fn a_cancelled_drag_puts_it_back_where_the_press_found_it() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        drawer.press(
            &popup,
            Point::new(200.0, 750.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 400.0), 0.3, None, &layout, true);
        drawer.cancel(&popup);
        assert_eq!(drawer.extent(&popup, &layout), Some(250.0));
        assert_eq!(drawer.release(&popup, 0.4, &layout, true), Release::Still);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.25));
    }

    #[test]
    fn a_drag_from_an_earlier_open_releases_nothing_in_the_next() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 900.0), 0.1, None, &layout, true);
        let mut again = closed(popup);
        again.apply(Input::Open(Opener::Press));
        drawer.open(&again);
        assert!(!drawer.is_dragging(&again));
        assert_eq!(drawer.release(&again, 0.2, &layout, true), Release::Still);
    }

    #[test]
    fn a_snap_point_set_while_closed_is_where_it_opens_next_and_only_then() {
        let mut drawer = Drawer::new(Side::Bottom, FRACTIONS.into());
        let popup = Popup::new(policy(true));
        assert!(drawer.set_snap_point(&popup, SnapPoint::Fraction(1.0)));
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(1.0));
        let mut popup = popup;
        popup.apply(Input::Open(Opener::Press));
        drawer.open(&popup);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(1.0));
        assert!(drawer.set_snap_point(&popup, SnapPoint::Fraction(0.5)));
        let mut popup = closed(popup);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.25));
        popup.apply(Input::Open(Opener::Press));
        drawer.open(&popup);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.25));
    }

    #[test]
    fn it_opens_at_its_default_and_refuses_a_snap_point_it_lacks() {
        let drawer = Drawer::new(Side::Bottom, FRACTIONS.into());
        let mut drawer = drawer.with_default(SnapPoint::Fraction(0.5));
        let popup = opened();
        drawer.open(&popup);
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.5));
        assert!(!drawer.set_snap_point(&popup, SnapPoint::Points(10.0)));
        assert!(!drawer.set_snap_point(&popup, SnapPoint::Fraction(0.5)));
    }

    #[test]
    fn the_handle_cycles_and_wraps_and_steps_without_wrapping() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        let mut step = |step| drawer.step(&popup, step, &layout);
        assert_eq!(step(Step::Cycle), Some(SnapPoint::Fraction(0.5)));
        assert_eq!(step(Step::Cycle), Some(SnapPoint::Fraction(1.0)));
        assert_eq!(step(Step::Cycle), Some(SnapPoint::Fraction(0.25)));
        assert_eq!(step(Step::Collapse), None);
        assert_eq!(step(Step::Expand), Some(SnapPoint::Fraction(0.5)));
        assert_eq!(step(Step::Last), Some(SnapPoint::Fraction(1.0)));
        assert_eq!(step(Step::Expand), None);
        assert_eq!(step(Step::First), Some(SnapPoint::Fraction(0.25)));
    }

    #[test]
    fn the_handles_arrows_follow_the_axis_and_point_out_from_the_edge() {
        let press = |key| KeyPress {
            key,
            mods: Mods::default(),
            repeat: false,
            now: 0.0,
        };
        let cases = [
            (KeyName::Up, PhysicalSide::Bottom, Some(Step::Expand)),
            (KeyName::Down, PhysicalSide::Bottom, Some(Step::Collapse)),
            (KeyName::Down, PhysicalSide::Top, Some(Step::Expand)),
            (KeyName::Up, PhysicalSide::Top, Some(Step::Collapse)),
            (KeyName::Right, PhysicalSide::Left, Some(Step::Expand)),
            (KeyName::Left, PhysicalSide::Left, Some(Step::Collapse)),
            (KeyName::Left, PhysicalSide::Right, Some(Step::Expand)),
            (KeyName::Right, PhysicalSide::Right, Some(Step::Collapse)),
            (KeyName::Left, PhysicalSide::Bottom, None),
            (KeyName::Home, PhysicalSide::Left, Some(Step::First)),
            (KeyName::End, PhysicalSide::Top, Some(Step::Last)),
            (KeyName::Enter, PhysicalSide::Bottom, None),
        ];
        for (key, side, step) in cases {
            assert_eq!(handle_step(&press(key), side), step, "{key:?} on {side:?}");
        }
    }

    #[test]
    fn snap_points_within_a_point_share_one_place_named_by_the_later() {
        let points = vec![SnapPoint::Content, SnapPoint::Fraction(1.0)];
        let (mut drawer, popup) = sheet(points);
        let layout = on(PhysicalSide::Bottom, 1000.0, 1000.0);
        assert_eq!(drawer.extent(&popup, &layout), Some(1000.0));
        assert_eq!(drawer.step(&popup, Step::Cycle, &layout), None);
        assert_eq!(drawer.step(&popup, Step::First, &layout), None);
        let points = vec![SnapPoint::Content, SnapPoint::Points(200.0)];
        let (mut drawer, popup) = sheet(points);
        let layout = on(PhysicalSide::Bottom, 1000.0, 200.5);
        assert_eq!(drawer.step(&popup, Step::Cycle, &layout), None);
        let layout = on(PhysicalSide::Bottom, 1000.0, 300.0);
        let point = drawer.step(&popup, Step::First, &layout);
        assert_eq!(point, Some(SnapPoint::Points(200.0)));
    }

    #[test]
    fn pulling_toward_the_edge_on_scrolled_content_scrolls_it_then_moves_the_drawer() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        let scrolled = Some(ScrollEdges {
            at_start: false,
            at_end: false,
        });
        let top = Some(ScrollEdges {
            at_start: true,
            at_end: false,
        });
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Touch,
            &layout,
        );
        drawer.drag_to(
            &popup,
            Point::new(200.0, 720.0),
            0.1,
            scrolled,
            &layout,
            true,
        );
        assert!(
            !drawer.is_dragging(&popup),
            "the scroll area takes the pull"
        );
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
        drawer.drag_to(&popup, Point::new(200.0, 760.0), 0.2, top, &layout, true);
        assert!(
            drawer.is_dragging(&popup),
            "at its top the drawer takes over"
        );
        drawer.drag_to(&popup, Point::new(200.0, 800.0), 0.3, top, &layout, true);
        assert_eq!(drawer.extent(&popup, &layout), Some(360.0));
    }

    #[test]
    fn pushing_away_on_content_grows_the_drawer_then_scrolls_the_content_on() {
        let points = vec![SnapPoint::Points(200.0), SnapPoint::Points(400.0)];
        let (mut drawer, popup) = sheet(points);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        let middle = Some(ScrollEdges {
            at_start: true,
            at_end: false,
        });
        drawer.press(
            &popup,
            Point::new(200.0, 900.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        let moved = drawer.drag_to(&popup, Point::new(200.0, 800.0), 0.1, middle, &layout, true);
        assert_eq!(moved.scroll, 0.0);
        assert_eq!(drawer.extent(&popup, &layout), Some(296.0));
        let moved = drawer.drag_to(&popup, Point::new(200.0, 650.0), 0.2, middle, &layout, true);
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
        assert_eq!(moved.scroll, 46.0);
        let moved = drawer.drag_to(&popup, Point::new(200.0, 640.0), 0.3, middle, &layout, true);
        assert_eq!(moved.scroll, 10.0);
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
        let released = drawer.release(&popup, 1.0, &layout, true);
        let point = SnapPoint::Points(400.0);
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: true
            }
        );
    }

    #[test]
    fn a_scroll_area_already_scrolled_takes_a_push_at_the_largest_snap_point() {
        let (mut drawer, popup) = sheet(vec![]);
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        let any = Some(ScrollEdges {
            at_start: false,
            at_end: false,
        });
        drawer.press(
            &popup,
            Point::new(200.0, 800.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        drawer.drag_to(&popup, Point::new(200.0, 700.0), 0.1, any, &layout, true);
        assert!(!drawer.is_dragging(&popup));
        assert_eq!(drawer.release(&popup, 0.2, &layout, true), Release::Still);
    }

    #[test]
    fn the_release_velocity_reads_the_last_70_ms_and_zero_once_stale() {
        let mut samples = Velocity::default();
        for step in 0..30 {
            let t = f64::from(step) * 0.01;
            samples.add(t, 3.0 * f64::from(step));
        }
        assert!((samples.velocity(0.29) - 0.3).abs() < 1e-9);
        assert_eq!(samples.velocity(0.29 + 0.041), 0.0);
        let mut fast = Velocity::default();
        fast.add(0.0, 0.0);
        fast.add(0.001, 100.0);
        assert_eq!(fast.velocity(0.001), 8.0);
    }

    #[test]
    fn a_closed_drawer_takes_no_press_and_shows_nothing() {
        let mut drawer = Drawer::new(Side::Bottom, vec![]);
        let popup = Popup::new(policy(true));
        let layout = on(PhysicalSide::Bottom, 1000.0, 400.0);
        drawer.press(
            &popup,
            Point::new(200.0, 700.0),
            0.0,
            Pointer::Mouse,
            &layout,
        );
        assert_eq!(drawer.extent(&popup, &layout), None);
        assert_eq!(drawer.step(&popup, Step::Cycle, &layout), None);
        assert_eq!(drawer.release(&popup, 0.1, &layout, true), Release::Still);
    }

    #[test]
    fn a_swipe_closes_a_drawer_and_returns_focus_to_its_trigger_unless_refused() {
        let mut popup = opened();
        let refused = popup.apply(Input::Dismiss {
            reason: CloseReason::Swipe,
            dismissible: false,
        });
        assert_eq!(
            refused,
            Some(crate::popup::Change::Refused {
                reason: CloseReason::Swipe
            })
        );
        let change = popup.apply(Input::Dismiss {
            reason: CloseReason::Swipe,
            dismissible: true,
        });
        assert!(matches!(change, Some(crate::popup::Change::Closed { .. })));
        let plan = policy(false).return_plan(Opener::Press, CloseReason::Swipe, false);
        assert_eq!(plan.target, crate::popup::ReturnTarget::Trigger);
        assert!(!plan.visible);
    }

    #[test]
    fn a_snap_point_set_twice_while_closed_changes_it_once() {
        let mut drawer = Drawer::new(Side::Bottom, FRACTIONS.into());
        let popup = Popup::new(policy(true));
        assert!(drawer.set_snap_point(&popup, SnapPoint::Fraction(0.5)));
        assert!(!drawer.set_snap_point(&popup, SnapPoint::Fraction(0.5)));
        assert_eq!(drawer.snap_point(&popup), SnapPoint::Fraction(0.5));
    }

    #[test]
    fn a_press_that_waits_to_drag_drags_from_a_snap_point_set_meanwhile() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        let press = Point::new(200.0, 700.0);
        drawer.press(&popup, press, 0.0, Pointer::Mouse, &layout);
        assert!(drawer.set_snap_point(&popup, SnapPoint::Fraction(1.0)));
        assert_eq!(drawer.extent(&popup, &layout), Some(800.0));
        let toward = Point::new(200.0, 712.0);
        drawer.drag_to(&popup, toward, 0.03, None, &layout, true);
        assert_eq!(drawer.extent(&popup, &layout), Some(792.0));
        let point = SnapPoint::Fraction(1.0);
        assert_eq!(
            drawer.release(&popup, 0.13, &layout, true),
            Release::Rest {
                point,
                changed: false
            }
        );
    }

    #[test]
    fn a_release_counts_a_move_exactly_40_ms_old_and_a_press_exactly_70_ms_before() {
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        let points = vec![SnapPoint::Fraction(0.25), SnapPoint::Content];
        let cases = [(5.05, 5.07, 20.0, 5.11), (5.0, 5.07, 40.0, 5.08)];
        for (pressed, moved, by, released) in cases {
            let (mut drawer, popup) = sheet(points.clone());
            drawer.press(
                &popup,
                Point::new(0.0, 0.0),
                pressed,
                Pointer::Mouse,
                &layout,
            );
            drawer.drag_to(&popup, Point::new(0.0, by), moved, None, &layout, true);
            let release = drawer.release(&popup, released, &layout, true);
            assert_eq!(release, Release::Dismiss, "{pressed} {moved} {released}");
        }
    }

    #[test]
    fn a_release_back_on_its_stop_keeps_the_alias_the_app_chose() {
        let points = vec![
            SnapPoint::Fraction(0.25),
            SnapPoint::Points(200.0),
            SnapPoint::Content,
        ];
        let (mut drawer, popup) = sheet(points);
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        let released = swipe(
            &mut drawer,
            &popup,
            &layout,
            down(700.0, 20.0, 3, 0.03),
            true,
        );
        let point = SnapPoint::Fraction(0.25);
        assert_eq!(
            released,
            Release::Rest {
                point,
                changed: false
            }
        );
        assert_eq!(drawer.snap_point(&popup), point);
    }

    #[test]
    fn a_release_reports_another_snap_point_after_a_resize_reorders_them() {
        let points = vec![SnapPoint::Fraction(0.5), SnapPoint::Points(400.0)];
        let (mut drawer, popup) = sheet(points);
        let before = on(PhysicalSide::Bottom, 600.0, 1000.0);
        let after = on(PhysicalSide::Bottom, 1200.0, 1000.0);
        drawer.press(&popup, Point::new(0.0, 0.0), 0.0, Pointer::Mouse, &before);
        drawer.drag_to(&popup, Point::new(0.0, -29.0), 0.1, None, &before, true);
        let point = SnapPoint::Points(400.0);
        assert_eq!(
            drawer.release(&popup, 0.2, &after, true),
            Release::Rest {
                point,
                changed: true
            }
        );
    }

    #[test]
    fn focus_on_a_control_it_leaves_unshown_moves_it_to_the_smallest_snap_point_showing_it() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        assert_eq!(drawer.reveal(&popup, 150.0, &layout), None);
        let half = SnapPoint::Fraction(0.5);
        assert_eq!(drawer.reveal(&popup, 300.0, &layout), Some(half));
        assert_eq!(drawer.extent(&popup, &layout), Some(400.0));
        assert_eq!(
            drawer.reveal(&popup, 120.0, &layout),
            None,
            "it never shrinks"
        );
        let full = SnapPoint::Fraction(1.0);
        assert_eq!(
            drawer.reveal(&popup, 900.0, &layout),
            Some(full),
            "else the largest"
        );
        assert_eq!(drawer.reveal(&popup, 900.0, &layout), None);
    }

    #[test]
    fn focus_moves_neither_a_pressed_or_dragged_drawer_nor_a_closed_one() {
        let (mut drawer, popup) = sheet(FRACTIONS.into());
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        drawer.press(&popup, Point::new(0.0, 600.0), 0.0, Pointer::Mouse, &layout);
        assert_eq!(drawer.reveal(&popup, 500.0, &layout), None, "a press waits");
        drawer.drag_to(&popup, Point::new(0.0, 560.0), 0.1, None, &layout, true);
        assert_eq!(drawer.reveal(&popup, 500.0, &layout), None);
        drawer.cancel(&popup);
        let popup = closed(popup);
        assert_eq!(drawer.reveal(&popup, 500.0, &layout), None);
    }

    #[test]
    fn a_snap_point_set_while_closed_to_the_one_it_opens_on_next_changes_nothing() {
        let mut drawer = Drawer::new(Side::Bottom, FRACTIONS.into());
        let popup = Popup::new(policy(true));
        assert!(
            !drawer.set_snap_point(&popup, FRACTIONS[0]),
            "the first, unset"
        );
        assert!(drawer.set_snap_point(&popup, FRACTIONS[2]));
        let popup = opened();
        drawer.open(&popup);
        assert_eq!(drawer.snap_point(&popup), FRACTIONS[2]);
        let popup = closed(popup);
        assert!(
            !drawer.set_snap_point(&popup, FRACTIONS[0]),
            "an open spends the set one"
        );
        assert_eq!(drawer.snap_point(&popup), FRACTIONS[0]);
    }

    #[test]
    fn a_release_drops_samples_a_hair_over_40_and_70_ms_apart_as_vercels_tracker_does() {
        let layout = on(PhysicalSide::Bottom, 800.0, 800.0);
        let points = vec![
            SnapPoint::Fraction(0.25),
            SnapPoint::Fraction(0.5),
            SnapPoint::Content,
        ];
        // Vercel's tracker reads 0 for both at `35162ea`: 64.04 - 24.04 and 128.032 - 58.032
        // come out a hair over 40 and 70 in `f64`.
        let cases = [(4.04, 24.04, 20.0, 64.04), (58.032, 128.032, 40.0, 138.032)];
        for (pressed, moved, by, released) in cases {
            let [pressed, moved, released] = [pressed, moved, released].map(|ms| ms / 1000.0);
            let mut samples = Velocity::default();
            samples.add(pressed, 0.0);
            samples.add(moved, by);
            assert_eq!(
                samples.velocity(released),
                0.0,
                "{pressed} {moved} {released}"
            );
            let (mut drawer, popup) = sheet(points.clone());
            let at = Point::new(0.0, 0.0);
            drawer.press(&popup, at, pressed, Pointer::Mouse, &layout);
            drawer.drag_to(&popup, Point::new(0.0, by), moved, None, &layout, true);
            let point = SnapPoint::Fraction(0.25);
            assert_eq!(
                drawer.release(&popup, released, &layout, true),
                Release::Rest {
                    point,
                    changed: false
                },
                "{pressed} {moved} {released}"
            );
        }
    }
}
