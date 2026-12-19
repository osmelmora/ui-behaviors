use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Mods, Runtime, TextEdit, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    AppEdit, Composition, ExpectedAfter, ExpectedArgument, ExpectedArguments, ExpectedLoader,
    ExpectedSubmit, ExpectedSuggestion, ExpectedTokens, ExpectedTrigger, LateLoads, Pattern,
    PatternError, TriggerMenuPattern, TypedCase, check_pattern,
};
use rune_ui_behaviors::{Layer, TokenChange, TriggerMenu, TriggerMenuState, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::trigger_menu::{
    After, Argument, Boundary, Config, Entry, Insertion, Item, Items, OpenReason, Spaces, Trigger,
    TriggerMenu as Machine,
};

const WINDOW: Window<App> = window!(App => overlays);
const NAME: &str = "Message";
const EMPTY: &str = "No matches";
const ANSWER: f64 = 0.5;
const CHANNELS: [&str; 4] = ["design", "devops", "general", "random"];
const MAX_PEOPLE: usize = 4;
/// The trigger whose choices go in as tokens, its text in their labels.
const PAGES: &str = "[[";

struct App {
    overlays: Overlays,
    composer: TriggerMenuState<String>,
    single_line: bool,
    empty_part: bool,
    opened: String,
    action: String,
    submitted: String,
    refusing: bool,
    loads: LateLoads,
    flaw: Option<Flaw>,
}

/// A mistake of the app or its kit that the check must catch.
#[derive(Clone, Debug, PartialEq)]
enum Flaw {
    /// No mistake, so the check must let it pass: a highlighted row grows.
    HighlightedRowGrows,
    /// The app scrolls the highlighted row into view, whatever highlighted it.
    RevealsUnderThePointer,
    /// The app's own ⌘Enter or Ctrl+Enter sends before the field hears the key.
    SendsOverTheList,
    /// A trigger lists every item, past the most the app describes.
    ListsEveryItem,
    /// A page goes in as text.
    WritesText,
    /// A page's token and the space after it are an undo step each.
    TakesTwoUndos,
    /// A token that goes is not announced.
    SaysNoRemoval,
    /// The app says a token that goes in again, after the menu says it.
    SaysTwice,
    /// The app refuses a list while a token is in the text.
    RefusesBesideTokens,
    /// The app turns the tokens into text as the key goes down while the field holds the text.
    LosesTokens(Key, &'static str),
}

fn item(key: &str, label: &str) -> Item<String> {
    Item::new(key.to_owned(), label)
}

fn triggers(max_people: Option<usize>) -> Vec<Trigger<String>> {
    let team = vec![
        item("alice", "Alice Smith"),
        item("alan", "Alan Turing"),
        Item {
            disabled: true,
            ..item("dan", "Dan Brown")
        },
    ];
    let people = vec![
        Entry::Group {
            label: "Team".into(),
            items: team,
        },
        Entry::Separator,
        item("bob", "Bob Jones").into(),
        item("yamada", "山田太郎").into(),
    ];
    let models = ["opus", "sonnet"].map(|name| item(name, name).into());
    let model = Item {
        arguments: vec![
            Argument {
                required: true,
                items: Some(Items::Data(models.into())),
                allow_custom_value: false,
                ..Argument::new("model")
            },
            Argument::new("effort"),
        ],
        ..item("model", "model")
    };
    let send = Item {
        after: After::Submit,
        ..item("send", "send")
    };
    let urgent = Item {
        after: After::Continue,
        ..item("urgent", "urgent")
    };
    let pages = vec![
        item("home", "Home").into(),
        item("roadmap", "Roadmap").into(),
    ];
    vec![
        Trigger {
            spaces: Spaces::Words(2),
            max_visible: max_people,
            ..Trigger::new("@", Items::Data(people))
        },
        Trigger {
            boundary: Boundary::Start,
            ..Trigger::new("/", Items::Data(vec![model.into(), send.into()]))
        },
        Trigger {
            boundary: Boundary::Line,
            max_length: 6,
            ..Trigger::new(
                "+",
                Items::Data(vec![urgent.into(), item("later", "later").into()]),
            )
        },
        Trigger {
            boundary: Boundary::Anywhere,
            ..Trigger::new("[[", Items::Data(pages))
        },
        Trigger::new("#", Items::Loader),
    ]
}

fn reason(reason: OpenReason) -> &'static str {
    match reason {
        OpenReason::InputChange => "input-change",
        OpenReason::CaretMove => "caret-move",
        OpenReason::ItemPress => "item-press",
        OpenReason::EscapeKey => "escape-key",
        OpenReason::OutsidePress => "outside-press",
        OpenReason::FocusOut => "focus-out",
        OpenReason::WindowBlur => "window-blur",
        OpenReason::Imperative => "imperative",
        OpenReason::Shortcut => "shortcut",
    }
}

fn menu() -> TriggerMenu<App, String> {
    TriggerMenu::new("composer", WINDOW, lens!(App => composer))
        // A single-line fixture's short list cuts its last row, whose middle still shows.
        .surface(|s: &App| match s.single_line {
            true => col().w(200.0).h(92.0),
            false => col().w(200.0),
        })
        .group_label(|_, label| text(label.to_owned()).h(16.0))
        .row(|s: &App, row| {
            let grows = s.flaw == Some(Flaw::HighlightedRowGrows) && row.active;
            let height = if grows { 24.0 } else { 20.0 };
            text(row.label.to_string()).h(height).w_full()
        })
        .on_select(|s: &mut App, selection, _: &mut Tx| {
            let arguments: Vec<String> = (selection.arguments.iter())
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            s.action = format!("select:{}:{}", selection.key, arguments.join(","));
            if selection.matched.trigger != PAGES || s.flaw == Some(Flaw::WritesText) {
                return Insertion::Default;
            }
            let (id, label) = (&selection.key, format!("{PAGES}{}", selection.label));
            let range = selection.range.clone();
            if s.flaw == Some(Flaw::TakesTwoUndos) {
                let editor = s.composer.editor_mut();
                editor.replace_with_pill(range, id, &label);
                editor.insert(" ");
            } else {
                s.composer.insert_token(range, id, &label);
            }
            Insertion::Nothing
        })
        .on_open_change(|s: &mut App, change, _: &mut Tx| {
            s.opened = format!("{}:{}", change.open, reason(change.reason));
            let token = s.composer.editor_mut().pills().next().is_some();
            let refusing = s.refusing || (token && s.flaw == Some(Flaw::RefusesBesideTokens));
            !(change.open && refusing)
        })
        .token_message(|s: &App, change| match change {
            TokenChange::Inserted { label, .. } => format!("Inserted page {label}"),
            _ if s.flaw == Some(Flaw::SaysNoRemoval) => String::new(),
            TokenChange::Removed { label, .. } => format!("Removed page {label}"),
            _ => unreachable!("a token comes or goes"),
        })
        .on_load(|s: &mut App, load, _: &mut Tx| s.loads.push(load))
        .on_submit(submit)
}

fn submit(s: &mut App, _: &mut Tx) {
    s.submitted = s.composer.text().to_owned();
}

fn sends_first(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let sends = ev.key == Key::Enter && ev.mods != Mods::default() && !ev.mods.shift;
    if sends {
        submit(s, tx);
    }
    sends
}

fn loses_tokens(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if let Some(Flaw::LosesTokens(key, text)) = &s.flaw
        && ev.key == *key
        && s.composer.text() == *text
    {
        s.composer.editor_mut().set_marks(Vec::new());
    }
    false
}

fn says_twice(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Enter && s.composer.text() == "[[h" {
        tx.announce("Inserted page [[Home", LiveRegion::Polite);
    }
    false
}

fn answer(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let due = s.loads.due(now);
    let answered = !due.is_empty();
    for load in due {
        let query = load.request.query.to_lowercase();
        let found = (CHANNELS.iter())
            .filter(|channel| channel.contains(&query))
            .map(|channel| item(channel, channel).into())
            .collect();
        menu().loaded(s, load.request.id, Ok(found), tx);
    }
    answered
}

fn readout(key: &str, words: &str) -> El {
    el().key(key).role("status").label(words).size(200.0, 20.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let menu = match s.single_line {
        true => menu().single_line(),
        false => menu(),
    };
    let menu = match s.empty_part {
        true => menu.empty_message(|_| text(EMPTY)),
        false => menu,
    };
    let composer = menu.view(s, cx, NAME, &mut layer, |parts| {
        let field = parts.field.on_submit(submit).w(300.0).h(60.0);
        let composer = col().child(field).child(parts.status);
        match s.flaw {
            Some(Flaw::SendsOverTheList) => composer.on_key_preview(sends_first),
            Some(Flaw::LosesTokens(..)) => composer.on_key_preview(loses_tokens),
            Some(Flaw::SaysTwice) => composer.on_key_preview(says_twice),
            _ => composer,
        }
    });
    let before = el()
        .key("before")
        .role("button")
        .label("before")
        .focusable(true)
        .size(120.0, 24.0);
    let refuse = el()
        .key("refuse")
        .role("button")
        .label("Refuse openings")
        .focusable(true)
        .size(120.0, 24.0)
        .on_press(|s: &mut App| s.refusing = !s.refusing);
    let app_edit = el()
        .key("app-edit")
        .role("button")
        .label("Mention Alan")
        .size(120.0, 24.0)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut App| s.composer.editor_mut().insert("@al"));
    let page = col()
        .child(before)
        .child(composer)
        .child(readout("opened", &s.opened))
        .child(readout("action", &s.action))
        .child(readout("submitted", &s.submitted))
        .child(refuse)
        .child(app_edit)
        .child(el().key("outside").size(200.0, 60.0));
    layer.mount(page).expect("one composer")
}

fn runtime(config: Config, single_line: bool, flaw: Option<Flaw>) -> Runtime<App> {
    let editor = TextEdit::new("").rich().allow_marks([]).allow_blocks([]);
    let max_people = (flaw != Some(Flaw::ListsEveryItem)).then_some(MAX_PEOPLE);
    let machine = Machine::new(triggers(max_people), config);
    let app = App {
        overlays: Overlays::new(),
        composer: TriggerMenuState::with_editor(machine, editor),
        single_line,
        empty_part: config.empty_part,
        opened: String::new(),
        action: String::new(),
        submitted: String::new(),
        refusing: false,
        loads: LateLoads::new(ANSWER),
        flaw,
    };
    let mut rt = Runtime::new(app, view, (480.0, 480.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        let changed = WINDOW.poll_with(s, now, tx, &[&|s, now, tx| menu().poll(s, now, tx)]);
        if s.flaw == Some(Flaw::RevealsUnderThePointer)
            && let Some(key) = s.composer.menu().highlighted()
        {
            tx.scroll_into_view_in("composer-popup", format!("composer/row/{key}"));
        }
        answer(s, now, tx) | changed
    });
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn suggestion(key: &str, name: &str) -> ExpectedSuggestion {
    ExpectedSuggestion {
        name: name.to_owned(),
        key: key.to_owned(),
        enabled: true,
        group: None,
        after: ExpectedAfter::Compose,
        arguments: Vec::new(),
    }
}

fn in_team(key: &str, name: &str) -> ExpectedSuggestion {
    ExpectedSuggestion {
        group: Some("Team".to_owned()),
        ..suggestion(key, name)
    }
}

fn case(text: &str, listed: Option<&[&str]>) -> TypedCase {
    TypedCase {
        text: text.to_owned(),
        listed: listed.map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
    }
}

/// The first [`MAX_PEOPLE`], past which a query finds 山田太郎.
const PEOPLE: &[&str] = &["Alice Smith", "Alan Turing", "Dan Brown", "Bob Jones"];
const TAGS: &[&str] = &["urgent", "later"];

fn pattern(single_line: bool, config: Config) -> TriggerMenuPattern {
    let people = vec![
        in_team("alice", "Alice Smith"),
        in_team("alan", "Alan Turing"),
        ExpectedSuggestion {
            enabled: false,
            ..in_team("dan", "Dan Brown")
        },
        suggestion("bob", "Bob Jones"),
        suggestion("yamada", "山田太郎"),
    ];
    let models = ["opus", "sonnet"].map(|name| suggestion(name, name)).into();
    let model = ExpectedSuggestion {
        arguments: vec![
            ExpectedArgument {
                name: "model".into(),
                hint: None,
                required: true,
                suggestions: Some(models),
                allow_custom_value: false,
            },
            ExpectedArgument {
                name: "effort".into(),
                hint: None,
                required: false,
                suggestions: None,
                allow_custom_value: true,
            },
        ],
        ..suggestion("model", "model")
    };
    let commands = vec![
        model,
        ExpectedSuggestion {
            after: ExpectedAfter::Submit,
            ..suggestion("send", "send")
        },
    ];
    let tags = vec![
        ExpectedSuggestion {
            after: ExpectedAfter::Continue,
            ..suggestion("urgent", "urgent")
        },
        suggestion("later", "later"),
    ];
    let pages = vec![suggestion("home", "Home"), suggestion("roadmap", "Roadmap")];
    let channels = CHANNELS.map(|channel| suggestion(channel, channel)).into();
    let trigger = |text: &str, items| ExpectedTrigger {
        text: text.to_owned(),
        items,
        max_visible: None,
    };
    let mut typed = vec![
        case("@", Some(PEOPLE)),
        case("hi @", Some(PEOPLE)),
        case("(@", Some(PEOPLE)),
        case("mail@", None),
        case("@ ", None),
        case("/", Some(&["model", "send"])),
        case(" /", None),
        case("+", Some(TAGS)),
        case("a+", None),
        case("a\n+", Some(TAGS)),
        case("page[[", Some(&["Home", "Roadmap"])),
        case("＠", Some(PEOPLE)),
        case("@al", Some(&["Alice Smith", "Alan Turing"])),
        case("@ali", Some(&["Alice Smith"])),
        case("@alice s", Some(&["Alice Smith"])),
        case("@alice smith x", None),
        case("@al!", None),
        case("@zz", Some(&[])),
        case("+urgent", Some(&["urgent"])),
        case("+urgentx", None),
        case("@山", Some(&["山田太郎"])),
    ];
    if single_line {
        typed.retain(|case| !case.text.contains('\n'));
    }
    TriggerMenuPattern {
        field_key: "composer".into(),
        list_key: "composer-popup".into(),
        status_key: "composer/status".into(),
        hint_key: "composer/hint".into(),
        name: NAME.into(),
        single_line,
        auto_highlight: config.auto_highlight,
        looping: config.looping,
        empty_message: config.empty_part.then(|| EMPTY.to_owned()),
        before_key: "before".into(),
        outside_key: "outside".into(),
        opened_key: "opened".into(),
        action_key: "action".into(),
        triggers: vec![
            ExpectedTrigger {
                max_visible: Some(MAX_PEOPLE),
                ..trigger("@", people)
            },
            trigger("/", commands),
            trigger("+", tags),
            trigger("[[", pages),
            trigger("#", channels),
        ],
        narrowing: case("@al", Some(&["Alice Smith", "Alan Turing"])),
        disabled: Some(case("@", Some(PEOPLE))),
        before_dismissed: Some(" ".into()),
        typed,
        loader: Some(ExpectedLoader {
            answer: ANSWER,
            first: case("#d", Some(&["design", "devops", "random"])),
            newer: case("#de", Some(&["design", "devops"])),
        }),
        continuing: Some(case("+u", Some(&["urgent"]))),
        submitting: Some(ExpectedSubmit {
            typed: case("/se", Some(&["send"])),
            submitted_key: "submitted".into(),
        }),
        arguments: Some(ExpectedArguments {
            typed: case("/mo", Some(&["model"])),
            back_to_first: vec!["opus".into()],
            back_to_command: vec!["model".into()],
            unlisted: "haiku".into(),
        }),
        tokens: Some(ExpectedTokens {
            typed: case("[[h", Some(&["Home"])),
            label: "[[Home".into(),
            inserted: "Inserted page [[Home".into(),
            removed: "Removed page [[Home".into(),
        }),
        refuse_key: Some("refuse".into()),
        app_edit: Some(AppEdit {
            key: "app-edit".into(),
            text: "@al".into(),
        }),
        compositions: vec![
            Composition {
                typed: case("", None),
                preedit: "＠".into(),
                commit: "＠".into(),
                listed: Some(PEOPLE.iter().map(|name| (*name).to_owned()).collect()),
            },
            Composition {
                typed: case("hi @", Some(PEOPLE)),
                preedit: "やまだ".into(),
                commit: "山".into(),
                listed: Some(vec!["山田太郎".into()]),
            },
        ],
    }
}

fn check(single_line: bool, config: Config) -> usize {
    let mut rt = runtime(config, single_line, None);
    let pattern = Pattern::TriggerMenu(Box::new(pattern(single_line, config)));
    let report = check_pattern(&mut rt, pattern);
    report
        .unwrap_or_else(|error| panic!("{error:#?}"))
        .assertions
}

#[test]
fn a_multi_line_menu_with_an_empty_part_meets_vercels_specs_and_the_apg() {
    let config = Config {
        empty_part: true,
        ..Config::default()
    };
    let assertions = check(false, config);
    assert!(assertions > 5000, "{assertions} assertions");
}

#[test]
fn a_single_line_menu_without_auto_highlight_or_loop_meets_them_too() {
    let config = Config {
        auto_highlight: false,
        looping: false,
        empty_part: false,
    };
    let assertions = check(true, config);
    assert!(assertions > 5000, "{assertions} assertions");
}

#[test]
fn a_highlighted_row_that_grows_is_no_scroll() {
    let config = Config::default();
    let mut rt = runtime(config, false, Some(Flaw::HighlightedRowGrows));
    let pattern = Pattern::TriggerMenu(Box::new(pattern(false, config)));
    check_pattern(&mut rt, pattern).unwrap_or_else(|error| panic!("{error:#?}"));
}

#[test]
fn the_pattern_fails_an_app_with_a_flaw() {
    let loses = Flaw::LosesTokens;
    let flaws = [
        (
            Flaw::RevealsUnderThePointer,
            "the list doesn't scroll under the pointer",
        ),
        (
            Flaw::SendsOverTheList,
            "a command Enter while the list is open chooses and submits nothing: what the app \
             submitted",
        ),
        (Flaw::ListsEveryItem, "type \"@\": the listed items"),
        (
            Flaw::WritesText,
            "Enter puts Home in as a token and a space: what is announced",
        ),
        (
            Flaw::SaysTwice,
            "Enter puts Home in as a token and a space: what is announced",
        ),
        (
            Flaw::SaysNoRemoval,
            "Undo takes the token and its space back in one step, and the list opens on it: what \
             is announced",
        ),
        (
            Flaw::TakesTwoUndos,
            "Undo takes the token and its space back in one step, and the list opens on it: the \
             field's text",
        ),
        (
            loses(Key::Backspace, "[[Home "),
            "Backspace takes the space after the token, and the list stays closed: the field's \
             expanded and collapsed states",
        ),
        (
            loses(Key::Text("x".into()), "[[Home"),
            "type x right after the token: the list stays closed: the field's expanded and \
             collapsed states",
        ),
        (
            loses(Key::Backspace, "[[Homex"),
            "Backspace takes the x after the token: the field's expanded and collapsed states",
        ),
        (
            loses(Key::Backspace, "[[Home@"),
            "Backspace takes the trigger after the token, and the list closes: the field's \
             expanded and collapsed states",
        ),
        (
            Flaw::RefusesBesideTokens,
            "type \"@\" right after the token: every item: the field's expanded and collapsed \
             states",
        ),
        (
            loses(Key::Left, "[[Home"),
            "Left crosses the whole token: the field's caret",
        ),
        (
            loses(Key::Right, "[[Home"),
            "Right crosses the whole token: the field's caret",
        ),
        (
            loses(Key::Backspace, "[[Home"),
            "Backspace takes the whole token out: the field's text",
        ),
    ];
    // An empty part opens the list on a query that lists nothing, such as a label read as one.
    let config = Config {
        empty_part: true,
        ..Config::default()
    };
    for (flaw, failed) in flaws {
        let mut rt = runtime(config, true, Some(flaw.clone()));
        let pattern = Pattern::TriggerMenu(Box::new(pattern(true, config)));
        let error = check_pattern(&mut rt, pattern).unwrap_err();
        assert!(
            matches!(&error, PatternError::Assertion { step, .. } if step.ends_with(failed)),
            "{flaw:?}: {error:?}"
        );
    }
}

#[test]
fn an_app_that_says_nothing_as_a_token_goes_meets_a_pattern_that_expects_silence() {
    let config = Config::default();
    let mut rt = runtime(config, false, Some(Flaw::SaysNoRemoval));
    let mut expected = pattern(false, config);
    expected
        .tokens
        .as_mut()
        .expect("a token case")
        .removed
        .clear();
    let expected = Pattern::TriggerMenu(Box::new(expected));
    check_pattern(&mut rt, expected).unwrap_or_else(|error| panic!("{error:#?}"));
}
