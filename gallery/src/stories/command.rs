use std::borrow::Cow;

use rune::{Cx, El, Keybind, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    CommandPattern, ExpectedCommand, ExpectedPage, ExpectedPalette, FilterCase, Pattern,
};
use rune_ui_behaviors::{
    Command, CommandPalette, CommandParts, CommandState, Layer, Ran, Window, lens, window,
};
use ui_behaviors::command::{self, CommandItem, Config};
use ui_behaviors::{Item, Overlays, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct CommandStory {
    overlays: Overlays,
    rows: Vec<Row>,
    inline: CommandState<String>,
    in_palette: CommandState<String>,
    last_action: String,
    rtl: bool,
    slot: Slot,
}

staged!(CommandStory);

const WINDOW: Window<CommandStory> = window!(CommandStory => overlays);
const SIZE: (f32, f32) = (720.0, 640.0);
const NAME: &str = "Search commands";
const EMPTY: &str = "No results found.";
const TITLE: &str = "Command palette";

pub struct Row {
    key: &'static str,
    label: &'static str,
    kind: RowKind,
    disabled: bool,
    page: Option<&'static str>,
    opens: bool,
    keywords: &'static [&'static str],
    shortcut: Option<&'static str>,
}

impl Item for Row {
    type Key = String;
    fn key(&self) -> String {
        self.key.to_owned()
    }
    fn label(&self) -> &str {
        self.label
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

impl CommandItem for Row {
    fn page(&self) -> Option<String> {
        self.page.map(str::to_owned)
    }
    fn opens_page(&self) -> bool {
        self.opens
    }
    fn keywords(&self) -> Vec<Cow<'_, str>> {
        self.keywords
            .iter()
            .map(|word| Cow::Borrowed(*word))
            .collect()
    }
    fn shortcut(&self) -> Option<&str> {
        self.shortcut
    }
}

const COMMAND: Row = Row {
    key: "",
    label: "",
    kind: RowKind::Choice,
    disabled: false,
    page: None,
    opens: false,
    keywords: &[],
    shortcut: None,
};

fn rows() -> Vec<Row> {
    let command = |key, label| Row {
        key,
        label,
        ..COMMAND
    };
    let theme = |key, label| Row {
        page: Some("theme"),
        ..command(key, label)
    };
    vec![
        Row {
            kind: RowKind::GroupHeader,
            ..command("suggestions", "Suggestions")
        },
        command("calendar", "Calendar"),
        Row {
            keywords: &["smiley"],
            ..command("emoji", "Search Emoji")
        },
        Row {
            disabled: true,
            ..command("calculator", "Calculator")
        },
        Row {
            kind: RowKind::Separator,
            ..command("separator", "")
        },
        Row {
            kind: RowKind::GroupHeader,
            ..command("settings-group", "Settings")
        },
        Row {
            shortcut: Some("mod+p"),
            ..command("profile", "Profile")
        },
        Row {
            shortcut: Some("mod+b"),
            ..command("billing", "Billing")
        },
        Row {
            opens: true,
            ..command("theme", "Change theme…")
        },
        Row {
            shortcut: Some("mod+s"),
            ..command("settings", "Settings")
        },
        theme("light", "Light"),
        theme("dark", "Dark"),
        theme("system", "System"),
    ]
}

fn ran(s: &mut CommandStory, key: String, _: &mut Tx) -> Ran {
    s.last_action = format!("action:{key}");
    Ran::Done
}

fn inline_wiring() -> Command<CommandStory, Vec<Row>> {
    Command::new("commands", WINDOW, lens!(CommandStory => rows, inline))
        .empty_message(|_| text(EMPTY))
        .on_action(ran)
}

fn in_palette_wiring() -> Command<CommandStory, Vec<Row>> {
    Command::new(
        "in-palette",
        WINDOW,
        lens!(CommandStory => rows, in_palette),
    )
    .empty_message(|_| text(EMPTY))
    .on_action(|s: &mut CommandStory, key, tx: &mut Tx| {
        let done = ran(s, key, tx);
        palette_wiring().close(s, tx);
        done
    })
}

fn palette_wiring() -> CommandPalette<CommandStory> {
    CommandPalette::new("palette", WINDOW, Keybind::new("mod+k")).transition(Transition::none())
}

fn looks(command: Command<CommandStory, Vec<Row>>, p: Pal) -> Command<CommandStory, Vec<Row>> {
    command
        .field(move |_, field| {
            field
                .w(260.0)
                .h(look::CONTROL)
                .px(8.0)
                .radius(look::RADIUS)
                .fill(p.sunken)
                .color(p.text)
                .focus_within_ring(2.0, 0.0, p.accent)
        })
        .surface(move |_| look::surface(p).w(280.0))
        .group(|_| look::surface_group())
        .row(move |_, r| match r.kind {
            RowKind::Choice => {
                let shortcut = r.shortcut.clone().unwrap_or_default();
                look::marked_row(p, &r.label, r.matched, false, r.highlighted, r.disabled)
                    .child(text(shortcut).font(look::SMALL).color(p.muted))
            }
            kind => look::any_row(p, kind, &r.label, false, false, false),
        })
        .empty_message(move |_| look::caption(p, EMPTY))
}

fn palette(p: Pal) -> CommandPalette<CommandStory> {
    palette_wiring()
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 160.0))
        .surface(move |_| look::surface(p).padding(16.0).gap(10.0).instant_changes())
}

