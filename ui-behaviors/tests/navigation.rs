mod common;

use common::*;
use ui_behaviors::{Edge, KeyName, Listbox};

struct Case {
    rule: &'static str,
    rows: &'static str,
    edge: Edge,
    from: Option<&'static str>,
    keys: &'static [KeyName<'static>],
    want: Option<&'static str>,
}

const WRAP: Edge = Edge::Wrap;
const CLAMP: Edge = Edge::Clamp;

#[rustfmt::skip]
const CASES: &[Case] = &[
    Case { rule: "down skips a disabled row", rows: FRUIT, edge: WRAP, from: Some("Apple"), keys: &[KeyName::Down], want: Some("Banana") },
    Case { rule: "up skips a disabled row", rows: FRUIT, edge: WRAP, from: Some("Banana"), keys: &[KeyName::Up], want: Some("Apple") },
    Case { rule: "down wraps at the end", rows: FRUIT, edge: WRAP, from: Some("Cherry"), keys: &[KeyName::Down], want: Some("Apple") },
    Case { rule: "up wraps at the start", rows: FRUIT, edge: WRAP, from: Some("Apple"), keys: &[KeyName::Up], want: Some("Cherry") },
    Case { rule: "down clamps at the end", rows: FRUIT, edge: CLAMP, from: Some("Cherry"), keys: &[KeyName::Down], want: Some("Cherry") },
    Case { rule: "up clamps at the start", rows: FRUIT, edge: CLAMP, from: Some("Apple"), keys: &[KeyName::Up], want: Some("Apple") },
    Case { rule: "wrap skips a disabled first row", rows: "!Apricot, Apple, Banana", edge: WRAP, from: Some("Banana"), keys: &[KeyName::Down], want: Some("Apple") },
    Case { rule: "home goes to the first enabled row", rows: "!Apricot, Apple, Banana", edge: WRAP, from: Some("Banana"), keys: &[KeyName::Home], want: Some("Apple") },
    Case { rule: "end goes to the last enabled row", rows: "Apple, Banana, !Cherry", edge: WRAP, from: Some("Apple"), keys: &[KeyName::End], want: Some("Banana") },
    Case { rule: "an untouched list is active on its first enabled row", rows: "!Apricot, Apple, Banana", edge: WRAP, from: None, keys: &[], want: Some("Apple") },
    Case { rule: "down from an untouched list moves past the first enabled row", rows: "!Apricot, Apple, Banana", edge: WRAP, from: None, keys: &[KeyName::Down], want: Some("Banana") },
    Case { rule: "all disabled: nothing is active", rows: "!Apple, !Banana", edge: WRAP, from: None, keys: &[KeyName::Down, KeyName::End], want: None },
    Case { rule: "empty: nothing is active", rows: "", edge: WRAP, from: None, keys: &[KeyName::Down, KeyName::Home, KeyName::PageDown], want: None },
    Case { rule: "page down moves by the stride", rows: "a, b, c, d, e, f", edge: WRAP, from: Some("a"), keys: &[KeyName::PageDown], want: Some("c") },
    Case { rule: "page down clamps at the end even when wrapping", rows: "a, b, c, d, e, f", edge: WRAP, from: Some("e"), keys: &[KeyName::PageDown], want: Some("f") },
    Case { rule: "page down at the last row stays", rows: "a, b, c", edge: WRAP, from: Some("c"), keys: &[KeyName::PageDown], want: Some("c") },
    Case { rule: "page up moves by the stride", rows: "a, b, c, d, e", edge: WRAP, from: Some("e"), keys: &[KeyName::PageUp], want: Some("c") },
    Case { rule: "page up clamps at the start", rows: "a, b, c, d, e", edge: WRAP, from: Some("b"), keys: &[KeyName::PageUp], want: Some("a") },
    Case { rule: "page down onto a disabled row takes the farthest enabled row within the stride", rows: "a, b, !c, d", edge: WRAP, from: Some("a"), keys: &[KeyName::PageDown], want: Some("b") },
    Case { rule: "page down with no enabled row within the stride takes the next one past it", rows: "a, !b, !c, d", edge: WRAP, from: Some("a"), keys: &[KeyName::PageDown], want: Some("d") },
    Case { rule: "page up onto a disabled row takes the farthest enabled row within the stride", rows: "a, !b, c, d", edge: WRAP, from: Some("d"), keys: &[KeyName::PageUp], want: Some("c") },
    Case { rule: "page down from the fixture's first row lands on Banana", rows: FRUIT, edge: WRAP, from: Some("Apple"), keys: &[KeyName::PageDown], want: Some("Banana") },
];

