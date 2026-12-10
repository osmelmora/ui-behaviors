use crate::common;

use common::menubar::{App, clamped, runtime, vertical};
use rune_ui_behaviors::testing::{
    ExpectedBarItem, ExpectedEdge, ExpectedMenuItem, ExpectedMenuKind, ExpectedOrientation,
    MenubarPattern, Pattern, PatternReport, TypeaheadStep, check_pattern,
};
use ui_behaviors::Menubar as State;
use ui_behaviors::menu::ItemKind;

fn item(name: &str, kind: ExpectedMenuKind) -> ExpectedMenuItem {
    let (name, enabled) = match name.strip_prefix('!') {
        Some(name) => (name, false),
        None => (name, true),
    };
    ExpectedMenuItem {
        name: name.into(),
        enabled,
        closes: matches!(kind, ExpectedMenuKind::Action),
        kind,
    }
}

fn action(name: &str) -> ExpectedMenuItem {
    item(name, ExpectedMenuKind::Action)
}

fn profile(name: &str, checked: bool) -> ExpectedMenuItem {
    let group = "profile".into();
    item(name, ExpectedMenuKind::Radio { group, checked })
}

fn typing(text: &str, expect: &str) -> TypeaheadStep {
    TypeaheadStep {
        text: text.into(),
        after_pause: true,
        expect: expect.into(),
    }
}

fn bar_item(
    name: &str,
    enabled: bool,
    menu: Vec<ExpectedMenuItem>,
    typeahead: Vec<TypeaheadStep>,
) -> ExpectedBarItem {
    ExpectedBarItem {
        key: format!("editor/row/{name}"),
        name: name.into(),
        enabled,
        menu,
        typeahead,
    }
}

fn items() -> Vec<ExpectedBarItem> {
    let share = vec![action("Email link"), action("Messages")];
    vec![
        bar_item(
            "File",
            true,
            vec![
                action("New Tab"),
                action("New Window"),
                item("Share", ExpectedMenuKind::Submenu(share)),
                action("Print…"),
            ],
            vec![typing("p", "Print…"), typing("n", "New Tab")],
        ),
        bar_item(
            "Edit",
            true,
            vec![action("Undo"), action("!Redo"), action("Cut")],
            vec![typing("c", "Cut")],
        ),
        bar_item(
            "View",
            true,
            vec![
                action("Show bookmarks"),
                item(
                    "Show full URLs",
                    ExpectedMenuKind::Checkbox { checked: false },
                ),
            ],
            vec![typing("show f", "Show full URLs")],
        ),
        bar_item(
            "Profiles",
            true,
            vec![
                profile("Hollis", false),
                profile("Inès", true),
                profile("Kofi", false),
            ],
            vec![typing("k", "Kofi")],
        ),
        bar_item("Help", false, vec![action("About")], Vec::new()),
    ]
}

fn pattern(orientation: ExpectedOrientation, rtl: bool, edge: ExpectedEdge) -> Pattern {
    Pattern::Menubar(Box::new(MenubarPattern {
        menubar_key: "editor".into(),
        name: "Editor".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        outside_key: "outside".into(),
        log_key: "log".into(),
        items: items(),
        orientation,
        rtl,
        edge,
        rest: 0.3,
    }))
}

fn passes(app: App, pattern: Pattern) -> PatternReport {
    let mut rt = runtime(app);
    match check_pattern(&mut rt, pattern) {
        Ok(report) => report,
        Err(error) => panic!("{error:#?}"),
    }
}

#[test]
fn a_horizontal_menubar_passes_the_menubar_pattern() {
    let report = passes(
        App::default(),
        pattern(ExpectedOrientation::Horizontal, false, ExpectedEdge::Wrap),
    );
    assert!(report.assertions > 1000, "{}", report.assertions);
}

#[test]
fn a_right_to_left_menubar_passes_the_menubar_pattern() {
    let app = App {
        rtl: true,
        ..App::default()
    };
    passes(
        app,
        pattern(ExpectedOrientation::Horizontal, true, ExpectedEdge::Wrap),
    );
}

#[test]
fn a_vertical_menubar_passes_the_menubar_pattern() {
    passes(
        App::new(vertical()),
        pattern(ExpectedOrientation::Vertical, false, ExpectedEdge::Wrap),
    );
}

#[test]
fn a_menubar_whose_arrows_stop_at_the_ends_passes_the_menubar_pattern() {
    passes(
        App::new(clamped()),
        pattern(ExpectedOrientation::Horizontal, false, ExpectedEdge::Clamp),
    );
}

#[test]
fn a_menu_whose_one_item_opens_a_submenu_passes_the_menubar_pattern() {
    for (orientation, bar) in [
        (ExpectedOrientation::Horizontal, State::new()),
        (ExpectedOrientation::Vertical, vertical()),
    ] {
        let mut app = App::new(bar);
        app.rows[0].sub.retain(|row| row.kind == ItemKind::Submenu);
        let mut fixture = pattern(orientation, false, ExpectedEdge::Wrap);
        if let Pattern::Menubar(p) = &mut fixture {
            let file = &mut p.items[0];
            file.menu
                .retain(|item| matches!(item.kind, ExpectedMenuKind::Submenu(_)));
            file.typeahead.clear();
        }
        passes(app, fixture);
    }
}
