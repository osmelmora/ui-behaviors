use rune::accesskit::Action as Ak;
use rune::{Key, Mods, Runtime};
use serde_json::Value;

use super::moving::{js_number, js_round};
use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, MissingSemantics, PatternError, PatternReport, actions, states};

const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const LOGO: Mods = Mods {
    logo: true,
    ..PLAIN
};

const TRACK_PRESS: &str = "track-press";
const DRAG: &str = "drag";
const STEP_KEY: &str = "step-key";

/// A value in two dimensions picked on a surface, between two focusable sentinels, by vercel's
/// `createArea` and its `area` and `area color` docs specs. The check drives the arrows, Shift
/// with them, the Page keys, Home and End, keys with Alt, ⌘, Control or the logo key,
/// assistive technology's Increment and Decrement, a press on the surface and on the thumb, a
/// drag past each edge, Escape and a window blur during a drag, a disabled area, an area
/// disabled during a drag and a change the app refuses. The Page keys, Home and End take the
/// value to each bound, so the number of keys doesn't grow with the axes' steps.
///
/// After every step it reads the thumb's role, name, number, bounds, value text, actions and
/// disabled state, where its middle sits on the surface, the value the app holds, every commit
/// the app heard with its reason, and focus with its ring. After every key on the thumb it reads
/// whether the key reached the app, as only a key with a modifier or a key on a disabled area
/// does. The thumb's role description, vercel's "2D slider", ends the run in
/// `UnsupportedSemantics` listing `RoleDescription`.
///
/// Its expectations come from its own copy of vercel's arithmetic. A change lands on each axis's
/// grid from `min` by `step`, the nearest step, the greater of two as near, up to the last step at
/// or below `max`, written with as many decimals as `min` and `step` have. A press reads x from
/// the surface's left edge, or its right edge right to left, and y from its bottom edge. The
/// default value text is each axis's label and its share of the axis times 100, rounded half up,
/// as in "Warmth 30%, Energy 70%".
///
/// The fixture shows the value the app holds, every commit it heard and how many keys reached it
/// in the tree, as the names of three elements. Only a change the app takes changes the value.
/// The app takes every change while its refusal is off ([`refuse_key`](Self::refuse_key)).
#[derive(Clone, Debug)]
pub struct AreaPattern {
    /// The surface the app draws, a keyed element the thumb sits on.
    pub surface_key: String,
    /// The thumb, a `slider` and a Tab stop.
    pub thumb_key: String,
    /// The thumb's accessible name.
    pub name: String,
    /// A focusable control before the area, in tree order.
    pub before_key: String,
    /// The focusable control after the area, where Tab out of the thumb lands.
    pub after_key: String,
    /// The x axis, left to right, whose bounds and value the thumb reads as a slider's.
    pub x: ExpectedAreaAxis,
    /// The y axis, bottom to top.
    pub y: ExpectedAreaAxis,
    /// The value the app holds at the start, on both grids and at least one step inside each
    /// bound.
    pub initial: (f64, f64),
    /// The fixture's own words for a value `(x, y)`, as the thumb's value text should read, or
    /// `None` for vercel's default.
    pub value_text: Option<fn(f64, f64) -> String>,
    /// The window lays out right to left, so x runs from the surface's right edge, and Left
    /// steps it up.
    pub rtl: bool,
    /// Named by the value the app holds, x and y as JavaScript writes numbers, joined by `", "`,
    /// as in `"30, 70"`.
    pub value_key: String,
    /// Named by every commit the app heard, in order, joined by `"; "`, each the value as
    /// [`value_key`](Self::value_key) writes it, a space and vercel's reason in parentheses, as
    /// in `"75, 25 (track-press); 75, 26 (step-key)"`. Empty before the first.
    pub commits_key: String,
    /// Named by how many keys reached the app's key handler around the area.
    pub app_keys_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// change, and a second Click turns it off.
    pub refuse_key: String,
    /// A control, outside that Tab order, whose assistive Click disables the area, and a second
    /// Click enables it.
    pub disable_key: String,
}

/// One axis's bounds, step and label.
#[derive(Clone, Debug)]
pub struct ExpectedAreaAxis {
    /// The value at the surface's left edge, or bottom edge for y.
    pub min: f64,
    /// The value at the opposite edge. Above `min`.
    pub max: f64,
    /// The grid's step, above 0, with at least 20 steps from `min` to `max`.
    pub step: f64,
    /// The axis's name in the default value text, `None` for "X" or "Y".
    pub label: Option<String>,
}

