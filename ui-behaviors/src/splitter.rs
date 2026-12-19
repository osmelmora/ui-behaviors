//! Splitter: panels in a row or a column with a handle between each two. A pointer drag, the
//! keyboard or assistive technology moves a handle to resize the panels on either side. A
//! collapsible panel collapses below its minimum and opens again to the size it had. It follows
//! the WAI-ARIA window splitter pattern, with the layout rules of vercel-labs/ui's resizable.
//!
//! Sizes are percentages of the length the panels share, which is the group's length less its
//! handles. They add up to 100. A host lays the panels out from them without measuring anything.
//! Only a drag needs a length, to turn the pointer's travel into percent ([`Position`]).
//!
//! Handle `i` sits between panels `i` and `i + 1`. Its value is the size of panel `i`, and it
//! moves toward the end when panel `i` grows.
//!
//! # Differences from vercel-labs/ui
//!
//! - Sizes are percentages only. The source also takes pixel and rem sizes and resolves them
//!   against the measured group, so a pixel minimum holds as the group resizes. Here the host
//!   converts its own: a 160 point minimum in a 640 point group is 25.
//! - The app gives every panel's starting size, fitted to the panels' bounds. The source also
//!   takes a `defaultSize` on some panels and shares what is left among the rest. A restore with
//!   no size to go back to opens a panel to its minimum, where the source tries the panel's
//!   `defaultSize` first.
//! - The panels are fixed when the splitter is made. The source carries sizes over when panels
//!   come and go.
//! - Disabled is the whole splitter. The source also disables one handle, which stops a move from
//!   passing through it.
//! - There is no saved layout, controlled layout, change veto or change reason.
//! - A key during a drag first cancels the drag. The source applies the key to the dragged
//!   layout, and the next pointer move replaces it.
//! - Enter while a key is held commits once, with the held key's change. The source commits the
//!   collapse at once and the held key again when it comes up.
//! - A press commits keys held on a handle. A drag or a double-click while a key is held commits
//!   twice, once for the keys at the press and once for the drag at its release or for the
//!   collapse, restore or reset. The source commits the held keys when they come up.
//! - A cancelled drag also puts back the size each panel restores to. The source keeps the size
//!   a panel had in the cancelled drag, so a panel that the drag opened and the cancel shut
//!   restores to where the drag left it.
//! - Fitting opens collapsed panels in order when the open panels can't grow to 100, and
//!   collapses open panels from the end when they can't shrink to 100. It passes over a panel
//!   whose change would overshoot the other way. The source puts the rest on one panel, past
//!   its bounds when no panel fits it: two panels of 20 to 60 that collapse to 0, given
//!   `[0, 0]`, fit to `[0, 100]`. Here the rest goes past a panel's bounds only when those
//!   passes leave the bounds unable to reach 100. A choice of panels that the passes miss can
//!   still exist then, since finding one in every case is a subset-sum search.
//! - Assistive technology can step a handle and set its value ([`Splitter::adjust`],
//!   [`Splitter::set_size`]). The source has only the keys.
//! - Hit areas, cursors and handles of nested groups that cross are the host's.

pub use crate::drag::{DragEnd, DragId};
use crate::drag::{DragMove, DragOutcome, DragSession};
use crate::geometry::Point;
use crate::{KeyName, KeyPress, KeyRelease, LayoutDirection, Orientation, Step};

const WHOLE: f64 = 100.0;
const EPSILON: f64 = 1e-6;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < EPSILON
}

fn same_sizes(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| same(x, y))
}

/// A configuration the boundary refused. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// A bound, a size or a step isn't finite.
    NonFinite,
    /// A splitter needs at least two panels.
    TooFewPanels,
    /// The sizes must be one per panel.
    SizeCount,
    /// A step isn't above zero.
    NonPositiveStep,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ConfigError::NonFinite => "a bound, a size or a step is not finite",
            ConfigError::TooFewPanels => "a splitter needs at least two panels",
            ConfigError::SizeCount => "the sizes must be one per panel",
            ConfigError::NonPositiveStep => "a step must be above zero",
        })
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Copy, Debug)]
enum Snap {
    Pointer,
    Key,
}

impl Snap {
    fn threshold(self) -> f64 {
        match self {
            Snap::Pointer => 0.5,
            Snap::Key => 1.0,
        }
    }
}

/// What a panel allows, in percent of the length the panels share. The default allows 0 to 100
/// and doesn't collapse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    min: f64,
    max: f64,
    collapsed: Option<f64>,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            min: 0.0,
            max: WHOLE,
            collapsed: None,
        }
    }
}

