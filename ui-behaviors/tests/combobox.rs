mod common;

use common::{FRUIT, PAGE, PLAIN, Row, SHIFT, press, rows};
use ui_behaviors::combobox::{
    Action, Combobox, Config, EditKind, EditorWrite, Field, Filter, Input, InvalidValue,
    ObservedEdit, Outcome, Value, ValueChange,
};
use ui_behaviors::popup::{self, Change, CloseReason, Opener, OpeningKey, Popup};
use ui_behaviors::{Announcement, Effect, KeyName, ListTarget, Mods, RowKind};

type Key = &'static str;

const ALT: Mods = Mods { alt: true, ..PLAIN };

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};
const CUSTOM: Config = Config {
    allow_custom_value: true,
    ..STRICT
};
const AUTO: Config = Config {
    auto_highlight: true,
    ..STRICT
};
const INLINE: Config = Config {
    inline: true,
    ..STRICT
};
const INLINE_CUSTOM: Config = Config {
    inline: true,
    ..CUSTOM
};

const fn at_end(text: &str) -> Field {
    Field {
        active: true,
        caret: Some(text.len()),
        composing: false,
    }
}

const fn away(text: &str) -> Field {
    Field {
        active: false,
        ..at_end(text)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    TypedTo(&'static str),
    DeletedTo(&'static str),
    Edit(&'static str, EditKind, Field),
    Key(KeyName<'static>, Mods),
    Repeat(KeyName<'static>),
    Composing(KeyName<'static>),
    Act(Action<Key>),
    Hover(Key),
    Poll,
    PollAway,
    ClosedBy(CloseReason),
    Rows(&'static str),
    Set(Value<Key>),
}

use Step::{
    Act, ClosedBy, Composing, DeletedTo, Edit, Hover, Poll, PollAway, Repeat, Rows, Set, TypedTo,
};

const DOWN: Step = Step::Key(KeyName::Down, PLAIN);
const UP: Step = Step::Key(KeyName::Up, PLAIN);
const ENTER: Step = Step::Key(KeyName::Enter, PLAIN);
const ESCAPE: Step = Step::Key(KeyName::Escape, PLAIN);
const TAB: Step = Step::Key(KeyName::Tab, PLAIN);
const ALT_DOWN: Step = Step::Key(KeyName::Down, ALT);
const ALT_UP: Step = Step::Key(KeyName::Up, ALT);
const PAGE_DOWN: Step = Step::Key(KeyName::PageDown, PLAIN);
const PAGE_UP: Step = Step::Key(KeyName::PageUp, PLAIN);
const RIGHT: Step = Step::Key(KeyName::Right, PLAIN);
const END: Step = Step::Key(KeyName::End, PLAIN);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    typed: String,
    completion: String,
}

impl Shown {
    fn text(typed: &str) -> Self {
        Shown {
            typed: typed.to_owned(),
            completion: String::new(),
        }
    }
}

impl PartialEq<&str> for Shown {
    fn eq(&self, typed: &&str) -> bool {
        *self == Shown::text(typed)
    }
}

impl PartialEq<(&str, &str)> for Shown {
    fn eq(&self, (typed, completion): &(&str, &str)) -> bool {
        self.typed == *typed && self.completion == *completion
    }
}

struct Bench {
    rows: Vec<Row>,
    combobox: Combobox<Key>,
    popup: Popup,
    field: Shown,
    user_changes: usize,
    said: Vec<Announcement>,
    revealed: Vec<Key>,
    focus_asked: usize,
}

impl Bench {
    fn new(config: Config, spec: &'static str, value: Value<Key>) -> Self {
        let rows = rows(spec);
        let combobox = Combobox::new(&rows, value, config).expect("a value the rows hold");
        Bench {
            field: Shown::text(combobox.query()),
            rows,
            combobox,
            popup: Popup::new(Combobox::<Key>::policy()),
            user_changes: 0,
            said: Vec::new(),
            revealed: Vec::new(),
            focus_asked: 0,
        }
    }

    fn after(config: Config, value: Value<Key>, steps: &[Step]) -> Self {
        let mut bench = Bench::new(config, FRUIT, value);
        bench.all(steps);
        bench
    }

    fn all(&mut self, steps: &[Step]) {
        for step in steps {
            let _ = self.run(step.clone());
        }
    }

    fn apply(&mut self, input: Input<'_, Key>) -> Outcome<Key> {
        let out = self.combobox.apply(&self.rows, &mut self.popup, input);
        self.observe(&out);
        out
    }

    fn observe(&mut self, out: &Outcome<Key>) {
        match &out.editor {
            Some(EditorWrite::Committed(text)) => self.field = Shown::text(text),
            Some(EditorWrite::Draft { typed, suffix }) => {
                self.field = Shown {
                    typed: typed.clone(),
                    completion: suffix.clone(),
                }
            }
            None => {}
        }
        if out.value == ValueChange::User {
            self.user_changes += 1;
        }
        for effect in &out.effects {
            match effect {
                Effect::Announce(words) => self.said.push(*words),
                Effect::Reveal {
                    target: ListTarget::Item(key),
                } => self.revealed.push(key),
                Effect::Focus { .. } => self.focus_asked += 1,
                other => panic!("an effect the combobox never asks for: {other:?}"),
            }
        }
    }

    fn field_now(&self, active: bool) -> Field {
        let Shown { typed, completion } = &self.field;
        Field {
            active,
            caret: completion.is_empty().then_some(typed.len()),
            composing: false,
        }
    }

    fn edit(&mut self, text: &'static str, kind: EditKind, field: Field) -> Outcome<Key> {
        self.field = Shown::text(text);
        let session = self.popup.session();
        let _ = self.apply(Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind,
        }));
        self.apply(Input::Synchronize(field))
    }

    fn run(&mut self, step: Step) -> Outcome<Key> {
        match step {
            TypedTo(text) => self.edit(text, EditKind::Insertion, at_end(text)),
            DeletedTo(text) => self.edit(text, EditKind::Deletion, at_end(text)),
            Edit(text, kind, field) => self.edit(text, kind, field),
            Step::Key(name, mods) => self.apply(Input::Key {
                press: press(name, mods, 0.0),
                composing: false,
                page: PAGE,
            }),
            Repeat(name) => {
                let mut press = press(name, PLAIN, 0.0);
                press.repeat = true;
                self.apply(Input::Key {
                    press,
                    composing: false,
                    page: PAGE,
                })
            }
            Composing(name) => self.apply(Input::Key {
                press: press(name, PLAIN, 0.0),
                composing: true,
                page: PAGE,
            }),
            Act(action) => self.apply(Input::Action(action)),
            Hover(key) => self.apply(Input::Hover(key)),
            Poll => self.apply(Input::Synchronize(self.field_now(true))),
            PollAway => self.apply(Input::Synchronize(self.field_now(false))),
            ClosedBy(reason) => {
                let closed = self.popup.apply(popup::Input::Close(reason));
                assert!(closed.is_some(), "the policy lets {reason:?} close it");
                self.apply(Input::Synchronize(self.field_now(false)))
            }
            Rows(spec) => {
                self.rows = rows(spec);
                self.apply(Input::Synchronize(self.field_now(true)))
            }
            Set(value) => {
                let out = self
                    .combobox
                    .set_value(&self.rows, &self.popup, value)
                    .expect("a value the rows hold");
                self.observe(&out);
                out
            }
        }
    }

    fn listed(&self) -> Vec<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len())
            .map(|i| self.rows[view.source_index(i)].label)
            .collect()
    }

    fn marked(&self) -> Vec<String> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len())
            .map(|i| {
                let label = self.rows[view.source_index(i)].label;
                let mut out = String::new();
                let mut at = 0;
                for range in view.matched(i) {
                    out += &label[at..range.start];
                    out += &format!("[{}]", &label[range.clone()]);
                    at = range.end;
                }
                out + &label[at..]
            })
            .collect()
    }

    fn highlighted(&self) -> Option<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        view.highlighted().map(|i| *view.key(i))
    }

    fn selected(&self) -> Option<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        view.selected().map(|i| *view.key(i))
    }

    fn value(&self) -> Value<Key> {
        self.combobox.value().to_value()
    }

    fn open(&self) -> bool {
        self.popup.is_open()
    }
}

fn custom(text: &str) -> Value<Key> {
    Value::Custom(text.to_owned())
}