impl ExpectedAreaAxis {
    fn steps(&self, distance: f64) -> f64 {
        format!("{:.14e}", distance / self.step)
            .parse()
            .unwrap_or(f64::NAN)
    }

    fn last(&self) -> i64 {
        self.steps(self.max - self.min).floor() as i64
    }

    fn decimals(v: f64) -> i32 {
        let written = js_number(v);
        let (mantissa, exponent) = match written.split_once('e') {
            Some((m, e)) => (m, e.parse().unwrap_or(0)),
            None => (written.as_str(), 0),
        };
        let after = mantissa.split_once('.').map_or(0, |(_, d)| d.len() as i32);
        (after - exponent).max(0)
    }

    fn value(&self, tick: i64) -> f64 {
        let decimals = Self::decimals(self.step).max(Self::decimals(self.min)) as usize;
        let raw = self.min + tick as f64 * self.step;
        format!("{raw:.decimals$}").parse().unwrap_or(raw)
    }

    fn tick(&self, v: f64) -> i64 {
        (js_round(self.steps(v - self.min)) as i64).clamp(0, self.last())
    }

    fn fraction(&self, tick: i64) -> f64 {
        (self.value(tick) - self.min) / (self.max - self.min)
    }

    fn under(&self, fraction: f64) -> i64 {
        self.tick(self.min + fraction.clamp(0.0, 1.0) * (self.max - self.min))
    }
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &AreaPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = AreaCheck::new(rt, p)?;
    c.expect("start")?;
    c.run
        .missing(&p.thumb_key, MissingSemantics::RoleDescription, "2D slider");
    c.tab_order("start")?;
    c.keys()?;
    c.assistive()?;
    c.presses()?;
    c.drag_past_the_edges()?;
    c.drag_ended()?;
    c.disabled()?;
    c.disabled_mid_drag()?;
    c.refused()?;
    c.run.report.result()
}

#[derive(Clone, Copy)]
enum End {
    Escape,
    WindowBlur,
}

struct AreaCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p AreaPattern,
    at: [i64; 2],
    commits: Vec<String>,
    disabled: bool,
    focus: Option<(String, bool)>,
}

