use rune::rune_json::Value;
use rune::{AccessibilityLink, Ime, Key, Mods, Runtime};
use ui_behaviors::trigger_menu::Load;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    FRAME, GROUP, LISTBOX, OPTION, PAUSE, PatternError, PatternReport, all, named, read_under,
    states,
};

const COMBOBOX: &str = "editable-combo-box";
const TEXT_AREA: &str = "multiline-text-input";
const STATUS: &str = "status";
const POLITE: &str = "live-polite";
const PAGE: isize = 10;
/// What the reader's link names the window's root when the app gives no title.
const READER_ROOT: &str = "Window";
const LOAD_PAUSE: f64 = 0.15;
const STATUS_PAUSE: f64 = 0.35;
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const PRIMARY: Mods = Mods {
    ctrl: !cfg!(target_os = "macos"),
    cmd: cfg!(target_os = "macos"),
    ..PLAIN
};

/// What choosing an item does once its arguments are chosen, vercel's `after`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpectedAfter {
    /// The list closes.
    #[default]
    Compose,
    /// The list stays open on the same trigger's items, for the text typed after the insertion.
    Continue,
    /// The list closes, and the app submits the field, unless Tab chose it.
    Submit,
}

/// One suggestion as the user should meet it. Names must be unique among the triggers' items,
/// and among one argument's suggestions.
#[derive(Clone, Debug)]
pub struct ExpectedSuggestion {
    /// The option's accessible name, the item's label, which a choice inserts.
    pub name: String,
    /// The value the app hears, vercel's `value`, as the fixture's last action writes it. A
    /// finished command's text holds its arguments' values.
    pub key: String,
    /// `false` for an item that reads disabled, which the arrows highlight and nothing chooses.
    pub enabled: bool,
    /// The label of the group it sits in, `None` for an item in no group.
    pub group: Option<String>,
    /// What choosing it does once its arguments are chosen.
    pub after: ExpectedAfter,
    /// The arguments it asks for once chosen, in order, empty for none.
    pub arguments: Vec<ExpectedArgument>,
}

/// A trigger, and what it lists with no query.
#[derive(Clone, Debug)]
pub struct ExpectedTrigger {
    /// Its text, such as `@`.
    pub text: String,
    /// Its items in order with no query typed, those past `max_visible` too. A loader's are
    /// those its load for no query brings.
    pub items: Vec<ExpectedSuggestion>,
    /// How many items or argument suggestions it lists at most, vercel's `maxVisible`. `None`
    /// for all of them.
    pub max_visible: Option<usize>,
}

impl ExpectedTrigger {
    fn listed(&self) -> usize {
        self.max_visible.unwrap_or(usize::MAX)
    }
}

/// Text typed into the empty field, one `char` at a time, and what it then lists. A `'\n'`
/// is typed with Shift+Enter, which a multi-line Rune field takes as a line break.
#[derive(Clone, Debug)]
pub struct TypedCase {
    /// The text.
    pub text: String,
    /// The names listed in order, `None` for text with no match at its end. A match that lists
    /// nothing keeps the list open only with [`TriggerMenuPattern::empty_message`].
    pub listed: Option<Vec<String>>,
}

/// One argument a command asks for once chosen.
#[derive(Clone, Debug)]
pub struct ExpectedArgument {
    /// Its name, which the last action reports its value under.
    pub name: String,
    /// The ghost text shown at the caret until it is typed, `None` for `<name>`.
    pub hint: Option<String>,
    /// Whether Enter can finish the command without it.
    pub required: bool,
    /// Its suggestions in order with nothing typed, `None` for free text, which lists nothing.
    pub suggestions: Option<Vec<ExpectedSuggestion>>,
    /// Whether Enter takes typed text that is no suggestion as its value, vercel's
    /// `allowCustomValue`.
    pub allow_custom_value: bool,
}

/// A command that asks for arguments once chosen, by vercel's arguments spec.
#[derive(Clone, Debug)]
pub struct ExpectedArguments {
    /// A trigger and a query, whose first listed enabled item is the command. It asks for two
    /// arguments at least. The first is required and suggests items, its first one enabled.
    /// The others are optional.
    pub typed: TypedCase,
    /// What the first argument lists once Backspace goes back to it from the second, with its
    /// first suggestion's label typed.
    pub back_to_first: Vec<String>,
    /// What the trigger lists once Backspace goes back past the first argument's start, with
    /// the command's label typed.
    pub back_to_command: Vec<String>,
    /// Text typed at the first argument that none of its suggestions match, with no space at
    /// its ends. Enter then finishes the command with it as the value, or does nothing where
    /// the argument takes no custom value.
    pub unlisted: String,
}

/// A trigger whose items the app loads, by vercel's loading spec.
#[derive(Clone, Debug)]
pub struct ExpectedLoader {
    /// Seconds the app's server takes to answer a load, at least 0.5, the same for every load.
    /// The answer lands on the first frame this long after the frame its load starts on. Its
    /// answer to a load an edit replaced still arrives.
    pub answer: f64,
    /// A trigger and a query, and what its load lists.
    pub first: TypedCase,
    /// `first` with more typed after it, and what its load lists, which differs from what the
    /// load for `first` lists.
    pub newer: TypedCase,
}

/// An item that submits, and where the fixture shows it.
#[derive(Clone, Debug)]
pub struct ExpectedSubmit {
    /// A trigger and a query, whose first listed enabled item submits.
    pub typed: TypedCase,
    /// An element whose accessible name is the field's text as the app last submitted it, by an
    /// item or by the field's own submit, which Rune makes of Enter and of ⌘Enter or Ctrl+Enter.
    pub submitted_key: String,
}

/// A choice that goes into the text as one token, such as a mention, by vercel's token input.
#[derive(Clone, Debug)]
pub struct ExpectedTokens {
    /// A trigger and a query, whose first listed enabled item goes in as a token. It asks for no
    /// arguments, and choosing it closes the list. The first trigger opens right after a token.
    pub typed: TypedCase,
    /// What the token reads in the text, its trigger included if the app shows one.
    pub label: String,
    /// What a reader hears once the token is in the text, such as `"Inserted mention Ada"`.
    pub inserted: String,
    /// What a reader hears once it is out of the text.
    pub removed: String,
}

/// A control that makes the app write into the field, vercel's `user: false` edit.
#[derive(Clone, Debug)]
pub struct AppEdit {
    /// A control the pointer presses, which keeps focus in the field.
    pub key: String,
    /// What the app then writes at the caret, leaving the caret after it, through
    /// [`TriggerMenuState::editor_mut`](crate::TriggerMenuState::editor_mut). Typed by the
    /// user, it would open a list.
    pub text: String,
}

/// An input method's composition after typed text.
#[derive(Clone, Debug)]
pub struct Composition {
    /// Text typed into the empty field first, empty for none.
    pub typed: TypedCase,
    /// What the input method shows while it composes, which changes nothing.
    pub preedit: String,
    /// What it then commits after the typed text.
    pub commit: String,
    /// What the field lists once it commits, `None` for no match.
    pub listed: Option<Vec<String>>,
}