#[test]
fn a_value_is_checked_where_the_app_hands_it_over() {
    struct Case {
        name: &'static str,
        config: Config,
        value: Value<Key>,
        held: Result<(Value<Key>, &'static str), InvalidValue<Key>>,
    }
    let cases = [
        Case {
            name: "no value",
            config: STRICT,
            value: Value::Empty,
            held: Ok((Value::Empty, "")),
        },
        Case {
            name: "an option",
            config: STRICT,
            value: Value::Option("Banana"),
            held: Ok((Value::Option("Banana"), "Banana")),
        },
        Case {
            name: "a disabled option is a valid value",
            config: STRICT,
            value: Value::Option("Apricot"),
            held: Ok((Value::Option("Apricot"), "Apricot")),
        },
        Case {
            name: "a key no row holds",
            config: STRICT,
            value: Value::Option("Durian"),
            held: Err(InvalidValue::MissingOption("Durian")),
        },
        Case {
            name: "text where only the list gives values",
            config: STRICT,
            value: custom("Durian"),
            held: Err(InvalidValue::CustomNotAllowed),
        },
        Case {
            name: "text where text is allowed",
            config: CUSTOM,
            value: custom("Durian"),
            held: Ok((custom("Durian"), "Durian")),
        },
        Case {
            name: "empty text is no value",
            config: CUSTOM,
            value: custom(""),
            held: Ok((Value::Empty, "")),
        },
        Case {
            name: "empty text is no value where only the list gives values either",
            config: STRICT,
            value: custom(""),
            held: Ok((Value::Empty, "")),
        },
    ];
    for case in cases {
        let rows = rows(FRUIT);
        let made = Combobox::new(&rows, case.value.clone(), case.config)
            .map(|combobox| (combobox.value().to_value(), combobox.query().to_owned()));
        let held = case
            .held
            .clone()
            .map(|(value, text)| (value, text.to_owned()));
        assert_eq!(made, held, "new: {}", case.name);

        let mut untouched = Bench::new(case.config, FRUIT, Value::Option("Cherry"));
        let set =
            (untouched.combobox).set_value(&untouched.rows, &untouched.popup, case.value.clone());
        if let (Ok(out), Ok((_, text))) = (set, &case.held) {
            let shown = Some(EditorWrite::Committed((*text).to_owned()));
            assert_eq!(out.editor, shown, "untouched: {}", case.name);
        }

        let mut bench = Bench::new(case.config, FRUIT, Value::Option("Cherry"));
        bench.all(&[TypedTo("b")]);
        let set = bench
            .combobox
            .set_value(&bench.rows, &bench.popup, case.value);
        match (set, case.held) {
            (Ok(out), Ok((value, _))) => {
                assert_eq!(bench.value(), value, "set: {}", case.name);
                assert_eq!(out.value, ValueChange::Programmatic, "{}", case.name);
                assert_eq!(out.editor, None, "the typed text stays: {}", case.name);
                assert_eq!(
                    bench.combobox.filter_query(),
                    "b",
                    "and filters: {}",
                    case.name
                );
            }
            (Err(error), Err(expected)) => {
                assert_eq!(error, expected, "set: {}", case.name);
                assert_eq!(bench.value(), Value::Option("Cherry"), "nothing changed");
                assert_eq!(bench.combobox.query(), "b", "the draft stays");
            }
            (set, held) => panic!("{}: set {set:?}, expected {held:?}", case.name),
        }
    }
}

#[test]
fn setting_the_value_never_counts_as_the_users_change() {
    let mut bench = Bench::after(STRICT, Value::Empty, &[TypedTo("ban")]);
    let out = bench.run(Set(Value::Option("Cherry")));
    assert_eq!(out.value, ValueChange::Programmatic);
    assert_eq!(bench.field, "ban", "what the user typed stays, as vercel's");
    assert!(bench.open(), "an open list stays open");
    assert_eq!(bench.listed(), ["Banana"], "and the typed text filters it");
    bench.all(&[Poll, ESCAPE, Poll]);
    assert_eq!(bench.value(), Value::Option("Cherry"));
    assert_eq!(
        bench.field, "Cherry",
        "a close puts back the value the app set"
    );
    assert_eq!(bench.user_changes, 0);
    let out = bench.run(Set(Value::Option("Cherry")));
    assert_eq!(out.value, ValueChange::None, "the same value is no change");

    let mut bench = Bench::after(STRICT, Value::Empty, &[TypedTo("ban")]);
    let closed = bench
        .popup
        .apply(popup::Input::Close(CloseReason::FocusOut));
    assert!(closed.is_some(), "a close the combobox hasn't seen yet");
    let out = bench.run(Set(Value::Option("Apple")));
    assert_eq!(out.value, ValueChange::Programmatic);
    assert_eq!(
        bench.field, "Apple",
        "settles first: no one types in a closed list"
    );
    assert_eq!(bench.combobox.filter_query(), "");
    assert_eq!(bench.user_changes, 0);
}

#[test]
fn a_close_the_combobox_never_saw_is_the_users_change_which_settle_says_and_a_set_does_not() {
    for (set, shown) in [
        (custom("Durian"), "Durian"),
        (Value::Option("Apple"), "Apple"),
    ] {
        for settled_first in [true, false] {
            let case = format!("{set:?}, settled first: {settled_first}");
            let mut bench = Bench::after(CUSTOM, Value::Empty, &[TypedTo("Durian")]);
            let closed = bench
                .popup
                .apply(popup::Input::Close(CloseReason::FocusOut));
            assert!(closed.is_some(), "a close the combobox hasn't seen yet");
            if settled_first {
                let out = bench.combobox.settle(&bench.popup);
                bench.observe(&out);
                assert_eq!(out.value, ValueChange::User, "{case}");
                assert_eq!(bench.value(), custom("Durian"), "{case}: the text kept");
                let again = bench.combobox.settle(&bench.popup);
                assert_eq!(again.value, ValueChange::None, "{case}: settled once");
            }
            let _ = bench.run(Set(set.clone()));
            assert_eq!(bench.value(), set, "{case}");
            assert_eq!(bench.field, shown, "{case}");
            assert_eq!(
                bench.user_changes,
                usize::from(settled_first),
                "{case}: the close's commit only, and only from settle"
            );
        }
    }
}

#[test]
fn the_typed_text_filters_the_list() {
    fn starts_with_folding_accents(label: &str, query: &str) -> bool {
        let plain = |text: &str| text.to_lowercase().replace('é', "e");
        !query.is_empty() && plain(label).starts_with(&plain(query))
    }
    const PASTRY: &str = "Éclair, Eccles cake, Crème brûlée, !Macaron";
    struct Case {
        name: &'static str,
        filter: Filter,
        typed: &'static str,
        listed: &'static [Key],
    }
    let cases = [
        Case {
            name: "contains, ignoring case",
            filter: Filter::Contains,
            typed: "CA",
            listed: &["Eccles cake", "Macaron"],
        },
        Case {
            name: "a lowercase accent matches its capital",
            filter: Filter::Contains,
            typed: "éc",
            listed: &["Éclair"],
        },
        Case {
            name: "accents are not folded",
            filter: Filter::Contains,
            typed: "ec",
            listed: &["Eccles cake"],
        },
        Case {
            name: "the text is trimmed",
            filter: Filter::Contains,
            typed: " cake ",
            listed: &["Eccles cake"],
        },
        Case {
            name: "spaces inside the text count",
            filter: Filter::Contains,
            typed: "s c",
            listed: &["Eccles cake"],
        },
        Case {
            name: "nothing matches",
            filter: Filter::Contains,
            typed: "zz",
            listed: &[],
        },
        Case {
            name: "the app's matcher",
            filter: Filter::Custom(starts_with_folding_accents),
            typed: "ec",
            listed: &["Éclair", "Eccles cake"],
        },
        Case {
            name: "no filter: the app's rows as they are",
            filter: Filter::Off,
            typed: "zz",
            listed: &["Éclair", "Eccles cake", "Crème brûlée", "Macaron"],
        },
    ];
    for case in cases {
        let config = Config {
            filter: case.filter,
            ..STRICT
        };
        let mut bench = Bench::new(config, PASTRY, Value::Empty);
        bench.all(&[TypedTo(case.typed)]);
        assert_eq!(bench.listed(), case.listed, "{}", case.name);
        assert_eq!(bench.combobox.filter_query(), case.typed, "{}", case.name);
        bench.all(&[DeletedTo("")]);
        assert_eq!(
            bench.listed().len(),
            4,
            "{}: emptied text lists all",
            case.name
        );
    }
}

#[test]
fn a_list_reopened_after_a_choice_shows_every_option() {
    let mut bench = Bench::after(STRICT, Value::Empty, &[TypedTo("ban"), DOWN, ENTER]);
    assert_eq!(bench.value(), Value::Option("Banana"));
    assert_eq!(bench.field, "Banana");
    bench.all(&[ALT_DOWN]);
    assert_eq!(
        bench.combobox.filter_query(),
        "",
        "the label shown is not typed text"
    );
    assert_eq!(bench.listed().len(), 5);
    assert_eq!(bench.selected(), Some("Banana"));
    bench.all(&[TypedTo("Bananab")]);
    assert_eq!(bench.listed(), [] as [Key; 0], "typing filters again");
}

#[test]
fn what_opens_the_list() {
    struct Case {
        name: &'static str,
        steps: &'static [Step],
        opened: Option<Opener>,
        highlighted: Option<Key>,
    }
    const DISABLE: Step = Act(Action::SetDisabled(true));
    let cases = [
        Case {
            name: "typing",
            steps: &[TypedTo("b")],
            opened: Some(Opener::Input),
            highlighted: None,
        },
        Case {
            name: "Down, on the first enabled option",
            steps: &[DOWN],
            opened: Some(Opener::Keyboard(OpeningKey::Down)),
            highlighted: Some("Apple"),
        },
        Case {
            name: "Up, on the last",
            steps: &[UP],
            opened: Some(Opener::Keyboard(OpeningKey::Up)),
            highlighted: Some("Cherry"),
        },
        Case {
            name: "Alt+Down, on nothing",
            steps: &[ALT_DOWN],
            opened: Some(Opener::Keyboard(OpeningKey::AltDown)),
            highlighted: None,
        },
        Case {
            name: "a trigger button",
            steps: &[Act(Action::Toggle)],
            opened: Some(Opener::Press),
            highlighted: None,
        },
        Case {
            name: "the app",
            steps: &[Act(Action::Open)],
            opened: Some(Opener::Programmatic),
            highlighted: None,
        },
        Case {
            name: "focus alone opens nothing",
            steps: &[Poll, Poll],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "text that changed in a field without focus",
            steps: &[Edit("b", EditKind::Insertion, const { away("b") })],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "a page key on a closed list",
            steps: &[PAGE_DOWN, PAGE_UP],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "Alt+Up on a closed list",
            steps: &[ALT_UP],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "Enter on a closed list",
            steps: &[ENTER],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "an arrow while composing",
            steps: &[Composing(KeyName::Down)],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "a disabled combobox's arrow",
            steps: &[DISABLE, DOWN],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "a disabled combobox's trigger",
            steps: &[DISABLE, Act(Action::Toggle)],
            opened: None,
            highlighted: None,
        },
        Case {
            name: "a disabled combobox's text",
            steps: &[DISABLE, TypedTo("b")],
            opened: None,
            highlighted: None,
        },
    ];
    for case in cases {
        let mut bench = Bench::new(STRICT, FRUIT, Value::Empty);
        let mut last = None;
        for step in case.steps {
            last = Some(bench.run(step.clone()));
        }
        let last = last.expect("a step");
        let by = match bench.popup.phase() {
            popup::Phase::Open { by } => Some(by),
            popup::Phase::Closed => None,
        };
        assert_eq!(by, case.opened, "{}", case.name);
        assert_eq!(bench.highlighted(), case.highlighted, "{}", case.name);
        if case.opened.is_none() && !matches!(case.steps[0], Act(Action::SetDisabled(_))) {
            assert!(!last.handled, "{}: the key is the field's", case.name);
        }
    }
}

#[test]
fn a_trigger_and_the_app_ask_for_focus_in_the_field_as_they_open() {
    for action in [Action::Toggle, Action::Open] {
        let mut bench = Bench::new(STRICT, FRUIT, Value::Empty);
        let out = bench.run(Act(action));
        assert!(matches!(out.popup, Some(Change::Opened { .. })));
        assert_eq!(bench.focus_asked, 1);
    }
    let mut bench = Bench::after(STRICT, Value::Empty, &[Act(Action::Toggle)]);
    let out = bench.run(Act(Action::Toggle));
    assert!(matches!(
        out.popup,
        Some(Change::Closed {
            reason: CloseReason::TriggerPress,
            ..
        })
    ));
}

#[test]
fn the_highlight_is_none_until_the_user_or_auto_highlight_places_it() {
    struct Case {
        name: &'static str,
        config: Config,
        steps: &'static [Step],
        highlighted: Option<Key>,
    }
    let cases = [
        Case {
            name: "typing highlights nothing",
            config: STRICT,
            steps: &[TypedTo("b")],
            highlighted: None,
        },
        Case {
            name: "auto: the first enabled match",
            config: AUTO,
            steps: &[TypedTo("ap")],
            highlighted: Some("Apple"),
        },
        Case {
            name: "auto: it follows the list as the text changes",
            config: AUTO,
            steps: &[TypedTo("b"), TypedTo("bl")],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "auto: nothing when no enabled option matches",
            config: AUTO,
            steps: &[TypedTo("apr")],
            highlighted: None,
        },
        Case {
            name: "auto: nothing without text",
            config: AUTO,
            steps: &[TypedTo("b"), DeletedTo("")],
            highlighted: None,
        },
        Case {
            name: "auto: nothing on an open that typed nothing",
            config: AUTO,
            steps: &[ALT_DOWN],
            highlighted: None,
        },
        Case {
            name: "a highlight the user moved stays while its option is listed",
            config: STRICT,
            steps: &[TypedTo("b"), DOWN, DOWN, TypedTo("bl")],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "it stays over auto-highlight too",
            config: AUTO,
            steps: &[TypedTo("b"), DOWN, TypedTo("bl")],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "it drops to none once its option is filtered out",
            config: STRICT,
            steps: &[TypedTo("b"), DOWN, TypedTo("bl")],
            highlighted: None,
        },
        Case {
            name: "with auto, the first match takes over from a lost one",
            config: AUTO,
            steps: &[TypedTo("b"), UP, TypedTo("ba")],
            highlighted: Some("Banana"),
        },
        Case {
            name: "it drops when the app disables its option",
            config: STRICT,
            steps: &[DOWN, Rows("!Apple, Banana")],
            highlighted: None,
        },
        Case {
            name: "it drops when the app removes its option",
            config: STRICT,
            steps: &[DOWN, Rows("Banana, Cherry")],
            highlighted: None,
        },
        Case {
            name: "an option that comes back does not bring an old highlight with it",
            config: STRICT,
            steps: &[DOWN, Rows("Banana, Cherry"), Rows("Apple, Banana, Cherry")],
            highlighted: None,
        },
        Case {
            name: "the pointer over an option highlights it",
            config: STRICT,
            steps: &[TypedTo("b"), Hover("Blueberry")],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "and that highlight is the user's: it survives the next character",
            config: AUTO,
            steps: &[TypedTo("b"), Hover("Blueberry"), TypedTo("bl")],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "the pointer over a disabled option highlights nothing",
            config: STRICT,
            steps: &[TypedTo("ap"), Hover("Apricot")],
            highlighted: None,
        },
        Case {
            name: "Down wraps from the last option to the first",
            config: STRICT,
            steps: &[UP, DOWN],
            highlighted: Some("Apple"),
        },
        Case {
            name: "Up wraps from the first to the last",
            config: STRICT,
            steps: &[DOWN, UP],
            highlighted: Some("Cherry"),
        },
        Case {
            name: "arrows skip a disabled option",
            config: STRICT,
            steps: &[DOWN, DOWN],
            highlighted: Some("Banana"),
        },
        Case {
            name: "Down from nothing lands on the first",
            config: STRICT,
            steps: &[TypedTo("b"), DOWN],
            highlighted: Some("Banana"),
        },
        Case {
            name: "Up from nothing lands on the last",
            config: STRICT,
            steps: &[TypedTo("b"), UP],
            highlighted: Some("Blueberry"),
        },
        Case {
            name: "PageDown moves a page",
            config: STRICT,
            steps: &[DOWN, PAGE_DOWN],
            highlighted: Some("Banana"),
        },
        Case {
            name: "PageDown stops at the last option",
            config: STRICT,
            steps: &[DOWN, PAGE_DOWN, PAGE_DOWN, PAGE_DOWN, PAGE_DOWN],
            highlighted: Some("Cherry"),
        },
        Case {
            name: "PageUp stops at the first",
            config: STRICT,
            steps: &[UP, PAGE_UP, PAGE_UP, PAGE_UP, PAGE_UP],
            highlighted: Some("Apple"),
        },
        Case {
            name: "PageUp from nothing lands on the last",
            config: STRICT,
            steps: &[ALT_DOWN, PAGE_UP],
            highlighted: Some("Cherry"),
        },
        Case {
            name: "arrows while composing move nothing",
            config: STRICT,
            steps: &[DOWN, Composing(KeyName::Down), Composing(KeyName::Up)],
            highlighted: Some("Apple"),
        },
    ];
    for case in cases {
        let bench = Bench::after(case.config, Value::Empty, case.steps);
        assert_eq!(bench.highlighted(), case.highlighted, "{}", case.name);
        assert_eq!(
            bench.selected(),
            None,
            "{}: a highlight selects nothing",
            case.name
        );
    }
}

#[test]
fn caret_and_text_keys_stay_the_fields() {
    let caret_keys = [
        Step::Key(KeyName::Home, PLAIN),
        Step::Key(KeyName::End, PLAIN),
        Step::Key(KeyName::Left, PLAIN),
        Step::Key(KeyName::Right, PLAIN),
        Step::Key(KeyName::Space, PLAIN),
        Step::Key(KeyName::Text("b"), PLAIN),
        Step::Key(KeyName::Down, SHIFT),
        Step::Key(KeyName::Up, SHIFT),
        Step::Key(KeyName::End, SHIFT),
    ];
    for step in caret_keys {
        let mut bench = Bench::after(STRICT, Value::Empty, &[TypedTo("b"), DOWN]);
        let out = bench.run(step.clone());
        assert!(!out.handled, "{step:?}");
        assert_eq!(bench.highlighted(), Some("Banana"), "{step:?}");
        assert!(bench.open(), "{step:?}");
    }
}

#[test]
fn every_move_reveals_and_a_poll_that_changes_nothing_does_not() {
    struct Case {
        name: &'static str,
        config: Config,
        steps: &'static [Step],
        revealed: &'static [Key],
    }
    let cases = [
        Case {
            name: "each arrow",
            config: STRICT,
            steps: &[DOWN, DOWN, UP],
            revealed: &["Apple", "Banana", "Apple"],
        },
        Case {
            name: "a page key that can go no further still reveals",
            config: STRICT,
            steps: &[UP, PAGE_DOWN, PAGE_DOWN],
            revealed: &["Cherry", "Cherry", "Cherry"],
        },
        Case {
            name: "a filter that moves the automatic highlight reveals once",
            config: AUTO,
            steps: &[TypedTo("b"), Poll, Poll, TypedTo("bl"), Poll],
            revealed: &["Banana", "Blueberry"],
        },
        Case {
            name: "a filter that moves the highlighted option's place reveals once",
            config: STRICT,
            steps: &[TypedTo("b"), UP, TypedTo("bl"), Poll],
            revealed: &["Blueberry", "Blueberry"],
        },
        Case {
            name: "polls after a move reveal nothing more",
            config: STRICT,
            steps: &[DOWN, Poll, Poll, Poll],
            revealed: &["Apple"],
        },
        Case {
            name: "the pointer is already on the option it highlights",
            config: STRICT,
            steps: &[ALT_DOWN, Hover("Cherry"), Poll],
            revealed: &[],
        },
    ];
    for case in cases {
        let bench = Bench::after(case.config, Value::Empty, case.steps);
        assert_eq!(bench.revealed, case.revealed, "{}", case.name);
    }
}

#[test]
fn enter_commits_the_highlight_then_an_exact_label_then_custom_text() {
    struct Case {
        name: &'static str,
        config: Config,
        steps: &'static [Step],
        value: Value<Key>,
        field: &'static str,
        open: bool,
        user_changes: usize,
    }
    let cases = [
        Case {
            name: "the highlighted option",
            config: STRICT,
            steps: &[TypedTo("b"), DOWN, DOWN, ENTER],
            value: Value::Option("Blueberry"),
            field: "Blueberry",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "an exact label, trimmed and ignoring case",
            config: STRICT,
            steps: &[TypedTo(" cherry "), ENTER],
            value: Value::Option("Cherry"),
            field: "Cherry",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "an exact label wins over custom text",
            config: CUSTOM,
            steps: &[TypedTo("cherry"), ENTER],
            value: Value::Option("Cherry"),
            field: "Cherry",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "a disabled option's exact label commits nothing",
            config: STRICT,
            steps: &[TypedTo("apricot"), ENTER],
            value: Value::Empty,
            field: "apricot",
            open: true,
            user_changes: 0,
        },
        Case {
            name: "custom text, trimmed",
            config: CUSTOM,
            steps: &[TypedTo(" Durian "), ENTER],
            value: Value::Custom("Durian".to_owned()),
            field: "Durian",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "a disabled option's label is custom text like any other",
            config: CUSTOM,
            steps: &[TypedTo("apricot"), ENTER],
            value: Value::Custom("apricot".to_owned()),
            field: "apricot",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "nothing to commit: the list stays",
            config: STRICT,
            steps: &[TypedTo("zz"), ENTER],
            value: Value::Empty,
            field: "zz",
            open: true,
            user_changes: 0,
        },
        Case {
            name: "no text is no custom value",
            config: CUSTOM,
            steps: &[ALT_DOWN, ENTER],
            value: Value::Empty,
            field: "",
            open: true,
            user_changes: 0,
        },
        Case {
            name: "the committed option again is no change",
            config: STRICT,
            steps: &[DOWN, ENTER, DOWN, ENTER],
            value: Value::Option("Apple"),
            field: "Apple",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "a held Enter commits once",
            config: STRICT,
            steps: &[DOWN, ENTER, Repeat(KeyName::Enter)],
            value: Value::Option("Apple"),
            field: "Apple",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "Enter while composing is the input method's",
            config: CUSTOM,
            steps: &[TypedTo("b"), DOWN, Composing(KeyName::Enter)],
            value: Value::Empty,
            field: "b",
            open: true,
            user_changes: 0,
        },
        Case {
            name: "a press on an option",
            config: STRICT,
            steps: &[TypedTo("b"), Act(Action::Choose("Blueberry"))],
            value: Value::Option("Blueberry"),
            field: "Blueberry",
            open: false,
            user_changes: 1,
        },
        Case {
            name: "a press on a disabled option",
            config: STRICT,
            steps: &[TypedTo("ap"), Act(Action::Choose("Apricot"))],
            value: Value::Empty,
            field: "ap",
            open: true,
            user_changes: 0,
        },
        Case {
            name: "a press on an option the filter no longer lists",
            config: STRICT,
            steps: &[TypedTo("b"), TypedTo("bl"), Act(Action::Choose("Banana"))],
            value: Value::Empty,
            field: "bl",
            open: true,
            user_changes: 0,
        },
    ];
    for case in cases {
        let mut bench = Bench::new(case.config, FRUIT, Value::Empty);
        let mut last = None;
        for step in case.steps {
            last = Some(bench.run(step.clone()));
        }
        assert_eq!(bench.value(), case.value, "{}", case.name);
        assert_eq!(bench.field, case.field, "{}", case.name);
        assert_eq!(bench.open(), case.open, "{}", case.name);
        assert_eq!(bench.user_changes, case.user_changes, "{}", case.name);
        if matches!(case.steps.last(), Some(Step::Key(KeyName::Enter, _))) {
            assert!(last.expect("a step").handled, "{}: consumed", case.name);
        }
    }
}

#[test]
fn enter_takes_the_highlight_over_an_option_the_text_names() {
    let mut bench = Bench::new(CUSTOM, "Pear, Pearl", Value::Empty);
    bench.all(&[TypedTo("pear"), DOWN, DOWN]);
    assert_eq!(bench.listed(), ["Pear", "Pearl"]);
    assert_eq!(bench.highlighted(), Some("Pearl"));
    bench.all(&[ENTER]);
    assert_eq!(bench.value(), Value::Option("Pearl"));
    assert_eq!(bench.field, "Pearl");
}

#[test]
fn every_close_that_is_no_commit_puts_the_text_back_or_keeps_it_as_the_value() {
    const WAYS_OUT: [(&str, Step); 9] = [
        ("Escape", ESCAPE),
        ("Alt+Up", ALT_UP),
        ("Tab", TAB),
        ("the trigger", Act(Action::Toggle)),
        ("focus leaving", ClosedBy(CloseReason::FocusOut)),
        ("window blur", ClosedBy(CloseReason::WindowBlur)),
        ("Escape heard by the page", ClosedBy(CloseReason::Escape)),
        ("its parent closing", ClosedBy(CloseReason::ParentClose)),
        ("a modal taking over", ClosedBy(CloseReason::Takeover)),
    ];
    struct Case {
        name: &'static str,
        config: Config,
        typed: &'static str,
        value: Value<Key>,
        field: &'static str,
        user_changes: usize,
    }
    let cases = [
        Case {
            name: "listed only: the label comes back",
            config: STRICT,
            typed: "Bananax",
            value: Value::Option("Banana"),
            field: "Banana",
            user_changes: 0,
        },
        Case {
            name: "custom allowed: the text is the value",
            config: CUSTOM,
            typed: " Durian ",
            value: Value::Custom("Durian".to_owned()),
            field: "Durian",
            user_changes: 1,
        },
        Case {
            name: "custom allowed: the label typed back is no change",
            config: CUSTOM,
            typed: "Banana",
            value: Value::Option("Banana"),
            field: "Banana",
            user_changes: 0,
        },
        Case {
            name: "custom allowed: spaces alone are no value",
            config: CUSTOM,
            typed: "  ",
            value: Value::Option("Banana"),
            field: "Banana",
            user_changes: 0,
        },
    ];
    for case in cases {
        for (way, step) in WAYS_OUT {
            let name = format!("{}, closed by {way}", case.name);
            let mut bench = Bench::new(case.config, FRUIT, Value::Option("Banana"));
            bench.all(&[TypedTo(case.typed)]);
            assert!(bench.open(), "{name}");
            let out = bench.run(step.clone());
            assert!(!bench.open(), "{name}");
            assert_eq!(bench.value(), case.value, "{name}");
            assert_eq!(bench.field, case.field, "{name}");
            assert_eq!(bench.user_changes, case.user_changes, "{name}");
            assert_eq!(
                bench.combobox.filter_query(),
                "",
                "{name}: the draft is spent"
            );
            if matches!(step, TAB) {
                assert!(!out.handled, "{name}: Tab goes on to move focus");
            }

            let settled = bench.field.clone();
            bench.field = Shown::text("left alone");
            bench.all(&[Poll, PollAway, Poll]);
            assert_eq!(
                bench.field, "left alone",
                "{name}: settling again writes nothing"
            );
            assert_eq!(
                bench.user_changes, case.user_changes,
                "{name}: and tells no one"
            );
            assert!(!bench.open(), "{name}: and opens nothing");
            assert_eq!(bench.value(), case.value, "{name}");
            let _ = settled;
        }
    }
}

#[test]
fn emptied_text_clears_the_value_on_every_close_but_escape() {
    struct Case {
        name: &'static str,
        close: Step,
        value: Value<Key>,
        field: &'static str,
        user_changes: usize,
    }
    let cleared = |name, close| Case {
        name,
        close,
        value: Value::Empty,
        field: "",
        user_changes: 1,
    };
    let kept = |name, close| Case {
        name,
        close,
        value: Value::Option("Banana"),
        field: "Banana",
        user_changes: 0,
    };
    let cases = [
        cleared("Tab", TAB),
        cleared("the trigger", Act(Action::Toggle)),
        cleared("focus leaving", ClosedBy(CloseReason::FocusOut)),
        cleared("window blur", ClosedBy(CloseReason::WindowBlur)),
        cleared("its parent closing", ClosedBy(CloseReason::ParentClose)),
        kept("Escape", ESCAPE),
        kept("Alt+Up", ALT_UP),
    ];
    for config in [STRICT, CUSTOM] {
        for case in &cases {
            let mut bench = Bench::new(config, FRUIT, Value::Option("Banana"));
            bench.all(&[DeletedTo(""), case.close.clone()]);
            assert_eq!(bench.value(), case.value, "{}", case.name);
            assert_eq!(bench.field, case.field, "{}", case.name);
            assert_eq!(bench.user_changes, case.user_changes, "{}", case.name);
            assert!(!bench.open(), "{}", case.name);
        }
    }
}

#[test]
fn an_edit_belongs_to_the_session_it_was_made_in() {
    let field_gone = |bench: &mut Bench, text: &'static str, session| {
        bench.field = Shown::text(text);
        let _ = bench.apply(Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind: EditKind::Insertion,
        }));
        bench.apply(Input::Synchronize(away(text)))
    };

    let mut bench = Bench::after(CUSTOM, Value::Empty, &[TypedTo("Dur")]);
    let open = bench.popup.session();
    let _ = bench
        .popup
        .apply(popup::Input::Close(CloseReason::FocusOut));
    let _ = field_gone(&mut bench, "Durian", open);
    assert_eq!(
        bench.value(),
        custom("Durian"),
        "text an input method committed as focus left is part of what settles"
    );
    assert_eq!(bench.user_changes, 1);
    assert!(!bench.open());

    let mut bench = Bench::after(STRICT, Value::Option("Apple"), &[TypedTo("Applex")]);
    let open = bench.popup.session();
    let _ = bench
        .popup
        .apply(popup::Input::Close(CloseReason::FocusOut));
    let _ = field_gone(&mut bench, "Applexy", open);
    assert_eq!(
        bench.field, "Apple",
        "listed only: it is put back with the rest"
    );
    assert_eq!(bench.user_changes, 0);

    let mut bench = Bench::new(STRICT, FRUIT, Value::Option("Apple"));
    let stale = bench.popup.session();
    bench.all(&[ALT_DOWN, ESCAPE]);
    bench.field = Shown::text("Applex");
    let _ = bench.apply(Input::Edited(ObservedEdit {
        session: stale,
        text: "Applex".to_owned(),
        kind: EditKind::Insertion,
    }));
    let _ = bench.apply(Input::Synchronize(at_end("Applex")));
    assert!(
        !bench.open(),
        "an edit from a session that ended opens nothing"
    );
    assert_eq!(bench.field, "Apple", "and is put back");

    let mut bench = Bench::new(CUSTOM, FRUIT, Value::Empty);
    let closed = bench.popup.session();
    let out = field_gone(&mut bench, "Durian", closed);
    assert!(
        !bench.open(),
        "text that changed in a field without focus opens nothing"
    );
    assert_eq!(out.popup, None, "not even for a moment");
    assert_eq!(
        bench.value(),
        custom("Durian"),
        "it settles as a close would"
    );
    assert!(bench.said.is_empty(), "and nothing is announced");
}

