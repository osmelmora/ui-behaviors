use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode, Runtime};

use super::{
    ExpectedOption, FRAME, LISTBOX, MissingSemantics, PatternError, PatternReport, SETTLE_FRAMES,
    UnsupportedProperty, actions, all, named, states,
};

const BUTTON: &str = "button";
const DIALOG: &str = "dialog";
const ALERT_DIALOG: &str = "alert-dialog";
const TOOLTIP: &str = "tooltip";

pub(super) const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};
pub(super) const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};

/// What an overlay fixture puts around the widget. The trigger sits between two focusable
/// sentinels, so Tab can prove where focus goes around it.
#[derive(Clone, Debug)]
pub struct OverlayFixture {
    /// The trigger, a `button`.
    pub trigger_key: String,
    /// The Tab stop just before the trigger.
    pub before_key: String,
    /// The Tab stop just after the trigger.
    pub after_key: String,
    /// The trigger's name.
    pub name: String,
    /// A focusable, pressable element the open popup doesn't cover, whose accessible name is
    /// the number of presses it has taken.
    pub outside_key: String,
}

/// A non-modal popover.
#[derive(Clone, Debug)]
pub struct PopoverPattern {
    /// The trigger and what sits around it. The open popover is a `dialog` named as the trigger.
    pub fixture: OverlayFixture,
    /// The Tab stops of its content in order, at least three. Two neighbours must be keyed by
    /// the app, not under the popover: Tab between them has to keep it open.
    pub stops: Vec<String>,
    /// One of `stops` that the app keyed: a press on it has to keep the popover open.
    pub app_keyed_stop: String,
    /// A keyed box on the page that holds one unkeyed focusable control and nothing else.
    pub unkeyed_outside_box: String,
    /// A control outside the popover with `preserve_focus_on_press(true)`, so a press on it
    /// moves no focus. Its accessible name is the number of presses it has taken.
    pub keeps_focus_key: String,
}

/// A dialog or an alert dialog, with a title and at least two Tab stops.
#[derive(Clone, Debug)]
pub struct DialogPattern {
    /// The trigger and what sits around it, all hidden while the dialog is open.
    pub fixture: OverlayFixture,
    /// The dialog's title, which names it.
    pub title: String,
    /// The words that must describe the dialog, `None` when nothing does.
    pub description: Option<String>,
    /// The element focus must open on: the `autofocus` one (an alert dialog's cancel action),
    /// else the first Tab stop. One of `stops`.
    pub initial_focus: String,
    /// The Tab stops in order, to prove the trap wraps both ways.
    pub stops: Vec<String>,
    /// A stop that closes the dialog programmatically when pressed.
    pub close_key: String,
    /// A stop that, pressed, turns the fixture's refusal of dismissals on, and pressed again,
    /// off.
    pub refuse_toggle: Option<String>,
}

/// Two triggers with tooltips, so the warm group and one-at-a-time show.
#[derive(Clone, Debug)]
pub struct TooltipPattern {
    /// The first trigger, which the check hovers, presses and reaches by Tab.
    pub trigger_key: String,
    /// The other trigger, hovered while the group is warm.
    pub second_trigger_key: String,
    /// The Tab stop just before the trigger.
    pub before_key: String,
    /// An element away from both triggers and their tooltips, to rest the pointer on.
    pub away_key: String,
    /// The tooltips' words, which describe their triggers.
    pub text: String,
    /// The second trigger's tooltip words.
    pub second_text: String,
    /// Seconds. vercel's: 0.6, 0.4, and a 0.1 leave grace.
    pub delay: f64,
    /// How long the group stays warm after a tooltip hides, in seconds: a hover then shows the next
    /// one at once.
    pub warm_for: f64,
    /// How long a tooltip stays after the pointer leaves its trigger and its content, in seconds.
    pub leave_grace: f64,
}

/// A dialog whose content holds a select-only combobox.
#[derive(Clone, Debug)]
pub struct SelectInDialogPattern {
    /// The dialog's trigger and what sits around it.
    pub dialog: OverlayFixture,
    /// The dialog's title, which names it.
    pub title: String,
    /// The select's trigger, inside the dialog.
    pub select_key: String,
    /// The name the select's open list reads.
    pub select_name: String,
    /// The select's options. Opening the list must put focus on one of them.
    pub options: Vec<ExpectedOption>,
    /// The dialog's Tab stop after the select.
    pub after_select_key: String,
    /// A key the fixture's app handles from anywhere by closing the dialog, as an app would on
    /// a timer or a message: the only way to close the dialog under its open list.
    pub close_dialog_key: Key,
    /// The modifiers held with [`close_dialog_key`](Self::close_dialog_key).
    pub close_dialog_mods: Mods,
}

