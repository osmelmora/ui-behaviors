//! A value in two dimensions picked on a surface, as a color's saturation and brightness, a point
//! on an equalizer, a crop's focal point or an XY pad, as vercel's `createArea`
//! (`packages/core/src/foundation/direct-manipulation/area.ts`). A press jumps the thumb under the
//! pointer and a drag follows it. The keys step each axis.
//!
//! No WAI-ARIA pattern covers two axes, so the thumb is a `slider` for the x axis whose value text
//! names both, as in vercel. The host reads the x axis's bounds from [`Area::x`], the value's x as
//! the slider's number, and words the text from [`Area::percents`]. Vercel's default text is
//! "X 30%, Y 80%", with each axis's label in place of "X" and "Y".
//!
//! Each axis is a [`Grid`] from its `min` by its `step` up to its `max`, with x left to right and
//! y bottom to top, as on a chart. Vercel's default axis runs from 0 to 1 by 0.01
//! ([`Area::default`]). Every change lands on each axis's grid, as vercel's `snapToStep` lands it.
//!
//! - A press on the surface jumps to the point under the pointer, with x from the left edge, or
//!   from the right edge right to left, and y from the bottom edge. The host focuses the thumb.
//!   A drag follows the pointer, and every move is a change of its own.
//! - The arrows step an axis by its step, and Shift with an arrow ten steps. Right to left, Left
//!   and Right swap. Page Up and Page Down step y by a tenth of its range. Home and End take x to
//!   its ends. A key with Alt, ⌘ or Control isn't the area's. A disabled area takes no key.
//! - The app owns the value and takes or refuses each [`Change`]. A change that lands where the
//!   value is gives no change.
//! - A commit is a [`Change`] with the value the app holds and the reason that changed it last,
//!   as vercel's `onCommit`. The end of every press commits, even one that changed nothing, and
//!   so does a key change the app takes. [`Area::set`] commits nothing.
//! - A drag's change counts as the last once the host calls [`Area::took`]. Disabling the area
//!   while the app takes a drag's change, before the host calls it, commits the reason from
//!   before that change, as vercel's does, which records the drag only after the app's `set`
//!   returns.
//!
//! An area is `Send` and `Sync`. Every call is O(1). A snap writes each coordinate's shortest
//! decimal once.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::area::{Area, Reason};
//! use ui_behaviors::number::Grid;
//! use ui_behaviors::{LayoutDirection, Point, Rect};
//!
//! let axis = Grid::new(0.0, 100.0, 1.0).unwrap();
//! let mut area = Area::new(axis.clone(), axis);
//! let mut mix = Point::new(30.0, 70.0);
//! let pad = Rect::new(0.0, 0.0, 200.0, 100.0);
//!
//! let pressed = area
//!     .press(mix, Point::new(150.0, 75.0), pad, LayoutDirection::LeftToRight)
//!     .unwrap();
//! let change = pressed.change.unwrap();
//! assert_eq!((change.value, change.reason), (Point::new(75.0, 25.0), Reason::TrackPress));
//! mix = change.value;
//!
//! let commit = area.end(pressed.drag, mix).unwrap();
//! assert_eq!(commit.reason, Reason::TrackPress);
//! assert_eq!(area.percents(mix), Point::new(75.0, 25.0));
//! ```
//!
//! # Differences from vercel
//!
//! - The app's value comes in with each call, and each call returns the [`Change`] for the app
//!   to take or refuse. Vercel reads the value from state and calls the app's `set`. After the
//!   app takes a drag's change, the host calls [`Area::took`], so the commit names
//!   [`Reason::Drag`] only when a move changed the value, as vercel's names what changed it last.
//! - An axis is a [`Grid`], with finite bounds and a step above 0. Vercel takes any numbers, and
//!   clamps without a grid for a step of 0. A grid counts its steps on exact decimals, where
//!   vercel counts them to 15 significant digits, as [`crate::number`] says.
//! - A value that lands on NaN changes nothing, and a press or a move at a point that isn't finite
//!   starts or moves nothing. Vercel sets NaN, and reads such a point as it is, so on a surface
//!   with no width the point lands at x's start.
//! - The host handles the pointer's events, such as capture, pointer types and buttons, and
//!   passes the surface's rect and the layout direction. Vercel reads the element's rect and
//!   direction at each sample. Every end of a drag commits, the ends the host's toolkit makes,
//!   such as for Escape or a window blur, too. Vercel's drag keeps going through Escape, and
//!   commits a cancelled pointer as a release. Vercel commits nothing for a drag its component's
//!   teardown cuts short. An area has no teardown, since the app keeps its state.
//! - [`Area::set_disabled`] ends a drag and commits it, as vercel's area does when `disabled`
//!   turns true during a drag.
//! - [`Area::adjust`] steps x for assistive technology's Increment and Decrement. Vercel's area
//!   has no handler of its own for them.
//! - `thumbStyle`, which places the thumb with CSS, and the `data-area-thumb` attribute a press
//!   finds the thumb by are left out, since they need a browser. The host places the thumb at
//!   [`Area::fractions`] and focuses it.