#[test]
fn an_open_list_closes_once_its_field_is_no_longer_active() {
    for (config, value, field) in [
        (STRICT, Value::Option("Apple"), "Apple"),
        (CUSTOM, custom("Applex"), "Applex"),
    ] {
        let mut bench = Bench::after(config, Value::Option("Apple"), &[TypedTo("Applex")]);
        let out = bench.run(PollAway);
        assert!(matches!(
            out.popup,
            Some(Change::Closed {
                reason: CloseReason::FocusOut,
                ..
            })
        ));
        assert_eq!(bench.value(), value);
        assert_eq!(bench.field, field);
    }
}

#[test]
fn an_open_that_asks_for_focus_gives_the_host_one_poll_to_move_it() {
    for action in [Action::Open, Action::Toggle] {
        let mut bench = Bench::new(STRICT, FRUIT, Value::Empty);
        bench.all(&[Act(action.clone()), PollAway]);
        assert!(bench.open(), "{action:?}: focus lands after the first poll");
        bench.all(&[PollAway]);
        assert!(!bench.open(), "{action:?}: focus that never came closes it");

        let mut bench = Bench::new(STRICT, FRUIT, Value::Empty);
        bench.all(&[Act(action.clone()), Poll, PollAway]);
        assert!(
            !bench.open(),
            "{action:?}: focus that came and left closes it at once"
        );
    }
    let bench = Bench::after(STRICT, Value::Empty, &[DOWN, PollAway]);
    assert!(
        !bench.open(),
        "a key's open asked for no focus and waits for none"
    );
}

