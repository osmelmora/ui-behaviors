mod common;

use common::*;
use ui_behaviors::{CheckboxGroup, Coverage};

const COOKIES: &str = "#Needed, !Essential, ~line, Analytics, !Partners, Ads";

type Group = CheckboxGroup<&'static str>;

#[test]
fn the_parent_reads_mixed_until_every_box_is_checked_and_counts_disabled_ones() {
    let rows = rows("Cheese, Mushrooms, !Olives");
    let mut group = Group::new([]);
    assert_eq!(group.parent(&rows), Coverage::None);
    assert!(group.toggle(&rows, &"Cheese"));
    assert_eq!(group.parent(&rows), Coverage::Partial);
    assert!(group.toggle(&rows, &"Mushrooms"));
    assert_eq!(
        group.parent(&rows),
        Coverage::Partial,
        "Olives is unchecked"
    );
    assert!(group.set(["Cheese", "Mushrooms", "Olives"]));
    assert_eq!(group.parent(&rows), Coverage::All);
    assert!(group.set(["Olives"]));
    assert_eq!(group.parent(&rows), Coverage::Partial, "Olives is checked");
}

#[test]
fn a_locked_box_keeps_its_state_through_both_presses_on_the_parent() {
    let rows = rows(COOKIES);
    let mut group = Group::new(["Essential", "Ads"]);
    assert!(group.toggle_all(&rows));
    assert_eq!(group.keys(&rows), ["Essential", "Analytics", "Ads"]);
    assert_eq!(group.parent(&rows), Coverage::Partial, "Partners is off");
    assert!(group.toggle_all(&rows), "nothing is left to check");
    assert_eq!(group.keys(&rows), ["Essential"]);
    assert_eq!(group.parent(&rows), Coverage::Partial);
}

#[test]
fn a_press_on_a_box_flips_it_and_one_on_a_disabled_box_or_no_box_does_nothing() {
    let rows = rows(COOKIES);
    let mut group = Group::new(["Essential"]);
    assert!(group.toggle(&rows, &"Ads"));
    assert!(group.is_checked(&"Ads"));
    assert!(group.toggle(&rows, &"Ads"));
    assert!(!group.is_checked(&"Ads"));
    for key in ["Essential", "Partners", "Needed", "line", "Gone"] {
        assert!(!group.toggle(&rows, &key), "{key}");
    }
    assert!(group.is_checked(&"Essential"));
    assert_eq!(group.keys(&rows), ["Essential"]);
}

#[test]
fn with_no_enabled_box_the_parent_does_nothing() {
    let locked = rows("!Essential, !Partners");
    let mut group = Group::new(["Essential"]);
    assert!(!group.toggle_all(&locked));
    assert_eq!(group.keys(&locked), ["Essential"]);

    let none = rows("#Needed, ~line");
    let mut group = Group::new([]);
    assert!(!group.toggle_all(&none));
    assert_eq!(group.parent(&none), Coverage::None);
}

#[test]
fn a_key_that_leaves_the_rows_stays_checked_until_the_parent_is_pressed() {
    let (all, fewer) = (rows("Cheese, Mushrooms, Olives"), rows("Cheese, Mushrooms"));
    let mut group = Group::new(["Olives", "Cheese"]);
    assert_eq!(group.keys(&all), ["Cheese", "Olives"], "in row order");
    assert_eq!(group.keys(&fewer), ["Cheese"]);
    assert!(group.toggle(&fewer, &"Mushrooms"));
    assert_eq!(group.parent(&fewer), Coverage::All, "Olives doesn't count");
    assert_eq!(group.keys(&all), ["Cheese", "Mushrooms", "Olives"]);

    assert!(group.toggle_all(&fewer));
    assert!(group.keys(&all).is_empty(), "Olives is dropped too");
    assert!(group.set(["Olives"]));
    assert!(group.toggle_all(&fewer));
    assert_eq!(group.keys(&all), ["Cheese", "Mushrooms"]);
}

#[test]
fn set_reports_whether_the_checked_keys_changed() {
    let mut group = Group::new(["Cheese", "Olives"]);
    assert!(!group.set(["Olives", "Cheese", "Olives"]));
    assert!(group.set(["Olives"]));
    assert!(group.set([]));
    assert!(!group.set([]));
}

#[test]
fn from_any_state_presses_on_the_parent_check_then_uncheck_the_enabled_boxes_alone() {
    const NAMES: [&str; 4] = ["a", "b", "c", "d"];
    for state in 0..1_u32 << (2 * NAMES.len()) {
        let bit = |at: usize| state >> at & 1 == 1;
        let rows: Vec<Row> = NAMES
            .iter()
            .enumerate()
            .map(|(i, label)| Row {
                label,
                disabled: bit(i),
                kind: ui_behaviors::RowKind::Choice,
            })
            .collect();
        let start: Vec<&str> = (0..NAMES.len())
            .filter(|i| bit(NAMES.len() + i))
            .map(|i| NAMES[i])
            .collect();
        let (locked, free): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|row| row.disabled);
        let mut on = free.iter().all(|row| start.contains(&row.label));
        let mut group = Group::new(start.clone());
        for press in 1..=3 {
            assert_eq!(
                group.toggle_all(&rows),
                !free.is_empty(),
                "{start:?} {rows:?}"
            );
            on = !on;
            for row in &free {
                assert_eq!(
                    group.is_checked(&row.label),
                    on,
                    "{press}: {start:?} {rows:?}"
                );
            }
            for row in &locked {
                assert_eq!(
                    group.is_checked(&row.label),
                    start.contains(&row.label),
                    "{press}: {start:?} {rows:?}"
                );
            }
        }
    }
}