impl Panel {
    /// A panel between `min` and `max` percent. `min` is held to 0 to 100 and `max` to `min` to
    /// 100, so a `max` below `min` is `min`.
    pub fn new(min: f64, max: f64) -> Result<Self, ConfigError> {
        if !(min.is_finite() && max.is_finite()) {
            return Err(ConfigError::NonFinite);
        }
        let min = min.clamp(0.0, WHOLE);
        Ok(Panel {
            min,
            max: max.clamp(min, WHOLE),
            collapsed: None,
        })
    }

    /// The panel collapses below its minimum to `size` percent, held to 0 to the minimum. A
    /// panel that collapses to its minimum never reads as collapsed.
    pub fn collapsible(self, size: f64) -> Result<Self, ConfigError> {
        if !size.is_finite() {
            return Err(ConfigError::NonFinite);
        }
        Ok(Panel {
            collapsed: Some(size.clamp(0.0, self.min)),
            ..self
        })
    }

    /// The smallest it gets while open.
    pub fn min(&self) -> f64 {
        self.min
    }

    /// The largest it gets.
    pub fn max(&self) -> f64 {
        self.max
    }

    /// The size it collapses to, or `None` when it doesn't collapse.
    pub fn collapsed_size(&self) -> Option<f64> {
        self.collapsed
    }

    fn lowest(&self) -> f64 {
        self.collapsed.unwrap_or(self.min)
    }

    fn is_collapsed(&self, size: f64) -> bool {
        self.collapsed
            .is_some_and(|c| size <= c + EPSILON && c < self.min)
    }

    fn allows(&self, size: f64) -> bool {
        (size >= self.min - EPSILON && size <= self.max + EPSILON)
            || self.collapsed.is_some_and(|c| same(size, c))
    }

    fn settle(&self, target: f64, current: f64, snap: Snap) -> f64 {
        if target >= self.min - EPSILON {
            return target.clamp(self.min, self.max);
        }
        let Some(collapsed) = self.collapsed else {
            return self.min;
        };
        let span = self.min - collapsed;
        let threshold = snap.threshold();
        let opens = if current <= collapsed + EPSILON {
            target > collapsed + span * (1.0 - threshold) + EPSILON
        } else {
            target >= collapsed + span * threshold - EPSILON
        };
        if opens { self.min } else { collapsed }
    }

    fn folds(&self) -> bool {
        self.collapsed.is_some_and(|c| c < self.min)
    }

    fn range(&self, shut: bool) -> (f64, f64) {
        match self.collapsed {
            Some(size) if shut => (size, size),
            _ => (self.min, self.max),
        }
    }
}

fn collapse_overshoots(given: f64, freed: f64, room: f64) -> bool {
    given + freed > room + EPSILON
}

fn resize_at(
    sizes: &[f64],
    panels: &[Panel],
    handle: usize,
    delta: f64,
    snap: Snap,
) -> Option<Box<[f64]>> {
    if delta.abs() < EPSILON || handle + 1 >= sizes.len() {
        return None;
    }
    let forward = delta > 0.0;
    let pivot = if forward { handle } else { handle + 1 };
    let shrinking: Vec<usize> = if forward {
        (handle + 1..sizes.len()).collect()
    } else {
        (0..=handle).rev().collect()
    };
    let start = sizes[pivot];
    let room = panels[pivot].max - start;
    let capacity: f64 = shrinking
        .iter()
        .map(|&i| (sizes[i] - panels[i].lowest()).max(0.0))
        .sum();
    let asked = delta.abs().min(room).min(capacity);
    let wanted = panels[pivot].settle(start + asked, start, snap) - start;
    if wanted <= EPSILON {
        return None;
    }
    let mut next: Box<[f64]> = sizes.into();
    let mut given = 0.0;
    for &i in &shrinking {
        let remaining = wanted - given;
        if remaining <= EPSILON {
            break;
        }
        let (size, panel) = (sizes[i], panels[i]);
        let mut settled = size.min(panel.settle(size - remaining, size, snap));
        if collapse_overshoots(given, size - settled, room) {
            settled = size.min(panel.min.max(size - remaining));
        }
        next[i] = settled;
        given += size - settled;
    }
    if given <= EPSILON || !panels[pivot].allows(start + given) {
        return None;
    }
    next[pivot] = start + given;
    Some(next)
}

