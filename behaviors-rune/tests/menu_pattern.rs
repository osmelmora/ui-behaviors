mod common;

use behaviors_rune::testing::{
    ContextMenuPattern, ExpectedMenuItem, ExpectedMenuKind, MenuButtonPattern, MissingSemantics,
    Pattern, PatternError, PatternReport, PopupFixture, SubmenuPattern, check_pattern,
};
use common::menus::{App, AreaIn, SIZE, runtime};

fn item(name: &str, kind: ExpectedMenuKind) -> ExpectedMenuItem {
    let (name, enabled) = match name.strip_prefix('!') {
        Some(name) => (name, false),
        None => (name, true),
    };
    ExpectedMenuItem {
        name: name.into(),
        enabled,
        closes: kind == ExpectedMenuKind::Action,
        kind,
    }
}

fn action(name: &str) -> ExpectedMenuItem {
    item(name, ExpectedMenuKind::Action)
}

fn submenu(name: &str, items: Vec<ExpectedMenuItem>) -> ExpectedMenuItem {
    item(name, ExpectedMenuKind::Submenu(items))
}

fn items() -> Vec<ExpectedMenuItem> {
    let sort = |name, checked| {
        let group = "sort".into();
        item(name, ExpectedMenuKind::Radio { group, checked })
    };
    let more = vec![
        item("Wrap", ExpectedMenuKind::Checkbox { checked: false }),
        sort("Name", false),
        sort("Size", false),
        submenu("Deep", vec![action("Leaf")]),
    ];
    vec![
        action("New"),
        submenu(
            "Share",
            vec![action("!Chat"), action("Mail"), submenu("More", more)],
        ),
        submenu("Export", vec![action("PDF"), action("PNG")]),
        submenu("!Locked", vec![action("Never")]),
        submenu("Empty", vec![action("!Gone"), action("!Lost")]),
        action("Quit"),
    ]
}

fn submenus(rtl: bool) -> SubmenuPattern {
    SubmenuPattern {
        fixture: PopupFixture {
            trigger_key: "edit".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "Edit".into(),
            outside_key: "outside".into(),
            log_key: "log".into(),
        },
        items: items(),
        rtl,
        open_delay: 0.1,
        rest: 0.3,
    }
}

fn context_menu() -> ContextMenuPattern {
    ContextMenuPattern {
        area_key: "files".into(),
        name: "File actions".into(),
        before_key: "before".into(),
        inner_key: "second".into(),
        outside_key: "outside".into(),
        log_key: "log".into(),
        items: items(),
    }
}

fn unsupported(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected every check to pass and semantics to be missing: {other:?}"),
    }
}

fn failed_at(result: Result<PatternReport, PatternError>) -> String {
    match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected a failed assertion: {other:?}"),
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
fn a_menu_with_submenus_passes_the_submenu_pattern_in_both_directions() {
    for rtl in [false, true] {
        let mut rt = runtime(App {
            rtl,
            indent: 240.0,
            ..App::default()
        });
        let report = unsupported(check_pattern(&mut rt, Pattern::Submenu(submenus(rtl))));
        assert_eq!(
            missing(&report),
            [
                (Some("edit"), MissingSemantics::HasPopup),
                (Some("edit"), MissingSemantics::ExpandedWhileOpen),
                (Some("edit/row/Share"), MissingSemantics::HasPopup),
                (Some("edit/sub/Share"), MissingSemantics::Owns),
            ],
            "pinned: a Rune change here is a diff to review"
        );
        assert!(
            report.assertions > 200,
            "rtl {rtl}: {} assertions",
            report.assertions
        );
    }
}

#[test]
fn a_context_menu_passes_the_context_menu_pattern() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        ..App::default()
    });
    let report = unsupported(check_pattern(&mut rt, Pattern::ContextMenu(context_menu())));
    assert_eq!(
        missing(&report),
        [(Some("files"), MissingSemantics::ContextMenuSwitch)],
        "pinned: opening another area's menu in the same click is not built"
    );
    assert!(report.assertions > 50, "{} assertions", report.assertions);
}

#[test]
fn a_wide_context_menu_passes_the_context_menu_pattern() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        context_menu_width: 240.0,
        ..App::default()
    });
    let report = unsupported(check_pattern(&mut rt, Pattern::ContextMenu(context_menu())));
    assert_eq!(
        missing(&report),
        [(Some("files"), MissingSemantics::ContextMenuSwitch)]
    );
}

#[test]
fn a_submenu_behavior_failure_comes_before_the_missing_semantics() {
    let app = || App {
        indent: 240.0,
        ..App::default()
    };

    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(submenus(true)))),
        "the forward arrow on Share: the open menus, by name",
        "a left to right menu checked as right to left"
    );

    let mut slow = submenus(false);
    slow.open_delay = 0.2;
    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(slow))),
        "the pointer keeps moving over Share: the open menus, by name",
        "the menu opens its submenu sooner than the pattern says"
    );

    let mut patient = submenus(false);
    patient.rest = 0.5;
    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(patient))),
        "just short of the rest time over Export: the open menus, by name",
        "the crossing gives up sooner than the pattern says"
    );

    let mut enabled = submenus(false);
    enabled.items[1] = submenu(
        "Share",
        vec![action("Chat"), action("Mail"), action("More")],
    );
    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(enabled))),
        "the forward arrow on Share: what has focus",
        "Chat is disabled, so the submenu opens on Mail"
    );
}

#[test]
fn a_submenu_with_no_room_on_its_side_fails_the_placement_check() {
    let mut rt = runtime(App {
        indent: SIZE.0 - 160.0,
        ..App::default()
    });
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(submenus(false)))),
        "the forward arrow on Share: the submenu starts at its item's right edge"
    );
}

#[test]
fn a_fixture_the_pattern_cannot_use_fails_as_a_fixture() {
    let mut one_submenu = submenus(false);
    one_submenu
        .items
        .retain(|item| item.name == "Share" || item.name == "Quit");
    let mut rt = runtime(App::default());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(one_submenu))),
        "fixture"
    );

    let mut no_action = submenus(false);
    no_action.items = vec![
        submenu("Empty", vec![action("!Gone"), action("!Lost")]),
        action("Quit"),
        submenu("Other", vec![action("!Never")]),
    ];
    let mut rt = runtime(App::default());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::Submenu(no_action))),
        "fixture"
    );

    let flat = MenuButtonPattern {
        fixture: submenus(false).fixture,
        items: items(),
        typeahead: Vec::new(),
    };
    let mut rt = runtime(App::default());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::MenuButton(flat))),
        "fixture: the menu button pattern covers no submenu item"
    );

    let mut disabled_first = context_menu();
    disabled_first.items[0].enabled = false;
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        ..App::default()
    });
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::ContextMenu(disabled_first))),
        "fixture"
    );
}

#[test]
fn a_context_menu_behavior_failure_comes_before_the_missing_semantics() {
    let app = || App {
        area: Some(AreaIn::Page),
        ..App::default()
    };

    let mut renamed = context_menu();
    renamed.name = "Files".into();
    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::ContextMenu(renamed))),
        "a right-click in the area: the open menus, by name"
    );

    let mut from_outside = context_menu();
    from_outside.inner_key = "before".into();
    let mut rt = runtime(app());
    assert_eq!(
        failed_at(check_pattern(&mut rt, Pattern::ContextMenu(from_outside))),
        "Shift+F10 inside the area: the open menus, by name",
        "the keyboard opens the menu only from inside its area"
    );
}
