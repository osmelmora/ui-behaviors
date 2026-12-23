use crate::common;

use std::fmt;

use common::drive::{FRAME, SHIFT, center, focus, focused, mounted, node, plain, rect, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, Tx, col, el, row, text};
use rune_ui_behaviors::{Layer, Panel, Select, Tabs, Window, lens, window};
use ui_behaviors::tabs::Activation;
use ui_behaviors::{Edge, Item, LayoutDirection, Orientation, Overlays, RowKind};

fn stop<S: 'static>(key: &'static str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(80.0, 24.0)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

fn with<S: 'static>(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    common::drive::key(rt, key, mods);
}

fn walk<S: 'static>(rt: &mut Runtime<S>, shift: bool, n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            with(rt, Key::Tab, if shift { SHIFT } else { Mods::default() });
            focused(rt)
        })
        .collect()
}

fn ax_click<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    rt.accessibility_action(key, Ak::Click, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn pointer_press<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn tab_nodes<S: 'static>(rt: &Runtime<S>, list: &str) -> Vec<Value> {
    node(rt, list)["children"]
        .as_array()
        .expect("the tablist has children")
        .to_vec()
}

fn selected<S: 'static>(rt: &Runtime<S>, list: &str) -> Vec<String> {
    tab_nodes(rt, list)
        .iter()
        .filter(|tab| states(tab).contains(&"selected"))
        .map(|tab| tab["name"].as_str().expect("a name").to_owned())
        .collect()
}

