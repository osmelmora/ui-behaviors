use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedDisabledItems, ExpectedEdge, ExpectedOrientation, ExpectedToolbarItem, Pattern,
    PatternError, ToolbarPattern, check_pattern,
};
use rune_ui_behaviors::{Toolbar, lens};
use ui_behaviors::toolbar::DisabledItems;
use ui_behaviors::{Edge, Item, LayoutDirection, Orientation, RowKind};

struct Tool {
    key: &'static str,
    kind: RowKind,
    enabled: bool,
}

impl Item for Tool {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.key
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

const TOOLS: [(&str, RowKind, bool); 8] = [
    ("Text style", RowKind::GroupHeader, true),
    ("Bold", RowKind::Choice, true),
    ("Italic", RowKind::Choice, true),
    ("History", RowKind::GroupHeader, true),
    ("Undo", RowKind::Choice, true),
    ("Redo", RowKind::Choice, false),
    ("line", RowKind::Separator, true),
    ("Help", RowKind::Choice, true),
];

#[derive(Clone, Copy)]
struct Config {
    orientation: Orientation,
    dir: LayoutDirection,
    edge: Edge,
    disabled: DisabledItems,
    every_item_a_tab_stop: bool,
}

const DEFAULT: Config = Config {
    orientation: Orientation::Horizontal,
    dir: LayoutDirection::LeftToRight,
    edge: Edge::Wrap,
    disabled: DisabledItems::Focusable,
    every_item_a_tab_stop: false,
};

struct App {
    tools: Vec<Tool>,
    bar: ui_behaviors::Toolbar<&'static str>,
    config: Config,
    presses: usize,
    pressed: &'static str,
    app_keys: usize,
    default_presses: usize,
}

fn toolbar() -> Toolbar<App, Vec<Tool>> {
    Toolbar::new("format", lens!(App => tools, bar))
        .row(|_, row| match row.kind {
            RowKind::Choice => text(row.label.to_string()).size(60.0, 24.0),
            _ => el().size(1.0, 24.0),
        })
        .on_press(|s: &mut App, key, _: &mut Tx| {
            s.presses += 1;
            s.pressed = key;
        })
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

fn count(key: &'static str, words: String) -> El {
    el().key(key).role("status").label(words).size(40.0, 24.0)
}

fn every_item_a_tab_stop(s: &App) -> El {
    let mut parts: Vec<El> = Vec::new();
    let mut group: Option<El> = None;
    for t in &s.tools {
        let name = t.key;
        match t.kind {
            RowKind::GroupHeader => {
                parts.extend(group.take());
                group = Some(row().key(format!("plain/{name}")).role("group").label(name));
            }
            RowKind::Separator => parts.extend(group.take()),
            RowKind::Choice => {
                let button = el()
                    .key(format!("plain/{name}"))
                    .role("button")
                    .label(name)
                    .size(60.0, 24.0)
                    .focusable(true)
                    .aria_disabled(!t.enabled)
                    .press_on_return()
                    .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false);
                let button = match t.enabled {
                    true => button.on_press(move |s: &mut App| {
                        s.presses += 1;
                        s.pressed = name;
                    }),
                    false => button,
                };
                match group.take() {
                    Some(open) => group = Some(open.child(button)),
                    None => parts.push(button),
                }
            }
        }
    }
    parts.extend(group);
    row()
        .key("format")
        .role("toolbar")
        .label("Formatting")
        .orientation(rune::Orientation::Horizontal)
        .children(parts)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let bar = match s.config.every_item_a_tab_stop {
        true => every_item_a_tab_stop(s),
        false => toolbar().view(s, cx, "Formatting", s.config.dir),
    };
    let default = el()
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .size(40.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| s.default_presses += 1);
    col()
        .child(stop("before"))
        .child(bar)
        .child(stop("after"))
        .child(
            row()
                .child(default)
                .child(count("presses", s.presses.to_string()))
                .child(count("pressed", s.pressed.to_owned()))
                .child(count("app-keys", s.app_keys.to_string())),
        )
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn runtime(config: Config, full_keyboard_access: bool) -> Runtime<App> {
    let app = App {
        tools: TOOLS
            .iter()
            .map(|&(key, kind, enabled)| Tool { key, kind, enabled })
            .collect(),
        bar: ui_behaviors::Toolbar::new()
            .with_orientation(config.orientation)
            .with_edge(config.edge)
            .with_disabled_items(config.disabled),
        config,
        presses: 0,
        pressed: "",
        app_keys: 0,
        default_presses: 0,
    };
    let mut rt = Runtime::new(app, view, (640.0, 320.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn pattern(config: Config) -> ToolbarPattern {
    let mut group = None;
    let mut items = Vec::new();
    for &(name, kind, enabled) in &TOOLS {
        match kind {
            RowKind::GroupHeader => group = Some(name.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => items.push(ExpectedToolbarItem {
                name: name.into(),
                enabled,
                group: group.clone(),
            }),
        }
    }
    ToolbarPattern {
        toolbar_key: "format".into(),
        name: "Formatting".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items,
        orientation: match config.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        rtl: config.dir == LayoutDirection::RightToLeft,
        edge: match config.edge {
            Edge::Wrap => ExpectedEdge::Wrap,
            Edge::Clamp => ExpectedEdge::Clamp,
        },
        disabled_items: match config.disabled {
            DisabledItems::Focusable => ExpectedDisabledItems::Focusable,
            DisabledItems::Skipped => ExpectedDisabledItems::Skipped,
        },
        presses_key: "presses".into(),
        pressed_key: "pressed".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }
}

fn check(config: Config, full_keyboard_access: bool) -> Result<usize, PatternError> {
    let mut rt = runtime(config, full_keyboard_access);
    check_pattern(&mut rt, Pattern::Toolbar(Box::new(pattern(config)))).map(|r| r.assertions)
}

fn passes(config: Config) {
    for full_keyboard_access in [true, false] {
        match check(config, full_keyboard_access) {
            Ok(assertions) => assert!(assertions > 300, "fka={full_keyboard_access}: {assertions}"),
            other => panic!("full keyboard access {full_keyboard_access}: {other:?}"),
        }
    }
}

#[test]
fn horizontal_left_to_right_wrapping() {
    passes(DEFAULT);
}

#[test]
fn vertical() {
    passes(Config {
        orientation: Orientation::Vertical,
        ..DEFAULT
    });
}

#[test]
fn right_to_left() {
    passes(Config {
        dir: LayoutDirection::RightToLeft,
        ..DEFAULT
    });
}

#[test]
fn vertical_right_to_left_clamped() {
    passes(Config {
        orientation: Orientation::Vertical,
        dir: LayoutDirection::RightToLeft,
        edge: Edge::Clamp,
        ..DEFAULT
    });
}

#[test]
fn skipped_disabled_items() {
    passes(Config {
        disabled: DisabledItems::Skipped,
        ..DEFAULT
    });
}

#[test]
fn a_toolbar_whose_every_item_is_a_tab_stop_fails_the_pattern() {
    let config = Config {
        every_item_a_tab_stop: true,
        ..DEFAULT
    };
    let failed = check(config, true);
    let Err(PatternError::Assertion { step, .. }) = &failed else {
        panic!("{failed:?}");
    };
    assert!(step.contains("Tab to after"), "{failed:?}");
}
