//! Navigation/Tabs: a strip of four tabs, one disabled, and the selected tab's panel.

use behaviors::tabs::Activation;
use behaviors::{Edge, Item, LayoutDirection, Orientation};
use behaviors_rune::testing::{
    AppSelect, ExpectedActivation, ExpectedEdge, ExpectedOrientation, ExpectedPanel, ExpectedTab,
    Pattern, TabsPattern,
};
use behaviors_rune::{Panel, Tabs, lens};
use rune::{Cx, Direction, El, KeyEvent, Tx, col, row, text};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Check, Def, Slot, Variant};

pub struct Tab {
    name: &'static str,
    enabled: bool,
    /// The panel's words, or the key of the button inside it.
    body: Body,
}

#[derive(Clone, Copy)]
enum Body {
    Words(&'static str),
    Button(&'static str, &'static str),
}

impl Item for Tab {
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

pub struct TabsStory {
    tabs: Vec<Tab>,
    state: behaviors::Tabs<&'static str>,
    activation: Activation,
    orientation: Orientation,
    dir: LayoutDirection,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(TabsStory);

const NAME: &str = "Project sections";

fn init() -> TabsStory {
    TabsStory {
        tabs: vec![
            Tab {
                name: "Overview",
                enabled: true,
                body: Body::Words("Three open tasks, two people, due in May."),
            },
            Tab {
                name: "Activity",
                enabled: false,
                body: Body::Words("No activity yet."),
            },
            Tab {
                name: "Settings",
                enabled: true,
                body: Body::Button("save-settings", "Save settings"),
            },
            Tab {
                name: "Members",
                enabled: true,
                body: Body::Words("Ada and Grace can edit this project."),
            },
        ],
        state: behaviors::Tabs::new(None),
        activation: Activation::Automatic,
        orientation: Orientation::Horizontal,
        dir: LayoutDirection::LeftToRight,
        changes: 0,
        app_keys: 0,
        default_presses: 0,
        slot: Slot::default(),
    }
}

/// Makes the behavior state from the story's configuration.
fn configure(s: &mut TabsStory) {
    s.state = behaviors::Tabs::new(None)
        .with_activation(s.activation)
        .with_orientation(s.orientation)
        .with_edge(Edge::Wrap);
}

/// The tabs' wiring, for handlers that select a tab.
fn wiring() -> Tabs<TabsStory, Vec<Tab>> {
    Tabs::new("tabs", lens!(TabsStory => tabs, state))
        .on_change(|s: &mut TabsStory, _, _: &mut Tx| s.changes += 1)
}

fn tabs(p: Pal) -> Tabs<TabsStory, Vec<Tab>> {
    wiring().tab(move |_, tab| {
        let ink = match (tab.selected, tab.disabled) {
            (_, true) => p.faint,
            (true, false) => p.accent,
            (false, false) => p.muted,
        };
        col()
            .px(14.0)
            .pt(7.0)
            .gap(6.0)
            .radius(look::RADIUS)
            .hover(if tab.disabled {
                rune::Color::TRANSPARENT
            } else {
                p.hover
            })
            .press(p.press)
            .focus_ring(2.0, 0.0, p.accent)
            .child(text(tab.label.to_string()).font(look::STRONG).color(ink))
            .child(rune::el().w_full().h(2.0).fill(if tab.selected {
                p.accent
            } else {
                rune::Color::TRANSPARENT
            }))
    })
}

fn panel<S: 'static>(p: Pal, tab: &Tab) -> Panel {
    match tab.body {
        Body::Words(words) => Panel::Static(col().padding(16.0).child(look::label(p, words))),
        Body::Button(key, words) => Panel::Interactive(
            col()
                .padding(16.0)
                .gap(10.0)
                .child(look::label(p, "Changes apply to everyone in the project."))
                .child(row().child(look::stop::<S>(p, key, words))),
        ),
    }
}

fn view(s: &TabsStory, cx: &mut Cx<TabsStory>) -> El {
    let p = look::pal(cx);
    let parts = tabs(p).view(s, cx, NAME, s.dir, |key| {
        let tab = s.tabs.iter().find(|t| t.name == *key).expect("a tab");
        panel::<TabsStory>(p, tab)
    });
    let vertical = s.orientation == Orientation::Vertical;
    let strip = parts.list.gap(2.0);
    let panel = parts.panel.map(|panel| {
        panel
            .w(320.0)
            .h(110.0)
            .radius(look::RADIUS)
            .fill(p.surface)
            .outline(1.0, 0.0, p.line)
            .focus_ring(2.0, 2.0, p.accent)
    });
    let body = if vertical {
        row().gap(12.0)
    } else {
        col().gap(8.0)
    };
    let shortcut = look::button(p, "Go to the last tab")
        .key("shortcut")
        .role("button")
        .label("Go to the last tab")
        .on_press_tx(|s: &mut TabsStory, tx: &mut Tx| {
            let last = s.tabs.last().map(|t| t.name).unwrap_or_default();
            wiring().select(s, last, tx);
        });
    let default = look::button(p, &format!("Default button, pressed {}", s.default_presses))
        .w(200.0)
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .default_button()
        .on_press(|s: &mut TabsStory| s.default_presses += 1);
    let dir = if s.dir == LayoutDirection::RightToLeft {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    look::page(
        p,
        "Tabs",
        "Arrows move along the strip. Activity is disabled: it takes focus but never selects.",
    )
    .dir(dir)
    .child(row().child(look::stop::<TabsStory>(p, "before", "Before")))
    .child(body.child(strip).children(panel))
    .child(row().child(look::stop::<TabsStory>(p, "after", "After")))
    .child(row().gap(10.0).child(shortcut).child(default))
    .child(
        look::readouts()
            .child(look::readout(p, "changes", "Selection changes", s.changes))
            .child(look::readout(
                p,
                "app-keys",
                "Keys that reached the app",
                s.app_keys,
            )),
    )
    .on_key(|s: &mut TabsStory, _: &KeyEvent, _: &mut Tx| {
        s.app_keys += 1;
        false
    })
}

fn pattern(s: &TabsStory) -> Pattern {
    let tabs: Vec<ExpectedTab> = s
        .tabs
        .iter()
        .map(|t| ExpectedTab {
            name: t.name.into(),
            enabled: t.enabled,
            panel: match t.body {
                Body::Words(_) => ExpectedPanel::Static,
                Body::Button(key, _) => ExpectedPanel::FirstControl(key.into()),
            },
        })
        .collect();
    Pattern::Tabs(Box::new(TabsPattern {
        list_key: "tabs".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        app_select: Some(AppSelect {
            button_key: "shortcut".into(),
            selects: tabs.last().expect("tabs").name.clone(),
            scrolls_into_view: false,
        }),
        tabs,
        activation: match s.activation {
            Activation::Automatic => ExpectedActivation::Automatic,
            Activation::Manual => ExpectedActivation::Manual,
        },
        orientation: match s.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        edge: ExpectedEdge::Wrap,
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }))
}

const AUTOMATIC: &[Step] = &[
    Step::key(Press::Tab, "Tab into the strip"),
    Step::key(Press::Right, "Next tab, disabled: focus only"),
    Step::key(Press::Right, "Next tab selects it"),
    Step::key(Press::Tab, "Into the panel"),
    Step::key(Press::Tab, "Shift Tab back to the strip").shift(),
    Step::key(Press::End, "Last tab"),
    Step::key(Press::Right, "Wraps to the first"),
];

const MANUAL: &[Step] = &[
    Step::key(Press::Tab, "Tab into the strip"),
    Step::key(Press::Right, "Right moves focus only"),
    Step::key(Press::Right, "Right again, still no selection"),
    Step::key(Press::Enter, "Enter selects the focused tab"),
    Step::key(Press::Home, "Home goes to the first tab"),
    Step::key(Press::Space, "Space selects it"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the strip"),
    Step::key(
        Press::Left,
        "Left is next, right to left: disabled, focus only",
    ),
    Step::key(Press::Left, "Left again selects it"),
    Step::key(Press::Right, "Right goes back"),
    Step::key(Press::End, "End goes to the last tab"),
];

const VERTICAL: &[Step] = &[
    Step::key(Press::Tab, "Tab into the strip"),
    Step::key(Press::Down, "Down is next: disabled, focus only"),
    Step::key(Press::Down, "Down again selects it"),
    Step::key(Press::Right, "Right belongs to the page, not the strip"),
    Step::key(Press::Up, "Up goes back"),
];

pub static DEF: Def<TabsStory> = Def {
    path: "Navigation/Tabs",
    init,
    view,
    poll: None,
    size: (640.0, 420.0),
    widget: "tabs",
    variants: &[
        Variant {
            name: "Automatic",
            apply: configure,
            start: "before",
            script: AUTOMATIC,
            check: Check::Pattern(pattern),
        },
        Variant {
            name: "Manual",
            apply: |s| {
                s.activation = Activation::Manual;
                configure(s);
            },
            start: "before",
            script: MANUAL,
            check: Check::Pattern(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                s.dir = LayoutDirection::RightToLeft;
                configure(s);
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            check: Check::Pattern(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| {
                s.orientation = Orientation::Vertical;
                configure(s);
            },
            start: "before",
            script: VERTICAL,
            check: Check::Pattern(pattern),
        },
    ],
};