fn panels<S: 'static>(rt: &Runtime<S>) -> Vec<(String, String)> {
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        if v["role"] == "tab-panel" {
            out.push((
                v["key"].as_str().unwrap_or_default().to_owned(),
                v["name"].as_str().unwrap_or_default().to_owned(),
            ));
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

fn settle<S: 'static>(rt: &mut Runtime<S>) {
    for _ in 0..30 {
        rt.frame(FRAME);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Section {
    General,
    Privacy,
    Advanced,
    About,
}

impl fmt::Display for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

struct Page {
    id: Section,
    title: &'static str,
    locked: bool,
}

impl Item for Page {
    type Key = Section;
    fn key(&self) -> Section {
        self.id
    }
    fn label(&self) -> &str {
        self.title
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

struct Settings {
    pages: Vec<Page>,
    tabs: ui_behaviors::Tabs<Section>,
    notify: bool,
    changes: Vec<Section>,
}

fn settings_tabs() -> Tabs<Settings, Vec<Page>> {
    Tabs::new("settings", lens!(Settings => pages, tabs))
        .tab(|_, tab| text(tab.label.to_string()).size(80.0, 24.0))
        .on_change(|s: &mut Settings, section, _: &mut Tx| s.changes.push(section))
}

fn settings_view(s: &Settings, cx: &mut Cx<Settings>) -> El {
    let parts = settings_tabs().view(s, cx, "Settings", LayoutDirection::LeftToRight, |section| {
        match section {
            Section::General => Panel::Interactive(
                el().key("notify")
                    .role("checkbox")
                    .label("Notifications")
                    .size(120.0, 24.0)
                    .focusable(true)
                    .checked(s.notify)
                    .on_press(|s: &mut Settings| s.notify = !s.notify)
                    // Keeps it a Tab stop with Full Keyboard Access off.
                    .on_key(|_: &mut Settings, _: &KeyEvent, _: &mut Tx| false),
            ),
            Section::Privacy | Section::Advanced => Panel::Static(text("Nothing to set yet")),
            Section::About => Panel::Static(text("Version 1.0")),
        }
    });
    col()
        .child(stop::<Settings>("before"))
        .child(parts.list)
        .children(parts.panel)
        .child(stop::<Settings>("after"))
}

fn settings_state() -> Settings {
    let pages = [
        (Section::General, "General", false),
        (Section::Privacy, "Privacy", false),
        (Section::Advanced, "Advanced", true),
        (Section::About, "About", false),
    ]
    .map(|(id, title, locked)| Page { id, title, locked })
    .into();
    Settings {
        pages,
        tabs: ui_behaviors::Tabs::new(None),
        notify: false,
        changes: Vec::new(),
    }
}

fn settings() -> Runtime<Settings> {
    let mut rt = Runtime::new(
        settings_state(),
        settings_view,
        (420.0, 200.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt
}

#[test]
fn the_quickstart_checkbox_is_a_tab_stop_with_full_keyboard_access_on_or_off() {
    for full_keyboard_access in [true, false] {
        let mut rt = settings();
        rt.set_full_keyboard_access(full_keyboard_access);
        rt.frame(FRAME);
        focus(&mut rt, "before");
        assert_eq!(
            walk(&mut rt, false, 3),
            ["settings/tab/General(ring)", "notify(ring)", "after(ring)"],
            "Full Keyboard Access {full_keyboard_access}"
        );
    }
}

#[test]
fn without_full_keyboard_access_tab_skips_a_panel_control_with_no_key_handler() {
    fn view(s: &Settings, cx: &mut Cx<Settings>) -> El {
        let checkbox = el()
            .key("notify")
            .role("checkbox")
            .label("Notifications")
            .size(120.0, 24.0)
            .focusable(true);
        let parts = settings_tabs().view(s, cx, "Settings", LayoutDirection::LeftToRight, |_| {
            Panel::Interactive(checkbox)
        });
        col()
            .child(stop::<Settings>("before"))
            .child(parts.list)
            .children(parts.panel)
            .child(stop::<Settings>("after"))
    }
    let mut rt = Runtime::new(settings_state(), view, (420.0, 200.0), Env::default());
    rt.frame(0.0);
    rt.set_full_keyboard_access(false);
    rt.frame(FRAME);
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 2),
        ["settings/tab/General(ring)", "after(ring)"],
        "Rune keeps only inputs and controls with a key handler in the Tab order"
    );
}

#[test]
fn quickstart_arrows_select_enabled_tabs_and_focus_a_locked_one() {
    let mut rt = settings();
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "settings/tab/General(ring)");
    assert_eq!(walk(&mut rt, false, 1), ["notify(ring)"], "into the panel");
    assert_eq!(walk(&mut rt, true, 1), ["settings/tab/General(ring)"]);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "settings/tab/Advanced(ring)");
    assert_eq!(
        selected(&rt, "settings"),
        ["Privacy"],
        "the locked tab isn't"
    );
    plain(&mut rt, Key::Right);
    assert_eq!(selected(&rt, "settings"), ["About"]);
    assert_eq!(rt.state.changes, [Section::Privacy, Section::About]);
    assert_eq!(
        panels(&rt),
        [("settings/panel/About".to_owned(), "About".to_owned())]
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pane {
    Layout,
    Style,
}

impl fmt::Display for Pane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

struct PaneRow(Pane, &'static str);

impl Item for PaneRow {
    type Key = Pane;
    fn key(&self) -> Pane {
        self.0
    }
    fn label(&self) -> &str {
        self.1
    }
}

struct Font(&'static str);

impl Item for Font {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

struct Inspector {
    overlays: Overlays,
    panes: Vec<PaneRow>,
    pane: ui_behaviors::Tabs<Pane>,
    fonts: Vec<Font>,
    font: ui_behaviors::Select<&'static str>,
}

const WINDOW: Window<Inspector> = window!(Inspector => overlays);

fn panes() -> Tabs<Inspector, Vec<PaneRow>> {
    Tabs::new("inspector", lens!(Inspector => panes, pane))
        .tab(|_, tab| text(tab.label.to_string()).size(100.0, 24.0))
}

fn inspector_view(s: &Inspector, cx: &mut Cx<Inspector>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(true);
    let dir = layer.direction();
    let parts = panes().view(s, cx, "Inspector", dir, |pane| match pane {
        Pane::Layout => Panel::Static(text("Auto layout")),
        Pane::Style => Panel::Interactive(
            Select::new("font", WINDOW, lens!(Inspector => fonts, font))
                .view(s, cx, "Font", &mut layer),
        ),
    });
    let shortcut = el()
        .key("show-style")
        .role("button")
        .label("Show style")
        .focusable(true)
        .size(80.0, 24.0)
        .on_press(|s: &mut Inspector, tx: &mut Tx| {
            panes().select(s, Pane::Style, tx);
        });
    let page = col()
        .child(shortcut)
        .child(row().child(parts.list.w(110.0)).children(parts.panel));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()))
}

fn inspector() -> Runtime<Inspector> {
    let app = Inspector {
        overlays: Overlays::new(),
        panes: vec![
            PaneRow(Pane::Layout, "Layout"),
            PaneRow(Pane::Style, "Style"),
        ],
        pane: ui_behaviors::Tabs::new(Some(Pane::Layout))
            .with_activation(Activation::Manual)
            .with_orientation(Orientation::Vertical)
            .with_edge(Edge::Clamp),
        fonts: vec![Font("Inter"), Font("Mono")],
        font: ui_behaviors::Select::new(Some("Inter")),
    };
    let mut rt = Runtime::new(app, inspector_view, (420.0, 300.0), Env::default());
    rt.poll = Some(|s: &mut Inspector, now, tx| WINDOW.poll(s, now, tx));
    rt.frame(0.0);
    rt
}

#[test]
fn manual_vertical_tabs_in_a_layer_move_focus_only_until_enter() {
    let mut rt = inspector();
    focus(&mut rt, "inspector/tab/Layout");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Up);
    assert_eq!(
        focused(&rt),
        "inspector/tab/Layout(ring)",
        "across the axis, and clamped at the first tab"
    );
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "inspector/tab/Style(ring)");
    assert_eq!(
        selected(&rt, "inspector"),
        ["Layout"],
        "manual: Down only moves"
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(selected(&rt, "inspector"), ["Style"]);
    assert_eq!(
        walk(&mut rt, false, 1),
        ["font(ring)"],
        "Tab reaches the select inside the panel"
    );
}

#[test]
fn a_shortcut_selects_a_tab_and_leaves_focus_on_itself() {
    let mut rt = inspector();
    focus(&mut rt, "show-style");
    ax_click(&mut rt, "show-style");
    assert_eq!(selected(&rt, "inspector"), ["Style"]);
    assert_eq!(focused(&rt), "show-style(ring)");
}

#[test]
fn an_open_select_closes_when_its_panel_unmounts_and_stays_closed_when_it_returns() {
    let mut rt = inspector();
    ax_click(&mut rt, "show-style");
    focus(&mut rt, "font");
    plain(&mut rt, Key::Enter);
    assert!(mounted(&rt, "font-popup"), "Enter opened the select");
    rt.update(|s: &mut Inspector, tx: &mut Tx| {
        panes().select(s, Pane::Layout, tx);
    });
    settle(&mut rt);
    assert!(!mounted(&rt, "font-popup"));
    focus(&mut rt, "show-style");
    ax_click(&mut rt, "show-style");
    settle(&mut rt);
    assert!(
        !mounted(&rt, "font-popup"),
        "the select closed when its trigger left the view, so its return opens nothing"
    );
    assert_eq!(focused(&rt), "show-style(ring)", "and takes no focus");
    assert_eq!(selected(&rt, "inspector"), ["Style"]);
    focus(&mut rt, "font");
    plain(&mut rt, Key::Enter);
    assert!(mounted(&rt, "font-popup"), "Enter opens it again");
}

struct Tab {
    name: String,
    enabled: bool,
    kind: RowKind,
}

impl Item for Tab {
    type Key = String;
    fn key(&self) -> String {
        self.name.clone()
    }
    fn label(&self) -> &str {
        &self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Scroll {
    #[default]
    None,
    Strip,
    Nested,
    PageOnly,
}

#[derive(Clone, Copy, Default)]
struct Config {
    activation: Activation,
    orientation: Orientation,
    rtl: bool,
    clamp: bool,
    scroll: Scroll,
    page_filler_above: f32,
    default_button: bool,
}

struct App {
    tabs: Vec<Tab>,
    state: ui_behaviors::Tabs<String>,
    config: Config,
    changes: Vec<String>,
    default_presses: usize,
    app_keys: Vec<String>,
}

fn strip() -> Tabs<App, Vec<Tab>> {
    Tabs::new("tabs", lens!(App => tabs, state))
        .tab(|_, tab| text(tab.label.to_string()).size(60.0, 24.0))
        .on_change(|s: &mut App, key, _: &mut Tx| s.changes.push(key))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dir = match s.config.rtl {
        true => LayoutDirection::RightToLeft,
        false => LayoutDirection::LeftToRight,
    };
    let parts = strip().view(s, cx, "Sections", dir, |tab| match tab.as_str() {
        "Gamma" => Panel::Interactive(stop::<App>("in-gamma")),
        other => Panel::Static(text(format!("{other} content"))),
    });
    let vertical = s.config.orientation == Orientation::Vertical;
    let list = match (s.config.scroll, vertical) {
        (Scroll::None | Scroll::PageOnly, _) => parts.list,
        (_, false) => parts.list.w(200.0).h(24.0).scroll_x(),
        (_, true) => parts.list.w(60.0).h(96.0).scroll(ScrollSpec {
            stick_bottom: false,
        }),
    };
    let body = if vertical { row() } else { col() };
    let mut after = stop::<App>("after");
    if s.config.default_button {
        after = after
            .default_button()
            .on_press(|s: &mut App| s.default_presses += 1);
    }
    let shortcut = el()
        .key("shortcut")
        .role("button")
        .label("Show the last tab")
        .size(80.0, 24.0)
        .on_press(|s: &mut App, tx: &mut Tx| {
            let last = s.tabs.last().map(|t| t.name.clone()).unwrap_or_default();
            strip().select(s, last, tx);
        });
    let page = col()
        .child(stop::<App>("before"))
        .child(body.child(list).children(parts.panel))
        .child(after)
        .child(shortcut)
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?} {:?}", ev.mods, ev.key));
            false
        });
    match s.config.scroll {
        Scroll::Nested | Scroll::PageOnly => col()
            .key("page")
            .w(400.0)
            .h(300.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(el().size(10.0, s.config.page_filler_above))
            .child(page.child(el().size(10.0, 900.0))),
        Scroll::None | Scroll::Strip => page,
    }
}

fn four_tabs_beta_disabled() -> Vec<Tab> {
    ["Alpha", "Beta", "Gamma", "Delta"]
        .map(|name| Tab {
            name: name.to_owned(),
            enabled: name != "Beta",
            kind: RowKind::Choice,
        })
        .into()
}

fn app(tabs: Vec<Tab>, picked: Option<&str>, config: Config) -> Runtime<App> {
    let edge = if config.clamp {
        Edge::Clamp
    } else {
        Edge::Wrap
    };
    let app = App {
        tabs,
        state: ui_behaviors::Tabs::new(picked.map(str::to_owned))
            .with_activation(config.activation)
            .with_orientation(config.orientation)
            .with_edge(edge),
        config,
        changes: Vec::new(),
        default_presses: 0,
        app_keys: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt
}

fn four(config: Config) -> Runtime<App> {
    app(four_tabs_beta_disabled(), None, config)
}

fn numbered(n: usize) -> Vec<Tab> {
    (0..n)
        .map(|i| Tab {
            name: format!("Tab{i:02}"),
            enabled: true,
            kind: RowKind::Choice,
        })
        .collect()
}

fn twelve(config: Config) -> Runtime<App> {
    app(numbered(12), None, config)
}

fn tab_from_before(rt: &mut Runtime<App>) {
    focus(rt, "before");
    plain(rt, Key::Tab);
}

fn manual() -> Config {
    Config {
        activation: Activation::Manual,
        ..Config::default()
    }
}

fn vertical() -> Config {
    Config {
        orientation: Orientation::Vertical,
        ..Config::default()
    }
}

#[test]
fn the_tree_has_a_named_tablist_positioned_tabs_and_one_named_panel() {
    let rt = four(Config::default());
    let list = node(&rt, "tabs");
    assert_eq!(list["role"], "tab-list");
    assert_eq!(list["name"], "Sections");
    assert_eq!(list["setSize"], 4);
    let tabs = tab_nodes(&rt, "tabs");
    let names: Vec<_> = tabs.iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names, ["Alpha", "Beta", "Gamma", "Delta"]);
    for (i, tab) in tabs.iter().enumerate() {
        assert_eq!(tab["role"], "tab");
        assert_eq!(tab["position"], i + 1);
        let state = if i == 0 { "selected" } else { "unselected" };
        assert!(states(tab).contains(&state), "{} {state}", tab["name"]);
    }
    assert!(states(&tabs[1]).contains(&"disabled"));
    assert_eq!(
        panels(&rt),
        [("tabs/panel/Alpha".to_owned(), "Alpha".to_owned())]
    );
}

#[test]
fn one_panel_keyed_per_tab_follows_the_selection() {
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(selected(&rt, "tabs"), ["Gamma"]);
    assert_eq!(
        panels(&rt),
        [("tabs/panel/Gamma".to_owned(), "Gamma".to_owned())]
    );
    assert!(!mounted(&rt, "tabs/panel/Alpha"));
}

#[test]
fn on_change_fires_once_per_user_change_and_never_for_an_app_selection() {
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    ax_click(&mut rt, "shortcut");
    assert_eq!(selected(&rt, "tabs"), ["Delta"]);
    assert!(rt.state.changes.is_empty(), "the app's own selection");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Beta(ring)");
    assert_eq!(selected(&rt, "tabs"), ["Delta"], "Beta is disabled");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Text(" ".into()));
    pointer_press(&mut rt, "tabs/tab/Delta");
    pointer_press(&mut rt, "tabs/tab/Delta");
    assert_eq!(selected(&rt, "tabs"), ["Delta"]);
    assert_eq!(
        rt.state.changes,
        ["Gamma", "Delta"],
        "Space on the selected tab and a second press change nothing"
    );
}

#[test]
fn a_pointer_press_selects_an_enabled_tab_and_focuses_it() {
    let mut rt = four(manual());
    pointer_press(&mut rt, "tabs/tab/Gamma");
    assert_eq!(selected(&rt, "tabs"), ["Gamma"]);
    assert_eq!(focused(&rt), "tabs/tab/Gamma");
    assert_eq!(rt.state.changes, ["Gamma"]);
}

#[test]
fn enter_and_space_select_once_and_never_press_the_default_button() {
    let mut rt = four(Config {
        default_button: true,
        ..manual()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Enter);
    assert_eq!(selected(&rt, "tabs"), ["Gamma"]);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Text(" ".into()));
    assert_eq!(selected(&rt, "tabs"), ["Delta"]);
    plain(&mut rt, Key::Text(" ".into()));
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.changes, ["Gamma", "Delta"], "once each");
    assert_eq!(rt.state.default_presses, 0);

    let mut rt = four(Config {
        default_button: true,
        ..Config::default()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.changes.is_empty(), "automatic: already selected");
    assert_eq!(rt.state.default_presses, 0);
}

#[test]
fn a_disabled_tab_takes_arrow_focus_and_an_assistive_click_selects_nothing() {
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Beta(ring)");
    ax_click(&mut rt, "tabs/tab/Beta");
    assert_eq!(selected(&rt, "tabs"), ["Alpha"]);
    assert!(rt.state.changes.is_empty());
}

#[test]
fn a_pointer_press_on_a_disabled_tab_keeps_focus_and_selects_nothing() {
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    pointer_press(&mut rt, "tabs/tab/Beta");
    assert_eq!(focused(&rt), "tabs/tab/Alpha");
    assert_eq!(selected(&rt, "tabs"), ["Alpha"]);
    assert!(rt.state.changes.is_empty());
}

#[test]
fn right_to_left_lays_the_strip_out_backwards_and_left_goes_on() {
    let mut rt = four(Config {
        rtl: true,
        ..Config::default()
    });
    assert!(rect(&rt, "tabs/tab/Beta")[0] < rect(&rt, "tabs/tab/Alpha")[0]);
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "tabs/tab/Beta(ring)");
    plain(&mut rt, Key::Left);
    assert_eq!(selected(&rt, "tabs"), ["Gamma"]);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Beta(ring)");
}

#[test]
fn a_clamped_strip_stops_at_its_ends_and_home_and_end_still_jump() {
    let mut rt = four(Config {
        clamp: true,
        ..Config::default()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)");
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "tabs/tab/Delta(ring)");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Delta(ring)");
    plain(&mut rt, Key::Home);
    assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)");
}

#[test]
fn typed_text_and_cross_axis_arrows_are_consumed_and_change_nothing() {
    for (config, across) in [
        (Config::default(), [Key::Up, Key::Down]),
        (vertical(), [Key::Left, Key::Right]),
    ] {
        let mut rt = four(config);
        tab_from_before(&mut rt);
        rt.state.app_keys.clear();
        for key in [Key::Text("g".into()), across[0].clone(), across[1].clone()] {
            plain(&mut rt, key);
            assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)");
        }
        assert_eq!(selected(&rt, "tabs"), ["Alpha"]);
        assert!(rt.state.app_keys.is_empty(), "{:?}", rt.state.app_keys);
    }
}

