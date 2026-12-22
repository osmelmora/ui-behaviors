use rune::rune_json::Value;
use rune::{Key, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{PatternError, PatternReport, all, new_words, said, states};

const STATUS: &str = "status";
const LIVE: &str = "live-polite";
/// Longer than the fields below an error take to glide out of its way.
const GLIDE_SECONDS: f64 = 1.0;

/// A form's fields, each a control with a name, and a hint, a label and an error where the app
/// gives it them, and the control that submits the form. It has no APG pattern; the rules are
/// vercel's field's.
///
/// A control's description ends in its hint, then its error while one shows, whatever the
/// control says of itself before them. It reads as required when its field is, and as invalid
/// only while its error shows. A press on a label focuses its control without the ring and
/// submits nothing.
///
/// A mistake shows from the start when it says [`at_once`](ExpectedMistake::at_once), else from
/// the first refused submit. One that shows from the start is announced politely. A refused submit
/// shows every field's error, puts focus, with its ring, on the first field in error, and announces
/// none of them, since focus reads the first. Where focus lands inside a group, which the focused
/// control doesn't read, the submit announces that group's error and nothing else.
/// A fixed value takes its field's error away and no other's. A mistake made after that
/// shows as it is made and is announced politely. The form takes a submit once no field is in
/// error.
///
/// After every step it reads each control's role, name, description, required and invalid, and
/// each error's role, name and place in the tree.
///
/// Describe controls that aren't invalid by themselves at the start, as a number input past its
/// range is: the check reads invalid as the field's error showing.
#[derive(Clone, Debug)]
pub struct FieldPattern {
    /// Every field of the form, in reading order. At least one starts with a
    /// [`mistake`](ExpectedField::mistake).
    pub fields: Vec<ExpectedField>,
    /// What submits the form when pressed, a control that takes focus.
    pub submit_key: String,
    /// Named by how many submits the form took, which a refused one isn't.
    pub accepted_key: String,
}

/// One field as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedField {
    /// The control that carries the name, the description, required and invalid.
    pub control_key: String,
    /// The control's role, as `accessibility_json` writes it.
    pub role: String,
    /// The control's accessible name.
    pub name: String,
    /// The hint the control reads, `None` for a field without one.
    pub hint: Option<String>,
    /// The control reads as required.
    pub required: bool,
    /// The label a press focuses the control from, `None` when the field draws none or the
    /// control places its own.
    pub label_key: Option<String>,
    /// The error, in the tree only while it shows.
    pub error_key: String,
    /// Where focus on the control lands: `control_key`, or for a group, such as a radio group, the
    /// first control inside it. A refused submit must then announce the error.
    pub focus_key: String,
    /// What is wrong with the field at the start, `None` for a field that starts right.
    pub mistake: Option<ExpectedMistake>,
}

/// A value the form refuses, and how a user puts it right.
#[derive(Clone, Debug)]
pub struct ExpectedMistake {
    /// The error's words.
    pub words: String,
    /// It shows before any submit.
    pub at_once: bool,
    /// The keys that put the value right, from focus where a refused submit leaves it.
    pub fix: Vec<Key>,
    /// Another mistake to make once this one is fixed, `None` to make none.
    pub later: Option<ExpectedLaterMistake>,
}

/// A mistake made after a submit has shown the form's errors.
#[derive(Clone, Debug)]
pub struct ExpectedLaterMistake {
    /// The keys that make it, from where the first fix left focus.
    pub keys: Vec<Key>,
    /// The error's words.
    pub words: String,
    /// The keys that put the value right again.
    pub fix: Vec<Key>,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &FieldPattern,
) -> Result<PatternReport, PatternError> {
    let at_once = |m: &ExpectedMistake| m.at_once.then(|| m.words.clone());
    let shown = |f: &ExpectedField| f.mistake.as_ref().and_then(at_once);
    let mut run = PatternRun::new(rt);
    run.settle_waits_first = GLIDE_SECONDS;
    let tree = run.settle("start")?;
    let accepted = run.presses("start", &tree, &p.accepted_key)?;
    let mut c = Check {
        run,
        p,
        shown: p.fields.iter().map(shown).collect(),
        accepted,
    };
    c.fields("start", &tree)?;
    for field in p
        .fields
        .iter()
        .filter(|f| f.mistake.as_ref().is_some_and(|m| m.at_once))
    {
        c.is_announced("start", &tree, &field.error_key, true)?;
    }
    c.labels()?;
    c.refused_submits()?;
    c.accepted += 1;
    let step = "a submit with every field right";
    let tree = c.run.click(step, &p.submit_key)?;
    c.fields(step, &tree)?;
    c.run.report.result()
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p FieldPattern,
    /// The words each field's error should show now.
    shown: Vec<Option<String>>,
    /// The submits the form should have taken.
    accepted: u64,
}

