mod common;

use behaviors::select::Input;
use behaviors_rune::testing::{
    ExpectedMenuItem, ExpectedMenuKind, ExpectedOption, MenuButtonPattern, MissingSemantics,
    Pattern, PatternError, PatternReport, PopupFixture, SelectPattern, TypeaheadStep,
    check_pattern,
};
use common::{FRAME, FRUIT, Show, app, fruit, runtime};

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

fn unsupported(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected every check to pass and semantics to be missing: {other:?}"),
    }
}

fn missing(report: &PatternReport) -> Vec<(Option<&str>, MissingSemantics)> {
    report
        .unsupported
        .iter()
        .map(|p| (p.node_key.as_deref(), p.semantics))
        .collect()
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
    let report = unsupported(check_pattern(&mut rt, Pattern::Select(pattern)));
    assert_eq!(
        missing(&report),
        [
            (Some("fruit"), MissingSemantics::HasPopup),
            (Some("fruit"), MissingSemantics::Controls),
            (Some("fruit"), MissingSemantics::ExpandedWhileOpen),
        ],
        "pinned: a Rune change here is a diff to review"
    );
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_select_whose_value_is_disabled_passes_the_select_pattern() {
    let mut rt = runtime(app(Show::Select, Some("Apricot")));
    let report = unsupported(check_pattern(
        &mut rt,
        Pattern::Select(select_pattern("Apricot")),
    ));
    assert_eq!(report.unsupported.len(), 3);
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
    let report = unsupported(check_pattern(&mut rt, Pattern::Select(pattern)));
    assert_eq!(
        missing(&report),
        [
            (Some("fruit"), MissingSemantics::HasPopup),
            (Some("fruit"), MissingSemantics::Controls),
        ],
        "it never opens, so the open trigger is never looked for"
    );
}

#[test]
fn menu_button_passes_the_menu_button_pattern() {
    let mut rt = runtime(app(Show::Menu, None));
    let report = unsupported(check_pattern(&mut rt, Pattern::MenuButton(menu_pattern())));
    assert_eq!(
        missing(&report),
        [
            (Some("edit"), MissingSemantics::HasPopup),
            (Some("edit"), MissingSemantics::ExpandedWhileOpen),
        ],
        "pinned: a Rune change here is a diff to review"
    );
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_behavior_failure_comes_before_the_missing_semantics() {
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
        "Enter on Hidden: one element keyed edit"
    );

    let mut focusable = menu_pattern();
    focusable.items[1].enabled = true;
    let mut rt = runtime(app(Show::Menu, None));
    assert_eq!(
        step(check_pattern(&mut rt, Pattern::MenuButton(focusable))),
        "Enter opens the menu: Copy: disabled"
    );
}