#[rustfmt::skip]
const KIND_CASES: &[Case] = &[
    Case { rule: "down passes over a separator", rows: "Apple, ~Line, Banana", edge: WRAP, from: Some("Apple"), keys: &[KeyName::Down], want: Some("Banana") },
    Case { rule: "up passes over a group header and wraps", rows: "#Fruit, Apple, Banana", edge: WRAP, from: Some("Apple"), keys: &[KeyName::Up], want: Some("Banana") },
    Case { rule: "up under a group header stays put when clamped", rows: "#Fruit, Apple, Banana", edge: CLAMP, from: Some("Apple"), keys: &[KeyName::Up], want: Some("Apple") },
    Case { rule: "down wraps past a trailing separator", rows: "Apple, Banana, ~Line", edge: WRAP, from: Some("Banana"), keys: &[KeyName::Down], want: Some("Apple") },
    Case { rule: "home goes to the first choice, not its header", rows: "#Fruit, Apple, Banana", edge: WRAP, from: Some("Banana"), keys: &[KeyName::Home], want: Some("Apple") },
    Case { rule: "end goes to the last choice, not a trailing separator", rows: "Apple, Banana, ~Line", edge: WRAP, from: Some("Apple"), keys: &[KeyName::End], want: Some("Banana") },
    Case { rule: "an untouched list is active on its first choice", rows: "#Fruit, Apple, Banana", edge: WRAP, from: None, keys: &[], want: Some("Apple") },
    Case { rule: "down from an untouched list moves past the first choice", rows: "#Fruit, ~Line, Apple, Banana", edge: WRAP, from: None, keys: &[KeyName::Down], want: Some("Banana") },
    Case { rule: "page down onto a separator takes the farthest choice within the stride", rows: "a, b, ~c, d", edge: WRAP, from: Some("a"), keys: &[KeyName::PageDown], want: Some("b") },
    Case { rule: "page up onto a group header takes the farthest choice within the stride", rows: "a, b, #c, d", edge: WRAP, from: Some("d"), keys: &[KeyName::PageUp], want: Some("b") },
    Case { rule: "page down with no choice within the stride takes the next one past it", rows: "a, #b, ~c, d", edge: WRAP, from: Some("a"), keys: &[KeyName::PageDown], want: Some("d") },
    Case { rule: "headers and separators only: nothing is active", rows: "#Fruit, ~Line", edge: WRAP, from: None, keys: &[KeyName::Down, KeyName::End], want: None },
];

#[test]
fn navigation_table() {
    check(CASES);
}

#[test]
fn group_headers_and_separators_never_take_the_active_row() {
    check(KIND_CASES);
}

fn check(cases: &[Case]) {
    for case in cases {
        let rows = rows(case.rows);
        let mut lb = Listbox::single(false).with_edge(case.edge);
        if let Some(from) = case.from {
            go(&mut lb, &rows, from);
        }
        for &k in case.keys {
            let out = key(&mut lb, &rows, k, PLAIN);
            assert!(out.handled, "{}: {k:?} is the listbox's", case.rule);
        }
        assert_eq!(active(&lb, &rows), case.want, "{}", case.rule);
    }
}

