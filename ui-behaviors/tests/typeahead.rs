mod common;

use common::*;
use ui_behaviors::listbox::Input;
use ui_behaviors::{KeyName, Listbox, TypeaheadPolicy};

struct Case {
    rule: &'static str,
    rows: &'static str,
    from: Option<&'static str>,
    typed: &'static [(&'static str, f64)],
    want: Option<&'static str>,
}

#[rustfmt::skip]
const CASES: &[Case] = &[
    Case { rule: "a letter moves to the next row starting with it", rows: FRUIT, from: Some("Apple"), typed: &[("b", 0.0)], want: Some("Banana") },
    Case { rule: "a repeated letter cycles from after the active row", rows: FRUIT, from: Some("Apple"), typed: &[("b", 0.0), ("b", 0.1)], want: Some("Blueberry") },
    Case { rule: "cycling wraps past the end", rows: FRUIT, from: Some("Blueberry"), typed: &[("b", 0.0)], want: Some("Banana") },
    Case { rule: "cycling skips a disabled match and checks the active row last", rows: FRUIT, from: Some("Apple"), typed: &[("a", 0.0)], want: Some("Apple") },
    Case { rule: "a multi-letter query matches from the top", rows: "Bandana, Banana, Bangle", from: Some("Banana"), typed: &[("b", 0.0), ("a", 0.1)], want: Some("Bandana") },
    Case { rule: "a multi-letter query refines", rows: FRUIT, from: Some("Cherry"), typed: &[("b", 0.0), ("l", 0.1)], want: Some("Blueberry") },
    Case { rule: "matching ignores case", rows: "apple, BANANA", from: Some("apple"), typed: &[("B", 0.0)], want: Some("BANANA") },
    Case { rule: "a miss keeps the active row", rows: FRUIT, from: Some("Banana"), typed: &[("z", 0.0)], want: Some("Banana") },
    Case { rule: "a query extended into a miss keeps the active row", rows: FRUIT, from: Some("Apple"), typed: &[("b", 0.0), ("x", 0.1)], want: Some("Banana") },
    Case { rule: "the query is live at exactly the timeout", rows: FRUIT, from: Some("Apple"), typed: &[("b", 0.5), ("l", 1.5)], want: Some("Blueberry") },
    Case { rule: "the query expires just past the timeout", rows: FRUIT, from: Some("Apple"), typed: &[("b", 0.5), ("c", 1.5625)], want: Some("Cherry") },
];

#[rustfmt::skip]
const KIND_CASES: &[Case] = &[
    Case { rule: "a letter passes over a group header that starts with it", rows: "Apple, #Berries, Blueberry", from: Some("Apple"), typed: &[("b", 0.0)], want: Some("Blueberry") },
    Case { rule: "a letter passes over a separator that starts with it", rows: "Apple, ~bar, Banana", from: Some("Apple"), typed: &[("b", 0.0)], want: Some("Banana") },
    Case { rule: "a query only a group header matches is a miss", rows: "Apple, #Berries, Blueberry", from: Some("Apple"), typed: &[("b", 0.0), ("e", 0.1)], want: Some("Blueberry") },
];

#[test]
fn typeahead_table() {
    check(CASES);
}

#[test]
fn typeahead_passes_over_group_headers_and_separators() {
    check(KIND_CASES);
    let rows = rows("Apple, #Berries, ~Bar, Blueberry");
    assert_eq!(ui_behaviors::search(&rows, "ber", None), None);
    assert_eq!(ui_behaviors::search(&rows, "b", None), Some(3));
}

fn check(cases: &[Case]) {
    for case in cases {
        let rows = rows(case.rows);
        let mut lb = Listbox::single(false);
        if let Some(from) = case.from {
            go(&mut lb, &rows, from);
        }
        for &(text, now) in case.typed {
            let _ = typed(&mut lb, &rows, text, now);
        }
        assert_eq!(active(&lb, &rows), case.want, "{}", case.rule);
    }
}

#[test]
fn a_miss_passes_the_key_on_but_keeps_the_query() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    let out = typed(&mut lb, &rows, "z", 0.0);
    assert!(
        !out.handled,
        "an unmatched letter passes on, as Rune core's type-select does"
    );
    assert!(out.changes.typeahead);
    assert_eq!(lb.query(0.0), "z");
    assert!(
        typed(&mut lb, &rows, "c", 5.0).handled,
        "a match is consumed"
    );
}

#[test]
fn space_activates_and_never_extends_the_query() {
    let rows = rows("Be mine, Bean");
    let mut lb = Listbox::single(false);
    let _ = typed(&mut lb, &rows, "b", 0.0);
    assert_eq!(
        active(&lb, &rows),
        Some("Bean"),
        "b cycles past the active Be mine"
    );
    let out = lb.on_key(&rows, &press(KeyName::Space, PLAIN, 0.1), PAGE);
    assert!(out.handled);
    assert_eq!(selected(&lb, &rows), ["Bean"], "Space mid-query selects");
    let _ = typed(&mut lb, &rows, "e", 0.2);
    assert_eq!(lb.query(0.2), "be", "the query never took the space");
    assert_eq!(active(&lb, &rows), Some("Be mine"));
}

#[test]
fn whitespace_text_is_not_typeahead() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    let out = typed(&mut lb, &rows, "\t", 0.0);
    assert!(!out.handled && !out.changes.any());
}

#[test]
fn typeahead_off_leaves_letters_alone() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false).with_typeahead(TypeaheadPolicy::Off);
    let out = typed(&mut lb, &rows, "c", 0.0);
    assert!(!out.handled && !out.changes.any());
    assert_eq!(active(&lb, &rows), Some("Apple"));
}

#[test]
fn navigation_ends_the_query() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    let _ = typed(&mut lb, &rows, "b", 0.0);
    let out = key(&mut lb, &rows, KeyName::Down, PLAIN);
    assert!(out.changes.typeahead);
    assert_eq!(lb.query(0.0), "");
    let _ = typed(&mut lb, &rows, "a", 0.1);
    assert_eq!(
        active(&lb, &rows),
        Some("Apple"),
        "a starts a new query; ba would be Banana"
    );
    assert_eq!(lb.query(0.1), "a");
}

#[test]
fn the_wake_is_the_last_live_instant_and_tick_clears_once_after_it() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    assert_eq!(lb.next_wake(), None);
    let _ = typed(&mut lb, &rows, "b", 0.5);
    assert_eq!(lb.next_wake(), Some(1.5));
    assert!(
        !lb.apply(&rows, Input::Tick(1.5)).changes.typeahead,
        "still live at the boundary"
    );
    assert_eq!(lb.query(1.5), "b");
    assert!(
        lb.apply(&rows, Input::Tick(1.5625)).changes.typeahead,
        "cleared past it"
    );
    assert_eq!(lb.query(1.5625), "");
    assert_eq!(lb.next_wake(), None);
    assert!(
        !lb.apply(&rows, Input::Tick(1.6)).changes.any(),
        "a second tick is a no-op"
    );
}

#[test]
fn search_is_usable_on_its_own() {
    let rows = rows(FRUIT);
    assert_eq!(ui_behaviors::search(&rows, "bl", Some(4)), Some(3));
    assert_eq!(
        ui_behaviors::search(&rows, "BL", Some(4)),
        Some(3),
        "an uppercase query matches as its lowercase does"
    );
    assert_eq!(ui_behaviors::search(&rows, "a", Some(0)), Some(0));
    assert_eq!(ui_behaviors::search(&rows, "", Some(0)), None);
}
