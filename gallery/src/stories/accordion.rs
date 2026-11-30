use rune::{Cx, El, KeyEvent, Tx, col, row, text};
use rune_ui_behaviors::testing::{AccordionPattern, ExpectedExpansion, ExpectedSection, Pattern};
use rune_ui_behaviors::{Accordion, lens};
use ui_behaviors::Item;
use ui_behaviors::accordion::Mode;

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Section {
    name: &'static str,
    enabled: bool,
    words: &'static str,
    button: Option<PanelButton>,
}

#[derive(Clone, Copy)]
struct PanelButton {
    key: &'static str,
    words: &'static str,
}

impl Item for Section {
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

pub struct AccordionStory {
    sections: Vec<Section>,
    mode: Mode,
    expanded_at_start: &'static [&'static str],
    state: ui_behaviors::Accordion<&'static str>,
    heading_level: Option<u32>,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(AccordionStory);

const SHIPPING: &str = "Shipping";

fn questions() -> AccordionStory {
    AccordionStory {
        sections: vec![
            Section {
                name: SHIPPING,
                enabled: true,
                words: "We ship worldwide within five business days.",
                button: None,
            },
            Section {
                name: "Returns",
                enabled: true,
                words: "Return any unused item within thirty days.",
                button: Some(PanelButton {
                    key: "start-return",
                    words: "Start a return",
                }),
            },
            Section {
                name: "Warranty",
                enabled: false,
                words: "Every product has a two year warranty.",
                button: None,
            },
            Section {
                name: "Support",
                enabled: true,
                words: "Write to us any time.",
                button: Some(PanelButton {
                    key: "write-to-us",
                    words: "Write to us",
                }),
            },
        ],
        mode: Mode::default(),
        expanded_at_start: &[SHIPPING],
        state: ui_behaviors::Accordion::new(Mode::default(), []),
        heading_level: Some(3),
        changes: 0,
        app_keys: 0,
        default_presses: 0,
        slot: Slot::default(),
    }
}

fn order() -> AccordionStory {
    AccordionStory {
        sections: vec![Section {
            name: "Order details",
            enabled: true,
            words: "Shipped on March 3 from the Lisbon warehouse.",
            button: Some(PanelButton {
                key: "delivery-note",
                words: "Add a delivery note",
            }),
        }],
        mode: Mode::Multiple,
        expanded_at_start: &[],
        heading_level: None,
        ..questions()
    }
}

fn rebuild_state(s: &mut AccordionStory) {
    s.state = ui_behaviors::Accordion::new(s.mode, s.expanded_at_start.iter().copied());
}

fn accordion(p: Pal, heading_level: Option<u32>) -> Accordion<AccordionStory, Vec<Section>> {
    Accordion::new("accordion", lens!(AccordionStory => sections, state))
        .heading_level(heading_level)
        .announce_disclosure(true)
        .on_change(|s: &mut AccordionStory, _, _, _: &mut Tx| s.changes += 1)
        .header(move |_, section| {
            let ink = if section.disabled { p.faint } else { p.text };
            row()
                .w(360.0)
                .h(look::CONTROL)
                .px(10.0)
                .center_y()
                .justify_between()
                .radius(look::RADIUS)
                .hover(if section.disabled {
                    rune::Color::TRANSPARENT
                } else {
                    p.hover
                })
                .press(p.press)
                .focus_ring(2.0, 0.0, p.accent)
                .child(
                    text(section.label.to_string())
                        .font(look::STRONG)
                        .color(ink),
                )
                .child(
                    text(if section.expanded { "▴" } else { "▾" })
                        .font(look::BODY)
                        .color(p.muted),
                )
        })
}

fn panel<S: 'static>(p: Pal, section: &Section) -> El {
    col()
        .w(360.0)
        .px(10.0)
        .pb(10.0)
        .gap(8.0)
        .child(look::label(p, section.words))
        .children(
            section
                .button
                .map(|button| row().child(look::stop::<S>(p, button.key, button.words))),
        )
}