#[test]
fn keys_that_are_not_the_listboxs_pass_on() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    for k in [KeyName::Tab, KeyName::Escape, KeyName::Left, KeyName::Right] {
        let out = key(&mut lb, &rows, k, PLAIN);
        assert!(!out.handled, "{k:?} passes on");
        assert!(!out.changes.any(), "{k:?} changes nothing");
    }
    let alt = ui_behaviors::Mods { alt: true, ..PLAIN };
    assert!(
        !key(&mut lb, &rows, KeyName::Down, alt).handled,
        "Alt+Down passes on"
    );
}

#[test]
fn a_move_reveals_the_new_active_row_and_reports_it() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    let out = key(&mut lb, &rows, KeyName::Down, PLAIN);
    assert!(out.changes.active);
    assert_eq!(
        out.effects,
        [ui_behaviors::Effect::Reveal {
            target: ui_behaviors::ListTarget::Item("Banana")
        }]
    );
    let mut clamped = Listbox::single(false).with_edge(Edge::Clamp);
    go(&mut clamped, &rows, "Cherry");
    let out = key(&mut clamped, &rows, KeyName::Down, PLAIN);
    assert!(
        out.handled && !out.changes.active && out.effects.is_empty(),
        "no move, no reveal"
    );
}

#[test]
fn an_oversized_page_stride_clamps_without_overflow() {
    use std::num::NonZeroUsize;
    use ui_behaviors::listbox::Input;
    use ui_behaviors::{Direction, Navigation, NavigationSelection};

    let rows = rows("a, b, c, !d");
    let mut lb = Listbox::single(false);
    go(&mut lb, &rows, "b");
    let out = lb.apply(
        &rows,
        Input::Navigate {
            to: Navigation::Page {
                direction: Direction::Forward,
                stride: NonZeroUsize::MAX,
            },
            selection: NavigationSelection::Preserve,
        },
    );
    assert!(out.handled && out.changes.active);
    assert_eq!(active(&lb, &rows), Some("c"));

    let out = lb.apply(
        &rows,
        Input::Navigate {
            to: Navigation::Page {
                direction: Direction::Backward,
                stride: NonZeroUsize::MAX,
            },
            selection: NavigationSelection::Preserve,
        },
    );
    assert!(out.handled && out.changes.active);
    assert_eq!(active(&lb, &rows), Some("a"));
}

#[test]
fn navigating_to_the_fallback_row_reports_that_the_cursor_was_stored() {
    use ui_behaviors::listbox::Input;
    use ui_behaviors::{Navigation, NavigationSelection};

    let rows = rows("a, b");
    let mut lb = Listbox::none();
    let first = lb.apply(
        &rows,
        Input::Navigate {
            to: Navigation::To("a"),
            selection: NavigationSelection::Preserve,
        },
    );
    assert!(first.handled && first.changes.active);
    assert!(first.effects.is_empty(), "resolved row did not change");

    let second = lb.apply(
        &rows,
        Input::Navigate {
            to: Navigation::To("a"),
            selection: NavigationSelection::Preserve,
        },
    );
    assert!(second.handled && !second.changes.active);
}