pub(super) struct PatternRun<'a, S: 'static> {
    pub(super) rt: &'a mut Runtime<S>,
    pub(super) report: PatternReport,
    pub(super) settle_waits_first: f64,
}

impl<'a, S: 'static> PatternRun<'a, S> {
    pub(super) fn new(rt: &'a mut Runtime<S>) -> Self {
        PatternRun {
            rt,
            report: PatternReport {
                assertions: 0,
                unsupported: Vec::new(),
            },
            settle_waits_first: 0.0,
        }
    }

    pub(super) fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        step: &str,
        expected: T,
        observed: T,
    ) -> Result<(), PatternError> {
        self.report.assertions += 1;
        if expected == observed {
            return Ok(());
        }
        Err(PatternError::Assertion {
            step: step.to_owned(),
            expected: format!("{expected:?}"),
            observed: format!("{observed:?}"),
        })
    }

    pub(super) fn missing(&mut self, node_key: &str, semantics: MissingSemantics, expected: &str) {
        self.report.unsupported.push(UnsupportedProperty {
            node_key: Some(node_key.to_owned()),
            semantics,
            expected: expected.to_owned(),
        });
    }

    pub(super) fn settle(&mut self, step: &str) -> Result<Value, PatternError> {
        for _ in 0..(self.settle_waits_first / FRAME).ceil() as usize {
            self.rt.frame(FRAME);
        }
        let mut tree = self.rt.accessibility_json();
        for _ in 0..SETTLE_FRAMES {
            self.rt.frame(FRAME);
            let next = self.rt.accessibility_json();
            if next == tree {
                return Ok(next);
            }
            tree = next;
        }
        Err(PatternError::DidNotSettle {
            step: step.to_owned(),
        })
    }

    pub(super) fn key(&mut self, step: &str, key: Key, mods: Mods) -> Result<Value, PatternError> {
        self.rt.key(KeyEvent { key, mods });
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn key_up(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
    ) -> Result<Value, PatternError> {
        self.rt.key_up(KeyEvent { key, mods });
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn physical_key(
        &mut self,
        step: &str,
        code: PhysicalKeyCode,
        key: Key,
        mods: Mods,
        pressed: bool,
        repeat: bool,
    ) -> Result<Value, PatternError> {
        self.rt.physical_key_input(
            PhysicalInput::Key {
                key: code,
                mods,
                pressed,
                repeat,
                text: None,
                consumed_mods: Mods::default(),
            },
            KeyEvent { key, mods },
            None,
        );
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn space(&mut self, step: &str) -> Result<Value, PatternError> {
        self.key(step, Key::Text(" ".into()), PLAIN)
    }

    pub(super) fn focus(&mut self, step: &str, key: &str) -> Result<Value, PatternError> {
        let key = key.to_owned();
        self.rt.update(move |_, tx| tx.focus(key, true));
        self.rt.frame(FRAME);
        self.settle(step)
    }

    /// [`PatternRun::focus`] as a change that applies at once, so what the widget moves as focus
    /// leaves it lands before the step settles. Rune shows that change with the motion of the
    /// update that moved focus, whatever the widget's focus handler asks for.
    pub(super) fn focus_at_once(&mut self, step: &str, key: &str) -> Result<Value, PatternError> {
        let key = key.to_owned();
        self.rt.update(move |_, tx| {
            tx.focus(key, true);
            tx.instant();
        });
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn point(&mut self, step: &str, key: &str) -> Result<(f32, f32), PatternError> {
        let rects: Vec<[f32; 4]> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        let r = rects[0];
        Ok((r[0] + r[2] / 2.0, r[1] + r[3] / 2.0))
    }

    pub(super) fn hover_at(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_move(x, y);
        self.rt.frame(FRAME);
    }

    pub(super) fn hover(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let point = self.point(step, key)?;
        self.hover_at(point);
        Ok(())
    }

    pub(super) fn click(&mut self, step: &str, key: &str) -> Result<Value, PatternError> {
        let (x, y) = self.point(step, key)?;
        self.hover_at((x, y));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn wait(&mut self, step: &str, seconds: f64) -> Result<Value, PatternError> {
        self.rt.frame(seconds);
        self.settle(step)
    }

    pub(super) fn blur_window(&mut self, step: &str) -> Result<Value, PatternError> {
        self.rt.window_focus(true);
        self.rt.frame(FRAME);
        self.rt.window_focus(false);
        self.rt.frame(FRAME);
        self.settle(step)
    }

    pub(super) fn keyed<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
        key: &str,
    ) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| n["key"] == key);
        self.check(&format!("{step}: one node keyed {key}"), 1, found.len())?;
        Ok(found[0])
    }

    pub(super) fn focused(
        &mut self,
        step: &str,
        key: &str,
        ring: bool,
    ) -> Result<(), PatternError> {
        let focused: Vec<(Option<String>, bool)> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| (e.key, e.focus_visible))
            .collect();
        self.check(
            &format!("{step}: focus and its ring"),
            vec![(Some(key.to_owned()), ring)],
            focused,
        )
    }

    pub(super) fn nothing_focused(&mut self, step: &str) -> Result<(), PatternError> {
        let elements = self.rt.elements().into_iter();
        let focused: Vec<Option<String>> = elements.filter(|e| e.focused).map(|e| e.key).collect();
        self.check(&format!("{step}: nothing has focus"), vec![], focused)
    }

    pub(super) fn presses(
        &mut self,
        step: &str,
        tree: &Value,
        key: &str,
    ) -> Result<u64, PatternError> {
        let node = self.keyed(step, tree, key)?;
        let count = node["name"].as_str().and_then(|name| name.parse().ok());
        self.check(
            &format!("{step}: {key} is named by its press count"),
            true,
            count.is_some(),
        )?;
        Ok(count.unwrap_or_default())
    }

    pub(super) fn trigger(
        &mut self,
        step: &str,
        tree: &Value,
        f: &OverlayFixture,
        state: &str,
    ) -> Result<(), PatternError> {
        let trigger = self.keyed(step, tree, &f.trigger_key)?;
        self.check(
            &format!("{step}: trigger role"),
            BUTTON,
            trigger["role"].as_str().unwrap_or_default(),
        )?;
        self.check(
            &format!("{step}: trigger name"),
            f.name.as_str(),
            trigger["name"].as_str().unwrap_or_default(),
        )?;
        self.check(
            &format!("{step}: trigger is {state}"),
            true,
            states(trigger).contains(&state),
        )
    }

    pub(super) fn one_tab_stop(&mut self, f: &OverlayFixture) -> Result<(), PatternError> {
        self.focus("focus the sentinel before", &f.before_key)?;
        self.key("Tab onto the trigger", Key::Tab, PLAIN)?;
        self.focused("Tab onto the trigger", &f.trigger_key, true)?;
        self.key("Tab past the closed trigger", Key::Tab, PLAIN)?;
        self.focused("Tab past the closed trigger", &f.after_key, true)
    }

    pub(super) fn count(
        &mut self,
        step: &str,
        tree: &Value,
        role: &str,
        name: &str,
        expected: usize,
    ) -> Result<(), PatternError> {
        let found = all(tree, |n| n["role"] == role && n["name"] == name).len();
        self.check(&format!("{step}: {role}s named {name}"), expected, found)
    }
}

