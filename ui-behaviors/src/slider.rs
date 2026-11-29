//! Slider: one or more thumbs on a grid of values, moved by keys, assistive technology and a
//! pointer drag. Thumbs never pass each other, so each keeps its meaning ("minimum price"),
//! its label and its Tab stop.
//!
//! The grid counts its steps on the decimal forms of `min`, `max` and `step` as written, so
//! `0..0.3` by `0.1` has three steps.

use std::num::NonZeroU32;

use crate::{KeyName, KeyPress, KeyRelease, LayoutDirection, Orientation};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Tick(u32);

/// A number of grid steps, such as the minimum gap between neighbouring thumbs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steps(u32);

impl Steps {
    /// `count` grid steps.
    pub const fn new(count: u32) -> Self {
        Steps(count)
    }

    /// How many steps this is.
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// A signed move in grid steps, as assistive technology asks for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepDelta(i64);

impl StepDelta {
    /// `count` steps: toward `max` when positive, toward `min` when negative.
    pub const fn new(count: i64) -> Self {
        StepDelta(count)
    }
}

/// A thumb of one slider, by its place in value order, which never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThumbId(usize);

impl ThumbId {
    /// The thumb's place in value order, 0 for the lowest.
    pub fn index(self) -> usize {
        self.0
    }
}

/// Where a pointer is along the track: 0 at the `min` end, 1 at the `max` end. It may lie
/// outside 0..1, off the track: a thumb grabbed off centre still reaches its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerPosition(f64);

impl PointerPosition {
    /// `None` for a fraction that isn't finite.
    pub fn new(fraction: f64) -> Option<Self> {
        fraction.is_finite().then_some(PointerPosition(fraction))
    }

    /// The fraction along the track toward `max`.
    pub fn get(self) -> f64 {
        self.0
    }
}

/// Which way values grow on screen. A vertical slider grows upward in either layout
/// direction, so it has no direction to carry.
///
/// | Key | `Horizontal(LeftToRight)` | `Horizontal(RightToLeft)` | `Vertical` |
/// |---|---|---|---|
/// | Right | +1 | −1 | +1 |
/// | Left | −1 | +1 | −1 |
/// | Up | +1 | +1 | +1 |
/// | Down | −1 | −1 | −1 |
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// A horizontal track: `max` at the right end left to right, at the left end right to left.
    Horizontal(LayoutDirection),
    /// A vertical track, with `max` at the top.
    Vertical,
}

impl Axis {
    /// The axis of a slider laid out along `orientation` in a window laid out in `dir`. A
    /// vertical one ignores `dir`.
    pub fn new(orientation: Orientation, dir: LayoutDirection) -> Self {
        match orientation {
            Orientation::Horizontal => Axis::Horizontal(dir),
            Orientation::Vertical => Axis::Vertical,
        }
    }

    fn arrow(self, key: KeyName<'_>) -> Option<i64> {
        let reversed = self == Axis::Horizontal(LayoutDirection::RightToLeft);
        match key {
            KeyName::Up => Some(1),
            KeyName::Down => Some(-1),
            KeyName::Right if reversed => Some(-1),
            KeyName::Left if reversed => Some(1),
            KeyName::Right => Some(1),
            KeyName::Left => Some(-1),
            _ => None,
        }
    }

    /// A physical fraction of the track (from its left edge across, or from its top edge
    /// down) as a [`PointerPosition`] toward `max`. `None` if it isn't finite.
    pub fn pointer(self, physical: f64) -> Option<PointerPosition> {
        PointerPosition::new(self.flip(physical))
    }

    /// Where a fraction toward `max` sits physically: from the left edge across, or from the
    /// top edge down. The inverse of [`Axis::pointer`].
    pub fn physical(self, toward_max: f64) -> f64 {
        self.flip(toward_max)
    }

    fn flip(self, fraction: f64) -> f64 {
        match self {
            Axis::Horizontal(LayoutDirection::LeftToRight) => fraction,
            Axis::Horizontal(LayoutDirection::RightToLeft) | Axis::Vertical => 1.0 - fraction,
        }
    }
}

