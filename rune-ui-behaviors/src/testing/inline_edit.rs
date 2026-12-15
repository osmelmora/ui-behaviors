use rune::accesskit::{Action, ActionData};
use rune::{Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, all};

const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const TEXT_INPUT: &str = "text-input";
const TEXT_AREA: &str = "multiline-text-input";

/// One value an [`InlineEditPattern`] shows.
#[derive(Clone, Debug)]
pub struct ExpectedInlineValue {
    /// The element that shows the value.
    pub key: String,
    /// The element's role in the tree, such as `list-item`.
    pub role: String,
    /// The value's text at the start, which a reader reads: the element's name, or the text in
    /// it where Rune gives an element that takes no focus no name.
    pub text: String,
    /// The accessible name of the input while this value is edited.
    pub input_name: String,
    /// `false` for a value that can't be edited.
    pub editable: bool,
    /// Text the app refuses to save as this value, such as an empty one. `None` when it takes
    /// any.
    pub refuses: Option<String>,
}

/// Values edited where they're shown, between two focusable sentinels. It has no APG pattern;
/// the rules are vercel's inline edit's.
///
/// A shown value keeps the role and the name the app gives it. One that can be edited is a Tab
/// stop, says how to edit it and offers an action that does. Enter, F2, a double click and that
/// action put a text field in its place, or inside it, with the value's text selected; a
/// character starts over with it, the caret after it, and loses none typed right after. Space
/// and keys with Control, Alt or Command reach the app and start nothing. A value that can't be
/// edited says neither, and a double click on it starts nothing.
///
/// In the field, Enter and Tab save the text and Escape puts the old one back, with focus on
/// the value again and no default button pressed. A press elsewhere saves and leaves focus where
/// it went. Text left as it was isn't saved again. Shift+Enter is a new line in a field of
/// several lines, and saves in one of a single line. Text the app refuses keeps the field open
/// with focus in it, unless a press left it, when focus stays where it went. An Enter held on it
/// asks the app once.
///
/// After every step it reads each shown value's role, name, description and action, the field's
/// role, name, text, and selection while it has focus, and three counts the fixture shows in
/// the tree, each as the name of an element.
#[derive(Clone, Debug)]
pub struct InlineEditPattern {
    /// The values in Tab order, with at least one that can be edited. Nothing else between the
    /// sentinels takes focus.
    pub values: Vec<ExpectedInlineValue>,
    /// The text field, while a value is edited.
    pub input_key: String,
    /// The field takes several lines.
    pub multiline: bool,
    /// What a value that can be edited reads as its description, such as "Press Enter to edit".
    pub hint: String,
    /// The name of the accessibility action that starts editing, such as "Edit".
    pub action: String,
    /// Two texts the app saves for every value, at least two characters each, unlike each other
    /// and every value's text at the start.
    pub texts: [String; 2],
    /// The focusable control before the values, in tree order.
    pub before_key: String,
    /// The focusable control after the values.
    pub after_key: String,
    /// Named by how often the app was asked to save, refusals counted.
    pub saves_key: String,
    /// Named by how many keys reached the app's own key handler on an element around the values.
    pub keys_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &InlineEditPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.expect("start")?;
    c.tab_order()?;
    let editable: Vec<usize> = (0..p.values.len())
        .filter(|&i| p.values[i].editable)
        .collect();
    for &value in &editable {
        c.starts(value)?;
        c.keys_left_to_the_app(value)?;
        c.saves(value)?;
        c.leaves(value)?;
        c.refused(value)?;
    }
    c.fixed_values()?;
    c.expect("the end")?;
    c.run.report.result()
}

/// The value being edited, as the field should read.
#[derive(Clone)]
struct Editing {
    value: usize,
    text: String,
    /// The selection in characters, checked while the field has focus.
    selection: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Counts {
    saves: u64,
    keys: u64,
    defaults: u64,
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p InlineEditPattern,
    texts: Vec<String>,
    editing: Option<Editing>,
    counts: Counts,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p InlineEditPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.check(
            "fixture: a value that can be edited",
            true,
            p.values.iter().any(|v| v.editable),
        )?;
        let [first, second] = &p.texts;
        let starts = p.values.iter().map(|v| v.text.as_str());
        let others: Vec<&str> = starts.chain([first.as_str()]).collect();
        run.check(
            "fixture: two texts of two characters or more, unlike each other and the values",
            true,
            p.texts.iter().all(|t| t.chars().count() >= 2)
                && !others.contains(&second.as_str())
                && !others[..p.values.len()].contains(&first.as_str()),
        )?;
        let mut c = Check {
            run,
            p,
            texts: p.values.iter().map(|v| v.text.clone()).collect(),
            editing: None,
            counts: Counts::default(),
        };
        let tree = c.run.settle("start")?;
        c.counts = c.read_counts("start", &tree)?;
        Ok(c)
    }

