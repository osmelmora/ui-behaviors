mod common;

use common::*;
use ui_behaviors::listbox::Input;
use ui_behaviors::{KeyName, Listbox};

#[test]
fn a_deleted_active_row_falls_to_the_row_that_took_its_place() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "Banana");
    rows.retain(|r| r.label != "Banana");
    assert_eq!(active(&lb, &rows), Some("Blueberry"));
    let _ = key(&mut lb, &rows, KeyName::Down, PLAIN);
    assert_eq!(
        active(&lb, &rows),
        Some("Cherry"),
        "moves on from the resolved row"
    );
}

#[test]
fn a_deleted_last_active_row_falls_to_its_previous_neighbour() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "Cherry");
    rows.pop();
    assert_eq!(active(&lb, &rows), Some("Blueberry"));
}

#[test]
fn a_reorder_keeps_the_active_key() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "Banana");
    rows.reverse();
    assert_eq!(active(&lb, &rows), Some("Banana"));
    let _ = key(&mut lb, &rows, KeyName::Down, PLAIN);
    assert_eq!(
        active(&lb, &rows),
        Some("Apple"),
        "reversed: Banana, Apricot (disabled), Apple"
    );
}

#[test]
fn a_now_disabled_active_row_moves_to_the_next_enabled_row() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "Banana");
    rows[2].disabled = true;
    assert_eq!(active(&lb, &rows), Some("Blueberry"));
    rows[3].disabled = true;
    rows[4].disabled = true;
    assert_eq!(
        active(&lb, &rows),
        Some("Apple"),
        "none after it: the one before"
    );
}

#[test]
fn after_focus_leaves_keys_act_on_the_first_selected_row_else_the_first_enabled() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    assert!(!lb.focus_left(), "nothing active yet");
    let _ = key(&mut lb, &rows, KeyName::End, PLAIN);
    assert!(lb.focus_left());
    assert_eq!(active(&lb, &rows), Some("Apple"));
    go(&mut lb, &rows, "Blueberry");
    let _ = key(&mut lb, &rows, KeyName::Space, PLAIN);
    let _ = key(&mut lb, &rows, KeyName::Down, PLAIN);
    assert!(lb.focus_left());
    assert_eq!(active(&lb, &rows), Some("Blueberry"));
    assert!(!lb.focus_left(), "a second call changes nothing");
}

#[test]
fn the_row_focus_enters_on_stays_active_when_the_selection_changes() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    go(&mut lb, &rows, "Cherry");
    let _ = key(&mut lb, &rows, KeyName::Space, PLAIN);
    let _ = key(&mut lb, &rows, KeyName::Up, PLAIN);
    let _ = lb.focus_left();
    assert_eq!(lb.focus_entered(&rows), Some("Cherry"));
    assert_eq!(
        lb.focus_entered(&rows),
        None,
        "a second call stores nothing"
    );
    let _ = key(&mut lb, &rows, KeyName::Shortcut('a'), PRIMARY);
    assert_eq!(active(&lb, &rows), Some("Cherry"), "select-all");
    let _ = lb.apply(&rows, Input::Clear);
    assert_eq!(active(&lb, &rows), Some("Cherry"), "clear");
}

#[test]
fn a_deleted_selected_key_disappears_from_the_selection() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let _ = key(&mut lb, &rows, KeyName::Space, PLAIN);
    let _ = key(&mut lb, &rows, KeyName::Down, PLAIN);
    let _ = key(&mut lb, &rows, KeyName::Space, PLAIN);
    assert_eq!(selected(&lb, &rows), ["Apple", "Banana"]);
    rows.retain(|r| r.label != "Banana");
    assert_eq!(selected(&lb, &rows), ["Apple"]);
}

#[test]
fn a_now_disabled_row_never_reads_as_selected() {
    let mut rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "Banana");
    let _ = key(&mut lb, &rows, KeyName::Space, PLAIN);
    assert!(lb.is_selected(&rows, 2));
    rows[2].disabled = true;
    assert!(!lb.is_selected(&rows, 2));
    assert!(selected(&lb, &rows).is_empty());
}