use crate::drag::{DragEnd, DragId, DragOutcome, DragSession};
use crate::geometry::{Point, Rect};
use crate::moving::snap_half_up;
use crate::number::Grid;
use crate::{KeyName, KeyPress, LayoutDirection};

/// Why the value changed, with the names a slider reports, as vercel's `AreaReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A press on the surface (vercel's `track-press`).
    TrackPress,
    /// A drag after the press (vercel's `drag`).
    Drag,
    /// A key, or assistive technology's Increment or Decrement (vercel's `step-key`).
    StepKey,
    /// The app, through [`Area::set`] (vercel's `imperative`).
    Imperative,
}

/// A value for the app to take or refuse, and why it changed. A commit is a change too, with the
/// value the app holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// The value, on each axis's grid.
    pub value: Point,
    /// What changed it.
    pub reason: Reason,
}

/// What a key did ([`Area::on_key`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyOutcome {
    /// The key was the area's, so the host stops it there.
    pub handled: bool,
    /// The value the key asks for. Once the app takes it, the host commits the value the app
    /// then holds, with [`Reason::StepKey`].
    pub change: Option<Change>,
}

/// What a press did ([`Area::press`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressed {
    /// The drag the press opens, which follows the pointer until it ends ([`Area::end`]).
    pub drag: DragId,
    /// The value under the pointer, with [`Reason::TrackPress`].
    pub change: Option<Change>,
    /// The commit of a drag the press found still open, as for a release the host missed.
    pub interrupted: Option<Change>,
}

/// A surface's two axes, whether it is disabled, and its open drag. The app holds the value and
/// passes it in with each call.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    x: Grid,
    y: Grid,
    disabled: bool,
    drags: DragSession<Reason, ()>,
}

impl Default for Area {
    /// Both axes from 0 to 1 by 0.01, as vercel's default axis.
    fn default() -> Self {
        let axis = Grid::new(0.0, 1.0, 0.01).expect("0 to 1 by 0.01 is a grid");
        Area::new(axis.clone(), axis)
    }
}

impl Area {
    /// The x axis, left to right, and the y axis, bottom to top. Enabled, with no drag.
    pub fn new(x: Grid, y: Grid) -> Self {
        Area {
            x,
            y,
            disabled: false,
            drags: DragSession::new(),
        }
    }

    /// The x axis, whose bounds and value the thumb reads as a slider's.
    pub fn x(&self) -> &Grid {
        &self.x
    }

    /// The y axis.
    pub fn y(&self) -> &Grid {
        &self.y
    }

    /// Every call from now on uses these axes. A drag keeps going.
    pub fn set_axes(&mut self, x: Grid, y: Grid) {
        self.x = x;
        self.y = y;
    }

    /// Whether the area takes no press, key or step.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Disables or enables the area. Disabling it ends an open drag, which commits `value`, the
    /// value the app holds, with the reason that changed it last.
    pub fn set_disabled(&mut self, disabled: bool, value: Point) -> Option<Change> {
        self.disabled = disabled;
        if !disabled {
            return None;
        }
        let cancelled = self.drags.cancel_active()?;
        Some(Change {
            value,
            reason: cancelled.data,
        })
    }

    /// The open drag's token.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// The app sets the value to `to`, landed on each axis's grid, with [`Reason::Imperative`].
    /// It works while disabled too, as in vercel. `None` when it lands where `value` is.
    pub fn set(&self, value: Point, to: Point) -> Option<Change> {
        self.change(value, to, Reason::Imperative)
    }