fn resize_panel(
    sizes: &[f64],
    panels: &[Panel],
    index: usize,
    target: f64,
    snap: Snap,
) -> Option<Box<[f64]>> {
    let delta = target - sizes[index];
    let after = (index + 1 < sizes.len())
        .then(|| resize_at(sizes, panels, index, delta, snap))
        .flatten();
    let before = index
        .checked_sub(1)
        .and_then(|handle| resize_at(sizes, panels, handle, -delta, snap));
    let mut best: Option<Box<[f64]>> = None;
    for candidate in [after, before].into_iter().flatten() {
        let closest = best.as_ref().map_or(sizes[index], |b| b[index]);
        if (candidate[index] - target).abs() < (closest - target).abs() - EPSILON {
            best = Some(candidate);
        }
    }
    best
}

fn fit(sizes: &[f64], panels: &[Panel]) -> Box<[f64]> {
    let total: f64 = sizes.iter().sum();
    let scale = if total > EPSILON && !same(total, WHOLE) {
        WHOLE / total
    } else {
        1.0
    };
    let settled: Vec<f64> = sizes
        .iter()
        .zip(panels)
        .map(|(&size, panel)| panel.settle(size * scale, size * scale, Snap::Pointer))
        .collect();
    let mut shut: Vec<bool> = settled
        .iter()
        .zip(panels)
        .map(|(&size, panel)| panel.is_collapsed(size))
        .collect();
    open_or_collapse_until_bounds_reach_whole(panels, &mut shut);
    let mut next: Box<[f64]> = settled
        .iter()
        .zip(panels)
        .zip(&shut)
        .map(|((&size, panel), &shut)| {
            let (min, max) = panel.range(shut);
            size.clamp(min, max)
        })
        .collect();
    let mut left = WHOLE - next.iter().sum::<f64>();
    for ((size, panel), &shut) in next.iter_mut().zip(panels).zip(&shut) {
        if left.abs() <= EPSILON {
            break;
        }
        if shut {
            continue;
        }
        let change = if left > 0.0 {
            left.min(panel.max - *size)
        } else {
            left.max(panel.min - *size)
        };
        *size += change;
        left -= change;
    }
    if left.abs() > EPSILON {
        let last_open = (0..next.len())
            .rev()
            .find(|&i| !shut[i])
            .unwrap_or(next.len() - 1);
        next[last_open] += left;
    }
    next
}

fn open_or_collapse_until_bounds_reach_whole(panels: &[Panel], shut: &mut [bool]) {
    let (mut least, mut most) = panels
        .iter()
        .zip(shut.iter())
        .map(|(panel, &shut)| panel.range(shut))
        .fold((0.0, 0.0), |(least, most), (min, max)| {
            (least + min, most + max)
        });
    if most < WHOLE - EPSILON {
        for (panel, shut) in panels.iter().zip(shut.iter_mut()) {
            if most >= WHOLE - EPSILON {
                break;
            }
            let least_if_opened = least + panel.min - panel.lowest();
            if *shut && least_if_opened <= WHOLE + EPSILON {
                *shut = false;
                least = least_if_opened;
                most += panel.max - panel.lowest();
            }
        }
    } else if least > WHOLE + EPSILON {
        for (panel, shut) in panels.iter().zip(shut.iter_mut()).rev() {
            if least <= WHOLE + EPSILON {
                break;
            }
            let most_if_collapsed = most - (panel.max - panel.lowest());
            if !*shut && panel.folds() && most_if_collapsed >= WHOLE - EPSILON {
                *shut = true;
                least -= panel.min - panel.lowest();
                most = most_if_collapsed;
            }
        }
    }
}

fn parse_sizes(
    sizes: impl IntoIterator<Item = f64>,
    count: usize,
) -> Result<Box<[f64]>, ConfigError> {
    let sizes: Box<[f64]> = sizes.into_iter().collect();
    if sizes.iter().any(|size| !size.is_finite()) {
        return Err(ConfigError::NonFinite);
    }
    if sizes.len() != count {
        return Err(ConfigError::SizeCount);
    }
    Ok(sizes)
}

/// A handle, by its place. Handle `i` sits between panels `i` and `i + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HandleId(usize);

impl HandleId {
    /// The handle after panel `index`.
    pub const fn new(index: usize) -> Self {
        HandleId(index)
    }

    /// Its place, 0 for the handle after the first panel.
    pub const fn index(self) -> usize {
        self.0
    }

    /// The panel before it, whose size is its value.
    pub const fn panel(self) -> PanelId {
        PanelId(self.0)
    }
}

/// A panel, by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelId(usize);

impl PanelId {
    /// Panel `index`, 0 for the first.
    pub const fn new(index: usize) -> Self {
        PanelId(index)
    }

    /// Its place, 0 for the first.
    pub const fn index(self) -> usize {
        self.0
    }
}

