use crate::common;

use common::drive::{drawn, focused, named, settle};
use common::{
    FRAME, FRUIT, Fruit, GROUPED, Show, app, fruit, grouped_options,
    grouped_with_headers_of_no_option, runtime,
};
use rune::{Key, KeyEvent, Mods};
use rune_ui_behaviors::testing::{
    ExpectedMenuItem, ExpectedMenuKind, ExpectedOption, MenuButtonPattern, Pattern, PatternError,
    PatternReport, PopupFixture, SelectPattern, TypeaheadStep, check_pattern,
};
use ui_behaviors::select::Input;
use ui_behaviors::{RowKind, Select};

fn fixture(trigger: &str, name: &str) -> PopupFixture {
    PopupFixture {
        trigger_key: trigger.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        name: name.into(),
        outside_key: "outside".into(),
        log_key: "log".into(),
    }
}

fn typed(text: &str, after_pause: bool, expect: &str) -> TypeaheadStep {
    TypeaheadStep {
        text: text.into(),
        after_pause,
        expect: expect.into(),
    }
}

fn select_pattern(value: &str) -> SelectPattern {
    SelectPattern {
        fixture: fixture("fruit", "Fruit"),
        options: FRUIT
            .iter()
            .map(|&(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .collect(),
        value: Some(value.into()),
        multiple: None,
        disabled: false,
        closed_typeahead: Vec::new(),
        open_typeahead: vec![
            typed("b", false, "Banana"),
            typed("b", false, "Blueberry"),
            typed("c", true, "Cherry"),
            typed("b", true, "Banana"),
            typed("l", false, "Blueberry"),
        ],
        page_down_from_first: "Cherry".into(),
    }
}

fn item(name: &str, enabled: bool, kind: ExpectedMenuKind, closes: bool) -> ExpectedMenuItem {
    ExpectedMenuItem {
        name: name.into(),
        enabled,
        kind,
        closes,
    }
}

fn menu_pattern() -> MenuButtonPattern {
    let sort = |checked| ExpectedMenuKind::Radio {
        group: "sort".into(),
        checked,
    };
    let checkbox = ExpectedMenuKind::Checkbox { checked: false };
    MenuButtonPattern {
        fixture: fixture("edit", "Edit"),
        items: vec![
            item("Cut", true, ExpectedMenuKind::Action, true),
            item("Copy", false, ExpectedMenuKind::Action, true),
            item("Hidden", true, checkbox.clone(), false),
            item("Name", true, sort(true), false),
            item("Size", true, sort(false), false),
            item("Refresh", true, ExpectedMenuKind::Action, false),
            item("Wrap", true, checkbox, true),
        ],
        typeahead: vec![
            typed("c", false, "Copy"),
            typed("c", false, "Cut"),
            typed("s", true, "Size"),
            typed("r", true, "Refresh"),
            typed("e", false, "Refresh"),
            typed("h", true, "Hidden"),
        ],
    }
}

fn passes(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    }
}

#[test]
fn select_passes_the_select_pattern() {
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    let pattern = SelectPattern {
        closed_typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("c", true, "Cherry"),
            typed("a", true, "Apple"),
            typed("p", false, "Apple"),
        ],
        ..select_pattern("Banana")
    };
    let report = passes(check_pattern(&mut rt, Pattern::Select(pattern)));
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_select_whose_value_is_disabled_passes_the_select_pattern() {
    let mut rt = runtime(app(Show::Select, Some("Apricot")));
    passes(check_pattern(
        &mut rt,
        Pattern::Select(select_pattern("Apricot")),
    ));
}

#[test]
fn a_disabled_select_passes_as_one_that_cannot_open() {
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    rt.update(|s, tx| fruit().dispatch(s, Input::SetDisabled(true), tx));
    rt.frame(FRAME);
    let pattern = SelectPattern {
        disabled: true,
        ..select_pattern("Banana")
    };
    passes(check_pattern(&mut rt, Pattern::Select(pattern)));
}

#[test]
fn menu_button_passes_the_menu_button_pattern() {
    let mut rt = runtime(app(Show::Menu, None));
    let report = passes(check_pattern(&mut rt, Pattern::MenuButton(menu_pattern())));
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_behavior_failure_names_its_step() {
    let step = |result: Result<PatternReport, PatternError>| match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected a failed assertion: {other:?}"),
    };

    let mut enabled = select_pattern("Banana");
    enabled.options[1].enabled = true;
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::Select(enabled))),
        "Apricot: disabled"
    );

    let mut elsewhere = select_pattern("Cherry");
    elsewhere.value = Some("Cherry".into());
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::Select(elsewhere))),
        "closed: the trigger shows the value"
    );

    let mut closes = menu_pattern();
    closes.items[2].closes = true;
    let mut rt = runtime(app(Show::Menu, None));
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::MenuButton(closes))),
        "Enter on Hidden: trigger is collapsed"
    );

    let mut focusable = menu_pattern();
    focusable.items[1].enabled = true;
    let mut rt = runtime(app(Show::Menu, None));
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::MenuButton(focusable))),
        "Enter opens the menu: Copy: disabled"
    );
}

