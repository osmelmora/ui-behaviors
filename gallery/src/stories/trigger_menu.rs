use rune::{Cx, El, LiveRegion, PillStyle, TextEdit, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    Composition, ExpectedAfter, ExpectedArgument, ExpectedArguments, ExpectedLoader,
    ExpectedSubmit, ExpectedSuggestion, ExpectedTokens, ExpectedTrigger, LateLoads, Pattern,
    TriggerMenuPattern, TypedCase,
};
use rune_ui_behaviors::{Layer, TokenChange, TriggerMenu, TriggerMenuState, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::trigger_menu::{
    After, Argument, Boundary, Config, Insertion, Item, Items, OpenReason, Trigger,
    TriggerMenu as Machine,
};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Message,
    Commands,
    Task,
    Tokens,
}

pub struct TriggerMenuStory {
    overlays: Overlays,
    kind: Kind,
    composer: TriggerMenuState<String>,
    loads: LateLoads,
    opened: String,
    chose: String,
    submitted: String,
    slot: Slot,
}

staged!(TriggerMenuStory);

const WINDOW: Window<TriggerMenuStory> = window!(TriggerMenuStory => overlays);
const SIZE: (f32, f32) = (720.0, 560.0);
const EMPTY: &str = "No one found";
const LATENCY: f64 = 0.6;
const MENTION: &str = "mention";
const FILE: &str = "file";

const PEOPLE: [(&str, &str); 5] = [
    ("hollis", "Hollis Grant"),
    ("ines", "Inès Moreau"),
    ("kofi", "Kofi Mensah"),
    ("wren", "Wren Takahashi"),
    ("tomasz", "Tomasz Wójcik"),
];
const NAMES: &[&str] = &[
    "Hollis Grant",
    "Inès Moreau",
    "Kofi Mensah",
    "Wren Takahashi",
    "Tomasz Wójcik",
];
const DISABLED_PERSON: &str = "wren";
const CHANNELS: [&str; 7] = [
    "announcements",
    "design",
    "design-reviews",
    "engineering",
    "general",
    "launches",
    "support",
];
const COMMANDS: &[&str] = &["status", "search", "away", "clear"];
const FILES: [&str; 4] = ["budget.xlsx", "launch-plan.md", "logo.svg", "notes.md"];

fn item(key: &str, label: &str) -> Item<String> {
    Item::new(key.to_owned(), label)
}

fn values(names: &[&str]) -> Option<Items<String>> {
    let entries = names.iter().map(|name| item(name, name).into()).collect();
    Some(Items::Data(entries))
}

fn people() -> Trigger<String> {
    let people = PEOPLE.map(|(key, name)| {
        let person = item(key, name);
        Item {
            disabled: key == DISABLED_PERSON,
            ..person
        }
        .into()
    });
    Trigger::new("@", Items::Data(people.into()))
}

fn files() -> Trigger<String> {
    let files = FILES.map(|file| item(file, file).into());
    Trigger::new("#", Items::Data(files.into()))
}

fn commands() -> Trigger<String> {
    let status = Item {
        arguments: vec![
            Argument {
                hint: Some("<status>".into()),
                required: true,
                items: values(&["available", "busy", "away"]),
                ..Argument::new("status")
            },
            Argument {
                hint: Some("[until]".into()),
                items: values(&["30m", "1h", "4h", "today"]),
                allow_custom_value: false,
                ..Argument::new("until")
            },
        ],
        ..item("status", "status")
    };
    let search = Item {
        arguments: vec![Argument {
            hint: Some("<query>".into()),
            required: true,
            ..Argument::new("query")
        }],
        ..item("search", "search")
    };
    let away = Item {
        after: After::Submit,
        ..item("away", "away")
    };
    let entries = vec![
        status.into(),
        search.into(),
        away.into(),
        item("clear", "clear").into(),
    ];
    Trigger {
        boundary: Boundary::Start,
        ..Trigger::new("/", Items::Data(entries))
    }
}

