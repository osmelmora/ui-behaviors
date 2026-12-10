use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::{Layer, MenuItemView, Menubar, MenubarItemView, Window, lens, window};
use ui_behaviors::menu::{Invocation, ItemKind};
use ui_behaviors::menubar::Input;
use ui_behaviors::popup::Popup;
use ui_behaviors::{Edge, Item, MenuItem, Menubar as State, Orientation, Overlays};

use super::drive::button;

pub const WINDOW: Window<App> = window!(App => overlays);
pub const SIZE: (f32, f32) = (640.0, 400.0);
pub const ITEM: (f32, f32) = (80.0, 24.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Profile,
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

pub fn leaf(name: &'static str) -> Entry {
    Entry {
        name,
        kind: ItemKind::Action,
        enabled: true,
        sub: Vec::new(),
    }
}

pub fn menu(name: &'static str, sub: Vec<Entry>) -> Entry {
    Entry {
        kind: ItemKind::Submenu,
        sub,
        ..leaf(name)
    }
}

pub fn disabled(entry: Entry) -> Entry {
    Entry {
        enabled: false,
        ..entry
    }
}

fn kind(entry: Entry, kind: ItemKind<Group>) -> Entry {
    Entry { kind, ..entry }
}

pub fn bar() -> Vec<Entry> {
    let profile = ItemKind::Radio {
        group: Group::Profile,
    };
    vec![
        menu(
            "File",
            vec![
                leaf("New Tab"),
                leaf("New Window"),
                menu("Share", vec![leaf("Email link"), leaf("Messages")]),
                leaf("Print…"),
            ],
        ),
        menu(
            "Edit",
            vec![leaf("Undo"), disabled(leaf("Redo")), leaf("Cut")],
        ),
        menu(
            "View",
            vec![
                leaf("Show bookmarks"),
                kind(leaf("Show full URLs"), ItemKind::Checkbox),
            ],
        ),
        menu(
            "Profiles",
            vec![
                kind(leaf("Hollis"), profile.clone()),
                kind(leaf("Inès"), profile.clone()),
                kind(leaf("Kofi"), profile),
            ],
        ),
        disabled(menu("Help", vec![leaf("About")])),
    ]
}

pub struct App {
    pub overlays: Overlays,
    pub rows: Vec<Entry>,
    pub menubar: State<&'static str, Group>,
    pub rtl: bool,
    pub log: Vec<String>,
    pub outside_presses: usize,
    pub spare: bool,
    /// Shows a control of the app's keyed `editor/toolbar/format`, under the bar's scope.
    pub toolbar: bool,
    /// The clock and focus the last `on_invoke` read from its `Tx`.
    pub invoked_with: Option<(f64, Option<String>)>,
}

impl App {
    pub fn new(menubar: State<&'static str, Group>) -> Self {
        let mut app = App {
            overlays: Overlays::new(),
            rows: bar(),
            menubar,
            rtl: false,
            log: Vec::new(),
            outside_presses: 0,
            spare: false,
            toolbar: false,
            invoked_with: None,
        };
        let mut popup = Popup::new(State::<&'static str, Group>::policy());
        let set = Input::SetRadio { key: "Inès" };
        let _ = app.menubar.apply(&app.rows, &mut popup, set);
        app
    }
}

impl Default for App {
    fn default() -> Self {
        App::new(State::new())
    }
}

pub fn vertical() -> State<&'static str, Group> {
    State::new().with_orientation(Orientation::Vertical)
}

pub fn clamped() -> State<&'static str, Group> {
    State::new().with_edge(Edge::Clamp)
}

fn bar_item(_: &App, item: &MenubarItemView<'_, &'static str>) -> El {
    row()
        .size(ITEM.0, ITEM.1)
        .child(text(item.label.to_string()))
}

fn menu_item(_: &App, item: &MenuItemView<'_, &'static str, Group>) -> El {
    row().size(150.0, 24.0).child(text(item.label.to_string()))
}

fn invoked(s: &mut App, invocation: Invocation<&'static str, Group>, tx: &mut Tx) {
    let (Invocation::Action(key)
    | Invocation::Checkbox { key, .. }
    | Invocation::Radio { key, .. }) = invocation;
    s.log.push(key.to_owned());
    s.invoked_with = Some((tx.clock(), tx.focused().map(str::to_owned)));
}

pub fn editor() -> Menubar<App, Vec<Entry>> {
    Menubar::new("editor", WINDOW, lens!(App => rows, menubar))
        .item(bar_item)
        .surface(|_| col().w(160.0).padding(4.0))
        .menu_item(menu_item)
        .transition(Transition::none())
        .on_invoke(invoked)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let bar = editor().view(s, cx, "Editor", &mut layer);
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
        .child(bar)
        .child(button("after"))
        .child(el().size(10.0, 180.0))
        .child(outside)
        .child(log)
        .children(s.spare.then(|| button("spare")))
        .children(s.toolbar.then(|| button("editor/toolbar/format")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, SIZE, Env::default());
    rt.set_full_keyboard_access(true);
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.frame(0.0);
    rt
}