pub(super) fn check_popover<S: 'static>(
    rt: &mut Runtime<S>,
    p: &PopoverPattern,
) -> Result<PatternReport, PatternError> {
    let mut check = PopoverCheck {
        run: PatternRun::new(rt),
        p,
    };
    check.run()?;
    check.run.report.result()
}

struct PopoverCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a PopoverPattern,
}

impl<S: 'static> PopoverCheck<'_, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let (p, f) = (self.p, &self.p.fixture);
        let owned = format!("{}/", f.trigger_key);
        assert!(
            p.stops
                .windows(2)
                .any(|pair| pair.iter().all(|key| !key.starts_with(&owned))),
            "fixture needs two neighbouring stops keyed by the app"
        );
        let first = &p.stops[0];

        let tree = self.run.settle("closed")?;
        self.run.trigger("closed", &tree, f, "collapsed")?;
        self.run.count("closed", &tree, DIALOG, &f.name, 0)?;
        self.run.one_tab_stop(f)?;

        self.open_by_keyboard("Enter opens")?;
        self.run
            .key("Shift-Tab from the first stop", Key::Tab, SHIFT)?;
        self.run
            .focused("Shift-Tab from the first stop", &f.trigger_key, true)?;
        self.expect_open_with_expanded_trigger("Shift-Tab from the first stop", true)?;
        self.run.key("Tab from the open trigger", Key::Tab, PLAIN)?;
        self.run.focused("Tab from the open trigger", first, true)?;

        for stop in &p.stops[1..] {
            let step = format!("Tab onto {stop}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, stop, true)?;
            self.expect_open_with_expanded_trigger(&step, true)?;
        }
        self.run.key("Tab from the last stop", Key::Tab, PLAIN)?;
        self.expect_open_with_expanded_trigger("Tab from the last stop", false)?;
        self.run
            .focused("Tab from the last stop", &f.after_key, true)?;

        self.open_by_keyboard("reopen for Shift-Tab")?;
        self.run
            .key("Shift-Tab back to the trigger", Key::Tab, SHIFT)?;
        self.run
            .key("Shift-Tab from the open trigger", Key::Tab, SHIFT)?;
        self.expect_open_with_expanded_trigger("Shift-Tab from the open trigger", false)?;
        self.run
            .focused("Shift-Tab from the open trigger", &f.before_key, true)?;

        self.run.click("a press opens", &f.trigger_key)?;
        self.expect_open_with_expanded_trigger("a press opens", true)?;
        self.run.focused("a press opens", first, false)?;
        self.run.key("Escape", Key::Escape, PLAIN)?;
        self.expect_open_with_expanded_trigger("Escape", false)?;
        self.run.focused("Escape", &f.trigger_key, false)?;

        self.open_by_keyboard("reopen for a press inside")?;
        self.run
            .click("a press on an app-keyed stop", &p.app_keyed_stop)?;
        self.expect_open_with_expanded_trigger("a press on an app-keyed stop", true)?;
        self.run
            .focused("a press on an app-keyed stop", &p.app_keyed_stop, false)?;

        let tree = self.run.settle("before a press outside")?;
        let taken = self.run.presses("outside", &tree, &f.outside_key)?;
        let tree = self.run.click("a press outside", &f.outside_key)?;
        self.expect_open_with_expanded_trigger("a press outside", false)?;
        let now = self.run.presses("a press outside", &tree, &f.outside_key)?;
        self.run
            .check("a press outside goes through", taken + 1, now)?;

        self.open_by_keyboard("reopen for an unkeyed control")?;
        self.run
            .click("a press on an unkeyed page control", &p.unkeyed_outside_box)?;
        self.expect_open_with_expanded_trigger("a press on an unkeyed page control", false)?;

        self.open_by_keyboard("reopen for the trigger")?;
        self.run.click("a press on the trigger", &f.trigger_key)?;
        self.expect_open_with_expanded_trigger("a press on the trigger", false)?;
        self.run
            .focused("a press on the trigger", &f.trigger_key, false)?;

        self.open_by_keyboard("reopen for window blur")?;
        self.run.blur_window("window blur")?;
        self.expect_open_with_expanded_trigger("window blur", true)?;

        let tree = self.run.settle("before a press that moves no focus")?;
        let kept = self.run.presses("kept", &tree, &p.keeps_focus_key)?;
        let tree = self
            .run
            .click("a press that moves no focus", &p.keeps_focus_key)?;
        let now = self
            .run
            .presses("a press that moves no focus", &tree, &p.keeps_focus_key)?;
        self.run
            .check("a press that moves no focus is taken", kept + 1, now)?;
        let step = "a press that moves no focus";
        self.expect_open_with_expanded_trigger(step, false)?;
        self.run.focused(step, &f.trigger_key, false)
    }

    fn expect_open_with_expanded_trigger(
        &mut self,
        step: &str,
        open: bool,
    ) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let tree = self.run.settle(step)?;
        self.run
            .count(step, &tree, DIALOG, &f.name, usize::from(open))?;
        let state = if open { "expanded" } else { "collapsed" };
        self.run.trigger(step, &tree, f, state)?;
        let trigger = self.run.keyed(step, &tree, &f.trigger_key)?;
        let (popup, controls) = (
            trigger["hasPopup"].as_str().unwrap_or_default().to_owned(),
            super::named(trigger, "controls"),
        );
        self.run
            .check(&format!("{step}: the trigger's hasPopup"), DIALOG, &popup)?;
        if open {
            let shown: Vec<String> = all(&tree, |n| {
                n["role"] == DIALOG && n["name"] == f.name.as_str()
            })
            .iter()
            .filter_map(|n| n["key"].as_str().map(str::to_owned))
            .collect();
            self.run
                .check(&format!("{step}: the trigger controls it"), shown, controls)?;
        }
        for dialog in all(&tree, |n| {
            n["role"] == DIALOG && n["name"] == f.name.as_str()
        }) {
            self.run.check(
                &format!("{step}: the popover is not modal"),
                false,
                states(dialog).contains(&"modal"),
            )?;
        }
        Ok(())
    }

    fn open_by_keyboard(&mut self, step: &str) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        self.run.focus(step, &f.trigger_key)?;
        self.run.key(step, Key::Enter, PLAIN)?;
        self.expect_open_with_expanded_trigger(step, true)?;
        self.run.focused(step, &self.p.stops[0], true)
    }
}