fn composer(kind: Kind) -> TriggerMenuState<String> {
    let (triggers, config) = match kind {
        Kind::Message => (
            vec![people(), Trigger::new("#", Items::Loader)],
            Config {
                empty_part: true,
                ..Config::default()
            },
        ),
        Kind::Commands => (vec![commands()], Config::default()),
        Kind::Task => (
            vec![people()],
            Config {
                auto_highlight: false,
                looping: false,
                empty_part: false,
            },
        ),
        Kind::Tokens => (vec![people(), files()], Config::default()),
    };
    let editor = match kind {
        Kind::Tokens => TextEdit::new("").rich().allow_marks([]).allow_blocks([]),
        _ => TextEdit::new(""),
    };
    TriggerMenuState::with_editor(Machine::new(triggers, config), editor)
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

/// A token's kind and name, as in "mention Hollis Grant".
fn spoken(id: &str, label: &str) -> String {
    let kind = id.split(':').next().unwrap_or_default();
    format!("{kind} {}", label.trim_start_matches(['@', '#']))
}

/// Sends the message and empties the field, as Return does.
fn send(s: &mut TriggerMenuStory, _: &mut Tx) {
    let editor = s.composer.editor_mut();
    let tokens: Vec<&str> = editor.pills().map(|(_, id)| id).collect();
    s.submitted = format!("{} ({})", editor.text.trim(), tokens.join(", "));
    editor.clear();
}

fn wiring(kind: Kind) -> TriggerMenu<TriggerMenuStory, String> {
    let menu = TriggerMenu::new("composer", WINDOW, lens!(TriggerMenuStory => composer))
        .on_select(|s: &mut TriggerMenuStory, selection, _: &mut Tx| {
            let arguments: Vec<String> = (selection.arguments.iter())
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            s.chose = format!("select:{}:{}", selection.key, arguments.join(","));
            if s.kind != Kind::Tokens {
                return Insertion::Default;
            }
            let trigger = &selection.matched.trigger;
            let kind = if trigger == "@" { MENTION } else { FILE };
            let id = format!("{kind}:{}", selection.key);
            let label = format!("{trigger}{}", selection.label);
            s.composer.insert_token(selection.range.clone(), id, &label);
            Insertion::Nothing
        })
        .token_message(|_, change| match change {
            TokenChange::Inserted { id, label } => format!("Inserted {}", spoken(id, label)),
            TokenChange::Removed { id, label } => format!("Removed {}", spoken(id, label)),
            _ => String::new(),
        })
        .on_open_change(|s: &mut TriggerMenuStory, change, _: &mut Tx| {
            s.opened = format!("{}:{}", change.open, reason(change.reason));
            true
        })
        .on_load(|s: &mut TriggerMenuStory, load, _: &mut Tx| s.loads.push(load))
        .on_submit(|s: &mut TriggerMenuStory, _: &mut Tx| {
            s.submitted = s.composer.text().to_owned()
        });
    match kind {
        Kind::Task => menu.single_line(),
        _ => menu,
    }
}

fn area(p: Pal, field: El) -> El {
    field
        .w(360.0)
        .h(76.0)
        .padding(8.0)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .color(p.text)
        .focus_within_ring(2.0, 0.0, p.accent)
}

/// A mention's chip and a file's in their own colours.
fn chips(p: Pal, field: El) -> El {
    field.pill_style(move |id| match id.starts_with(MENTION) {
        true => PillStyle::default().bg(p.accent_soft).fg(p.accent),
        false => PillStyle::default().bg(p.line).fg(p.text),
    })
}

fn looks(kind: Kind, p: Pal) -> TriggerMenu<TriggerMenuStory, String> {
    let menu = wiring(kind)
        .text_style(look::BODY)
        .field(move |_, field| match kind {
            Kind::Task => look::field(p, field).w(360.0),
            Kind::Tokens => chips(p, area(p, field)).on_submit(send),
            _ => area(p, field),
        })
        .surface(move |_| look::surface(p).w(240.0))
        .row(move |_, r| look::marked_row(p, &r.label, r.matched, false, r.active, r.disabled))
        .hint(move |_, words| text(words.to_owned()).font(look::BODY).color(p.faint))
        .status(move |_, said| look::caption(p, said).h(16.0));
    match kind {
        Kind::Message => menu.empty_message(move |_| look::caption(p, EMPTY).px(8.0).h(look::ROW)),
        _ => menu,
    }
}

fn readout(p: Pal, key: &'static str, caption: &str, value: &str) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(
            text(caption.to_owned())
                .font(look::SMALL)
                .color(p.muted)
                .w(90.0),
        )
        .child(
            el().key(key)
                .role("status")
                .label(value.to_owned())
                .live_region(LiveRegion::Off)
                .child(
                    text(value.to_owned())
                        .font(look::SMALL_STRONG)
                        .color(p.text),
                ),
        )
}

