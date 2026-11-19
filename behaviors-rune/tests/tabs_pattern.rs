use behaviors::tabs::Activation;
use behaviors::{Edge, Item, LayoutDirection, Orientation};
use behaviors_rune::testing::{
    AppSelect, ExpectedActivation, ExpectedEdge, ExpectedOrientation, ExpectedPanel, ExpectedTab,
    MissingSemantics, Pattern, PatternError, TabsPattern, check_pattern,
};
use behaviors_rune::{Panel, Tabs, lens};
use rune::{Cx, El, Env, KeyEvent, Runtime, ScrollSpec, Tx, col, el, row, text};

#[derive(Clone, Copy)]
enum PanelKind {
    Text,
    Button(&'static str),
}

struct Spec {
    name: &'static str,
    enabled: bool,
    panel: PanelKind,
}

const FOUR_TABS: [Spec; 4] = [
    Spec {
        name: "Alpha",
        enabled: true,
        panel: PanelKind::Text,
    },
    Spec {
        name: "Beta",
        enabled: false,
        panel: PanelKind::Text,
    },
    Spec {
        name: "Gamma",
        enabled: true,
        panel: PanelKind::Button("in-gamma"),
    },
    Spec {
        name: "Delta",
        enabled: true,
        panel: PanelKind::Text,
    },
];

fn panel_kind(tab: &str) -> PanelKind {
    FOUR_TABS
        .iter()
        .find(|spec| spec.name == tab)
        .map_or(PanelKind::Text, |spec| spec.panel)
}

struct Tab {
    name: String,
    enabled: bool,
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
}

#[derive(Clone, Copy)]
struct Config {
    activation: Activation,
    orientation: Orientation,
    dir: LayoutDirection,
    edge: Edge,
    scrolling_strip_of_twelve: bool,
    rune_core_tablist: bool,
}

const DEFAULT: Config = Config {
    activation: Activation::Automatic,
    orientation: Orientation::Horizontal,
    dir: LayoutDirection::LeftToRight,
    edge: Edge::Wrap,
    scrolling_strip_of_twelve: false,
    rune_core_tablist: false,
};

struct App {
    tabs: Vec<Tab>,
    state: behaviors::Tabs<String>,
    config: Config,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
}

fn tabs() -> Tabs<App, Vec<Tab>> {
    Tabs::new("tabs", lens!(App => tabs, state))
        .tab(|_, tab| text(tab.label.to_string()).size(60.0, 24.0))
        .on_change(|s: &mut App, _, _: &mut Tx| s.changes += 1)
}

/// A Tab stop in both keyboard access modes: Rune skips a control with no key handler when
/// Full Keyboard Access is off.
fn stop(key: &'static str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, n: usize) -> El {
    el().key(key)
        .role("status")
        .label(n.to_string())
        .size(40.0, 24.0)
}

fn content(tab: &str) -> Panel {
    match panel_kind(tab) {
        PanelKind::Button(key) => Panel::Interactive(stop(key)),
        PanelKind::Text => Panel::Static(text(format!("{tab} content"))),
    }
}

fn core_strip(s: &App) -> (El, Option<El>) {
    let selected = s.state.selected(&s.tabs);
    let n = s.tabs.len();
    let tabs = s.tabs.iter().enumerate().map(|(i, tab)| {
        let key = format!("tabs/tab/{}", tab.name);
        let el = el()
            .key(key)
            .role("tab")
            .label(tab.name.clone())
            .size(60.0, 24.0)
            .disabled(!tab.enabled)
            .focusable(true)
            .focus_selected(selected == Some(i))
            .position_in_set(i + 1, n);
        if !tab.enabled {
            return el;
        }
        let name = tab.name.clone();
        el.on_press_tx(move |s: &mut App, tx: &mut Tx| {
            if tabs().select(s, name.clone(), tx) {
                s.changes += 1;
            }
        })
    });
    let list = row()
        .key("tabs")
        .role("tablist")
        .label("Sections")
        .focus_group()
        .children(tabs);
    let panel = selected.map(|i| {
        let name = &s.tabs[i].name;
        let panel = col()
            .key(format!("tabs/panel/{name}"))
            .role("tabpanel")
            .labelled_by(format!("tabs/tab/{name}"));
        match content(name) {
            Panel::Static(c) => panel
                .focusable(true)
                .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
                .child(c),
            Panel::Interactive(c) => panel.child(c),
        }
    });
    (list, panel)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let (list, panel) = match s.config.rune_core_tablist {
        true => core_strip(s),
        false => {
            let parts = tabs().view(s, cx, "Sections", s.config.dir, |tab| content(tab));
            (parts.list, parts.panel)
        }
    };
    let vertical = s.config.orientation == Orientation::Vertical;
    let list = match (s.config.scrolling_strip_of_twelve, vertical) {
        (false, _) => list,
        (true, false) => list.w(200.0).h(24.0).scroll_x(),
        (true, true) => list.w(60.0).h(96.0).scroll(ScrollSpec {
            stick_bottom: false,
        }),
    };
    let shortcut = el()
        .key("shortcut")
        .role("button")
        .label("Go to the last tab")
        .size(60.0, 24.0)
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            let last = s.tabs.last().map(|t| t.name.clone()).unwrap_or_default();
            tabs().select(s, last, tx);
        });
    let default = el()
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .size(40.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| s.default_presses += 1);
    let body = if vertical { row() } else { col() };
    col()
        .child(stop("before"))
        .child(
            body.child(list)
                .children(panel.map(|p| p.size(200.0, 40.0))),
        )
        .child(stop("after"))
        .child(
            row()
                .child(shortcut)
                .child(default)
                .child(count("changes", s.changes))
                .child(count("app-keys", s.app_keys)),
        )
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn fixture_tabs(scrolling_strip_of_twelve: bool) -> Vec<Tab> {
    match scrolling_strip_of_twelve {
        false => FOUR_TABS
            .iter()
            .map(|spec| Tab {
                name: spec.name.to_owned(),
                enabled: spec.enabled,
            })
            .collect(),
        true => (0..12)
            .map(|i| Tab {
                name: format!("Tab{i:02}"),
                enabled: i != 1,
            })
            .collect(),
    }
}

