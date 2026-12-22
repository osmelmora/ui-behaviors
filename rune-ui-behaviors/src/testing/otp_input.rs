use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};
use ui_behaviors::LayoutDirection;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{PatternError, PatternReport, all, bounds, states};

const CMD: Mods = Mods { cmd: true, ..PLAIN };
const TEXT_INPUT: &str = "text-input";

/// A one-time code input between two focusable sentinels: one text field, drawn as slots that
/// assistive technology doesn't see, with the slots' keys given first to last. It has no APG
/// pattern; the rules are vercel's OTP input's.
///
/// The field is the one Tab stop. Its name never changes and its value is the code. Focus puts
/// the caret after the code, or selects its last character when the code is full. Typing a
/// character the charset takes replaces the selection and selects the next slot, or puts the
/// caret after the code; one it refuses changes nothing. Backspace deletes the selection, or the
/// character before a caret, and leaves a caret where it was. Left (Right, right to left)
/// selects the slot before; Home selects the first and End goes after the code. A paste of the
/// code with a dash in it puts in the code, with its last character selected, as one step undo
/// takes back with the selection from before it. A paste of the code that's there, or of text
/// around the code that the charset refuses, changes nothing. A press selects the slot under
/// it, or the empty slot after the code, and focuses the field without the ring. Disabled, the
/// field is no Tab stop and a press focuses nothing; read-only, it takes focus and the arrows
/// and the code doesn't change.
///
/// The fixture shows two readouts in the tree, each as the name of an element: how often the
/// app's change callback ran and how often its complete callback ran. A change is a new code; a
/// completion is a change to a code that fills every slot.
///
/// After every step it reads the field's role, name, value, disabled and read-only states, its
/// selection while it has focus, and the two counts. The field is the one node within the
/// widget, the element holding the field and the slots, and no other node has the code as its
/// name or value once it has three characters. Each slot draws its character as its only text,
/// and an empty slot draws none.
#[derive(Clone, Debug)]
pub struct OtpInputPattern {
    /// The text field.
    pub field_key: String,
    /// The field's accessible name.
    pub name: String,
    /// Each slot, first to last; as many as the code's characters. At least four.
    pub slot_keys: Vec<String>,
    /// The focusable control before the field, in tree order.
    pub before_key: String,
    /// The focusable control after the field, where Tab out of it lands.
    pub after_key: String,
    /// The direction the slots go in, which swaps Left and Right.
    pub direction: LayoutDirection,
    /// The code at the start.
    pub initial: String,
    /// A code that fills every slot, of characters the charset takes.
    pub code: String,
    /// Another such code, unlike [`code`](Self::code) in every slot.
    pub other: String,
    /// A character the charset refuses.
    pub refused: char,
    /// A paste that holds [`code`](Self::code) among characters the charset refuses, such as
    /// "Your code is 123456".
    pub prose: String,
    /// The field reads disabled, is no Tab stop, and a press focuses nothing.
    pub disabled: bool,
    /// The field reads read-only, takes focus and the arrows, and the code doesn't change.
    pub read_only: bool,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how often the app's complete callback ran.
    pub completes_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &OtpInputPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.expect("start")?;
    c.slots("start")?;
    c.tab_order()?;
    if p.disabled {
        c.inert()?;
    } else if p.read_only {
        c.unchanging()?;
    } else {
        c.typing()?;
        c.editing()?;
        c.pasting()?;
        c.focusing()?;
    }
    c.expect("the end")?;
    c.run.report.result()
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p OtpInputPattern,
    slots: usize,
    code: Vec<char>,
    /// The selection in characters, checked while the field has focus.
    selection: Option<(usize, usize)>,
    changes: u64,
    completes: u64,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p OtpInputPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let slots = p.slot_keys.len();
        let code: Vec<char> = p.code.chars().collect();
        let other: Vec<char> = p.other.chars().collect();
        run.check("fixture: at least four slots", true, slots >= 4)?;
        run.check(
            "fixture: both codes fill every slot, unlike in each",
            true,
            code.len() == slots
                && other.len() == slots
                && code.iter().zip(&other).all(|(a, b)| a != b),
        )?;
        run.check(
            "fixture: the refused character is in neither code",
            true,
            !code.contains(&p.refused) && !other.contains(&p.refused),
        )?;
        let mut c = Check {
            run,
            p,
            slots,
            code: p.initial.chars().collect(),
            selection: None,
            changes: 0,
            completes: 0,
        };
        let tree = c.run.settle("start")?;
        c.changes = c.run.presses("start", &tree, &p.changes_key)?;
        c.completes = c.run.presses("start", &tree, &p.completes_key)?;
        Ok(c)
    }

    /// The caret after a code of `length` characters, or its last character when it's full.
    fn after_code(&self, length: usize) -> (usize, usize) {
        match length >= self.slots {
            true => (self.slots - 1, self.slots),
            false => (length, length),
        }
    }

    /// The slot `index` selected, else the empty slot after the code.
    fn slot(&self, index: usize) -> (usize, usize) {
        match index < self.code.len() {
            true => (index, index + 1),
            false => self.after_code(self.code.len()),
        }
    }

    fn selection(&self) -> (usize, usize) {
        self.selection.unwrap_or_default()
    }

    /// The code becomes `code`, counting a change and, when it fills every slot, a completion.
    fn becomes(&mut self, code: Vec<char>) {
        if code != self.code {
            self.changes += 1;
            if code.len() == self.slots {
                self.completes += 1;
            }
        }
        self.code = code;
    }

    fn typed(&mut self, c: char) {
        let (start, end) = self.selection();
        let mut code = self.code.clone();
        code.splice(start..end, [c]);
        self.becomes(code);
        self.selection = Some(self.slot(start + 1));
    }

    fn deleted(&mut self) {
        let (start, end) = self.selection();
        let from = if start == end {
            start.saturating_sub(1)
        } else {
            start
        };
        let mut code = self.code.clone();
        code.drain(from..end);
        self.becomes(code);
        self.selection = Some((from, from));
    }

    fn back(&mut self) {
        let (start, end) = self.selection();
        let one_slot = end - start <= 1;
        let index = start.saturating_sub(usize::from(one_slot));
        self.selection = Some(match self.code.len() {
            0 => self.after_code(0),
            length => (index.min(length - 1), index.min(length - 1) + 1),
        });
    }

    fn pasted(&mut self, code: &str) {
        let code: Vec<char> = code.chars().collect();
        if code != self.code {
            self.becomes(code);
            self.selection = Some(self.after_code(self.slots));
        }
    }

    fn back_key(&self) -> (&'static str, Key) {
        match self.p.direction {
            LayoutDirection::LeftToRight => ("Left", Key::Left),
            LayoutDirection::RightToLeft => ("Right", Key::Right),
        }
    }

    fn expect(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.run.settle(step)?;
        let p = self.p;
        let field = self.run.keyed(step, &tree, &p.field_key)?;
        let read = (
            field["role"].as_str().unwrap_or_default().to_owned(),
            field["name"].as_str().unwrap_or_default().to_owned(),
            field["value"].as_str().unwrap_or_default().to_owned(),
            states(field).contains(&"disabled"),
            states(field).contains(&"read-only"),
        );
        let code: String = self.code.iter().collect();
        self.run.check(
            &format!("{step}: the field's role, name, code, disabled and read-only"),
            (
                TEXT_INPUT.to_owned(),
                p.name.clone(),
                code,
                p.disabled,
                p.read_only,
            ),
            read,
        )?;
        self.one_node(step, &tree)?;
        let drawn = self.drawn();
        let code: Vec<String> = (0..self.slots)
            .map(|index| {
                self.code
                    .get(index)
                    .map(char::to_string)
                    .unwrap_or_default()
            })
            .collect();
        self.run
            .check(&format!("{step}: the slots draw the code"), code, drawn)?;
        if let Some(selection) = self.selection {
            let read = field["selection"].as_array().and_then(|s| {
                let at = |i: usize| s.get(i)?.as_u64().map(|n| n as usize);
                Some((at(1)?, at(3)?))
            });
            // Rune gives an empty field no selection.
            let read = read.or(self.code.is_empty().then_some((0, 0)));
            self.run.check(
                &format!("{step}: the field's selection, in characters"),
                Some(selection),
                read,
            )?;
        }
        let changes = self.run.presses(step, &tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let completes = self.run.presses(step, &tree, &p.completes_key)?;
        self.run.check(
            &format!("{step}: complete callbacks"),
            self.completes,
            completes,
        )?;
        Ok(tree)
    }

    /// The field is the one node within the widget, and no node beside it has a code of three
    /// characters or more as its name or value: a count could read a shorter one by chance.
    fn one_node(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let elements = self.run.rt.elements();
        let field = elements
            .iter()
            .find(|e| e.key.as_deref() == Some(&p.field_key));
        let widget = field
            .and_then(|field| field.path.rsplit_once('/'))
            .and_then(|(parent, _)| elements.iter().find(|e| e.path == parent))
            .map(|widget| widget.rect);
        // The tree gives bounds to a tenth of a point.
        let within = |node: &Value| {
            let [x, y, w, h] = bounds(node);
            widget.is_some_and(|[wx, wy, ww, wh]| {
                x >= wx - 0.1 && y >= wy - 0.1 && x + w <= wx + ww + 0.1 && y + h <= wy + wh + 0.1
            })
        };
        let inside: Vec<_> = all(tree, |n| n.get("role").is_some() && within(n))
            .into_iter()
            .map(|n| n["key"].as_str().unwrap_or_default().to_owned())
            .collect();
        self.run.check(
            &format!("{step}: the widget reads one node, the field"),
            vec![p.field_key.clone()],
            inside,
        )?;
        let code: String = self.code.iter().collect();
        let reads = |n: &Value| {
            n["key"] != p.field_key.as_str()
                && ["name", "value"]
                    .iter()
                    .any(|&at| n[at].as_str() == Some(code.as_str()))
        };
        let echoes = match self.code.len() >= 3 {
            true => all(tree, reads).len(),
            false => 0,
        };
        self.run
            .check(&format!("{step}: no other node reads the code"), 0, echoes)
    }

    /// The text each slot draws, first to last: all the text under it, joined.
    fn drawn(&self) -> Vec<String> {
        let elements = self.run.rt.elements();
        let slot_text = |key: &String| {
            let Some(slot) = elements
                .iter()
                .find(|e| e.key.as_ref() == Some(key) && !e.exiting)
            else {
                return String::new();
            };
            let under = format!("{}/", slot.path);
            elements
                .iter()
                .filter(|e| e.path == slot.path || e.path.starts_with(&under))
                .filter_map(|e| e.text.as_deref())
                .collect()
        };
        self.p.slot_keys.iter().map(slot_text).collect()
    }

    /// The slots add no nodes, and are drawn first to last in the direction.
    fn slots(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        let keys = &self.p.slot_keys;
        let readable = all(&tree, |n| keys.iter().any(|key| n["key"] == key.as_str()));
        self.run.check(
            &format!("{step}: slots read by assistive technology"),
            0,
            readable.len(),
        )?;
        let mut starts = Vec::new();
        for key in keys {
            starts.push(self.run.point(step, key)?.0);
        }
        let ordered = starts.windows(2).all(|w| match self.p.direction {
            LayoutDirection::LeftToRight => w[0] < w[1],
            LayoutDirection::RightToLeft => w[0] > w[1],
        });
        self.run
            .check(&format!("{step}: slots drawn in order"), true, ordered)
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
        self.expect("Tab through").map(drop)
    }

    fn type_char(&mut self, step: &str, c: char) -> Result<(), PatternError> {
        self.run.key(step, Key::Text(c.to_string()), PLAIN)?;
        self.expect(step).map(drop)
    }

    fn paste(&mut self, step: &str, text: &str) -> Result<(), PatternError> {
        self.run.rt.paste(text);
        self.run.rt.frame(super::FRAME);
        self.expect(step).map(drop)
    }

    fn enter_field(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        self.run.focus(step, &p.before_key)?;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.run.focused(step, &p.field_key, true)?;
        self.selection = Some(self.after_code(self.code.len()));
        self.expect(step).map(drop)
    }

    fn inert(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.run.focus("focus the sentinel before", &p.before_key)?;
        for key in &p.slot_keys[..2] {
            let step = format!("a press on {key} of a disabled code focuses nothing in it");
            self.run.click(&step, key)?;
            let focused = self
                .run
                .rt
                .elements()
                .into_iter()
                .any(|e| e.focused && e.key.as_deref() == Some(p.field_key.as_str()));
            self.run
                .check(&format!("{step}: the field's focus"), false, focused)?;
        }
        self.run.rt.paste(&p.code);
        self.run.rt.frame(super::FRAME);
        self.expect("a paste into a disabled code").map(drop)
    }

    fn unchanging(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.enter_field("Tab onto a read-only code")?;
        let code: Vec<char> = p.code.chars().collect();
        self.type_char("typing into a read-only code", code[0])?;
        let step = "Backspace in a read-only code";
        self.run.key(step, Key::Backspace, PLAIN)?;
        self.expect(step)?;
        self.paste("a paste into a read-only code", &p.code)?;
        let (label, back) = self.back_key();
        let step = format!("{label} in a read-only code selects the slot before");
        self.run.key(&step, back, PLAIN)?;
        self.back();
        self.expect(&step)?;
        let step = "Home in a read-only code";
        self.run.key(step, Key::Home, PLAIN)?;
        self.selection = Some(self.slot(0));
        self.expect(step).map(drop)
    }

    fn typing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.enter_field("Tab onto the code")?;
        let step = "a character the charset refuses changes nothing";
        self.run
            .key(step, Key::Text(p.refused.to_string()), PLAIN)?;
        self.expect(step)?;
        while !self.code.is_empty() {
            let step = "Backspace after the code deletes its last character";
            self.run.key(step, Key::Backspace, PLAIN)?;
            self.deleted();
            self.expect(step)?;
        }
        for (i, c) in p.code.chars().enumerate() {
            let step = format!("typing character {} of the code", i + 1);
            self.typed(c);
            self.type_char(&step, c)?;
        }
        Ok(())
    }

    fn editing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let other: Vec<char> = p.other.chars().collect();
        let last = self.slots - 1;

        let step = "Backspace on the selected last character deletes it";
        self.run.key(step, Key::Backspace, PLAIN)?;
        self.deleted();
        self.expect(step)?;

        let (label, back) = self.back_key();
        let step = format!("{label} selects the slot before");
        self.run.key(&step, back.clone(), PLAIN)?;
        self.back();
        self.expect(&step)?;
        self.typed(other[last - 1]);
        self.type_char("typing replaces the selected character", other[last - 1])?;
        self.typed(other[last]);
        self.type_char(
            "typing the last character completes a new code",
            other[last],
        )?;

        let step = format!("{label} twice selects two slots before the last");
        for _ in 0..2 {
            self.run.key(&step, back.clone(), PLAIN)?;
            self.back();
        }
        self.expect(&step)?;

        let step = "Home selects the first slot";
        self.run.key(step, Key::Home, PLAIN)?;
        self.selection = Some(self.slot(0));
        self.expect(step)?;
        self.typed(other[0]);
        self.type_char(
            "typing over the first slot of a full code completes a new code",
            other[0],
        )?;

        let step = "End selects the last character of a full code";
        self.run.key(step, Key::End, PLAIN)?;
        self.selection = Some(self.after_code(self.code.len()));
        self.expect(step)?;

        let middle = self.slots / 2;
        let step = format!("a press on slot {} selects it", middle + 1);
        self.run.click(&step, &p.slot_keys[middle])?;
        self.selection = Some(self.slot(middle));
        self.expect(&step)?;
        let step = "Backspace in the middle deletes the character and keeps the caret there";
        self.run.key(step, Key::Backspace, PLAIN)?;
        self.deleted();
        self.expect(step)?;
        let refill = p.code.chars().nth(middle).unwrap_or(p.refused);
        self.typed(refill);
        self.type_char("typing at the caret in the middle fills the code", refill)
    }

    fn pasting(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let half = p
            .code
            .char_indices()
            .nth(self.slots / 2)
            .map_or(0, |(i, _)| i);
        let dashed = format!("{}-{}", &p.code[..half], &p.code[half..]);
        let before = self.code.clone();
        let before_selection = self.selection;

        self.pasted(&p.code);
        self.paste(
            "a paste of the code with a dash over a full code completes it",
            &dashed,
        )?;
        self.paste("a paste of the code that's there changes nothing", &p.code)?;

        let step = "undo takes back the paste and its selection in one step";
        self.run.key(step, Key::Command('z'), CMD)?;
        self.becomes(before);
        self.selection = before_selection;
        self.expect(step)?;

        self.paste("a paste of words around the code changes nothing", &p.prose)
    }

    fn focusing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let step = "Tab out of the code";
        self.run.key(step, Key::Tab, PLAIN)?;
        self.run.focused(step, &p.after_key, true)?;
        self.selection = None;
        self.expect(step)?;

        let step = "Shift+Tab back selects the last character of a full code";
        self.run.key(step, Key::Tab, SHIFT)?;
        self.run.focused(step, &p.field_key, true)?;
        self.selection = Some(self.after_code(self.code.len()));
        self.expect(step)?;

        self.run.focus("focus the sentinel before", &p.before_key)?;
        self.selection = None;
        let step = "a press on slot 2 focuses the code without the ring and selects it";
        self.run.click(step, &p.slot_keys[1])?;
        self.run.focused(step, &p.field_key, false)?;
        self.selection = Some(self.slot(1));
        self.expect(step).map(drop)
    }
}