    /// A key pressed on the thumb, with `value` the value the app holds, in a layout running
    /// `dir`. The arrows, Page Up, Page Down, Home and End are the area's even when the value
    /// stays, as at a bound. Any other key, a key with Alt, ⌘ or Control, and every key while
    /// disabled aren't.
    pub fn on_key(&self, value: Point, key: &KeyPress<'_>, dir: LayoutDirection) -> KeyOutcome {
        let mods = key.mods;
        if self.disabled || mods.alt || mods.primary || mods.secondary {
            return KeyOutcome::default();
        }
        let times = if mods.shift { 10.0 } else { 1.0 };
        let towards = |up: bool| if up { 1.0 } else { -1.0 };
        let next = match key.key {
            KeyName::Left | KeyName::Right => {
                let mirrored = dir == LayoutDirection::RightToLeft;
                let sign = towards((key.key == KeyName::Right) != mirrored);
                Point::new(value.x + sign * self.x.step() * times, value.y)
            }
            KeyName::Up | KeyName::Down => {
                let sign = towards(key.key == KeyName::Up);
                Point::new(value.x, value.y + sign * self.y.step() * times)
            }
            KeyName::PageUp | KeyName::PageDown => {
                let sign = towards(key.key == KeyName::PageUp);
                let range = self.y.max() - self.y.min();
                Point::new(value.x, value.y + sign * range / 10.0)
            }
            KeyName::Home => Point::new(self.x.min(), value.y),
            KeyName::End => Point::new(self.x.max(), value.y),
            _ => return KeyOutcome::default(),
        };
        KeyOutcome {
            handled: true,
            change: self.change(value, next, Reason::StepKey),
        }
    }

    /// Assistive technology's Increment, with a positive `steps`, or Decrement, with a negative
    /// one. X moves that many of its steps, the number the thumb reads as its value, with
    /// [`Reason::StepKey`]. Once the app takes it, the host commits as for a key. `None` while
    /// disabled or when x stays.
    pub fn adjust(&self, value: Point, steps: i32) -> Option<Change> {
        if self.disabled {
            return None;
        }
        let next = Point::new(value.x + f64::from(steps) * self.x.step(), value.y);
        self.change(value, next, Reason::StepKey)
    }

    /// A pointer pressed the surface `surface` at `at`, with `value` the value the app holds, in
    /// a layout running `dir`. The press opens a drag and jumps to the value under the pointer.
    /// A press while a drag is open commits that drag first. `None` while disabled or for a point
    /// that isn't finite, and nothing changes.
    pub fn press(
        &mut self,
        value: Point,
        at: Point,
        surface: Rect,
        dir: LayoutDirection,
    ) -> Option<Pressed> {
        if self.disabled {
            return None;
        }
        let began = self.drags.begin(at, Reason::TrackPress, ())?;
        Some(Pressed {
            drag: began.id,
            change: self.change(value, self.under(at, surface, dir), Reason::TrackPress),
            interrupted: (began.interrupted).map(|drag| Change {
                value,
                reason: drag.data,
            }),
        })
    }

    /// The pointer of drag `id` moved to `at` over `surface`, with `value` the value the app
    /// holds. The change is the value under the pointer, with [`Reason::Drag`]. `None` for
    /// another drag, a point that isn't finite, or a value that stays.
    pub fn drag_to(
        &self,
        id: DragId,
        value: Point,
        at: Point,
        surface: Rect,
        dir: LayoutDirection,
    ) -> Option<Change> {
        if self.drags.id() != Some(id) || !at.is_finite() {
            return None;
        }
        self.change(value, self.under(at, surface, dir), Reason::Drag)
    }

    /// The app took the change [`Area::drag_to`] gave for drag `id`, so the drag's commit names
    /// [`Reason::Drag`]. Nothing for another drag.
    pub fn took(&mut self, id: DragId) {
        if self.drags.id() == Some(id)
            && let Some(reason) = self.drags.data_mut()
        {
            *reason = Reason::Drag;
        }
    }

    /// Drag `id` ends, released or cancelled. It commits `value`, the value the app holds, with
    /// the reason that changed it last. `None` for another drag.
    pub fn end(&mut self, id: DragId, value: Point) -> Option<Change> {
        let reason = match self.drags.end(id, DragEnd::Commit)? {
            DragOutcome::ReleasedBeforeSlop { data, .. }
            | DragOutcome::Committed { data, .. }
            | DragOutcome::Cancelled { data, .. } => data,
        };
        Some(Change { value, reason })
    }

