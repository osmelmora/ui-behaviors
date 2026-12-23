use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{ExpectedOrientation, PatternError, PatternReport, actions, bounds, middle, states};

const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };
const LAYOUT_ROUNDING_POINTS: f64 = 0.01;

/// A window splitter between two focusable sentinels, with panels in a row or a column and a
/// handle between each two. Handle `i` sits between panels `i` and `i + 1` and controls panel
/// `i`, the primary pane, whose size in percent of the length the panels share is its value.
///
/// The fixture shows two counts in the tree, each as the name of an element: how often the
/// app's change callback ran and how often its commit callback ran. Its panels hold nothing
/// focusable, start open and within their bounds, and leave every handle a large step of room
/// on both sides, so the arrows move only the two panels beside a handle.
#[derive(Clone, Debug)]
pub struct SplitterPattern {
    /// A focusable control before the splitter, in tree order.
    pub before_key: String,
    /// The control after the splitter, where Tab out of it lands.
    pub after_key: String,
    /// The panels in order.
    pub panes: Vec<ExpectedPane>,
    /// The handles in order, one fewer than the panels.
    pub handles: Vec<ExpectedHandle>,
    /// Percent an arrow moves a handle, which each handle must read as its step.
    pub step: f64,
    /// Percent Shift with an arrow moves a handle.
    pub large_step: f64,
    /// How the panels are laid out. Each handle runs across it and reads the other
    /// orientation.
    pub orientation: ExpectedOrientation,
    /// The window lays out right to left. A horizontal group then starts at the right, and
    /// Left grows the panel before a handle.
    pub rtl: bool,
    /// The handles read as disabled, offer no adjust actions and are no Tab stops, and
    /// neither keys, assistive technology nor the pointer move them.
    pub disabled: bool,
    /// The fixture's own words for a handle's value, as the handle's value text should read.
    pub value_text: fn(f64) -> String,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how often the app's commit callback ran.
    pub commits_key: String,
}

/// One panel as the fixture sets it up, in percent of the length the panels share.
#[derive(Clone, Debug)]
pub struct ExpectedPane {
    /// The panel's element.
    pub key: String,
    /// Its size at the start.
    pub initial: f64,
    /// The smallest it gets while open.
    pub min: f64,
    /// The largest it gets.
    pub max: f64,
    /// The size it collapses to below its minimum, `None` when it doesn't collapse.
    pub collapsed: Option<f64>,
}

impl ExpectedPane {
    fn lowest(&self) -> f64 {
        self.collapsed.unwrap_or(self.min)
    }

    fn is_collapsed(&self, size: f64) -> bool {
        self.collapsed
            .is_some_and(|c| c < self.min && (size - c).abs() <= 1e-9)
    }

    fn allows(&self, size: f64) -> bool {
        (size >= self.min - 1e-9 && size <= self.max + 1e-9) || self.is_collapsed(size)
    }
}

/// One handle as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedHandle {
    /// The handle's element, a focusable separator.
    pub key: String,
    /// Its accessible name.
    pub name: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SplitterPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = SplitterCheck::new(rt, p)?;
    c.semantics("start")?;
    c.tab_order()?;
    if p.disabled {
        c.inert()?;
    } else {
        c.arrows()?;
        c.assistive()?;
        c.pointer()?;
        c.home_end_enter()?;
    }
    c.semantics("the end")?;
    c.run.report.result()
}

struct Seen {
    tree: Value,
    sizes: Vec<f64>,
    shared_points: f64,
}

impl Seen {
    fn slack(&self) -> f64 {
        LAYOUT_ROUNDING_POINTS / self.shared_points * 100.0
    }

    fn differs(&self, other: &[f64]) -> bool {
        self.sizes
            .iter()
            .zip(other)
            .any(|(a, b)| (a - b).abs() > self.slack())
    }
}

#[derive(Clone, Copy)]
struct ToggleLanding {
    value: Option<f64>,
    every_panel_back: bool,
}

fn collapse_overshoots(given: f64, freed: f64, room: f64) -> bool {
    given + freed > room + 1e-9
}

#[derive(Clone, Copy)]
enum Lands {
    At(f64),
    Unchanged,
}

struct SplitterCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p SplitterPattern,
    changes: u64,
    commits: u64,
}

