use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, PhysicalInput, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, all, named, states};

const PASSWORD_INPUT: &str = "password-input";
const BUTTON: &str = "button";
const STATUS: &str = "status";
const LIVE: &str = "live-polite";
/// Longer than the parts beside the Caps Lock warning take to glide out of its way.
const GLIDE_SECONDS: f64 = 1.0;

/// A password field and the button that shows its password, between two focusable sentinels. It
/// has no APG pattern; the rules are vercel's password input's, but for one: a shown password
/// is for the eye only.
///
/// The field is a password field with its name and without a value, hidden or shown, and nothing
/// in the tree reads the password. The button after it keeps its name, controls the field, and
/// reads pressed while the password is shown. Both are Tab stops. A pointer's press on the
/// button leaves a focused field focused, with its selection, and from elsewhere focuses the
/// field with its caret where it was, both without the ring. Space, Enter and assistive
/// technology's Click leave focus where it is. Enter in the field submits, hides a shown password
/// and never shows a hidden one.
///
/// To read the password is to hold it in a text a screen reader speaks or shows, or as a range's
/// value. A key, a role or a layout number may hold its characters. The check reads the tree as
/// Rune writes it, so it misses the value of a label, which Rune leaves out, a password split
/// across two texts that a live region reads as one, and an announcement queued behind another.
///
/// The Caps Lock warning is in the tree, a polite status with its words, only while the field
/// has focus and Caps Lock is on. Caps Lock pressed with no other key changes it.
///
/// A read-only password can be shown and hidden, and no key changes it. The check leaves Enter in
/// a read-only field alone, which HTML submits and Rune drops. Disabled, the field and the button
/// are no Tab stops and take no press.
///
/// The field starts empty, or holding [`password`](Self::password) when it is read-only or
/// disabled, with the password hidden and Caps Lock off. The fixture shows two readouts in the
/// tree, each as the name of an element: how often the app's change callback ran, and how often
/// the field submitted.
#[derive(Clone, Debug)]
pub struct PasswordInputPattern {
    /// The password field.
    pub field_key: String,
    /// The field's accessible name.
    pub name: String,
    /// The button that shows and hides the password.
    pub toggle_key: String,
    /// Its accessible name, the same whether the password is shown or hidden.
    pub toggle_name: String,
    /// The Caps Lock warning, in the tree only while it shows.
    pub caps_lock_key: String,
    /// The words the warning reads.
    pub caps_lock_words: String,
    /// The focusable control before the field, in tree order.
    pub before_key: String,
    /// The focusable control after the button, where Tab out of it lands.
    pub after_key: String,
    /// A password to type, of two characters or more, which nothing else on the page reads.
    pub password: String,
    /// The field and the button read as disabled.
    pub disabled: bool,
    /// The field reads as read-only.
    pub read_only: bool,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how often Enter in the field submitted.
    pub submits_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &PasswordInputPattern,
) -> Result<PatternReport, PatternError> {
    assert!(
        p.password.chars().count() >= 2,
        "the pattern needs a password of two characters or more"
    );
    let mut run = PatternRun::new(rt);
    let tree = run.settle("start")?;
    let changes = run.presses("start", &tree, &p.changes_key)?;
    let submits = run.presses("start", &tree, &p.submits_key)?;
    let mut c = Check {
        run,
        p,
        shown: false,
        warned: false,
        changes,
        submits,
    };
    c.reads("start", &tree)?;
    match p.disabled {
        true => c.takes_nothing()?,
        false => {
            c.types()?;
            c.pointer()?;
            c.keys()?;
            c.assistive_click()?;
            if !p.read_only {
                c.submit()?;
            }
            c.caps_lock()?;
        }
    }
    c.run.report.result()
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p PasswordInputPattern,
    /// The password should be shown.
    shown: bool,
    /// The Caps Lock warning should be in the tree.
    warned: bool,
    /// The change callbacks that should have run.
    changes: u64,
    /// The submits that should have run.
    submits: u64,
}

