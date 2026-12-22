use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::Value;
use rune::{Key, Mods, PhysicalInput, PhysicalKeyCode, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, actions, bounds, middle, named, states};

const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const SPIN_BUTTON: &str = "spin-button";
const BUTTON: &str = "button";
const REPEAT_AFTER: f64 = 0.4;

/// A number input between two focusable sentinels: a text field with the `spinbutton` role
/// and two stepper buttons. The field is the one Tab stop. Up and Down step by one, Shift with
/// them and the Page keys by the large step, Home and End go to the ends, and a key with
/// Command or Control, Left and Right step nothing. Typed text changes the value while it reads
/// as a number in range, and reads as invalid while it doesn't. Enter and a blur commit it,
/// clamped to the range, and text that isn't a number goes back to the value. Escape puts back
/// an uncommitted edit. A stepper press steps once, repeats from 400 ms while held on the
/// stepper, and puts focus in the field without the ring. Escape while a stepper is held puts
/// back the value from before the press, keeps focus in the field and commits nothing.
/// Assistive technology's Increment, Decrement and set value (halfway between two steps, the
/// greater) and Click on a stepper move no focus.
///
/// The fixture shows three readouts in the tree, each as the name of an element: how often the
/// app's change callback ran, how often its commit callback ran, and the value its commit
/// callback last received. A change is a new value; a commit is the value when an interaction
/// ends unlike its start: a key release, Enter, a blur, a stepper release and every
/// assistive-technology step.
///
/// The grid is `min + k × step` up to the last step at or below `max`, and has at least four
/// steps. The field starts at `initial`, on the grid.
#[derive(Clone, Debug)]
pub struct NumberInputPattern {
    /// The text field, a `spinbutton`.
    pub field_key: String,
    /// The field's accessible name.
    pub name: String,
    /// The stepper that steps up.
    pub increment_key: String,
    /// Its accessible name.
    pub increment_name: String,
    /// The stepper that steps down.
    pub decrement_key: String,
    /// Its accessible name.
    pub decrement_name: String,
    /// The focusable control before the field, in tree order.
    pub before_key: String,
    /// The focusable control after the field, where Tab out of it lands.
    pub after_key: String,
    /// The lowest value.
    pub min: f64,
    /// The highest value the app asked for. The grid may stop short of it.
    pub max: f64,
    /// The grid's step.
    pub step: f64,
    /// The value at the start, on the grid.
    pub initial: f64,
    /// Steps Shift with an arrow and the Page keys take.
    pub large_steps: u32,
    /// The fixture's own text for a value, as the field shows it and as typing it reads.
    pub text: fn(f64) -> String,
    /// The field and both steppers read as disabled, the field is no Tab stop, and neither
    /// assistive technology nor the pointer changes the value.
    pub disabled: bool,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how often the app's commit callback ran.
    pub commits_key: String,
    /// Named by the value the app's commit callback last received, as `f64`'s `Display` writes
    /// it, and by nothing before the first commit. It must be the field's value when the commit
    /// was made, exactly.
    pub committed_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &NumberInputPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.semantics("start")?;
    c.tab_order()?;
    if p.disabled {
        c.inert()?;
    } else {
        c.keys()?;
        c.typing()?;
        c.steppers()?;
        c.assistive()?;
    }
    c.semantics("the end")?;
    c.run.report.result()
}