impl<'a, 'p, S: 'static> AreaCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p AreaPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        for (name, axis, start) in [("x", &p.x, p.initial.0), ("y", &p.y, p.initial.1)] {
            run.check(
                &format!("fixture: {name} runs up by a step above 0, with at least 20 steps"),
                true,
                axis.max > axis.min && axis.step > 0.0 && axis.last() >= 20,
            )?;
            let tick = axis.tick(start);
            run.check(
                &format!("fixture: {name} starts on its grid, a step inside each bound"),
                (true, true),
                (axis.value(tick) == start, 0 < tick && tick < axis.last()),
            )?;
        }
        Ok(AreaCheck {
            run,
            p,
            at: [p.x.tick(p.initial.0), p.y.tick(p.initial.1)],
            commits: Vec::new(),
            disabled: false,
            focus: None,
        })
    }

    fn values(&self) -> (f64, f64) {
        (self.p.x.value(self.at[0]), self.p.y.value(self.at[1]))
    }

    fn written(&self) -> String {
        let (x, y) = self.values();
        format!("{}, {}", js_number(x), js_number(y))
    }

    fn text(&self) -> String {
        let (x, y) = self.values();
        if let Some(words) = self.p.value_text {
            return words(x, y);
        }
        let share =
            |axis: &ExpectedAreaAxis, tick: i64| js_number(js_round(axis.fraction(tick) * 100.0));
        let label = |axis: &ExpectedAreaAxis, default: &str| {
            axis.label.clone().unwrap_or_else(|| default.to_owned())
        };
        format!(
            "{} {}%, {} {}%",
            label(&self.p.x, "X"),
            share(&self.p.x, self.at[0]),
            label(&self.p.y, "Y"),
            share(&self.p.y, self.at[1]),
        )
    }

    fn app_takes(&mut self, to: [i64; 2]) -> bool {
        let changed = to != self.at;
        self.at = to;
        changed
    }

    fn committed(&mut self, reason: &str) {
        let entry = format!("{} ({reason})", self.written());
        self.commits.push(entry);
    }

    fn rect(&mut self, step: &str, key: &str) -> Result<[f32; 4], PatternError> {
        let rects: Vec<[f32; 4]> = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.run
            .check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        Ok(rects[0])
    }

    fn place(&self, [x, y, w, h]: [f32; 4], at: [i64; 2]) -> (f32, f32) {
        let fx = self.p.x.fraction(at[0]) as f32;
        let fy = self.p.y.fraction(at[1]) as f32;
        let across = if self.p.rtl { 1.0 - fx } else { fx };
        (x + across * w, y + (1.0 - fy) * h)
    }

    fn under(&self, [x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> [i64; 2] {
        let mut fx = f64::from((px - x) / w);
        if self.p.rtl {
            fx = 1.0 - fx;
        }
        let fy = 1.0 - f64::from((py - y) / h);
        [self.p.x.under(fx), self.p.y.under(fy)]
    }

    fn expect(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.run.settle(step)?;
        let p = self.p;
        let node = self.run.keyed(step, &tree, &p.thumb_key)?;
        let range: Vec<f64> = (node["range"].as_array().into_iter().flatten())
            .take(3)
            .filter_map(Value::as_f64)
            .collect();
        let offers: Vec<String> = actions(node).into_iter().map(str::to_owned).collect();
        let seen = (
            node["role"].as_str().unwrap_or_default().to_owned(),
            node["name"].as_str().unwrap_or_default().to_owned(),
            range,
            node["value"].as_str().unwrap_or_default().to_owned(),
            offers,
            states(node).contains(&"disabled"),
        );
        let (x, _) = self.values();
        let offered: &[&str] = match self.disabled {
            true => &["focus"],
            false => &["focus", "increment", "decrement"],
        };
        self.run.check(
            &format!(
                "{step}: the thumb's role, name, number with x's bounds, value text, actions and \
                 disabled state"
            ),
            (
                "slider".to_owned(),
                p.name.clone(),
                vec![x, p.x.min, p.x.max],
                self.text(),
                offered.iter().map(|a| (*a).to_owned()).collect(),
                self.disabled,
            ),
            seen,
        )?;
        let surface = self.rect(step, &p.surface_key)?;
        let [tx, ty, tw, th] = self.rect(step, &p.thumb_key)?;
        let (cx, cy) = self.place(surface, self.at);
        let middle = (tx + tw / 2.0, ty + th / 2.0);
        self.run.check(
            &format!("{step}: the thumb's middle on the value's place, within half a point"),
            true,
            (middle.0 - cx).abs() <= 0.5 && (middle.1 - cy).abs() <= 0.5,
        )?;
        let held = self.run.keyed(step, &tree, &p.value_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.run.check(
            &format!("{step}: the value the app holds"),
            self.written(),
            held,
        )?;
        let heard = self.run.keyed(step, &tree, &p.commits_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.run.check(
            &format!("{step}: the commits the app heard"),
            self.commits.join("; "),
            heard,
        )?;
        match self.focus.clone() {
            Some((key, ring)) => self.run.focused(step, &key, ring)?,
            None => self.run.nothing_focused(step)?,
        }
        Ok(tree)
    }

    fn focus_on(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        self.run.focus(step, key)?;
        self.focus = Some((key.to_owned(), true));
        self.expect(step).map(drop)
    }

    fn tab_order(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        let stops: &[&str] = match self.disabled {
            true => &[],
            false => &[&p.thumb_key],
        };
        self.focus_on(&format!("{step}: focus the sentinel before"), &p.before_key)?;
        for key in stops.iter().copied().chain([p.after_key.as_str()]) {
            let step = format!("{step}: Tab onto {key}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.focus = Some((key.to_owned(), true));
            self.expect(&step)?;
        }
        for key in stops.iter().rev().copied().chain([p.before_key.as_str()]) {
            let step = format!("{step}: Shift+Tab onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.focus = Some((key.to_owned(), true));
            self.expect(&step)?;
        }
        Ok(())
    }

    fn key(&mut self, label: &str, key: Key, mods: Mods, to: [i64; 2]) -> Result<(), PatternError> {
        let step = format!("{label} on the thumb");
        let before = self.app_keys(&step)?;
        self.run.key(&step, key, mods)?;
        if self.app_takes(to) {
            self.committed(STEP_KEY);
        }
        let modified = mods.alt || mods.cmd || mods.ctrl || mods.logo;
        if !modified && let Some((_, ring)) = &mut self.focus {
            *ring = true;
        }
        self.expect(&step)?;
        let after = self.app_keys(&step)?;
        let passed = u64::from(modified || self.disabled);
        self.run.check(
            &format!("{step}: the keys that reached the app"),
            before + passed,
            after,
        )
    }

    fn app_keys(&mut self, step: &str) -> Result<u64, PatternError> {
        // Rune runs the view again after a key only when a handler took it, and the keys counted
        // here are the ones no handler took.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn by(&self, axis: usize, delta: f64) -> [i64; 2] {
        let mut to = self.at;
        let a = if axis == 0 { &self.p.x } else { &self.p.y };
        to[axis] = a.tick(a.value(self.at[axis]) + delta);
        to
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus_on("focus the thumb", &p.thumb_key)?;
        let right = if p.rtl { -1.0 } else { 1.0 };
        let (sx, sy) = (p.x.step, p.y.step);
        let page = (p.y.max - p.y.min) / 10.0;
        let steps: [(&str, Key, Mods, usize, f64); 10] = [
            ("Right", Key::Right, PLAIN, 0, right * sx),
            ("Left", Key::Left, PLAIN, 0, -right * sx),
            ("Up", Key::Up, PLAIN, 1, sy),
            ("Down", Key::Down, PLAIN, 1, -sy),
            ("Shift+Right", Key::Right, SHIFT, 0, right * 10.0 * sx),
            ("Shift+Left", Key::Left, SHIFT, 0, -right * 10.0 * sx),
            ("Shift+Up", Key::Up, SHIFT, 1, 10.0 * sy),
            ("PageUp", Key::PageUp, PLAIN, 1, page),
            ("PageDown", Key::PageDown, PLAIN, 1, -page),
            ("Shift+Down", Key::Down, SHIFT, 1, -10.0 * sy),
        ];
        for (label, key, mods, axis, delta) in steps {
            let to = self.by(axis, delta);
            self.key(label, key, mods, to)?;
        }
        for (label, key, mods) in [
            ("Alt+Right", Key::Right, ALT),
            ("Cmd+Up", Key::Up, CMD),
            ("Ctrl+Left", Key::Left, CTRL),
            ("Logo+Down", Key::Down, LOGO),
            ("Alt+Home", Key::Home, ALT),
            ("Cmd+PageUp", Key::PageUp, CMD),
        ] {
            let to = self.at;
            self.key(label, key, mods, to)?;
        }
        let (toward_min, toward_max) = match p.rtl {
            true => (Key::Right, Key::Left),
            false => (Key::Left, Key::Right),
        };
        let home = [0, self.at[1]];
        self.key("Home", Key::Home, PLAIN, home)?;
        self.key("Home at x's min", Key::Home, PLAIN, home)?;
        let min = toward_min.clone();
        self.key("the arrow toward x's min at its min", min, PLAIN, home)?;
        let end = [p.x.last(), self.at[1]];
        self.key("End", Key::End, PLAIN, end)?;
        self.key("End at x's max", Key::End, PLAIN, end)?;
        let max = toward_max;
        self.key("the arrow toward x's max at its max", max, PLAIN, end)?;
        while self.at[1] < p.y.last() {
            let to = self.by(1, page);
            self.key("PageUp toward y's max", Key::PageUp, PLAIN, to)?;
        }
        let top = self.at;
        self.key("PageUp at y's max", Key::PageUp, PLAIN, top)?;
        self.key("Up at y's max", Key::Up, PLAIN, top)?;
        let below = self.by(1, -sy);
        self.key("Down from y's max", Key::Down, PLAIN, below)?;
        self.key("Shift+Up a step below y's max", Key::Up, SHIFT, top)?;
        while self.at[1] > 0 {
            let to = self.by(1, -page);
            self.key("PageDown toward y's min", Key::PageDown, PLAIN, to)?;
        }
        let bottom = self.at;
        self.key("PageDown at y's min", Key::PageDown, PLAIN, bottom)?;
        self.key("Down at y's min", Key::Down, PLAIN, bottom)?;
        let above = self.by(1, sy);
        self.key("Up from y's min", Key::Up, PLAIN, above)?;
        self.key("Shift+Down a step above y's min", Key::Down, SHIFT, bottom)?;
        let inside = self.by(0, -sx);
        self.key("the arrow toward x's min", toward_min, PLAIN, inside)?;
        let inside = self.by(1, sy);
        self.key("Up into the area", Key::Up, PLAIN, inside)
    }

    fn act(&mut self, label: &str, action: Ak, to: [i64; 2]) -> Result<(), PatternError> {
        let step = format!("assistive {label} on the thumb");
        let key = self.p.thumb_key.clone();
        self.run.rt.accessibility_action(&key, action, None);
        self.run.rt.frame(FRAME);
        if self.app_takes(to) {
            self.committed(STEP_KEY);
        }
        self.expect(&step).map(drop)
    }

    fn assistive(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus_on("focus the sentinel before", &p.before_key)?;
        let up = self.by(0, p.x.step);
        self.act(
            "Increment, which steps x and moves no focus",
            Ak::Increment,
            up,
        )?;
        let down = self.by(0, -p.x.step);
        self.act("Decrement", Ak::Decrement, down)
    }

    fn click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let done = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: whether {key} takes it"), true, done)?;
        self.run.rt.frame(FRAME);
        Ok(())
    }

    fn press(&mut self, step: &str, (x, y): (f32, f32)) -> Result<(), PatternError> {
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(FRAME);
        if let Some((_, ring)) = &mut self.focus {
            *ring = false;
        }
        self.expect(step).map(drop)
    }

    fn pointer_to(&mut self, step: &str, (x, y): (f32, f32)) -> Result<(), PatternError> {
        self.run.rt.pointer_move(x, y);
        self.run.rt.frame(FRAME);
        self.expect(step).map(drop)
    }

    fn release(&mut self, step: &str, (x, y): (f32, f32)) -> Result<(), PatternError> {
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(FRAME);
        self.expect(step).map(drop)
    }

    fn point_off_thumb(&mut self, step: &str, to: [i64; 2]) -> Result<(f32, f32), PatternError> {
        let p = self.p;
        let surface = self.rect(step, &p.surface_key)?;
        let [tx, ty, tw, th] = self.rect(step, &p.thumb_key)?;
        let at = self.place(surface, to);
        let on_thumb = (tx - 1.0..=tx + tw + 1.0).contains(&at.0)
            && (ty - 1.0..=ty + th + 1.0).contains(&at.1);
        self.run.check(
            &format!("{step}: fixture: the point for the value is clear of the thumb"),
            false,
            on_thumb,
        )?;
        Ok(at)
    }

    fn far_quarter(&self) -> [i64; 2] {
        let quarter = |last: i64, at: i64| match at * 2 < last {
            true => last * 3 / 4,
            false => last / 4,
        };
        [
            quarter(self.p.x.last(), self.at[0]),
            quarter(self.p.y.last(), self.at[1]),
        ]
    }

    fn presses(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let to = self.far_quarter();
        let step = "a press on the surface jumps the value under it and focuses the thumb";
        let at = self.point_off_thumb(step, to)?;
        self.app_takes(to);
        self.focus = Some((p.thumb_key.clone(), false));
        self.press(step, at)?;
        self.committed(TRACK_PRESS);
        self.release("its release commits it, naming the press", at)?;

        let step = "a press on the middle of the thumb";
        let [tx, ty, tw, th] = self.rect(step, &p.thumb_key)?;
        let middle = (tx + tw / 2.0, ty + th / 2.0);
        self.press(&format!("{step} changes nothing"), middle)?;
        self.committed(TRACK_PRESS);
        self.release(
            "its release commits the value it found, naming the press",
            middle,
        )
    }

    fn drag_past_the_edges(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let to = self.far_quarter();
        let step = "a press before a drag past the edges";
        let at = self.point_off_thumb(step, to)?;
        self.app_takes(to);
        self.press(step, at)?;
        let surface = self.rect(step, &p.surface_key)?;
        let [x, y, w, h] = surface;
        let corners = [
            ("past the top right corner", (x + w + 40.0, y - 40.0)),
            ("past the bottom left corner", (x - 40.0, y + h + 40.0)),
            ("past the bottom right corner", (x + w + 40.0, y + h + 40.0)),
        ];
        for (label, point) in corners {
            let next = self.under(surface, point);
            self.app_takes(next);
            self.pointer_to(&format!("a drag {label} holds each axis at a bound"), point)?;
        }
        let back = self.under(surface, at);
        self.app_takes(back);
        self.pointer_to("a drag back to the press", at)?;
        self.committed(DRAG);
        self.release("the release commits, naming the drag", at)
    }

    fn drag_ended(&mut self) -> Result<(), PatternError> {
        for end in [End::Escape, End::WindowBlur] {
            let label = match end {
                End::Escape => "Escape",
                End::WindowBlur => "a window blur",
            };
            let p = self.p;
            let from = self.far_quarter();
            let step = format!("a press before {label}");
            let at = self.point_off_thumb(&step, from)?;
            self.app_takes(from);
            self.press(&step, at)?;
            let to = self.far_quarter();
            let surface = self.rect(&step, &p.surface_key)?;
            let point = self.place(surface, to);
            self.app_takes(to);
            self.pointer_to(&format!("a drag before {label}"), point)?;
            match end {
                End::Escape => {
                    self.run.key(label, Key::Escape, PLAIN)?;
                }
                End::WindowBlur => {
                    self.run.blur_window(label)?;
                    self.run.rt.window_focus(true);
                    self.run.rt.frame(FRAME);
                }
            }
            self.committed(DRAG);
            self.expect(&format!("{label} ends the drag and commits where it was"))?;
            self.pointer_to(&format!("a move after {label} changes nothing"), at)?;
            self.release(&format!("a release after {label} commits nothing"), at)?;
        }
        Ok(())
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.click("disable the area", &p.disable_key)?;
        self.disabled = true;
        self.expect("a disabled area keeps focus on its thumb")?;
        self.tab_order("disabled")?;
        let step = "a disabled area";
        let to = self.far_quarter();
        let at = self.point_off_thumb(step, to)?;
        self.focus = None;
        self.press(
            "a press on a disabled surface moves nothing and takes focus away",
            at,
        )?;
        let surface = self.rect(step, &p.surface_key)?;
        let elsewhere = self.place(surface, self.far_quarter());
        self.pointer_to("a drag on a disabled surface moves nothing", elsewhere)?;
        self.release("its release commits nothing", elsewhere)?;
        let [tx, ty, tw, th] = self.rect(step, &p.thumb_key)?;
        let middle = (tx + tw / 2.0, ty + th / 2.0);
        self.focus = Some((p.thumb_key.clone(), false));
        self.press(
            "a press on a disabled thumb focuses it and moves nothing",
            middle,
        )?;
        self.release("its release commits nothing", middle)?;
        let at = self.at;
        self.key("Right while disabled", Key::Right, PLAIN, at)?;
        self.key("Home while disabled", Key::Home, PLAIN, at)?;
        self.act("Increment while disabled", Ak::Increment, at)?;
        self.click("enable the area", &p.disable_key)?;
        self.disabled = false;
        self.expect("an enabled area")?;
        self.tab_order("enabled again")
    }

    fn disabled_mid_drag(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let from = self.far_quarter();
        let step = "a press before the area is disabled";
        let at = self.point_off_thumb(step, from)?;
        self.app_takes(from);
        self.focus = Some((p.thumb_key.clone(), false));
        self.press(step, at)?;
        let to = self.far_quarter();
        let surface = self.rect(step, &p.surface_key)?;
        let point = self.place(surface, to);
        self.app_takes(to);
        self.pointer_to("a drag before the area is disabled", point)?;
        self.click("disable the area during the drag", &p.disable_key)?;
        self.disabled = true;
        self.committed(DRAG);
        self.expect("disabling the area ends the drag and commits where it was")?;
        self.pointer_to("a move after the area is disabled changes nothing", at)?;
        self.release("a release after the area is disabled commits nothing", at)?;
        self.click("enable the area", &p.disable_key)?;
        self.disabled = false;
        self.expect("an enabled area").map(drop)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.click("turn the app's refusal on", &p.refuse_key)?;
        self.expect("the app refuses every change")?;
        let step = "a press the app refuses";
        let at = self.point_off_thumb(step, self.far_quarter())?;
        self.press(&format!("{step} keeps the value"), at)?;
        let surface = self.rect(step, &p.surface_key)?;
        let point = self.place(surface, self.far_quarter());
        self.pointer_to("a drag the app refuses keeps the value", point)?;
        self.committed(TRACK_PRESS);
        self.release("the release commits the value, naming the press", point)?;
        let at = self.at;
        self.key("Right the app refuses", Key::Right, PLAIN, at)?;
        self.click("turn the app's refusal off", &p.refuse_key)?;
        self.expect("the app takes changes again").map(drop)
    }
}
