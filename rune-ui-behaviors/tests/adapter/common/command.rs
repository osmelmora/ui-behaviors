use std::borrow::Cow;

use rune::{Cx, El, Env, Key, KeyEvent, Keybind, Mods, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::{
    Command, CommandPalette, CommandState, Layer, Ran, RowHeight, Window, lens, window,
};
use ui_behaviors::command::{self, CommandItem, Config, Reason};
use ui_behaviors::{Item, Overlays, RowKind};

pub const WINDOW: Window<App> = window!(App => overlays);
pub const FIELD_NAME: &str = "Search commands";
pub const EMPTY: &str = "No results found.";
pub const PALETTE: &str = "Search…";
pub const PALETTE_TITLE: &str = "Command palette";

#[derive(Clone, Debug)]
pub struct Row {
    pub key: String,
    pub label: String,
    pub kind: RowKind,
    pub disabled: bool,
    pub page: Option<String>,
    pub opens: bool,
    pub keywords: &'static [&'static str],
    pub shortcut: Option<&'static str>,
}

impl Item for Row {
    type Key = String;
    fn key(&self) -> String {
        self.key.clone()
    }
    fn label(&self) -> &str {
        &self.label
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
        self.page.clone()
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

pub fn command_row(key: &str, label: &str) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        kind: RowKind::Choice,
        disabled: false,
        page: None,
        opens: false,
        keywords: &[],
        shortcut: None,
    }
}

pub fn rows() -> Vec<Row> {
    let header = |key: &str, label: &str| Row {
        kind: RowKind::GroupHeader,
        ..command_row(key, label)
    };
    let theme = |key: &str, label: &str| Row {
        page: Some("theme".to_owned()),
        ..command_row(key, label)
    };
    vec![
        header("suggestions", "Suggestions"),
        command_row("calendar", "Calendar"),
        Row {
            keywords: &["smiley"],
            ..command_row("emoji", "Search Emoji")
        },
        Row {
            disabled: true,
            shortcut: Some("mod+g"),
            ..command_row("calculator", "Calculator")
        },
        Row {
            kind: RowKind::Separator,
            ..command_row("separator", "")
        },
        header("settings-group", "Settings"),
        Row {
            shortcut: Some("mod+p"),
            ..command_row("profile", "Profile")
        },
        Row {
            shortcut: Some("mod+b"),
            ..command_row("billing", "Billing")
        },
        Row {
            opens: true,
            ..command_row("theme", "Change theme…")
        },
        Row {
            shortcut: Some("mod+s"),
            ..command_row("settings", "Settings")
        },
        theme("light", "Light"),
        theme("dark", "Dark"),
        theme("system", "System"),
    ]
}

pub fn many() -> Vec<Row> {
    (1..=10_000)
        .map(|n| command_row(&format!("item-{n}"), &format!("Item {n}")))
        .collect()
}

pub struct App {
    pub overlays: Overlays,
    pub rows: Vec<Row>,
    pub inline: CommandState<String>,
    pub in_palette: CommandState<String>,
    pub many: Vec<Row>,
    pub long: CommandState<String>,
    pub show_long: bool,
    pub show_inline: bool,
    pub show_palette: bool,
    pub last_action: String,
    pub last_highlight: String,
    pub log: Vec<String>,
    pub slow: bool,
    pub rtl: bool,
    /// A command's key and the words its row draws under its label.
    pub subtitle: Option<(&'static str, &'static str)>,
    /// The page around the inline list takes Enter with a modifier first, and does nothing.
    pub keeps_modified_enter: bool,
    /// Each row's label takes the press that should reach its option, and does nothing.
    pub labels_take_presses: bool,
}

fn heard(s: &mut App, key: String, _: &mut Tx) -> Ran {
    s.last_action = format!("action:{key}");
    s.log.push(s.last_action.clone());
    match s.slow {
        true => Ran::Pending,
        false => Ran::Done,
    }
}

