mod common;

use common::*;
use ui_behaviors::{
    ActivationSelection, Coverage, NavigationSelection, Ordered, RangeMode, Selection,
};

type Keys = Selection<&'static str>;

const ADD: ActivationSelection = ActivationSelection::Extend(RangeMode::Add);
const SHIFT_ADD: NavigationSelection = NavigationSelection::Extend(RangeMode::Add);

fn pick(
    s: &mut Keys,
    rows: &[Row],
    from: Option<&'static str>,
    to: &'static str,
    g: ActivationSelection,
) -> bool {
    s.activate(&Ordered::new(rows), from.as_ref(), &to, g)
}

fn step(
    s: &mut Keys,
    rows: &[Row],
    from: &'static str,
    to: &'static str,
    g: NavigationSelection,
) -> bool {
    s.navigate(&Ordered::new(rows), Some(&from), &to, g)
}

fn shown(s: &Keys, rows: &[Row]) -> Vec<&'static str> {
    s.selected_keys(rows)
}

fn stored(s: &Keys) -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = s.stored_keys().copied().collect();
    keys.sort();
    keys
}

#[test]
fn none_selects_nothing() {
    let rows = rows("Apple, Banana");
    let mut s = Keys::none();
    assert!(!s.selects());
    assert!(!pick(
        &mut s,
        &rows,
        None,
        "Apple",
        ActivationSelection::Replace
    ));
    assert!(!step(&mut s, &rows, "Apple", "Banana", SHIFT_ADD));
    assert!(!s.toggle(&rows[..], &"Apple"));
    assert!(!s.set(&rows[..], ["Apple"]));
    assert!(!s.clear());
    assert_eq!(s.stored_keys().len(), 0);
}

#[test]
fn single_holds_one_key_and_only_toggle_deselects_it() {
    let rows = rows("Apple, Banana, Cherry");
    let mut s = Keys::single(false);
    assert!(s.selects() && !s.is_multi());
    assert!(pick(
        &mut s,
        &rows,
        None,
        "Apple",
        ActivationSelection::Replace
    ));
    assert!(pick(
        &mut s,
        &rows,
        None,
        "Banana",
        ActivationSelection::Toggle
    ));
    assert!(
        !pick(&mut s, &rows, None, "Banana", ActivationSelection::Toggle),
        "a toggle gesture on the selected key keeps it"
    );
    assert!(
        pick(&mut s, &rows, Some("Banana"), "Cherry", ADD),
        "a range selects its end"
    );
    assert_eq!(shown(&s, &rows), ["Cherry"]);
    assert!(s.toggle(&rows[..], &"Cherry"));
    assert_eq!(shown(&s, &rows), Vec::<&str>::new());
    assert!(s.toggle(&rows[..], &"Apple"));
    assert_eq!(shown(&s, &rows), ["Apple"]);
}

#[test]
fn a_move_selects_only_when_selection_follows_focus() {
    let rows = rows("Apple, !Apricot, Banana");
    let mut manual = Keys::single(false);
    assert!(!step(
        &mut manual,
        &rows,
        "Apple",
        "Banana",
        NavigationSelection::Policy
    ));
    let mut follows = Keys::multi(true);
    assert!(step(
        &mut follows,
        &rows,
        "Apple",
        "Banana",
        NavigationSelection::Policy
    ));
    assert!(!step(
        &mut follows,
        &rows,
        "Banana",
        "Apple",
        NavigationSelection::Preserve
    ));
    assert!(
        !step(
            &mut follows,
            &rows,
            "Banana",
            "Apricot",
            NavigationSelection::Policy
        ),
        "a disabled row"
    );
    assert_eq!(shown(&follows, &rows), ["Banana"]);
    assert!(step(
        &mut follows,
        &rows,
        "Banana",
        "Apple",
        NavigationSelection::Policy
    ));
    assert_eq!(shown(&follows, &rows), ["Apple"], "the row moved to alone");
}

