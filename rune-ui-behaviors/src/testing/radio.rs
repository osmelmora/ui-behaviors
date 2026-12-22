use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedEdge, ExpectedOption, ExpectedOrientation, PatternError, PatternReport, actions, states,
};

const RADIOGROUP: &str = "radio-group";
const RADIO: &str = "radio-button";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };

/// A radio group, or a segmented control, between two focusable sentinels, as the WAI-ARIA APG
/// radio group pattern has it. Every arrow moves focus to the next or previous enabled radio and
/// checks it, Space checks the focused radio, and the group is one Tab stop.
///
/// The fixture shows three counts in the tree, each as the name of an element: how often the
/// app's change callback ran, how many keys reached the app's own key handler around the group,
/// and how often the window's default button was pressed.
///
/// The fixture needs at least two enabled radios. Expected values come from here and the
/// pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct RadioGroupPattern {
    /// The `radiogroup` element.
    pub group_key: String,
    /// The group's accessible name.
    pub name: String,
    /// A focusable control before the group in tree order.
    pub before_key: String,
    /// A focusable control after the group in tree order.
    pub after_key: String,
    /// The radios in order. Names are unique. A disabled radio takes no focus and is never
    /// checked.
    pub radios: Vec<ExpectedOption>,
    /// The name of the radio checked at the start, a disabled one too, or `None`.
    pub checked: Option<String>,
    /// The group is laid out right to left, so Left goes to the next radio and Right to the
    /// previous one.
    pub rtl: bool,
    /// What the arrows do at the first and last enabled radio.
    pub edge: ExpectedEdge,
    /// The group reads as `required`.
    pub required: bool,
    /// The orientation the group reads, as a segmented control's does. `None` for a plain
    /// radio group, which reads none.
    pub orientation: Option<ExpectedOrientation>,
    /// A way for the app to check a radio, when the fixture has one.
    pub app_check: Option<AppCheck>,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how many keys reached the app's key handler around the group.
    pub app_keys_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
    /// The view calls [`rune::Cx::web_focus`]. Rune then presses the focused radio on Enter,
    /// which checks nothing, so Enter presses no default button.
    pub web_focus: bool,
}

/// A pressable element outside the group, wired as an app's own control. An
/// assistive-technology Click on it checks a radio, moves no focus and runs no change callback.
#[derive(Clone, Debug)]
pub struct AppCheck {
    /// The check clicks it through assistive technology, which moves no focus.
    pub button_key: String,
    /// The name of the radio it checks, an enabled one.
    pub checks: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &RadioGroupPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = RadioCheck::new(rt, p)?;
    c.tab_in_and_out("the start")?;
    c.arrows()?;
    c.enter_and_space()?;
    c.inert_keys()?;
    c.pointer()?;
    c.app_check()?;
    c.run.report.result()
}

enum ExpectedFocus {
    Unchecked,
    OffTheRadios,
    On(String, bool),
}

struct RadioCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p RadioGroupPattern,
    keys: Vec<String>,
    checked: Option<usize>,
    focus: ExpectedFocus,
    changes: u64,
    defaults: u64,
}

/// What one key press does: where focus moves with its ring, which radio it checks, whether it
/// presses the default button, and how many keys reach the app when that count is checked.
#[derive(Default)]
struct Outcome {
    focus: Option<String>,
    checks: Option<usize>,
    default_press: bool,
    reached: Option<u64>,
}