impl<'a, 'p, S: 'static> SplitterCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p SplitterPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.check(
            "fixture: one handle between each two panels",
            p.panes.len().saturating_sub(1),
            p.handles.len(),
        )?;
        run.check("fixture: two panels or more", true, p.panes.len() >= 2)?;
        let total: f64 = p.panes.iter().map(|panel| panel.initial).sum();
        run.check(
            "fixture: the first sizes add up to 100",
            true,
            (total - 100.0).abs() < 1e-9,
        )?;
        let open = p
            .panes
            .iter()
            .all(|panel| panel.initial >= panel.min && panel.initial <= panel.max);
        run.check(
            "fixture: every panel starts open, within its bounds",
            true,
            open,
        )?;
        let large = p.large_step;
        let roomy = (0..p.handles.len()).all(|h| {
            let (before, after) = (&p.panes[h], &p.panes[h + 1]);
            before.initial - large >= before.min
                && before.initial + large <= before.max
                && after.initial - large >= after.min
                && after.initial + large <= after.max
        });
        run.check(
            "fixture: a large step of room on both sides of every handle",
            true,
            roomy,
        )?;
        run.check(
            "fixture: the large step is at least two steps",
            true,
            2.0 * p.step <= p.large_step,
        )?;
        let mut c = SplitterCheck {
            run,
            p,
            changes: 0,
            commits: 0,
        };
        let tree = c.run.settle("start")?;
        c.changes = c.run.presses("start", &tree, &p.changes_key)?;
        c.commits = c.run.presses("start", &tree, &p.commits_key)?;
        Ok(c)
    }

    fn vertical(&self) -> bool {
        self.p.orientation == ExpectedOrientation::Vertical
    }

    fn arrows_along(&self) -> (Key, Key) {
        match (self.vertical(), self.p.rtl) {
            (true, _) => (Key::Down, Key::Up),
            (false, false) => (Key::Right, Key::Left),
            (false, true) => (Key::Left, Key::Right),
        }
    }

    fn arrows_across(&self) -> [Key; 2] {
        if self.vertical() {
            [Key::Left, Key::Right]
        } else {
            [Key::Up, Key::Down]
        }
    }

    fn observe(&mut self, step: &str) -> Result<Seen, PatternError> {
        let tree = self.run.settle(step)?;
        let elements = self.run.rt.elements();
        let mut lengths = Vec::new();
        for panel in &self.p.panes {
            let rects: Vec<[f32; 4]> = elements
                .iter()
                .filter(|e| e.key.as_deref() == Some(panel.key.as_str()) && !e.exiting)
                .map(|e| e.rect)
                .collect();
            self.run.check(
                &format!("{step}: one element keyed {}", panel.key),
                1,
                rects.len(),
            )?;
            let [_, _, w, h] = rects[0];
            lengths.push(f64::from(if self.vertical() { h } else { w }));
        }
        let shared: f64 = lengths.iter().sum();
        self.run.check(
            &format!("{step}: the panels have length"),
            true,
            shared > 0.0,
        )?;
        let sizes = lengths.iter().map(|l| l / shared * 100.0).collect();
        Ok(Seen {
            tree,
            sizes,
            shared_points: shared,
        })
    }

    fn range(&mut self, step: &str, seen: &Seen, h: usize) -> Result<Vec<f64>, PatternError> {
        let key = &self.p.handles[h].key;
        let node = self.run.keyed(step, &seen.tree, key)?;
        let range: Vec<f64> = node["range"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        self.run.check(
            &format!("{step}: {key} reads a value, min, max and step"),
            4,
            range.len(),
        )?;
        Ok(range)
    }

    fn read_sizes(&mut self, step: &str, seen: &Seen) -> Result<Vec<f64>, PatternError> {
        let mut sizes = Vec::with_capacity(self.p.panes.len());
        for h in 0..self.p.handles.len() {
            sizes.push(self.range(step, seen, h)?[0]);
        }
        sizes.push(100.0 - sizes.iter().sum::<f64>());
        Ok(sizes)
    }

    fn check_ranges(&mut self, step: &str, seen: &Seen) -> Result<(), PatternError> {
        let sizes = self.read_sizes(step, seen)?;
        for h in 0..self.p.handles.len() {
            let (min, max) = (self.reach(&sizes, h, false), self.reach(&sizes, h, true));
            let range = self.range(step, seen, h)?;
            let key = &self.p.handles[h].key;
            self.run.check(
                &format!(
                    "{step}: {key}'s range is {min:.2} to {max:.2}, read {:.2} to {:.2}",
                    range[1], range[2]
                ),
                true,
                (range[1] - min).abs() <= seen.slack() && (range[2] - max).abs() <= seen.slack(),
            )?;
        }
        Ok(())
    }

    /// The value Home or End moves handle `h` to, the end of its range. A collapsed panel that
    /// grows must reach its minimum, so a handle can be stuck short of a panel's bounds.
    fn reach(&self, sizes: &[f64], h: usize, toward_end: bool) -> f64 {
        let panels = &self.p.panes;
        let (pivot, shrinking): (usize, Vec<usize>) = if toward_end {
            (h, (h + 1..panels.len()).collect())
        } else {
            (h + 1, (0..=h).rev().collect())
        };
        let grows = &panels[pivot];
        let room = grows.max - sizes[pivot];
        let capacity: f64 = shrinking
            .iter()
            .map(|&i| (sizes[i] - panels[i].lowest()).max(0.0))
            .sum();
        let asked = if toward_end {
            room
        } else {
            sizes[h] - panels[h].lowest()
        };
        let asked = asked.min(room).min(capacity);
        let wanted = if grows.is_collapsed(sizes[pivot]) && asked > 1e-9 {
            asked.max(grows.min - sizes[pivot])
        } else {
            asked
        };
        let mut next = sizes.to_vec();
        let mut given = 0.0;
        for &i in &shrinking {
            let remaining = wanted - given;
            if remaining <= 1e-9 {
                break;
            }
            let panel = &panels[i];
            let frees = if sizes[i] - remaining >= panel.min - 1e-9 {
                remaining
            } else {
                match panel.collapsed {
                    Some(c) if !collapse_overshoots(given, sizes[i] - c, room) => sizes[i] - c,
                    _ => sizes[i] - panel.min,
                }
            }
            .max(0.0);
            next[i] -= frees;
            given += frees;
        }
        next[pivot] += given;
        if given <= 1e-9 || !grows.allows(next[pivot]) {
            sizes[h]
        } else {
            next[h]
        }
    }

    fn count(&mut self, step: &str, seen: &Seen) -> Result<(), PatternError> {
        let changes = self.run.presses(step, &seen.tree, &self.p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let commits = self.run.presses(step, &seen.tree, &self.p.commits_key)?;
        self.run
            .check(&format!("{step}: commit callbacks"), self.commits, commits)
    }

    fn semantics(&mut self, step: &str) -> Result<(), PatternError> {
        let seen = self.observe(step)?;
        let slack = seen.slack();
        for (i, (size, panel)) in seen.sizes.iter().zip(&self.p.panes).enumerate() {
            let open = *size >= panel.min - slack && *size <= panel.max + slack;
            let collapsed = panel.collapsed.is_some_and(|c| (size - c).abs() <= slack);
            self.run.check(
                &format!("{step}: panel {i} at {size:.2} is within its bounds or collapsed"),
                true,
                open || collapsed,
            )?;
        }
        let across = if self.vertical() {
            "horizontal"
        } else {
            "vertical"
        };
        for h in 0..self.p.handles.len() {
            let handle = &self.p.handles[h];
            let node = self.run.keyed(step, &seen.tree, &handle.key)?;
            let offered = actions(node);
            let adjustable = ["increment", "decrement", "set-value"]
                .iter()
                .all(|a| offered.contains(a));
            let read = (
                node["role"].as_str().unwrap_or_default().to_owned(),
                node["name"].as_str().unwrap_or_default().to_owned(),
                node["orientation"].as_str().unwrap_or_default().to_owned(),
                adjustable,
                states(node).contains(&"disabled"),
            );
            self.run.check(
                &format!(
                    "{step}: {}'s role, name, orientation, adjust actions and disabled",
                    handle.key
                ),
                (
                    "splitter".to_owned(),
                    handle.name.clone(),
                    across.to_owned(),
                    !self.p.disabled,
                    self.p.disabled,
                ),
                read,
            )?;
            let text = node["value"].as_str().unwrap_or_default().to_owned();
            let controls: Vec<String> = node["controls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| k.as_str().map(str::to_owned))
                .collect();
            self.run.check(
                &format!("{step}: {} controls the panel before it", handle.key),
                vec![self.p.panes[h].key.clone()],
                controls,
            )?;
            let range = self.range(step, &seen, h)?;
            self.run.check(
                &format!(
                    "{step}: {}'s value is the drawn size of the panel before it",
                    handle.key
                ),
                true,
                (range[0] - seen.sizes[h]).abs() <= slack,
            )?;
            self.run.check(
                &format!("{step}: {}'s value is within its range", handle.key),
                true,
                range[1] <= range[0] + 1e-9 && range[0] <= range[2] + 1e-9,
            )?;
            self.run.check(
                &format!("{step}: {}'s step", handle.key),
                self.p.step,
                range[3],
            )?;
            self.run.check(
                &format!("{step}: {}'s value text", handle.key),
                (self.p.value_text)(range[0]),
                text,
            )?;
        }
        self.check_ranges(step, &seen)?;
        self.count(step, &seen)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let stops: Vec<String> = if self.p.disabled {
            Vec::new()
        } else {
            self.p.handles.iter().map(|h| h.key.clone()).collect()
        };
        self.run
            .focus("focus the sentinel before", &self.p.before_key)?;
        for key in stops.iter().chain([&self.p.after_key]) {
            let step = format!("Tab onto {key}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, key, true)?;
        }
        for key in stops.iter().rev().chain([&self.p.before_key]) {
            let step = format!("Shift+Tab onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.run.focused(&step, key, true)?;
        }
        Ok(())
    }

    fn press(
        &mut self,
        h: usize,
        label: &str,
        key: Key,
        mods: Mods,
        lands: Lands,
    ) -> Result<(), PatternError> {
        let handle = self.p.handles[h].key.clone();
        let step = format!("{label} on {handle}");
        let before = self.observe(&step)?;
        self.run.key(&step, key.clone(), mods)?;
        let after = self.observe(&step)?;
        let value = self.range(&step, &after, h)?[0];
        self.check_ranges(&step, &after)?;
        let expected = match lands {
            Lands::At(v) => v,
            Lands::Unchanged => before.sizes[h],
        };
        self.run.check(
            &format!("{step}: the value lands at {expected:.2}, read {value:.2}"),
            true,
            (value - expected).abs() <= after.slack(),
        )?;
        let changed = after.differs(&before.sizes);
        if matches!(lands, Lands::Unchanged) {
            self.run
                .check(&format!("{step}: no panel moves"), false, changed)?;
        }
        self.changes += u64::from(changed);
        self.count(&step, &after)?;
        self.run.focused(&step, &handle, true)?;
        let up = format!("release {label} on {handle}");
        self.run.key_up(&up, key, mods)?;
        self.commits += u64::from(changed);
        let released = self.observe(&up)?;
        self.check_ranges(&up, &released)?;
        self.count(&up, &released)
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        let (grow, shrink) = self.arrows_along();
        let (step, large) = (self.p.step, self.p.large_step);
        for h in 0..self.p.handles.len() {
            let key = self.p.handles[h].key.clone();
            self.run.focus(&format!("focus {key}"), &key)?;
            let v = self.p.panes[h].initial;
            let moves = [
                (
                    "the arrow along, growing",
                    grow.clone(),
                    PLAIN,
                    Lands::At(v + step),
                ),
                (
                    "the arrow along, shrinking",
                    shrink.clone(),
                    PLAIN,
                    Lands::At(v),
                ),
                (
                    "Shift with the arrow, shrinking",
                    shrink.clone(),
                    SHIFT,
                    Lands::At(v - large),
                ),
                (
                    "Shift with the arrow, growing",
                    grow.clone(),
                    SHIFT,
                    Lands::At(v),
                ),
                ("Alt with the arrow", grow.clone(), ALT, Lands::Unchanged),
                ("Cmd with the arrow", grow.clone(), CMD, Lands::Unchanged),
                ("Ctrl with the arrow", grow.clone(), CTRL, Lands::Unchanged),
                ("Page Up", Key::PageUp, PLAIN, Lands::Unchanged),
                ("Page Down", Key::PageDown, PLAIN, Lands::Unchanged),
            ];
            for (label, k, mods, lands) in moves {
                self.press(h, label, k, mods, lands)?;
            }
            for k in self.arrows_across() {
                self.press(
                    h,
                    &format!("{k:?} across the group"),
                    k,
                    PLAIN,
                    Lands::Unchanged,
                )?;
            }
            self.held_key_commits_on_release_or_blur(h, grow.clone(), shrink.clone())?;
        }
        Ok(())
    }

    fn held_key_commits_on_release_or_blur(
        &mut self,
        h: usize,
        grow: Key,
        shrink: Key,
    ) -> Result<(), PatternError> {
        let key = self.p.handles[h].key.clone();
        let v = self.p.panes[h].initial;
        let twice = format!("the growing arrow twice on {key}");
        self.run.key(&twice, grow.clone(), PLAIN)?;
        self.run.key(&twice, grow.clone(), PLAIN)?;
        self.changes += 2;
        self.expect_value(&twice, h, v + 2.0 * self.p.step)?;
        let up = format!("release the held arrow on {key}");
        self.run.key_up(&up, grow, PLAIN)?;
        self.commits += 1;
        self.expect_value(&up, h, v + 2.0 * self.p.step)?;

        let back = format!("the shrinking arrow, then a blur, on {key}");
        self.run.key(&back, shrink.clone(), PLAIN)?;
        self.run.key(&back, shrink, PLAIN)?;
        self.changes += 2;
        self.run.focus(&back, &self.p.before_key)?;
        self.commits += 1;
        self.expect_value(&back, h, v)?;
        self.run.focus(&format!("focus {key}"), &key).map(drop)
    }

    fn expect_value(&mut self, step: &str, h: usize, expected: f64) -> Result<Seen, PatternError> {
        let seen = self.observe(step)?;
        let value = self.range(step, &seen, h)?[0];
        self.run.check(
            &format!("{step}: the value lands at {expected:.2}, read {value:.2}"),
            true,
            (value - expected).abs() <= seen.slack(),
        )?;
        self.check_ranges(step, &seen)?;
        self.count(step, &seen)?;
        Ok(seen)
    }

    fn act(
        &mut self,
        h: usize,
        label: &str,
        action: Ak,
        value: Option<f64>,
        lands: f64,
    ) -> Result<(), PatternError> {
        let key = self.p.handles[h].key.clone();
        let step = format!("AT {label} on {key}");
        self.run
            .rt
            .accessibility_action(&key, action, value.map(ActionData::NumericValue));
        self.run.rt.frame(super::FRAME);
        self.changes += 1;
        self.commits += 1;
        self.expect_value(&step, h, lands).map(drop)
    }

    fn assistive(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run.focus("focus the sentinel before", &before)?;
        let last = self.p.handles.len() - 1;
        let (step, large) = (self.p.step, self.p.large_step);
        let v0 = self.p.panes[0].initial;
        let vl = self.p.panes[last].initial;
        self.act(0, "Increment", Ak::Increment, None, v0 + step)?;
        self.act(0, "Decrement", Ak::Decrement, None, v0)?;
        self.act(last, "Decrement", Ak::Decrement, None, vl - step)?;
        let off_step = vl + large / 2.0 + step / 4.0;
        self.act(
            last,
            "SetValue off the step",
            Ak::SetValue,
            Some(off_step),
            off_step,
        )?;
        self.act(last, "SetValue back", Ak::SetValue, Some(vl), vl)?;
        self.run
            .focused("assistive technology moves no focus", &before, true)
    }

    fn handle_center(&mut self, step: &str, h: usize) -> Result<(f32, f32), PatternError> {
        let tree = self.run.settle(step)?;
        let node = self.run.keyed(step, &tree, &self.p.handles[h].key)?;
        Ok(middle(bounds(node)))
    }

    fn along(&self, (x, y): (f32, f32), shared: f64, percent: f64) -> (f32, f32) {
        let points = (percent / 100.0 * shared) as f32;
        match (self.vertical(), self.p.rtl) {
            (true, _) => (x, y + points),
            (false, false) => (x + points, y),
            (false, true) => (x - points, y),
        }
    }

    fn pointer_press(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(super::FRAME);
    }

    fn pointer_move(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_move(x, y);
        self.run.rt.frame(super::FRAME);
    }

    fn pointer_lift(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(super::FRAME);
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run.focus("focus the sentinel before", &before)?;
        let large = self.p.large_step;
        let mut handles = vec![0, self.p.handles.len() - 1];
        handles.dedup();
        for h in handles {
            let key = self.p.handles[h].key.clone();
            let seen = self.observe("before a drag")?;
            let (v, shared) = (seen.sizes[h], seen.shared_points);
            let at = self.handle_center("a press", h)?;
            self.pointer_press(at);
            let step = format!("a press on {key}");
            self.expect_value(&step, h, v)?;
            self.run.focused(&step, &before, false)?;
            let to = self.along(at, shared, large);
            self.pointer_move(to);
            self.changes += 1;
            self.expect_value(&format!("a drag of {key} by a large step"), h, v + large)?;
            self.pointer_lift(to);
            self.commits += 1;
            self.expect_value("the release commits", h, v + large)?;

            let at = self.handle_center("a press back", h)?;
            self.pointer_press(at);
            let to = self.along(at, shared, -large);
            self.pointer_move(to);
            self.pointer_lift(to);
            self.changes += 1;
            self.commits += 1;
            self.expect_value(&format!("a drag of {key} back"), h, v)?;

            for blur in [false, true] {
                let cancel = if blur { "a window blur" } else { "Escape" };
                let at = self.handle_center(cancel, h)?;
                self.pointer_press(at);
                let to = self.along(at, shared, -large);
                self.pointer_move(to);
                self.changes += 1;
                self.expect_value(&format!("a drag of {key} before {cancel}"), h, v - large)?;
                if blur {
                    self.run.blur_window(cancel)?;
                    self.run.rt.window_focus(true);
                } else {
                    self.run.key(cancel, Key::Escape, PLAIN)?;
                }
                self.pointer_lift(to);
                self.changes += 1;
                self.expect_value(
                    &format!("{cancel} puts back the sizes from before the press"),
                    h,
                    v,
                )?;
            }
        }
        self.double_click()
    }

    fn toggle_lands(&self, h: usize, s: &[f64]) -> ToggleLanding {
        let panels = &self.p.panes;
        let (before, after) = (&panels[h], &panels[h + 1]);
        let room_after = after.max - s[h + 1];
        let room_before = h
            .checked_sub(1)
            .map_or(f64::NEG_INFINITY, |i| panels[i].max - s[i]);
        let last = h + 2 == panels.len();
        let (value, every_panel_back) = match (before.collapsed, after.collapsed) {
            (Some(c), _) if room_after >= s[h] - c - 1e-9 => (Some(c), true),
            (Some(c), _) if room_before >= s[h] - c - 1e-9 => (Some(c), false),
            (None, Some(c)) if last && s[h] + s[h + 1] - c <= before.max + 1e-9 => {
                (Some(s[h] + s[h + 1] - c), true)
            }
            (None, Some(_)) if !last => (None, false),
            _ => (Some(s[h]), true),
        };
        ToggleLanding {
            value,
            every_panel_back,
        }
    }

    fn toggle_twice(
        &mut self,
        h: usize,
        what: &str,
        toggle: impl Fn(&mut Self, &str) -> Result<(), PatternError>,
    ) -> Result<(), PatternError> {
        let key = self.p.handles[h].key.clone();
        let start = self.observe(&format!("before {what} on {key}"))?.sizes;
        let landing = self.toggle_lands(h, &start);
        for (label, value) in [
            (what.to_owned(), landing.value),
            (format!("{what} again"), landing.value.map(|_| start[h])),
        ] {
            let step = format!("{label} on {key}");
            let before = self.observe(&step)?.sizes;
            toggle(self, &step)?;
            let seen = self.observe(&step)?;
            if let Some(v) = value {
                let read = self.range(&step, &seen, h)?[0];
                self.run.check(
                    &format!("{step}: the value lands at {v:.2}, read {read:.2}"),
                    true,
                    (read - v).abs() <= seen.slack(),
                )?;
            }
            self.check_ranges(&step, &seen)?;
            let changed = seen.differs(&before);
            self.changes += u64::from(changed);
            self.commits += u64::from(changed);
            self.count(&step, &seen)?;
        }
        if landing.every_panel_back {
            let seen = self.observe(&format!("{what} twice on {key}"))?;
            self.run.check(
                &format!("{what} twice on {key}: every panel is back"),
                false,
                seen.differs(&start),
            )?;
        }
        Ok(())
    }

    /// A double-click on a handle beside a collapsible panel collapses and restores it, as Enter
    /// does. On any other handle it puts the handle back where the layout started.
    fn double_click(&mut self) -> Result<(), PatternError> {
        for h in 0..self.p.handles.len() {
            let beside = [&self.p.panes[h], &self.p.panes[h + 1]];
            match beside.iter().any(|pane| pane.collapsed.is_some()) {
                true => {
                    self.toggle_twice(h, "a double-click", |c, step| c.double_click_on(step, h))?
                }
                false => self.reset(h)?,
            }
        }
        Ok(())
    }

    fn double_click_on(&mut self, step: &str, h: usize) -> Result<(), PatternError> {
        let interval = self.run.rt.double_click_interval;
        self.run.rt.frame(interval + super::FRAME);
        let at = self.handle_center(step, h)?;
        for _ in 0..2 {
            self.pointer_press(at);
            self.pointer_lift(at);
        }
        Ok(())
    }

    /// A step moves handle `h`, then a double-click puts it back where it started: the panels
    /// before it add up to their sizes at the start again, whichever of them gave way. A second
    /// double-click changes nothing.
    fn reset(&mut self, h: usize) -> Result<(), PatternError> {
        let key = self.p.handles[h].key.clone();
        let sizes = self.observe(&format!("before a step on {key}"))?.sizes;
        self.act(h, "Increment", Ak::Increment, None, sizes[h] + self.p.step)?;
        let started: f64 = self.p.panes[..=h].iter().map(|pane| pane.initial).sum();
        for (label, moves) in [("a double-click", true), ("a double-click again", false)] {
            let step = format!("{label} on {key} puts it back where the layout started");
            self.double_click_on(&step, h)?;
            self.changes += u64::from(moves);
            self.commits += u64::from(moves);
            let seen = self.observe(&step)?;
            let before: f64 = seen.sizes[..=h].iter().sum();
            self.run.check(
                &format!("{step}: the panels before it add up to {started:.2}, read {before:.2}"),
                true,
                (before - started).abs() <= seen.slack() * (h + 1) as f64,
            )?;
            self.check_ranges(&step, &seen)?;
            self.count(&step, &seen)?;
        }
        Ok(())
    }

    fn home_end_enter(&mut self) -> Result<(), PatternError> {
        let mut handles = vec![self.p.handles.len() - 1, 0];
        handles.dedup();
        for h in handles {
            let key = self.p.handles[h].key.clone();
            self.run.focus(&format!("focus {key}"), &key)?;
            self.toggle_twice(h, "Enter", |c, step| {
                c.run.key(step, Key::Enter, PLAIN)?;
                c.run.key_up(step, Key::Enter, PLAIN).map(drop)
            })?;
            for (label, k, end) in [("Home", Key::Home, 1), ("End", Key::End, 2)] {
                let seen = self.observe(&format!("before {label} on {key}"))?;
                let advertised = self.range(label, &seen, h)?[end];
                self.press(h, label, k, PLAIN, Lands::At(advertised))?;
            }
        }
        Ok(())
    }

    fn inert(&mut self) -> Result<(), PatternError> {
        for h in 0..self.p.handles.len() {
            let key = self.p.handles[h].key.clone();
            self.run.rt.accessibility_action(&key, Ak::Increment, None);
            self.run.rt.frame(super::FRAME);
            let shared = self.observe("a press on a disabled handle")?.shared_points;
            let at = self.handle_center("a press on a disabled handle", h)?;
            self.pointer_press(at);
            let to = self.along(at, shared, self.p.large_step);
            self.pointer_move(to);
            self.pointer_lift(to);
            let v = self.p.panes[h].initial;
            self.expect_value(&format!("AT Increment and a drag on disabled {key}"), h, v)?;
        }
        Ok(())
    }
}