#[test]
fn a_grouped_select_passes_the_select_pattern() {
    let mut grouped = app(Show::Select, Some("Banana"));
    grouped.fruits = GROUPED.map(Fruit::from).into();
    let mut rt = runtime(grouped);
    let pattern = SelectPattern {
        options: grouped_options(),
        page_down_from_first: "Banana".into(),
        closed_typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("q", true, "Quince"),
            typed("p", true, "Quince"),
        ],
        open_typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("p", true, "Banana"),
            typed("q", true, "Quince"),
        ],
        ..select_pattern("Banana")
    };
    let report = passes(check_pattern(&mut rt, Pattern::Select(pattern)));
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_select_header_with_no_option_after_it_is_drawn_and_reads_nothing() {
    let mut grouped = app(Show::Select, Some("Banana"));
    grouped.fruits = grouped_with_headers_of_no_option();
    let mut rt = runtime(grouped);
    rt.update(|_, tx| tx.focus("fruit", true));
    rt.frame(FRAME);
    rt.key(KeyEvent {
        key: Key::Down,
        mods: Mods::default(),
    });
    settle(&mut rt);
    let tree = rt.accessibility_json();
    for group in ["Pome", "Berries"] {
        assert_eq!(named(&tree, group)[0]["role"], "group", "{group}");
    }
    for empty in ["Citrus", "Nuts"] {
        assert_eq!(
            named(&tree, empty),
            Vec::<&rune::rune_json::Value>::new(),
            "{empty}"
        );
        assert!(
            drawn(&rt, &format!("fruit/row/{empty}")),
            "{empty} is drawn"
        );
    }
}