#[test]
fn keys_with_a_modifier_and_the_page_keys_reach_the_app_untouched() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    for (key, mods) in [
        (Key::Text("G".into()), SHIFT),
        (Key::Text(" ".into()), SHIFT),
        (Key::Right, SHIFT),
        (Key::Right, alt),
        (Key::Right, cmd),
        (Key::Right, ctrl),
        (Key::End, SHIFT),
        (Key::PageDown, Mods::default()),
    ] {
        rt.state.app_keys.clear();
        with(&mut rt, key.clone(), mods);
        assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)", "{mods:?} {key:?}");
        assert_eq!(rt.state.app_keys.len(), 1, "the app got {mods:?} {key:?}");
    }
    assert_eq!(selected(&rt, "tabs"), ["Alpha"]);
    assert!(rt.state.changes.is_empty());
}

#[test]
fn tab_reaches_a_static_panel_or_its_first_control_and_shift_tab_returns() {
    let mut rt = four(Config::default());
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 3),
        [
            "tabs/tab/Alpha(ring)",
            "tabs/panel/Alpha(ring)",
            "after(ring)"
        ]
    );
    assert_eq!(
        walk(&mut rt, true, 2),
        ["tabs/panel/Alpha(ring)", "tabs/tab/Alpha(ring)"]
    );

    let mut rt = app(four_tabs_beta_disabled(), Some("Gamma"), Config::default());
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 2),
        ["tabs/tab/Gamma(ring)", "in-gamma(ring)"]
    );
    assert_eq!(walk(&mut rt, true, 1), ["tabs/tab/Gamma(ring)"]);
}