/// A configuration the boundary refused. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// A bound, the step, the span between the bounds or a value isn't finite.
    NonFinite,
    /// `max` is below `min`.
    ReversedRange,
    /// The step isn't above zero.
    NonPositiveStep,
    /// More steps fit than assistive technology's one step request can carry (`i32::MAX`).
    TooManySteps,
    /// The bounds and the step differ too much in scale to count the steps exactly.
    UnresolvableStep,
    /// The step isn't above the gap between neighbouring `f64`s at the grid's largest value,
    /// so two neighbouring values could be the same `f64`.
    StepBelowPrecision,
    /// A slider needs at least one value.
    EmptyValues,
    /// The thumbs can't all keep the minimum gap between `min` and `max`.
    ImpossibleGap,
    /// A replacement must have one value per thumb.
    ThumbCountChanged,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ConfigError::NonFinite => "a bound, the step or a value is not finite",
            ConfigError::ReversedRange => "max is below min",
            ConfigError::NonPositiveStep => "the step must be above zero",
            ConfigError::TooManySteps => "more than i32::MAX steps fit between min and max",
            ConfigError::UnresolvableStep => {
                "the bounds and the step differ too much in scale to count steps exactly"
            }
            ConfigError::StepBelowPrecision => {
                "the step is too fine for f64 to tell neighbouring values apart"
            }
            ConfigError::EmptyValues => "a slider needs at least one value",
            ConfigError::ImpossibleGap => "the thumbs can't keep the minimum gap in the range",
            ConfigError::ThumbCountChanged => "a replacement needs one value per thumb",
        })
    }
}

impl std::error::Error for ConfigError {}

/// `mantissa × 10^exponent`: an `f64`'s shortest decimal form, the digits it was written
/// with, so `0.1` is `1 × 10^-1` rather than the binary fraction nearest it.
#[derive(Clone, Copy, Debug)]
struct Decimal {
    mantissa: i128,
    exponent: i32,
}

impl Decimal {
    fn of(x: f64) -> Self {
        let text = format!("{x:e}");
        let (digits, exponent) = text.split_once('e').expect("`{:e}` writes an exponent");
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let mantissa = format!("{whole}{fraction}")
            .parse()
            .expect("at most 17 decimal digits");
        let exponent: i32 = exponent.parse().expect("a decimal exponent");
        Decimal {
            mantissa,
            exponent: exponent - fraction.len() as i32,
        }
    }

    fn in_units_of(self, power: i32) -> Option<i128> {
        if self.mantissa == 0 {
            return Some(0);
        }
        let shift = u32::try_from(self.exponent - power).ok()?;
        self.mantissa.checked_mul(10i128.checked_pow(shift)?)
    }

    fn floor_in_units_of(self, power: i32) -> i128 {
        if self.exponent >= power {
            let shift = (self.exponent - power) as u32;
            return self.mantissa.saturating_mul(10i128.saturating_pow(shift));
        }
        match 10i128.checked_pow((power - self.exponent) as u32) {
            Some(divisor) => self.mantissa.div_euclid(divisor),
            None => self.mantissa.signum().min(0),
        }
    }
}

/// The values a slider takes: `min + k × step` for whole `k` from 0 to the most steps that
/// fit at or below `max`. `max` is reachable only when the grid lands on it: `1..10` by `2`
/// ends at 9. The track still spans `min` to `max`, as the app asked, so 9 sits at 8/9 of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    min: f64,
    max: f64,
    step: f64,
    base: i128,
    unit: i128,
    /// One decimal finer than the bounds and the step need, so half a step is whole too.
    exponent: i32,
    last: Tick,
    decimals: usize,
}