pub(super) fn check_dialog<S: 'static>(
    rt: &mut Runtime<S>,
    p: &DialogPattern,
    alert: bool,
) -> Result<PatternReport, PatternError> {
    check_dialog_waiting(rt, p, alert, 0.0)
}

/// [`check_dialog`] for a dialog that moves on a spring, as a drawer showing the control focus
/// moves to: each step waits `spring_seconds` before it reads the window.
pub(super) fn check_dialog_waiting<S: 'static>(
    rt: &mut Runtime<S>,
    p: &DialogPattern,
    alert: bool,
    spring_seconds: f64,
) -> Result<PatternReport, PatternError> {
    let mut run = PatternRun::new(rt);
    run.settle_waits_first = spring_seconds;
    let mut check = DialogCheck {
        run,
        p,
        role: if alert { ALERT_DIALOG } else { DIALOG },
        alert,
    };
    check.run()?;
    check.run.report.result()
}

struct DialogCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a DialogPattern,
    role: &'static str,
    alert: bool,
}

impl<S: 'static> DialogCheck<'_, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let (p, f) = (self.p, &self.p.fixture);
        let at = p
            .stops
            .iter()
            .position(|stop| *stop == p.initial_focus)
            .expect("fixture's initial focus is one of its stops");
        let n = p.stops.len();

        let tree = self.run.settle("closed")?;
        self.run.trigger("closed", &tree, f, "collapsed")?;
        self.run.count("closed", &tree, self.role, &p.title, 0)?;
        let taken = self.run.presses("closed", &tree, &f.outside_key)?;
        self.run.one_tab_stop(f)?;

        self.open("Enter opens")?;
        for step in 1..=n {
            let stop = &p.stops[(at + step) % n];
            self.run.key("Tab", Key::Tab, PLAIN)?;
            self.run.focused(&format!("Tab onto {stop}"), stop, true)?;
        }
        for step in 1..=n {
            let stop = &p.stops[(at + n - step) % n];
            self.run.key("Shift-Tab", Key::Tab, SHIFT)?;
            self.run
                .focused(&format!("Shift-Tab onto {stop}"), stop, true)?;
        }

        let tree = self.run.click("a press outside", &f.outside_key)?;
        if self.alert {
            self.run
                .count("a press outside", &tree, self.role, &p.title, 1)?;
        } else {
            self.closed("a press outside", &tree, false)?;
            self.open("reopen after a press outside")?;
        }
        let tree = self.run.key("Escape", Key::Escape, PLAIN)?;
        self.closed("Escape", &tree, true)?;
        let now = self.run.presses("Escape", &tree, &f.outside_key)?;
        self.run
            .check("the press outside reached nothing", taken, now)?;

        if let Some(toggle) = &p.refuse_toggle {
            self.open("reopen to refuse")?;
            self.run.focus("focus the refusal toggle", toggle)?;
            self.run.space("turn refusal on")?;
            let tree = self.run.key("a refused Escape", Key::Escape, PLAIN)?;
            self.run
                .count("a refused Escape", &tree, self.role, &p.title, 1)?;
            self.run.focused("a refused Escape", toggle, true)?;
            self.run.space("turn refusal off")?;
            let tree = self.run.key("Escape once allowed", Key::Escape, PLAIN)?;
            self.closed("Escape once allowed", &tree, true)?;
        }

        self.open("reopen for the close button")?;
        self.run.focus("focus the close button", &p.close_key)?;
        let tree = self.run.space("the close button")?;
        self.closed("the close button", &tree, true)?;

        self.open("reopen for window blur")?;
        let tree = self.run.blur_window("window blur")?;
        self.run
            .count("window blur", &tree, self.role, &p.title, 1)?;
        let tree = self.run.key("Escape after blur", Key::Escape, PLAIN)?;
        self.trigger_back("Escape after blur", &tree)
    }

    /// Opens it from the trigger with Enter, and checks it as every open must read: one modal
    /// dialog, named by its title and described by its description, with focus on its initial
    /// stop. A reader stays inside a modal dialog, and the page leaves the tree, the trigger
    /// with it. The dialog pattern asks no `expanded` of the trigger: it reads collapsed on
    /// every close.
    fn open(&mut self, step: &str) -> Result<Value, PatternError> {
        let (p, f) = (self.p, &self.p.fixture);
        self.run.focus(step, &f.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.run.count(step, &tree, self.role, &p.title, 1)?;
        self.run.focused(step, &p.initial_focus, true)?;
        let dialog = all(&tree, |d| {
            d["role"] == self.role && d["name"] == p.title.as_str()
        })[0];
        self.run.check(
            &format!("{step}: the dialog is modal"),
            true,
            states(dialog).contains(&"modal"),
        )?;
        self.run.check(
            &format!("{step}: described by its description"),
            p.description.as_deref(),
            dialog["description"].as_str(),
        )?;
        for key in [&f.trigger_key, &f.before_key, &f.after_key, &f.outside_key] {
            self.run.check(
                &format!("{step}: the modal hides {key}"),
                0,
                all(&tree, |n| n["key"] == key.as_str()).len(),
            )?;
        }
        Ok(tree)
    }

    fn closed(&mut self, step: &str, tree: &Value, ring: bool) -> Result<(), PatternError> {
        self.trigger_back(step, tree)?;
        self.run.focused(step, &self.p.fixture.trigger_key, ring)
    }

    /// Closed, and the trigger back in the tree as it was: collapsed, and opening a dialog.
    fn trigger_back(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let (p, f) = (self.p, &self.p.fixture);
        self.run.count(step, tree, self.role, &p.title, 0)?;
        self.run.trigger(step, tree, f, "collapsed")?;
        let trigger = self.run.keyed(step, tree, &f.trigger_key)?;
        let popup = trigger["hasPopup"].as_str().unwrap_or_default().to_owned();
        self.run
            .check(&format!("{step}: hasPopup"), "dialog", &popup)
    }
}