#[test]
fn shift_tab_returns_to_the_selected_tab_not_the_one_last_focused() {
    let mut rt = four(manual());
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Gamma(ring)");
    assert_eq!(walk(&mut rt, false, 1), ["tabs/panel/Alpha(ring)"]);
    assert_eq!(walk(&mut rt, true, 1), ["tabs/tab/Alpha(ring)"]);
}

#[test]
fn without_full_keyboard_access_the_tabs_and_a_static_panel_stay_reachable() {
    let mut rt = four(Config::default());
    rt.set_full_keyboard_access(false);
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 3),
        [
            "tabs/tab/Alpha(ring)",
            "tabs/panel/Alpha(ring)",
            "after(ring)"
        ]
    );

    let mut rt = app(four_tabs_beta_disabled(), Some("Gamma"), Config::default());
    rt.set_full_keyboard_access(false);
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 2),
        ["tabs/tab/Gamma(ring)", "in-gamma(ring)"]
    );
}

fn across_the_page_fold() -> Config {
    Config {
        orientation: Orientation::Vertical,
        scroll: Scroll::Nested,
        page_filler_above: 220.0,
        ..Config::default()
    }
}

fn scrolling() -> [(&'static str, Config); 4] {
    let strip = Config {
        scroll: Scroll::Strip,
        ..Config::default()
    };
    [
        ("horizontal", strip),
        (
            "vertical",
            Config {
                orientation: Orientation::Vertical,
                ..strip
            },
        ),
        (
            "nested",
            Config {
                scroll: Scroll::Nested,
                ..Config::default()
            },
        ),
        ("vertical, across the page fold", across_the_page_fold()),
    ]
}

#[test]
fn an_app_selection_reveals_its_tab_in_the_strip_and_moves_no_focus() {
    for (case, config) in scrolling() {
        let mut rt = twelve(config);
        let viewport = rect(&rt, "tabs");
        assert!(
            !inside(viewport, rect(&rt, "tabs/tab/Tab11")),
            "{case}: starts out of view"
        );
        focus(&mut rt, "before");
        ax_click(&mut rt, "shortcut");
        settle(&mut rt);
        assert_eq!(selected(&rt, "tabs"), ["Tab11"], "{case}");
        assert!(
            inside(rect(&rt, "tabs"), rect(&rt, "tabs/tab/Tab11")),
            "{case}: revealed"
        );
        assert_eq!(rect(&rt, "tabs"), viewport, "{case}: the page stays put");
        assert_eq!(focused(&rt), "before(ring)", "{case}");
        assert!(rt.state.changes.is_empty(), "{case}");
    }
}

#[test]
fn a_keyboard_move_in_a_strip_across_the_page_fold_reveals_the_tab_in_the_page() {
    let mut rt = twelve(across_the_page_fold());
    let page = rect(&rt, "page");
    tab_from_before(&mut rt);
    settle(&mut rt);
    for _ in 0..3 {
        plain(&mut rt, Key::Down);
        settle(&mut rt);
    }
    assert_eq!(focused(&rt), "tabs/tab/Tab03(ring)");
    assert!(
        inside(page, rect(&rt, "tabs/tab/Tab03")),
        "the focused tab shows in the page, not only in the strip"
    );
}

#[test]
fn a_keyboard_move_in_a_tall_strip_that_does_not_scroll_moves_the_page_only_to_reveal_the_tab() {
    let config = Config {
        orientation: Orientation::Vertical,
        scroll: Scroll::PageOnly,
        page_filler_above: 100.0,
        ..Config::default()
    };
    let mut rt = app(numbered(30), None, config);
    let (page, strip) = (rect(&rt, "page"), rect(&rt, "tabs"));
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "tabs/tab/Tab01(ring)");
    assert_eq!(
        rect(&rt, "tabs"),
        strip,
        "the tab showed, so the page stays put"
    );
    for _ in 0..8 {
        plain(&mut rt, Key::Down);
    }
    settle(&mut rt);
    assert_eq!(focused(&rt), "tabs/tab/Tab09(ring)");
    assert!(inside(page, rect(&rt, "tabs/tab/Tab09")));
}