fn view(s: &TriggerMenuStory, cx: &mut Cx<TriggerMenuStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let (name, note) = match s.kind {
        Kind::Message => (
            "Message",
            "Type @ to mention someone or # to link a channel. The arrows move the highlight, Return or Tab writes it, and Escape dismisses the match. Channels load from a fake server after a pause. Control+Space reopens the suggestions at the caret.",
        ),
        Kind::Commands => (
            "Message",
            "Type / at the start for a command. The status command asks for a status and then an optional time, shown as ghost text after the caret. Tab accepts a suggestion and moves on to the next argument, and Return finishes the command. The away command sends the message.",
        ),
        Kind::Task => (
            "Task",
            "A single-line field. Type @ to assign someone. Nothing is highlighted until an arrow moves, and the arrows stop at the ends of the list.",
        ),
        Kind::Tokens => (
            "Message",
            "Type @ to mention someone or # to attach a file. Each goes in as one token, coloured by its kind. An arrow crosses it, Backspace takes it out whole, and Undo brings it back. Return sends the message.",
        ),
    };
    let composer = looks(s.kind, p).view(s, cx, name, &mut layer, |parts| {
        col()
            .gap(6.0)
            .child(look::label(p, name))
            .child(parts.field)
            .child(parts.status)
    });
    let readouts = col()
        .key("outside")
        .w(260.0)
        .gap(8.0)
        .pt(22.0)
        .child(readout(p, "opened", "Open change", &s.opened))
        .child(readout(p, "action", "Chose", &s.chose))
        .child(readout(p, "submitted", "Submitted", &s.submitted));
    let page = look::page(p, "Trigger menu", note)
        .child(row().child(look::stop::<TriggerMenuStory>(p, "before", "Before")))
        .child(row().gap(28.0).child(composer).child(readouts));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn answer_due_loads(s: &mut TriggerMenuStory, now: f64, tx: &mut Tx) -> bool {
    let due = s.loads.due(now);
    let answered = !due.is_empty();
    for load in due {
        let query = load.request.query.to_lowercase();
        let found = (CHANNELS.iter())
            .filter(|channel| channel.contains(&query))
            .map(|channel| item(channel, channel).into())
            .collect();
        wiring(s.kind).loaded(s, load.request.id, Ok(found), tx);
    }
    answered
}

fn poll(s: &mut TriggerMenuStory, now: f64, tx: &mut Tx) -> bool {
    let changed = WINDOW.poll_with(s, now, tx, &[&|s, now, tx| wiring(s.kind).poll(s, now, tx)]);
    answer_due_loads(s, now, tx) | changed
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

fn suggestions(names: &[&str]) -> Vec<ExpectedSuggestion> {
    names.iter().map(|name| suggestion(name, name)).collect()
}

fn case(text: &str, listed: Option<&[&str]>) -> TypedCase {
    TypedCase {
        text: text.to_owned(),
        listed: listed.map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
    }
}

fn expected_people() -> ExpectedTrigger {
    let people = PEOPLE.map(|(key, name)| ExpectedSuggestion {
        enabled: key != DISABLED_PERSON,
        ..suggestion(key, name)
    });
    ExpectedTrigger {
        text: "@".into(),
        items: people.into(),
        max_visible: None,
    }
}

fn base(kind: Kind, name: &str, triggers: Vec<ExpectedTrigger>) -> TriggerMenuPattern {
    let (narrowing, typed) = match kind {
        Kind::Commands => {
            let typed = vec![
                case("/", Some(COMMANDS)),
                case("／", Some(COMMANDS)),
                case(" /", None),
                case("hi /", None),
                case("a\n/", None),
                case("/s", Some(&["status", "search"])),
                case("/c", Some(&["search", "clear"])),
                case("/st", Some(&["status"])),
                case("/st!", None),
                case("/zz", Some(&[])),
            ];
            (case("/c", Some(&["search", "clear"])), typed)
        }
        _ => {
            let mut typed = vec![
                case("@", Some(NAMES)),
                case("hi @", Some(NAMES)),
                case("(@", Some(NAMES)),
                case("a\n@", Some(NAMES)),
                case("mail@", None),
                case("@ ", None),
                case("＠", Some(NAMES)),
                case("@en", Some(&["Kofi Mensah", "Wren Takahashi"])),
                case("@ho", Some(&["Hollis Grant"])),
                case("@inè", Some(&["Inès Moreau"])),
                case("@ho!", None),
                case("@zz", Some(&[])),
            ];
            if kind == Kind::Task {
                typed.retain(|case| !case.text.contains('\n'));
            }
            (case("@en", Some(&["Kofi Mensah", "Wren Takahashi"])), typed)
        }
    };
    let (disabled, before_dismissed) = match kind {
        Kind::Commands => (None, None),
        _ => (Some(case("@", Some(NAMES))), Some(" ".into())),
    };
    TriggerMenuPattern {
        field_key: "composer".into(),
        list_key: "composer-popup".into(),
        status_key: "composer/status".into(),
        hint_key: "composer/hint".into(),
        name: name.into(),
        single_line: kind == Kind::Task,
        auto_highlight: kind != Kind::Task,
        looping: kind != Kind::Task,
        empty_message: (kind == Kind::Message).then(|| EMPTY.to_owned()),
        before_key: "before".into(),
        outside_key: "outside".into(),
        opened_key: "opened".into(),
        action_key: "action".into(),
        triggers,
        narrowing,
        disabled,
        before_dismissed,
        typed,
        loader: None,
        continuing: None,
        submitting: None,
        arguments: None,
        tokens: None,
        refuse_key: None,
        app_edit: None,
        compositions: Vec::new(),
    }
}

fn message_pattern(_: &TriggerMenuStory) -> Pattern {
    let channels = ExpectedTrigger {
        text: "#".into(),
        items: suggestions(&CHANNELS),
        max_visible: None,
    };
    let mut p = base(Kind::Message, "Message", vec![expected_people(), channels]);
    p.loader = Some(ExpectedLoader {
        answer: LATENCY,
        first: case(
            "#g",
            Some(&["design", "design-reviews", "engineering", "general"]),
        ),
        newer: case("#ge", Some(&["general"])),
    });
    p.compositions = vec![Composition {
        typed: case("", None),
        preedit: "＠".into(),
        commit: "＠".into(),
        listed: Some(NAMES.iter().map(|name| (*name).to_owned()).collect()),
    }];
    Pattern::TriggerMenu(Box::new(p))
}

fn commands_pattern(_: &TriggerMenuStory) -> Pattern {
    let status = ExpectedSuggestion {
        arguments: vec![
            ExpectedArgument {
                name: "status".into(),
                hint: Some("<status>".into()),
                required: true,
                suggestions: Some(suggestions(&["available", "busy", "away"])),
                allow_custom_value: true,
            },
            ExpectedArgument {
                name: "until".into(),
                hint: Some("[until]".into()),
                required: false,
                suggestions: Some(suggestions(&["30m", "1h", "4h", "today"])),
                allow_custom_value: false,
            },
        ],
        ..suggestion("status", "status")
    };
    let search = ExpectedSuggestion {
        arguments: vec![ExpectedArgument {
            name: "query".into(),
            hint: Some("<query>".into()),
            required: true,
            suggestions: None,
            allow_custom_value: true,
        }],
        ..suggestion("search", "search")
    };
    let away = ExpectedSuggestion {
        after: ExpectedAfter::Submit,
        ..suggestion("away", "away")
    };
    let commands = ExpectedTrigger {
        text: "/".into(),
        items: vec![status, search, away, suggestion("clear", "clear")],
        max_visible: None,
    };
    let mut p = base(Kind::Commands, "Message", vec![commands]);
    p.submitting = Some(ExpectedSubmit {
        typed: case("/aw", Some(&["away"])),
        submitted_key: "submitted".into(),
    });
    p.arguments = Some(ExpectedArguments {
        typed: case("/st", Some(&["status"])),
        back_to_first: vec!["available".into()],
        back_to_command: vec!["status".into()],
        unlisted: "lunch".into(),
    });
    Pattern::TriggerMenu(Box::new(p))
}

fn tokens_pattern(_: &TriggerMenuStory) -> Pattern {
    let files = ExpectedTrigger {
        text: "#".into(),
        items: suggestions(&FILES),
        max_visible: None,
    };
    let mut p = base(Kind::Tokens, "Message", vec![expected_people(), files]);
    p.tokens = Some(ExpectedTokens {
        typed: case("#la", Some(&["launch-plan.md"])),
        label: "#launch-plan.md".into(),
        inserted: "Inserted file launch-plan.md".into(),
        removed: "Removed file launch-plan.md".into(),
    });
    Pattern::TriggerMenu(Box::new(p))
}

fn task_pattern(_: &TriggerMenuStory) -> Pattern {
    let p = base(Kind::Task, "Task", vec![expected_people()]);
    Pattern::TriggerMenu(Box::new(p))
}

const MESSAGE: &[Step] = &[
    Step::key(Press::Tab, "Tab into the message field"),
    Step::key(
        Press::Text("@"),
        "Type @: everyone, Hollis Grant highlighted",
    ),
    Step::key(Press::Text("e"), "Typing narrows the people"),
    Step::key(
        Press::Text("n"),
        "…to Kofi Mensah and the away Wren Takahashi",
    ),
    Step::key(
        Press::Down,
        "Down moves the highlight onto Wren, who is away",
    ),
    Step::key(Press::Up, "Up goes back to Kofi Mensah"),
    Step::key(Press::Enter, "Return writes @Kofi Mensah and a space"),
    Step::key(Press::Text("#"), "Type #: the channels load after a pause").hold(1.4),
    Step::key(Press::Text("g"), "Typing on loads them again").hold(1.4),
    Step::key(Press::Enter, "Return writes #design"),
    Step::key(Press::Text("@"), "Type @ again"),
    Step::key(
        Press::Escape,
        "Escape closes the list and dismisses the match",
    ),
];

const COMMANDS_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the message field"),
    Step::key(Press::Text("/"), "Type / at the start: the commands"),
    Step::key(Press::Text("s"), "Typing narrows them"),
    Step::key(Press::Text("t"), "…to status"),
    Step::key(
        Press::Enter,
        "Return chooses status: the hint asks for <status>",
    ),
    Step::key(Press::Down, "Down highlights busy"),
    Step::key(Press::Tab, "Tab accepts busy and asks for [until]"),
    Step::key(Press::Enter, "Return accepts 30m and finishes the command"),
];

const TASK: &[Step] = &[
    Step::key(Press::Tab, "Tab into the task field"),
    Step::key(Press::Text("@"), "Type @: nothing is highlighted yet"),
    Step::key(Press::Down, "Down highlights Hollis Grant"),
    Step::key(Press::Up, "Up stays on Hollis Grant: the list doesn't loop"),
    Step::key(Press::Down, "Down moves to Inès Moreau"),
    Step::key(Press::Enter, "Return assigns Inès Moreau"),
];

const TOKENS: &[Step] = &[
    Step::key(Press::Tab, "Tab into the message field"),
    Step::key(Press::Text("@"), "Type @: everyone"),
    Step::key(Press::Text("k"), "Typing narrows the people"),
    Step::key(Press::Enter, "Return puts Kofi Mensah in as one token"),
    Step::key(Press::Text("#"), "Type #: the files"),
    Step::key(
        Press::Text("la"),
        "Typing la narrows them to launch-plan.md",
    ),
    Step::key(Press::Enter, "Return puts launch-plan.md in as a token"),
    Step::key(Press::Left, "Left goes back over the space"),
    Step::key(Press::Left, "Left again crosses the whole token"),
    Step::key(Press::Backspace, "Backspace takes the space before it"),
    Step::key(Press::Backspace, "Backspace takes the mention out whole"),
    Step::key(Press::End, "End goes to the end of the message"),
    Step::key(Press::Enter, "Return sends the message"),
];

fn fresh() -> TriggerMenuStory {
    TriggerMenuStory {
        overlays: Overlays::new(),
        kind: Kind::Message,
        composer: composer(Kind::Message),
        loads: LateLoads::new(LATENCY),
        opened: String::new(),
        chose: String::new(),
        submitted: String::new(),
        slot: Slot::default(),
    }
}

fn set(s: &mut TriggerMenuStory, kind: Kind) {
    s.kind = kind;
    s.composer = composer(kind);
}

pub static DEF: Def<TriggerMenuStory> = Def {
    path: "Inputs/Trigger menu",
    init: fresh,
    view,
    poll: Some(poll),
    size: SIZE,
    widget: "composer",
    variants: &[
        Variant {
            name: "Message",
            apply: |s| set(s, Kind::Message),
            start: "before",
            script: MESSAGE,
            pattern: Some(message_pattern),
        },
        Variant {
            name: "Commands",
            apply: |s| set(s, Kind::Commands),
            start: "before",
            script: COMMANDS_SCRIPT,
            pattern: Some(commands_pattern),
        },
        Variant {
            name: "Task",
            apply: |s| set(s, Kind::Task),
            start: "before",
            script: TASK,
            pattern: Some(task_pattern),
        },
        Variant {
            name: "Tokens",
            apply: |s| set(s, Kind::Tokens),
            start: "before",
            script: TOKENS,
            pattern: Some(tokens_pattern),
        },
    ],
};