#[test]
fn a_commit_is_never_undone_by_the_settling_that_follows_its_close() {
    let mut bench = Bench::after(CUSTOM, Value::Empty, &[TypedTo("b"), DOWN, ENTER]);
    assert_eq!(bench.value(), Value::Option("Banana"));
    bench.field = Shown::text("left alone");
    bench.all(&[Poll, PollAway, ESCAPE, Poll]);
    assert_eq!(bench.value(), Value::Option("Banana"));
    assert_eq!(bench.field, "left alone");
    assert_eq!(bench.user_changes, 1);
}

#[test]
fn a_change_is_an_insertion_or_a_deletion_by_the_field_as_it_was_before_it() {
    struct Case {
        name: &'static str,
        before: &'static str,
        selected: std::ops::Range<usize>,
        after: &'static str,
        kind: EditKind,
    }
    use EditKind::{Deletion, Insertion};
    let cases = [
        Case {
            name: "a character typed at the end",
            before: "a",
            selected: 1..1,
            after: "ap",
            kind: Insertion,
        },
        Case {
            name: "a character deleted at the end",
            before: "ap",
            selected: 2..2,
            after: "a",
            kind: Deletion,
        },
        Case {
            name: "select-all, then a character: shorter, and still an insertion",
            before: "Apple",
            selected: 0..5,
            after: "b",
            kind: Insertion,
        },
        Case {
            name: "a character typed over a selected completion",
            before: "apple",
            selected: 2..5,
            after: "app",
            kind: Insertion,
        },
        Case {
            name: "Backspace over a selected completion",
            before: "apple",
            selected: 2..5,
            after: "ap",
            kind: Deletion,
        },
        Case {
            name: "Backspace at the end after the completion lost its selection",
            before: "apple",
            selected: 5..5,
            after: "appl",
            kind: Deletion,
        },
        Case {
            name: "a cut of everything",
            before: "apple",
            selected: 0..5,
            after: "",
            kind: Deletion,
        },
        Case {
            name: "a cut from the middle",
            before: "apple",
            selected: 1..3,
            after: "ale",
            kind: Deletion,
        },
        Case {
            name: "an undo that takes typed text away",
            before: "apple",
            selected: 5..5,
            after: "app",
            kind: Deletion,
        },
        Case {
            name: "an undo that brings text back",
            before: "app",
            selected: 3..3,
            after: "apple",
            kind: Insertion,
        },
        Case {
            name: "an assistive technology sets a shorter value",
            before: "Apple",
            selected: 5..5,
            after: "App",
            kind: Deletion,
        },
        Case {
            name: "an assistive technology sets another value",
            before: "Apple",
            selected: 5..5,
            after: "Cherry",
            kind: Insertion,
        },
        Case {
            name: "a paste in the middle",
            before: "ae",
            selected: 1..1,
            after: "apple",
            kind: Insertion,
        },
        Case {
            name: "a multibyte character typed",
            before: "é",
            selected: 2..2,
            after: "éc",
            kind: Insertion,
        },
        Case {
            name: "a multibyte character deleted",
            before: "éé",
            selected: 4..4,
            after: "é",
            kind: Deletion,
        },
        Case {
            name: "a selection that is no part of the change",
            before: "apple",
            selected: 2..5,
            after: "a",
            kind: Deletion,
        },
        Case {
            name: "a selection that splits a character is ignored",
            before: "éa",
            selected: 1..2,
            after: "éab",
            kind: Insertion,
        },
    ];
    for case in cases {
        let kind = EditKind::classify(case.before, case.selected, case.after);
        assert_eq!(kind, case.kind, "{}", case.name);
    }
}

