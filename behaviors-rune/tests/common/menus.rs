//! An app with a menu button and a context menu over one tree of commands, for the submenu
//! and context menu tests.

use std::cell::Cell;

use behaviors::menu::{Invocation, ItemKind};
use behaviors::{Item, Menu, MenuItem, Overlays};
use behaviors_rune::{
    ContextMenu, Dialog, Layer, MenuButton, MenuItemView, Popover, Window, lens, window,
};
use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, row, text};

use super::drive::button;

pub const WINDOW: Window<App> = window!(App => overlays);
pub const SIZE: (f32, f32) = (640.0, 400.0);
/// The key prefix of the mark the fixture's item renderer puts in each active item.
pub const ACTIVE: &str = "active/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Sort,
}

pub struct Entry {
    pub name: &'static str,
    pub kind: ItemKind<Group>,
    pub enabled: bool,
    pub sub: Vec<Entry>,
}

impl Item for Entry {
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

impl MenuItem for Entry {
    type Group = Group;
    fn kind(&self) -> ItemKind<Group> {
        self.kind.clone()
    }
    fn submenu(&self) -> Option<&Vec<Entry>> {
        Some(&self.sub)
    }
}

/// A row from its name: `!` first disables it, and rows given under it make it a submenu.
pub fn entry(name: &'static str, sub: Vec<Entry>) -> Entry {
    let (name, enabled) = match name.strip_prefix('!') {
        Some(name) => (name, false),
        None => (name, true),
    };
    let kind = match name {
        _ if !sub.is_empty() => ItemKind::Submenu,
        "Wrap" => ItemKind::Checkbox,
        "Name" | "Size" => ItemKind::Radio { group: Group::Sort },
        _ => ItemKind::Action,
    };
    Entry {
        name,
        kind,
        enabled,
        sub,
    }
}

pub fn leaf(name: &'static str) -> Entry {
    entry(name, Vec::new())
}

/// ```text
/// New
/// Share   > !Chat  Mail  More > Wrap  Name  Size  Deep > Leaf
/// Export  > PDF  PNG
/// !Locked > Never
/// Empty   > !Gone  !Lost
/// Quit
/// ```
pub fn entries() -> Vec<Entry> {
    let deep = entry("Deep", vec![leaf("Leaf")]);
    let more = entry("More", vec![leaf("Wrap"), leaf("Name"), leaf("Size"), deep]);
    vec![
        leaf("New"),
        entry("Share", vec![leaf("!Chat"), leaf("Mail"), more]),
        entry("Export", vec![leaf("PDF"), leaf("PNG")]),
        entry("!Locked", vec![leaf("Never")]),
        entry("Empty", vec![leaf("!Gone"), leaf("!Lost")]),
        leaf("Quit"),
    ]
}

pub struct App {
    pub overlays: Overlays,
    pub entries: Vec<Entry>,
    pub edit: Menu<&'static str, Group>,
    pub rtl: bool,
    /// The menu button sits in a non-modal popover's content.
    pub in_popover: bool,
    /// Empty space before the menu button, to push it toward the window's far edge.
    pub indent: f32,
    /// Leave the item renderer at its default.
    pub default_item: bool,
    /// The context menu's state. It is over the same commands as the menu button.
    pub files: Menu<&'static str, Group>,
    /// Where the context menu's area is built, if anywhere.
    pub area: Option<AreaIn>,
    /// An activation asks for focus on the element with this key.
    pub invoke_focuses: Option<&'static str>,
    /// Presses the page's `outside` button took.
    pub outside: usize,
    /// The context menu keeps Rune's default motion.
    pub animated: bool,
    pub log: Vec<String>,
    pub views: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaIn {
    Page,
    /// The content of the dialog `settings`.
    Dialog,
}

impl Default for App {
    fn default() -> Self {
        App {
            overlays: Overlays::new(),
            entries: entries(),
            edit: Menu::new(),
            rtl: false,
            in_popover: false,
            indent: 0.0,
            default_item: false,
            files: Menu::new(),
            area: None,
            invoke_focuses: None,
            outside: 0,
            animated: false,
            log: Vec::new(),
            views: Cell::new(0),
        }
    }
}

fn item(_: &App, item: &MenuItemView<'_, &'static str, Group>) -> El {
    let label = row().size(120.0, 24.0).child(text(item.label.to_string()));
    if !item.active {
        return label;
    }
    label.child(
        el().key(format!("{ACTIVE}{}", item.key))
            .size(0.0, 0.0)
            .transition(Transition::none()),
    )
}

fn invoked(s: &mut App, invocation: Invocation<&'static str, Group>, tx: &mut Tx) {
    let (Invocation::Action(key)
    | Invocation::Checkbox { key, .. }
    | Invocation::Radio { key, .. }) = invocation;
    s.log.push(key.to_owned());
    if let Some(key) = s.invoke_focuses {
        tx.focus(key, true);
    }
}

pub fn edit(s: &App) -> MenuButton<App, Vec<Entry>> {
    let menu = MenuButton::new("edit", WINDOW, lens!(App => entries, edit))
        .trigger(|_, t| text(t.name.to_owned()).size(120.0, 24.0))
        .surface(|_| col().w(128.0).padding(4.0))
        .transition(Transition::none())
        .on_invoke(invoked);
    match s.default_item {
        true => menu,
        false => menu.item(item),
    }
}

pub fn files() -> ContextMenu<App, Vec<Entry>> {
    ContextMenu::new("files", WINDOW, lens!(App => entries, files))
        .surface(|_| col().w(128.0).padding(4.0))
        .item(item)
        .on_invoke(invoked)
}

/// The context menu's area: 300 by 120, with two buttons at its top and room below them.
fn area(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    let area = col()
        .size(300.0, 120.0)
        .child(button("first"))
        .child(button("second"));
    let menu = match s.animated {
        true => files(),
        false => files().transition(Transition::none()),
    };
    menu.view(s, cx, "File actions", area, layer)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.views.set(s.views.get() + 1);
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let menu = if s.in_popover {
        Popover::new("tools", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(160.0, 60.0))
            .view(s, cx, "Tools", &mut layer, |s, cx, inside| {
                col().child(edit(s).view(s, cx, "Edit", inside))
            })
    } else {
        edit(s).view(s, cx, "Edit", &mut layer)
    };
    let outside = button("outside")
        .label(s.outside.to_string())
        .on_press(|s: &mut App| s.outside += 1);
    let log = el()
        .key("log")
        .role("status")
        .label(s.log.join("\n"))
        .size(300.0, 24.0);
    let page = col()
        .child(button("before"))
        .child(row().child(el().size(s.indent, 24.0)).child(menu))
        .child(button("after"))
        .child(outside);
    let page = match s.area {
        None => page,
        Some(AreaIn::Page) => {
            let off_the_windows_edge = el().size(20.0, 1.0);
            page.child(
                row()
                    .child(off_the_windows_edge)
                    .child(area(s, cx, &mut layer)),
            )
        }
        Some(AreaIn::Dialog) => page.child(
            Dialog::new("settings", WINDOW)
                .transition(Transition::none())
                .surface(|_| col().size(340.0, 200.0))
                .view(s, cx, "Settings", &mut layer, |s, cx, inside| {
                    col()
                        .child(inside.title(text("Settings")))
                        .child(area(s, cx, inside))
                }),
        ),
    };
    layer
        .mount(page.child(log))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, SIZE, Env::default());
    rt.set_full_keyboard_access(true);
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.frame(0.0);
    rt
}
