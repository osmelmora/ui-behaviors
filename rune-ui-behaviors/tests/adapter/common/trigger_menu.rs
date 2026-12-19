use rune::{Cx, El, Env, Runtime, TextEdit, Transition, Tx, col, el, text};
use rune_ui_behaviors::{
    Dialog, Layer, TokenChange, TriggerMenu, TriggerMenuState, Window, lens, window,
};
use ui_behaviors::Overlays;
use ui_behaviors::trigger_menu::{
    After, Argument, Boundary, Config, Entry, Insertion, Item, Items, Load, Trigger,
    TriggerMenu as Machine,
};

pub const WINDOW: Window<App> = window!(App => overlays);
pub const NAME: &str = "Message";

pub struct App {
    pub overlays: Overlays,
    pub composer: TriggerMenuState<String>,
    pub log: Vec<String>,
    pub loads: Vec<Load>,
    pub answer: Insertion,
    pub edit_on_select: fn(&mut TextEdit),
    /// A choice goes in as a token labelled with its trigger, whatever `answer` says.
    pub tokens: bool,
    /// The app's words for a token that comes or goes, `None` for the default.
    pub token_words: Option<fn(&TokenChange) -> String>,
    pub refuse_closes: bool,
    pub submitted: usize,
    /// How often the field itself submitted, which is how Rune tells an app to send.
    pub sent: usize,
    pub clear_on_submit: bool,
    pub single_line: bool,
    /// Return types a new line, so the platform's ⌘Enter or Ctrl+Enter sends.
    pub return_inserts_newline: bool,
    pub in_dialog: bool,
}

pub fn item(key: &str, label: &str) -> Item<String> {
    Item::new(key.to_owned(), label)
}

fn strings(list: &[&str]) -> Items<String> {
    Items::Data(list.iter().map(|s| item(s, s).into()).collect())
}

pub fn people() -> Vec<Entry<String>> {
    let team = vec![
        item("alice", "Alice"),
        item("alan", "Alan"),
        Item {
            disabled: true,
            ..item("dan", "Dan")
        },
    ];
    vec![
        Entry::Group {
            label: "Team".into(),
            items: team,
        },
        Entry::Separator,
        item("bob", "Bob").into(),
    ]
}

pub fn commands() -> Vec<Entry<String>> {
    let model = Item {
        arguments: vec![Argument {
            required: true,
            items: Some(strings(&["opus", "sonnet"])),
            ..Argument::new("model")
        }],
        ..item("model", "model")
    };
    let send = Item {
        after: After::Submit,
        ..item("send", "send")
    };
    vec![model.into(), send.into()]
}

/// An editor for text with tokens and no formatting.
pub fn token_field(text: &str) -> TextEdit {
    TextEdit::new(text).rich().allow_marks([]).allow_blocks([])
}

pub fn triggers() -> Vec<Trigger<String>> {
    vec![
        Trigger::new("@", Items::Data(people())),
        Trigger {
            boundary: Boundary::Start,
            ..Trigger::new("/", Items::Data(commands()))
        },
        Trigger::new("#", Items::Loader),
    ]
}

pub fn menu() -> TriggerMenu<App, String> {
    TriggerMenu::new("composer", WINDOW, lens!(App => composer))
        .surface(|_| col().w(200.0))
        .row(|_, row| text(row.label.to_string()).h(20.0).w_full())
        .on_select(|s: &mut App, selection, _: &mut Tx| {
            let arguments = &selection.arguments;
            s.log
                .push(format!("select {} {arguments:?}", selection.key));
            (s.edit_on_select)(s.composer.editor_mut());
            if s.tokens {
                let id = format!("id:{}", selection.key);
                let label = format!("{}{}", selection.matched.trigger, selection.label);
                s.composer.insert_token(selection.range.clone(), id, &label);
                return Insertion::Nothing;
            }
            s.answer.clone()
        })
        .on_open_change(|s: &mut App, change, _: &mut Tx| {
            s.log
                .push(format!("open {} {:?}", change.open, change.reason));
            change.open || !s.refuse_closes
        })
        .on_query_change(|s: &mut App, change, _: &mut Tx| {
            s.log.push(format!("query {:?}", change.query));
        })
        .on_load(|s: &mut App, load, _: &mut Tx| s.loads.push(load))
        .on_submit(|s: &mut App, _: &mut Tx| {
            s.submitted += 1;
            if s.clear_on_submit {
                s.composer.editor_mut().clear();
            }
        })
}

pub fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(120.0, 24.0)
}

pub fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(340.0, 245.0))
}

fn composer(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    let menu = match s.single_line {
        true => menu().single_line(),
        false => menu(),
    };
    let menu = match s.token_words {
        Some(words) => menu.token_message(move |_, change| words(change)),
        None => menu,
    };
    menu.view(s, cx, NAME, layer, |parts| {
        let field = (parts.field)
            .return_inserts_newline(s.return_inserts_newline)
            .on_submit(|s: &mut App, _: &mut Tx| s.sent += 1);
        col().child(field.w(300.0).h(60.0)).child(parts.status)
    })
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let composer = match s.in_dialog {
        false => composer(s, cx, &mut layer),
        true => settings().view(s, cx, "Settings", &mut layer, |s, cx, inner| {
            let title = inner.title(text("Settings"));
            col().child(title).child(composer(s, cx, inner))
        }),
    };
    let outside = el().key("outside").size(200.0, 100.0);
    let page = col().child(button("before")).child(composer).child(outside);
    layer.mount(page).expect("one composer")
}

pub fn app(text: &str, config: Config) -> App {
    App {
        overlays: Overlays::new(),
        composer: TriggerMenuState::new(Machine::new(triggers(), config), text),
        log: Vec::new(),
        loads: Vec::new(),
        answer: Insertion::Default,
        edit_on_select: |_| {},
        tokens: false,
        token_words: None,
        refuse_closes: false,
        submitted: 0,
        sent: 0,
        clear_on_submit: false,
        single_line: false,
        return_inserts_newline: false,
        in_dialog: false,
    }
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (480.0, 360.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(s, now, tx, &[&|s, now, tx| menu().poll(s, now, tx)])
    });
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}