/// The last commit the checker expects.
#[derive(Clone, Copy)]
enum Committed {
    /// Made in this step: the field's value in the next tree is the value that stands.
    Now,
    /// The value that stood when the commit was made, which the readout names exactly.
    Stood(f64),
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p NumberInputPattern,
    last: i64,
    tick: i64,
    text: String,
    invalid: bool,
    changes: u64,
    commits: u64,
    committed: Option<Committed>,
    /// A press holds the increment at its end, which reads as disabled from the release on.
    held_at_end: bool,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p NumberInputPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let last = ((p.max - p.min) / p.step + 1e-9).floor() as i64;
        run.check("fixture: at least four steps", true, last >= 4)?;
        let tick = ((p.initial - p.min) / p.step).round() as i64;
        let on_grid = (p.initial - (p.min + tick as f64 * p.step)).abs() <= 1e-9 * p.step.max(1.0);
        run.check(
            "fixture: the initial value is on the grid",
            true,
            on_grid && (0..=last).contains(&tick),
        )?;
        let mut c = Check {
            run,
            p,
            last,
            tick,
            text: (p.text)(p.initial),
            invalid: false,
            changes: 0,
            commits: 0,
            committed: None,
            held_at_end: false,
        };
        let tree = c.run.settle("start")?;
        c.changes = c.run.presses("start", &tree, &p.changes_key)?;
        c.commits = c.run.presses("start", &tree, &p.commits_key)?;
        Ok(c)
    }

    fn value(&self, tick: i64) -> f64 {
        self.p.min + tick as f64 * self.p.step
    }

    fn tick_of(&self, value: f64) -> i64 {
        ((value - self.p.min) / self.p.step).round() as i64
    }

    fn on_grid(&self, value: f64) -> bool {
        (value - self.value(self.tick_of(value))).abs() <= 1e-9 * self.p.step.max(1.0)
    }

    fn shown(&mut self, tick: i64) {
        if tick != self.tick {
            self.tick = tick;
            self.changes += 1;
        }
        self.text = (self.p.text)(self.value(tick));
        self.invalid = false;
    }

    fn committed_since(&mut self, start: i64) {
        if self.tick != start {
            self.commits += 1;
            self.committed = Some(Committed::Now);
        }
    }

    fn expect(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.run.settle(step)?;
        self.expect_in(step, &tree)?;
        Ok(tree)
    }

    fn expect_without_settling(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.run.rt.accessibility_json();
        self.expect_in(step, &tree)
    }

    fn expect_in(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let field = self.run.keyed(step, tree, &p.field_key)?;
        let range: Vec<f64> = field["range"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        self.run
            .check(&format!("{step}: the field's range"), 4, range.len())?;
        let numbers = (
            self.tick_of(range[0]),
            self.tick_of(range[1]),
            self.tick_of(range[2]),
        );
        self.run.check(
            &format!("{step}: the value, min and max, in steps"),
            (self.tick, 0, self.last),
            numbers,
        )?;
        self.run.check(
            &format!("{step}: the range's numbers on the grid"),
            true,
            range[..3].iter().all(|&v| self.on_grid(v)),
        )?;
        self.run
            .check(&format!("{step}: the field's step"), p.step, range[3])?;
        let read = (
            field["role"].as_str().unwrap_or_default().to_owned(),
            field["name"].as_str().unwrap_or_default().to_owned(),
            field["value"].as_str().unwrap_or_default().to_owned(),
            states(field).contains(&"invalid"),
            states(field).contains(&"disabled"),
        );
        self.run.check(
            &format!("{step}: the field's role, name, text, invalid and disabled"),
            (
                SPIN_BUTTON.to_owned(),
                p.name.clone(),
                self.text.clone(),
                self.invalid,
                p.disabled,
            ),
            read,
        )?;
        for (key, name, at_end) in [
            (
                &p.increment_key,
                &p.increment_name,
                self.tick == self.last && !self.held_at_end,
            ),
            (&p.decrement_key, &p.decrement_name, self.tick == 0),
        ] {
            let stepper = self.run.keyed(step, tree, key)?;
            let read = (
                stepper["role"].as_str().unwrap_or_default().to_owned(),
                stepper["name"].as_str().unwrap_or_default().to_owned(),
                named(stepper, "controls"),
                states(stepper).contains(&"disabled"),
            );
            self.run.check(
                &format!("{step}: {name}'s role, name, controls and disabled at its end"),
                (
                    BUTTON.to_owned(),
                    name.clone(),
                    vec![p.field_key.clone()],
                    p.disabled || at_end,
                ),
                read,
            )?;
        }
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let commits = self.run.presses(step, tree, &p.commits_key)?;
        self.run
            .check(&format!("{step}: commit callbacks"), self.commits, commits)?;
        let stood = match self.committed {
            Some(Committed::Now) => Some(range[0]),
            Some(Committed::Stood(value)) => Some(value),
            None => None,
        };
        self.committed = stood.map(Committed::Stood);
        let named = self.run.keyed(step, tree, &p.committed_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.run.check(
            &format!("{step}: the last commit's value, the field's value when it was made"),
            stood.map(|value| value.to_string()),
            (!named.is_empty()).then_some(named),
        )
    }

    fn semantics(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.expect(step)?;
        let field = self.run.keyed(step, &tree, &self.p.field_key)?;
        let adjustable = ["increment", "decrement", "set-value"]
            .iter()
            .all(|a| actions(field).contains(a));
        self.run.check(
            &format!("{step}: the field's adjust actions"),
            !self.p.disabled,
            adjustable,
        )
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let field: &[&str] = if p.disabled { &[] } else { &[&p.field_key] };
        self.run.focus("focus the sentinel before", &p.before_key)?;
        for &key in field.iter().chain([&p.after_key.as_str()]) {
            let step = format!("Tab onto {key}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, key, true)?;
        }
        for &key in field.iter().chain([&p.before_key.as_str()]) {
            let step = format!("Shift+Tab onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.run.focused(&step, key, true)?;
        }
        Ok(())
    }

    fn inert(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.run
            .rt
            .accessibility_action(&p.field_key, Ak::Increment, None);
        self.run.rt.frame(FRAME);
        self.run
            .rt
            .accessibility_action(&p.increment_key, Ak::Click, None);
        self.run.rt.frame(FRAME);
        self.expect("assistive technology on a disabled number input")?;
        for key in [&p.increment_key, &p.decrement_key] {
            let at = self.center("a press on a disabled stepper", key)?;
            self.press(at);
            self.release(at);
        }
        self.expect("presses on disabled steppers").map(drop)
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let large = i64::from(p.large_steps);
        let field = p.field_key.clone();
        self.run.focus("focus the field", &field)?;
        let none = |_: i64, _: i64| None;
        type To = fn(i64, i64) -> Option<i64>;
        let keys: [(&str, Key, Mods, To); 14] = [
            ("Up", Key::Up, PLAIN, |t, _| Some(t + 1)),
            ("Down", Key::Down, PLAIN, |t, _| Some(t - 1)),
            ("Shift+Up", Key::Up, SHIFT, |t, l| Some(t + l)),
            ("Shift+Down", Key::Down, SHIFT, |t, l| Some(t - l)),
            ("PageUp", Key::PageUp, PLAIN, |t, l| Some(t + l)),
            ("PageDown", Key::PageDown, PLAIN, |t, l| Some(t - l)),
            ("Cmd+Up", Key::Up, CMD, none),
            ("Ctrl+Down", Key::Down, CTRL, none),
            ("Right", Key::Right, PLAIN, none),
            ("Left", Key::Left, PLAIN, none),
            ("Home", Key::Home, PLAIN, |_, _| Some(0)),
            ("Down at the minimum", Key::Down, PLAIN, |t, _| Some(t - 1)),
            ("End", Key::End, PLAIN, |_, _| Some(i64::MAX)),
            ("Up at the end", Key::Up, PLAIN, |t, _| Some(t + 1)),
        ];
        for (label, key, mods, to) in keys {
            let start = self.tick;
            if let Some(tick) = to(self.tick, large) {
                self.shown(tick.clamp(0, self.last));
            }
            self.run.key(label, key.clone(), mods)?;
            self.expect(label)?;
            self.run.focused(label, &field, true)?;
            let released = format!("release {label}");
            self.run.key_up(&released, key, mods)?;
            self.committed_since(start);
            self.expect(&released)?;
            self.run.focused(&released, &field, true)?;
        }

        let start = self.tick;
        for (label, repeat) in [("hold Down", false), ("repeat Down", true)] {
            self.shown(self.tick - 1);
            self.run.physical_key(
                label,
                PhysicalKeyCode::ArrowDown,
                Key::Down,
                PLAIN,
                true,
                repeat,
            )?;
            self.expect(label)?;
        }
        let released = "release the held Down";
        self.run.physical_key(
            released,
            PhysicalKeyCode::ArrowDown,
            Key::Down,
            PLAIN,
            false,
            false,
        )?;
        self.committed_since(start);
        self.expect(released)?;

        let blur = "a blur after committed key steps commits nothing more";
        self.run.focus(blur, &p.after_key)?;
        self.expect(blur).map(drop)
    }

    fn select_all_and_type(&mut self, step: &str, text: &str) -> Result<(), PatternError> {
        self.run.key(step, Key::Command('a'), CMD)?;
        self.run.key(step, Key::Text(text.into()), PLAIN)?;
        Ok(())
    }

    fn typing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let field = p.field_key.clone();
        self.run.focus("focus the field to type", &field)?;

        let step = "a letter can't be typed";
        self.run.key(step, Key::Text("x".into()), PLAIN)?;
        self.expect(step)?;

        if p.min < 0.0 {
            let step = "a minus sign where the minimum is below zero is taken and reads invalid";
            self.select_all_and_type(step, "-")?;
            self.text = "-".into();
            self.invalid = true;
            self.expect(step)?;
            let step = "Escape after a minus sign puts back the text";
            self.run.key(step, Key::Escape, PLAIN)?;
            let tick = self.tick;
            self.shown(tick);
            self.expect(step)?;
        } else {
            let step = "a minus sign where the minimum isn't below zero can't be typed";
            self.select_all_and_type(step, "-")?;
            self.expect(step)?;
        }

        let start = self.tick;
        let typed = (start + 2).min(self.last - 1).max(1);
        let typed = if typed == start { typed + 1 } else { typed };
        let step = "typed text that reads as a number in range changes the value";
        let words = (p.text)(self.value(typed));
        self.select_all_and_type(step, &words)?;
        self.shown(typed);
        self.text = words;
        self.expect(step)?;
        self.run.focused(step, &field, true)?;

        let step = "Enter commits the typed value";
        self.run.key(step, Key::Enter, PLAIN)?;
        self.committed_since(start);
        self.shown(typed);
        self.expect(step)?;
        self.run.focused(step, &field, true)?;

        let step = "typed text above the range leaves the value and reads invalid";
        let above = (p.text)(self.value(self.last + 1));
        self.select_all_and_type(step, &above)?;
        self.text = above;
        self.invalid = true;
        self.expect(step)?;

        let step = "Escape puts back the text of the value";
        self.run.key(step, Key::Escape, PLAIN)?;
        let tick = self.tick;
        self.shown(tick);
        self.expect(step)?;
        self.run.focused(step, &field, true)?;

        let start = self.tick;
        let other = if start > 0 { start - 1 } else { start + 1 };
        let step = "typed text in range before an Escape";
        let words = (p.text)(self.value(other));
        self.select_all_and_type(step, &words)?;
        self.shown(other);
        self.text = words;
        self.expect(step)?;
        let step = "Escape puts back the value from before typing and commits nothing";
        self.run.key(step, Key::Escape, PLAIN)?;
        self.shown(start);
        self.expect(step)?;
        self.run.focused(step, &field, true)?;

        let step = "typed text above the range before a blur";
        let above = (p.text)(self.value(self.last + 3));
        self.select_all_and_type(step, &above)?;
        self.text = above;
        self.invalid = true;
        self.expect(step)?;
        let step = "a blur commits typed text above the range at the end";
        self.run.key(step, Key::Tab, PLAIN)?;
        self.shown(self.last);
        self.committed_since(start);
        self.expect(step)?;
        self.run.focused(step, &p.after_key, true)?;

        self.run.focus("focus the field to empty it", &field)?;
        let step = "empty text reads invalid";
        self.run.key(step, Key::Command('a'), CMD)?;
        self.run.key(step, Key::Backspace, PLAIN)?;
        self.text = String::new();
        self.invalid = true;
        self.expect(step)?;
        let step = "a blur puts back the value for empty text";
        self.run.key(step, Key::Tab, PLAIN)?;
        let tick = self.tick;
        self.shown(tick);
        self.expect(step)?;
        self.run.focused(step, &p.after_key, true)
    }

    fn steppers(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let field = p.field_key.clone();
        self.run
            .focus("focus the field before the steppers", &field)?;
        let start = self.tick;
        self.run.key("End before the steppers", Key::End, PLAIN)?;
        self.shown(self.last);
        for _ in 0..3 {
            self.run.key("Down before the steppers", Key::Down, PLAIN)?;
            self.shown(self.tick - 1);
        }
        self.run
            .key_up("release Down before the steppers", Key::Down, PLAIN)?;
        self.committed_since(start);
        self.expect("three steps below the end")?;
        self.run.focus("focus the sentinel before", &p.before_key)?;

        let step = "a decrement press steps once and focuses the field without the ring";
        let at = self.center(step, &p.decrement_key)?;
        let start = self.tick;
        self.press(at);
        self.hold(0.1);
        self.shown(self.tick - 1);
        self.expect_without_settling(step)?;
        self.run.focused(step, &field, false)?;
        let step = "no repeat before 400 ms";
        self.hold(REPEAT_AFTER - 0.15);
        self.expect_without_settling(step)?;
        let step = "the release commits and no repeat follows";
        self.release(at);
        self.committed_since(start);
        self.run.wait(step, 0.5)?;
        self.expect(step)?;

        let step = "a held increment before an Escape";
        let at = self.center(step, &p.increment_key)?;
        let start = self.tick;
        self.press(at);
        self.hold(1.5);
        for _ in start..self.last {
            self.shown(self.tick + 1);
        }
        self.held_at_end = true;
        self.expect(step)?;
        self.held_at_end = false;
        let step = "Escape during the held increment puts back the value and commits nothing";
        self.run.key(step, Key::Escape, PLAIN)?;
        self.shown(start);
        self.expect(step)?;
        self.run.focused(step, &field, false)?;
        let step = "releasing the increment after Escape commits nothing";
        self.release(at);
        self.expect(step)?;

        let step = "a held increment repeats up to the end";
        let at = self.center(step, &p.increment_key)?;
        let start = self.tick;
        self.press(at);
        self.hold(1.5);
        for _ in start..self.last {
            self.shown(self.tick + 1);
        }
        self.held_at_end = true;
        self.expect(step)?;
        self.held_at_end = false;
        let step = "releasing the held increment commits";
        self.release(at);
        self.committed_since(start);
        self.expect(step)?;

        let step = "a press on the increment at the end does nothing";
        self.press(at);
        self.release(at);
        self.expect(step)?;

        let step = "a held decrement waits while the pointer is off it";
        let at = self.center(step, &p.decrement_key)?;
        let off = self.center(step, &p.before_key)?;
        let start = self.tick;
        self.press(at);
        self.shown(self.tick - 1);
        self.run.rt.pointer_move(off.0, off.1);
        self.hold(1.0);
        self.expect(step)?;
        self.release(off);
        self.committed_since(start);
        self.expect("releasing off the decrement commits")?;

        let step = "Shift with a decrement press takes the large step";
        let shift = Mods {
            shift: true,
            ..PLAIN
        };
        self.run.rt.physical_input(PhysicalInput::Modifiers(shift));
        self.run.rt.frame(FRAME);
        let start = self.tick;
        self.press(at);
        self.release(at);
        self.run.rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        self.run.rt.frame(FRAME);
        self.shown((self.tick - i64::from(p.large_steps)).max(0));
        self.committed_since(start);
        self.expect(step)?;
        self.run.focused(step, &field, false)
    }

    fn assistive(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let before = p.before_key.clone();
        self.run.focus("focus the sentinel before", &before)?;
        let field = p.field_key.clone();
        self.act(&field, "Increment", Ak::Increment, None, |t, _| t + 1)?;
        self.act(&field, "Decrement", Ak::Decrement, None, |t, _| t - 1)?;
        let t = self.tick;
        if t + 2 <= self.last {
            let halfway = self.value(t) + 1.5 * p.step;
            self.act(
                &field,
                "SetValue halfway between two steps",
                Ak::SetValue,
                Some(halfway),
                |t, _| t + 2,
            )?;
        }
        let beyond = p.max + 10.0 * p.step;
        self.act(
            &field,
            "SetValue past the range",
            Ak::SetValue,
            Some(beyond),
            |_, last| last,
        )?;
        let decrement = p.decrement_key.clone();
        self.act(&decrement, "Click", Ak::Click, None, |t, _| t - 1)?;
        let increment = p.increment_key.clone();
        self.act(&increment, "Click", Ak::Click, None, |t, _| t + 1)?;
        self.run
            .focused("assistive technology moves no focus", &before, true)
    }

    fn act(
        &mut self,
        key: &str,
        label: &str,
        action: Ak,
        value: Option<f64>,
        to: fn(i64, i64) -> i64,
    ) -> Result<(), PatternError> {
        let step = format!("AT {label} on {key}");
        let start = self.tick;
        self.run
            .rt
            .accessibility_action(key, action, value.map(ActionData::NumericValue));
        self.run.rt.frame(FRAME);
        self.shown(to(self.tick, self.last).clamp(0, self.last));
        self.committed_since(start);
        self.expect(&step).map(drop)
    }

    fn center(&mut self, step: &str, key: &str) -> Result<(f32, f32), PatternError> {
        let tree = self.run.settle(step)?;
        let node = self.run.keyed(step, &tree, key)?;
        Ok(middle(bounds(node)))
    }

    fn hold(&mut self, seconds: f64) {
        for _ in 0..(seconds / FRAME).round() as usize {
            self.run.rt.frame(FRAME);
        }
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(FRAME);
    }

    fn release(&mut self, (x, y): (f32, f32)) {
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(FRAME);
    }
}