#[test]
fn an_insertion_at_the_end_completes_the_first_option_that_starts_with_it() {
    const ROWS: &str = "!Apricot, Apple, Banana, İzmir, Ünye, Straße, Café au lait, a";
    const COMPOSING: Field = Field {
        composing: true,
        ..at_end("ap")
    };
    struct Case {
        name: &'static str,
        config: Config,
        edit: (&'static str, EditKind, Field),
        field: (&'static str, &'static str),
    }
    use EditKind::{Deletion, Insertion};
    let cases = [
        Case {
            name: "the first enabled option, in the case the user typed",
            config: INLINE,
            edit: ("ap", Insertion, at_end("ap")),
            field: ("ap", "ple"),
        },
        Case {
            name: "capitals stay as typed too",
            config: INLINE,
            edit: ("BAN", Insertion, at_end("BAN")),
            field: ("BAN", "ana"),
        },
        Case {
            name: "a match in the middle of a label is nothing to append",
            config: INLINE,
            edit: ("an", Insertion, at_end("an")),
            field: ("an", ""),
        },
        Case {
            name: "a deletion completes nothing",
            config: INLINE,
            edit: ("ap", Deletion, at_end("ap")),
            field: ("ap", ""),
        },
        Case {
            name: "an insertion away from the end completes nothing",
            config: INLINE,
            edit: (
                "ap",
                Insertion,
                Field {
                    caret: Some(1),
                    ..at_end("ap")
                },
            ),
            field: ("ap", ""),
        },
        Case {
            name: "nor one made while composing",
            config: INLINE,
            edit: ("ap", Insertion, COMPOSING),
            field: ("ap", ""),
        },
        Case {
            name: "nor one without the option",
            config: STRICT,
            edit: ("ap", Insertion, at_end("ap")),
            field: ("ap", ""),
        },
        Case {
            name: "a whole label has nothing left to add",
            config: INLINE,
            edit: ("banana", Insertion, at_end("banana")),
            field: ("banana", ""),
        },
        Case {
            name: "a multibyte prefix is cut at the label's own characters",
            config: INLINE,
            edit: ("ü", Insertion, at_end("ü")),
            field: ("ü", "nye"),
        },
        Case {
            name: "a capital whose lowercase is two characters matches whole",
            config: INLINE,
            edit: ("İ", Insertion, at_end("İ")),
            field: ("İ", "zmir"),
        },
        Case {
            name: "and never by half: a plain i is no prefix of it",
            config: INLINE,
            edit: ("i", Insertion, at_end("i")),
            field: ("i", ""),
        },
        Case {
            name: "a prefix ending past a multibyte character",
            config: INLINE,
            edit: ("straß", Insertion, at_end("straß")),
            field: ("straß", "e"),
        },
        Case {
            name: "a caret at the end of multibyte text completes it",
            config: INLINE,
            edit: ("café", Insertion, at_end("café")),
            field: ("café", " au lait"),
        },
        Case {
            name: "a caret counted in characters sits short of the end",
            config: INLINE,
            edit: (
                "café",
                Insertion,
                Field {
                    caret: Some("café".chars().count()),
                    ..at_end("café")
                },
            ),
            field: ("café", ""),
        },
        Case {
            name: "selected text completes nothing",
            config: INLINE,
            edit: (
                "café",
                Insertion,
                Field {
                    caret: None,
                    ..at_end("café")
                },
            ),
            field: ("café", ""),
        },
        Case {
            name: "a caret past the end completes nothing",
            config: INLINE,
            edit: (
                "café",
                Insertion,
                Field {
                    caret: Some("café".len() + 1),
                    ..at_end("café")
                },
            ),
            field: ("café", ""),
        },
        Case {
            name: "no text is no prefix",
            config: INLINE,
            edit: ("", Insertion, at_end("")),
            field: ("", ""),
        },
        Case {
            name: "leading space typed is no prefix",
            config: INLINE,
            edit: (" ap", Insertion, at_end(" ap")),
            field: (" ap", ""),
        },
    ];
    for case in cases {
        let mut bench = Bench::new(case.config, ROWS, Value::Empty);
        let (text, kind, field) = case.edit;
        let _ = bench.run(Edit(text, kind, field));
        assert_eq!(bench.field, case.field, "{}", case.name);
        assert_eq!(
            bench.combobox.query(),
            text,
            "{}: the typed text",
            case.name
        );
        assert_eq!(
            bench.highlighted(),
            None,
            "{}: completing highlights nothing",
            case.name
        );
    }
}

#[test]
fn only_the_last_of_several_changes_decides_whether_the_text_is_completed() {
    struct Case {
        name: &'static str,
        last: EditKind,
        field: (&'static str, &'static str),
    }
    let cases = [
        Case {
            name: "type, type",
            last: EditKind::Insertion,
            field: ("ap", "ple"),
        },
        Case {
            name: "type, delete",
            last: EditKind::Deletion,
            field: ("ap", ""),
        },
    ];
    for case in cases {
        let mut bench = Bench::new(INLINE, FRUIT, Value::Empty);
        let session = bench.popup.session();
        for (text, kind) in [("apx", EditKind::Insertion), ("ap", case.last)] {
            bench.field = Shown::text(text);
            let _ = bench.apply(Input::Edited(ObservedEdit {
                session,
                text: text.to_owned(),
                kind,
            }));
        }
        let _ = bench.apply(Input::Synchronize(at_end("ap")));
        assert_eq!(bench.field, case.field, "{}", case.name);
        assert!(bench.open(), "{}", case.name);
        assert_eq!(bench.said.len(), 1, "{}: one announcement", case.name);
    }
}

#[test]
fn a_completion_never_filters_and_is_part_of_the_text_a_commit_reads() {
    struct Case {
        name: &'static str,
        config: Config,
        steps: &'static [Step],
        field: (&'static str, &'static str),
        query: &'static str,
        value: Value<Key>,
        open: bool,
    }
    let cases = [
        Case {
            name: "it is not typed text, and does not filter",
            config: INLINE,
            steps: &[TypedTo("b")],
            field: ("b", "anana"),
            query: "b",
            value: Value::Empty,
            open: true,
        },
        Case {
            name: "deleting it completes nothing again",
            config: INLINE,
            steps: &[TypedTo("b"), DeletedTo("b")],
            field: ("b", ""),
            query: "b",
            value: Value::Empty,
            open: true,
        },
        Case {
            name: "typing over it completes again",
            config: INLINE,
            steps: &[TypedTo("b"), TypedTo("bl")],
            field: ("bl", "ueberry"),
            query: "bl",
            value: Value::Empty,
            open: true,
        },
        Case {
            name: "Right accepts it",
            config: INLINE,
            steps: &[TypedTo("b"), RIGHT],
            field: ("banana", ""),
            query: "banana",
            value: Value::Empty,
            open: true,
        },
        Case {
            name: "End accepts it",
            config: INLINE,
            steps: &[TypedTo("b"), END],
            field: ("banana", ""),
            query: "banana",
            value: Value::Empty,
            open: true,
        },
        Case {
            name: "Escape drops it and closes in one press",
            config: INLINE,
            steps: &[TypedTo("b"), ESCAPE],
            field: ("", ""),
            query: "",
            value: Value::Empty,
            open: false,
        },
        Case {
            name: "with custom text allowed, Escape keeps only what was typed",
            config: INLINE_CUSTOM,
            steps: &[TypedTo("b"), ESCAPE],
            field: ("b", ""),
            query: "b",
            value: Value::Custom("b".to_owned()),
            open: false,
        },
        Case {
            name: "a close elsewhere keeps the text as it was shown, completion included",
            config: INLINE_CUSTOM,
            steps: &[TypedTo("b"), ClosedBy(CloseReason::FocusOut)],
            field: ("banana", ""),
            query: "banana",
            value: Value::Custom("banana".to_owned()),
            open: false,
        },
        Case {
            name: "Tab keeps it as shown too",
            config: INLINE_CUSTOM,
            steps: &[TypedTo("b"), TAB],
            field: ("banana", ""),
            query: "banana",
            value: Value::Custom("banana".to_owned()),
            open: false,
        },
        Case {
            name: "listed only, a close elsewhere puts the text back",
            config: INLINE,
            steps: &[TypedTo("b"), ClosedBy(CloseReason::FocusOut)],
            field: ("", ""),
            query: "",
            value: Value::Empty,
            open: false,
        },
        Case {
            name: "Enter commits the option the field spells",
            config: INLINE,
            steps: &[TypedTo("b"), ENTER],
            field: ("Banana", ""),
            query: "Banana",
            value: Value::Option("Banana"),
            open: false,
        },
        Case {
            name: "Enter commits that option before any custom text",
            config: INLINE_CUSTOM,
            steps: &[TypedTo("b"), ENTER],
            field: ("Banana", ""),
            query: "Banana",
            value: Value::Option("Banana"),
            open: false,
        },
        Case {
            name: "an accepted completion is typed text when the list closes",
            config: INLINE_CUSTOM,
            steps: &[TypedTo("b"), END, ESCAPE],
            field: ("banana", ""),
            query: "banana",
            value: Value::Custom("banana".to_owned()),
            open: false,
        },
        Case {
            name: "Enter commits what was typed, by label",
            config: INLINE,
            steps: &[TypedTo("b"), END, ENTER],
            field: ("Banana", ""),
            query: "Banana",
            value: Value::Option("Banana"),
            open: false,
        },
        Case {
            name: "Clear drops it",
            config: INLINE,
            steps: &[TypedTo("b"), Act(Action::Clear)],
            field: ("", ""),
            query: "",
            value: Value::Empty,
            open: true,
        },
    ];
    for case in cases {
        let mut bench = Bench::after(case.config, Value::Empty, case.steps);
        assert_eq!(bench.field, case.field, "{}", case.name);
        assert_eq!(bench.combobox.query(), case.query, "{}", case.name);
        assert_eq!(bench.value(), case.value, "{}", case.name);
        assert_eq!(bench.open(), case.open, "{}", case.name);
        let out = bench.run(RIGHT);
        let completion_shown = !case.field.1.is_empty();
        assert_eq!(
            out.handled, completion_shown,
            "{}: Right with no completion",
            case.name
        );
    }
}

#[test]
fn enter_with_nothing_typed_and_nothing_highlighted_commits_nothing() {
    let cases = [
        ("an option", STRICT, Value::Option("Apple")),
        ("a disabled option", CUSTOM, Value::Option("Apricot")),
        ("custom text", CUSTOM, custom("Durian")),
    ];
    for (name, config, value) in cases {
        let mut bench = Bench::after(config, value.clone(), &[ALT_DOWN]);
        let out = bench.run(ENTER);
        assert!(out.handled, "{name}: the Enter is the open list's");
        assert_eq!(out.value, ValueChange::None, "{name}");
        assert_eq!(bench.value(), value, "{name}: the value stays");
        assert_eq!(bench.user_changes, 0, "{name}");
        assert!(bench.open(), "{name}: the list stays as it is");
    }
}

#[test]
fn right_with_no_completion_and_shift_end_are_the_carets() {
    let mut bench = Bench::after(INLINE, Value::Empty, &[TypedTo("zz")]);
    assert!(!bench.run(RIGHT).handled);
    assert!(!bench.run(END).handled);
    let mut bench = Bench::after(INLINE, Value::Empty, &[TypedTo("b")]);
    assert!(!bench.run(Step::Key(KeyName::End, SHIFT)).handled);
    assert_eq!(
        bench.combobox.query(),
        "b",
        "extending the selection accepts nothing"
    );
}

#[test]
fn a_clear_empties_text_and_value_without_opening_or_closing() {
    let mut bench = Bench::new(STRICT, FRUIT, Value::Option("Banana"));
    let out = bench.run(Act(Action::Clear));
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(out.popup, None);
    assert_eq!(bench.value(), Value::Empty);
    assert_eq!(bench.field, "");
    assert!(!bench.open());
    let out = bench.run(Act(Action::Clear));
    assert_eq!(
        out.value,
        ValueChange::None,
        "clearing nothing tells no one"
    );

    let mut bench = Bench::after(STRICT, Value::Option("Banana"), &[TypedTo("Bananab"), DOWN]);
    let out = bench.run(Act(Action::Clear));
    assert_eq!(out.popup, None);
    assert!(bench.open(), "an open list stays open");
    assert_eq!(bench.listed().len(), 5, "and lists every option");
    assert_eq!(bench.value(), Value::Empty);
    assert_eq!(bench.field, "");
    bench.all(&[ESCAPE, Poll]);
    assert_eq!(
        bench.value(),
        Value::Empty,
        "the cleared text never comes back"
    );
    assert_eq!(bench.user_changes, 1);
}

#[test]
fn a_count_is_announced_when_it_changes_and_never_otherwise() {
    use Announcement::NoResults;
    fn results(count: usize) -> Announcement {
        Announcement::ResultCount(std::num::NonZeroUsize::new(count).unwrap())
    }
    struct Case {
        name: &'static str,
        config: Config,
        steps: &'static [Step],
        said: Vec<Announcement>,
    }
    const UNFILTERED: Config = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let cases = [
        Case {
            name: "the first filter change says its count",
            config: STRICT,
            steps: &[TypedTo("b")],
            said: vec![results(2)],
        },
        Case {
            name: "the same count again is silent",
            config: STRICT,
            steps: &[
                TypedTo("b"),
                TypedTo("bl"),
                DeletedTo("b"),
                TypedTo("bl"),
                TypedTo("blu"),
            ],
            said: vec![results(2), results(1), results(2), results(1)],
        },
        Case {
            name: "an unchanged count across different text is silent",
            config: STRICT,
            steps: &[TypedTo("ban"), TypedTo("bana"), TypedTo("banan")],
            said: vec![results(1)],
        },
        Case {
            name: "nothing listed has words of its own",
            config: STRICT,
            steps: &[TypedTo("b"), TypedTo("bz"), TypedTo("bzz")],
            said: vec![results(2), NoResults],
        },
        Case {
            name: "polls say nothing",
            config: STRICT,
            steps: &[TypedTo("b"), Poll, Poll, Poll],
            said: vec![results(2)],
        },
        Case {
            name: "an open that typed nothing says nothing",
            config: STRICT,
            steps: &[DOWN, DOWN, Poll, ALT_UP, ALT_DOWN, Poll],
            said: vec![],
        },
        Case {
            name: "a move says nothing",
            config: STRICT,
            steps: &[TypedTo("b"), DOWN, Hover("Blueberry"), Poll],
            said: vec![results(2)],
        },
        Case {
            name: "text that changed without opening the list says nothing",
            config: STRICT,
            steps: &[Edit("b", EditKind::Insertion, const { away("b") }), Poll],
            said: vec![],
        },
        Case {
            name: "each open starts over: the same count is said again",
            config: STRICT,
            steps: &[TypedTo("b"), ESCAPE, TypedTo("b")],
            said: vec![results(2), results(2)],
        },
        Case {
            name: "the app's rows changing count is said without a keystroke",
            config: UNFILTERED,
            steps: &[
                TypedTo("b"),
                Rows("Banana, Blueberry"),
                Poll,
                Rows("Banana"),
                Poll,
            ],
            said: vec![results(5), results(2), results(1)],
        },
        Case {
            name: "the app's rows changing to the same count is silent",
            config: UNFILTERED,
            steps: &[TypedTo("b"), Rows("Kiwi, Lime, Mango, Nectarine, Orange")],
            said: vec![results(5)],
        },
        Case {
            name: "rows that arrive before anything was typed are silent: an empty field says no count",
            config: UNFILTERED,
            steps: &[ALT_DOWN, Rows("Banana")],
            said: vec![],
        },
        Case {
            name: "text emptied by a key says no count",
            config: STRICT,
            steps: &[TypedTo("b"), DeletedTo("")],
            said: vec![results(2)],
        },
        Case {
            name: "text of only spaces says no count, as vercel trims it",
            config: STRICT,
            steps: &[TypedTo(" "), TypedTo("  "), TypedTo("  b")],
            said: vec![results(2)],
        },
        Case {
            name: "a clear that leaves the count as the open showed it is silent",
            config: STRICT,
            steps: &[ALT_DOWN, Act(Action::Clear)],
            said: vec![],
        },
        Case {
            name: "a value the app sets that leaves that count is silent",
            config: STRICT,
            steps: &[ALT_DOWN, Set(Value::Option("Cherry"))],
            said: vec![],
        },
        Case {
            name: "typing that leaves the count as the open showed it is silent",
            config: UNFILTERED,
            steps: &[ALT_DOWN, TypedTo("b")],
            said: vec![],
        },
        Case {
            name: "typing that changes the count an open showed is said",
            config: STRICT,
            steps: &[ALT_DOWN, TypedTo("b")],
            said: vec![results(2)],
        },
        Case {
            name: "a clear says no count for the emptied field",
            config: STRICT,
            steps: &[TypedTo("b"), Act(Action::Clear)],
            said: vec![results(2)],
        },
        Case {
            name: "a value the app sets leaves the typed text's count",
            config: STRICT,
            steps: &[TypedTo("b"), Set(Value::Option("Cherry"))],
            said: vec![results(2)],
        },
    ];
    for case in cases {
        let bench = Bench::after(case.config, Value::Empty, case.steps);
        assert_eq!(bench.said, case.said, "{}", case.name);
    }
}

#[test]
fn an_app_that_filters_its_own_rows_is_heard_after_it_has() {
    const UNFILTERED: Config = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let mut bench = Bench::new(UNFILTERED, FRUIT, Value::Empty);
    let typed = |bench: &mut Bench, text: &'static str, filtered: &'static str| {
        let session = bench.popup.session();
        let out = bench.apply(Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind: EditKind::Insertion,
        }));
        assert!(out.effects.is_empty(), "recording the text reads no rows");
        assert_eq!(bench.combobox.filter_query(), text);
        bench.rows = rows(filtered);
        bench.apply(Input::Synchronize(at_end(text)))
    };
    let _ = typed(&mut bench, "b", "Banana, Blueberry");
    let _ = typed(&mut bench, "bl", "Blueberry");
    let _ = typed(&mut bench, "blx", "Blueberry");
    let two = Announcement::ResultCount(std::num::NonZeroUsize::new(2).unwrap());
    let one = Announcement::ResultCount(std::num::NonZeroUsize::MIN);
    assert_eq!(
        bench.said,
        [two, one],
        "the counts are the app's, each said once"
    );
    assert_eq!(bench.listed(), ["Blueberry"]);
}

