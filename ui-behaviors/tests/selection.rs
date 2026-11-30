mod common;

use common::*;
use ui_behaviors::listbox::Input;
use ui_behaviors::{ActivationSelection, Announcement, Effect, KeyName, KeyPress, Listbox, Mods};

const PRIMARY_SHIFT: Mods = Mods {
    shift: true,
    primary: true,
    ..Mods::NONE
};

struct Step {
    key: KeyName<'static>,
    mods: Mods,
    selected: &'static [&'static str],
    active: &'static str,
}

const fn step(
    key: KeyName<'static>,
    mods: Mods,
    selected: &'static [&'static str],
    active: &'static str,
) -> Step {
    Step {
        key,
        mods,
        selected,
        active,
    }
}

struct Script {
    rule: &'static str,
    listbox: fn() -> Listbox<&'static str>,
    steps: &'static [Step],
}

use KeyName::{Down, End, Enter, Space, Up};

#[rustfmt::skip]
const SCRIPTS: &[Script] = &[
    Script {
        rule: "single: Space and Enter replace; moves don't select",
        listbox: || Listbox::single(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, PLAIN, &["Apple"], "Banana"),
            step(Down, PLAIN, &["Apple"], "Blueberry"),
            step(Enter, PLAIN, &["Blueberry"], "Blueberry"),
            step(Space, PLAIN, &["Blueberry"], "Blueberry"),
        ],
    },
    Script {
        rule: "single following focus: moves select, ⌘-moves don't",
        listbox: || Listbox::single(true),
        steps: &[
            step(Down, PLAIN, &["Banana"], "Banana"),
            step(Down, PRIMARY, &["Banana"], "Blueberry"),
            step(End, PLAIN, &["Cherry"], "Cherry"),
        ],
    },
    Script {
        rule: "multi: Space toggles",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, PLAIN, &["Apple"], "Banana"),
            step(Space, PLAIN, &["Apple", "Banana"], "Banana"),
            step(Space, PLAIN, &["Apple"], "Banana"),
        ],
    },
    Script {
        rule: "multi: a Shift range grows, then shrinks back toward its anchor",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, SHIFT, &["Apple", "Banana"], "Banana"),
            step(Down, SHIFT, &["Apple", "Banana", "Blueberry"], "Blueberry"),
            step(Down, SHIFT, &["Apple", "Banana", "Blueberry", "Cherry"], "Cherry"),
            step(Up, SHIFT, &["Apple", "Banana", "Blueberry"], "Blueberry"),
            step(Up, SHIFT, &["Apple", "Banana"], "Banana"),
            step(Up, SHIFT, &["Apple"], "Apple"),
        ],
    },
    Script {
        rule: "multi: a Shift range adds to the selection it began on, with ⌘ or without",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, PRIMARY, &["Apple"], "Banana"),
            step(Down, PRIMARY, &["Apple"], "Blueberry"),
            step(Space, PLAIN, &["Apple", "Blueberry"], "Blueberry"),
            step(Down, SHIFT, &["Apple", "Blueberry", "Cherry"], "Cherry"),
            step(Up, SHIFT, &["Apple", "Blueberry"], "Blueberry"),
            step(Down, PRIMARY_SHIFT, &["Apple", "Blueberry", "Cherry"], "Cherry"),
        ],
    },
    Script {
        rule: "multi: Enter toggles as Space does, and Shift+Enter extends",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Enter, PLAIN, &["Apple"], "Apple"),
            step(Enter, PLAIN, &[], "Apple"),
            step(Enter, PLAIN, &["Apple"], "Apple"),
            step(Down, PLAIN, &["Apple"], "Banana"),
            step(Down, PLAIN, &["Apple"], "Blueberry"),
            step(Enter, SHIFT, &["Apple", "Banana", "Blueberry"], "Blueberry"),
        ],
    },
    Script {
        rule: "multi: ⌘-moves preserve the selection",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, PRIMARY, &["Apple"], "Banana"),
            step(Space, PLAIN, &["Apple", "Banana"], "Banana"),
        ],
    },
    Script {
        rule: "multi following focus: plain moves replace, ⌘-moves preserve",
        listbox: || Listbox::multi(true),
        steps: &[
            step(Down, PLAIN, &["Banana"], "Banana"),
            step(Down, PRIMARY, &["Banana"], "Blueberry"),
            step(Space, PLAIN, &["Banana", "Blueberry"], "Blueberry"),
        ],
    },
    Script {
        rule: "multi: Shift+Space extends from the anchor to the active row",
        listbox: || Listbox::multi(false),
        steps: &[
            step(Space, PLAIN, &["Apple"], "Apple"),
            step(Down, PRIMARY, &["Apple"], "Banana"),
            step(Down, PRIMARY, &["Apple"], "Blueberry"),
            step(Space, SHIFT, &["Apple", "Banana", "Blueberry"], "Blueberry"),
        ],
    },
    Script {
        rule: "multi: a range with no anchor starts at the active row",
        listbox: || Listbox::multi(false),
        steps: &[step(Down, SHIFT, &["Apple", "Banana"], "Banana")],
    },
];