fn view(s: &AccordionStory, cx: &mut Cx<AccordionStory>) -> El {
    let p = look::pal(cx);
    let parts = accordion(p, s.heading_level).view(s, cx, |key| {
        let section = s
            .sections
            .iter()
            .find(|x| x.name == *key)
            .expect("a section");
        panel::<AccordionStory>(p, section)
    });
    let sections = parts
        .into_iter()
        .flat_map(|part| [Some(part.header), part.panel])
        .flatten();
    let default = look::button(p, &format!("Default button, pressed {}", s.default_presses))
        .w(200.0)
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .default_button()
        .on_press(|s: &mut AccordionStory| s.default_presses += 1);
    let (title, note) = match s.heading_level {
        Some(_) => (
            "Accordion",
            "Enter and Space turn a section. Warranty is disabled: it takes focus but never opens.",
        ),
        None => (
            "Collapsible",
            "One button shows and hides the order's details.",
        ),
    };
    look::page(p, title, note)
        .child(row().child(look::stop::<AccordionStory>(p, "before", "Before")))
        .child(
            col()
                .key("accordion")
                .radius(look::RADIUS)
                .fill(p.surface)
                .outline(1.0, 0.0, p.line)
                .padding(4.0)
                .children(sections),
        )
        .child(row().child(look::stop::<AccordionStory>(p, "after", "After")))
        .child(row().child(default))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Section changes", s.changes))
                .child(look::readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys,
                )),
        )
        .on_key(|s: &mut AccordionStory, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn pattern(s: &AccordionStory) -> Pattern {
    Pattern::Accordion(Box::new(AccordionPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        sections: s
            .sections
            .iter()
            .map(|section| ExpectedSection {
                name: section.name.into(),
                enabled: section.enabled,
                expanded: s.expanded_at_start.contains(&section.name),
                tab_stops: section.button.iter().map(|b| b.key.into()).collect(),
            })
            .collect(),
        expansion: match s.mode {
            Mode::Single { collapsible } => ExpectedExpansion::Single { collapsible },
            Mode::Multiple => ExpectedExpansion::Multiple,
        },
        heading_level: s.heading_level,
        announces_disclosure: true,
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }))
}

const SINGLE: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Shipping, expanded"),
    Step::key(Press::Tab, "Tab onto Returns"),
    Step::key(Press::Enter, "Enter expands Returns and collapses Shipping"),
    Step::key(Press::Tab, "Tab into the Returns panel"),
    Step::key(Press::Tab, "Tab onto Warranty, disabled"),
    Step::key(Press::Enter, "Enter does nothing on Warranty"),
    Step::key(Press::Tab, "Tab onto Support"),
    Step::key(Press::Space, "Space expands Support"),
    Step::key(Press::Space, "Space collapses it again"),
];

const MULTIPLE: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Shipping, expanded"),
    Step::key(Press::Tab, "Tab onto Returns"),
    Step::key(Press::Enter, "Enter expands Returns, Shipping stays"),
    Step::key(Press::Tab, "Tab into the Returns panel"),
    Step::key(Press::Tab, "Tab onto Warranty, disabled"),
    Step::key(Press::Tab, "Tab onto Support"),
    Step::key(Press::Space, "Space expands Support too"),
];

const ALWAYS_ONE: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Shipping, expanded"),
    Step::key(Press::Enter, "Enter leaves it expanded"),
    Step::key(Press::Tab, "Tab onto Returns"),
    Step::key(Press::Enter, "Enter expands Returns and collapses Shipping"),
    Step::key(Press::Tab, "Shift Tab back onto Shipping").shift(),
    Step::key(Press::Space, "Space expands Shipping again"),
];

const ORDER: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Order details, collapsed"),
    Step::key(Press::Enter, "Enter shows the details"),
    Step::key(Press::Tab, "Tab into the details"),
    Step::key(Press::Tab, "Shift Tab back onto the button").shift(),
    Step::key(Press::Space, "Space hides the details"),
];

pub static ACCORDION: Def<AccordionStory> = Def {
    path: "Disclosure/Accordion",
    init: questions,
    view,
    poll: None,
    size: (640.0, 520.0),
    widget: "accordion",
    variants: &[
        Variant {
            name: "Single",
            apply: rebuild_state,
            start: "before",
            script: SINGLE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Multiple",
            apply: |s| {
                s.mode = Mode::Multiple;
                rebuild_state(s);
            },
            start: "before",
            script: MULTIPLE,
            pattern: Some(pattern),
        },
        Variant {
            name: "One always open",
            apply: |s| {
                s.mode = Mode::Single { collapsible: false };
                rebuild_state(s);
            },
            start: "before",
            script: ALWAYS_ONE,
            pattern: Some(pattern),
        },
    ],
};

pub static COLLAPSIBLE: Def<AccordionStory> = Def {
    path: "Disclosure/Collapsible",
    init: order,
    view,
    poll: None,
    size: (640.0, 360.0),
    widget: "accordion",
    variants: &[Variant {
        name: "Order details",
        apply: rebuild_state,
        start: "before",
        script: ORDER,
        pattern: Some(pattern),
    }],
};
