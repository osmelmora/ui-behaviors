mod common;

use common::*;
use ui_behaviors::{Cursor, Disabled, RowKind};

fn on(rows: &[Row], label: &'static str, disabled: Disabled) -> Cursor<&'static str> {
    Cursor::at(rows, &label, disabled).expect("a row that takes the cursor")
}

fn resolved(
    cursor: &Cursor<&'static str>,
    rows: &[Row],
    disabled: Disabled,
) -> Option<&'static str> {
    cursor.index_in(rows, disabled).map(|i| rows[i].label)
}

#[test]
fn a_cursor_is_taken_only_by_a_row_its_rule_lets_in() {
    let rows = rows("#Fruit, Apple, !Apricot, ~Line, Banana");
    for disabled in [Disabled::Skip, Disabled::Focus] {
        assert!(
            Cursor::at(&rows[..], &"Fruit", disabled).is_none(),
            "a header"
        );
        assert!(
            Cursor::at(&rows[..], &"Line", disabled).is_none(),
            "a separator"
        );
        assert!(
            Cursor::at(&rows[..], &"Cherry", disabled).is_none(),
            "no row holds it"
        );
    }
    assert!(Cursor::at(&rows[..], &"Apricot", Disabled::Skip).is_none());
    let apricot = on(&rows, "Apricot", Disabled::Focus);
    assert_eq!(*apricot.key(), "Apricot");
    assert_eq!(apricot.index_in(&rows[..], Disabled::Focus), Some(2));
}

#[test]
fn a_cursor_follows_its_row_when_the_rows_move() {
    let mut rows = rows("Apple, Banana, Cherry");
    let cursor = on(&rows, "Banana", Disabled::Skip);
    rows.reverse();
    assert_eq!(resolved(&cursor, &rows, Disabled::Skip), Some("Banana"));
    assert_eq!(cursor.index_in(&rows[..], Disabled::Skip), Some(1));
    rows.rotate_left(1);
    assert_eq!(cursor.index_in(&rows[..], Disabled::Skip), Some(0));
}

#[test]
fn a_removed_row_gives_way_to_the_row_after_its_last_place_else_the_one_before() {
    let mut rows = rows("Apple, Banana, Cherry, Date");
    let cherry = on(&rows, "Cherry", Disabled::Skip);
    let date = on(&rows, "Date", Disabled::Skip);
    rows.retain(|r| r.label != "Cherry");
    assert_eq!(resolved(&cherry, &rows, Disabled::Skip), Some("Date"));
    rows.retain(|r| r.label != "Date");
    assert_eq!(
        resolved(&date, &rows, Disabled::Skip),
        Some("Banana"),
        "past the end: the last row"
    );
}

#[test]
fn a_row_disabled_under_skip_gives_way_and_under_focus_keeps_the_cursor() {
    let mut rows = rows("Apple, Banana, Cherry, Date");
    let cherry = on(&rows, "Cherry", Disabled::Skip);
    rows[2].disabled = true;
    assert_eq!(resolved(&cherry, &rows, Disabled::Focus), Some("Cherry"));
    assert_eq!(resolved(&cherry, &rows, Disabled::Skip), Some("Date"));
    rows[3].disabled = true;
    assert_eq!(
        resolved(&cherry, &rows, Disabled::Skip),
        Some("Banana"),
        "nothing enabled after it: the nearest before"
    );
}

#[test]
fn a_row_that_becomes_a_header_or_a_separator_gives_way_under_either_rule() {
    let mut rows = rows("Apple, Banana, Cherry");
    let banana = on(&rows, "Banana", Disabled::Focus);
    rows[1].kind = RowKind::GroupHeader;
    assert_eq!(resolved(&banana, &rows, Disabled::Focus), Some("Cherry"));
    rows[2].kind = RowKind::Separator;
    assert_eq!(resolved(&banana, &rows, Disabled::Focus), Some("Apple"));
}

#[test]
fn no_row_that_takes_the_cursor_resolves_to_none() {
    let mut rows = rows("Apple, Banana");
    let cursor = on(&rows, "Banana", Disabled::Skip);
    rows.iter_mut().for_each(|r| r.disabled = true);
    assert_eq!(cursor.index_in(&rows[..], Disabled::Skip), None);
    assert_eq!(cursor.recovered(&rows[..], Disabled::Skip), None);
    rows.clear();
    assert_eq!(cursor.index_in(&rows[..], Disabled::Focus), None);
}

#[test]
fn a_recovered_cursor_stays_where_it_settled() {
    let mut rows = rows("Apple, Banana, Cherry");
    let banana = on(&rows, "Banana", Disabled::Skip);
    let gone = rows.remove(1);
    let settled = banana
        .recovered(&rows[..], Disabled::Skip)
        .expect("Cherry takes it");
    assert_eq!(*settled.key(), "Cherry");
    assert_eq!(
        settled.recovered(&rows[..], Disabled::Skip),
        Some(settled.clone()),
        "a second recovery changes nothing"
    );
    rows.insert(1, gone);
    assert_eq!(resolved(&banana, &rows, Disabled::Skip), Some("Banana"));
    assert_eq!(
        resolved(&settled, &rows, Disabled::Skip),
        Some("Cherry"),
        "Banana back doesn't pull the settled cursor back"
    );
}
