use crate::common;

use std::cell::RefCell;

use common::drive::{FRAME, focus, focused, has, node, plain, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{Accordion, lens};
use ui_behaviors::accordion::Mode;
use ui_behaviors::{Item, RowKind};

fn stop<S: 'static>(key: impl Into<String>) -> El {
    let key = key.into();
    el().key(key.clone())
        .label(key)
        .role("button")
        .focusable(true)
        .size(80.0, 24.0)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

fn said<S: 'static>(rt: &Runtime<S>) -> String {
    fn walk(v: &Value) -> Option<String> {
        if v["role"] == "status" && v.get("key").is_none() {
            return v["name"].as_str().map(str::to_owned);
        }
        v["children"].as_array()?.iter().find_map(walk)
    }
    walk(&rt.accessibility_json())
        .unwrap_or_default()
        .trim_end_matches('\u{200B}')
        .to_owned()
}

fn region_names<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        if v["role"] == "region" {
            out.push(v["name"].as_str().unwrap_or_default().to_owned());
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

struct Question {
    id: &'static str,
    asks: &'static str,
    answer: &'static str,
    kind: RowKind,
}

impl Item for Question {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.id
    }
    fn label(&self) -> &str {
        self.asks
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

struct Faq {
    questions: Vec<Question>,
    open: ui_behaviors::Accordion<&'static str>,
    says: bool,
    changes: Vec<(&'static str, bool)>,
    built: RefCell<Vec<&'static str>>,
}

fn faq() -> Accordion<Faq, Vec<Question>> {
    Accordion::new("faq", lens!(Faq => questions, open))
        .header(|_, question| text(question.label.to_string()).size(200.0, 24.0))
        .on_change(|s: &mut Faq, id, expanded, _: &mut Tx| s.changes.push((id, expanded)))
}

fn faq_view(s: &Faq, cx: &mut Cx<Faq>) -> El {
    let parts = faq().announce_disclosure(s.says).view(s, cx, |id| {
        s.built.borrow_mut().push(id);
        let question = s
            .questions
            .iter()
            .find(|q| q.id == *id)
            .expect("a question");
        col()
            .child(text(question.answer))
            .child(stop::<Faq>(format!("{id}-help")))
    });
    let expand_all = el()
        .key("expand-all")
        .role("button")
        .label("Expand all")
        .size(80.0, 24.0)
        .on_press(|s: &mut Faq| {
            let all = s.questions.iter().map(|q| q.id);
            s.open.set_expanded(all);
        });
    col()
        .instant_changes()
        .child(stop::<Faq>("before"))
        .children(
            parts
                .into_iter()
                .flat_map(|part| [Some(part.header), part.panel])
                .flatten(),
        )
        .child(expand_all)
}

fn question(id: &'static str, asks: &'static str, answer: &'static str) -> Question {
    Question {
        id,
        asks,
        answer,
        kind: RowKind::Choice,
    }
}

fn faq_runtime(mode: Mode, says: bool) -> Runtime<Faq> {
    let questions = vec![
        question("shipping", "Do you ship abroad?", "We ship worldwide."),
        question("returns", "Can I return an item?", "Within thirty days."),
        question("support", "How do I reach you?", "Write to us any time."),
    ];
    faq_runtime_of(mode, says, questions)
}

fn faq_runtime_of(mode: Mode, says: bool, questions: Vec<Question>) -> Runtime<Faq> {
    let app = Faq {
        questions,
        open: ui_behaviors::Accordion::new(mode, ["shipping"]),
        says,
        changes: Vec::new(),
        built: RefCell::new(Vec::new()),
    };
    let mut rt = Runtime::new(app, faq_view, (480.0, 320.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

#[test]
fn headers_sit_in_level_three_headings_and_the_open_panel_is_a_region_named_by_its_header() {
    let rt = faq_runtime(Mode::default(), false);
    let heading = node(&rt, "faq/heading/shipping");
    assert_eq!(
        (&heading["role"], &heading["level"]),
        (&"heading".into(), &3.into())
    );
    let header = node(&rt, "faq/header/shipping");
    assert_eq!(header["role"], "button");
    assert_eq!(header["name"], "Do you ship abroad?");
    assert_eq!(states(&header), ["expanded"]);
    assert_eq!(header["controls"][0], "faq/panel/shipping");
    assert_eq!(region_names(&rt), ["Do you ship abroad?"]);
    assert_eq!(states(&node(&rt, "faq/header/returns")), ["collapsed"]);
}

#[test]
fn opening_one_question_in_single_mode_reports_the_one_it_closed_first() {
    let mut rt = faq_runtime(Mode::default(), false);
    focus(&mut rt, "faq/header/returns");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.changes,
        [("shipping", false), ("returns", true)],
        "on_change runs for each section the user changed, the collapsed one first"
    );
    assert_eq!(region_names(&rt), ["Can I return an item?"]);
    assert_eq!(focused(&rt), "faq/header/returns(ring)");
}

#[test]
fn the_panel_builder_runs_once_per_expanded_section_in_row_order() {
    let mut rt = faq_runtime(Mode::Multiple, false);
    rt.accessibility_action("faq/header/support", Ak::Click, None);
    rt.frame(FRAME);
    rt.state.built.borrow_mut().clear();
    rt.invalidate();
    rt.frame(FRAME);
    assert_eq!(*rt.state.built.borrow(), ["shipping", "support"]);
}

#[test]
fn an_app_expand_all_opens_every_section_and_reports_no_change_and_says_nothing() {
    let mut rt = faq_runtime(Mode::Multiple, true);
    rt.accessibility_action("expand-all", Ak::Click, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(region_names(&rt).len(), 3);
    assert!(rt.state.changes.is_empty(), "on_change is the user's");
    assert_eq!(said(&rt), "", "the app words its own changes");
}

#[test]
fn announce_disclosure_says_the_new_state_of_the_section_the_user_turned() {
    let mut rt = faq_runtime(Mode::default(), true);
    focus(&mut rt, "faq/header/returns");
    plain(&mut rt, Key::Enter);
    assert_eq!(said(&rt), "Expanded");
    plain(&mut rt, Key::Text(" ".into()));
    assert_eq!(said(&rt), "Collapsed");

    let mut rt = faq_runtime(Mode::default(), false);
    focus(&mut rt, "faq/header/returns");
    plain(&mut rt, Key::Enter);
    assert_eq!(said(&rt), "", "turned off, the state alone is read");
}

#[test]
fn a_group_header_or_a_separator_row_is_no_section_and_takes_no_focus() {
    let questions = vec![
        Question {
            kind: RowKind::GroupHeader,
            ..question("orders", "Orders", "")
        },
        Question {
            kind: RowKind::Separator,
            ..question("rule", "", "")
        },
        question("shipping", "Do you ship abroad?", "We ship worldwide."),
    ];
    let mut rt = faq_runtime_of(Mode::Multiple, false, questions);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "faq/header/shipping(ring)");
    for key in ["faq/heading/orders", "faq/header/orders", "faq/header/rule"] {
        assert!(!has(&rt, key), "{key}");
    }
}

#[test]
fn a_panel_that_closes_while_it_holds_focus_returns_focus_to_its_header() {
    for (mode, header, action) in [
        (
            Mode::Single { collapsible: true },
            "faq/header/returns",
            Ak::Expand,
        ),
        (
            Mode::Single { collapsible: false },
            "faq/header/returns",
            Ak::Expand,
        ),
        (Mode::Multiple, "faq/header/shipping", Ak::Collapse),
    ] {
        let mut rt = faq_runtime(mode, false);
        focus(&mut rt, "shipping-help");
        rt.accessibility_action(header, action, None);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert!(!rt.state.open.is_expanded(&"shipping"), "{mode:?}");
        assert_eq!(focused(&rt), "faq/header/shipping(ring)", "{mode:?}");
    }
}

#[test]
fn focus_in_an_open_panel_stays_there_when_another_panel_closes() {
    let mut rt = faq_runtime(Mode::Multiple, false);
    rt.accessibility_action("faq/header/returns", Ak::Expand, None);
    rt.frame(FRAME);
    focus(&mut rt, "returns-help");
    rt.accessibility_action("faq/header/shipping", Ak::Collapse, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!rt.state.open.is_expanded(&"shipping"));
    assert_eq!(focused(&rt), "returns-help(ring)");
}

struct Order {
    details: Vec<Details>,
    shown: ui_behaviors::Accordion<&'static str>,
}

struct Details;

impl Item for Details {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        "details"
    }
    fn label(&self) -> &str {
        "Order details"
    }
}

fn order_runtime(shown: &[&'static str]) -> Runtime<Order> {
    let order = Order {
        details: vec![Details],
        shown: ui_behaviors::Accordion::new(Mode::Multiple, shown.iter().copied()),
    };
    let mut rt = Runtime::new(order, order_view, (320.0, 200.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn order_view(s: &Order, cx: &mut Cx<Order>) -> El {
    let parts = Accordion::new("order", lens!(Order => details, shown))
        .header(|_, details| text(details.label.to_string()).size(120.0, 24.0))
        .heading_level(None)
        .view(s, cx, |_| stop::<Order>("delivery-note"));
    let [details] = <[_; 1]>::try_from(parts).ok().expect("one section");
    col()
        .instant_changes()
        .child(stop::<Order>("before"))
        .child(details.header)
        .children(details.panel)
        .child(stop::<Order>("after"))
}

#[test]
fn a_collapsible_is_one_section_with_no_heading_whose_button_shows_its_panel() {
    let mut rt = order_runtime(&[]);
    assert!(!has(&rt, "order/heading/details"));
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "order/header/details(ring)");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.shown.is_expanded(&"details"));
    assert_eq!(region_names(&rt), ["Order details"]);
    plain(&mut rt, Key::Tab);
    assert_eq!(
        focused(&rt),
        "delivery-note(ring)",
        "Tab goes into the panel"
    );
}

type Close = fn(&mut Runtime<Order>);

#[test]
fn a_collapsible_whose_panel_holds_focus_returns_focus_to_its_button_as_it_closes() {
    let closes: [(&str, Close); 3] = [
        ("an assistive Click", |rt| {
            rt.accessibility_action("order/header/details", Ak::Click, None);
        }),
        ("an assistive Collapse", |rt| {
            rt.accessibility_action("order/header/details", Ak::Collapse, None);
        }),
        ("the app", |rt| {
            rt.update(|s, _| {
                s.shown.set_expanded([]);
            })
        }),
    ];
    for (closer, close) in closes {
        let mut rt = order_runtime(&["details"]);
        focus(&mut rt, "delivery-note");
        close(&mut rt);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert!(!rt.state.shown.is_expanded(&"details"), "{closer}");
        assert_eq!(focused(&rt), "order/header/details(ring)", "{closer}");
    }
}
