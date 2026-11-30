use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    AccordionPattern, ExpectedExpansion, ExpectedSection, MissingSemantics, Pattern, PatternError,
    check_pattern,
};
use rune_ui_behaviors::{Accordion, lens};
use ui_behaviors::accordion::Mode;
use ui_behaviors::{Item, RowKind};

struct Section {
    name: &'static str,
    enabled: bool,
    body: &'static str,
    controls: &'static [&'static str],
    kind: RowKind,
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
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

fn faq() -> Vec<Section> {
    vec![
        Section {
            name: "Shipping",
            enabled: true,
            body: "We ship worldwide within five business days.",
            controls: &[],
            kind: RowKind::Choice,
        },
        Section {
            name: "Returns",
            enabled: true,
            body: "Return any unused item within thirty days.",
            controls: &["order-number"],
            kind: RowKind::Choice,
        },
        Section {
            name: "Warranty",
            enabled: false,
            body: "Every product has a two year warranty.",
            controls: &[],
            kind: RowKind::Choice,
        },
        Section {
            name: "Support",
            enabled: true,
            body: "Write to us any time.",
            controls: &["chat", "done"],
            kind: RowKind::Choice,
        },
    ]
}

fn grouped_faq() -> Vec<Section> {
    let label = |name, kind| Section {
        name,
        enabled: true,
        body: "",
        controls: &[],
        kind,
    };
    let mut rows = faq();
    rows.insert(0, label("Orders", RowKind::GroupHeader));
    rows.insert(3, label("Rule", RowKind::Separator));
    rows
}

fn order_details() -> Vec<Section> {
    vec![Section {
        name: "Order details",
        enabled: true,
        body: "Shipped on March 3 from the Lisbon warehouse.",
        controls: &["delivery-note"],
        kind: RowKind::Choice,
    }]
}

#[derive(Clone, Copy)]
struct Config {
    rows: fn() -> Vec<Section>,
    mode: Mode,
    expanded: &'static [&'static str],
    level: Option<u32>,
}

const SINGLE: Config = Config {
    rows: faq,
    mode: Mode::Single { collapsible: true },
    expanded: &["Shipping"],
    level: Some(3),
};

struct App {
    sections: Vec<Section>,
    state: ui_behaviors::Accordion<&'static str>,
    level: Option<u32>,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
}

fn accordion(level: Option<u32>) -> Accordion<App, Vec<Section>> {
    Accordion::new("faq", lens!(App => sections, state))
        .header(|_, section| text(section.label.to_string()).size(160.0, 24.0))
        .heading_level(level)
        .announce_disclosure(true)
        .on_change(|s: &mut App, _, _, _: &mut Tx| s.changes += 1)
}

/// A Tab stop in both keyboard access modes: Rune skips a control with no key handler when
/// Full Keyboard Access is off.
fn stop(key: &'static str) -> El {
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

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = accordion(s.level).view(s, cx, |key| {
        let section = s
            .sections
            .iter()
            .find(|x| x.name == *key)
            .expect("a section");
        col()
            .child(text(section.body))
            .children(section.controls.iter().copied().map(stop))
    });
    let sections = parts
        .into_iter()
        .flat_map(|part| [Some(part.header), part.panel])
        .flatten();
    let default = el()
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .size(40.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| s.default_presses += 1);
    col()
        .instant_changes()
        .child(stop("before"))
        .child(col().key("faq").children(sections))
        .child(stop("after"))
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

fn runtime(config: Config, full_keyboard_access: bool) -> Runtime<App> {
    let app = App {
        sections: (config.rows)(),
        state: ui_behaviors::Accordion::new(config.mode, config.expanded.iter().copied()),
        level: config.level,
        changes: 0,
        app_keys: 0,
        default_presses: 0,
    };
    let mut rt = Runtime::new(app, view, (480.0, 480.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn pattern(config: Config) -> AccordionPattern {
    AccordionPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        sections: (config.rows)()
            .into_iter()
            .filter(|section| section.kind == RowKind::Choice)
            .map(|section| ExpectedSection {
                name: section.name.into(),
                enabled: section.enabled,
                expanded: config.expanded.contains(&section.name),
                tab_stops: section.controls.iter().copied().map(String::from).collect(),
            })
            .collect(),
        expansion: match config.mode {
            Mode::Single { collapsible } => ExpectedExpansion::Single { collapsible },
            Mode::Multiple => ExpectedExpansion::Multiple,
        },
        heading_level: config.level,
        announces_disclosure: true,
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }
}

fn missing(config: Config) -> Vec<MissingSemantics> {
    let runs: Vec<Vec<MissingSemantics>> = [true, false]
        .map(|fka| {
            let mut rt = runtime(config, fka);
            match check_pattern(&mut rt, Pattern::Accordion(Box::new(pattern(config)))) {
                Ok(report) | Err(PatternError::UnsupportedSemantics(report)) => {
                    assert!(report.assertions > 100, "fka={fka}: {}", report.assertions);
                    report.unsupported.iter().map(|u| u.semantics).collect()
                }
                other => panic!("full keyboard access {fka}: {other:?}"),
            }
        })
        .into();
    assert_eq!(
        runs[0], runs[1],
        "the same with and without keyboard access"
    );
    runs[0].clone()
}

#[test]
fn single_and_collapsible() {
    assert_eq!(missing(SINGLE), []);
}

#[test]
fn single_with_one_section_always_expanded() {
    let config = Config {
        mode: Mode::Single { collapsible: false },
        ..SINGLE
    };
    assert_eq!(missing(config), []);
}

#[test]
fn multiple_with_two_sections_expanded_at_first() {
    let config = Config {
        mode: Mode::Multiple,
        expanded: &["Shipping", "Support"],
        ..SINGLE
    };
    assert_eq!(missing(config), []);
}

#[test]
fn nothing_expanded_at_first_and_level_two_headings() {
    let config = Config {
        expanded: &[],
        level: Some(2),
        ..SINGLE
    };
    assert_eq!(missing(config), []);
}

#[test]
fn a_collapsible_is_one_section_with_no_heading() {
    let config = Config {
        rows: order_details,
        mode: Mode::Multiple,
        expanded: &[],
        level: None,
    };
    assert_eq!(missing(config), []);
}

#[test]
fn a_disabled_section_expanded_at_first_collapses_when_another_expands() {
    let config = Config {
        expanded: &["Warranty"],
        ..SINGLE
    };
    assert_eq!(missing(config), []);
}

#[test]
fn group_header_and_separator_rows_are_no_sections() {
    let config = Config {
        rows: grouped_faq,
        ..SINGLE
    };
    assert_eq!(missing(config), []);
}