/// A text field with suggestions after a trigger, vercel's `TriggerMenu`, by its specs and the
/// APG's combobox, as [`Pattern::TriggerMenu`](super::Pattern::TriggerMenu) says. Each
/// optional part the fixture leaves out skips the steps that need it.
#[derive(Clone, Debug)]
pub struct TriggerMenuPattern {
    /// The text field, empty at the start.
    pub field_key: String,
    /// The list, a `listbox`.
    pub list_key: String,
    /// The polite status outside the list.
    pub status_key: String,
    /// The ghost text at the caret.
    pub hint_key: String,
    /// The field's accessible name, which names the list too.
    pub name: String,
    /// A single-line field, a `combobox`. A multi-line field keeps its role.
    pub single_line: bool,
    /// The machine's `auto_highlight`, vercel's `autoHighlight`.
    pub auto_highlight: bool,
    /// The machine's `looping`, vercel's `loop`.
    pub looping: bool,
    /// The empty message, a polite `status` in the open list, `None` without vercel's empty
    /// part, so a query that lists nothing closes the list.
    pub empty_message: Option<String>,
    /// The Tab stop just before the field.
    pub before_key: String,
    /// An element outside the field and the list, which a press lands on.
    pub outside_key: String,
    /// An element whose accessible name is the last open change the app heard,
    /// `"<open>:<reason>"` as vercel's fixture writes it, such as `"true:input-change"`.
    pub opened_key: String,
    /// An element whose accessible name is the app's last selection, `"select:<key>:"` and each
    /// argument as `name=value`, joined by commas, as vercel's fixture writes it.
    pub action_key: String,
    /// The triggers, the shortcut Control+Space. The first is a data trigger that lists two
    /// enabled items or more, and every trigger opens at the field's start.
    pub triggers: Vec<ExpectedTrigger>,
    /// The first trigger and a query that lists two items or more, the first enabled. The check
    /// chooses that item with Enter and with Tab, and types `x` after the query, which keeps
    /// its match.
    pub narrowing: TypedCase,
    /// A trigger and a query that list a disabled item. The arrows reach it, and Enter, Tab and
    /// a press on it choose nothing.
    pub disabled: Option<TypedCase>,
    /// Text typed at the field's start once Escape dismisses the narrowing match, which keeps
    /// that match, such as a space before a trigger that opens after one. The match stays
    /// dismissed where the text moves it. `None` for a first trigger that opens only at the
    /// field's start.
    pub before_dismissed: Option<String>,
    /// Text typed into the empty field, such as a trigger at each boundary, the start's after a
    /// leading space, queries with spaces, with a `char` outside the pattern and past the
    /// longest, and a full-width trigger. None opens a loader's trigger.
    pub typed: Vec<TypedCase>,
    /// A trigger whose items load.
    pub loader: Option<ExpectedLoader>,
    /// A trigger and a query whose first listed enabled item continues.
    pub continuing: Option<TypedCase>,
    /// An item that submits.
    pub submitting: Option<ExpectedSubmit>,
    /// A command that asks for arguments.
    pub arguments: Option<ExpectedArguments>,
    /// A choice that goes in as a token. `None` for a menu whose choices go in as text.
    pub tokens: Option<ExpectedTokens>,
    /// A button that Space presses, which makes the app refuse every opening until pressed
    /// again.
    pub refuse_key: Option<String>,
    /// A control that makes the app write into the field.
    pub app_edit: Option<AppEdit>,
    /// Input method compositions.
    pub compositions: Vec<Composition>,
}

/// A fake server's loads. It answers each one `latency` seconds after the first poll that
/// holds it, a load an edit replaced too.
#[derive(Clone, Debug)]
pub struct LateLoads {
    latency: f64,
    waiting: Vec<(Load, Option<f64>)>,
}

impl LateLoads {
    /// A server that answers `latency` seconds late.
    pub fn new(latency: f64) -> Self {
        Self {
            latency,
            waiting: Vec::new(),
        }
    }

    /// Holds `load` until [`due`](Self::due) hands it out.
    pub fn push(&mut self, load: Load) {
        self.waiting.push((load, None));
    }

    /// Takes out the loads due by `now`, in the order they came.
    pub fn due(&mut self, now: f64) -> Vec<Load> {
        for (_, due) in &mut self.waiting {
            due.get_or_insert(now + self.latency);
        }
        let (ready, waiting): (Vec<_>, Vec<_>) =
            (self.waiting.drain(..)).partition(|(_, due)| due.is_some_and(|due| due <= now + 1e-9));
        self.waiting = waiting;
        ready.into_iter().map(|(load, _)| load).collect()
    }
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &TriggerMenuPattern,
) -> Result<PatternReport, PatternError> {
    fixture_rules(p);
    let mut check = TriggerMenuCheck {
        run: PatternRun::new(rt),
        p,
        shown: Shown::default(),
        reader: None,
    };
    check.run()?;
    check.run.report.result()
}

fn fixture_rules(p: &TriggerMenuPattern) {
    let first = p.triggers.first().expect("the fixture has a trigger");
    let listed = first.items.iter().take(first.listed());
    let enabled = listed.filter(|item| item.enabled).count();
    assert!(enabled >= 2, "the first trigger lists two enabled items");
    assert!(
        p.narrowing.text.starts_with(&first.text),
        "the narrowing text starts with the first trigger"
    );
    let narrowed = p.narrowing.listed.as_deref().unwrap_or_default();
    assert!(
        narrowed.len() >= 2 && trigger_item(p, &narrowed[0]).enabled,
        "the narrowing text lists two items, the first enabled"
    );
    if let Some(case) = &p.disabled {
        let listed = case.listed.as_deref().unwrap_or_default();
        assert!(
            listed.iter().any(|name| !trigger_item(p, name).enabled),
            "the disabled case lists a disabled item"
        );
    }
    assert!(
        p.before_dismissed.as_deref() != Some(""),
        "the text before a dismissed match isn't empty"
    );
    let mut texts = (p.typed.iter())
        .chain(&p.disabled)
        .chain(p.compositions.iter().map(|c| &c.typed))
        .map(|case| case.text.as_str())
        .chain(p.before_dismissed.as_deref());
    assert!(
        !p.single_line || texts.all(|text| !text.contains('\n')),
        "a single-line field types no line break"
    );
    if let Some(a) = &p.arguments {
        let arguments = &command(p, a).arguments;
        assert!(arguments.len() >= 2, "the command asks for two arguments");
        let first = &arguments[0];
        let suggested = first.suggestions.as_deref().unwrap_or_default();
        assert!(
            first.required && suggested.first().is_some_and(|s| s.enabled),
            "the first argument is required and suggests an enabled item first"
        );
        assert!(
            arguments[1..].iter().all(|argument| !argument.required),
            "the arguments after the first are optional"
        );
        assert!(
            !a.unlisted.is_empty() && a.unlisted.trim() == a.unlisted,
            "the unlisted value is text with no space at its ends"
        );
    }
    if let Some(tokens) = &p.tokens {
        let listed = tokens.typed.listed.as_deref().unwrap_or_default();
        let mut items = listed.iter().map(|name| trigger_item(p, name));
        let item = (items.find(|item| item.enabled)).expect("the token's query lists an item");
        assert!(
            item.arguments.is_empty() && item.after == ExpectedAfter::Compose,
            "the token's item asks for no arguments and closes the list"
        );
        let mut triggers = p.triggers.iter();
        assert!(
            triggers.any(|trigger| tokens.typed.text.starts_with(&trigger.text)),
            "the token's text starts with a trigger"
        );
        assert!(!tokens.label.is_empty(), "the token reads something");
    }
    if let Some(loader) = &p.loader {
        assert!(loader.answer >= 0.5, "a load takes half a second");
        assert!(
            loader.newer.text.starts_with(&loader.first.text),
            "the newer query types on after the first"
        );
    }
}

fn trigger_item<'p>(p: &'p TriggerMenuPattern, name: &str) -> &'p ExpectedSuggestion {
    let mut items = p.triggers.iter().flat_map(|trigger| &trigger.items);
    (items.find(|item| item.name == name))
        .unwrap_or_else(|| panic!("no trigger lists an item named {name}"))
}

fn command<'p>(p: &'p TriggerMenuPattern, a: &ExpectedArguments) -> &'p ExpectedSuggestion {
    let listed = a.typed.listed.as_deref().unwrap_or_default();
    let mut items = listed.iter().map(|name| trigger_item(p, name));
    (items.find(|item| item.enabled)).expect("the command's query lists an enabled item")
}

fn suggestions(argument: &ExpectedArgument) -> Option<Vec<&ExpectedSuggestion>> {
    (argument.suggestions.as_ref()).map(|items| items.iter().collect())
}

#[derive(Clone, Default)]
struct Shown<'a> {
    text: String,
    caret: usize,
    matched: Matched,
    level: Option<&'a ExpectedTrigger>,
    open: bool,
    listed: Vec<&'a ExpectedSuggestion>,
    highlighted: Option<usize>,
    arrow_moved_highlight: bool,
    argument: Option<String>,
    hint: String,
    busy: bool,
    said: String,
    open_change: OpenChange,
    action: String,
    submitted: String,
    focus: Option<(String, bool)>,
}

