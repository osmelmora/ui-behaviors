use std::cell::Cell;

use rune::{Align, Cx, El, Env, Runtime, ScrollSpec, Side, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::{
    ContextMenu, Dialog, Layer, MenuButton, MenuItemView, Popover, Window, lens, window,
};
use ui_behaviors::menu::{Invocation, ItemKind};
use ui_behaviors::{Item, Menu, MenuItem, Overlays};

use super::drive::button;

pub const WINDOW: Window<App> = window!(App => overlays);
pub const SIZE: (f32, f32) = (640.0, 400.0);
pub const ACTIVE_MARK_PREFIX: &str = "active/";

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

pub fn entry(name: &'static str, sub: Vec<Entry>) -> Entry {
    let kind = match name {
        _ if !sub.is_empty() => ItemKind::Submenu,
        "Wrap" => ItemKind::Checkbox,
        "Name" | "Size" => ItemKind::Radio { group: Group::Sort },
        _ => ItemKind::Action,
    };
    Entry {
        name,
        kind,
        enabled: true,
        sub,
    }
}

pub fn disabled(entry: Entry) -> Entry {
    Entry {
        enabled: false,
        ..entry
    }
}

pub fn leaf(name: &'static str) -> Entry {
    entry(name, Vec::new())
}

pub fn forty_rows() -> Vec<Entry> {
    (0..40)
        .map(|i| leaf(Box::leak(format!("Row {i}").into_boxed_str())))
        .collect()
}

pub fn entries() -> Vec<Entry> {
    let deep = entry("Deep", vec![leaf("Leaf")]);
    let more = entry("More", vec![leaf("Wrap"), leaf("Name"), leaf("Size"), deep]);
    vec![
        leaf("New"),
        entry("Share", vec![disabled(leaf("Chat")), leaf("Mail"), more]),
        entry("Export", vec![leaf("PDF"), leaf("PNG")]),
        disabled(entry("Locked", vec![leaf("Never")])),
        entry(
            "Empty",
            vec![disabled(leaf("Gone")), disabled(leaf("Lost"))],
        ),
        leaf("Quit"),
    ]
}

pub struct App {
    pub overlays: Overlays,
    pub entries: Vec<Entry>,
    pub menu_button: Menu<&'static str, Group>,
    pub rtl: bool,
    pub in_popover: bool,
    pub indent: f32,
    pub default_item: bool,
    pub context_menu: Menu<&'static str, Group>,
    pub context_menu_width: f32,
    pub context_menu_padding: f32,
    pub context_menu_side: Side,
    pub area: Option<AreaIn>,
    pub invoke_focuses: Option<&'static str>,
    pub outside_presses: usize,
    pub animated: bool,
    pub log: Vec<String>,
    pub views: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaIn {
    Page,
    Dialog,
    /// The scroll view `scroller`, 200 points tall, with 150 points above the area and 400
    /// below it.
    Scroller,
    /// The area is the whole page.
    WholeWindow,
    /// The scroll view `viewport`, 48 points tall, around the 120-point area.
    ScrollViewShorterThanTheArea,
    /// The area is itself a scroll view 48 points tall, around 120 points of content.
    ItselfAScrollView,
}

impl Default for App {
    fn default() -> Self {
        App {
            overlays: Overlays::new(),
            entries: entries(),
            menu_button: Menu::new(),
            rtl: false,
            in_popover: false,
            indent: 0.0,
            default_item: false,
            context_menu: Menu::new(),
            context_menu_width: 128.0,
            context_menu_padding: 4.0,
            context_menu_side: Side::Bottom,
            area: None,
            invoke_focuses: None,
            outside_presses: 0,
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
        el().key(format!("{ACTIVE_MARK_PREFIX}{}", item.key))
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
    let menu = MenuButton::new("edit", WINDOW, lens!(App => entries, menu_button))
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
    ContextMenu::new("files", WINDOW, lens!(App => entries, context_menu))
        .surface(|s: &App| {
            col()
                .w(s.context_menu_width)
                .padding(s.context_menu_padding)
        })
        .item(item)
        .on_invoke(invoked)
}

const AREA: (f32, f32) = (300.0, 120.0);

fn area(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    let content = col()
        .size(AREA.0, AREA.1)
        .child(button("first"))
        .child(button("second"));
    let area = match s.area {
        Some(AreaIn::WholeWindow) => content.size(SIZE.0, SIZE.1),
        Some(AreaIn::ItselfAScrollView) => scroll_view(AREA.0, 48.0).child(content),
        _ => content,
    };
    let menu = files().placement(s.context_menu_side, Align::Start);
    let menu = match s.animated {
        true => menu,
        false => menu.transition(Transition::none()),
    };
    menu.view(s, cx, "File actions", area, layer)
}

fn scroll_view(w: f32, h: f32) -> El {
    col().size(w, h).scroll(ScrollSpec {
        stick_bottom: false,
    })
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
        .label(s.outside_presses.to_string())
        .on_press(|s: &mut App| s.outside_presses += 1);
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
        Some(AreaIn::Scroller) => {
            let off_the_windows_edge = el().size(20.0, 1.0);
            let scroller = scroll_view(400.0, 200.0)
                .key("scroller")
                .child(el().size(10.0, 150.0))
                .child(area(s, cx, &mut layer))
                .child(el().size(10.0, 400.0));
            page.child(row().child(off_the_windows_edge).child(scroller))
        }
        Some(AreaIn::WholeWindow) => col().child(area(s, cx, &mut layer)),
        Some(AreaIn::ScrollViewShorterThanTheArea) => page.child(
            scroll_view(AREA.0, 48.0)
                .key("viewport")
                .child(area(s, cx, &mut layer)),
        ),
        Some(AreaIn::ItselfAScrollView) => page.child(area(s, cx, &mut layer)),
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
    runtime_sized(app, SIZE)
}

pub fn runtime_sized(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, size, Env::default());
    rt.set_full_keyboard_access(true);
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.frame(0.0);
    rt
}