impl<S: 'static> Check<'_, '_, S> {
    /// Everything the tree says after `step`.
    fn reads(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let field = self.run.keyed(step, tree, &p.field_key)?;
        let text = |node: &Value, what: &str| node[what].as_str().unwrap_or_default().to_owned();
        let has = |node: &Value, state: &str| states(node).contains(&state);
        let read = (text(field, "role"), text(field, "name"));
        let expected = (PASSWORD_INPUT.to_owned(), p.name.clone());
        self.run.check(
            &format!("{step}: the field's role and name"),
            expected,
            read,
        )?;
        let read = (has(field, "disabled"), has(field, "read-only"));
        self.run.check(
            &format!("{step}: the field's disabled and read-only"),
            (p.disabled, p.read_only),
            read,
        )?;
        self.run.check(
            &format!("{step}: the field reads no value"),
            String::new(),
            text(field, "value"),
        )?;
        let leaks = !all(tree, |node| reads_password(node, &p.password)).is_empty();
        self.run
            .check(&format!("{step}: nothing reads the password"), false, leaks)?;

        let toggle = self.run.keyed(step, tree, &p.toggle_key)?;
        let read = (text(toggle, "role"), text(toggle, "name"));
        let expected = (BUTTON.to_owned(), p.toggle_name.clone());
        self.run.check(
            &format!("{step}: the button's role and name"),
            expected,
            read,
        )?;
        self.run.check(
            &format!("{step}: the button controls the field"),
            vec![p.field_key.clone()],
            named(toggle, "controls"),
        )?;
        let read = (has(toggle, "checked"), has(toggle, "unchecked"));
        self.run.check(
            &format!("{step}: the button reads pressed while the password is shown"),
            (self.shown, !self.shown),
            read,
        )?;
        self.run.check(
            &format!("{step}: the button's disabled"),
            p.disabled,
            has(toggle, "disabled"),
        )?;

        let warnings = all(tree, |n| n["key"] == p.caps_lock_key.as_str());
        let read: Vec<_> = warnings
            .into_iter()
            .map(|n| (text(n, "role"), text(n, "name"), has(n, LIVE)))
            .collect();
        let warning = (STATUS.to_owned(), p.caps_lock_words.clone(), true);
        let expected: Vec<_> = self.warned.then_some(warning).into_iter().collect();
        self.run.check(
            &format!("{step}: the Caps Lock warning, a polite status"),
            expected,
            read,
        )?;

        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: changes"), self.changes, changes)?;
        let submits = self.run.presses(step, tree, &p.submits_key)?;
        self.run
            .check(&format!("{step}: submits"), self.submits, submits)
    }

    fn key(&mut self, step: &str, key: Key, mods: Mods) -> Result<(), PatternError> {
        let tree = self.run.key(step, key, mods)?;
        self.reads(step, &tree)
    }

    /// A pointer's press on the button, which shows or hides the password.
    fn press(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.run.click(step, &self.p.toggle_key)?;
        self.shown = !self.shown;
        self.reads(step, &tree)
    }

    fn focus(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let tree = self.run.focus(step, key)?;
        self.reads(step, &tree)
    }

    fn types(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus("focus the sentinel before", &p.before_key)?;
        self.key("Tab onto the field", Key::Tab, PLAIN)?;
        self.run.focused("Tab onto the field", &p.field_key, true)?;
        for c in p.password.chars() {
            self.changes += u64::from(!p.read_only);
            self.key("typing the password", Key::Text(c.into()), PLAIN)?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let step = "a press on the button shows the password";
        self.press(step)?;
        self.run.focused(step, &p.field_key, false)?;

        self.key("Home", Key::Home, PLAIN)?;
        self.key("Shift+Right selects a character", Key::Right, SHIFT)?;
        let step = "a press on the button hides the password";
        self.press(step)?;
        self.run.focused(step, &p.field_key, false)?;
        self.backspace("Backspace deletes the character still selected", true)?;
        self.backspace("Backspace at the start deletes nothing", false)?;
        self.retype()?;

        self.focus("focus the sentinel before", &p.before_key)?;
        let step = "a press on the button from elsewhere focuses the field";
        self.press(step)?;
        self.run.focused(step, &p.field_key, false)?;
        self.backspace("Backspace deletes the character before the caret", true)?;
        self.backspace("Backspace at the start again deletes nothing", false)?;
        self.retype()
    }

    /// The caret shows in what Backspace deletes: the tree never says where it is.
    fn backspace(&mut self, step: &str, deletes: bool) -> Result<(), PatternError> {
        self.changes += u64::from(deletes && !self.p.read_only);
        self.key(step, Key::Backspace, PLAIN)
    }

    /// Puts the password's first character back, with the caret after it.
    fn retype(&mut self) -> Result<(), PatternError> {
        let first = self.p.password.chars().next().expect("a password");
        self.changes += u64::from(!self.p.read_only);
        self.key(
            "typing the first character again",
            Key::Text(first.into()),
            PLAIN,
        )
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus("focus the field", &p.field_key)?;
        self.key("Tab onto the button", Key::Tab, PLAIN)?;
        self.run
            .focused("Tab onto the button", &p.toggle_key, true)?;
        for (name, key) in [("Space", Key::Text(" ".into())), ("Enter", Key::Enter)] {
            let step = format!("{name} presses the button");
            self.shown = !self.shown;
            self.key(&step, key, PLAIN)?;
            self.run.focused(&step, &p.toggle_key, true)?;
        }
        self.key("Tab past the button", Key::Tab, PLAIN)?;
        self.run.focused("Tab past the button", &p.after_key, true)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus("focus the sentinel before", &p.before_key)?;
        for _ in 0..2 {
            let step = "assistive technology's Click on the button";
            self.run
                .rt
                .accessibility_action(&p.toggle_key, Ak::Click, None);
            self.run.rt.frame(FRAME);
            self.shown = !self.shown;
            let tree = self.run.settle(step)?;
            self.reads(step, &tree)?;
            self.run.focused(step, &p.before_key, true)?;
        }
        Ok(())
    }

    fn submit(&mut self) -> Result<(), PatternError> {
        self.focus("focus the field", &self.p.field_key)?;
        if !self.shown {
            self.press("a press on the button shows the password again")?;
        }
        self.submits += 1;
        self.shown = false;
        let step = "Enter in the field submits and hides the password";
        self.key(step, Key::Enter, PLAIN)?;
        self.submits += 1;
        self.key("Enter submits again and shows nothing", Key::Enter, PLAIN)
    }

    fn caps_lock(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.run.settle_waits_first = GLIDE_SECONDS;
        self.focus("focus the field again", &p.field_key)?;
        self.lock("Caps Lock on in the field", true, true)?;
        self.lock("Caps Lock off in the field", false, false)?;
        self.focus("focus the sentinel before", &p.before_key)?;
        self.lock("Caps Lock on elsewhere", true, false)?;
        self.warned = true;
        self.focus("focus the field with Caps Lock on", &p.field_key)?;
        self.warned = false;
        self.focus("focus leaves with Caps Lock on", &p.before_key)?;
        self.lock("Caps Lock off elsewhere", false, false)
    }

    /// Caps Lock pressed with no other key, as Rune's hosts send it.
    fn lock(&mut self, step: &str, on: bool, warned: bool) -> Result<(), PatternError> {
        let rt = &mut *self.run.rt;
        rt.set_key_modifier_state(rt.key_modifier_state().with_caps_lock(on));
        rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        rt.frame(FRAME);
        self.warned = warned;
        let tree = self.run.settle(step)?;
        self.reads(step, &tree)
    }

    fn takes_nothing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.focus("focus the sentinel before", &p.before_key)?;
        let step = "Tab past the disabled field and button";
        self.key(step, Key::Tab, PLAIN)?;
        self.run.focused(step, &p.after_key, true)?;
        for (part, key) in [("field", &p.field_key), ("button", &p.toggle_key)] {
            let step = format!("a press on the disabled {part}");
            let tree = self.run.click(&step, key)?;
            self.reads(&step, &tree)?;
            self.run.nothing_focused(&step)?;
        }
        Ok(())
    }
}

/// The texts of a node that a screen reader speaks or shows. The rest of a node (its key, the
/// keys it names, its role, states and actions, and its layout) is for programs, so a correct
/// app may hold the password's characters there: a 32-point field doesn't read the password
/// "32".
const SPOKEN: [&str; 7] = [
    "name",
    "value",
    "description",
    "placeholder",
    "url",
    "roleDescription",
    "shortcut",
];

/// Whether `node` reads `password` to a person, in a text it speaks or shows, read as decoded so
/// a quote or backslash is the character itself, or as its range's current value.
fn reads_password(node: &Value, password: &str) -> bool {
    let holds = |text: &Value| text.as_str().is_some_and(|text| text.contains(password));
    let list = |field: &str| node[field].as_array().into_iter().flatten();
    SPOKEN.iter().any(|&field| holds(&node[field]))
        || list("spellingErrors").any(holds)
        || list("customActions").any(|action| holds(&action["description"]))
        || node["range"][0]
            .as_f64()
            .is_some_and(|value| value.to_string().contains(password))
}