#[derive(Clone, Default)]
enum Matched {
    #[default]
    Nothing,
    Trigger {
        start: usize,
        trigger: String,
    },
    Continued {
        start: usize,
    },
}

impl Matched {
    fn start(&self) -> usize {
        match self {
            Matched::Nothing => panic!("the model has no match"),
            Matched::Trigger { start, .. } | Matched::Continued { start } => *start,
        }
    }

    fn trigger(&self) -> &str {
        match self {
            Matched::Trigger { trigger, .. } => trigger,
            _ => "",
        }
    }
}

#[derive(Clone, Default)]
enum OpenChange {
    #[default]
    AnyClose,
    Exactly(String),
}

struct TriggerMenuCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a TriggerMenuPattern,
    shown: Shown<'a>,
    /// A screen reader's link while the token steps run, which reads every announcement in turn.
    reader: Option<AccessibilityLink>,
}

type Step<T = ()> = Result<T, PatternError>;

impl<'a, S: 'static> TriggerMenuCheck<'a, S> {
    fn run(&mut self) -> Step {
        let p = self.p;
        self.at_rest()?;
        for case in &p.typed {
            self.start_from_empty(&format!("empty the field for {:?}", case.text))?;
            self.type_case(case)?;
        }
        self.arrows()?;
        self.choosing()?;
        self.pointer()?;
        if let Some(case) = &p.disabled {
            self.disabled(case)?;
        }
        self.dismissing()?;
        if let Some(before) = &p.before_dismissed {
            self.moved_dismissal(before)?;
        }
        if let Some(loader) = &p.loader {
            self.loads(loader)?;
        }
        if let Some(case) = &p.continuing {
            self.continuing(case)?;
        }
        if let Some(submit) = &p.submitting {
            self.command_enter_waits(submit)?;
            self.tab_never_submits(submit)?;
            self.enter_submits(submit)?;
        }
        if let Some(arguments) = &p.arguments {
            self.arguments(arguments)?;
            self.unlisted_value(arguments)?;
        }
        if let Some(tokens) = &p.tokens {
            self.tokens(tokens)?;
        }
        if let Some(key) = &p.refuse_key {
            self.refused(key)?;
        }
        if let Some(edit) = &p.app_edit {
            self.app_edit(edit)?;
        }
        for composition in &p.compositions {
            self.composition(composition)?;
        }
        Ok(())
    }

    fn at_rest(&mut self) -> Step {
        let p = self.p;
        let step = "Tab into the field: closed";
        self.run.focus(step, &p.before_key)?;
        let tree = self.run.key(step, Key::Tab, PLAIN)?;
        self.baseline(step, &tree)?;
        self.shown.focus = Some((p.field_key.clone(), true));
        self.expect(step, &tree)
    }

    fn arrows(&mut self) -> Step {
        let p = self.p;
        let first = &p.triggers[0];
        self.start_from_empty("empty the field for the arrows")?;
        self.type_trigger(first)?;
        let count = self.shown.listed.len();
        for n in 1..=count + 1 {
            self.arrow(&format!("Down #{n}"), Key::Down, 1)?;
        }
        for n in 1..=count + 1 {
            self.arrow(&format!("Up #{n}"), Key::Up, -1)?;
        }
        self.arrow("PageDown", Key::PageDown, PAGE)?;
        self.arrow("PageUp", Key::PageUp, -PAGE)?;
        let tail = &p.narrowing.text[first.text.len()..];
        let step = format!("type {tail:?} on: a reader no longer hears the highlight");
        let tree = self.type_text(&step, tail)?;
        self.shown.text = p.narrowing.text.clone();
        self.shown.caret = self.shown.text.len();
        let listed = self.trigger_listing(p.narrowing.listed.as_deref());
        self.model_listing(listed, "input-change");
        self.expect(&step, &tree)?;
        self.pause(&format!("{step}, once typing pauses"))?;
        let step = "End closes the list as a caret move, and the field keeps it";
        let tree = self.run.key(step, Key::End, PLAIN)?;
        self.close("caret-move");
        self.expect(step, &tree)?;
        self.pause(step)
    }

    fn choosing(&mut self) -> Step {
        let p = self.p;
        for (how, key) in [("Enter", Key::Enter), ("Tab", Key::Tab)] {
            self.start_from_empty(&format!("empty the field to choose with {how}"))?;
            self.type_case(&p.narrowing)?;
            if !p.auto_highlight {
                if how == "Enter" {
                    let step = "Enter with nothing highlighted chooses nothing";
                    let tree = self.run.key(step, Key::Enter, PLAIN)?;
                    self.expect(step, &tree)?;
                }
                self.arrow("Down highlights the first item", Key::Down, 1)?;
            }
            let chosen = self.highlighted().expect("a highlighted item");
            let step = format!("{how} inserts {}, its trigger and a space", chosen.name);
            let tree = self.run.key(&step, key, PLAIN)?;
            self.model_chose(chosen, how == "Tab");
            self.expect(&step, &tree)?;
            self.pause(&format!("{step}, once it settles"))?;
        }
        let step = "Undo takes the insertion back in one step, and the list opens on it";
        let tree = self.run.key(step, Key::Command('z'), PRIMARY)?;
        self.model_typed_into_empty(&p.narrowing.text);
        let listed = self.trigger_listing(p.narrowing.listed.as_deref());
        self.model_listing(listed, "input-change");
        self.expect(step, &tree)?;
        self.pause(step)
    }

    fn pointer(&mut self) -> Step {
        let p = self.p;
        let first = &p.triggers[0];
        self.start_from_empty("empty the field for the pointer")?;
        self.type_trigger(first)?;
        let at = self.shown.listed.iter().rposition(|item| item.enabled);
        let at = at.expect("an enabled item");
        let target = self.shown.listed[at];
        let option = self.option_key(&target.name)?;
        let step = format!("the pointer on {} highlights it, unheard", target.name);
        let offset = self.run.rt.scroll_offset_f64(&p.list_key);
        self.run.hover(&step, &option)?;
        let tree = self.run.settle(&step)?;
        self.shown.highlighted = Some(at);
        self.expect(&step, &tree)?;
        let now = self.run.rt.scroll_offset_f64(&p.list_key);
        let stays = format!("{step}: the list doesn't scroll under the pointer");
        self.run.check(&stays, offset, now)?;
        let step = format!("a press on {} chooses it, and focus stays", target.name);
        let tree = self.run.click(&step, &option)?;
        self.model_chose(target, false);
        self.shown.focus = Some((p.field_key.clone(), false));
        self.expect(&step, &tree)
    }

    fn disabled(&mut self, case: &'a TypedCase) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field for a disabled item")?;
        self.type_case(case)?;
        let at = self.shown.listed.iter().position(|item| !item.enabled);
        let at = at.expect("a disabled item");
        let item = self.shown.listed[at];
        let option = self.option_key(&item.name)?;
        let step = format!("a press on the disabled {} chooses nothing", item.name);
        let tree = self.run.click(&step, &option)?;
        self.shown.focus = Some((p.field_key.clone(), false));
        self.expect(&step, &tree)?;
        self.shown.focus = Some((p.field_key.clone(), true));
        for n in 1..=self.shown.listed.len() {
            if self.shown.highlighted == Some(at) {
                break;
            }
            let step = format!("Down #{n} toward the disabled {}", item.name);
            self.arrow(&step, Key::Down, 1)?;
        }
        for (how, key) in [("Enter", Key::Enter), ("Tab", Key::Tab)] {
            let step = format!("{how} on the disabled {} chooses nothing", item.name);
            let tree = self.run.key(&step, key, PLAIN)?;
            self.expect(&step, &tree)?;
        }
        Ok(())
    }

    fn dismissing(&mut self) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field to dismiss")?;
        self.type_case(&p.narrowing)?;
        let step = "Escape closes the list and keeps the text and focus";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.close("escape-key");
        self.expect(step, &tree)?;
        self.pause(step)?;
        let step = "type x on: the dismissed match stays closed";
        let tree = self.run.key(step, Key::Text("x".into()), PLAIN)?;
        self.shown.text.push('x');
        self.shown.caret += 1;
        self.expect(step, &tree)?;
        let step = "Backspace: the dismissed match stays closed";
        let tree = self.run.key(step, Key::Backspace, PLAIN)?;
        self.shown.text.pop();
        self.shown.caret -= 1;
        self.expect(step, &tree)?;
        self.pause(step)?;
        self.shortcut("Control+Space reopens the dismissed match")?;

        let matched = &self.shown.matched;
        let query_start = matched.start() + matched.trigger().len();
        let moves = self.shown.text[query_start..].chars().count() + 1;
        for n in 1..=moves {
            let step = format!("Left #{n}: out of the match, the list closes");
            let tree = self.run.key(&step, Key::Left, PLAIN)?;
            let before = self.shown.text[..self.shown.caret].chars().next_back();
            self.shown.caret -= before.map_or(0, char::len_utf8);
            if self.shown.caret < query_start {
                self.close("caret-move");
            }
            self.expect(&step, &tree)?;
        }
        self.pause("the caret moved out of the match")?;
        for n in 1..=moves {
            let step = format!("Right #{n}: back into the match, the list stays closed");
            let tree = self.run.key(&step, Key::Right, PLAIN)?;
            let after = self.shown.text[self.shown.caret..].chars().next();
            self.shown.caret += after.map_or(0, char::len_utf8);
            self.expect(&step, &tree)?;
        }

        self.shortcut("Control+Space opens the match at the caret")?;
        let step = "a press outside closes the list";
        let tree = self.run.click(step, &p.outside_key)?;
        self.close("outside-press");
        self.shown.focus = None;
        self.expect(step, &tree)?;
        self.focus_field("focus the field again: the list stays closed")?;

        self.shortcut("Control+Space opens it again")?;
        let step = "Shift+Tab moves focus out, and the list closes";
        let tree = self.run.key(step, Key::Tab, SHIFT)?;
        self.close("focus-out");
        self.shown.focus = Some((p.before_key.clone(), true));
        self.expect(step, &tree)?;
        self.focus_field("focus the field again: the list stays closed")?;

        self.shortcut("Control+Space opens it once more")?;
        let step = "the window losing focus closes the list";
        let tree = self.run.blur_window(step)?;
        self.close("window-blur");
        self.expect(step, &tree)?;
        self.run.rt.window_focus(true);
        self.focus_field("the window and the field get focus back: the list stays closed")
    }

    fn moved_dismissal(&mut self, before: &str) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field to move a dismissed match")?;
        self.type_case(&p.narrowing)?;
        let step = "Escape dismisses the match";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.close("escape-key");
        self.expect(step, &tree)?;
        self.pause(step)?;
        let step = "Home moves the caret to the field's start";
        let tree = self.run.key(step, Key::Home, PLAIN)?;
        self.shown.caret = 0;
        self.expect(step, &tree)?;
        let step = format!("type {before:?} before the dismissed match, which moves it");
        let tree = self.type_text(&step, before)?;
        self.shown.text.insert_str(0, before);
        self.shown.caret = before.len();
        self.expect(&step, &tree)?;
        let step = "End moves the caret back to the end of the match";
        let tree = self.run.key(step, Key::End, PLAIN)?;
        self.shown.caret = self.shown.text.len();
        self.expect(step, &tree)?;
        let step = "Backspace: the moved match stays dismissed";
        let tree = self.run.key(step, Key::Backspace, PLAIN)?;
        let last = self.shown.text.pop().expect("the narrowing text");
        self.shown.caret -= last.len_utf8();
        self.expect(step, &tree)?;
        self.pause(step)
    }

    fn loads(&mut self, loader: &'a ExpectedLoader) -> Step {
        self.start_from_empty("empty the field for a load")?;
        self.type_loading(&loader.first)?;
        let step = "the status says it loads";
        let tree = self.pass(step, STATUS_PAUSE + 2.0 * FRAME)?;
        self.shown.said = self.expected_status();
        self.expect(step, &tree)?;
        self.landed(&loader.first)?;

        self.start_from_empty("empty the field for a newer query")?;
        self.type_loading(&loader.first)?;
        let step = "the load starts";
        let tree = self.pass(step, LOAD_PAUSE + loader.answer / 2.0)?;
        self.shown.said = self.expected_status();
        self.expect(step, &tree)?;
        let tail = &loader.newer.text[loader.first.text.len()..];
        let step = format!("type {tail:?} on while it loads");
        let tree = self.type_text(&step, tail)?;
        self.shown.text = loader.newer.text.clone();
        self.shown.caret = self.shown.text.len();
        self.expect(&step, &tree)?;
        let step = "the replaced load's answer arrives and lists nothing";
        let tree = self.pass(step, loader.answer / 2.0 + 2.0 * FRAME)?;
        self.expect(step, &tree)?;
        self.landed(&loader.newer)
    }

    fn type_loading(&mut self, case: &'a TypedCase) -> Step {
        let step = format!("type {:?}: open and busy, with nothing listed", case.text);
        let tree = self.type_text(&step, &case.text)?;
        self.model_typed_into_empty(&case.text);
        self.shown.busy = true;
        self.model_listing(Some(Vec::new()), "input-change");
        self.expect(&step, &tree)
    }

    fn landed(&mut self, case: &'a TypedCase) -> Step {
        let step = format!("the load for {:?} lands, and the status says so", case.text);
        let tree = self.pass(&step, PAUSE)?;
        self.shown.busy = false;
        let listed = self.trigger_listing(case.listed.as_deref());
        self.model_listing(listed, "input-change");
        self.shown.said = self.expected_status();
        self.expect(&step, &tree)
    }

    fn continuing(&mut self, case: &'a TypedCase) -> Step {
        self.start_from_empty("empty the field for an item that continues")?;
        self.type_case(case)?;
        for n in 1..=2 {
            self.highlight_one()?;
            let chosen = self.highlighted().expect("a highlighted item");
            let step = format!("Enter #{n} inserts {}", chosen.name);
            let tree = self.run.key(&step, Key::Enter, PLAIN)?;
            self.model_chose(chosen, false);
            self.expect(&step, &tree)?;
            self.pause(&format!("{step}, once it settles"))?;
        }
        Ok(())
    }

    /// An app that sends on ⌘Enter, or on Ctrl+Enter off Apple platforms, sends no half-typed
    /// match.
    fn command_enter_waits(&mut self, submit: &'a ExpectedSubmit) -> Step {
        self.start_from_empty("empty the field to press a command Enter")?;
        self.type_case(&submit.typed)?;
        let step = "a command Enter while the list is open chooses and submits nothing";
        let what = format!("{step}: the app has submitted other text, so a submission would show");
        let unseen = self.shown.submitted != self.shown.text;
        self.run.check(&what, true, unseen)?;
        let tree = self.run.key(step, Key::Enter, PRIMARY)?;
        self.expect(step, &tree)
    }

    fn tab_never_submits(&mut self, submit: &'a ExpectedSubmit) -> Step {
        self.start_from_empty("empty the field to choose an item that submits with Tab")?;
        self.type_case(&submit.typed)?;
        self.highlight_one()?;
        let chosen = self.highlighted().expect("a highlighted item");
        let step = format!("Tab inserts {} and never submits", chosen.name);
        let written = format!("{}{} ", self.shown.matched.trigger(), chosen.name);
        let what = format!("{step}: the app has submitted other text, so a submission would show");
        let unseen = self.shown.submitted != written;
        self.run.check(&what, true, unseen)?;
        let tree = self.run.key(&step, Key::Tab, PLAIN)?;
        self.model_chose(chosen, true);
        self.expect(&step, &tree)
    }

    fn enter_submits(&mut self, submit: &'a ExpectedSubmit) -> Step {
        self.start_from_empty("empty the field to choose an item that submits with Enter")?;
        self.type_case(&submit.typed)?;
        self.highlight_one()?;
        let chosen = self.highlighted().expect("a highlighted item");
        let step = format!("Enter inserts {} and submits", chosen.name);
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.model_chose(chosen, false);
        self.expect(&step, &tree)
    }

    fn arguments(&mut self, a: &'a ExpectedArguments) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field for a command")?;
        self.type_case(&a.typed)?;
        let command = self.choose_first_command()?;
        let first = &command.arguments[0];

        self.highlight_one()?;
        let value = self.highlighted().expect("a suggestion");
        let step = format!("Tab accepts {} and asks for the next argument", value.name);
        let tree = self.run.key(&step, Key::Tab, PLAIN)?;
        self.model_accept(command, value, 1, "item-press");
        self.expect(&step, &tree)?;
        self.pause(&step)?;

        let step = "Backspace goes back to the first argument";
        let tree = self.run.key(step, Key::Backspace, PLAIN)?;
        self.shown.text.pop();
        self.shown.caret -= 1;
        self.model_argument(command, 0, &value.name);
        let listed = self.argument_listing(first, &a.back_to_first);
        self.model_listing(Some(listed), "input-change");
        self.expect(step, &tree)?;
        self.pause(step)?;

        let step = "Backspace past the first argument's start goes back to the command";
        let mut tree = Value::Null;
        for _ in 0..=value.name.chars().count() {
            tree = self.run.key(step, Key::Backspace, PLAIN)?;
            self.shown.text.pop();
        }
        self.shown.caret = self.shown.text.len();
        self.shown.argument = None;
        self.shown.hint.clear();
        let listed = self.trigger_listing(Some(&a.back_to_command));
        self.model_listing(listed, "input-change");
        self.expect(step, &tree)?;
        self.pause(step)?;

        self.choose_first_command()?;
        self.highlight_one()?;
        let value = self.highlighted().expect("a suggestion");
        let step = format!("Tab accepts {} again", value.name);
        let tree = self.run.key(&step, Key::Tab, PLAIN)?;
        self.model_accept(command, value, 1, "item-press");
        self.expect(&step, &tree)?;
        let second = self.highlighted();
        let step = "Enter finishes the command with only optional arguments left";
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        let mut values = vec![(first.name.as_str(), value.key.as_str())];
        if let Some(second) = second {
            values.push((command.arguments[1].name.as_str(), second.key.as_str()));
        }
        self.model_finish(command, &values, false);
        self.expect(step, &tree)?;
        self.pause(step)?;

        self.start_from_empty("empty the field to finish at the first argument")?;
        self.type_case(&a.typed)?;
        self.choose_first_command()?;
        if !p.auto_highlight {
            let step = "Enter with nothing chosen for a required argument does nothing";
            let tree = self.run.key(step, Key::Enter, PLAIN)?;
            self.expect(step, &tree)?;
            self.arrow("Down highlights the first suggestion", Key::Down, 1)?;
        }
        let value = self.highlighted().expect("a suggestion");
        let step = format!("Enter accepts {} and finishes the command", value.name);
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.model_finish(command, &[(first.name.as_str(), value.key.as_str())], false);
        self.expect(&step, &tree)?;
        self.pause(&step)
    }

    fn unlisted_value(&mut self, a: &'a ExpectedArguments) -> Step {
        self.start_from_empty("empty the field to give a value no suggestion has")?;
        self.type_case(&a.typed)?;
        let command = self.choose_first_command()?;
        let first = &command.arguments[0];
        let step = format!(
            "type {:?}, which no {} suggestion matches",
            a.unlisted, first.name
        );
        let tree = self.type_text(&step, &a.unlisted)?;
        self.shown.text.push_str(&a.unlisted);
        self.shown.caret = self.shown.text.len();
        self.model_argument(command, 0, &a.unlisted);
        let listed = suggestions(first).map(|_| Vec::new());
        self.model_listing(listed, "input-change");
        self.expect(&step, &tree)?;
        self.pause(&step)?;
        let step = match first.allow_custom_value {
            true => format!("Enter finishes the command with {:?}", a.unlisted),
            false => format!(
                "Enter takes no {:?}, as {} has no custom value",
                a.unlisted, first.name
            ),
        };
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        if first.allow_custom_value {
            let values = [(first.name.as_str(), a.unlisted.as_str())];
            self.model_finish(command, &values, false);
        }
        self.expect(&step, &tree)?;
        self.pause(&step)
    }

    fn choose_first_command(&mut self) -> Step<&'a ExpectedSuggestion> {
        self.highlight_one()?;
        let command = self.highlighted().expect("the command");
        let step = format!(
            "Enter chooses {}, which asks for its arguments",
            command.name
        );
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.model_chose(command, false);
        self.expect(&step, &tree)?;
        self.pause(&step)?;
        Ok(command)
    }

    fn model_accept(
        &mut self,
        command: &'a ExpectedSuggestion,
        value: &ExpectedSuggestion,
        next: usize,
        why: &str,
    ) {
        let inserted = format!("{} ", value.name);
        self.shown.text.insert_str(self.shown.caret, &inserted);
        self.shown.caret += inserted.len();
        self.model_argument(command, next, "");
        let listed = suggestions(&command.arguments[next]);
        self.model_listing(listed, why);
    }

    fn model_argument(&mut self, command: &ExpectedSuggestion, index: usize, typed: &str) {
        let from = if typed.is_empty() { index } else { index + 1 };
        let hints: Vec<String> = (command.arguments[from..].iter())
            .map(|argument| match &argument.hint {
                Some(hint) => hint.clone(),
                None => format!("<{}>", argument.name),
            })
            .collect();
        self.shown.argument = Some(command.arguments[index].name.clone());
        self.shown.hint = hints.join(" ");
    }

    /// Each token step hears every announcement through a reader's link, so one said twice fails.
    /// A link that is never activated then takes the reader away, and later steps read the
    /// announcer from the tree again.
    fn tokens(&mut self, t: &'a ExpectedTokens) -> Step {
        let reader = AccessibilityLink::new();
        reader.activate();
        self.reader = Some(reader);
        let checked = self.token_steps(t);
        self.reader = None;
        let _ = AccessibilityLink::new().service(self.run.rt, READER_ROOT);
        checked
    }

    fn token_steps(&mut self, t: &'a ExpectedTokens) -> Step {
        let label = t.label.as_str();
        let end = label.len();
        let after = format!("{label}x");
        let before = format!("x{label}");
        let x = || Key::Text("x".into());
        let undo = || Key::Command('z');
        self.start_from_empty("empty the field for a token")?;
        self.type_case(&t.typed)?;
        self.token_goes_in(t)?;
        let step = "Undo takes the token and its space back in one step, and the list opens on it";
        self.token_key(step, undo(), PRIMARY, Some(&t.removed), |c| {
            c.model_typed_into_empty(&t.typed.text);
            let listed = c.trigger_listing(t.typed.listed.as_deref());
            c.model_listing(listed, "input-change");
        })?;
        self.token_goes_in(t)?;

        let step = "Backspace takes the space after the token, and the list stays closed";
        self.token_key(step, Key::Backspace, PLAIN, None, |c| c.holds(label, end))?;
        self.pause(step)?;
        let step = "type x right after the token: the list stays closed";
        self.token_key(step, x(), PLAIN, None, |c| c.holds(&after, end + 1))?;
        let step = "Backspace takes the x after the token";
        self.token_key(step, Key::Backspace, PLAIN, None, |c| c.holds(label, end))?;

        let first = &self.p.triggers[0];
        let step = format!("type {:?} right after the token: every item", first.text);
        let tree = self.type_text(&step, &first.text)?;
        self.model_typed_into_empty(&format!("{label}{}", first.text));
        self.model_listing(Some(first.items.iter().collect()), "input-change");
        self.expect(&step, &tree)?;
        let step = "Backspace takes the trigger after the token, and the list closes";
        let mut tree = Value::Null;
        for _ in first.text.chars() {
            tree = self.run.key(step, Key::Backspace, PLAIN)?;
        }
        self.close("input-change");
        self.holds(label, end);
        self.expect(step, &tree)?;

        let step = "Left crosses the whole token";
        self.token_key(step, Key::Left, PLAIN, None, |c| c.holds(label, 0))?;
        let step = "type x before the token";
        self.token_key(step, x(), PLAIN, None, |c| c.holds(&before, 1))?;
        let step = "Backspace takes the x before the token";
        self.token_key(step, Key::Backspace, PLAIN, None, |c| c.holds(label, 0))?;
        let step = "Right crosses the whole token";
        self.token_key(step, Key::Right, PLAIN, None, |c| c.holds(label, end))?;
        let step = "Backspace takes the whole token out";
        let removed = Some(t.removed.as_str());
        self.token_key(step, Key::Backspace, PLAIN, removed, |c| c.holds("", 0))?;
        let step = "Undo brings the token back in one step, and the list stays closed";
        let inserted = Some(t.inserted.as_str());
        self.token_key(step, undo(), PRIMARY, inserted, |c| c.holds(label, end))?;
        self.pause(step)
    }

    fn token_goes_in(&mut self, t: &ExpectedTokens) -> Step {
        self.highlight_one()?;
        let chosen = self.highlighted().expect("a highlighted item");
        let step = format!("Enter puts {} in as a token and a space", chosen.name);
        let inserted = Some(t.inserted.as_str());
        self.token_key(&step, Key::Enter, PLAIN, inserted, |c| {
            c.replace_match(&format!("{} ", t.label));
            c.model_selected(chosen, &[], false);
        })?;
        self.pause(&step)
    }

    /// Presses `key`, checks the page against what `model` says it leaves, and then every
    /// announcement it makes. `announced` is what one says, and `None` or empty words are silence.
    fn token_key(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        announced: Option<&str>,
        model: impl FnOnce(&mut Self),
    ) -> Step {
        let _ = self.heard();
        let tree = self.run.key(step, key, mods)?;
        model(self);
        self.expect(step, &tree)?;
        let expected = announced.filter(|words| !words.is_empty());
        let heard = self.heard();
        self.run.check(
            &format!("{step}: what is announced"),
            expected.into_iter().map(str::to_owned).collect(),
            heard,
        )
    }

    /// What the reader's link hears, in turn, until it has nothing new. Rune sends one
    /// announcement per tree update.
    fn heard(&mut self) -> Vec<String> {
        use rune::rune_a11y::Role;
        let reader = self
            .reader
            .as_mut()
            .expect("the token steps read through a link");
        let rt = &mut *self.run.rt;
        std::iter::from_fn(|| {
            let update = reader.service(rt, READER_ROOT)?;
            let mut nodes = update.nodes.iter().map(|(_, node)| node);
            let node =
                nodes.find(|node| node.role() == Role::Status && node.author_id().is_none())?;
            let words = node.label().unwrap_or_default();
            Some(words.trim_end_matches('\u{200B}').to_owned())
        })
        .collect()
    }

    fn holds(&mut self, text: &str, caret: usize) {
        self.shown.text = text.to_owned();
        self.shown.caret = caret;
    }

    fn refused(&mut self, key: &str) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field for a refused opening")?;
        let step = "Space on the refusing control: the app refuses openings";
        self.run.focus(step, key)?;
        let tree = self.run.space(step)?;
        self.shown.focus = Some((key.to_owned(), true));
        self.expect(step, &tree)?;
        self.focus_field("focus the field")?;
        let step = format!("type {:?}: the app refuses the opening", p.narrowing.text);
        let tree = self.type_text(&step, &p.narrowing.text)?;
        self.shown.text = p.narrowing.text.clone();
        self.shown.caret = self.shown.text.len();
        self.shown.open_change = OpenChange::Exactly("true:input-change".to_owned());
        self.expect(&step, &tree)?;
        self.pause(&step)?;
        let step = "Space on the refusing control again: the app lets it open";
        self.run.focus(step, key)?;
        let tree = self.run.space(step)?;
        self.shown.focus = Some((key.to_owned(), true));
        self.expect(step, &tree)?;
        self.focus_field("focus the field: nothing opens")
    }

    fn app_edit(&mut self, edit: &AppEdit) -> Step {
        let p = self.p;
        self.start_from_empty("empty the field for the app's edit")?;
        let step = format!("the app writes {:?}, which opens nothing", edit.text);
        let tree = self.run.click(&step, &edit.key)?;
        self.shown.text = edit.text.clone();
        self.shown.caret = self.shown.text.len();
        self.shown.focus = Some((p.field_key.clone(), false));
        self.expect(&step, &tree)?;
        self.pause(&step)
    }

    fn composition(&mut self, c: &'a Composition) -> Step {
        self.start_from_empty(&format!("empty the field to compose {:?}", c.commit))?;
        if !c.typed.text.is_empty() {
            self.type_case(&c.typed)?;
        }
        let step = format!("compose {:?}: nothing changes", c.preedit);
        let at = c.preedit.len();
        let preedit = Ime::Preedit(c.preedit.clone(), Some((at, at)), Vec::new());
        let tree = self.ime(&step, preedit)?;
        self.expect(&step, &tree)?;
        let step = format!("commit {:?}", c.commit);
        let tree = self.ime(&step, Ime::Commit(c.commit.clone()))?;
        self.shown.text.push_str(&c.commit);
        self.shown.caret = self.shown.text.len();
        let text = self.shown.text.clone();
        self.model_typed_into_empty(&text);
        let listed = self.trigger_listing(c.listed.as_deref());
        self.model_listing(listed, "input-change");
        self.expect(&step, &tree)?;
        self.pause(&step)
    }

    fn ime(&mut self, step: &str, event: Ime) -> Step<Value> {
        self.run.rt.ime(event);
        self.run.rt.frame(FRAME);
        self.run.settle(step)
    }

    fn start_from_empty(&mut self, step: &str) -> Step {
        let p = self.p;
        self.run.focus(step, &p.field_key)?;
        for _ in 0..256 {
            let (text, range) = self.field_element(step)?;
            if text.is_empty() {
                break;
            }
            let caret = range.map_or(text.len(), |[_, focus]| focus);
            let key = if caret > 0 {
                Key::Backspace
            } else {
                Key::Delete
            };
            self.run.key(step, key, PLAIN)?;
        }
        let tree = self.pass(step, PAUSE)?;
        self.shown = Shown {
            focus: Some((p.field_key.clone(), true)),
            ..Shown::default()
        };
        self.baseline(step, &tree)?;
        self.expect(step, &tree)
    }

    fn baseline(&mut self, step: &str, tree: &Value) -> Step {
        let p = self.p;
        let opened = self.readout(step, tree, &p.opened_key)?;
        self.shown.open_change = OpenChange::Exactly(opened);
        self.shown.action = self.readout(step, tree, &p.action_key)?;
        if let Some(submit) = &p.submitting {
            self.shown.submitted = self.readout(step, tree, &submit.submitted_key)?;
        }
        Ok(())
    }

    fn type_case(&mut self, case: &'a TypedCase) -> Step {
        let step = format!("type {:?}", case.text);
        let tree = self.type_text(&step, &case.text)?;
        self.model_typed_into_empty(&case.text);
        let listed = self.trigger_listing(case.listed.as_deref());
        self.model_listing(listed, "input-change");
        if !self.shown.open {
            self.shown.open_change = OpenChange::AnyClose;
        }
        self.expect(&step, &tree)?;
        self.pause(&format!("{step}, once typing pauses"))
    }

    fn type_trigger(&mut self, trigger: &'a ExpectedTrigger) -> Step {
        let step = format!("type {:?}: every item", trigger.text);
        let tree = self.type_text(&step, &trigger.text)?;
        self.model_typed_into_empty(&trigger.text);
        self.model_listing(Some(trigger.items.iter().collect()), "input-change");
        self.expect(&step, &tree)?;
        self.pause(&format!("{step}, once typing pauses"))
    }

    fn type_text(&mut self, step: &str, text: &str) -> Step<Value> {
        let mut tree = self.run.settle(step)?;
        for c in text.chars() {
            let key = match c {
                '\n' => (Key::Enter, SHIFT),
                c => (Key::Text(c.to_string()), PLAIN),
            };
            tree = self.run.key(step, key.0, key.1)?;
        }
        Ok(tree)
    }

    fn model_typed_into_empty(&mut self, text: &str) {
        let p = self.p;
        let found = (p.triggers.iter())
            .filter_map(|trigger| text.rfind(&trigger.text).map(|at| (at, trigger)))
            .max_by_key(|(at, trigger)| (*at, trigger.text.len()));
        let s = &mut self.shown;
        s.text = text.to_owned();
        s.caret = text.len();
        s.matched = match found {
            Some((start, trigger)) => Matched::Trigger {
                start,
                trigger: trigger.text.clone(),
            },
            None => Matched::Nothing,
        };
        s.level = found.map(|(_, trigger)| trigger);
        s.argument = None;
        s.hint.clear();
    }

    fn shortcut(&mut self, step: &str) -> Step {
        let tree = self.run.key(step, Key::Text(" ".into()), CTRL)?;
        let text = self.shown.text[..self.shown.caret].to_owned();
        let listed = match text.strip_prefix(self.p.narrowing.text.as_str()) {
            Some("") => self.trigger_listing(self.p.narrowing.listed.as_deref()),
            _ => panic!("the check reopens only the narrowing text, not {text:?}"),
        };
        self.model_listing(listed, "shortcut");
        self.expect(step, &tree)?;
        self.pause(step)
    }

    fn focus_field(&mut self, step: &str) -> Step {
        let p = self.p;
        let tree = self.run.focus(step, &p.field_key)?;
        self.shown.focus = Some((p.field_key.clone(), true));
        self.expect(step, &tree)
    }

    fn highlight_one(&mut self) -> Step {
        if self.shown.highlighted.is_none() {
            self.arrow("Down highlights the first item", Key::Down, 1)?;
        }
        Ok(())
    }

    fn arrow(&mut self, step: &str, key: Key, by: isize) -> Step {
        let tree = self.run.key(step, key, PLAIN)?;
        let looping = self.p.looping;
        let s = &mut self.shown;
        if s.open && !s.listed.is_empty() {
            let count = s.listed.len() as isize;
            let next = match s.highlighted {
                None if by > 0 => 0,
                None => count - 1,
                Some(at) if looping && by.abs() == 1 => (at as isize + by).rem_euclid(count),
                Some(at) => (at as isize + by).clamp(0, count - 1),
            };
            s.highlighted = Some(next as usize);
            s.arrow_moved_highlight = true;
        }
        self.expect(step, &tree)
    }

    fn pause(&mut self, step: &str) -> Step {
        let step = format!("{step}: the status");
        let tree = self.pass(&step, PAUSE)?;
        self.shown.said = self.expected_status();
        self.expect(&step, &tree)
    }

    fn pass(&mut self, step: &str, seconds: f64) -> Step<Value> {
        for _ in 0..(seconds / FRAME).ceil() as usize {
            self.run.rt.frame(FRAME);
        }
        self.run.settle(step)
    }

    fn model_listing(&mut self, listed: Option<Vec<&'a ExpectedSuggestion>>, why: &str) {
        let p = self.p;
        let kept = self.highlighted().map(|item| item.name.as_str());
        let s = &mut self.shown;
        let was_open = s.open;
        let (open, listed) = match listed {
            None => (false, Vec::new()),
            Some(mut listed) => {
                listed.truncate(s.level.map_or(usize::MAX, ExpectedTrigger::listed));
                let open = !listed.is_empty() || s.busy || p.empty_message.is_some();
                (open, listed)
            }
        };
        let first =
            (listed.iter().position(|item| item.enabled)).or((!listed.is_empty()).then_some(0));
        s.highlighted = match (open, p.auto_highlight) {
            (false, _) => None,
            (true, true) => first,
            (true, false) => kept.and_then(|name| listed.iter().position(|item| item.name == name)),
        };
        s.listed = if open { listed } else { Vec::new() };
        s.open = open;
        s.arrow_moved_highlight = false;
        if open != was_open {
            s.open_change = OpenChange::Exactly(format!("{open}:{why}"));
        }
    }

    fn close(&mut self, why: &str) {
        let s = &mut self.shown;
        if s.open {
            s.open_change = OpenChange::Exactly(format!("false:{why}"));
        }
        s.open = false;
        s.listed.clear();
        s.highlighted = None;
        s.arrow_moved_highlight = false;
        s.busy = false;
        s.argument = None;
        s.hint.clear();
        s.level = None;
    }

    fn model_chose(&mut self, item: &'a ExpectedSuggestion, tab: bool) {
        let inserted = format!("{}{} ", self.shown.matched.trigger(), item.name);
        self.replace_match(&inserted);
        let Some(first) = item.arguments.first() else {
            return self.model_selected(item, &[], tab);
        };
        self.model_argument(item, 0, "");
        self.model_listing(suggestions(first), "item-press");
    }

    fn model_finish(
        &mut self,
        command: &'a ExpectedSuggestion,
        values: &[(&str, &str)],
        tab: bool,
    ) {
        let first = format!("{}{}", self.shown.matched.trigger(), command.name);
        let words = values.iter().map(|(_, value)| *value);
        let words: Vec<&str> = std::iter::once(first.as_str()).chain(words).collect();
        self.replace_match(&format!("{} ", words.join(" ")));
        self.model_selected(command, values, tab);
    }

    fn model_selected(&mut self, item: &'a ExpectedSuggestion, values: &[(&str, &str)], tab: bool) {
        let values: Vec<String> = (values.iter())
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        self.shown.action = format!("select:{}:{}", item.key, values.join(","));
        match item.after {
            ExpectedAfter::Continue => {
                let level = self.shown.level.expect("a trigger's level");
                self.shown.matched = Matched::Continued {
                    start: self.shown.caret,
                };
                self.shown.argument = None;
                self.shown.hint.clear();
                self.model_listing(Some(level.items.iter().collect()), "item-press");
            }
            after => {
                self.close("item-press");
                if after == ExpectedAfter::Submit && !tab {
                    self.shown.submitted = self.shown.text.clone();
                }
            }
        }
    }

    fn replace_match(&mut self, inserted: &str) {
        let start = self.shown.matched.start();
        let s = &mut self.shown;
        s.text = format!("{}{inserted}{}", &s.text[..start], &s.text[s.caret..]);
        s.caret = start + inserted.len();
    }

    fn expected_status(&self) -> String {
        let s = &self.shown;
        if s.busy {
            return "Loading".to_owned();
        }
        if !s.open {
            return match &s.argument {
                Some(name) => format!("{name}. {}", s.hint).trim().to_owned(),
                None => String::new(),
            };
        }
        let next = match s.argument {
            Some(_) => ", Tab for the next",
            None => "",
        };
        match s.listed.len() {
            0 => "No matches".to_owned(),
            1 => format!("1 suggestion. Up and Down to choose, Enter to insert{next}"),
            n => format!("{n} suggestions. Up and Down to choose, Enter to insert{next}"),
        }
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Step {
        let p = self.p;
        let s = self.shown.clone();
        let field = self.run.keyed(step, tree, &p.field_key)?;
        let role = if p.single_line { COMBOBOX } else { TEXT_AREA };
        let read = field["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's role"), role, read)?;
        let name = field["name"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's name"), p.name.as_str(), name)?;
        let value = field["value"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's text"), s.text.as_str(), value)?;
        let read = states(field);
        let expansion = (read.contains(&"expanded"), read.contains(&"collapsed"));
        let what = format!("{step}: the field's expanded and collapsed states");
        self.run.check(&what, (s.open, !s.open), expansion)?;
        let popup = field["hasPopup"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's hasPopup"), "listbox", popup)?;
        let completes = field["autoComplete"].as_str();
        let what = format!("{step}: the field's autoComplete");
        self.run.check(&what, Some("list"), completes)?;
        let controls = match s.open {
            true => vec![p.list_key.clone()],
            false => Vec::new(),
        };
        let what = format!("{step}: what the field controls");
        self.run.check(&what, controls, named(field, "controls"))?;
        let descendant = field["activeDescendant"].as_str().map(str::to_owned);
        self.check_list(step, tree, &s)?;
        let heard = heard_option(tree, &p.list_key, &s);
        let what = format!("{step}: the field's active descendant");
        self.run.check(&what, heard, descendant)?;

        let (count, range) = self.field_range();
        self.run
            .check(&format!("{step}: one field element"), 1, count)?;
        let focused = s.focus.as_ref().is_some_and(|(key, _)| *key == p.field_key);
        let caret = focused.then_some([s.caret, s.caret]);
        self.run
            .check(&format!("{step}: the field's caret"), caret, range)?;
        let hint = match focused {
            true => s.hint.as_str(),
            false => "",
        };
        let drawn = self.drawn(&p.hint_key).unwrap_or_default();
        self.run.check(
            &format!("{step}: the hint at the caret"),
            hint,
            drawn.as_str(),
        )?;
        let read = all(tree, |n| n["key"] == p.hint_key.as_str()).len();
        self.run
            .check(&format!("{step}: readers skip the hint"), 0, read)?;

        let status = self.run.keyed(step, tree, &p.status_key)?;
        let role = status["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the status's role"), STATUS, role)?;
        let polite = states(status).contains(&POLITE);
        self.run
            .check(&format!("{step}: the status is polite"), true, polite)?;
        let said = status["name"].as_str().unwrap_or_default();
        let said = said.trim_end_matches('\u{A0}');
        self.run.check(
            &format!("{step}: what the status says"),
            s.said.as_str(),
            said,
        )?;

        let opened = self.readout(step, tree, &p.opened_key)?;
        let what = format!("{step}: the open change the app heard");
        match &s.open_change {
            OpenChange::Exactly(expected) => {
                self.run.check(&what, expected.as_str(), opened.as_str())?
            }
            OpenChange::AnyClose => self.run.check(&what, false, opened.starts_with("true:"))?,
        }
        let action = self.readout(step, tree, &p.action_key)?;
        let what = format!("{step}: the selection the app heard");
        self.run.check(&what, s.action.as_str(), action.as_str())?;
        if let Some(submit) = &p.submitting {
            let submitted = self.readout(step, tree, &submit.submitted_key)?;
            let what = format!("{step}: what the app submitted");
            self.run
                .check(&what, s.submitted.as_str(), submitted.as_str())?;
        }
        match &s.focus {
            Some((key, ring)) => self.run.focused(step, key, *ring),
            None => self.run.nothing_focused(step),
        }
    }

    fn check_list(&mut self, step: &str, tree: &Value, s: &Shown<'a>) -> Step {
        let p = self.p;
        let lists = all(tree, |n| n["key"] == p.list_key.as_str());
        let what = format!("{step}: the list is open");
        self.run.check(&what, usize::from(s.open), lists.len())?;
        let busy = self.list_busy();
        let what = format!("{step}: the list reads busy");
        self.run.check(&what, s.open && s.busy, busy)?;
        let Some(list) = lists.first() else {
            return Ok(());
        };
        let role = list["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the list's role"), LISTBOX, role)?;
        let name = list["name"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the list's name"), p.name.as_str(), name)?;
        let rows = read_under(list);
        let options: Vec<_> = rows.iter().filter(|row| row.role == OPTION).collect();
        let names: Vec<&str> = options.iter().map(|row| row.name).collect();
        let expected: Vec<&str> = s.listed.iter().map(|item| item.name.as_str()).collect();
        self.run
            .check(&format!("{step}: the listed items"), expected, names)?;
        for (at, (row, item)) in options.iter().zip(&s.listed).enumerate() {
            let what = format!("{step}: {}", item.name);
            let read = states(row.node);
            let highlighted = s.highlighted == Some(at);
            let selected = read.contains(&"selected");
            let named = format!("{what} reads selected while highlighted");
            self.run.check(&named, highlighted, selected)?;
            let disabled = read.contains(&"disabled");
            let named = format!("{what} reads disabled");
            self.run.check(&named, !item.enabled, disabled)?;
            let named = format!("{what} sits in its group");
            self.run
                .check(&named, item.group.as_deref(), row.in_group)?;
        }
        let mut groups: Vec<&str> = (rows.iter())
            .filter(|row| row.role == GROUP && !row.name.is_empty())
            .map(|row| row.name)
            .collect();
        groups.dedup();
        let mut expected: Vec<&str> = s
            .listed
            .iter()
            .filter_map(|item| item.group.as_deref())
            .collect();
        expected.dedup();
        self.run
            .check(&format!("{step}: the groups shown"), expected, groups)?;
        let read = what_else_reads(list);
        let what = format!("{step}: only items, groups and the empty message read in the list");
        self.run.check(&what, Vec::<String>::new(), read)?;
        let empty = (rows.iter())
            .filter(|row| row.role == STATUS)
            .map(|row| (row.name, states(row.node).contains(&POLITE)))
            .collect::<Vec<_>>();
        let expected = match &p.empty_message {
            Some(words) if s.listed.is_empty() && !s.busy => vec![(words.as_str(), true)],
            _ => Vec::new(),
        };
        let what = format!("{step}: the polite empty message shows while nothing is listed");
        self.run.check(&what, expected, empty)
    }

    fn list_busy(&self) -> bool {
        let key = self.p.list_key.as_str();
        let tree = self.run.rt.accessibility_tree();
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        nodes.any(|node| node.author_id() == Some(key) && node.is_busy())
    }

    fn readout(&mut self, step: &str, tree: &Value, key: &str) -> Step<String> {
        let node = self.run.keyed(step, tree, key)?;
        Ok(node["name"].as_str().unwrap_or_default().to_owned())
    }

    fn field_range(&self) -> (usize, Option<[usize; 2]>) {
        let key = self.p.field_key.as_str();
        let elements = self.run.rt.elements().into_iter();
        let fields: Vec<_> = elements
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .collect();
        (
            fields.len(),
            fields.first().and_then(|field| field.edit_range),
        )
    }

    fn field_element(&mut self, step: &str) -> Step<(String, Option<[usize; 2]>)> {
        let tree = self.run.rt.accessibility_json();
        let field = self.run.keyed(step, &tree, &self.p.field_key)?;
        let text = field["value"].as_str().unwrap_or_default().to_owned();
        Ok((text, self.field_range().1))
    }

    fn drawn(&self, key: &str) -> Option<String> {
        let elements = self.run.rt.elements();
        let root = (elements.iter()).find(|e| !e.exiting && e.key.as_deref() == Some(key))?;
        let inside = format!("{}/", root.path);
        let texts = (elements.iter())
            .filter(|e| !e.exiting && (e.path == root.path || e.path.starts_with(&inside)))
            .filter_map(|e| e.text.as_deref());
        Some(texts.collect())
    }

    fn option_key(&mut self, name: &str) -> Step<String> {
        let tree = self.run.rt.accessibility_json();
        let list = self.run.keyed("find the option", &tree, &self.p.list_key)?;
        let found = all(list, |n| n["role"] == OPTION && n["name"] == name);
        let key = found.first().and_then(|n| n["key"].as_str());
        Ok(key.unwrap_or_default().to_owned())
    }

    fn highlighted(&self) -> Option<&'a ExpectedSuggestion> {
        let s = &self.shown;
        s.highlighted.and_then(|at| s.listed.get(at).copied())
    }

    fn trigger_listing(&self, names: Option<&[String]>) -> Option<Vec<&'a ExpectedSuggestion>> {
        let p = self.p;
        names.map(|names| names.iter().map(|name| trigger_item(p, name)).collect())
    }

    fn argument_listing(
        &self,
        argument: &'a ExpectedArgument,
        names: &[String],
    ) -> Vec<&'a ExpectedSuggestion> {
        let items = argument.suggestions.as_deref().unwrap_or_default();
        let find = |name: &String| {
            (items.iter().find(|item| item.name == *name))
                .unwrap_or_else(|| panic!("{} suggests no {name}", argument.name))
        };
        names.iter().map(find).collect()
    }
}

fn heard_option(tree: &Value, list_key: &str, s: &Shown<'_>) -> Option<String> {
    let at = s.highlighted.filter(|_| s.arrow_moved_highlight)?;
    let lists = all(tree, |n| n["key"] == list_key);
    let rows = read_under(lists.first()?);
    let mut options = rows.iter().filter(|row| row.role == OPTION);
    options.nth(at)?.node["key"].as_str().map(str::to_owned)
}

fn what_else_reads(list: &Value) -> Vec<String> {
    fn walk(node: &Value, out: &mut Vec<String>) {
        for child in node["children"].as_array().into_iter().flatten() {
            match child["role"].as_str().unwrap_or_default() {
                OPTION | STATUS => {}
                GROUP => walk(child, out),
                role => out.push(format!("{role} {}", child["name"])),
            }
        }
    }
    let mut out = Vec::new();
    walk(list, &mut out);
    out
}
