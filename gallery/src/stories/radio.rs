use rune::{Color, Cx, Direction, El, KeyEvent, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    AppCheck, ExpectedEdge, ExpectedOption, ExpectedOrientation, Pattern, RadioGroupPattern,
};
use rune_ui_behaviors::{RadioGroup, RadioView, lens};
use ui_behaviors::{Edge, Item, LayoutDirection, Orientation};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Choice {
    name: &'static str,
    enabled: bool,
}

impl Item for Choice {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Radios,
    Segments(Orientation),
}

struct Fixture {
    key: &'static str,
    name: &'static str,
    title: &'static str,
    note: &'static str,
    choices: &'static [(&'static str, bool)],
    app_checks: &'static str,
    app_words: &'static str,
}

const DELIVERY: Fixture = Fixture {
    key: "delivery",
    name: "Delivery",
    title: "Radio group",
    note: "Every arrow moves to the next or previous speed and checks it. Express is sold out: the arrows pass it and nothing checks it.",
    choices: &[
        ("Standard", true),
        ("Express", false),
        ("Overnight", true),
        ("Pickup", true),
    ],
    app_checks: "Standard",
    app_words: "Reset to Standard",
};

const LAYOUT: Fixture = Fixture {
    key: "layout",
    name: "Layout",
    title: "Segmented control",
    note: "A radio group drawn as segments. The arrows of both axes move, whichever way the segments run. Board is unavailable.",
    choices: &[
        ("List", true),
        ("Grid", true),
        ("Board", false),
        ("Calendar", true),
    ],
    app_checks: "List",
    app_words: "Back to List",
};

pub struct RadioStory {
    fixture: &'static Fixture,
    choices: Vec<Choice>,
    state: ui_behaviors::RadioGroup<&'static str>,
    look: Look,
    dir: LayoutDirection,
    edge: Edge,
    checked_at_start: Option<&'static str>,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(RadioStory);

fn story(fixture: &'static Fixture, look: Look) -> RadioStory {
    let mut s = RadioStory {
        fixture,
        choices: fixture
            .choices
            .iter()
            .map(|&(name, enabled)| Choice { name, enabled })
            .collect(),
        state: ui_behaviors::RadioGroup::new(),
        look,
        dir: LayoutDirection::LeftToRight,
        edge: Edge::Wrap,
        checked_at_start: None,
        changes: 0,
        app_keys: 0,
        default_presses: 0,
        slot: Slot::default(),
    };
    configure(&mut s);
    s
}

fn configure(s: &mut RadioStory) {
    s.state = ui_behaviors::RadioGroup::new().with_edge(s.edge);
    if let Some(name) = s.checked_at_start {
        s.state.check(&s.choices, &name);
    }
}

pub(super) fn radio_look(p: Pal, radio: &RadioView<'_, &'static str>) -> El {
    let ink = if radio.disabled { p.faint } else { p.text };
    let dot = el()
        .size(14.0, 14.0)
        .radius(7.0)
        .outline(
            if radio.checked { 4.0 } else { 1.0 },
            0.0,
            if radio.disabled { p.line } else { p.accent },
        )
        .fill(p.surface);
    row()
        .h(look::ROW)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(look::RADIUS)
        .focus_ring(2.0, 0.0, p.accent)
        .hover(if radio.disabled {
            Color::TRANSPARENT
        } else {
            p.hover
        })
        .child(dot)
        .child(text(radio.label.to_string()).font(look::BODY).color(ink))
}

fn segment_look(p: Pal, radio: &RadioView<'_, &'static str>) -> El {
    let ink = match (radio.checked, radio.disabled) {
        (_, true) => p.faint,
        (true, false) => p.text,
        (false, false) => p.muted,
    };
    row()
        .h(look::CONTROL - 6.0)
        .w(92.0)
        .center()
        .radius(look::RADIUS - 2.0)
        .fill(if radio.checked {
            p.surface
        } else {
            Color::TRANSPARENT
        })
        .focus_ring(2.0, 0.0, p.accent)
        .child(text(radio.label.to_string()).font(look::STRONG).color(ink))
}

fn group(p: Pal, s: &RadioStory) -> RadioGroup<RadioStory, Vec<Choice>> {
    let group = RadioGroup::new(s.fixture.key, lens!(RadioStory => choices, state))
        .on_change(|s: &mut RadioStory, _, _: &mut Tx| s.changes += 1);
    match s.look {
        Look::Radios => group
            .required(true)
            .radio(move |_, radio| radio_look(p, radio)),
        Look::Segments(orientation) => group
            .orientation(orientation)
            .radio(move |_, radio| segment_look(p, radio)),
    }
}

fn container(p: Pal, look: Look) -> El {
    match look {
        Look::Radios => col().gap(2.0),
        Look::Segments(orientation) => {
            let axis = match orientation {
                Orientation::Horizontal => row(),
                Orientation::Vertical => col(),
            };
            axis.padding(3.0)
                .gap(2.0)
                .radius(look::RADIUS)
                .fill(p.sunken)
        }
    }
}

fn view(s: &RadioStory, cx: &mut Cx<RadioStory>) -> El {
    let p = look::pal(cx);
    let f = s.fixture;
    let radios = group(p, s).view(s, cx, container(p, s.look), f.name, s.dir);
    let app_check = look::button(p, f.app_words)
        .key("app-check")
        .role("button")
        .label(f.app_words)
        .on_press(|s: &mut RadioStory| {
            let RadioStory {
                fixture,
                choices,
                state,
                ..
            } = s;
            state.check(choices, &fixture.app_checks);
        });
    let default = look::button(p, &format!("Default button, pressed {}", s.default_presses))
        .w(200.0)
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .default_button()
        .on_press(|s: &mut RadioStory| s.default_presses += 1);
    let dir = match s.dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    };
    look::page(p, f.title, f.note)
        .dir(dir)
        .child(row().child(look::stop::<RadioStory>(p, "before", "Before")))
        .child(row().gap(12.0).child(look::label(p, f.name)).child(radios))
        .child(row().child(look::stop::<RadioStory>(p, "after", "After")))
        .child(row().gap(10.0).child(app_check).child(default))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Changes", s.changes))
                .child(look::readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys,
                )),
        )
        .on_key(|s: &mut RadioStory, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn pattern(s: &RadioStory) -> Pattern {
    let f = s.fixture;
    Pattern::RadioGroup(Box::new(RadioGroupPattern {
        group_key: f.key.into(),
        name: f.name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        radios: f
            .choices
            .iter()
            .map(|&(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .collect(),
        checked: s.checked_at_start.map(str::to_owned),
        rtl: s.dir == LayoutDirection::RightToLeft,
        edge: match s.edge {
            Edge::Wrap => ExpectedEdge::Wrap,
            Edge::Clamp => ExpectedEdge::Clamp,
        },
        required: s.look == Look::Radios,
        orientation: match s.look {
            Look::Radios => None,
            Look::Segments(Orientation::Horizontal) => Some(ExpectedOrientation::Horizontal),
            Look::Segments(Orientation::Vertical) => Some(ExpectedOrientation::Vertical),
        },
        app_check: Some(AppCheck {
            button_key: "app-check".into(),
            checks: f.app_checks.into(),
        }),
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
        web_focus: false,
    }))
}

const DELIVERY_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first speed: nothing is checked"),
    Step::key(
        Press::Down,
        "Down passes the sold out Express and checks Overnight",
    ),
    Step::key(Press::Down, "Down checks the next speed"),
    Step::key(Press::Down, "Down wraps to the first speed"),
    Step::key(Press::Up, "Up goes back"),
    Step::key(Press::Tab, "Tab leaves the group"),
    Step::key(Press::Tab, "Shift Tab comes back on the checked speed").shift(),
];

const DELIVERY_RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the checked speed"),
    Step::key(Press::Left, "Left is next, right to left"),
    Step::key(Press::Right, "Right goes back"),
    Step::key(Press::Home, "Home does nothing"),
    Step::key(
        Press::Space,
        "Space checks the focused speed, already checked",
    ),
];

const LAYOUT_HORIZONTAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the checked layout"),
    Step::key(Press::Right, "Right passes the unavailable Board"),
    Step::key(Press::Right, "Right wraps to the first layout"),
    Step::key(
        Press::Down,
        "Down moves too, though the segments run across",
    ),
    Step::key(Press::Left, "Left goes back"),
];