impl Grid {
    /// The grid from `min` by `step` up to `max`, or the [`ConfigError`] that refuses it.
    pub fn new(min: f64, max: f64, step: f64) -> Result<Self, ConfigError> {
        if !(min.is_finite() && max.is_finite() && step.is_finite() && (max - min).is_finite()) {
            return Err(ConfigError::NonFinite);
        }
        if step <= 0.0 {
            return Err(ConfigError::NonPositiveStep);
        }
        if max < min {
            return Err(ConfigError::ReversedRange);
        }
        let parts = [Decimal::of(min), Decimal::of(max), Decimal::of(step)];
        let exponent = parts
            .iter()
            .filter(|d| d.mantissa != 0)
            .map(|d| d.exponent)
            .min()
            .expect("the step is not zero")
            - 1;
        let (Some(base), Some(top), Some(unit)) = (
            parts[0].in_units_of(exponent),
            parts[1].in_units_of(exponent),
            parts[2].in_units_of(exponent),
        ) else {
            return Err(ConfigError::UnresolvableStep);
        };
        let span = top
            .checked_sub(base)
            .filter(|span| span.checked_add(unit).is_some())
            .ok_or(ConfigError::UnresolvableStep)?;
        let count = span / unit;
        let last = u32::try_from(count)
            .ok()
            .filter(|&n| i32::try_from(n).is_ok())
            .ok_or(ConfigError::TooManySteps)?;
        let places = |d: Decimal| if d.mantissa == 0 { 0 } else { -d.exponent };
        let decimals = places(parts[0]).max(places(parts[2])).max(0) as usize;
        let grid = Grid {
            min,
            max,
            step,
            base,
            unit,
            exponent,
            last: Tick(last),
            decimals,
        };
        // Two values a step apart can round to one `f64` only when the step is at most the
        // spacing there, which is widest at the largest magnitude.
        let top = min.abs().max(grid.end().abs());
        if last > 0 && step <= top.next_up() - top {
            return Err(ConfigError::StepBelowPrecision);
        }
        Ok(grid)
    }

    /// The lowest value, where the grid and the track start.
    pub fn min(&self) -> f64 {
        self.min
    }

    /// The `max` the app gave, which the track's far end stands for.
    pub fn max(&self) -> f64 {
        self.max
    }

    /// The distance between two adjacent values.
    pub fn step(&self) -> f64 {
        self.step
    }

    /// The highest value on the grid, at or below [`Grid::max`].
    pub fn end(&self) -> f64 {
        self.value(self.last)
    }

    /// How many steps the grid has: values run from `min` to `min + steps × step`.
    pub fn steps(&self) -> u32 {
        self.last.0
    }

    /// The decimal places `min` and `step` are written with, which every grid value needs:
    /// one for a step of `0.1`. A view formats values with this many, so the float a value
    /// derives to never shows its noise.
    pub fn decimals(&self) -> usize {
        self.decimals
    }

    fn value(&self, tick: Tick) -> f64 {
        let n = self.base + i128::from(tick.0) * self.unit;
        format!("{n}e{}", self.exponent)
            .parse()
            .expect("a decimal within the finite bounds")
    }

    fn snap(&self, value: f64) -> Tick {
        if value <= self.min {
            return Tick(0);
        }
        if value >= self.max {
            return self.last;
        }
        let v = Decimal::of(value).floor_in_units_of(self.exponent);
        let k = (v - self.base + self.unit / 2).div_euclid(self.unit);
        Tick(k.clamp(0, i128::from(self.last.0)) as u32)
    }

    fn fraction(&self, tick: Tick) -> f64 {
        if self.max > self.min {
            (self.value(tick) - self.min) / (self.max - self.min)
        } else {
            0.0
        }
    }

    fn at_fraction(&self, fraction: f64) -> Tick {
        self.snap(self.min + fraction * (self.max - self.min))
    }
}

/// One pointer gesture, minted by [`Slider::begin_drag`]. A token from a gesture that already
/// ended moves and ends nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragId(u64);

#[derive(Clone, Debug, PartialEq)]
enum Interaction {
    Idle,
    Drag(Gesture),
    Key { thumb: ThumbId, before: Box<[Tick]> },
}

fn is_slider_key(key: KeyName<'_>) -> bool {
    matches!(
        key,
        KeyName::Up
            | KeyName::Down
            | KeyName::Left
            | KeyName::Right
            | KeyName::PageUp
            | KeyName::PageDown
            | KeyName::Home
            | KeyName::End
    )
}

#[derive(Clone, Debug, PartialEq)]
struct Gesture {
    id: DragId,
    target: Target,
    restore_on_cancel: Box<[Tick]>,
    grab_offset: f64,
    pressed_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Thumb(usize),
    Undecided { low: usize, high: usize },
}

impl Target {
    fn thumb(self) -> usize {
        match self {
            Target::Thumb(i) | Target::Undecided { low: i, .. } => i,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    ToLower,
    ToUpper,
    By(i64),
    To(Tick),
}

#[derive(Clone, Copy, Debug)]
enum Pressed {
    OnThumb,
    OnTrack(f64),
}

/// What a press landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The track: the nearest thumb jumps to the point.
    Track,
    /// A thumb: it keeps its offset from the pointer and doesn't jump.
    Thumb(ThumbId),
}

/// How a drag ends ([`Slider::end_drag`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEnd {
    /// Released: the gesture's values stand.
    Commit,
    /// Escape, a window blur or a cancelled touch: the values from before the press return.
    Cancel,
}