/// Where a pointer is along the group, in percent of the length the panels share, counted from
/// the group's start: its left edge, its right edge right to left, its top edge when vertical.
/// A drag reads only the distance between two positions, so the origin can be anywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position(f64);

impl Position {
    /// `None` for a number that isn't finite.
    pub fn new(percent: f64) -> Option<Self> {
        percent.is_finite().then_some(Position(percent))
    }

    /// The percent from the group's start.
    pub fn get(self) -> f64 {
        self.0
    }
}

/// One handle as a view draws it and assistive technology reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Handle {
    /// Which handle it is.
    pub id: HandleId,
    /// The size of the panel before it.
    pub value: f64,
    /// The smallest the panel before it can get from here, which Home goes to. It is the
    /// collapsed size when the panel collapses and the panel after it can take the rest, else
    /// the larger of its minimum and what the panel after it leaves.
    pub min: f64,
    /// The largest the panel before it can get from here, which End goes to. It is the panel's
    /// maximum, or less when the panels after it can't give that much.
    pub max: f64,
    /// A pointer drags it.
    pub active: bool,
}

/// What an input did. Deliver `changed` before `committed`.
#[must_use = "deliver `changed` before `committed`, and return `handled` to the renderer"]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The input was the splitter's, so the renderer consumes it. `false` lets the renderer pass
    /// a key on.
    pub handled: bool,
    /// The sizes changed, a live update. It holds every panel's size, in order.
    pub changed: Option<Vec<f64>>,
    /// An interaction ended with sizes unlike its start: a released key, a blur after keys, a
    /// released drag, a collapse or a restore, or an assistive-technology step.
    pub committed: Option<Vec<f64>>,
}

/// What a press did ([`Splitter::begin_drag`]): the gesture's token and its outcome.
#[must_use = "keep the drag token and carry out the outcome"]
#[derive(Clone, Debug, PartialEq)]
pub struct BeganDrag {
    /// The gesture's token, `None` when the press was refused.
    pub drag: Option<DragId>,
    /// What the press did, carried out as any [`Outcome`] is.
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq)]
struct Grip {
    handle: usize,
    sizes_at_press: Box<[f64]>,
    size_before_collapse_at_press: Box<[Option<f64>]>,
}

#[derive(Clone, Debug, PartialEq)]
struct KeyHold {
    handle: usize,
    before: Box<[f64]>,
}

#[derive(Clone, Copy, Debug)]
enum Ask {
    By(f64),
    To(f64),
    /// Back to where the handle started: the panels before it add up to what they did in
    /// [`Splitter::new`].
    Start,
}

fn is_splitter_key(key: KeyName<'_>) -> bool {
    matches!(
        key,
        KeyName::Up
            | KeyName::Down
            | KeyName::Left
            | KeyName::Right
            | KeyName::Home
            | KeyName::End
            | KeyName::Enter
    )
}

/// A splitter's sizes and interaction. The app stores it and reads [`Splitter::sizes`] and
/// [`Splitter::handles`].
#[derive(Clone, Debug, PartialEq)]
pub struct Splitter {
    panels: Box<[Panel]>,
    sizes: Box<[f64]>,
    started: Box<[f64]>,
    size_before_collapse: Box<[Option<f64>]>,
    orientation: Orientation,
    step: f64,
    large_step: f64,
    disabled: bool,
    drag: DragSession<Grip, ()>,
    key_hold: Option<KeyHold>,
}

impl Splitter {
    /// The panels in order, starting at `sizes`, one per panel, fitted. Fitting scales them to
    /// add up to 100 and keeps each panel open or collapsed as its size asks. When the open
    /// panels can't grow to 100 within their bounds, it opens collapsed panels in order until
    /// they can, passing over a panel whose minimum would push the open panels past 100. When
    /// they can't shrink to 100, it collapses open panels from the end until they can, passing
    /// over a panel whose collapse would leave them unable to reach 100. It then shares the
    /// rest in order, each panel within its bounds. When the bounds still can't reach 100 after
    /// those passes, the last open panel takes the rest past its bounds. Equal sizes share the length evenly. Horizontal, an arrow
    /// steps by 1 and Shift with an arrow by 10.
    pub fn new(
        panels: impl IntoIterator<Item = Panel>,
        sizes: impl IntoIterator<Item = f64>,
    ) -> Result<Self, ConfigError> {
        let panels: Box<[Panel]> = panels.into_iter().collect();
        if panels.len() < 2 {
            return Err(ConfigError::TooFewPanels);
        }
        let sizes = fit(&parse_sizes(sizes, panels.len())?, &panels);
        Ok(Splitter {
            size_before_collapse: vec![None; panels.len()].into(),
            panels,
            started: sizes.clone(),
            sizes,
            orientation: Orientation::Horizontal,
            step: 1.0,
            large_step: 10.0,
            disabled: false,
            drag: DragSession::new(),
            key_hold: None,
        })
    }

