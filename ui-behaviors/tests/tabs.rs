mod common;

use common::*;
use ui_behaviors::tabs::Outcome;
use ui_behaviors::{Edge, Effect, KeyName, LayoutDirection, Tabs};

fn arrow(
    tabs: &mut Tabs<&'static str>,
    rows: &[Row],
    on: &'static str,
    key: KeyName<'static>,
) -> Outcome<&'static str> {
    let press = press(key, PLAIN, 0.0);
    tabs.on_key(rows, &on, &press, LayoutDirection::LeftToRight)
}

fn focus(tab: &'static str) -> Vec<Effect<&'static str>> {
    vec![
        Effect::Focus {
            target: tab,
            visible: true,
        },
        Effect::Reveal { target: tab },
    ]
}

#[test]
fn arrows_pass_over_separator_rows() {
    let rows = rows("General, ~Line, Privacy, ~End");
    let mut tabs = Tabs::new(None);
    let out = arrow(&mut tabs, &rows, "General", KeyName::Right);
    assert_eq!(out.effects, focus("Privacy"));
    assert_eq!(out.changed, Some("Privacy"));
    let out = arrow(&mut tabs, &rows, "Privacy", KeyName::Right);
    assert_eq!(
        out.effects,
        focus("General"),
        "wraps past a trailing separator"
    );
    let out = arrow(&mut tabs, &rows, "General", KeyName::End);
    assert_eq!(out.effects, focus("Privacy"));

    let mut clamped = Tabs::new(None).with_edge(Edge::Clamp);
    let out = arrow(&mut clamped, &rows, "Privacy", KeyName::Right);
    assert!(out.handled && out.effects.is_empty(), "stays on Privacy");
}

#[test]
fn a_separator_or_group_header_row_is_never_the_selected_tab() {
    let rows = rows("~Line, #Account, General, Privacy");
    assert_eq!(Tabs::new(Some("Line")).selected(&rows), Some(2));
    assert_eq!(Tabs::new(Some("Account")).selected(&rows), Some(2));
    let mut tabs = Tabs::new(Some("Privacy"));
    for key in ["Line", "Account"] {
        let out = tabs.select(&rows, &key);
        assert!(!out.handled && out.changed.is_none(), "{key} is refused");
        assert_eq!(tabs.selected(&rows), Some(3));
    }
}