pub(super) fn check_tooltip<S: 'static>(
    rt: &mut Runtime<S>,
    p: &TooltipPattern,
) -> Result<PatternReport, PatternError> {
    let mut check = TooltipCheck {
        run: PatternRun::new(rt),
        p,
    };
    check.run()?;
    check.run.report.result()
}

struct TooltipCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a TooltipPattern,
}

impl<S: 'static> TooltipCheck<'_, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let early = p.delay - 0.05;

        let tree = self.run.settle("at rest")?;
        self.shown("at rest", &tree, None)?;

        self.run.hover("hover", &p.trigger_key)?;
        let tree = self.run.wait("before the delay", early)?;
        self.shown("before the delay", &tree, None)?;
        let tree = self.run.wait("after the delay", 0.1)?;
        self.shown("after the delay", &tree, Some(&p.text))?;

        let tooltip = all(&tree, |n| n["role"] == TOOLTIP)[0];
        let content = center(tooltip);
        self.run.hover_at(content);
        let tree = self.run.wait("on the content", 1.0)?;
        self.shown("on the content", &tree, Some(&p.text))?;

        self.run.hover("leave both", &p.away_key)?;
        let tree = self.run.wait("within the grace", p.leave_grace / 2.0)?;
        self.shown("within the grace", &tree, Some(&p.text))?;
        let tree = self.run.wait("after the grace", p.leave_grace)?;
        self.shown("after the grace", &tree, None)?;

        self.run.wait("while warm", p.warm_for / 2.0)?;
        self.run
            .hover("the second trigger", &p.second_trigger_key)?;
        let tree = self.run.settle("the second trigger while warm")?;
        self.shown("the second trigger while warm", &tree, Some(&p.second_text))?;

        self.run.hover("leave the second", &p.away_key)?;
        let cooled = p.leave_grace + p.warm_for + 0.1;
        let tree = self.run.wait("cooling", cooled)?;
        self.shown("cooling", &tree, None)?;
        self.run.hover("hover once cooled", &p.trigger_key)?;
        let tree = self.run.wait("cooled, before the delay", early)?;
        self.shown("cooled, before the delay", &tree, None)?;
        let tree = self.run.wait("cooled, after the delay", 0.1)?;
        self.shown("cooled, after the delay", &tree, Some(&p.text))?;

        let tree = self.run.click("a press", &p.trigger_key)?;
        self.shown("a press", &tree, None)?;
        let tree = self.run.wait("resting after a press", p.delay * 2.0)?;
        self.shown("resting after a press", &tree, None)?;
        self.run.hover("leave after a press", &p.away_key)?;
        self.run.wait("away after a press", cooled)?;
        self.run.hover("back after a press", &p.trigger_key)?;
        let tree = self.run.wait("back after a press", p.delay + 0.05)?;
        self.shown("back after a press", &tree, Some(&p.text))?;
        self.run.hover("leave again", &p.away_key)?;
        self.run.wait("leave again", cooled)?;

        self.run.focus("focus the stop before", &p.before_key)?;
        let tree = self.run.key("Tab onto the trigger", Key::Tab, PLAIN)?;
        self.shown("Tab onto the trigger", &tree, Some(&p.text))?;
        let tree = self.run.key("Escape", Key::Escape, PLAIN)?;
        self.shown("Escape", &tree, None)?;
        self.run.focused("Escape", &p.trigger_key, true)?;

        self.run.focus("refocus the stop before", &p.before_key)?;
        let tree = self.run.key("Tab onto it again", Key::Tab, PLAIN)?;
        self.shown("Tab onto it again", &tree, Some(&p.text))?;
        let tree = self.run.focus("focus leaves", &p.before_key)?;
        self.shown("focus leaves", &tree, None)?;

        self.run.wait("cool before blur", cooled)?;
        self.run.hover("hover before blur", &p.trigger_key)?;
        let tree = self.run.wait("hover before blur", p.delay + 0.05)?;
        self.shown("hover before blur", &tree, Some(&p.text))?;
        let tree = self.run.blur_window("window blur")?;
        self.shown("window blur", &tree, None)?;

        self.run.missing(
            &p.trigger_key,
            MissingSemantics::TooltipReadOnce,
            "unverified",
        );
        Ok(())
    }

    fn shown(&mut self, step: &str, tree: &Value, text: Option<&str>) -> Result<(), PatternError> {
        let p = self.p;
        let names: Vec<&str> = all(tree, |n| n["role"] == TOOLTIP)
            .into_iter()
            .filter_map(|n| n["name"].as_str())
            .collect();
        self.run.check(
            &format!("{step}: tooltips in the tree"),
            text.into_iter().collect::<Vec<_>>(),
            names,
        )?;
        for (key, words) in [
            (&p.trigger_key, &p.text),
            (&p.second_trigger_key, &p.second_text),
        ] {
            let trigger = self.run.keyed(step, tree, key)?;
            let described = (text == Some(words.as_str())).then_some(words.as_str());
            self.run.check(
                &format!("{step}: description of {key}"),
                described,
                trigger["description"].as_str(),
            )?;
        }
        Ok(())
    }
}