/// One transition's values, owned: a callback that changes the slider can't change what it
/// was told.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    thumb: ThumbId,
    values: Box<[f64]>,
}

impl Change {
    /// The thumb that moved.
    pub fn thumb(&self) -> ThumbId {
        self.thumb
    }

    /// The moved thumb's value.
    pub fn value(&self) -> f64 {
        self.values[self.thumb.0]
    }

    /// Every thumb's value, in thumb order.
    pub fn values(&self) -> &[f64] {
        &self.values
    }
}

/// What an input did. Deliver `changed` before `committed`.
#[must_use = "deliver `changed` before `committed`, and return `handled` to the renderer"]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The input was the slider's: consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
    /// The values changed: a live update.
    pub changed: Option<Change>,
    /// An interaction ended with values unlike its start: a released key or key hold,
    /// an assistive-technology step, or a released drag.
    pub committed: Option<Change>,
    /// A press chose this thumb: focus it, without the ring.
    pub focus: Option<ThumbId>,
}

/// What a press did ([`Slider::begin_drag`]): the gesture's token and its outcome.
#[must_use = "keep the drag token and carry out the outcome"]
#[derive(Clone, Debug, PartialEq)]
pub struct BeganDrag {
    /// The gesture's token, `None` when the press was refused.
    pub drag: Option<DragId>,
    /// What the press did, carried out as any [`Outcome`] is.
    pub outcome: Outcome,
}

/// One thumb as a view draws it and assistive technology reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Thumb {
    /// Which thumb it is.
    pub id: ThumbId,
    /// Its value, on the grid.
    pub value: f64,
    /// The lowest and highest values it can move to now: its neighbours kept the gap away,
    /// else the grid's ends. Home and End go there.
    pub min: f64,
    /// The highest value it can move to now: the minimum gap below the next thumb up, else
    /// [`Grid::end`]. End goes there.
    pub max: f64,
    /// Where it sits along the track, 0 at `min` and 1 at the requested `max`.
    pub fraction: f64,
    /// A pointer drags it.
    pub active: bool,
}

/// A slider's values and interaction. The app stores it and reads [`Slider::thumbs`].
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    grid: Grid,
    ticks: Box<[Tick]>,
    gap: Steps,
    large_step: NonZeroU32,
    orientation: Orientation,
    disabled: bool,
    interaction: Interaction,
    gestures: u64,
}

const LARGE_STEP: NonZeroU32 = NonZeroU32::new(10).expect("ten is not zero");

impl Slider {
    /// One thumb per value, each snapped to the grid and clamped, in value order. Horizontal,
    /// no gap, a large step of 10 steps.
    pub fn new(grid: Grid, values: impl IntoIterator<Item = f64>) -> Result<Self, ConfigError> {
        let ticks = normalize(&grid, values, Steps(0))?;
        Ok(Slider {
            grid,
            ticks,
            gap: Steps(0),
            large_step: LARGE_STEP,
            orientation: Orientation::Horizontal,
            disabled: false,
            interaction: Interaction::Idle,
            gestures: 0,
        })
    }

    /// Keeps neighbouring thumbs at least `gap` steps apart, moving thumbs set closer apart.
    /// It ends a drag without restoring or committing, as [`Slider::replace_values`] does.
    pub fn with_min_gap(mut self, gap: Steps) -> Result<Self, ConfigError> {
        self.ticks = spread(
            self.ticks.iter().map(|t| t.0).collect(),
            gap,
            self.grid.last,
        )?;
        self.gap = gap;
        self.interaction = Interaction::Idle;
        Ok(self)
    }

    /// Steps that Shift with an arrow, PageUp and PageDown take.
    pub fn with_large_step(mut self, steps: NonZeroU32) -> Self {
        self.large_step = steps;
        self
    }

    /// Lays the track out along `orientation`. Horizontal by default.
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The grid the values lie on.
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Which way the track lies ([`Slider::with_orientation`]).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Which way values grow on screen in a window laid out in `dir`.
    pub fn axis(&self, dir: LayoutDirection) -> Axis {
        Axis::new(self.orientation, dir)
    }

