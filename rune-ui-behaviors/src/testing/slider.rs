use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::Value;
use rune::{Key, Mods, PhysicalKeyCode, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{ExpectedOrientation, PatternError, PatternReport, bounds, states};

const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const LOGO: Mods = Mods {
    logo: true,
    ..PLAIN
};

/// A slider between two focusable sentinels: each thumb a Tab stop, every arrow stepping by
/// one, Shift with an arrow and the Page keys by the large step, Home and End to the thumb's
/// own bounds, assistive technology's steps, a track press, a drag past the track, and a
/// cancel. Thumbs never come closer than the gap, so they never cross.
///
/// The fixture shows two counts in the tree, each as the name of an element: how often the
/// app's change callback ran and how often its commit callback ran. Build it with Full
/// Keyboard Access on and off: the pattern is the same.
///
/// The grid is `min + k × step` up to the last step at or below `max`, and the span a thumb's
/// centre travels runs from `min` to `max`. Each thumb is drawn with its centre where its value
/// falls on that span, and a press there gives that value. The fixture's thumbs start on the
/// grid, in order, at least the gap apart and sharing no value, and the grid has at least two
/// steps.
#[derive(Clone, Debug)]
pub struct SliderPattern {
    /// The track: the slider's named group.
    pub group_key: String,
    /// The group's accessible name.
    pub name: String,
    /// Focusable controls before and after the slider, in tree order.
    pub before_key: String,
    /// The control after the slider, where Tab out of it lands.
    pub after_key: String,
    /// In value order. Names are unique.
    pub thumbs: Vec<ExpectedThumb>,
    /// The lowest value, at the track's start.
    pub min: f64,
    /// The highest value, at the track's end. The grid may stop short of it.
    pub max: f64,
    /// The grid's step, which each thumb must read as its own.
    pub step: f64,
    /// Steps Shift with an arrow and the Page keys take.
    pub large_steps: u32,
    /// Steps neighbouring thumbs keep between them.
    pub gap_steps: u32,
    /// The track's axis, which each thumb must read as its `orientation`.
    pub orientation: ExpectedOrientation,
    /// The window lays out right to left: Left steps up on a horizontal slider.
    pub rtl: bool,
    /// The thumbs stay inside the track, as vercel's `thumbAlignment: "edge"`: a thumb's centre
    /// travels the track less one thumb's length, so at `min` its start edge meets the track's
    /// start and at `max` its end edge meets the track's end. Otherwise it travels the whole
    /// track, and half a thumb hangs past each end.
    pub thumbs_inside: bool,
    /// The thumbs read as disabled, offer no adjust actions and are no Tab stops, and neither
    /// assistive technology nor the pointer moves them.
    pub disabled: bool,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how often the app's commit callback ran.
    pub commits_key: String,
}

/// One thumb as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedThumb {
    /// The thumb's element, a `slider`.
    pub key: String,
    /// The thumb's accessible name.
    pub name: String,
    /// Its value at the start, on the grid.
    pub initial: f64,
    /// The fixture's own words for a value, as the thumb's value text should read.
    pub value_text: fn(f64) -> String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SliderPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = SliderCheck::new(rt, p)?;
    c.semantics("start")?;
    c.tab_order()?;
    if p.disabled {
        c.inert()?;
    } else {
        c.keys()?;
        c.assistive()?;
        c.pointer()?;
    }
    c.semantics("the end")?;
    let orientation = match p.orientation {
        ExpectedOrientation::Horizontal => "horizontal",
        ExpectedOrientation::Vertical => "vertical",
    };
    let step = "the end";
    let tree = c.run.settle(step)?;
    for thumb in &p.thumbs {
        let node = c.run.keyed(step, &tree, &thumb.key)?;
        let read = node["orientation"].as_str().unwrap_or_default().to_owned();
        c.run.check(
            &format!("{step}: {}'s orientation", thumb.key),
            orientation,
            &read,
        )?;
    }
    c.run.report.result()
}

#[derive(Clone, Copy, Default)]
struct TrackPress {
    thumb: usize,
    to: i64,
    at: (f32, f32),
}