#[test]
fn a_clamped_down_on_the_last_row_reads_no_more_rows_on_a_long_list_than_on_a_short_one() {
    use std::borrow::Cow;
    use std::cell::Cell;
    use ui_behaviors::listbox::Input;
    use ui_behaviors::{Collection, Navigation, NavigationSelection};

    struct OnlyTheLastEnabled {
        len: usize,
        disabled_reads: Cell<usize>,
    }

    impl Collection for OnlyTheLastEnabled {
        type Key = usize;
        fn len(&self) -> usize {
            self.len
        }
        fn key(&self, index: usize) -> usize {
            index
        }
        fn label(&self, _: usize) -> Cow<'_, str> {
            Cow::Borrowed("row")
        }
        fn disabled(&self, index: usize) -> bool {
            self.disabled_reads.set(self.disabled_reads.get() + 1);
            index + 1 < self.len
        }
        fn index_of(&self, key: &usize) -> Option<usize> {
            (*key < self.len).then_some(*key)
        }
    }

    let reads_for_down_on_the_last_row = |len: usize| {
        let rows = OnlyTheLastEnabled {
            len,
            disabled_reads: Cell::new(0),
        };
        let mut lb = Listbox::none().with_edge(Edge::Clamp);
        let to_the_end = lb.apply(
            &rows,
            Input::Navigate {
                to: Navigation::To(len - 1),
                selection: NavigationSelection::Preserve,
            },
        );
        assert!(to_the_end.handled, "moved to the last row");
        rows.disabled_reads.set(0);
        let out = lb.on_key(&rows, &press(KeyName::Down, PLAIN, 0.0), PAGE);
        let reads = rows.disabled_reads.get();
        assert!(
            out.handled && !out.changes.any(),
            "down stays on the last row"
        );
        assert_eq!(lb.active(&rows), Some(len - 1));
        reads
    };
    assert_eq!(
        reads_for_down_on_the_last_row(4096),
        reads_for_down_on_the_last_row(64)
    );
}

#[test]
fn a_selecting_down_reads_no_more_keys_on_a_long_list_than_on_a_short_one() {
    use ui_behaviors::listbox::Input;
    use ui_behaviors::{Navigation, NavigationSelection};

    let reads_for_down_onto_the_last_row = |len: usize| {
        let rows = CountedKeys::new(len);
        let mut lb = Listbox::single(true);
        let onto_the_row_before = lb.apply(
            &rows,
            Input::Navigate {
                to: Navigation::To(len - 2),
                selection: NavigationSelection::Policy,
            },
        );
        assert!(
            onto_the_row_before.changes.selection,
            "selected the row before the last"
        );
        rows.key_reads.set(0);
        let out = lb.on_key(&rows, &press(KeyName::Down, PLAIN, 0.0), PAGE);
        let reads = rows.key_reads.get();
        assert!(
            out.handled && out.changes.active && out.changes.selection,
            "down moves to the last row and selects it"
        );
        assert_eq!(lb.selected(&rows), [len - 1]);
        reads
    };
    assert_eq!(
        reads_for_down_onto_the_last_row(4096),
        reads_for_down_onto_the_last_row(64)
    );
}

#[test]
fn a_move_to_a_group_header_or_a_separator_is_refused() {
    use ui_behaviors::listbox::Input;
    use ui_behaviors::{ActivationSelection, Navigation, NavigationSelection};

    let rows = rows("#Fruit, Apple, ~Line, Banana");
    let mut lb = Listbox::single(true);
    let _ = lb.apply(
        &rows,
        Input::Activate {
            key: "Banana",
            gesture: ActivationSelection::Replace,
        },
    );
    for key in ["Fruit", "Line"] {
        let out = lb.apply(
            &rows,
            Input::Navigate {
                to: Navigation::To(key),
                selection: NavigationSelection::Policy,
            },
        );
        assert!(out.handled && !out.changes.active, "{key} is refused");
        assert_eq!(active(&lb, &rows), Some("Banana"));
        assert_eq!(selected(&lb, &rows), ["Banana"]);
    }
}

#[test]
fn an_active_row_that_becomes_a_header_or_separator_hands_over_to_the_next_choice() {
    let before = rows("Apple, Banana, Cherry");
    let mut lb = Listbox::single(false);
    go(&mut lb, &before, "Banana");
    assert_eq!(active(&lb, &rows("Apple, #Banana, Cherry")), Some("Cherry"));
    assert_eq!(active(&lb, &rows("Apple, ~Banana, Cherry")), Some("Cherry"));
    assert_eq!(
        active(&lb, &rows("Apple, ~Banana, #Cherry")),
        Some("Apple"),
        "else the choice before it"
    );
}