    /// Whether the slider refuses input ([`Slider::set_disabled`]).
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The fewest steps between adjacent thumbs ([`Slider::with_min_gap`]).
    pub fn min_gap(&self) -> Steps {
        self.gap
    }

    /// The steps Shift with an arrow, PageUp and PageDown take ([`Slider::with_large_step`]).
    pub fn large_step(&self) -> NonZeroU32 {
        self.large_step
    }

    /// A pointer drags a thumb.
    pub fn dragging(&self) -> bool {
        matches!(self.interaction, Interaction::Drag(_))
    }

    /// Every thumb's value, in thumb order.
    pub fn values(&self) -> Vec<f64> {
        self.ticks.iter().map(|&t| self.grid.value(t)).collect()
    }

    /// Every thumb as a view draws it, in thumb order.
    pub fn thumbs(&self) -> Vec<Thumb> {
        (0..self.ticks.len()).map(|i| self.view(i)).collect()
    }

    /// `None` for a thumb this slider doesn't have.
    pub fn thumb(&self, id: ThumbId) -> Option<Thumb> {
        (id.0 < self.ticks.len()).then(|| self.view(id.0))
    }

    /// Every arrow steps by one, Right and Left reversed only on a horizontal slider right to
    /// left; Shift with an arrow, PageUp and PageDown take the large step; Home and End go to
    /// the thumb's own bounds. Alt is a plain step and a key with the primary or secondary
    /// modifier is the app's. A key at a bound is still the slider's, changing nothing.
    ///
    /// Keys change values live and commit once when the key comes up ([`Slider::on_key_up`]) or
    /// when focus leaves the thumb ([`Slider::on_blur`]), so holding a key does not commit on
    /// every auto-repeat.
    ///
    /// A key the slider takes during a drag first cancels the drag, putting the values from
    /// before its press back as a live change. The key then steps from those values, and the
    /// outcome's change carries both.
    pub fn on_key(&mut self, thumb: ThumbId, key: &KeyPress<'_>, dir: LayoutDirection) -> Outcome {
        let Some(i) = self.enabled(thumb) else {
            return Outcome::default();
        };
        if key.mods.primary || key.mods.secondary {
            return Outcome::default();
        }
        let large = i64::from(self.large_step.get());
        let step = match key.key {
            KeyName::Home => Step::ToLower,
            KeyName::End => Step::ToUpper,
            KeyName::PageUp => Step::By(large),
            KeyName::PageDown => Step::By(-large),
            other => match self.axis(dir).arrow(other) {
                Some(sign) if key.mods.shift => Step::By(sign * large),
                Some(sign) => Step::By(sign),
                None => return Outcome::default(),
            },
        };
        let (restored, prev_commit) = match &self.interaction {
            Interaction::Drag(_) => (self.cancel_drag().changed, None),
            Interaction::Key { thumb: held, .. } if *held != thumb => (None, self.commit_key()),
            _ => (None, None),
        };
        let starting_key = matches!(self.interaction, Interaction::Idle);
        let before = starting_key.then(|| self.ticks.clone());
        let moved = self.apply_step(i, step);
        if let Some(before) = before
            && moved.is_some()
        {
            self.interaction = Interaction::Key { thumb, before };
        }
        Outcome {
            handled: true,
            changed: moved.or(restored),
            committed: prev_commit,
            focus: None,
        }
    }

    /// Releases a slider key on `thumb`. If a keyboard gesture on `thumb` changed the values
    /// relative to where it started, commits once and returns to idle; returning to the start
    /// value before releasing commits nothing.
    pub fn on_key_up(&mut self, thumb: ThumbId, release: &KeyRelease<'_>) -> Outcome {
        let Some(_) = self.enabled(thumb) else {
            return Outcome::default();
        };
        if !is_slider_key(release.key) {
            return Outcome::default();
        }
        if matches!(&self.interaction, Interaction::Key { thumb: held, .. } if *held == thumb) {
            return Outcome {
                handled: true,
                changed: None,
                committed: self.commit_key(),
                focus: None,
            };
        }
        if release.mods.primary || release.mods.secondary {
            return Outcome::default();
        }
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    }

