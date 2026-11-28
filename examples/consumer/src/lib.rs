//! A settings screen with tabs, built on rune-ui-behaviors as an app outside its workspace builds
//! on it. The buttons before and after the tabs, the default button and the two counters are what
//! the WAI-ARIA tabs pattern check in `tests/app.rs` reads around the tab strip.

use rune_ui_behaviors::rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::ui_behaviors::tabs::Activation;
use rune_ui_behaviors::ui_behaviors::{self, Edge, Item, LayoutDirection};
use rune_ui_behaviors::{Panel, Tabs, lens};

/// The sections the tabs show, in order.
pub const SECTIONS: [&str; 3] = ["General", "Privacy", "Advanced"];

/// One section of the settings.
pub struct Section(pub &'static str);

impl Item for Section {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

/// The app's state.
pub struct App {
    /// The sections, which the tabs read as their rows.
    pub sections: Vec<Section>,
    /// The tabs' state: which section is selected.
    pub tabs: ui_behaviors::Tabs<&'static str>,
    /// How many times the user changed the section.
    pub changes: usize,
    /// How many keys reached the app's own handler around the tabs.
    pub app_keys: usize,
    /// How many times the default button was pressed.
    pub default_presses: usize,
}

impl App {
    /// The settings with no section picked yet.
    pub fn new() -> App {
        App {
            sections: SECTIONS.map(Section).into(),
            tabs: ui_behaviors::Tabs::new(None)
                .with_activation(Activation::Automatic)
                .with_edge(Edge::Wrap),
            changes: 0,
            app_keys: 0,
            default_presses: 0,
        }
    }

    /// The section selected now.
    pub fn selected(&self) -> Option<&'static str> {
        self.tabs
            .selected(&self.sections)
            .map(|i| self.sections[i].0)
    }
}

impl Default for App {
    fn default() -> App {
        App::new()
    }
}

fn tabs() -> Tabs<App, Vec<Section>> {
    Tabs::new("sections", lens!(App => sections, tabs))
        .tab(|_, tab| text(tab.label.to_string()).size(80.0, 24.0))
        .on_change(|s: &mut App, _, _: &mut Tx| s.changes += 1)
}

/// A button the keyboard reaches whatever the system's keyboard navigation setting.
fn button(key: &'static str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(80.0, 24.0)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, n: usize) -> El {
    el().key(key)
        .role("status")
        .label(n.to_string())
        .size(40.0, 24.0)
}

/// The app's view.
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = tabs().view(s, cx, "Settings", LayoutDirection::LeftToRight, |section| {
        Panel::Static(text(format!("{section} settings")))
    });
    let default = el()
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .size(40.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| s.default_presses += 1);
    col()
        .child(button("before"))
        .child(
            col()
                .child(parts.list)
                .children(parts.panel.map(|panel| panel.size(240.0, 40.0))),
        )
        .child(button("after"))
        .child(
            row()
                .child(default)
                .child(count("changes", s.changes))
                .child(count("app-keys", s.app_keys)),
        )
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

/// The app, headless, with its first frame drawn.
pub fn runtime() -> Runtime<App> {
    let mut rt = Runtime::new(App::new(), view, (480.0, 320.0), Env::default());
    rt.frame(0.0);
    rt
}