fn wired(command: Command<App, Vec<Row>>) -> Command<App, Vec<Row>> {
    command
        .field(|_, field| field.size(220.0, 24.0))
        .surface(|_| col().w(240.0))
        .row(|s, row| {
            let label = text(row.label.to_string());
            if s.labels_take_presses {
                // In an element of its own: the adapter's press handler goes on the row itself.
                let label = label.h(24.0).w_full().preserve_focus_on_press(true);
                return col().child(label.on_press(|_: &mut App| {}));
            }
            match s.subtitle {
                Some((key, words)) if row.key.as_str() == key => (col().h(24.0))
                    .child(label)
                    .child(text(words).a11y_hidden()),
                _ => label.h(24.0),
            }
        })
        .empty_message(|_| text(EMPTY).h(24.0))
        .on_highlight(|s: &mut App, key, reason: Reason, _| {
            s.last_highlight = format!("{}:{reason:?}", key.unwrap_or_default());
            s.log.push(format!("highlight {}", s.last_highlight));
        })
        .on_query_change(|s: &mut App, query, reason: Reason, _| {
            s.log.push(format!("query {query:?} {reason:?}"));
        })
        .on_pages_change(|s: &mut App, pages, reason: Reason, _| {
            s.log.push(format!("pages {pages:?} {reason:?}"));
        })
}

pub fn inline() -> Command<App, Vec<Row>> {
    wired(Command::new("inline", WINDOW, lens!(App => rows, inline))).on_action(heard)
}

pub fn in_palette() -> Command<App, Vec<Row>> {
    let command = Command::new("in-palette", WINDOW, lens!(App => rows, in_palette));
    wired(command).on_action(|s: &mut App, key, tx: &mut Tx| {
        let ran = heard(s, key, tx);
        palette().close(s, tx);
        ran
    })
}

pub fn long() -> Command<App, Vec<Row>> {
    Command::new("long", WINDOW, lens!(App => many, long))
        .surface(|_| col().w(240.0).h(240.0))
        .row(|_, row| text(row.label.to_string()))
        .virtual_rows(RowHeight::fixed(24.0).expect("a positive height"))
        .on_action(heard)
}

pub fn palette() -> CommandPalette<App> {
    CommandPalette::new("palette", WINDOW, Keybind::new("mod+k"))
        .transition(Transition::none())
        .surface(|_| col().w(300.0).instant_changes())
}

pub fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(100.0, 24.0)
}

fn status(key: &str, words: &str) -> El {
    el().key(key).role("status").label(words).size(200.0, 24.0)
}

fn laid(parts: rune_ui_behaviors::CommandParts) -> El {
    col()
        .child(parts.field)
        .children(parts.empty)
        .child(parts.list)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let trigger = s.show_palette.then(|| {
        palette().view(s, cx, PALETTE, &mut layer, |s, _, inner| {
            col()
                .child(inner.title(text(PALETTE_TITLE)))
                .child(in_palette().view(s, FIELD_NAME, inner, laid))
                .child(button(&inner.key("close")))
        })
    });
    let mut page = col().gap(4.0).instant_changes().child(button("before"));
    if s.show_inline {
        let inline = inline().view(s, FIELD_NAME, &mut layer, laid);
        page = page.child(match s.keeps_modified_enter {
            true => col()
                .child(inline)
                .on_key_preview(|_: &mut App, ev: &KeyEvent, _: &mut Tx| {
                    ev.key == Key::Enter && ev.mods != Mods::default()
                }),
            false => inline,
        });
    }
    if s.show_long {
        page = page.child(long().view(s, "Search items", &mut layer, laid));
    }
    let page = page
        .child(button("after"))
        .children(trigger)
        .child(status("last-action", &s.last_action))
        .child(status("last-highlight", &s.last_highlight));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

pub fn app(config: Config) -> App {
    let rows = rows();
    let many = many();
    App {
        inline: CommandState::new(command::Command::new(&rows, config)),
        in_palette: CommandState::new(command::Command::new(&rows, config)),
        long: CommandState::new(command::Command::new(&many, Config::default())),
        overlays: Overlays::new(),
        rows,
        many,
        show_long: false,
        show_inline: true,
        show_palette: true,
        last_action: String::new(),
        last_highlight: String::new(),
        log: Vec::new(),
        slow: false,
        rtl: false,
        subtitle: None,
        keeps_modified_enter: false,
        labels_take_presses: false,
    }
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (420.0, 900.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[
                &|s, now, tx| inline().poll(s, now, tx),
                &|s, now, tx| in_palette().poll(s, now, tx),
                &|s, now, tx| long().poll(s, now, tx),
            ],
        )
    });
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        palette().on_key(s, ev, tx)
            || in_palette().on_key(s, ev, tx)
            || inline().on_key(s, ev, tx)
            || WINDOW.on_key(s, ev, tx)
    });
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}