    /// Focus left `thumb`. Commits any uncommitted keyboard movement on `thumb` so a missing
    /// key-up (such as Tabbing away or window deactivation) never drops the commit.
    pub fn on_blur(&mut self, thumb: ThumbId) -> Outcome {
        if matches!(&self.interaction, Interaction::Key { thumb: held, .. } if *held == thumb) {
            return Outcome {
                handled: false,
                changed: None,
                committed: self.commit_key(),
                focus: None,
            };
        }
        Outcome::default()
    }

    /// Assistive technology's adjustment by `delta` steps: Increment or Decrement. Clamped to
    /// the thumb's bounds. Refused while disabled; it moves no focus. During a drag it first
    /// cancels the drag, as a key does.
    pub fn adjust(&mut self, thumb: ThumbId, delta: StepDelta) -> Outcome {
        let Some(i) = self.enabled(thumb) else {
            return Outcome::default();
        };
        self.step_assistive(i, Step::By(delta.0))
    }

    /// Assistive technology set `thumb` to `value`. It lands where a pointer at `value` would:
    /// on the grid's nearest step, the greater of two equally near, and within the thumb's
    /// bounds. A value that isn't finite is refused, as it is while disabled. It moves no
    /// focus, and during a drag it first cancels the drag, as a key does.
    pub fn set_to(&mut self, thumb: ThumbId, value: f64) -> Outcome {
        let Some(i) = self.enabled(thumb) else {
            return Outcome::default();
        };
        if !value.is_finite() {
            return Outcome::default();
        }
        self.step_assistive(i, Step::To(self.grid.snap(value)))
    }

    /// A pointer pressed the track or a thumb at `pointer`. The values from before the press
    /// are kept for a cancel, then a track press moves the nearest thumb to the point. The
    /// chosen thumb takes focus. Refused while disabled.
    ///
    /// A press during a drag first cancels the drag, putting the values from before its press
    /// back as a live change. The new gesture starts from those values, and its outcome's
    /// change carries both. A thumb pressed then keeps its offset from where it was before the
    /// cancel, the place the user grabbed it, so it follows the pointer from the first move.
    pub fn begin_drag(&mut self, press: Press, pointer: PointerPosition) -> BeganDrag {
        let refused = BeganDrag {
            drag: None,
            outcome: Outcome::default(),
        };
        if self.disabled {
            return refused;
        }
        if let Press::Thumb(id) = press
            && id.0 >= self.ticks.len()
        {
            return refused;
        }
        let grab_offset = match press {
            Press::Thumb(ThumbId(i)) => pointer.0 - self.grid.fraction(self.ticks[i]),
            Press::Track => 0.0,
        };
        let interrupted = self.interrupt();
        let restore_on_cancel = self.ticks.clone();
        let (target, moved) = match press {
            Press::Thumb(ThumbId(i)) => (self.stack_target(i, Pressed::OnThumb), None),
            Press::Track => {
                let pressed = pointer.0.clamp(0.0, 1.0);
                let i = self.nearest(pressed);
                let target = self.stack_target(i, Pressed::OnTrack(pressed));
                let moved = match target {
                    Target::Thumb(i) => self.move_to(i, self.grid.at_fraction(pressed)),
                    Target::Undecided { .. } => None,
                };
                (target, moved)
            }
        };
        self.gestures += 1;
        let id = DragId(self.gestures);
        self.interaction = Interaction::Drag(Gesture {
            id,
            target,
            restore_on_cancel,
            grab_offset,
            pressed_at: pointer.0,
        });
        BeganDrag {
            drag: Some(id),
            outcome: Outcome {
                handled: true,
                changed: moved.or(interrupted.changed),
                committed: interrupted.committed,
                focus: Some(ThumbId(target.thumb())),
            },
        }
    }

    /// The pointer of gesture `drag` moved to `pointer`. The grabbed thumb follows, snapped
    /// and kept between its neighbours. On a stack, the first move away from the press point
    /// picks and focuses a thumb: the lowest for travel toward `min`, the highest toward
    /// `max`. A move to the press point itself picks nothing.
    pub fn drag_to(&mut self, drag: DragId, pointer: PointerPosition) -> Outcome {
        let (target, grab_offset, pressed_at) = match &self.interaction {
            Interaction::Drag(gesture) if gesture.id == drag => {
                (gesture.target, gesture.grab_offset, gesture.pressed_at)
            }
            _ => return Outcome::default(),
        };
        let at = pointer.0 - grab_offset;
        let mut focus = None;
        let i = match target {
            Target::Thumb(i) => i,
            Target::Undecided { low, high } => {
                let picked = if pointer.0 < pressed_at {
                    low
                } else if pointer.0 > pressed_at {
                    high
                } else {
                    return Outcome {
                        handled: true,
                        ..Outcome::default()
                    };
                };
                if let Interaction::Drag(gesture) = &mut self.interaction {
                    gesture.target = Target::Thumb(picked);
                }
                focus = Some(ThumbId(picked));
                picked
            }
        };
        Outcome {
            handled: true,
            changed: self.move_to(i, self.grid.at_fraction(at)),
            committed: None,
            focus,
        }
    }