fn runtime(config: Config, full_keyboard_access: bool) -> Runtime<App> {
    let app = App {
        tabs: fixture_tabs(config.scrolling_strip_of_twelve),
        state: behaviors::Tabs::new(None)
            .with_activation(config.activation)
            .with_orientation(config.orientation)
            .with_edge(config.edge),
        config,
        changes: 0,
        app_keys: 0,
        default_presses: 0,
    };
    let mut rt = Runtime::new(app, view, (480.0, 320.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn pattern(config: Config) -> TabsPattern {
    let tabs = fixture_tabs(config.scrolling_strip_of_twelve)
        .into_iter()
        .map(|tab| ExpectedTab {
            panel: match panel_kind(&tab.name) {
                PanelKind::Button(key) => ExpectedPanel::FirstControl(key.into()),
                PanelKind::Text => ExpectedPanel::Static,
            },
            name: tab.name,
            enabled: tab.enabled,
        })
        .collect::<Vec<_>>();
    TabsPattern {
        list_key: "tabs".into(),
        name: "Sections".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        app_select: Some(AppSelect {
            button_key: "shortcut".into(),
            selects: tabs.last().expect("tabs").name.clone(),
            scrolls_into_view: config.scrolling_strip_of_twelve,
        }),
        tabs,
        activation: match config.activation {
            Activation::Automatic => ExpectedActivation::Automatic,
            Activation::Manual => ExpectedActivation::Manual,
        },
        orientation: match config.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        rtl: config.dir == LayoutDirection::RightToLeft,
        edge: match config.edge {
            Edge::Wrap => ExpectedEdge::Wrap,
            Edge::Clamp => ExpectedEdge::Clamp,
        },
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }
}

fn check(config: Config, full_keyboard_access: bool) -> Result<(), PatternError> {
    let mut rt = runtime(config, full_keyboard_access);
    check_pattern(&mut rt, Pattern::Tabs(Box::new(pattern(config)))).map(|_| ())
}

fn missing(config: Config) -> Vec<MissingSemantics> {
    let runs: Vec<Vec<MissingSemantics>> = [true, false]
        .map(|fka| match check(config, fka) {
            Err(PatternError::UnsupportedSemantics(report)) => {
                assert!(report.assertions > 100, "fka={fka}: {}", report.assertions);
                report.unsupported.iter().map(|u| u.semantics).collect()
            }
            other => panic!("full keyboard access {fka}: {other:?}"),
        })
        .into();
    assert_eq!(
        runs[0], runs[1],
        "the same with and without keyboard access"
    );
    runs[0].clone()
}

#[test]
fn automatic_horizontal_left_to_right_wrapping() {
    assert_eq!(missing(DEFAULT), [MissingSemantics::Controls]);
}

#[test]
fn manual() {
    let config = Config {
        activation: Activation::Manual,
        ..DEFAULT
    };
    assert_eq!(missing(config), [MissingSemantics::Controls]);
}

#[test]
fn vertical_reports_orientation() {
    let config = Config {
        orientation: Orientation::Vertical,
        ..DEFAULT
    };
    assert_eq!(
        missing(config),
        [MissingSemantics::Controls, MissingSemantics::Orientation]
    );
}

#[test]
fn right_to_left() {
    let config = Config {
        dir: LayoutDirection::RightToLeft,
        ..DEFAULT
    };
    assert_eq!(missing(config), [MissingSemantics::Controls]);
}

#[test]
fn manual_vertical_right_to_left_clamped() {
    let config = Config {
        activation: Activation::Manual,
        orientation: Orientation::Vertical,
        dir: LayoutDirection::RightToLeft,
        edge: Edge::Clamp,
        ..DEFAULT
    };
    assert_eq!(
        missing(config),
        [MissingSemantics::Controls, MissingSemantics::Orientation]
    );
}

#[test]
fn scrolling_strip_reveals_an_app_selection() {
    let config = Config {
        scrolling_strip_of_twelve: true,
        ..DEFAULT
    };
    assert_eq!(missing(config), [MissingSemantics::Controls]);
}

#[test]
fn a_core_tablist_fails_the_pattern_in_manual_mode() {
    let config = Config {
        activation: Activation::Manual,
        rune_core_tablist: true,
        ..DEFAULT
    };
    assert_eq!(
        check(config, true),
        Err(PatternError::Assertion {
            step: "Right from Alpha: keys that reached the app".into(),
            expected: "0".into(),
            observed: "1".into(),
        }),
        "core's group moves on an arrow it leaves unconsumed, so the app sees it too"
    );
}