#[test]
fn a_keyboard_move_reveals_the_tab_it_lands_on() {
    for (case, config) in scrolling() {
        let mut rt = twelve(config);
        tab_from_before(&mut rt);
        plain(&mut rt, Key::End);
        settle(&mut rt);
        assert_eq!(focused(&rt), "tabs/tab/Tab11(ring)", "{case}");
        assert!(
            inside(rect(&rt, "tabs"), rect(&rt, "tabs/tab/Tab11")),
            "{case}: End revealed the last tab"
        );
        plain(&mut rt, Key::Home);
        settle(&mut rt);
        assert!(
            inside(rect(&rt, "tabs"), rect(&rt, "tabs/tab/Tab00")),
            "{case}: Home revealed the first tab"
        );
    }
}

#[test]
fn with_no_enabled_tab_no_panel_mounts_and_the_tabs_still_take_focus() {
    let disabled = |name: &str| Tab {
        name: name.to_owned(),
        enabled: false,
        kind: RowKind::Choice,
    };
    let mut rt = app(
        vec![disabled("Alpha"), disabled("Beta")],
        None,
        Config::default(),
    );
    assert!(panels(&rt).is_empty());
    assert!(selected(&rt, "tabs").is_empty());
    tab_from_before(&mut rt);
    assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Beta(ring)");
    assert!(selected(&rt, "tabs").is_empty());
}