pub(super) fn center(node: &Value) -> (f32, f32) {
    let b: Vec<f32> = node["bounds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_f64())
        .map(|v| v as f32)
        .collect();
    (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0)
}

pub(super) fn check_select_in_dialog<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SelectInDialogPattern,
) -> Result<PatternReport, PatternError> {
    let mut check = NestingCheck {
        run: PatternRun::new(rt),
        p,
    };
    check.run()?;
    check.run.report.result()
}

struct NestingCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a SelectInDialogPattern,
}

impl<S: 'static> NestingCheck<'_, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let (p, f) = (self.p, &self.p.dialog);

        let step = "open both";
        let tree = self.open_both(step)?;
        // The list is modal. Rune keeps the dialog around it, and the select, readable but inert.
        self.run.count(step, &tree, DIALOG, &p.title, 1)?;
        let list: Vec<String> = all(&tree, |n| {
            n["role"] == LISTBOX && n["name"] == p.select_name.as_str()
        })
        .iter()
        .filter_map(|n| n["key"].as_str().map(str::to_owned))
        .collect();
        let select = self.run.keyed(step, &tree, &p.select_key)?;
        self.run.check(
            &format!("{step}: the select is expanded"),
            true,
            states(select).contains(&"expanded"),
        )?;
        self.run.check(
            &format!("{step}: the select controls its list"),
            list,
            named(select, "controls"),
        )?;
        self.run.check(
            &format!("{step}: the list leaves the select inert"),
            Vec::<&str>::new(),
            actions(select),
        )?;

        let tree = self.run.key("Tab in the list", Key::Tab, PLAIN)?;
        self.levels("Tab in the list", &tree, true, false)?;
        self.run
            .focused("Tab in the list", &p.after_select_key, true)?;

        self.open_list("reopen the list for a press")?;
        let tree = self
            .run
            .click("a press on the dialog", &p.after_select_key)?;
        self.levels("a press on the dialog", &tree, true, false)?;

        self.open_list("reopen the list for Escape")?;
        let tree = self.run.key("Escape in the list", Key::Escape, PLAIN)?;
        self.levels("Escape in the list", &tree, true, false)?;
        self.run
            .focused("Escape in the list", &p.select_key, true)?;
        let dialog = all(&tree, |n| n["role"] == DIALOG)[0];
        self.run.check(
            "Escape in the list: the dialog is modal again",
            true,
            states(dialog).contains(&"modal"),
        )?;
        let tree = self.run.key("Escape in the dialog", Key::Escape, PLAIN)?;
        self.levels("Escape in the dialog", &tree, false, false)?;
        self.run
            .focused("Escape in the dialog", &f.trigger_key, true)?;

        self.open_both("reopen both")?;
        let tree = self.run.key(
            "the app closes the dialog under its list",
            p.close_dialog_key.clone(),
            p.close_dialog_mods,
        )?;
        self.levels("the app closes the dialog", &tree, false, false)?;
        self.run
            .trigger("the app closes the dialog", &tree, f, "collapsed")?;

        self.run
            .focus("focus the dialog's trigger", &f.trigger_key)?;
        let tree = self.run.key("reopen the dialog", Key::Enter, PLAIN)?;
        self.levels("reopen the dialog", &tree, true, false)?;
        let select = self.run.keyed("reopen the dialog", &tree, &p.select_key)?;
        self.run.check(
            "reopen the dialog: the select closed with it",
            true,
            states(select).contains(&"collapsed"),
        )?;

        let popup = select["hasPopup"].as_str().unwrap_or_default().to_owned();
        self.run.check(
            "reopen the dialog: the select's hasPopup",
            "listbox",
            &popup,
        )
    }

    fn open_both(&mut self, step: &str) -> Result<Value, PatternError> {
        let f = &self.p.dialog;
        self.run.focus(step, &f.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.levels(step, &tree, true, false)?;
        self.open_list(step)
    }

    fn open_list(&mut self, step: &str) -> Result<Value, PatternError> {
        let p = self.p;
        self.run.focus(step, &p.select_key)?;
        let tree = self.run.key(step, Key::Down, PLAIN)?;
        self.run.count(step, &tree, LISTBOX, &p.select_name, 1)?;
        let names: Vec<&str> = p.options.iter().map(|o| o.name.as_str()).collect();
        let on_option = all(&tree, |n| states(n).contains(&"focused"))
            .first()
            .and_then(|n| n["name"].as_str())
            .is_some_and(|name| names.contains(&name));
        self.run
            .check(&format!("{step}: focus is on an option"), true, on_option)?;
        Ok(tree)
    }

    fn levels(
        &mut self,
        step: &str,
        tree: &Value,
        dialog: bool,
        list: bool,
    ) -> Result<(), PatternError> {
        let p = self.p;
        self.run
            .count(step, tree, DIALOG, &p.title, usize::from(dialog))?;
        self.run
            .count(step, tree, LISTBOX, &p.select_name, usize::from(list))
    }
}