impl<'a, 'p, S: 'static> RadioCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p RadioGroupPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.radios.iter().map(|r| &r.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique radio names", p.radios.len(), names.len())?;
        let enabled = p.radios.iter().filter(|r| r.enabled).count();
        run.check("fixture: at least two enabled radios", true, enabled >= 2)?;
        let checked = match &p.checked {
            Some(name) => {
                let at = p.radios.iter().position(|r| &r.name == name);
                run.check("fixture: checked names a radio", true, at.is_some())?;
                at
            }
            None => None,
        };
        let tree = run.settle("start")?;
        let group = run.keyed("start", &tree, &p.group_key)?;
        let keys: Vec<String> = radios_of(group)
            .iter()
            .map(|r| r["key"].as_str().unwrap_or_default().to_owned())
            .collect();
        run.check(
            "start: one radio per expected radio",
            p.radios.len(),
            keys.len(),
        )?;
        let changes = run.presses("start", &tree, &p.changes_key)?;
        let defaults = run.presses("start", &tree, &p.default_button_key)?;
        let mut c = RadioCheck {
            run,
            p,
            keys,
            checked,
            focus: ExpectedFocus::Unchecked,
            changes,
            defaults,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    fn enabled(&self, i: usize) -> bool {
        self.p.radios[i].enabled
    }

    fn name(&self, i: usize) -> &str {
        &self.p.radios[i].name
    }

    fn stop(&self) -> usize {
        self.checked
            .filter(|&i| self.enabled(i))
            .or_else(|| (0..self.p.radios.len()).find(|&i| self.enabled(i)))
            .expect("the fixture has enabled radios")
    }

    fn beside(&self, at: usize, forward: bool) -> usize {
        let enabled: Vec<usize> = (0..self.p.radios.len())
            .filter(|&i| self.enabled(i))
            .collect();
        let next = match forward {
            true => enabled.iter().find(|&&i| i > at),
            false => enabled.iter().rev().find(|&&i| i < at),
        };
        let wrapped = match (forward, self.p.edge) {
            (_, ExpectedEdge::Clamp) => None,
            (true, ExpectedEdge::Wrap) => enabled.first(),
            (false, ExpectedEdge::Wrap) => enabled.last(),
        };
        next.or(wrapped).copied().unwrap_or(at)
    }

    fn check_radio(&mut self, i: usize) {
        if self.checked != Some(i) {
            self.checked = Some(i);
            self.changes += 1;
        }
    }

    fn focus_on(&mut self, i: usize, ring: bool) {
        self.focus = ExpectedFocus::On(self.keys[i].clone(), ring);
    }

    fn focused_radio(&self) -> Option<usize> {
        let ExpectedFocus::On(key, _) = &self.focus else {
            return None;
        };
        self.keys.iter().position(|k| k == key)
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let group = self.run.keyed(step, tree, &p.group_key)?;
        let orientation = p.orientation.map(|o| match o {
            ExpectedOrientation::Horizontal => "horizontal",
            ExpectedOrientation::Vertical => "vertical",
        });
        self.run.check(
            &format!("{step}: the group's role, name, set size, required and orientation"),
            (
                RADIOGROUP,
                p.name.as_str(),
                Some(p.radios.len() as u64),
                p.required,
                orientation,
            ),
            (
                group["role"].as_str().unwrap_or_default(),
                group["name"].as_str().unwrap_or_default(),
                group["setSize"].as_u64(),
                states(group).contains(&"required"),
                group["orientation"].as_str(),
            ),
        )?;
        let focusable: Vec<bool> = {
            let elements = self.run.rt.elements();
            self.keys
                .iter()
                .map(|key| {
                    elements
                        .iter()
                        .any(|e| e.key.as_deref() == Some(key) && !e.exiting && e.focusable)
                })
                .collect()
        };
        let observed: Vec<_> = radios_of(group)
            .iter()
            .zip(focusable)
            .map(|(r, focusable)| {
                let s = states(r);
                let checked = match (s.contains(&"checked"), s.contains(&"unchecked")) {
                    (true, false) => "checked",
                    (false, true) => "unchecked",
                    _ => "neither or both",
                };
                let a = actions(r);
                (
                    r["key"].as_str().unwrap_or_default().to_owned(),
                    r["name"].as_str().unwrap_or_default().to_owned(),
                    r["position"].as_u64(),
                    s.contains(&"disabled"),
                    checked,
                    focusable && a.contains(&"focus"),
                    a.contains(&"click"),
                )
            })
            .collect();
        let expected: Vec<_> = p
            .radios
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let checked = match self.checked == Some(i) {
                    true => "checked",
                    false => "unchecked",
                };
                (
                    self.keys[i].clone(),
                    r.name.clone(),
                    Some(i as u64 + 1),
                    !r.enabled,
                    checked,
                    r.enabled,
                    r.enabled,
                )
            })
            .collect();
        self.run.check(
            &format!(
                "{step}: the radios (key, name, position, disabled, checked, takes focus, clickable)"
            ),
            expected,
            observed,
        )?;
        match &self.focus {
            ExpectedFocus::Unchecked => {}
            ExpectedFocus::On(key, ring) => self.run.focused(step, key, *ring)?,
            ExpectedFocus::OffTheRadios => {
                let on_a_radio: Vec<String> = self
                    .run
                    .rt
                    .elements()
                    .into_iter()
                    .filter(|e| e.focused)
                    .filter_map(|e| e.key)
                    .filter(|key| self.keys.contains(key))
                    .collect();
                self.run.check(
                    &format!("{step}: no radio has focus"),
                    Vec::<String>::new(),
                    on_a_radio,
                )?;
            }
        }
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let defaults = self.run.presses(step, tree, &p.default_button_key)?;
        self.run.check(
            &format!("{step}: default button presses"),
            self.defaults,
            defaults,
        )
    }

    fn app_keys(&mut self, step: &str) -> Result<u64, PatternError> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the group consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn key_step(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        outcome: Outcome,
    ) -> Result<(), PatternError> {
        if let Some(to) = outcome.focus {
            self.focus = ExpectedFocus::On(to, true);
        }
        if let Some(i) = outcome.checks {
            self.check_radio(i);
        }
        self.defaults += u64::from(outcome.default_press);
        let before = self.app_keys(step)?;
        let tree = self.run.key(step, key.clone(), mods)?;
        self.expect(step, &tree)?;
        let after = self.app_keys(step)?;
        if let Some(reached) = outcome.reached {
            self.run.check(
                &format!("{step}: keys that reached the app"),
                reached,
                after - before,
            )?;
        }
        let released = format!("{step}, released");
        let tree = self.run.key_up(&released, key, mods)?;
        self.expect(&released, &tree)?;
        let after_release = self.app_keys(&released)?;
        self.run.check(
            &format!("{released}: keys that reached the app"),
            after,
            after_release,
        )
    }

    fn tab_to(&mut self, step: &str, shift: bool, to: &str) -> Result<(), PatternError> {
        let mods = if shift { SHIFT } else { PLAIN };
        let outcome = Outcome {
            focus: Some(to.to_owned()),
            ..Outcome::default()
        };
        self.key_step(step, Key::Tab, mods, outcome)
    }

    fn focus_key(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        self.focus = ExpectedFocus::On(key.to_owned(), true);
        let tree = self.run.focus(step, key)?;
        self.expect(step, &tree)
    }

    fn tab_in_and_out(&mut self, when: &str) -> Result<(), PatternError> {
        let p = self.p;
        let stop = self.keys[self.stop()].clone();
        self.focus_key(&format!("{when}: focus before"), &p.before_key)?;
        self.tab_to(&format!("{when}: Tab onto the stop"), false, &stop)?;
        self.tab_to(&format!("{when}: Tab out after"), false, &p.after_key)?;
        self.tab_to(&format!("{when}: Shift+Tab onto the stop"), true, &stop)?;
        self.tab_to(
            &format!("{when}: Shift+Tab out before"),
            true,
            &p.before_key,
        )
    }

    fn leave_and_return(&mut self, when: &str) -> Result<(), PatternError> {
        let p = self.p;
        let stop = self.keys[self.stop()].clone();
        self.tab_to(&format!("{when}: Tab out after"), false, &p.after_key)?;
        self.tab_to(&format!("{when}: Shift+Tab onto the stop"), true, &stop)
    }

    fn forward_keys(&self) -> [Key; 2] {
        [Key::Down, if self.p.rtl { Key::Left } else { Key::Right }]
    }

    fn backward_keys(&self) -> [Key; 2] {
        [Key::Up, if self.p.rtl { Key::Right } else { Key::Left }]
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let stop = self.keys[self.stop()].clone();
        self.focus_key("arrows: focus before", &p.before_key)?;
        self.tab_to("arrows: Tab onto the stop", false, &stop)?;
        let enabled = p.radios.iter().filter(|r| r.enabled).count();
        for forward in [true, false] {
            let keys = match forward {
                true => self.forward_keys(),
                false => self.backward_keys(),
            };
            for n in 0..=enabled {
                let at = self.focused_radio().expect("focus is on a radio");
                let to = self.beside(at, forward);
                let key = keys[n % 2].clone();
                let step = format!("arrows: {key:?} from {}", self.name(at));
                let outcome = Outcome {
                    focus: Some(self.keys[to].clone()),
                    checks: (to != at).then_some(to),
                    reached: Some(0),
                    ..Outcome::default()
                };
                self.key_step(&step, key, PLAIN, outcome)?;
            }
        }
        self.leave_and_return("after the arrows")
    }

    fn unchecked_enabled(&self) -> usize {
        let n = self.p.radios.len();
        let from = self.checked.unwrap_or(0);
        (1..=n)
            .map(|k| (from + k) % n)
            .find(|&i| self.enabled(i) && self.checked != Some(i))
            .expect("the fixture has two enabled radios")
    }

    fn enter_and_space(&mut self) -> Result<(), PatternError> {
        let target = self.unchecked_enabled();
        let name = self.name(target).to_owned();
        let key = self.keys[target].clone();
        self.focus_key(&format!("focus {name}, which checks nothing"), &key)?;
        let enter = Outcome {
            default_press: !self.p.web_focus,
            reached: Some(1),
            ..Outcome::default()
        };
        let step = format!("Enter on {name}, which checks nothing");
        self.key_step(&step, Key::Enter, PLAIN, enter)?;
        let space = Key::Text(" ".into());
        for step in [format!("Space on {name}"), format!("Space again on {name}")] {
            let outcome = Outcome {
                checks: Some(target),
                reached: Some(0),
                ..Outcome::default()
            };
            self.key_step(&step, space.clone(), PLAIN, outcome)?;
        }
        self.leave_and_return("after Space")
    }

    fn inert_keys(&mut self) -> Result<(), PatternError> {
        let at = self.focused_radio().expect("focus is on a radio");
        let other = self.name((at + 1) % self.p.radios.len());
        let letter = other.chars().next().unwrap_or('x');
        let lower = letter.to_lowercase().to_string();
        let upper = letter.to_uppercase().to_string();
        let [_, forward] = self.forward_keys();
        for (held, mods, key, reached) in [
            ("", PLAIN, Key::Home, None),
            ("", PLAIN, Key::End, None),
            ("", PLAIN, Key::PageUp, Some(1)),
            ("", PLAIN, Key::PageDown, Some(1)),
            ("", PLAIN, Key::Text(lower), Some(1)),
            ("Shift+", SHIFT, Key::Text(upper), Some(1)),
            ("Shift+", SHIFT, Key::Down, Some(1)),
            ("Alt+", ALT, forward.clone(), Some(1)),
            ("Cmd+", CMD, forward.clone(), Some(1)),
        ] {
            let step = format!("{held}{key:?} moves and checks nothing");
            let outcome = Outcome {
                reached,
                ..Outcome::default()
            };
            self.key_step(&step, key, mods, outcome)?;
        }
        Ok(())
    }

    fn press_pointer(&mut self, step: &str, i: usize) -> Result<(), PatternError> {
        let key = self.keys[i].clone();
        let (x, y) = self.run.point(step, &key)?;
        self.run.hover_at((x, y));
        let down = format!("{step}: pointer down");
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(super::FRAME);
        let tree = self.run.settle(&down)?;
        self.expect(&down, &tree)?;
        if self.enabled(i) {
            self.check_radio(i);
        }
        let up = format!("{step}: pointer up");
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(super::FRAME);
        let tree = self.run.settle(&up)?;
        self.expect(&up, &tree)
    }

    fn ax_click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        self.run.rt.accessibility_action(key, Ak::Click, None);
        let tree = self.run.settle(step)?;
        self.expect(step, &tree)
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let target = self.unchecked_enabled();
        let name = self.name(target).to_owned();
        self.focus_on(target, false);
        self.press_pointer(&format!("a press on {name}"), target)?;

        let disabled = (0..self.p.radios.len()).find(|&i| !self.enabled(i));
        if let Some(disabled) = disabled {
            let name = self.name(disabled).to_owned();
            self.focus = ExpectedFocus::OffTheRadios;
            self.press_pointer(&format!("a press on the disabled {name}"), disabled)?;
        }

        let key = self.keys[target].clone();
        self.focus_key(&format!("focus {name} again"), &key)?;
        let other = self.unchecked_enabled();
        let other_name = self.name(other).to_owned();
        self.check_radio(other);
        let other_key = self.keys[other].clone();
        self.ax_click(
            &format!("an assistive Click on {other_name} from {name}"),
            &other_key,
        )?;
        if let Some(disabled) = disabled {
            let step = format!("an assistive Click on the disabled {}", self.name(disabled));
            let key = self.keys[disabled].clone();
            self.ax_click(&step, &key)?;
        }
        self.leave_and_return("after an assistive Click away from focus")
    }

    fn app_check(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let Some(app) = &p.app_check else {
            return Ok(());
        };
        let target = p.radios.iter().position(|r| r.name == app.checks);
        let Some(target) = target.filter(|&i| self.enabled(i)) else {
            return self
                .run
                .check("fixture: app_check names an enabled radio", true, false);
        };
        if self.checked == Some(target) {
            let other = self.unchecked_enabled();
            let key = self.keys[other].clone();
            self.focus_key(&format!("focus {}", self.name(other)), &key)?;
            let outcome = Outcome {
                checks: Some(other),
                reached: Some(0),
                ..Outcome::default()
            };
            self.key_step(
                "Space away from the radio the app checks",
                Key::Text(" ".into()),
                PLAIN,
                outcome,
            )?;
        }
        self.focus_key("focus before, away from the group", &p.before_key)?;
        self.checked = Some(target);
        self.ax_click(&format!("the app checks {}", app.checks), &app.button_key)?;
        self.tab_in_and_out("after the app checks")
    }
}

fn radios_of(group: &Value) -> Vec<&Value> {
    group["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["role"] == RADIO)
        .collect()
}