#[test]
fn the_listed_options_follow_the_apps_rows_as_they_are_now() {
    let mut bench = Bench::after(STRICT, Value::Option("Apricot"), &[ALT_DOWN]);
    assert_eq!(
        bench.selected(),
        Some("Apricot"),
        "a disabled option still reads selected"
    );
    assert_eq!(bench.highlighted(), None, "selecting is not highlighting");

    bench.all(&[Rows("Cherry, Banana, Apricot, Avocado")]);
    let view = bench.combobox.presentation(&bench.rows, &bench.popup);
    let keys: Vec<Key> = (0..view.len()).map(|i| *view.key(i)).collect();
    assert_eq!(keys, ["Cherry", "Banana", "Apricot", "Avocado"]);
    for (index, key) in keys.iter().enumerate() {
        assert_eq!(view.index_of(key), Some(index));
        assert_eq!(view.source_index(index), index);
    }
    assert_eq!(view.index_of(&"Apple"), None);
    assert_eq!(view.selected(), Some(2));

    bench.all(&[TypedTo("a")]);
    let view = bench.combobox.presentation(&bench.rows, &bench.popup);
    let sources: Vec<usize> = (0..view.len()).map(|i| view.source_index(i)).collect();
    assert_eq!(sources, [1, 2, 3], "filtered places name the app's rows");
    assert_eq!(view.selected(), Some(1));

    bench.all(&[Rows("Cherry, Banana"), ESCAPE]);
    assert_eq!(
        bench.field, "Apricot",
        "a chosen option's label outlives its row"
    );
    assert_eq!(bench.value(), Value::Option("Apricot"));

    let closed = bench.combobox.presentation(&bench.rows, &bench.popup);
    assert!(!closed.is_open());
    assert!(closed.is_empty(), "a closed list lists nothing");
}