    fn read_counts(&mut self, step: &str, tree: &Value) -> Result<Counts, PatternError> {
        let p = self.p;
        Ok(Counts {
            saves: self.run.presses(step, tree, &p.saves_key)?,
            keys: self.run.presses(step, tree, &p.keys_key)?,
            defaults: self.run.presses(step, tree, &p.default_button_key)?,
        })
    }

    /// The tree once it's still. Rune runs the view again after a key only when a handler took
    /// it, and the keys counted here are the ones no handler took.
    fn settle(&mut self, step: &str) -> Result<Value, PatternError> {
        self.run.rt.invalidate();
        self.run.settle(step)
    }

    fn expect(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.settle(step)?;
        self.expect_field(step, &tree)?;
        for value in 0..self.p.values.len() {
            if self.editing.as_ref().is_none_or(|e| e.value != value) {
                self.expect_shown(step, &tree, value)?;
            }
        }
        let counts = self.read_counts(step, &tree)?;
        self.run.check(
            &format!("{step}: saves, keys that reached the app and default presses"),
            self.counts,
            counts,
        )
    }

    fn expect_shown(&mut self, step: &str, tree: &Value, value: usize) -> Result<(), PatternError> {
        let p = self.p;
        let expected = &p.values[value];
        let node = self.run.keyed(step, tree, &expected.key)?;
        let read = |at: &str| node[at].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: {} reads its role and its text", expected.key),
            (expected.role.clone(), self.texts[value].clone()),
            (read("role"), shown_text(node)),
        )?;
        let words = match expected.editable {
            true => (p.hint.clone(), vec![p.action.clone()]),
            false => (String::new(), vec![]),
        };
        self.run.check(
            &format!(
                "{step}: {} says whether and how it can be edited",
                expected.key
            ),
            words,
            (read("description"), action_names(node)),
        )
    }

    fn expect_field(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let fields = all(tree, |n| n["key"] == p.input_key.as_str());
        let drawn = usize::from(self.editing.is_some());
        self.run
            .check(&format!("{step}: text fields"), drawn, fields.len())?;
        let (Some(editing), Some(&field)) = (self.editing.clone(), fields.first()) else {
            return Ok(());
        };
        let role = if p.multiline { TEXT_AREA } else { TEXT_INPUT };
        let read = |at: &str| field[at].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: the field's role, name and text"),
            (
                role.to_owned(),
                p.values[editing.value].input_name.clone(),
                editing.text.clone(),
            ),
            (read("role"), read("name"), read("value")),
        )?;
        let Some(selection) = editing.selection else {
            return Ok(());
        };
        self.focus_is_on(step, &p.input_key)?;
        // Rune gives an empty field no selection, and each line its own characters.
        if editing.text.is_empty() || editing.text.contains('\n') {
            return Ok(());
        }
        let at = |i: usize| field["selection"][i].as_u64().map(|n| n as usize);
        self.run.check(
            &format!("{step}: the field's selection, in characters"),
            (Some(selection.0), Some(selection.1)),
            (at(1), at(3)),
        )
    }

    /// Focus is on `key`, whether or not it shows its ring: a press or an accessibility action
    /// shows none.
    fn focus_is_on(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let elements = self.run.rt.elements().into_iter();
        let focused: Vec<Option<String>> = elements.filter(|e| e.focused).map(|e| e.key).collect();
        self.run.check(
            &format!("{step}: focus"),
            vec![Some(key.to_owned())],
            focused,
        )
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.run.focus("focus the sentinel before", &p.before_key)?;
        for value in p.values.iter().filter(|v| v.editable) {
            let step = format!("Tab onto {}", value.key);
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, &value.key, true)?;
        }
        let step = "Tab past the values";
        self.run.key(step, Key::Tab, PLAIN)?;
        self.run.focused(step, &p.after_key, true)?;
        // The app hears each Tab too, which counts by how much of the page its handler is on.
        let tree = self.settle(step)?;
        self.counts = self.read_counts(step, &tree)?;
        Ok(())
    }

    /// Focuses the value, whose keys then reach it.
    fn focus_value(&mut self, value: usize) -> Result<(), PatternError> {
        let key = &self.p.values[value].key;
        self.run.focus(&format!("focus {key}"), key).map(drop)
    }

    /// The field opens on the value's text, selected.
    fn opens(&mut self, step: &str, value: usize) -> Result<(), PatternError> {
        let text = self.texts[value].clone();
        let end = text.chars().count();
        self.editing = Some(Editing {
            value,
            text,
            selection: Some((0, end)),
        });
        self.expect(step)
    }

    fn press_enter_to_open(&mut self, step: &str, value: usize) -> Result<(), PatternError> {
        self.focus_value(value)?;
        self.run.key(step, Key::Enter, PLAIN)?;
        self.opens(step, value)
    }

    /// The field closes, and focus is on the value again, with the ring after a key.
    fn closes(&mut self, step: &str) -> Result<(), PatternError> {
        let Some(editing) = self.editing.take() else {
            return Ok(());
        };
        self.expect(step)?;
        let key = &self.p.values[editing.value].key;
        self.run.focused(step, key, true)
    }

    fn escape(&mut self, step: &str) -> Result<(), PatternError> {
        self.run.key(step, Key::Escape, PLAIN)?;
        self.closes(step)
    }

    /// Types `text` over everything in the field, a key a character.
    fn types(&mut self, step: &str, text: &str) -> Result<(), PatternError> {
        self.run.key(step, Key::Command('a'), CMD)?;
        self.run.key(step, Key::Backspace, PLAIN)?;
        for c in text.chars() {
            self.run.key(step, Key::Text(c.to_string()), PLAIN)?;
        }
        let end = text.chars().count();
        if let Some(editing) = &mut self.editing {
            editing.text = text.to_owned();
            editing.selection = Some((end, end));
        }
        self.expect(step)
    }

    /// The field's text becomes the value's, after one save.
    fn saved(&mut self) {
        if let Some(editing) = &self.editing {
            self.texts[editing.value] = editing.text.clone();
            self.counts.saves += 1;
        }
    }

    /// The text of the two that `value` doesn't have now.
    fn other_text(&self, value: usize) -> String {
        let [first, second] = &self.p.texts;
        let other = if self.texts[value] == *first {
            second
        } else {
            first
        };
        other.clone()
    }

    fn starts(&mut self, value: usize) -> Result<(), PatternError> {
        let p = self.p;
        let key = &p.values[value].key;
        for (name, start) in [("Enter", Key::Enter), ("F2", Key::Function(2))] {
            let step = format!("{name} on {key} edits its text, selected");
            self.focus_value(value)?;
            self.run.key(&step, start, PLAIN)?;
            self.opens(&step, value)?;
            let text = self.other_text(value);
            self.types("typing in the field", &text)?;
            self.escape(&format!("Escape after {name} puts the text back"))?;
        }

        let step = format!("a double click on {key} edits its text, selected");
        self.double_click(&step, key)?;
        self.opens(&step, value)?;
        self.escape("Escape after a double click")?;

        let step = format!(
            "the {:?} action on {key} edits its text, selected",
            p.action
        );
        let tree = self.run.settle(&step)?;
        let node = self.run.keyed(&step, &tree, key)?;
        if let Some(id) = action_id(node, &p.action) {
            let data = Some(ActionData::CustomAction(id));
            let rt = &mut self.run.rt;
            rt.accessibility_action(key, Action::CustomAction, data);
        }
        self.run.rt.frame(FRAME);
        self.opens(&step, value)?;
        self.escape("Escape after the action")?;

        let step = format!("characters typed on {key} start over");
        let text = self.other_text(value);
        self.focus_value(value)?;
        for c in text.chars() {
            self.run.rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: PLAIN,
            });
        }
        self.run.rt.frame(FRAME);
        let end = text.chars().count();
        self.editing = Some(Editing {
            value,
            text,
            selection: Some((end, end)),
        });
        self.expect(&step)?;
        self.escape("Escape after typing")
    }

    fn double_click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let apart = self.run.rt.double_click_interval + FRAME;
        self.run.rt.frame(apart);
        let (x, y) = self.run.point(step, key)?;
        self.run.hover_at((x, y));
        for _ in 0..2 {
            self.run.rt.pointer_down(x, y);
            self.run.rt.pointer_up(x, y);
            self.run.rt.frame(FRAME);
        }
        Ok(())
    }

    fn keys_left_to_the_app(&mut self, value: usize) -> Result<(), PatternError> {
        let key = &self.p.values[value].key;
        self.focus_value(value)?;
        let space = Key::Text(" ".into());
        for (name, pressed, mods) in [
            ("Space", space, PLAIN),
            ("Control+X", Key::Text("x".into()), CTRL),
            ("Alt+X", Key::Text("x".into()), ALT),
            ("Command+J", Key::Command('j'), CMD),
            ("Control+F2", Key::Function(2), CTRL),
        ] {
            let step = format!("{name} on {key} reaches the app");
            self.run.key(&step, pressed, mods)?;
            self.counts.keys += 1;
            self.expect(&step)?;
        }
        Ok(())
    }

    fn saves(&mut self, value: usize) -> Result<(), PatternError> {
        let key = &self.p.values[value].key;
        let shift_enter = match self.p.multiline {
            true => None,
            false => Some(("Shift+Enter", Key::Enter, SHIFT)),
        };
        let ends = [("Enter", Key::Enter, PLAIN), ("Tab", Key::Tab, PLAIN)];
        for (name, end, mods) in ends.into_iter().chain(shift_enter) {
            self.press_enter_to_open(&format!("Enter on {key}"), value)?;
            let text = self.other_text(value);
            self.types("typing in the field", &text)?;
            let step = format!("{name} saves");
            self.run.key(&step, end.clone(), mods)?;
            self.saved();
            self.closes(&step)?;

            self.press_enter_to_open(&format!("Enter on {key}"), value)?;
            let step = format!("{name} on text left as it was saves nothing");
            self.run.key(&step, end, mods)?;
            self.closes(&step)?;
        }
        if self.p.multiline {
            self.press_enter_to_open(&format!("Enter on {key}"), value)?;
            let text = self.other_text(value);
            self.types("typing in the field", &text)?;
            let step = "Shift+Enter is a new line";
            self.run.key(step, Key::Enter, SHIFT)?;
            if let Some(editing) = &mut self.editing {
                editing.text.push('\n');
            }
            self.expect(step)?;
            self.escape("Escape after a new line")?;
        }
        Ok(())
    }

    /// A press on the control after the values leaves the field.
    fn leave(&mut self, step: &str) -> Result<(), PatternError> {
        let after = &self.p.after_key;
        self.run.click(step, after)?;
        self.focus_is_on(step, after)
    }

    fn leaves(&mut self, value: usize) -> Result<(), PatternError> {
        let key = &self.p.values[value].key;
        self.press_enter_to_open(&format!("Enter on {key}"), value)?;
        let text = self.other_text(value);
        self.types("typing in the field", &text)?;
        let step = "a press elsewhere saves and leaves focus there";
        self.leave(step)?;
        self.saved();
        self.editing = None;
        self.expect(step)
    }

    fn refused(&mut self, value: usize) -> Result<(), PatternError> {
        let p = self.p;
        let Some(refuses) = &p.values[value].refuses else {
            return Ok(());
        };
        let key = &p.values[value].key;
        self.press_enter_to_open(&format!("Enter on {key}"), value)?;
        self.types("typing text the app refuses", refuses)?;
        for (name, end) in [("Tab", Key::Tab), ("Enter", Key::Enter)] {
            let step = format!("{name} on text the app refuses keeps the field and its focus");
            self.run.key(&step, end, PLAIN)?;
            self.counts.saves += 1;
            self.expect(&step)?;
        }
        for _ in 0..2 {
            self.run.rt.repeat_key(KeyEvent {
                key: Key::Enter,
                mods: PLAIN,
            });
            self.run.rt.frame(FRAME);
        }
        self.expect("Enter held on text the app refuses asks once")?;

        let step = "a press elsewhere with text the app refuses leaves focus there";
        self.leave(step)?;
        self.counts.saves += 1;
        let selection = self.editing.as_mut().and_then(|e| e.selection.take());
        self.expect(step)?;
        self.run.focus("back in the field", &p.input_key)?;
        if let Some(editing) = &mut self.editing {
            editing.selection = selection;
        }
        self.expect("back in the field")?;
        self.escape("Escape after text the app refused")
    }

    fn fixed_values(&mut self) -> Result<(), PatternError> {
        for value in self.p.values.iter().filter(|v| !v.editable) {
            let step = format!("a double click on {} starts nothing", value.key);
            self.double_click(&step, &value.key)?;
            self.expect(&step)?;
        }
        Ok(())
    }
}

fn shown_text(node: &Value) -> String {
    let name = |n: &Value| n["name"].as_str().unwrap_or_default().to_owned();
    match name(node).as_str() {
        "" => all(node, |n| n["role"] == "label")
            .into_iter()
            .map(name)
            .collect(),
        own => own.to_owned(),
    }
}

fn custom_actions(node: &Value) -> impl Iterator<Item = &Value> {
    node["customActions"].as_array().into_iter().flatten()
}

fn action_names(node: &Value) -> Vec<String> {
    custom_actions(node)
        .filter_map(|a| a["description"].as_str().map(str::to_owned))
        .collect()
}

fn action_id(node: &Value, name: &str) -> Option<i32> {
    let action = custom_actions(node).find(|a| a["description"] == name)?;
    i32::try_from(action["id"].as_i64()?).ok()
}