#[test]
fn selection_scripts() {
    let rows = rows(FRUIT);
    for script in SCRIPTS {
        let mut lb = (script.listbox)();
        for (n, s) in script.steps.iter().enumerate() {
            let out = key(&mut lb, &rows, s.key, s.mods);
            assert!(out.handled, "{} step {n}: handled", script.rule);
            assert_eq!(
                selected(&lb, &rows),
                s.selected,
                "{} step {n}: selection",
                script.rule
            );
            assert_eq!(
                active(&lb, &rows),
                Some(s.active),
                "{} step {n}: active",
                script.rule
            );
        }
    }
}

#[test]
fn single_mode_leaves_range_keys_and_select_all_alone() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    for (k, mods) in [
        (Down, SHIFT),
        (Space, SHIFT),
        (KeyName::Shortcut('a'), PRIMARY),
    ] {
        let out = key(&mut lb, &rows, k, mods);
        assert!(
            !out.handled && !out.changes.any(),
            "{k:?} {mods:?} passes on"
        );
    }
    assert!(!lb.apply(&rows, Input::SelectAll).handled);
    assert!(!lb.apply(&rows, Input::ToggleAll).handled);
}

#[test]
fn command_a_selects_the_enabled_rows_then_none_and_announces_the_count() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let _ = key(&mut lb, &rows, Space, PLAIN);
    let out = key(&mut lb, &rows, KeyName::Shortcut('a'), PRIMARY);
    assert!(out.handled && out.changes.selection);
    assert_eq!(
        selected(&lb, &rows),
        ["Apple", "Banana", "Blueberry", "Cherry"]
    );
    assert_eq!(
        out.effects,
        [Effect::Announce(Announcement::SelectedCount(4))]
    );
    let again = key(&mut lb, &rows, KeyName::Shortcut('a'), PRIMARY);
    assert!(again.handled && again.changes.selection);
    assert!(selected(&lb, &rows).is_empty());
    assert_eq!(
        again.effects,
        [Effect::Announce(Announcement::SelectedCount(0))]
    );
}

#[test]
fn command_a_on_no_selection_reads_at_most_one_key_more_than_the_apps_select_all() {
    let rows = CountedKeys::new(4096);
    let mut by_app = Listbox::multi(false);
    assert!(by_app.apply(&rows, Input::SelectAll).changes.selection);
    let select_all = rows.key_reads.replace(0);
    let mut by_key = Listbox::multi(false);
    let out = by_key.on_key(&rows, &press(KeyName::Shortcut('a'), PRIMARY, 0.0), PAGE);
    let command_a = rows.key_reads.get();
    assert!(out.handled && out.changes.selection);
    assert_eq!(by_key.selected(&rows).len(), 4096, "selected every row");
    assert!(
        command_a <= select_all + 1,
        "the check whether every row is selected stops at the first row: {command_a} key reads, against {select_all} for select-all"
    );
}

#[test]
fn the_apps_select_all_selects_every_enabled_row_and_never_none() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    assert!(lb.apply(&rows, Input::SelectAll).changes.selection);
    let again = lb.apply(&rows, Input::SelectAll);
    assert!(again.handled && !again.changes.selection && again.effects.is_empty());
    assert_eq!(
        selected(&lb, &rows),
        ["Apple", "Banana", "Blueberry", "Cherry"]
    );
}

#[test]
fn the_selected_count_is_announced_only_when_the_selection_changes() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let out = key(&mut lb, &rows, Space, PLAIN);
    assert_eq!(
        out.effects,
        [Effect::Announce(Announcement::SelectedCount(1))]
    );
    let out = key(&mut lb, &rows, Down, PLAIN);
    assert!(
        !out.effects
            .contains(&Effect::Announce(Announcement::SelectedCount(1))),
        "a move selects nothing"
    );
    let out = key(&mut lb, &rows, Space, SHIFT);
    assert!(
        out.effects
            .contains(&Effect::Announce(Announcement::SelectedCount(2)))
    );
    let out = key(&mut lb, &rows, Space, SHIFT);
    assert!(
        out.effects.is_empty(),
        "the same range again changes nothing"
    );
    let out = lb.apply(&rows, Input::Clear);
    assert_eq!(
        out.effects,
        [Effect::Announce(Announcement::SelectedCount(0))]
    );
    assert!(selected(&lb, &rows).is_empty());
}

#[test]
fn held_activation_keys_are_consumed_without_effect() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let held = KeyPress {
        key: Space,
        mods: PLAIN,
        repeat: true,
        now: 0.0,
    };
    let out = lb.on_key(&rows, &held, PAGE);
    assert!(out.handled && !out.changes.any());
    assert!(selected(&lb, &rows).is_empty());
    let held_down = KeyPress { key: Down, ..held };
    assert!(
        lb.on_key(&rows, &held_down, PAGE).changes.active,
        "navigation repeats"
    );
}