#[test]
fn removing_the_selected_tab_falls_back_to_the_first_enabled_one_without_a_change() {
    let mut rt = four(Config::default());
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.changes, ["Gamma"]);
    rt.update(|s: &mut App, _: &mut Tx| s.tabs.retain(|t| t.name != "Gamma"));
    rt.frame(FRAME);
    assert_eq!(selected(&rt, "tabs"), ["Alpha"]);
    assert_eq!(
        panels(&rt),
        [("tabs/panel/Alpha".to_owned(), "Alpha".to_owned())]
    );
    assert_eq!(
        rt.state.changes,
        ["Gamma"],
        "the app removed it: no on_change"
    );
}

#[test]
fn arrows_pass_over_a_separator_row_and_never_select_it() {
    let tabs = [
        ("Alpha", RowKind::Choice),
        ("Rule", RowKind::Separator),
        ("Gamma", RowKind::Choice),
    ]
    .map(|(name, kind)| Tab {
        name: name.to_owned(),
        enabled: true,
        kind,
    })
    .into();
    let mut rt = app(tabs, Some("Rule"), Config::default());
    assert_eq!(
        selected(&rt, "tabs"),
        ["Alpha"],
        "a separator is never the selected tab"
    );
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "tabs/tab/Gamma(ring)");
    assert_eq!(selected(&rt, "tabs"), ["Gamma"]);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "tabs/tab/Alpha(ring)");
}