#[test]
fn nothing_enabled_is_never_highlighted_or_chosen() {
    for spec in ["", "!Apple, !Banana"] {
        let mut bench = Bench::new(CUSTOM, spec, Value::Empty);
        bench.all(&[DOWN, DOWN, UP, PAGE_DOWN, PAGE_UP]);
        assert!(bench.open(), "{spec:?}");
        assert_eq!(bench.highlighted(), None, "{spec:?}");
        assert!(bench.revealed.is_empty(), "{spec:?}");
        let out = bench.run(ENTER);
        assert!(out.handled, "{spec:?}");
        assert_eq!(bench.value(), Value::Empty, "{spec:?}");
        bench.all(&[TypedTo("Apple"), ENTER]);
        assert_eq!(
            bench.value(),
            custom("Apple"),
            "{spec:?}: text, never the disabled option"
        );
    }
}

#[test]
fn disabling_closes_the_list_and_takes_every_input_away() {
    let mut bench = Bench::after(CUSTOM, Value::Option("Apple"), &[TypedTo("Applex")]);
    let out = bench.run(Act(Action::SetDisabled(true)));
    assert!(matches!(
        out.popup,
        Some(Change::Closed {
            reason: CloseReason::Disabled,
            ..
        })
    ));
    assert!(bench.combobox.disabled());
    assert_eq!(
        bench.value(),
        custom("Applex"),
        "what was typed settles as on any close"
    );
    for step in [
        DOWN,
        UP,
        ALT_DOWN,
        ENTER,
        ESCAPE,
        Act(Action::Clear),
        Act(Action::Open),
    ] {
        let out = bench.run(step.clone());
        assert!(!out.handled, "{step:?}");
        assert!(!bench.open(), "{step:?}");
    }
    assert_eq!(bench.value(), custom("Applex"));
    bench.all(&[Act(Action::SetDisabled(false)), DOWN]);
    assert!(bench.open());
}

#[test]
fn escape_and_tab_on_a_closed_list_are_not_the_comboboxes() {
    let mut bench = Bench::new(STRICT, FRUIT, Value::Option("Apple"));
    for step in [ESCAPE, TAB, ENTER] {
        let out = bench.run(step.clone());
        assert!(!out.handled, "{step:?}");
        assert_eq!(out.editor, None, "{step:?}");
    }
    let mut bench = Bench::after(STRICT, Value::Empty, &[TypedTo("b")]);
    for step in [ESCAPE, TypedTo("b"), ALT_UP, TypedTo("b")] {
        let out = bench.run(step.clone());
        if matches!(step, Step::Key(..)) {
            assert!(out.handled, "{step:?} on an open list is consumed");
        }
    }
    let out = bench.run(ALT_DOWN);
    assert!(
        out.handled,
        "Alt+Down on an open list is consumed and does nothing"
    );
    assert!(bench.open());
}

#[test]
fn the_highlight_passes_over_group_headers_and_separators() {
    let spec = "#Fruit, Apple, ~Line, Banana, #Nuts";
    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[DOWN]);
    assert_eq!(bench.highlighted(), Some("Apple"));
    bench.all(&[DOWN]);
    assert_eq!(bench.highlighted(), Some("Banana"));
    bench.all(&[DOWN]);
    assert_eq!(
        bench.highlighted(),
        Some("Apple"),
        "wraps past a trailing header"
    );
    bench.all(&[Hover("Line"), Hover("Fruit")]);
    assert_eq!(bench.highlighted(), Some("Apple"), "a hover never takes it");

    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[ALT_DOWN, PAGE_UP]);
    assert_eq!(bench.highlighted(), Some("Banana"));
}

#[test]
fn a_group_header_or_a_separator_cannot_be_chosen() {
    let mut bench = Bench::new(STRICT, "#Fruit, Apple, ~Line", Value::Empty);
    bench.all(&[
        ALT_DOWN,
        Act(Action::Choose("Fruit")),
        Act(Action::Choose("Line")),
    ]);
    assert_eq!(bench.value(), Value::Empty);
    assert!(bench.open());

    let mut bench = Bench::new(STRICT, "#Berries, Blueberry", Value::Empty);
    bench.all(&[TypedTo("Berries"), ENTER]);
    assert_eq!(
        bench.value(),
        Value::Empty,
        "Enter on text that spells a header chooses nothing"
    );
}

#[test]
fn typing_highlights_and_completes_choices_only() {
    let mut bench = Bench::new(AUTO, "#Apple pies, Apple, Apricot", Value::Empty);
    bench.all(&[TypedTo("ap")]);
    assert_eq!(bench.highlighted(), Some("Apple"));

    let mut bench = Bench::new(INLINE, "#Berries, Blueberry, Bergamot", Value::Empty);
    bench.all(&[TypedTo("ber")]);
    assert_eq!(bench.field, ("ber", "gamot"));
}

#[test]
fn a_chosen_option_that_becomes_a_group_header_or_a_separator_never_reads_as_selected() {
    for kind in [RowKind::GroupHeader, RowKind::Separator] {
        let mut bench = Bench::new(STRICT, "Apple, Banana", Value::Empty);
        bench.all(&[ALT_DOWN, DOWN, ENTER]);
        assert_eq!(bench.value(), Value::Option("Apple"));

        bench.rows[0].kind = kind;
        bench.all(&[ALT_DOWN]);
        assert!(bench.open());
        assert_eq!(bench.selected(), None, "{kind:?}");
    }
}

const FUZZY: Config = Config {
    filter: Filter::Fuzzy,
    ..STRICT
};

#[test]
fn fuzzy_filtering_lists_the_best_match_first() {
    let mut bench = Bench::new(FUZZY, "JavaScript, Lava, Java", Value::Empty);
    bench.all(&[TypedTo("java")]);
    assert_eq!(
        bench.listed(),
        ["Java", "JavaScript"],
        "vercel: the same text, then a prefix, and Lava has no j"
    );

    let mut bench = Bench::new(STRICT, "JavaScript, Lava, Java", Value::Empty);
    bench.all(&[TypedTo("java")]);
    assert_eq!(
        bench.listed(),
        ["JavaScript", "Java"],
        "vercel: contains keeps the app's order"
    );
}

const COMMANDS: &str = "#Suggestions, Calendar, Search Emoji, !Calculator, ~Separator, \
    #Settings menu, Profile, Change theme…, Settings";

#[test]
fn fuzzy_filtering_ranks_the_groups_by_their_best_option_and_drops_the_separators() {
    let mut bench = Bench::new(FUZZY, COMMANDS, Value::Empty);
    bench.all(&[TypedTo("se")]);
    assert_eq!(
        bench.listed(),
        ["Settings menu", "Settings", "Suggestions", "Search Emoji"],
        "vercel's rankData: Settings (0.9225) beats Search Emoji (0.915), so its group moves \
         up, and a move drops every separator"
    );
}

#[test]
fn fuzzy_filtering_that_moves_no_group_keeps_the_separators() {
    let mut bench = Bench::new(FUZZY, COMMANDS, Value::Empty);
    bench.all(&[TypedTo("ca")]);
    assert_eq!(
        bench.listed(),
        [
            "Suggestions",
            "Calendar",
            "Calculator",
            "Separator",
            "Settings menu",
            "Change theme…"
        ],
        "Calendar (0.9225) and Calculator (0.918) beat Change theme… (letters in order, 0.2)"
    );
}

#[test]
fn fuzzy_filtering_ranks_the_options_within_their_group() {
    let mut bench = Bench::new(FUZZY, "#Tools, Grep, Git push, Gap", Value::Empty);
    bench.all(&[TypedTo("gp")]);
    assert_eq!(
        bench.listed(),
        ["Tools", "Git push", "Grep", "Gap"],
        "two word starts, then one each, in the app's order"
    );

    let mut bench = Bench::new(FUZZY, "Bar, ~Line, #Berries, Banana, Blue", Value::Empty);
    bench.all(&[TypedTo("b")]);
    assert_eq!(
        bench.listed(),
        ["Bar", "Line", "Berries", "Blue", "Banana"],
        "Bar (0.93) is no worse than the group's best, Blue (0.9225): nothing moves among \
         the entries, so the separator stays"
    );
}

#[test]
fn fuzzy_filtering_lists_options_in_no_group_before_the_groups_once_anything_moves() {
    let mut bench = Bench::new(FUZZY, "Bark, ~Line, #Berries, Banana, Bo", Value::Empty);
    bench.all(&[TypedTo("b")]);
    assert_eq!(
        bench.listed(),
        ["Bark", "Berries", "Bo", "Banana"],
        "Bo (0.945) beats Bark (0.9225). Vercel lists Bark after the group, where a \
         collection would read it as one of the group's options"
    );

    let mut bench = Bench::new(FUZZY, "#Berries, Bark, ~Line, Bo, Banana", Value::Empty);
    bench.all(&[TypedTo("b")]);
    assert_eq!(
        bench.listed(),
        ["Bo", "Banana", "Berries", "Bark"],
        "Bo (0.945) beats the group's Bark (0.9225). Vercel lists Bo, the group, then \
         Banana (0.915), which a collection would read as one of the group's options"
    );
}

#[test]
fn fuzzy_groups_that_score_the_same_keep_the_apps_order() {
    for (spec, listed) in [
        ("#One, Cab, #Two, Cad", ["One", "Cab", "Two", "Cad"]),
        ("#One, Cad, #Two, Cab", ["One", "Cad", "Two", "Cab"]),
    ] {
        let mut bench = Bench::new(FUZZY, spec, Value::Empty);
        bench.all(&[TypedTo("ca")]);
        assert_eq!(bench.listed(), listed, "{spec}");
    }
}