#[test]
fn multi_toggles_and_a_range_runs_from_the_last_toggled_key() {
    let rows = rows("Apple, Banana, Cherry, Date, Elder");
    let mut s = Keys::multi(false);
    assert!(pick(
        &mut s,
        &rows,
        None,
        "Banana",
        ActivationSelection::Toggle
    ));
    assert!(pick(
        &mut s,
        &rows,
        None,
        "Elder",
        ActivationSelection::Toggle
    ));
    assert!(pick(
        &mut s,
        &rows,
        Some("Elder"),
        "Elder",
        ActivationSelection::Toggle
    ));
    assert_eq!(shown(&s, &rows), ["Banana"]);
    assert!(pick(&mut s, &rows, Some("Elder"), "Cherry", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Banana", "Cherry", "Date", "Elder"],
        "Elder is the anchor: the last key toggled"
    );
}

#[test]
fn a_range_that_shrinks_gives_back_only_what_it_added() {
    let rows = rows("Apple, Banana, Cherry, Date, Elder");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    pick(&mut s, &rows, None, "Elder", ActivationSelection::Toggle);
    pick(&mut s, &rows, None, "Banana", ActivationSelection::Toggle);
    assert!(step(&mut s, &rows, "Banana", "Date", SHIFT_ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana", "Cherry", "Date", "Elder"]
    );
    assert!(step(&mut s, &rows, "Date", "Cherry", SHIFT_ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana", "Cherry", "Elder"],
        "Elder was selected before the range began"
    );
    assert!(
        !step(&mut s, &rows, "Cherry", "Cherry", SHIFT_ADD),
        "the same range again"
    );
    assert!(step(
        &mut s,
        &rows,
        "Cherry",
        "Apple",
        NavigationSelection::Extend(RangeMode::Replace)
    ));
    assert_eq!(shown(&s, &rows), ["Apple", "Banana"], "the range alone");
}

#[test]
fn a_range_with_no_anchor_starts_at_from_else_at_its_end() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    assert!(pick(&mut s, &rows, Some("Banana"), "Date", ADD));
    assert_eq!(shown(&s, &rows), ["Banana", "Cherry", "Date"]);
    let mut s = Keys::multi(false);
    assert!(pick(&mut s, &rows, Some("Gone"), "Cherry", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Cherry"],
        "from is no row's: the range is its end"
    );
    assert!(pick(&mut s, &rows, None, "Apple", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana", "Cherry"],
        "Cherry became the anchor"
    );
}

#[test]
fn an_anchor_the_rows_lost_gives_way_to_from() {
    let mut rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Banana", ActivationSelection::Toggle);
    rows.retain(|r| r.label != "Banana");
    assert!(pick(&mut s, &rows, Some("Cherry"), "Date", ADD));
    assert_eq!(shown(&s, &rows), ["Cherry", "Date"]);
    assert_eq!(
        stored(&s),
        ["Banana", "Cherry", "Date"],
        "the hidden key stays stored"
    );
}

#[test]
fn a_range_leaves_out_disabled_rows_headers_and_separators() {
    let rows = rows("Apple, !Apricot, #Berries, Banana, ~Line, Cherry");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    assert!(pick(&mut s, &rows, None, "Cherry", ADD));
    assert_eq!(shown(&s, &rows), ["Apple", "Banana", "Cherry"]);
    assert_eq!(stored(&s), ["Apple", "Banana", "Cherry"]);
}

#[test]
fn a_move_may_end_a_range_on_a_disabled_row_but_a_pick_may_not() {
    let rows = rows("Apple, Banana, !Cherry");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    assert!(step(&mut s, &rows, "Apple", "Cherry", SHIFT_ADD));
    assert_eq!(
        stored(&s),
        ["Apple", "Banana"],
        "Cherry ends the range unselected"
    );
    assert!(!pick(&mut s, &rows, Some("Banana"), "Cherry", ADD));
    assert!(!pick(
        &mut s,
        &rows,
        None,
        "Cherry",
        ActivationSelection::Toggle
    ));
    assert!(!s.toggle(&rows[..], &"Cherry"));
    assert_eq!(stored(&s), ["Apple", "Banana"]);
}

#[test]
fn a_key_no_row_holds_and_a_header_change_nothing() {
    let rows = rows("#Fruit, Apple, ~Line");
    for mut s in [Keys::single(true), Keys::multi(true)] {
        for to in ["Fruit", "Line", "Gone"] {
            assert!(
                !pick(&mut s, &rows, None, to, ActivationSelection::Replace),
                "{to}"
            );
            assert!(
                !step(&mut s, &rows, "Apple", to, NavigationSelection::Policy),
                "{to}"
            );
            assert!(!step(&mut s, &rows, "Apple", to, SHIFT_ADD), "{to}");
            assert!(!s.toggle(&rows[..], &to), "{to}");
        }
        assert_eq!(s.stored_keys().len(), 0);
    }
}

#[test]
fn reads_leave_out_stored_keys_whose_rows_are_gone_or_disabled() {
    let mut rows = rows("Apple, Banana, Cherry");
    let mut s = Keys::multi(false);
    assert!(s.set(&rows[..], ["Cherry", "Apple"]));
    assert_eq!(s.selected(&rows[..]), [0, 2], "in the order of the rows");
    rows[0].disabled = true;
    assert!(!s.is_selected(&rows[..], 0));
    assert!(!s.is_selected_key(&rows[..], &"Apple"));
    assert!(s.stored_contains(&"Apple"));
    assert_eq!(shown(&s, &rows), ["Cherry"]);
    rows[0].disabled = false;
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Cherry"],
        "enabled again, it reads as selected"
    );
    rows.remove(2);
    assert!(!s.is_selected_key(&rows[..], &"Cherry"));
    assert_eq!(stored(&s), ["Apple", "Cherry"]);
}

#[test]
fn set_keeps_only_the_keys_of_enabled_choice_rows() {
    let rows = rows("#Fruit, Apple, !Apricot, Banana");
    let mut single = Keys::single(false);
    assert!(single.set(&rows[..], ["Gone", "Fruit", "Apricot", "Banana", "Apple"]));
    assert_eq!(
        stored(&single),
        ["Banana"],
        "the first that is an enabled choice"
    );
    let mut multi = Keys::multi(false);
    assert!(multi.set(&rows[..], ["Gone", "Apricot", "Banana", "Apple", "Banana"]));
    assert_eq!(stored(&multi), ["Apple", "Banana"]);
    assert!(
        !multi.set(&rows[..], ["Apple", "Banana"]),
        "the same keys again"
    );
    assert!(multi.set(&rows[..], Vec::new()));
    assert_eq!(multi.stored_keys().len(), 0);
}

#[test]
fn set_and_clear_forget_the_anchor() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    assert!(s.set(&rows[..], ["Date"]));
    assert!(pick(&mut s, &rows, Some("Cherry"), "Banana", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Banana", "Cherry", "Date"],
        "from Cherry, not Apple"
    );
    assert!(s.clear());
    assert!(!s.clear(), "a second clear changes nothing");
    assert!(pick(&mut s, &rows, Some("Date"), "Cherry", ADD));
    assert_eq!(shown(&s, &rows), ["Cherry", "Date"]);
}

#[test]
fn end_range_keeps_what_the_range_added() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Banana", ActivationSelection::Toggle);
    step(&mut s, &rows, "Banana", "Date", SHIFT_ADD);
    s.end_range();
    assert!(step(&mut s, &rows, "Date", "Apple", SHIFT_ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana", "Cherry", "Date"],
        "Cherry and Date stay: the new range began after them"
    );
}

#[test]
fn coverage_counts_only_enabled_choice_rows() {
    let mut rows = rows("#Fruit, Apple, !Apricot, Banana, ~Line");
    let mut s = Keys::multi(false);
    assert_eq!(s.coverage(&rows[..]), Coverage::None);
    s.set(&rows[..], ["Apple"]);
    assert_eq!(s.coverage(&rows[..]), Coverage::Partial);
    s.set(&rows[..], ["Apple", "Banana"]);
    assert_eq!(
        s.coverage(&rows[..]),
        Coverage::All,
        "the disabled Apricot and the header and separator don't count"
    );
    s.set(&rows[..], ["Apple"]);
    rows[1].disabled = true;
    assert_eq!(
        s.coverage(&rows[..]),
        Coverage::None,
        "Apple is stored, but its row is disabled now"
    );
    assert_eq!(s.coverage(&rows[..0]), Coverage::None, "no rows");
    let mut single = Keys::single(false);
    single.set(&rows[..], ["Banana"]);
    assert_eq!(single.coverage(&rows[3..4]), Coverage::All);
}

#[test]
fn select_all_with_replace_drops_keys_outside_the_rows_and_with_add_keeps_them() {
    let rows = rows("Apple, Banana, Cherry, !Date, Elder");
    let tail = &rows[2..];
    let mut s = Keys::multi(false);
    s.set(&rows[..], ["Apple"]);
    assert!(s.select_all(tail, RangeMode::Add));
    assert_eq!(stored(&s), ["Apple", "Cherry", "Elder"], "Date is disabled");
    assert!(
        !s.select_all(tail, RangeMode::Add),
        "a second time changes nothing"
    );
    assert!(s.select_all(tail, RangeMode::Replace));
    assert_eq!(stored(&s), ["Cherry", "Elder"]);
    assert!(!Keys::single(false).select_all(&rows[..], RangeMode::Add));
    assert!(!Keys::none().select_all(&rows[..], RangeMode::Replace));
}

#[test]
fn select_all_ends_the_range_and_keeps_the_anchor() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    assert!(s.select_all(&rows[2..3], RangeMode::Add));
    assert!(pick(&mut s, &rows, Some("Date"), "Banana", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana", "Cherry"],
        "the range runs from the anchor Apple, not from Date"
    );
}

#[test]
fn toggle_all_with_replace_clears_every_key_and_with_add_only_its_rows() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let tail = &rows[2..];
    let mut s = Keys::multi(false);
    s.set(&rows[..], ["Apple"]);
    assert!(s.toggle_all(tail, RangeMode::Add));
    assert_eq!(stored(&s), ["Apple", "Cherry", "Date"]);
    assert!(s.toggle_all(tail, RangeMode::Add));
    assert_eq!(stored(&s), ["Apple"], "only the tail's keys go");
    assert!(s.toggle_all(&rows[..], RangeMode::Replace));
    assert_eq!(stored(&s), ["Apple", "Banana", "Cherry", "Date"]);
    assert!(s.toggle_all(&rows[..], RangeMode::Replace));
    assert_eq!(s.stored_keys().len(), 0);
    assert!(pick(&mut s, &rows, Some("Cherry"), "Date", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Cherry", "Date"],
        "the anchor went with the keys"
    );
    assert!(!Keys::single(false).toggle_all(&rows[..], RangeMode::Replace));
}

#[test]
fn toggle_all_with_add_keeps_the_anchor() {
    let rows = rows("Apple, Banana, Cherry, Date");
    let mut s = Keys::multi(false);
    pick(&mut s, &rows, None, "Apple", ActivationSelection::Toggle);
    s.toggle_all(&rows[2..], RangeMode::Add);
    assert!(s.toggle_all(&rows[2..], RangeMode::Add));
    assert!(pick(&mut s, &rows, Some("Date"), "Banana", ADD));
    assert_eq!(
        shown(&s, &rows),
        ["Apple", "Banana"],
        "from the anchor Apple"
    );
}