    /// Where `value` sits on each axis from 0 at `min` to 1 at `max`, with y from the bottom, as
    /// vercel's `fractions`. A value outside an axis lies outside 0 to 1. An axis whose `min` is
    /// its `max` gives 0.
    pub fn fractions(&self, value: Point) -> Point {
        Point::new(fraction(value.x, &self.x), fraction(value.y, &self.y))
    }

    /// Each of [`Area::fractions`] times 100, rounded half up to a whole number as JavaScript's
    /// `Math.round` rounds it, as vercel's value text reads them.
    pub fn percents(&self, value: Point) -> Point {
        let at = self.fractions(value);
        Point::new(
            snap_half_up(at.x * 100.0, 1.0),
            snap_half_up(at.y * 100.0, 1.0),
        )
    }

    fn under(&self, at: Point, surface: Rect, dir: LayoutDirection) -> Point {
        let mut fx = truthy(surface.w).map_or(0.0, |w| (at.x - surface.x) / w);
        if dir == LayoutDirection::RightToLeft {
            fx = 1.0 - fx;
        }
        let fy = truthy(surface.h).map_or(0.0, |h| 1.0 - (at.y - surface.y) / h);
        let along =
            |f: f64, axis: &Grid| axis.min() + f.clamp(0.0, 1.0) * (axis.max() - axis.min());
        Point::new(along(fx, &self.x), along(fy, &self.y))
    }

    fn change(&self, value: Point, to: Point, reason: Reason) -> Option<Change> {
        let snapped = Point::new(self.x.snap(to.x), self.y.snap(to.y));
        if snapped.x.is_nan() || snapped.y.is_nan() || snapped == value {
            return None;
        }
        Some(Change {
            value: snapped,
            reason,
        })
    }
}

fn fraction(n: f64, axis: &Grid) -> f64 {
    match axis.max() == axis.min() {
        true => 0.0,
        false => (n - axis.min()) / (axis.max() - axis.min()),
    }
}