#[test]
fn fuzzy_matches_that_score_the_same_keep_the_apps_order() {
    for (spec, listed) in [
        ("Cab, Bar, Cad", ["Cab", "Cad"]),
        ("Cad, Bar, Cab", ["Cad", "Cab"]),
    ] {
        let mut bench = Bench::new(FUZZY, spec, Value::Empty);
        bench.all(&[TypedTo("ca")]);
        assert_eq!(bench.listed(), listed, "{spec}");
    }
}

#[test]
fn fuzzy_text_of_only_spaces_lists_every_row_in_the_apps_order() {
    let mut bench = Bench::new(FUZZY, "#Fruit, Fig, ~Fence, Banana", Value::Empty);
    bench.all(&[TypedTo("  ")]);
    assert_eq!(bench.listed(), ["Fruit", "Fig", "Fence", "Banana"]);
    bench.all(&[TypedTo("  f")]);
    assert_eq!(bench.listed(), ["Fruit", "Fig"]);
    bench.all(&[DeletedTo("")]);
    assert_eq!(bench.listed(), ["Fruit", "Fig", "Fence", "Banana"]);
}

#[test]
fn fuzzy_auto_highlight_and_the_arrows_follow_the_ranking() {
    let config = Config {
        auto_highlight: true,
        ..FUZZY
    };
    let mut bench = Bench::new(config, "Grep, Git push, Gap", Value::Empty);
    bench.all(&[TypedTo("gp")]);
    assert_eq!(
        bench.listed(),
        ["Git push", "Grep", "Gap"],
        "two word starts, then one each, in the app's order"
    );
    assert_eq!(bench.highlighted(), Some("Git push"));
    bench.all(&[DOWN]);
    assert_eq!(bench.highlighted(), Some("Grep"));
    bench.all(&[ENTER]);
    assert_eq!(bench.value(), Value::Option("Grep"));
    bench.all(&[ALT_DOWN]);
    assert_eq!(
        bench.listed(),
        ["Grep", "Git push", "Gap"],
        "a reopened list is in the app's order"
    );

    let mut bench = Bench::new(config, "Grep, !Git push", Value::Empty);
    bench.all(&[TypedTo("gp")]);
    assert_eq!(bench.listed(), ["Git push", "Grep"]);
    assert_eq!(
        bench.highlighted(),
        Some("Grep"),
        "the best match is disabled"
    );
}

#[test]
fn an_option_the_typed_text_spells_completes_nothing_and_enter_commits_it() {
    for (config, spec) in [(FUZZY, "Settings, Set"), (STRICT, "Set, Settings")] {
        let config = Config {
            inline: true,
            auto_highlight: true,
            ..config
        };
        let mut bench = Bench::new(config, spec, Value::Empty);
        bench.all(&[TypedTo("set")]);
        assert_eq!(bench.highlighted(), Some("Set"), "{spec}");
        assert_eq!(
            bench.field.completion, "",
            "{spec}: the text spells Set already"
        );
        bench.all(&[ENTER]);
        assert_eq!(bench.value(), Value::Option("Set"), "{spec}");
    }
}

const GROUPED: &str = "#Fruit, Apple, Banana, ~One, #Nuts, Almond, Cashew, ~Two, Cherry";

#[test]
fn a_filter_keeps_a_group_header_only_with_an_option_of_its_group() {
    let cases: [(&str, &[Key]); 5] = [
        ("an", &["Fruit", "Banana"]),
        (
            "a",
            &[
                "Fruit", "Apple", "Banana", "One", "Nuts", "Almond", "Cashew",
            ],
        ),
        (
            "e",
            &["Fruit", "Apple", "One", "Nuts", "Cashew", "Two", "Cherry"],
        ),
        ("ch", &["Cherry"]),
        ("nut", &[]),
    ];
    for (typed, listed) in cases {
        let mut bench = Bench::new(STRICT, GROUPED, Value::Empty);
        bench.all(&[TypedTo(typed)]);
        assert_eq!(bench.listed(), listed, "typed {typed:?}");
    }
}

#[test]
fn a_filter_lists_one_separator_between_two_listed_rows_and_none_at_an_end() {
    let spec = "~Lead, Apple, ~One, Banana, ~Two, Cherry, ~Trail";
    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[TypedTo("e")]);
    assert_eq!(bench.listed(), ["Apple", "Two", "Cherry"]);
    bench.all(&[TypedTo("a")]);
    assert_eq!(bench.listed(), ["Apple", "One", "Banana"]);
}

#[test]
fn a_custom_filter_reads_options_only() {
    const PREFIX: Config = Config {
        filter: Filter::Custom(|label, query| label.starts_with(query)),
        ..STRICT
    };
    let mut bench = Bench::new(PREFIX, "#Apple pies, Crumble, #Pears, Pear", Value::Empty);
    bench.all(&[TypedTo("Apple")]);
    assert_eq!(bench.listed(), Vec::<Key>::new());
    bench.all(&[TypedTo("P")]);
    assert_eq!(bench.listed(), ["Pears", "Pear"]);
}

#[test]
fn an_unfiltered_list_shows_every_row_as_the_app_wrote_it() {
    let spec = "~Lead, #Empty, #Fruit, Apple, ~One, ~Two";
    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[ALT_DOWN]);
    assert_eq!(
        bench.listed(),
        ["Lead", "Empty", "Fruit", "Apple", "One", "Two"]
    );
    let off = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let mut bench = Bench::new(off, spec, Value::Empty);
    bench.all(&[TypedTo("zzz")]);
    assert_eq!(
        bench.listed(),
        ["Lead", "Empty", "Fruit", "Apple", "One", "Two"]
    );
}

#[test]
fn the_count_said_is_the_options_listed() {
    let mut bench = Bench::new(STRICT, GROUPED, Value::Empty);
    bench.all(&[TypedTo("a")]);
    let four = Announcement::ResultCount(std::num::NonZeroUsize::new(4).unwrap());
    assert_eq!(bench.said, [four]);
    bench.all(&[TypedTo("nut")]);
    assert_eq!(bench.said, [four, Announcement::NoResults]);
}

#[test]
fn a_group_header_or_a_separator_is_no_value() {
    let rows = rows(GROUPED);
    let popup = Popup::new(Combobox::<Key>::policy());
    for key in ["Fruit", "One"] {
        let made = Combobox::new(&rows, Value::Option(key), STRICT);
        assert_eq!(made.err(), Some(InvalidValue::MissingOption(key)));
        let mut combobox = Combobox::new(&rows, Value::Option("Apple"), STRICT).unwrap();
        let set = combobox.set_value(&rows, &popup, Value::Option(key));
        assert_eq!(set.err(), Some(InvalidValue::MissingOption(key)));
        assert_eq!(combobox.value().to_value(), Value::Option("Apple"));
    }
}

#[test]
fn contains_marks_the_first_place_the_text_appears_in_every_listed_option() {
    let mut bench = Bench::new(STRICT, FRUIT, Value::Empty);
    bench.all(&[TypedTo("an")]);
    assert_eq!(
        bench.marked(),
        ["B[an]ana"],
        "the first place, not the second"
    );
    bench.all(&[TypedTo("AP")]);
    assert_eq!(
        bench.marked(),
        ["[Ap]ple", "[Ap]ricot"],
        "case ignored, and a disabled option is marked too"
    );
    bench.all(&[TypedTo("e")]);
    assert_eq!(bench.marked(), ["Appl[e]", "Blu[e]berry", "Ch[e]rry"]);
}

#[test]
fn a_mark_covers_whole_characters_of_the_label() {
    let spec = "Crème brûlée, \u{212A}elvin, İstanbul";
    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[TypedTo("BRÛL")]);
    assert_eq!(
        bench.marked(),
        ["Crème [brûl]ée"],
        "bytes 7..12: è and û take two bytes each"
    );
    bench.all(&[TypedTo("ke")]);
    assert_eq!(
        bench.marked(),
        ["[\u{212A}e]lvin"],
        "the Kelvin sign lowercases to a one-byte k and is marked as its three bytes"
    );
    bench.all(&[TypedTo("i")]);
    assert_eq!(
        bench.marked(),
        ["\u{212A}elv[i]n", "[İ]stanbul"],
        "İ lowercases to i and a combining dot, and the i marks all of İ"
    );

    let mut bench = Bench::new(FUZZY, "Crème brûlée, 🍐 Pear", Value::Empty);
    bench.all(&[TypedTo("cbl")]);
    assert_eq!(bench.marked(), ["[C]rème [b]rû[l]ée"]);
    bench.all(&[TypedTo("pr")]);
    assert_eq!(
        bench.marked(),
        ["🍐 [P]ea[r]"],
        "an emoji is one character of four bytes"
    );
}

#[test]
fn fuzzy_marks_a_whole_match_at_a_word_start_or_each_letter_in_order() {
    let mut bench = Bench::new(FUZZY, "Grep, Git push, Gap", Value::Empty);
    bench.all(&[TypedTo("gp")]);
    assert_eq!(
        bench.marked(),
        ["[G]it [p]ush", "[G]re[p]", "[G]a[p]"],
        "vercel's matchRanges(\"Git push\", \"gp\", \"fuzzy\")"
    );
    bench.all(&[TypedTo("pu")]);
    assert_eq!(bench.marked(), ["Git [pu]sh"]);
    bench.all(&[TypedTo("gits")]);
    assert_eq!(bench.marked(), ["[Git] pu[s]h"]);
}

#[test]
fn nothing_is_marked_on_a_header_a_separator_or_while_no_text_filters() {
    let spec = "#Berries, Blueberry, ~Line, Banana";
    let mut bench = Bench::new(STRICT, spec, Value::Empty);
    bench.all(&[TypedTo("b")]);
    assert_eq!(
        bench.marked(),
        ["Berries", "[B]lueberry", "Line", "[B]anana"]
    );
    bench.all(&[TypedTo("  ")]);
    assert_eq!(bench.marked(), ["Berries", "Blueberry", "Line", "Banana"]);
    bench.all(&[ESCAPE, ALT_DOWN]);
    assert_eq!(
        bench.marked(),
        ["Berries", "Blueberry", "Line", "Banana"],
        "a reopened list filters by nothing"
    );

    let mut bench = Bench::new(FUZZY, spec, Value::Empty);
    bench.all(&[TypedTo(" ")]);
    assert_eq!(bench.marked(), ["Berries", "Blueberry", "Line", "Banana"]);
}

#[test]
fn custom_and_off_mark_nothing_as_vercels_function_and_false_filters() {
    fn starts_with(label: &str, query: &str) -> bool {
        label.to_lowercase().starts_with(&query.to_lowercase())
    }
    for filter in [Filter::Custom(starts_with), Filter::Off] {
        let config = Config { filter, ..STRICT };
        let mut bench = Bench::new(config, "Banana, Blueberry", Value::Empty);
        bench.all(&[TypedTo("b")]);
        assert_eq!(bench.marked(), ["Banana", "Blueberry"], "{filter:?}");
    }
}