impl<S: 'static> Check<'_, '_, S> {
    fn fields(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        for (field, shown) in self.p.fields.iter().zip(self.shown.clone()) {
            self.control(step, tree, field, shown.as_deref())?;
            self.error(step, tree, field, shown.as_deref())?;
        }
        let accepted = self.run.presses(step, tree, &self.p.accepted_key)?;
        self.run
            .check(&format!("{step}: submits taken"), self.accepted, accepted)
    }

    fn control(
        &mut self,
        step: &str,
        tree: &Value,
        field: &ExpectedField,
        shown: Option<&str>,
    ) -> Result<(), PatternError> {
        let key = &field.control_key;
        let control = self.run.keyed(step, tree, key)?;
        let read = |property: &str| control[property].as_str().unwrap_or_default();
        self.run.check(
            &format!("{step}: {key}'s role and name"),
            (field.role.as_str(), field.name.as_str()),
            (read("role"), read("name")),
        )?;
        let description = read("description");
        let ends = ends_in(description, field.hint.as_deref(), shown);
        let mistake = field.mistake.as_ref();
        let words = mistake.filter(|_| shown.is_none()).map(|m| &m.words);
        let hidden = words.is_none_or(|words| !description.contains(words.as_str()));
        self.run.report.assertions += 1;
        if !(ends && hidden) {
            return Err(PatternError::Assertion {
                step: format!("{step}: {key}'s description ends in its hint, then its error"),
                expected: format!("{:?}, then {shown:?}", field.hint),
                observed: format!("{description:?}"),
            });
        }
        let has = |state: &str| states(control).contains(&state);
        self.run.check(
            &format!("{step}: {key} is required"),
            field.required,
            has("required"),
        )?;
        self.run.check(
            &format!("{step}: {key} is invalid"),
            shown.is_some(),
            has("invalid"),
        )
    }

    fn error(
        &mut self,
        step: &str,
        tree: &Value,
        field: &ExpectedField,
        shown: Option<&str>,
    ) -> Result<(), PatternError> {
        let key = &field.error_key;
        let read = |n: &Value, property: &str| n[property].as_str().unwrap_or_default().to_owned();
        let errors = all(tree, |n| n["key"] == key.as_str());
        self.run.check(
            &format!("{step}: {key}'s role and words"),
            shown
                .map(|words| (STATUS.into(), words.into()))
                .into_iter()
                .collect(),
            errors
                .iter()
                .map(|n| (read(n, "role"), read(n, "name")))
                .collect::<Vec<_>>(),
        )
    }

    fn is_announced(
        &mut self,
        step: &str,
        tree: &Value,
        key: &str,
        expected: bool,
    ) -> Result<(), PatternError> {
        let live = states(self.run.keyed(step, tree, key)?).contains(&LIVE);
        self.run
            .check(&format!("{step}: {key} is announced"), expected, live)
    }

    fn labels(&mut self) -> Result<(), PatternError> {
        for field in &self.p.fields {
            let Some(label) = &field.label_key else {
                continue;
            };
            let step = format!("a press on {label}");
            let tree = self.run.click(&step, label)?;
            self.run.focused(&step, &field.focus_key, false)?;
            self.fields(&step, &tree)?;
        }
        Ok(())
    }

    /// Submits while a field is in error, putting the first one right after each.
    fn refused_submits(&mut self) -> Result<(), PatternError> {
        let fields = &self.p.fields;
        let some_wrong = fields.iter().any(|f| f.mistake.is_some());
        self.run
            .check("the fixture starts with a mistake", true, some_wrong)?;
        for (index, field) in fields.iter().enumerate() {
            let Some(mistake) = &field.mistake else {
                continue;
            };
            let name = &field.name;
            let step = format!("a submit with {name} the first in error");
            for (shown, field) in self.shown.iter_mut().zip(fields).skip(index) {
                *shown = field.mistake.as_ref().map(|m| m.words.clone());
            }
            // From the field itself, focus wouldn't move and the submit would have to announce.
            let tree = self.run.focus(&step, &self.p.submit_key)?;
            let before = said(&tree);
            let tree = self.run.click(&step, &self.p.submit_key)?;
            self.fields(&step, &tree)?;
            self.run.focused(&step, &field.focus_key, true)?;
            let is_group = field.focus_key != field.control_key;
            self.run.check(
                &format!("{step}: what the submit announces"),
                is_group.then(|| mistake.words.clone()),
                new_words(said(&tree), &before),
            )?;
            for wrong in fields.iter().skip(index).filter(|f| f.mistake.is_some()) {
                self.is_announced(&step, &tree, &wrong.error_key, false)?;
            }

            self.keys(&format!("{name} put right"), index, &mistake.fix, None)?;
            let Some(later) = &mistake.later else {
                continue;
            };
            let step = format!("a later mistake in {name}");
            let tree = self.keys(&step, index, &later.keys, Some(&later.words))?;
            self.is_announced(&step, &tree, &field.error_key, true)?;
            self.keys(&format!("{name} put right again"), index, &later.fix, None)?;
        }
        Ok(())
    }

    /// Presses `keys` in field `index`, whose error then shows `words`.
    fn keys(
        &mut self,
        step: &str,
        index: usize,
        keys: &[Key],
        words: Option<&String>,
    ) -> Result<Value, PatternError> {
        let mut tree = self.run.settle(step)?;
        for key in keys {
            tree = self.run.key(step, key.clone(), PLAIN)?;
        }
        self.shown[index] = words.cloned();
        self.fields(step, &tree)?;
        Ok(tree)
    }
}

/// Whether `description` ends in `hint`, then `error`, however the two are joined.
fn ends_in(description: &str, hint: Option<&str>, error: Option<&str>) -> bool {
    let Some(before_error) = description.strip_suffix(error.unwrap_or_default()) else {
        return false;
    };
    let Some(hint) = hint else {
        return true;
    };
    let before_error = match error {
        Some(_) => before_error.trim_end(),
        None => before_error,
    };
    let joined_by_a_stop = before_error.strip_suffix('.').filter(|_| error.is_some());
    before_error.ends_with(hint) || joined_by_a_stop.is_some_and(|rest| rest.ends_with(hint))
}