fn laid(parts: CommandParts) -> El {
    col()
        .gap(6.0)
        .child(parts.field)
        .children(parts.empty)
        .child(parts.list)
}

fn view(s: &CommandStory, cx: &mut Cx<CommandStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let trigger = palette(p).view(s, cx, "Search…", &mut layer, move |s, _, inner| {
        col()
            .gap(10.0)
            .child(inner.title(text(TITLE).font(look::TITLE).color(p.text)))
            .child(looks(in_palette_wiring(), p).view(s, NAME, inner, laid))
    });
    let last = el()
        .key("last-action")
        .role("status")
        .label(s.last_action.clone())
        .child(
            text(s.last_action.clone())
                .font(look::SMALL_STRONG)
                .color(p.text),
        );
    let note = "Type to filter and rank the commands; the arrows move the highlight and Return runs it. Change theme… opens a page that Backspace in the empty field and Escape leave. The Search… button opens the same commands in a palette, which ⌘K opens in an app.";
    let page = look::page(p, "Command", note)
        .child(row().child(look::stop::<CommandStory>(p, "before", "Before")))
        .child(looks(inline_wiring(), p).view(s, NAME, &mut layer, laid))
        .child(row().gap(10.0).child(trigger))
        .child(row().child(look::stop::<CommandStory>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::caption(p, "Last action"))
                .child(last),
        );
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut CommandStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(
        s,
        now,
        tx,
        &[
            &|s, now, tx| inline_wiring().poll(s, now, tx),
            &|s, now, tx| in_palette_wiring().poll(s, now, tx),
        ],
    )
}

fn expected(
    name: &str,
    group: Option<&str>,
    value: &str,
    shortcut: Option<&str>,
) -> ExpectedCommand {
    ExpectedCommand {
        name: name.into(),
        enabled: value != "calculator",
        group: group.map(str::to_owned),
        ran: format!("action:{value}"),
        shortcut: shortcut.map(str::to_owned),
    }
}

fn case(text: &str, listed: &[&str], announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.into(),
        listed: listed.iter().map(|name| (*name).to_owned()).collect(),
        announcement: announcement.map(str::to_owned),
    }
}

fn pattern(_: &CommandStory) -> Pattern {
    let (suggestions, settings) = (Some("Suggestions"), Some("Settings"));
    Pattern::Command(Box::new(CommandPattern {
        field_key: "commands".into(),
        list_key: "commands-popup".into(),
        name: NAME.into(),
        before_key: "before".into(),
        last_action_key: "last-action".into(),
        commands: vec![
            expected("Calendar", suggestions, "calendar", None),
            expected("Search Emoji", suggestions, "emoji", None),
            expected("Calculator", suggestions, "calculator", None),
            expected("Profile", settings, "profile", Some("mod+p")),
            expected("Billing", settings, "billing", Some("mod+b")),
            expected("Change theme…", settings, "theme", None),
            expected("Settings", settings, "settings", Some("mod+s")),
        ],
        page: ExpectedPage {
            typed: case("them", &["Change theme…"], Some("1 result")),
            commands: vec![
                expected("Light", None, "light", None),
                expected("Dark", None, "dark", None),
                expected("System", None, "system", None),
            ],
        },
        searches: vec![
            case("bil", &["Billing"], Some("1 result")),
            case("smiley", &["Search Emoji"], Some("1 result")),
            case("se", &["Settings", "Search Emoji"], Some("2 results")),
            case("calc", &["Calculator"], Some("1 result")),
            case("zzzz", &[], None),
        ],
        empty_message: Some(EMPTY.into()),
        palette: Some(ExpectedPalette {
            trigger_key: "palette".into(),
            shortcut: None,
            title: TITLE.into(),
            field_key: "in-palette".into(),
            list_key: "in-palette-popup".into(),
        }),
        shortcuts_run: false,
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(
        Press::Tab,
        "Tab into the search field: Calendar is highlighted",
    ),
    Step::key(Press::Down, "Down moves the highlight to Search Emoji"),
    Step::key(Press::Down, "Down skips the disabled Calculator"),
    Step::key(Press::Text("t"), "Typing filters and ranks the commands"),
    Step::key(Press::Text("h"), "…and highlights the best match"),
    Step::key(Press::Enter, "Return runs it: Change theme… opens its page"),
    Step::key(Press::Backspace, "Backspace in the empty field goes back"),
    Step::key(Press::Escape, "Escape clears the text"),
];

fn fresh() -> CommandStory {
    let rows = rows();
    let machine = || CommandState::new(command::Command::new(&rows, Config::default()));
    CommandStory {
        overlays: Overlays::new(),
        inline: machine(),
        in_palette: machine(),
        rows,
        last_action: String::new(),
        rtl: false,
        slot: Slot::default(),
    }
}

pub static DEF: Def<CommandStory> = Def {
    path: "Inputs/Command",
    init: fresh,
    view,
    poll: Some(poll),
    size: SIZE,
    widget: "commands",
    variants: &[
        Variant {
            name: "Inline and palette",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.rtl = true,
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