/// `length` where JavaScript reads it as true, as vercel's `rect.width ? … : 0` reads a side,
/// so 0 and NaN are `None`.
fn truthy(length: f64) -> Option<f64> {
    (length != 0.0 && !length.is_nan()).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mods;

    const LTR: LayoutDirection = LayoutDirection::LeftToRight;
    const RTL: LayoutDirection = LayoutDirection::RightToLeft;

    fn axis(min: f64, max: f64, step: f64) -> Grid {
        Grid::new(min, max, step).unwrap()
    }

    fn tenths() -> Area {
        Area::new(axis(0.0, 1.0, 0.1), axis(0.0, 1.0, 0.1))
    }

    fn percent() -> Area {
        Area::new(axis(0.0, 100.0, 1.0), axis(0.0, 100.0, 1.0))
    }

    fn key(key: KeyName<'static>, mods: Mods) -> KeyPress<'static> {
        KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        }
    }

    fn plain(name: KeyName<'static>) -> KeyPress<'static> {
        key(name, Mods::NONE)
    }

    fn shift(name: KeyName<'static>) -> KeyPress<'static> {
        key(
            name,
            Mods {
                shift: true,
                ..Mods::NONE
            },
        )
    }

    struct TakingApp {
        area: Area,
        value: Point,
        changes: Vec<Reason>,
        commits: Vec<Change>,
    }

    impl TakingApp {
        fn new(area: Area, value: (f64, f64)) -> Self {
            TakingApp {
                area,
                value: Point::new(value.0, value.1),
                changes: Vec::new(),
                commits: Vec::new(),
            }
        }

        fn take(&mut self, change: Option<Change>) -> bool {
            let Some(change) = change else {
                return false;
            };
            self.changes.push(change.reason);
            self.value = change.value;
            true
        }

        fn key(&mut self, press: KeyPress<'static>, dir: LayoutDirection) -> bool {
            let out = self.area.on_key(self.value, &press, dir);
            if self.take(out.change) {
                self.commits.push(Change {
                    value: self.value,
                    reason: Reason::StepKey,
                });
            }
            out.handled
        }

        fn press(&mut self, at: (f64, f64), surface: Rect, dir: LayoutDirection) -> Option<DragId> {
            let pressed = self
                .area
                .press(self.value, Point::new(at.0, at.1), surface, dir)?;
            self.commits.extend(pressed.interrupted);
            self.take(pressed.change);
            Some(pressed.drag)
        }

        fn drag(&mut self, id: DragId, at: (f64, f64), surface: Rect, dir: LayoutDirection) {
            let change = (self.area).drag_to(id, self.value, Point::new(at.0, at.1), surface, dir);
            if self.take(change) {
                self.area.took(id);
            }
        }

        fn end(&mut self, id: DragId) {
            let commit = self.area.end(id, self.value);
            self.commits.extend(commit);
        }

        fn reasons(&self) -> Vec<Reason> {
            self.commits.iter().map(|c| c.reason).collect()
        }
    }

    fn surface(w: f64, h: f64) -> Rect {
        Rect::new(0.0, 0.0, w, h)
    }

    #[test]
    fn arrows_step_each_axis_without_float_noise_shift_ten_steps_clamped() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        app.key(plain(KeyName::Right), LTR);
        app.key(plain(KeyName::Up), LTR);
        app.key(plain(KeyName::Up), LTR);
        assert_eq!(app.value, Point::new(0.6, 0.7));
        app.key(shift(KeyName::Down), LTR);
        assert_eq!(app.value.y, 0.0);
        app.key(plain(KeyName::End), LTR);
        assert_eq!(app.value.x, 1.0);
    }

    #[test]
    fn a_press_jumps_to_the_point_with_y_from_the_bottom_and_the_text_names_both_axes() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        app.press((50.0, 20.0), surface(200.0, 100.0), LTR).unwrap();
        assert_eq!(app.value, Point::new(0.3, 0.8));
        assert_eq!(app.area.percents(app.value), Point::new(30.0, 80.0));
    }

    #[test]
    fn a_press_reports_track_press_a_drag_drag_and_a_key_step_key_like_a_slider() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        let rect = surface(200.0, 100.0);
        let id = app.press((50.0, 20.0), rect, LTR).unwrap();
        app.end(id);
        let id = app.press((50.0, 20.0), rect, LTR).unwrap();
        app.drag(id, (150.0, 80.0), rect, LTR);
        app.end(id);
        app.key(plain(KeyName::Right), LTR);
        let expected = [Reason::TrackPress, Reason::Drag, Reason::StepKey];
        assert_eq!(app.changes, expected);
        assert_eq!(app.reasons(), expected);
    }

    #[test]
    fn a_press_on_the_pad_moves_the_thumb_there_and_arrows_step_it() {
        let mut app = TakingApp::new(percent(), (30.0, 70.0));
        let rect = Rect::new(40.0, 300.0, 200.0, 160.0);
        let id = app.press((40.0 + 150.0, 300.0 + 120.0), rect, LTR).unwrap();
        app.end(id);
        assert_eq!(
            app.commits,
            [Change {
                value: Point::new(75.0, 25.0),
                reason: Reason::TrackPress
            }]
        );
        app.key(plain(KeyName::Up), LTR);
        assert_eq!(
            app.commits[1],
            Change {
                value: Point::new(75.0, 26.0),
                reason: Reason::StepKey
            }
        );
    }

    #[test]
    fn the_saved_color_changes_when_a_drag_ends_and_lock_stops_changes() {
        let mut app = TakingApp::new(percent(), (60.0, 80.0));
        let rect = surface(240.0, 240.0);
        let id = app.press((120.0, 120.0), rect, LTR).unwrap();
        for i in 1..=10 {
            app.drag(id, (120.0 - 6.0 * f64::from(i), 120.0), rect, LTR);
        }
        assert_eq!(app.value, Point::new(25.0, 50.0));
        assert!(app.commits.is_empty(), "nothing commits before the release");
        app.end(id);
        assert_eq!(app.commits[0].value, Point::new(25.0, 50.0));
        app.key(plain(KeyName::Right), LTR);
        assert_eq!(app.commits[1].value, Point::new(26.0, 50.0));
        let reset = app.area.set(app.value, Point::new(60.0, 80.0));
        assert_eq!(reset.map(|c| c.reason), Some(Reason::Imperative));
        app.take(reset);
        let _ = app.area.set_disabled(true, app.value);
        assert_eq!(app.press((60.0, 180.0), rect, LTR), None);
        assert!(!app.key(plain(KeyName::Right), LTR));
        assert_eq!(app.value, Point::new(60.0, 80.0));
        assert_eq!(app.commits.len(), 2);
    }

    #[test]
    fn set_snaps_and_clamps_works_while_disabled_and_lands_nowhere_new_as_none() {
        let mut area = percent();
        let _ = area.set_disabled(true, Point::default());
        let at = Point::new(10.0, 10.0);
        let set = area.set(at, Point::new(140.6, 33.4));
        assert_eq!(set.map(|c| c.value), Some(Point::new(100.0, 33.0)));
        assert_eq!(area.set(at, Point::new(10.2, 9.9)), None);
    }

    #[test]
    fn an_area_disabled_mid_drag_stops_following_the_pointer_and_commits_where_it_was() {
        let mut app = TakingApp::new(Area::default(), (0.0, 0.0));
        let rect = surface(100.0, 100.0);
        let id = app.press((10.0, 10.0), rect, LTR).unwrap();
        app.drag(id, (60.0, 60.0), rect, LTR);
        let commit = app.area.set_disabled(true, app.value);
        assert_eq!(
            commit,
            Some(Change {
                value: Point::new(0.6, 0.4),
                reason: Reason::Drag
            })
        );
        app.drag(id, (90.0, 90.0), rect, LTR);
        app.end(id);
        assert_eq!(app.value.x, 0.6);
        assert!(app.commits.is_empty());
    }

    #[test]
    fn disabling_while_the_app_takes_a_drag_change_commits_the_reason_from_before_it() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        let rect = surface(100.0, 100.0);
        let id = app.press((70.0, 20.0), rect, LTR).unwrap();
        let moved = app
            .area
            .drag_to(id, app.value, Point::new(30.0, 60.0), rect, LTR);
        app.take(moved);
        let commit = app.area.set_disabled(true, app.value);
        app.area.took(id);
        let expected = Change {
            value: Point::new(0.3, 0.4),
            reason: Reason::TrackPress,
        };
        assert_eq!(commit, Some(expected));
        assert_eq!(app.changes, [Reason::TrackPress, Reason::Drag]);
    }

    #[test]
    fn a_release_commits_the_press_that_changed_nothing() {
        let mut app = TakingApp::new(tenths(), (0.3, 0.8));
        let id = app.press((50.0, 20.0), surface(200.0, 100.0), LTR).unwrap();
        assert!(app.changes.is_empty());
        app.end(id);
        assert_eq!(app.reasons(), [Reason::TrackPress]);
    }

    #[test]
    fn a_drag_change_the_app_refuses_leaves_the_commit_naming_the_press() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        let rect = surface(100.0, 100.0);
        let id = app.press((50.0, 50.0), rect, LTR).unwrap();
        let refused = app
            .area
            .drag_to(id, app.value, Point::new(90.0, 10.0), rect, LTR);
        assert_eq!(refused.map(|c| c.reason), Some(Reason::Drag));
        app.end(id);
        assert_eq!(app.reasons(), [Reason::TrackPress]);
    }

    #[test]
    fn right_to_left_mirrors_left_and_right_and_a_press_counts_x_from_the_right() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        app.key(plain(KeyName::Left), RTL);
        assert_eq!(app.value, Point::new(0.6, 0.5));
        app.key(plain(KeyName::Right), RTL);
        app.key(plain(KeyName::Right), RTL);
        assert_eq!(app.value, Point::new(0.4, 0.5));
        app.key(plain(KeyName::Up), RTL);
        assert_eq!(app.value, Point::new(0.4, 0.6));
        app.press((20.0, 50.0), surface(100.0, 100.0), RTL);
        assert_eq!(app.value, Point::new(0.8, 0.5));
    }

    #[test]
    fn page_keys_step_y_by_a_tenth_of_its_range_and_home_and_end_take_x_to_its_ends() {
        let mut app = TakingApp::new(
            Area::new(axis(-50.0, 50.0, 5.0), axis(0.0, 400.0, 1.0)),
            (0.0, 200.0),
        );
        app.key(plain(KeyName::PageUp), LTR);
        assert_eq!(app.value, Point::new(0.0, 240.0));
        app.key(shift(KeyName::PageDown), LTR);
        assert_eq!(app.value, Point::new(0.0, 200.0));
        app.key(plain(KeyName::Home), LTR);
        assert_eq!(app.value, Point::new(-50.0, 200.0));
        app.key(plain(KeyName::End), RTL);
        assert_eq!(app.value, Point::new(50.0, 200.0));
    }

    #[test]
    fn end_goes_to_the_last_value_on_the_grid() {
        let mut app = TakingApp::new(
            Area::new(axis(1.0, 10.0, 2.0), axis(0.0, 1.0, 0.5)),
            (1.0, 0.0),
        );
        app.key(plain(KeyName::End), LTR);
        assert_eq!(app.value.x, 9.0);
    }

    #[test]
    fn keys_with_alt_command_or_control_and_other_keys_are_not_the_areas() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        for mods in [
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
        ] {
            assert!(!app.key(key(KeyName::Right, mods), LTR), "{mods:?}");
        }
        for other in [KeyName::Enter, KeyName::Escape, KeyName::Text("a")] {
            assert!(!app.key(plain(other), LTR));
        }
        assert_eq!(app.value, Point::new(0.5, 0.5));
        assert!(app.changes.is_empty());
    }

    #[test]
    fn a_key_at_a_bound_is_the_areas_and_changes_nothing() {
        let mut app = TakingApp::new(tenths(), (1.0, 0.0));
        assert!(app.key(plain(KeyName::Right), LTR));
        assert!(app.key(plain(KeyName::Down), LTR));
        assert!(app.key(plain(KeyName::End), LTR));
        assert!(app.changes.is_empty() && app.commits.is_empty());
    }

    #[test]
    fn a_disabled_area_takes_no_press_key_or_step_until_enabled() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        assert_eq!(app.area.set_disabled(true, app.value), None);
        assert!(app.area.disabled());
        assert_eq!(app.press((10.0, 10.0), surface(100.0, 100.0), LTR), None);
        assert!(!app.key(plain(KeyName::Up), LTR));
        assert_eq!(app.area.adjust(app.value, 1), None);
        let _ = app.area.set_disabled(false, app.value);
        assert!(
            app.press((10.0, 10.0), surface(100.0, 100.0), LTR)
                .is_some()
        );
        assert_eq!(app.value, Point::new(0.1, 0.9));
    }

    #[test]
    fn adjust_steps_x_as_the_slider_number() {
        let area = tenths();
        let at = Point::new(0.5, 0.5);
        let up = area.adjust(at, 1);
        assert_eq!(
            up,
            Some(Change {
                value: Point::new(0.6, 0.5),
                reason: Reason::StepKey
            })
        );
        assert_eq!(
            area.adjust(at, -1).map(|c| c.value),
            Some(Point::new(0.4, 0.5))
        );
        assert_eq!(area.adjust(Point::new(1.0, 0.5), 1), None);
    }

    #[test]
    fn a_drag_follows_the_pointer_past_each_edge_to_the_bounds() {
        let mut app = TakingApp::new(percent(), (50.0, 50.0));
        let rect = Rect::new(10.0, 10.0, 100.0, 50.0);
        let id = app.press((60.0, 35.0), rect, LTR).unwrap();
        for (at, value) in [
            ((-400.0, 35.0), (0.0, 50.0)),
            ((900.0, 35.0), (100.0, 50.0)),
            ((900.0, -400.0), (100.0, 100.0)),
            ((900.0, 900.0), (100.0, 0.0)),
        ] {
            app.drag(id, at, rect, LTR);
            assert_eq!(app.value, Point::new(value.0, value.1), "{at:?}");
        }
    }

    #[test]
    fn a_surface_with_no_size_puts_x_at_its_start_and_y_at_its_bottom() {
        let area = percent();
        let from = Point::new(50.0, 50.0);
        let flat = Rect::new(0.0, 0.0, 0.0, 0.0);
        let pressed = |dir| {
            let mut area = area.clone();
            area.press(from, Point::new(5.0, 5.0), flat, dir)
                .and_then(|p| p.change)
                .map(|c| c.value)
        };
        assert_eq!(pressed(LTR), Some(Point::new(0.0, 0.0)));
        assert_eq!(pressed(RTL), Some(Point::new(100.0, 0.0)));
    }

    #[test]
    fn a_point_that_is_not_finite_starts_and_moves_nothing() {
        let mut area = percent();
        let rect = surface(100.0, 100.0);
        let value = Point::new(50.0, 50.0);
        assert_eq!(
            area.press(value, Point::new(f64::NAN, 5.0), rect, LTR),
            None
        );
        let id = area
            .press(value, Point::new(50.0, 50.0), rect, LTR)
            .unwrap()
            .drag;
        let moved = area.drag_to(id, value, Point::new(f64::INFINITY, 5.0), rect, LTR);
        assert_eq!(moved, None);
    }

    #[test]
    fn a_surface_whose_size_is_nan_reads_as_no_size_and_a_nan_value_changes_nothing() {
        let mut area = percent();
        let value = Point::new(50.0, 50.0);
        let rect = Rect::new(0.0, 0.0, f64::NAN, f64::NAN);
        let pressed = area.press(value, Point::new(5.0, 5.0), rect, LTR).unwrap();
        assert_eq!(pressed.change.map(|c| c.value), Some(Point::new(0.0, 0.0)));
        assert_eq!(area.set(value, Point::new(f64::NAN, 1.0)), None);
        let key = area.on_key(Point::new(f64::NAN, 50.0), &plain(KeyName::Right), LTR);
        assert_eq!((key.handled, key.change), (true, None));
    }

    #[test]
    fn a_press_while_a_drag_is_open_commits_it_first() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        let rect = surface(100.0, 100.0);
        let first = app.press((50.0, 50.0), rect, LTR).unwrap();
        app.drag(first, (80.0, 50.0), rect, LTR);
        let second = app.press((20.0, 50.0), rect, LTR).unwrap();
        assert_eq!(
            app.commits,
            [Change {
                value: Point::new(0.8, 0.5),
                reason: Reason::Drag
            }]
        );
        app.drag(first, (90.0, 90.0), rect, LTR);
        assert_eq!(app.value, Point::new(0.2, 0.5));
        assert_eq!(app.area.end(first, app.value), None);
        assert_eq!(app.area.drag_id(), Some(second));
    }

    #[test]
    fn fractions_place_the_value_from_min_with_y_from_the_bottom() {
        let area = Area::new(axis(-50.0, 150.0, 1.0), axis(0.0, 0.0, 1.0));
        assert_eq!(area.fractions(Point::new(0.0, 0.0)), Point::new(0.25, 0.0));
        assert_eq!(area.fractions(Point::new(250.0, 9.0)), Point::new(1.5, 0.0));
    }

    #[test]
    fn percents_round_half_up_as_javascripts_math_round() {
        let area = Area::new(axis(0.0, 1000.0, 1.0), axis(-1000.0, 0.0, 1.0));
        assert_eq!(area.percents(Point::new(5.0, -995.0)), Point::new(1.0, 1.0));
        assert_eq!(
            area.percents(Point::new(4.0, -1005.0)),
            Point::new(0.0, 0.0)
        );
        assert_eq!(area.percents(Point::new(-5.0, 0.0)), Point::new(0.0, 100.0));
    }

    #[test]
    fn the_default_axes_run_from_0_to_1_by_a_hundredth() {
        let area = Area::default();
        for axis in [area.x(), area.y()] {
            assert_eq!((axis.min(), axis.max(), axis.step()), (0.0, 1.0, 0.01));
        }
        let mut app = TakingApp::new(area, (0.5, 0.5));
        app.key(shift(KeyName::Right), LTR);
        assert_eq!(app.value, Point::new(0.6, 0.5));
    }

    #[test]
    fn new_axes_keep_a_drag_going() {
        let mut app = TakingApp::new(tenths(), (0.5, 0.5));
        let rect = surface(100.0, 100.0);
        let id = app.press((50.0, 50.0), rect, LTR).unwrap();
        app.area
            .set_axes(axis(0.0, 10.0, 1.0), axis(0.0, 10.0, 1.0));
        app.drag(id, (70.0, 30.0), rect, LTR);
        assert_eq!(app.value, Point::new(7.0, 7.0));
    }

    #[test]
    fn an_area_is_send_and_sync() {
        fn shared<T: Send + Sync>() {}
        shared::<Area>();
        shared::<Change>();
    }
}