#[test]
fn a_disabled_row_cannot_be_picked() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let out = lb.apply(
        &rows,
        Input::Activate {
            key: "Apricot",
            gesture: ActivationSelection::Replace,
        },
    );
    assert!(out.handled && !out.changes.any());
    assert!(selected(&lb, &rows).is_empty());
    assert_eq!(active(&lb, &rows), Some("Apple"));
}

#[test]
fn a_pointer_pick_moves_the_active_row_and_selects() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    let out = lb.apply(
        &rows,
        Input::Activate {
            key: "Cherry",
            gesture: ActivationSelection::Replace,
        },
    );
    assert!(out.changes.active && out.changes.selection);
    assert_eq!(selected(&lb, &rows), ["Cherry"]);
    assert_eq!(active(&lb, &rows), Some("Cherry"));
}

#[test]
fn a_none_listbox_moves_but_never_selects() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::none();
    assert!(key(&mut lb, &rows, Down, PLAIN).handled);
    let out = key(&mut lb, &rows, Space, PLAIN);
    assert!(out.handled && !out.changes.selection);
    assert!(selected(&lb, &rows).is_empty());
    assert_eq!(active(&lb, &rows), Some("Banana"));
}

#[test]
fn pointer_presses_toggle_and_extend() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::multi(false);
    let mut click = |label, mods| {
        let gesture = ActivationSelection::from_pointer(mods);
        let out = lb.apply(
            &rows,
            Input::Activate {
                key: label,
                gesture,
            },
        );
        assert!(out.handled);
        selected(&lb, &rows)
    };
    assert_eq!(click("Apple", PLAIN), ["Apple"]);
    assert_eq!(click("Banana", PRIMARY), ["Apple", "Banana"]);
    assert_eq!(click("Apple", PLAIN), ["Banana"]);
    assert_eq!(click("Apple", PLAIN), ["Apple", "Banana"]);
    // The anchor is Apple, the row pressed last; the range adds to what was selected.
    assert_eq!(click("Blueberry", SHIFT), ["Apple", "Banana", "Blueberry"]);
    assert_eq!(
        click("Cherry", PRIMARY_SHIFT),
        ["Apple", "Banana", "Blueberry", "Cherry"]
    );
    assert_eq!(click("Blueberry", PLAIN), ["Apple", "Banana", "Cherry"]);
}

#[test]
fn in_single_selection_any_press_selects_the_row() {
    let rows = rows(FRUIT);
    let mut lb = Listbox::single(false);
    for (label, mods) in [("Banana", PLAIN), ("Banana", PRIMARY), ("Cherry", SHIFT)] {
        let gesture = ActivationSelection::from_pointer(mods);
        let _ = lb.apply(
            &rows,
            Input::Activate {
                key: label,
                gesture,
            },
        );
        assert_eq!(selected(&lb, &rows), [label], "{label} {mods:?}");
    }
}

#[test]
fn a_group_header_or_a_separator_cannot_be_picked() {
    let rows = rows("#Fruit, Apple, ~Line, Banana");
    let mut lb = Listbox::multi(false);
    for key in ["Fruit", "Line"] {
        let out = lb.apply(
            &rows,
            Input::Activate {
                key,
                gesture: ActivationSelection::Toggle,
            },
        );
        assert!(out.handled && !out.changes.any(), "{key} is refused");
    }
    assert!(selected(&lb, &rows).is_empty());
    assert_eq!(active(&lb, &rows), Some("Apple"));
}

#[test]
fn select_all_and_ranges_pass_over_group_headers_and_separators() {
    let rows = rows("#Fruit, Apple, ~Line, Banana, #Nuts, Cashew");
    let mut lb = Listbox::multi(false);
    let out = lb.apply(&rows, Input::SelectAll);
    assert_eq!(selected(&lb, &rows), ["Apple", "Banana", "Cashew"]);
    assert_eq!(
        out.effects,
        [Effect::Announce(Announcement::SelectedCount(3))]
    );

    let mut lb = Listbox::multi(false);
    let _ = key(&mut lb, &rows, Space, PLAIN);
    let _ = key(&mut lb, &rows, Down, SHIFT);
    let _ = key(&mut lb, &rows, Down, SHIFT);
    assert_eq!(active(&lb, &rows), Some("Cashew"));
    assert_eq!(selected(&lb, &rows), ["Apple", "Banana", "Cashew"]);
}

#[test]
fn a_selected_row_that_becomes_a_group_header_no_longer_reads_as_selected() {
    let before = rows("Apple, Banana");
    let mut lb = Listbox::single(true);
    let _ = key(&mut lb, &before, Down, PLAIN);
    assert_eq!(selected(&lb, &before), ["Banana"]);
    let after = rows("Apple, #Banana");
    assert!(selected(&lb, &after).is_empty());
    assert!(!lb.is_selected(&after, 1));
}
