#![allow(dead_code)]

pub mod combobox;
pub mod command;
pub mod drive;
pub mod menubar;
pub mod menus;
pub mod tree;
pub mod trigger_menu;

use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::testing::ExpectedOption;
use rune_ui_behaviors::{Layer, MenuButton, Select as RuneSelect, Window, lens, window};
use ui_behaviors::menu::{CloseOnSelect, Input, Invocation, ItemKind};
use ui_behaviors::{Item, Menu, MenuItem, Overlays, RowKind, Select};

pub const WINDOW: Window<App> = window!(App => overlays);

pub const FRAME: f64 = 1.0 / 60.0;

pub const FRUIT: [(&str, bool); 5] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
];

pub const GROUPED: [(&str, bool, RowKind); 9] = [
    ("Pome", true, RowKind::GroupHeader),
    ("Apple", true, RowKind::Choice),
    ("Quince", true, RowKind::Choice),
    ("Pear", false, RowKind::Choice),
    ("Line", true, RowKind::Separator),
    ("Berries", true, RowKind::GroupHeader),
    ("Blueberry", true, RowKind::Choice),
    ("Rule", true, RowKind::Separator),
    ("Banana", true, RowKind::Choice),
];

pub fn grouped_options() -> Vec<ExpectedOption> {
    let mut group = None;
    let mut options = Vec::new();
    for (name, enabled, kind) in GROUPED {
        match kind {
            RowKind::GroupHeader => group = Some(name.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => options.push(ExpectedOption {
                name: name.into(),
                enabled,
                group: group.clone(),
            }),
        }
    }
    options
}

pub fn grouped_with_headers_of_no_option() -> Vec<Fruit> {
    let mut fruits: Vec<Fruit> = GROUPED.map(Fruit::from).into();
    let berries = fruits.iter().position(|f| f.name == "Berries");
    let header = |name| Fruit::from((name, true, RowKind::GroupHeader));
    fruits.insert(berries.expect("a Berries header"), header("Citrus"));
    fruits.push(header("Nuts"));
    fruits
}

pub struct Fruit {
    pub name: &'static str,
    pub enabled: bool,
    pub kind: RowKind,
}

impl From<(&'static str, bool)> for Fruit {
    fn from((name, enabled): (&'static str, bool)) -> Self {
        Fruit {
            name,
            enabled,
            kind: RowKind::Choice,
        }
    }
}

impl From<(&'static str, bool, RowKind)> for Fruit {
    fn from((name, enabled, kind): (&'static str, bool, RowKind)) -> Self {
        Fruit {
            name,
            enabled,
            kind,
        }
    }
}

impl Item for Fruit {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Sort,
}

pub struct Command {
    pub name: &'static str,
    pub kind: ItemKind<Group>,
    pub enabled: bool,
    pub close: CloseOnSelect,
}

impl Item for Command {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

impl MenuItem for Command {
    type Group = Group;
    fn kind(&self) -> ItemKind<Group> {
        self.kind.clone()
    }
    fn close_on_select(&self) -> CloseOnSelect {
        self.close
    }
}

pub fn commands() -> Vec<Command> {
    let sort = || ItemKind::Radio { group: Group::Sort };
    let item = |name, kind, enabled, close| Command {
        name,
        kind,
        enabled,
        close,
    };
    vec![
        item("Cut", ItemKind::Action, true, CloseOnSelect::ByKind),
        item("Copy", ItemKind::Action, false, CloseOnSelect::ByKind),
        item("Hidden", ItemKind::Checkbox, true, CloseOnSelect::ByKind),
        item("Name", sort(), true, CloseOnSelect::ByKind),
        item("Size", sort(), true, CloseOnSelect::ByKind),
        item("Refresh", ItemKind::Action, true, CloseOnSelect::KeepOpen),
        item("Wrap", ItemKind::Checkbox, true, CloseOnSelect::Close),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Select,
    Menu,
    Both,
}

pub struct App {
    pub overlays: Overlays,
    pub show: Show,
    pub fruits: Vec<Fruit>,
    pub fruit: Select<&'static str>,
    pub commands: Vec<Command>,
    pub edit: Menu<&'static str, Group>,
    pub log: Vec<String>,
    pub outside: usize,
    pub invoke_focuses_after: bool,
    pub empty_surface_has_no_area: bool,
}

fn surface(s: &App) -> El {
    col().w(160.0).padding(if s.empty_surface_has_no_area {
        0.0
    } else {
        4.0
    })
}

pub fn fruit() -> RuneSelect<App, Vec<Fruit>> {
    RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .trigger(|_, t| text(t.value.as_deref().unwrap_or("Pick one").to_owned()).size(120.0, 24.0))
        .surface(surface)
        .row(|_, row| text(row.label.to_string()).h(24.0))
        .transition(Transition::none())
        .on_change(|s: &mut App, value, _| s.log.push(value.to_owned()))
        .on_values_change(|s: &mut App, values, _| s.log.push(values.join(", ")))
}

pub fn edit() -> MenuButton<App, Vec<Command>> {
    MenuButton::new("edit", WINDOW, lens!(App => commands, edit))
        .trigger(|_, t| text(t.name.to_owned()).size(120.0, 24.0))
        .surface(surface)
        .item(|_, item| text(item.label.to_string()).h(24.0))
        .transition(Transition::none())
        .on_invoke(|s: &mut App, invocation, tx: &mut Tx| {
            let (Invocation::Action(key)
            | Invocation::Checkbox { key, .. }
            | Invocation::Radio { key, .. }) = invocation;
            s.log.push(key.to_owned());
            if s.invoke_focuses_after {
                tx.focus("after", true);
            }
        })
}

fn sentinel(key: &str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(120.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let outside = el()
        .key("outside")
        .role("button")
        .label(s.outside.to_string())
        .size(120.0, 24.0)
        .on_press(|s: &mut App| s.outside += 1);
    let mut page = col().child(outside).child(sentinel("before"));
    if s.show != Show::Menu {
        page = page.child(fruit().view(s, cx, "Fruit", &mut layer));
    }
    if s.show != Show::Select {
        page = page.child(edit().view(s, cx, "Edit", &mut layer));
    }
    let log = el()
        .key("log")
        .role("status")
        .label(s.log.join("\n"))
        .size(300.0, 24.0);
    layer.overlay(el().key("toast").size(10.0, 10.0));
    layer
        .mount(page.child(sentinel("after")).child(log))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

pub fn app(show: Show, value: Option<&'static str>) -> App {
    let commands = commands();
    let mut edit = Menu::new();
    let mut closed = ui_behaviors::popup::Popup::new(Menu::<&'static str, Group>::policy());
    let _ = edit.apply(&commands, &mut closed, Input::SetRadio { key: "Name" });
    App {
        overlays: Overlays::new(),
        show,
        fruits: FRUIT.map(Fruit::from).into(),
        fruit: Select::new(value),
        commands,
        edit,
        log: Vec::new(),
        outside: 0,
        invoke_focuses_after: false,
        empty_surface_has_no_area: false,
    }
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = runtime_without_poll(app);
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt
}

pub fn runtime_without_poll(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (320.0, 360.0), Env::default());
    // The sentinels are buttons: Tab visits them on every platform only with full keyboard access.
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}