    /// Ends gesture `drag`. A release commits when the values differ from before the press; a
    /// cancel restores those values, as a live change, and commits nothing. Ending a gesture
    /// that already ended does nothing.
    pub fn end_drag(&mut self, drag: DragId, end: DragEnd) -> Outcome {
        match &self.interaction {
            Interaction::Drag(gesture) if gesture.id == drag => {}
            _ => return Outcome::default(),
        }
        let Interaction::Drag(gesture) =
            std::mem::replace(&mut self.interaction, Interaction::Idle)
        else {
            unreachable!("matched a drag above");
        };
        let thumb = gesture.target.thumb();
        let mut out = Outcome {
            handled: true,
            ..Outcome::default()
        };
        if self.ticks == gesture.restore_on_cancel {
            return out;
        }
        match end {
            DragEnd::Commit => out.committed = Some(self.change(thumb)),
            DragEnd::Cancel => {
                self.ticks = gesture.restore_on_cancel;
                out.changed = Some(self.change(thumb));
            }
        }
        out
    }

    /// The app replaces every value: snapped, clamped, sorted and spread to the gap, one per
    /// thumb. It ends a drag without restoring or committing, and calls back nothing. An error
    /// changes nothing, the drag included.
    pub fn replace_values(
        &mut self,
        values: impl IntoIterator<Item = f64>,
    ) -> Result<(), ConfigError> {
        let ticks = normalize(&self.grid, values, self.gap)?;
        if ticks.len() != self.ticks.len() {
            return Err(ConfigError::ThumbCountChanged);
        }
        self.ticks = ticks;
        self.interaction = Interaction::Idle;
        Ok(())
    }

    /// Disabling ends an active drag by restoring its values as a live change with no commit,
    /// and commits any pending keyboard gesture. Setting the state it already has does nothing.
    pub fn set_disabled(&mut self, disabled: bool) -> Outcome {
        if disabled == self.disabled {
            return Outcome::default();
        }
        let out = self.interrupt();
        self.disabled = disabled;
        out
    }

    fn cancel_drag(&mut self) -> Outcome {
        match self.interaction {
            Interaction::Drag(Gesture { id, .. }) => self.end_drag(id, DragEnd::Cancel),
            Interaction::Idle | Interaction::Key { .. } => Outcome::default(),
        }
    }

    fn commit_key(&mut self) -> Option<Change> {
        let Interaction::Key { thumb, before } =
            std::mem::replace(&mut self.interaction, Interaction::Idle)
        else {
            return None;
        };
        (self.ticks != before).then(|| self.change(thumb.0))
    }

    fn interrupt(&mut self) -> Outcome {
        match self.interaction {
            Interaction::Drag(Gesture { id, .. }) => self.end_drag(id, DragEnd::Cancel),
            Interaction::Key { .. } => Outcome {
                handled: true,
                changed: None,
                committed: self.commit_key(),
                focus: None,
            },
            Interaction::Idle => Outcome::default(),
        }
    }

    fn enabled(&self, thumb: ThumbId) -> Option<usize> {
        (!self.disabled && thumb.0 < self.ticks.len()).then_some(thumb.0)
    }

    fn view(&self, i: usize) -> Thumb {
        let (lower, upper) = self.bounds(i);
        let active =
            matches!(&self.interaction, Interaction::Drag(g) if g.target == Target::Thumb(i));
        Thumb {
            id: ThumbId(i),
            value: self.grid.value(self.ticks[i]),
            min: self.grid.value(lower),
            max: self.grid.value(upper),
            fraction: self.grid.fraction(self.ticks[i]),
            active,
        }
    }