    /// Lays the panels out along `orientation`, side by side when horizontal and stacked when
    /// vertical. Horizontal by default.
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The percent an arrow moves a handle, and the percent Shift with an arrow moves it. Both
    /// must be finite and above zero.
    pub fn with_steps(mut self, step: f64, large_step: f64) -> Result<Self, ConfigError> {
        if !(step.is_finite() && large_step.is_finite()) {
            return Err(ConfigError::NonFinite);
        }
        if step <= 0.0 || large_step <= 0.0 {
            return Err(ConfigError::NonPositiveStep);
        }
        self.step = step;
        self.large_step = large_step;
        Ok(self)
    }

    /// Which way the panels are laid out ([`Splitter::with_orientation`]).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// The percent an arrow moves a handle ([`Splitter::with_steps`]).
    pub fn step(&self) -> f64 {
        self.step
    }

    /// The percent Shift with an arrow moves a handle ([`Splitter::with_steps`]).
    pub fn large_step(&self) -> f64 {
        self.large_step
    }

    /// Whether the handles refuse input ([`Splitter::set_disabled`]).
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// A pointer drags a handle.
    pub fn dragging(&self) -> bool {
        !self.drag.is_idle()
    }

    /// What each panel allows, in order.
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }

    /// Every panel's size in percent, in order. They add up to 100.
    pub fn sizes(&self) -> &[f64] {
        &self.sizes
    }

    /// Whether `panel` is down at its collapsed size, below its minimum. `false` for a panel
    /// this splitter doesn't have.
    pub fn is_collapsed(&self, panel: PanelId) -> bool {
        self.panels
            .get(panel.0)
            .is_some_and(|p| p.is_collapsed(self.sizes[panel.0]))
    }

    /// Every handle as a view draws it, in order.
    pub fn handles(&self) -> Vec<Handle> {
        (0..self.panels.len() - 1).map(|h| self.view(h)).collect()
    }

    /// `None` for a handle this splitter doesn't have.
    pub fn handle(&self, id: HandleId) -> Option<Handle> {
        self.has_handle(id.0).then(|| self.view(id.0))
    }

    /// The arrows along the axis move `handle` by the step, toward the end for Right (Left
    /// right to left) and Down. Shift with an arrow takes the large step. Home shrinks the panel
    /// before it to its smallest, collapsed if it collapses, and End grows it to its largest.
    /// Enter collapses the panel before it, or the one after when only that one collapses, and
    /// restores it when collapsed. The arrows across the axis, and any key with Alt, the
    /// primary or the secondary modifier, are the app's. A key at a limit is still the
    /// splitter's, changing nothing.
    ///
    /// Keys change the sizes live and commit once when the key comes up
    /// ([`Splitter::on_key_up`]), focus leaves the handle ([`Splitter::on_blur`]) or a pointer
    /// presses a handle ([`Splitter::begin_drag`]). Enter commits at once. A key the splitter
    /// takes during a drag first cancels the drag, putting the sizes from before its press
    /// back.
    pub fn on_key(
        &mut self,
        handle: HandleId,
        key: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome {
        let Some(h) = self.enabled(handle) else {
            return Outcome::default();
        };
        if key.mods.primary || key.mods.alt || key.mods.secondary {
            return Outcome::default();
        }
        if key.key == KeyName::Enter {
            return self.toggle_at(h);
        }
        let Some(step) = Step::from_key(key.key, self.orientation, dir) else {
            return Outcome::default();
        };
        let restored = self.cancel_drag();
        let amount = if key.mods.shift {
            self.large_step
        } else {
            self.step
        };
        let delta = match step {
            Step::First => self.panels[h].lowest() - self.sizes[h],
            Step::Last => self.panels[h].max - self.sizes[h],
            Step::Next => amount,
            Step::Previous => -amount,
        };
        let earlier = match &self.key_hold {
            Some(held) if held.handle != h => self.commit_key(),
            _ => None,
        };
        let before = self.key_hold.is_none().then(|| self.sizes.clone());
        let moved = resize_at(&self.sizes, &self.panels, h, delta, Snap::Key)
            .and_then(|next| self.resize(next));
        if let Some(before) = before
            && moved.is_some()
        {
            self.key_hold = Some(KeyHold { handle: h, before });
        }
        Outcome {
            handled: true,
            changed: moved.or(restored),
            committed: earlier,
        }
    }

    /// A key came up on `handle`. Keys held on it that changed the sizes commit once, whatever
    /// the key, and keys that moved and came back commit nothing.
    pub fn on_key_up(&mut self, handle: HandleId, release: &KeyRelease<'_>) -> Outcome {
        if self.holds_key(handle) {
            return Outcome {
                handled: true,
                changed: None,
                committed: self.commit_key(),
            };
        }
        let mods = release.mods;
        Outcome {
            handled: self.enabled(handle).is_some()
                && is_splitter_key(release.key)
                && !(mods.primary || mods.alt || mods.secondary),
            ..Outcome::default()
        }
    }

    /// Focus left `handle`. Keys held on it commit, so a key-up that went elsewhere never drops
    /// the commit.
    pub fn on_blur(&mut self, handle: HandleId) -> Outcome {
        if !self.holds_key(handle) {
            return Outcome::default();
        }
        Outcome {
            handled: false,
            changed: None,
            committed: self.commit_key(),
        }
    }

    /// Collapses or restores the panel beside `handle`, as Enter does. A double-click does this
    /// only beside a collapsible panel ([`Splitter::double_click`]).
    pub fn toggle(&mut self, handle: HandleId) -> Outcome {
        match self.enabled(handle) {
            Some(h) => self.toggle_at(h),
            None => Outcome::default(),
        }
    }

    /// A double-click on `handle`. Beside a collapsible panel it collapses or restores that
    /// panel, as Enter does ([`Splitter::toggle`]). Otherwise it puts the handle back where the
    /// sizes [`Splitter::new`] got had it, after fitting: the handle moves until the panels
    /// before it add up to what they did then, as far as the panels' bounds let it, and commits
    /// at once, as an assistive-technology step does. A panel past the next one changes only
    /// where an arrow's move would change it too. So the handle can pass where it started: a
    /// collapsible panel the move shrinks below its minimum collapses, as under an arrow, and
    /// the handle lands past the start by the rest of that panel, as vercel's reset does.
    /// [`Splitter::set_layout`] doesn't change where a handle started. During a drag it first
    /// cancels the drag, as a key does.
    pub fn double_click(&mut self, handle: HandleId) -> Outcome {
        let Some(h) = self.enabled(handle) else {
            return Outcome::default();
        };
        match self.toggle_target(h) {
            Some(_) => self.toggle_at(h),
            None => self.assistive(h, Ask::Start),
        }
    }

    /// Assistive technology's Increment or Decrement moves `handle` by `steps` steps, toward the
    /// end when positive, as the arrows do. It commits at once and moves no focus. During a drag it
    /// first cancels the drag, as a key does.
    pub fn adjust(&mut self, handle: HandleId, steps: i32) -> Outcome {
        match self.enabled(handle) {
            Some(h) => self.assistive(h, Ask::By(f64::from(steps) * self.step)),
            None => Outcome::default(),
        }
    }

    /// Assistive technology set `handle`'s value, the size of the panel before it, to `size`
    /// percent. It lands where a drag to that size would, within the handle's range, and
    /// commits at once. A size that isn't finite is refused.
    pub fn set_size(&mut self, handle: HandleId, size: f64) -> Outcome {
        match self.enabled(handle) {
            Some(h) if size.is_finite() => self.assistive(h, Ask::To(size)),
            _ => Outcome::default(),
        }
    }

    /// A pointer pressed `handle` at `at`. The sizes from before the press are kept for a
    /// cancel, and keys held on a handle commit. Refused while disabled or while another drag
    /// is open. A press takes no focus.
    pub fn begin_drag(&mut self, handle: HandleId, at: Position) -> BeganDrag {
        let refused = BeganDrag {
            drag: None,
            outcome: Outcome::default(),
        };
        let Some(h) = self.enabled(handle) else {
            return refused;
        };
        if !self.drag.is_idle() {
            return refused;
        }
        let committed = self.commit_key();
        let grip = Grip {
            handle: h,
            sizes_at_press: self.sizes.clone(),
            size_before_collapse_at_press: self.size_before_collapse.clone(),
        };
        let began = self
            .drag
            .begin(Point::new(at.0, 0.0), grip, ())
            .expect("a position is finite");
        BeganDrag {
            drag: Some(began.id),
            outcome: Outcome {
                handled: true,
                changed: None,
                committed,
            },
        }
    }

    /// The pointer of gesture `drag` moved to `at`. The handle moves by the distance from the
    /// press, measured from the sizes at the press. A panel between collapsed and its minimum
    /// snaps to the nearer of the two.
    pub fn drag_to(&mut self, drag: DragId, at: Position) -> Outcome {
        let next = match self.drag.update(drag, Point::new(at.0, 0.0)) {
            DragMove::Activated { origin, data, .. } | DragMove::Moved { origin, data, .. } => {
                let delta = at.0 - origin.x;
                resize_at(
                    &data.sizes_at_press,
                    &self.panels,
                    data.handle,
                    delta,
                    Snap::Pointer,
                )
                .unwrap_or_else(|| data.sizes_at_press.clone())
            }
            DragMove::Ignored | DragMove::Pending => return Outcome::default(),
        };
        Outcome {
            handled: true,
            changed: self.resize(next),
            committed: None,
        }
    }

    /// Ends gesture `drag`. A release commits when the sizes differ from before the press. A
    /// cancel puts back the sizes and the restore sizes from before the press, as a live
    /// change, and commits nothing. Ending a gesture that already ended does nothing.
    pub fn end_drag(&mut self, drag: DragId, end: DragEnd) -> Outcome {
        let Some(ended) = self.drag.end(drag, end) else {
            return Outcome::default();
        };
        let (DragOutcome::ReleasedBeforeSlop { data, .. }
        | DragOutcome::Committed { data, .. }
        | DragOutcome::Cancelled { data, .. }) = ended;
        let mut out = Outcome {
            handled: true,
            ..Outcome::default()
        };
        match end {
            DragEnd::Commit => {
                out.committed =
                    (!same_sizes(&self.sizes, &data.sizes_at_press)).then(|| self.sizes.to_vec());
            }
            DragEnd::Cancel => {
                self.size_before_collapse = data.size_before_collapse_at_press;
                if !same_sizes(&self.sizes, &data.sizes_at_press) {
                    self.sizes = data.sizes_at_press;
                    out.changed = Some(self.sizes.to_vec());
                }
            }
        }
        out
    }

    /// The app collapses `panel` by moving the handle after it or the handle before it,
    /// whichever takes it closer to its collapsed size. The last panel has only the handle
    /// before it. A middle panel collapses through the handle before it when the panels after
    /// it can't take its size, as when the next one is at its maximum. It ends a drag without
    /// restoring or committing it, and drops held keys. `handled` says whether it collapsed,
    /// and then the outcome both changes and commits.
    pub fn collapse(&mut self, panel: PanelId) -> Outcome {
        if panel.0 >= self.panels.len() {
            return Outcome::default();
        }
        self.end_gestures();
        Self::app_change(self.collapse_at(panel.0))
    }

    /// The app restores a collapsed `panel` to the size it had before it collapsed, or its
    /// minimum, as [`Splitter::collapse`] collapses it.
    pub fn expand(&mut self, panel: PanelId) -> Outcome {
        if panel.0 >= self.panels.len() {
            return Outcome::default();
        }
        self.end_gestures();
        Self::app_change(self.expand_at(panel.0))
    }

    /// The app replaces every size, one per panel, fitted as [`Splitter::new`] fits them. It
    /// ends a drag without restoring or committing, and drops held keys. An error changes
    /// nothing.
    pub fn set_layout(&mut self, sizes: impl IntoIterator<Item = f64>) -> Result<(), ConfigError> {
        let sizes = parse_sizes(sizes, self.panels.len())?;
        self.end_gestures();
        let _ = self.resize(fit(&sizes, &self.panels));
        Ok(())
    }

    /// Disabling ends a drag with its sizes standing and commits them, as the source does, and
    /// commits held keys. Setting the state it already has does nothing.
    pub fn set_disabled(&mut self, disabled: bool) -> Outcome {
        if disabled == self.disabled {
            return Outcome::default();
        }
        self.disabled = disabled;
        if !disabled {
            return Outcome::default();
        }
        let dragged = match self.drag.id() {
            Some(id) => self.end_drag(id, DragEnd::Commit).committed,
            None => None,
        };
        Outcome {
            handled: false,
            changed: None,
            committed: dragged.or_else(|| self.commit_key()),
        }
    }

    fn has_handle(&self, h: usize) -> bool {
        h < self.panels.len() - 1
    }

    fn enabled(&self, handle: HandleId) -> Option<usize> {
        (!self.disabled && self.has_handle(handle.0)).then_some(handle.0)
    }

    fn view(&self, h: usize) -> Handle {
        let reach = |delta: f64| {
            resize_at(&self.sizes, &self.panels, h, delta, Snap::Key)
                .map_or(self.sizes[h], |s| s[h])
        };
        Handle {
            id: HandleId(h),
            value: self.sizes[h],
            min: reach(self.panels[h].lowest() - self.sizes[h]),
            max: reach(self.panels[h].max - self.sizes[h]),
            active: self.drag.data().is_some_and(|grip| grip.handle == h),
        }
    }

    fn resize(&mut self, next: Box<[f64]>) -> Option<Vec<f64>> {
        if same_sizes(&next, &self.sizes) {
            return None;
        }
        self.remember_size_before_collapse(&next);
        self.sizes = next;
        Some(self.sizes.to_vec())
    }

    fn remember_size_before_collapse(&mut self, next: &[f64]) {
        let sizes_at_press = self.drag.data().map(|grip| &grip.sizes_at_press);
        for (i, panel) in self.panels.iter().enumerate() {
            if panel.is_collapsed(next[i]) && !panel.is_collapsed(self.sizes[i]) {
                let open_at_press = sizes_at_press
                    .map(|sizes| sizes[i])
                    .filter(|&size| !panel.is_collapsed(size));
                self.size_before_collapse[i] = Some(open_at_press.unwrap_or(self.sizes[i]));
            }
        }
    }

    fn holds_key(&self, handle: HandleId) -> bool {
        self.key_hold
            .as_ref()
            .is_some_and(|held| held.handle == handle.0)
    }

    fn commit_key(&mut self) -> Option<Vec<f64>> {
        let KeyHold { before, .. } = self.key_hold.take()?;
        (!same_sizes(&self.sizes, &before)).then(|| self.sizes.to_vec())
    }

    fn cancel_drag(&mut self) -> Option<Vec<f64>> {
        let id = self.drag.id()?;
        self.end_drag(id, DragEnd::Cancel).changed
    }

    fn end_gestures(&mut self) {
        self.drag.abort();
        self.key_hold = None;
    }

    fn app_change(changed: Option<Vec<f64>>) -> Outcome {
        Outcome {
            handled: changed.is_some(),
            committed: changed.clone(),
            changed,
        }
    }

    fn toggle_target(&self, h: usize) -> Option<usize> {
        [h, h + 1]
            .into_iter()
            .find(|&i| self.panels[i].collapsed.is_some())
    }

    fn toggle_at(&mut self, h: usize) -> Outcome {
        let restored = self.cancel_drag();
        let Some(target) = self.toggle_target(h) else {
            return Outcome {
                handled: true,
                changed: restored,
                committed: None,
            };
        };
        let before = match self.key_hold.take() {
            Some(held) => held.before,
            None => self.sizes.clone(),
        };
        let toggled = if self.panels[target].is_collapsed(self.sizes[target]) {
            self.expand_at(target)
        } else {
            self.collapse_at(target)
        };
        Outcome {
            handled: true,
            committed: (!same_sizes(&self.sizes, &before)).then(|| self.sizes.to_vec()),
            changed: toggled.or(restored),
        }
    }

    fn collapse_at(&mut self, i: usize) -> Option<Vec<f64>> {
        let panel = self.panels[i];
        let collapsed = panel.collapsed?;
        if panel.is_collapsed(self.sizes[i]) {
            return None;
        }
        let next = resize_panel(&self.sizes, &self.panels, i, collapsed, Snap::Key)?;
        if !panel.is_collapsed(next[i]) {
            return None;
        }
        self.resize(next)
    }

    fn expand_at(&mut self, i: usize) -> Option<Vec<f64>> {
        let panel = self.panels[i];
        if !panel.is_collapsed(self.sizes[i]) {
            return None;
        }
        let target = self.size_before_collapse[i]
            .unwrap_or(panel.min)
            .max(panel.min);
        let next = resize_panel(&self.sizes, &self.panels, i, target, Snap::Key)?;
        if panel.is_collapsed(next[i]) {
            return None;
        }
        self.resize(next)
    }

    fn assistive(&mut self, h: usize, ask: Ask) -> Outcome {
        let restored = self.cancel_drag();
        let held = self.key_hold.take();
        let (delta, snap) = match ask {
            Ask::By(delta) => (delta, Snap::Key),
            Ask::To(size) => (size - self.sizes[h], Snap::Pointer),
            Ask::Start => {
                let at = |sizes: &[f64]| sizes[..=h].iter().sum::<f64>();
                (at(&self.started) - at(&self.sizes), Snap::Key)
            }
        };
        let moved =
            resize_at(&self.sizes, &self.panels, h, delta, snap).and_then(|next| self.resize(next));
        let committed = moved.clone().or_else(|| {
            let before = held?.before;
            (!same_sizes(&self.sizes, &before)).then(|| self.sizes.to_vec())
        });
        Outcome {
            handled: true,
            changed: moved.or(restored),
            committed,
        }
    }
}