fn key(rt: &mut rune::Runtime<common::App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

#[test]
fn an_open_selects_focused_option_keeps_focus_as_it_moves_into_and_out_of_a_group() {
    let mut grouped = app(Show::Select, Some("Blueberry"));
    grouped.fruits = GROUPED.map(Fruit::from).into();
    let mut rt = runtime(grouped);
    rt.update(|_, tx| tx.focus("fruit", true));
    rt.frame(FRAME);
    key(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Blueberry(ring)");

    rt.update(|s, _| s.fruits.retain(|f| f.name != "Berries"));
    settle(&mut rt);
    assert_eq!(
        focused(&rt),
        "fruit/row/Blueberry(ring)",
        "out of its group"
    );
    key(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");

    rt.update(|s, _| {
        let banana = s.fruits.iter().position(|f| f.name == "Banana").unwrap();
        s.fruits.insert(
            banana,
            Fruit::from(("Tropical", true, RowKind::GroupHeader)),
        );
    });
    settle(&mut rt);
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)", "into a new group");
    key(&mut rt, Key::Up);
    assert_eq!(focused(&rt), "fruit/row/Blueberry(ring)");
}

fn multiple_pattern(values: &[&str]) -> SelectPattern {
    SelectPattern {
        value: None,
        multiple: Some(values.iter().map(|&v| v.into()).collect()),
        ..select_pattern("Banana")
    }
}

fn multiple_app(values: &[&'static str]) -> common::App {
    let mut app = app(Show::Select, None);
    app.fruit = Select::multiple(values.iter().copied());
    app
}

#[test]
fn a_multiple_select_passes_the_select_pattern() {
    let mut rt = runtime(multiple_app(&["Cherry", "Apricot", "Banana"]));
    let pattern = multiple_pattern(&["Cherry", "Apricot", "Banana"]);
    let report = passes(check_pattern(&mut rt, Pattern::Select(pattern)));
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_multiple_select_whose_last_press_leaves_no_values_passes_the_select_pattern() {
    let values = &["Apple", "Banana"];
    let mut rt = runtime(multiple_app(values));
    passes(check_pattern(
        &mut rt,
        Pattern::Select(multiple_pattern(values)),
    ));
}

#[test]
fn a_multiple_select_with_no_values_passes_the_select_pattern() {
    let mut rt = runtime(multiple_app(&[]));
    passes(check_pattern(
        &mut rt,
        Pattern::Select(multiple_pattern(&[])),
    ));
}

#[test]
fn a_grouped_multiple_select_passes_the_select_pattern() {
    let mut grouped = multiple_app(&["Quince", "Pear"]);
    grouped.fruits = GROUPED.map(Fruit::from).into();
    let mut rt = runtime(grouped);
    let pattern = SelectPattern {
        options: grouped_options(),
        page_down_from_first: "Banana".into(),
        open_typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("q", true, "Quince"),
        ],
        ..multiple_pattern(&["Quince", "Pear"])
    };
    passes(check_pattern(&mut rt, Pattern::Select(pattern)));
}

const LONG: [&str; 12] = [
    "Apple",
    "Apricot",
    "Banana",
    "Blueberry",
    "Cherry",
    "Date",
    "Fig",
    "Grape",
    "Kiwi",
    "Lemon",
    "Lime",
    "Mango",
];

#[test]
fn a_multiple_select_longer_than_a_page_passes_the_select_pattern() {
    let mut long = multiple_app(&["Banana"]);
    long.fruits = LONG.map(|name| Fruit::from((name, true))).into();
    let mut rt = runtime(long);
    rt.set_viewport((320.0, 600.0), 1.0);
    rt.frame(FRAME);
    let pattern = SelectPattern {
        options: LONG
            .map(|name| ExpectedOption {
                name: name.into(),
                enabled: true,
                group: None,
            })
            .into(),
        page_down_from_first: "Lime".into(),
        ..multiple_pattern(&["Banana"])
    };
    passes(check_pattern(&mut rt, Pattern::Select(pattern)));
}

#[test]
fn a_disabled_multiple_select_passes_as_one_that_cannot_open() {
    let mut rt = runtime(multiple_app(&["Cherry", "Apple"]));
    rt.update(|s, tx| fruit().dispatch(s, Input::SetDisabled(true), tx));
    rt.frame(FRAME);
    let pattern = SelectPattern {
        disabled: true,
        ..multiple_pattern(&["Cherry", "Apple"])
    };
    passes(check_pattern(&mut rt, Pattern::Select(pattern)));
}

#[test]
fn a_multiple_failure_names_its_step() {
    let step = |result: Result<PatternReport, PatternError>| match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected a failed assertion: {other:?}"),
    };

    let mut rt = runtime(multiple_app(&["Cherry", "Apple"]));
    assert_eq!(
        step(check_pattern(
            &mut rt,
            Pattern::Select(multiple_pattern(&["Apple", "Cherry"]))
        )),
        "closed: the trigger shows the value",
        "the values' order"
    );

    let mut rt = runtime(app(Show::Select, Some("Banana")));
    assert_eq!(
        step(check_pattern(
            &mut rt,
            Pattern::Select(multiple_pattern(&["Banana"]))
        )),
        "typing \"A\" on a multiple select's closed trigger: the app's callback log",
        "a single select"
    );

    let mut rt = runtime(multiple_app(&["Banana"]));
    let typing = SelectPattern {
        closed_typeahead: vec![typed("c", false, "Cherry")],
        ..multiple_pattern(&["Banana"])
    };
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::Select(typing))),
        "fixture: a multiple select pattern"
    );
}