    fn bounds(&self, i: usize) -> (Tick, Tick) {
        let lower = match i.checked_sub(1) {
            Some(before) => Tick(self.ticks[before].0 + self.gap.0),
            None => Tick(0),
        };
        let upper = match self.ticks.get(i + 1) {
            Some(after) => Tick(after.0 - self.gap.0),
            None => self.grid.last,
        };
        (lower, upper)
    }

    fn stepped(&self, i: usize, steps: i64) -> Tick {
        let (lower, upper) = self.bounds(i);
        let target = i64::from(self.ticks[i].0).saturating_add(steps);
        Tick(target.clamp(i64::from(lower.0), i64::from(upper.0)) as u32)
    }

    fn apply_step(&mut self, i: usize, step: Step) -> Option<Change> {
        let (lower, upper) = self.bounds(i);
        let target = match step {
            Step::ToLower => lower,
            Step::ToUpper => upper,
            Step::By(steps) => self.stepped(i, steps),
            Step::To(tick) => tick,
        };
        self.move_to(i, target)
    }

    fn step_assistive(&mut self, i: usize, step: Step) -> Outcome {
        let (restored, key_before) = match &self.interaction {
            Interaction::Drag(_) => (self.cancel_drag().changed, None),
            Interaction::Key { .. } => {
                let Interaction::Key { thumb, before } =
                    std::mem::replace(&mut self.interaction, Interaction::Idle)
                else {
                    unreachable!("matched a key gesture above");
                };
                (None, Some((thumb, before)))
            }
            Interaction::Idle => (None, None),
        };
        let moved = self.apply_step(i, step);
        let committed = moved.clone().or_else(|| {
            key_before
                .and_then(|(thumb, before)| (self.ticks != before).then(|| self.change(thumb.0)))
        });
        Outcome {
            handled: true,
            committed,
            changed: moved.or(restored),
            focus: None,
        }
    }

    fn move_to(&mut self, i: usize, target: Tick) -> Option<Change> {
        let (lower, upper) = self.bounds(i);
        let next = target.clamp(lower, upper);
        if next == self.ticks[i] {
            return None;
        }
        self.ticks[i] = next;
        Some(self.change(i))
    }

    fn change(&self, i: usize) -> Change {
        Change {
            thumb: ThumbId(i),
            values: self.values().into(),
        }
    }

    fn nearest(&self, fraction: f64) -> usize {
        let distance = |i: usize| (self.grid.fraction(self.ticks[i]) - fraction).abs();
        (1..self.ticks.len()).fold(0, |best, i| {
            if distance(i) < distance(best) {
                i
            } else {
                best
            }
        })
    }

    fn stack_target(&self, i: usize, pressed: Pressed) -> Target {
        let tick = self.ticks[i];
        let low = self.ticks.partition_point(|&t| t < tick);
        let high = self.ticks.partition_point(|&t| t <= tick) - 1;
        if low == high {
            return Target::Thumb(i);
        }
        let stacked = self.grid.fraction(tick);
        match pressed {
            Pressed::OnTrack(p) if p < stacked => Target::Thumb(low),
            Pressed::OnTrack(p) if p > stacked => Target::Thumb(high),
            _ => Target::Undecided { low, high },
        }
    }
}

fn normalize(
    grid: &Grid,
    values: impl IntoIterator<Item = f64>,
    gap: Steps,
) -> Result<Box<[Tick]>, ConfigError> {
    let mut ticks = Vec::new();
    for value in values {
        if !value.is_finite() {
            return Err(ConfigError::NonFinite);
        }
        ticks.push(grid.snap(value).0);
    }
    if ticks.is_empty() {
        return Err(ConfigError::EmptyValues);
    }
    spread(ticks, gap, grid.last)
}

fn spread(mut ticks: Vec<u32>, gap: Steps, last: Tick) -> Result<Box<[Tick]>, ConfigError> {
    let needed = u64::from(gap.0) * (ticks.len() as u64 - 1);
    if needed > u64::from(last.0) {
        return Err(ConfigError::ImpossibleGap);
    }
    ticks.sort_unstable();
    for i in 1..ticks.len() {
        ticks[i] = ticks[i].max(ticks[i - 1] + gap.0);
    }
    let mut ceiling = last.0;
    for tick in ticks.iter_mut().rev() {
        *tick = (*tick).min(ceiling);
        ceiling = tick.saturating_sub(gap.0);
    }
    Ok(ticks.into_iter().map(Tick).collect())
}