/// A point on a rect's far edge is outside it for hit testing.
fn hit_inside([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    (x + 0.5..x + w - 0.5).contains(&px) && (y + 0.5..y + h - 0.5).contains(&py)
}

#[derive(Clone, Copy)]
enum To {
    By(i64),
    Lower,
    Upper,
}

struct SliderCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p SliderPattern,
    last_tick: i64,
    expected_ticks: Vec<i64>,
    changes: u64,
    commits: u64,
}

impl<'a, 'p, S: 'static> SliderCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p SliderPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let last = ((p.max - p.min) / p.step + 1e-9).floor() as i64;
        run.check("fixture: at least two steps", true, last >= 2)?;
        let mut names: Vec<_> = p.thumbs.iter().map(|t| &t.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique thumb names", p.thumbs.len(), names.len())?;
        let mut c = SliderCheck {
            run,
            p,
            last_tick: last,
            expected_ticks: Vec::new(),
            changes: 0,
            commits: 0,
        };
        c.expected_ticks = p.thumbs.iter().map(|t| c.tick(t.initial)).collect();
        let apart = c
            .expected_ticks
            .windows(2)
            .all(|w| w[1] - w[0] >= i64::from(p.gap_steps.max(1)));
        c.run.check(
            "fixture: thumbs start in order, the gap apart, sharing no value",
            true,
            apart && !c.expected_ticks.is_empty(),
        )?;
        let tree = c.run.settle("start")?;
        c.changes = c.run.presses("start", &tree, &p.changes_key)?;
        c.commits = c.run.presses("start", &tree, &p.commits_key)?;
        Ok(c)
    }

    fn tick(&self, value: f64) -> i64 {
        ((value - self.p.min) / self.p.step).round() as i64
    }

    fn value(&self, tick: i64) -> f64 {
        self.p.min + tick as f64 * self.p.step
    }

    fn on_grid(&self, value: f64) -> bool {
        (value - self.value(self.tick(value))).abs() <= 1e-9 * self.p.step.max(1.0)
    }

    fn bounds(&self, i: usize) -> (i64, i64) {
        let gap = i64::from(self.p.gap_steps);
        let lower = i
            .checked_sub(1)
            .map_or(0, |before| self.expected_ticks[before] + gap);
        let upper = self
            .expected_ticks
            .get(i + 1)
            .map_or(self.last_tick, |after| after - gap);
        (lower, upper)
    }

    fn target(&self, i: usize, to: To) -> i64 {
        let (lower, upper) = self.bounds(i);
        match to {
            To::By(steps) => (self.expected_ticks[i] + steps).clamp(lower, upper),
            To::Lower => lower,
            To::Upper => upper,
        }
    }

    fn moved(&mut self, i: usize, tick: i64, commit: bool) {
        if self.expected_ticks[i] != tick {
            self.expected_ticks[i] = tick;
            self.changes += 1;
            self.commits += u64::from(commit);
        }
    }

    fn expect(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.run.settle(step)?;
        let span = self.span(step, &tree)?;
        for i in 0..self.p.thumbs.len() {
            let thumb = &self.p.thumbs[i];
            let node = self.run.keyed(step, &tree, &thumb.key)?;
            let range: Vec<f64> = node["range"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            let text = node["value"].as_str().unwrap_or_default().to_owned();
            self.run
                .check(&format!("{step}: {}'s range", thumb.name), 4, range.len())?;
            let (lower, upper) = self.bounds(i);
            let observed = (
                self.tick(range[0]),
                self.tick(range[1]),
                self.tick(range[2]),
            );
            self.run.check(
                &format!(
                    "{step}: {}'s value, own min and own max, in steps",
                    thumb.name
                ),
                (self.expected_ticks[i], lower, upper),
                observed,
            )?;
            let on_grid = range[..3].iter().all(|&v| self.on_grid(v));
            self.run.check(
                &format!("{step}: {}'s numbers on the grid", thumb.name),
                true,
                on_grid,
            )?;
            self.run.check(
                &format!("{step}: {}'s step", thumb.name),
                self.p.step,
                range[3],
            )?;
            let words = (thumb.value_text)(self.value(self.expected_ticks[i]));
            self.run
                .check(&format!("{step}: {}'s value text", thumb.name), words, text)?;
            let [x, y, w, h] = bounds(node);
            let at = self.point(span, self.fraction(self.expected_ticks[i]));
            let (centre, place) = match self.p.orientation {
                ExpectedOrientation::Horizontal => (x + w / 2.0, at.0),
                ExpectedOrientation::Vertical => (y + h / 2.0, at.1),
            };
            self.run.check(
                &format!(
                    "{step}: {}'s centre drawn where its value falls, {place:.1}, read {centre:.1}",
                    thumb.name
                ),
                true,
                (centre - place).abs() <= 0.5,
            )?;
        }
        let changes = self.run.presses(step, &tree, &self.p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let commits = self.run.presses(step, &tree, &self.p.commits_key)?;
        self.run
            .check(&format!("{step}: commit callbacks"), self.commits, commits)?;
        Ok(tree)
    }

    fn semantics(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.expect(step)?;
        let group = self.run.keyed(step, &tree, &self.p.group_key)?;
        let named = (
            group["role"].as_str().unwrap_or_default().to_owned(),
            group["name"].as_str().unwrap_or_default().to_owned(),
        );
        self.run.check(
            &format!("{step}: the slider's group"),
            ("group".to_owned(), self.p.name.clone()),
            named,
        )?;
        for thumb in &self.p.thumbs {
            let node = self.run.keyed(step, &tree, &thumb.key)?;
            let actions: Vec<&str> = node["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let adjustable = ["increment", "decrement", "set-value"]
                .iter()
                .all(|a| actions.contains(a));
            let seen = (
                node["role"].as_str().unwrap_or_default().to_owned(),
                node["name"].as_str().unwrap_or_default().to_owned(),
                adjustable,
                states(node).contains(&"disabled"),
            );
            self.run.check(
                &format!(
                    "{step}: {}'s role, name, adjust actions and disabled",
                    thumb.name
                ),
                (
                    "slider".to_owned(),
                    thumb.name.clone(),
                    !self.p.disabled,
                    self.p.disabled,
                ),
                seen,
            )?;
        }
        Ok(())
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let stops: Vec<&str> = if self.p.disabled {
            Vec::new()
        } else {
            self.p.thumbs.iter().map(|t| t.key.as_str()).collect()
        };
        self.run
            .focus("focus the sentinel before", &self.p.before_key)?;
        for key in stops.iter().copied().chain([self.p.after_key.as_str()]) {
            let step = format!("Tab onto {key}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, key, true)?;
        }
        for key in stops
            .iter()
            .rev()
            .copied()
            .chain([self.p.before_key.as_str()])
        {
            let step = format!("Shift+Tab onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.run.focused(&step, key, true)?;
        }
        Ok(())
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let horizontal = self.p.orientation == ExpectedOrientation::Horizontal;
        let right = if horizontal && self.p.rtl { -1 } else { 1 };
        let large = i64::from(self.p.large_steps);
        let alt = Mods { alt: true, ..PLAIN };
        let mut thumbs = vec![0, self.p.thumbs.len() - 1];
        thumbs.dedup();
        for i in thumbs {
            let key = self.p.thumbs[i].key.clone();
            self.run.focus(&format!("focus {key}"), &key)?;
            for (label, k, mods, to, commits) in [
                ("Up", Key::Up, PLAIN, To::By(1), true),
                ("Down", Key::Down, PLAIN, To::By(-1), true),
                ("Right", Key::Right, PLAIN, To::By(right), true),
                ("Left", Key::Left, PLAIN, To::By(-right), true),
                ("Alt+Up", Key::Up, alt, To::By(1), true),
                ("Shift+Up", Key::Up, SHIFT, To::By(large), true),
                ("Shift+Left", Key::Left, SHIFT, To::By(-right * large), true),
                ("PageDown", Key::PageDown, PLAIN, To::By(-large), true),
                ("PageUp", Key::PageUp, PLAIN, To::By(large), true),
                ("Cmd+Up", Key::Up, CMD, To::By(0), false),
                ("Ctrl+Up", Key::Up, CTRL, To::By(0), false),
                ("Logo+Up", Key::Up, LOGO, To::By(0), false),
                ("Home", Key::Home, PLAIN, To::Lower, true),
                (
                    "Down at the lower bound",
                    Key::Down,
                    PLAIN,
                    To::By(-1),
                    true,
                ),
                ("End", Key::End, PLAIN, To::Upper, true),
                ("Up at the upper bound", Key::Up, PLAIN, To::By(1), true),
            ] {
                let step = format!("{label} on {key}");
                let before = self.expected_ticks[i];
                let next = self.target(i, to);
                self.run.key(&step, k.clone(), mods)?;
                self.moved(i, next, false);
                self.expect(&step)?;
                self.run.focused(&step, &key, true)?;
                let up_step = format!("release {label} on {key}");
                self.run.key_up(&up_step, k, mods)?;
                if commits && self.expected_ticks[i] != before {
                    self.commits += 1;
                }
                self.expect(&up_step)?;
                self.run.focused(&up_step, &key, true)?;
            }

            let (lower, upper) = self.bounds(i);
            if upper - lower >= 2 {
                let hold_start = format!("hold Down on {key}");
                let first = self.target(i, To::By(-1));
                self.run.physical_key(
                    &hold_start,
                    PhysicalKeyCode::ArrowDown,
                    Key::Down,
                    PLAIN,
                    true,
                    false,
                )?;
                self.moved(i, first, false);
                self.expect(&hold_start)?;

                let repeat_step = format!("repeat Down on {key}");
                let second = self.target(i, To::By(-1));
                self.run.physical_key(
                    &repeat_step,
                    PhysicalKeyCode::ArrowDown,
                    Key::Down,
                    PLAIN,
                    true,
                    true,
                )?;
                self.moved(i, second, false);
                self.expect(&repeat_step)?;

                let release_step = format!("release held Down on {key}");
                self.run.physical_key(
                    &release_step,
                    PhysicalKeyCode::ArrowDown,
                    Key::Down,
                    PLAIN,
                    false,
                    false,
                )?;
                self.commits += 1;
                self.expect(&release_step)?;
            }

            if upper - lower >= 1 {
                let (away_key, back_key, away_delta) = if self.expected_ticks[i] < upper {
                    (Key::Up, Key::Down, 1)
                } else {
                    (Key::Down, Key::Up, -1)
                };
                let away_step = format!("step away before returning on {key}");
                let away = self.target(i, To::By(away_delta));
                self.run.key(&away_step, away_key.clone(), PLAIN)?;
                self.moved(i, away, false);
                self.expect(&away_step)?;

                let back_step = format!("step back to start on {key}");
                let back = self.target(i, To::By(-away_delta));
                self.run.key(&back_step, back_key.clone(), PLAIN)?;
                self.moved(i, back, false);
                self.expect(&back_step)?;

                let release_step = format!("release after returning to start on {key}");
                self.run.key_up(&release_step, back_key, PLAIN)?;
                self.expect(&release_step)?;

                let blur_down = format!("step before blur on {key}");
                let moved = self.target(i, To::By(away_delta));
                self.run.key(&blur_down, away_key, PLAIN)?;
                self.moved(i, moved, false);
                self.expect(&blur_down)?;

                let blur_step = format!("blur {key} commits pending key step");
                self.run.focus(&blur_step, &self.p.before_key)?;
                self.commits += 1;
                self.expect(&blur_step)?;
            }
        }
        Ok(())
    }

    fn assistive(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run.focus("focus the sentinel before", &before)?;
        let n = self.p.thumbs.len();
        self.act(0, "Increment", Ak::Increment, None, To::By(1))?;
        self.act(n - 1, "Decrement", Ak::Decrement, None, To::By(-1))?;
        let (lower, upper) = self.bounds(0);
        let t = self.expected_ticks[0];
        let steps = if upper - t >= 3 {
            3.4
        } else if t - lower >= 3 {
            -3.4
        } else {
            0.0
        };
        if steps != 0.0 {
            let target = self.value(t) + steps * self.p.step;
            let to = To::By(steps.round() as i64);
            self.act(
                0,
                "SetValue three steps off the grid",
                Ak::SetValue,
                Some(target),
                to,
            )?;
        }
        let (lower, _) = self.bounds(0);
        let t = self.expected_ticks[0];
        if t - lower >= 2 {
            let target = self.value(t) - 1.5 * self.p.step;
            self.act(
                0,
                "SetValue halfway between two steps",
                Ak::SetValue,
                Some(target),
                To::By(-1),
            )?;
        }
        let beyond = self.p.max + 10.0 * self.p.step;
        self.act(
            0,
            "SetValue past the bounds",
            Ak::SetValue,
            Some(beyond),
            To::Upper,
        )?;
        self.run
            .focused("assistive technology moves no focus", &before, true)
    }

    fn act(
        &mut self,
        i: usize,
        label: &str,
        action: Ak,
        value: Option<f64>,
        to: To,
    ) -> Result<(), PatternError> {
        let key = self.p.thumbs[i].key.clone();
        let step = format!("AT {label} on {key}");
        let next = self.target(i, to);
        let data = value.map(ActionData::NumericValue);
        self.run.rt.accessibility_action(&key, action, data);
        self.run.rt.frame(super::FRAME);
        self.moved(i, next, true);
        self.expect(&step).map(drop)
    }

    fn track(&mut self, step: &str) -> Result<[f32; 4], PatternError> {
        let tree = self.run.settle(step)?;
        self.span(step, &tree)
    }

    /// The span a thumb's centre travels, as a rect on the track: the whole track, or with
    /// [`SliderPattern::thumbs_inside`] the track less half a thumb's drawn length at each end,
    /// which is no length on a track no longer than a thumb.
    fn span(&mut self, step: &str, tree: &Value) -> Result<[f32; 4], PatternError> {
        let p = self.p;
        let [x, y, w, h] = bounds(self.run.keyed(step, tree, &p.group_key)?);
        if !p.thumbs_inside {
            return Ok([x, y, w, h]);
        }
        let [_, _, thumb_w, thumb_h] = bounds(self.run.keyed(step, tree, &p.thumbs[0].key)?);
        Ok(match p.orientation {
            ExpectedOrientation::Horizontal => [x + thumb_w / 2.0, y, (w - thumb_w).max(0.0), h],
            ExpectedOrientation::Vertical => [x, y + thumb_h / 2.0, w, (h - thumb_h).max(0.0)],
        })
    }

    fn point(&self, track: [f32; 4], fraction: f64) -> (f32, f32) {
        let f = fraction as f32;
        let [x, y, w, h] = track;
        match self.p.orientation {
            ExpectedOrientation::Horizontal if self.p.rtl => (x + (1.0 - f) * w, y + h / 2.0),
            ExpectedOrientation::Horizontal => (x + f * w, y + h / 2.0),
            ExpectedOrientation::Vertical => (x + w / 2.0, y + (1.0 - f) * h),
        }
    }

    fn fraction(&self, tick: i64) -> f64 {
        (self.value(tick) - self.p.min) / (self.p.max - self.p.min)
    }

    fn nearest(&self, tick: i64) -> usize {
        let distance =
            |i: usize| (self.fraction(self.expected_ticks[i]) - self.fraction(tick)).abs();
        (1..self.expected_ticks.len()).fold(0, |best, i| {
            if distance(i) < distance(best) {
                i
            } else {
                best
            }
        })
    }

    fn track_press(&mut self, track: [f32; 4], step: &str) -> Result<TrackPress, PatternError> {
        let tree = self.run.settle(step)?;
        let mut boxes = Vec::new();
        for thumb in &self.p.thumbs {
            boxes.push(bounds(self.run.keyed(step, &tree, &thumb.key)?));
        }
        let stride = usize::try_from(self.last_tick / 500).unwrap_or(1).max(1);
        let found = (0..=self.last_tick).step_by(stride).find_map(|k| {
            let at = self.point(track, self.fraction(k));
            let inside = hit_inside(track, at);
            let clear = boxes.iter().all(|[x, y, w, h]| {
                !((x - 1.0..=x + w + 1.0).contains(&at.0)
                    && (y - 1.0..=y + h + 1.0).contains(&at.1))
            });
            let i = self.nearest(k);
            let (lower, upper) = self.bounds(i);
            let to = k.clamp(lower, upper);
            (inside && clear && to != self.expected_ticks[i]).then_some(TrackPress {
                thumb: i,
                to,
                at,
            })
        });
        self.run.check(
            &format!("{step}: fixture: a point on the track clear of every thumb moves one"),
            true,
            found.is_some(),
        )?;
        Ok(found.unwrap_or_default())
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let track = self.track("the track")?;
        let travel = match self.p.orientation {
            ExpectedOrientation::Horizontal => track[2],
            ExpectedOrientation::Vertical => track[3],
        };
        if travel <= 0.0 {
            return self.no_travel(track);
        }
        let TrackPress {
            thumb: i,
            to: tick,
            at,
        } = self.track_press(track, "a track press")?;
        let key = self.p.thumbs[i].key.clone();
        let step = format!("a track press moves the nearest thumb, {key}, there");
        self.press(at);
        self.moved(i, tick, false);
        self.expect(&step)?;
        self.run.focused(&step, &key, false)?;
        self.release(at);
        self.commits += 1;
        self.expect("the release commits")?;

        let key = self.p.thumbs[0].key.clone();
        self.run.focus(&format!("focus {key}"), &key)?;
        self.run.key("Home before a thumb drag", Key::Home, PLAIN)?;
        self.run
            .key_up("release Home before a thumb drag", Key::Home, PLAIN)?;
        let lower = self.target(0, To::Lower);
        self.moved(0, lower, true);
        let tree = self.expect("Home before a thumb drag")?;
        let thumb = bounds(self.run.keyed("a thumb press", &tree, &key)?);
        let center = (thumb[0] + thumb[2] / 2.0, thumb[1] + thumb[3] / 2.0);
        self.press(center);
        let step = format!("a press on {key} moves nothing");
        self.expect(&step)?;
        self.run.focused(&step, &key, false)?;
        let toward_max = self.point(track, 40.0);
        let toward_min = self.point(track, -40.0);
        for (far, to, step) in [
            (
                toward_max,
                To::Upper,
                "a drag far past the max end stops short of the next thumb",
            ),
            (
                toward_min,
                To::Lower,
                "a drag far past the min end and the window stops at a bound",
            ),
            (toward_max, To::Upper, "a drag back past the max end"),
        ] {
            self.drag(far);
            let next = self.target(0, to);
            self.moved(0, next, false);
            self.expect(step)?;
        }
        self.release(toward_max);
        self.commits += u64::from(self.expected_ticks[0] != lower);
        self.expect("the release commits a moved thumb")?;

        for blur in [false, true] {
            let cancel = if blur { "a window blur" } else { "Escape" };
            let before = self.expected_ticks.clone();
            let TrackPress {
                thumb: i,
                to: tick,
                at,
            } = self.track_press(track, &format!("a track press before {cancel}"))?;
            self.press(at);
            self.moved(i, tick, false);
            let away = self.target(i, To::Lower);
            self.drag(self.point(track, self.fraction(away)));
            self.moved(i, away, false);
            self.expect(&format!("a drag before {cancel}"))?;
            if blur {
                self.run.blur_window(cancel)?;
                self.run.rt.window_focus(true);
            } else {
                self.run.key(cancel, Key::Escape, PLAIN)?;
            }
            self.release(at);
            if self.expected_ticks != before {
                self.expected_ticks = before;
                self.changes += 1;
            }
            self.expect(&format!(
                "{cancel} puts back the values from before the press"
            ))?;
        }
        Ok(())
    }

    /// Thumbs kept inside a track no longer than a thumb have no travel: a press and a drag on
    /// the track leave every value as it was.
    fn no_travel(&mut self, track: [f32; 4]) -> Result<(), PatternError> {
        let at = self.point(track, 0.5);
        let far = (at.0 + 40.0, at.1 - 40.0);
        self.press(at);
        self.drag(far);
        self.release(far);
        self.expect("a press and drag on a track with no travel moves nothing")
            .map(drop)
    }

    fn inert(&mut self) -> Result<(), PatternError> {
        for thumb in &self.p.thumbs {
            self.run
                .rt
                .accessibility_action(&thumb.key, Ak::Increment, None);
            self.run.rt.frame(super::FRAME);
        }
        self.expect("AT Increment on a disabled slider")?;
        let track = self.track("the track")?;
        let at = self.point(track, 0.9);
        self.press(at);
        self.drag(self.point(track, 0.1));
        self.release(self.point(track, 0.1));
        self.expect("a press and drag on a disabled slider")
            .map(drop)
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(super::FRAME);
    }

    fn drag(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_move(x, y);
        self.run.rt.frame(super::FRAME);
    }

    fn release(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(super::FRAME);
    }
}
