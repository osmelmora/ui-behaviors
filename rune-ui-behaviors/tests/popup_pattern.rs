mod common;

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
use ui_behaviors::RowKind;
use ui_behaviors::select::Input;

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
        disabled: false,
        closed_typeahead: Vec::new(),
        open_typeahead: vec![
            typed("b", false, "Banana"),
            typed("b", false, "Blueberry"),
            typed("c", true, "Cherry"),
            typed("b", true, "Banana"),
            typed("l", false, "Blueberry"),
        ],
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
            Vec::<&serde_json::Value>::new(),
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