const LAYOUT_VERTICAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first layout: nothing is checked"),
    Step::key(Press::Down, "Down checks the next layout"),
    Step::key(Press::Down, "Down passes Board and stops at the last"),
    Step::key(Press::Down, "Down stays at the last layout"),
    Step::key(
        Press::Left,
        "Left moves back too, though the segments run down",
    ),
];

pub static RADIO_GROUP: Def<RadioStory> = Def {
    path: "Inputs/Radio group",
    init: || story(&DELIVERY, Look::Radios),
    view,
    poll: None,
    size: (640.0, 420.0),
    widget: "delivery",
    variants: &[
        Variant {
            name: "Delivery",
            apply: configure,
            start: "before",
            script: DELIVERY_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                s.dir = LayoutDirection::RightToLeft;
                s.checked_at_start = Some("Overnight");
                configure(s);
            },
            start: "before",
            script: DELIVERY_RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
    ],
};

pub static SEGMENTED_CONTROL: Def<RadioStory> = Def {
    path: "Inputs/Segmented control",
    init: || story(&LAYOUT, Look::Segments(Orientation::Horizontal)),
    view,
    poll: None,
    size: (640.0, 420.0),
    widget: "layout",
    variants: &[
        Variant {
            name: "Horizontal",
            apply: |s| {
                s.checked_at_start = Some("Grid");
                configure(s);
            },
            start: "before",
            script: LAYOUT_HORIZONTAL,
            pattern: Some(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| {
                s.look = Look::Segments(Orientation::Vertical);
                s.edge = Edge::Clamp;
                configure(s);
            },
            start: "before",
            script: LAYOUT_VERTICAL,
            pattern: Some(pattern),
        },
    ],
};
