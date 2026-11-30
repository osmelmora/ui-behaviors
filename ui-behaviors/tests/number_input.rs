use std::num::NonZeroU32;

use ui_behaviors::number::{Grid, Separators};
use ui_behaviors::number_input::{NotANumber, NumberInput, Outcome, Stepper};
use ui_behaviors::{DragEnd, KeyName, KeyPress, Mods};

fn english() -> Separators {
    Separators::new('.', Some(',')).unwrap()
}

fn german() -> Separators {
    Separators::new(',', Some('.')).unwrap()
}

fn input(min: f64, max: f64, step: f64, value: f64) -> NumberInput {
    NumberInput::new(Grid::new(min, max, step).unwrap(), english(), value).unwrap()
}

fn quantity() -> NumberInput {
    input(1.0, 99.0, 1.0, 1.0)
}

fn amount(min: f64) -> NumberInput {
    input(min, 5000.0, 0.01, 1234.5)
}

fn with(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    with(key, Mods::default())
}

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

const ALT: Mods = Mods {
    alt: true,
    ..Mods::NONE
};

const PRIMARY: Mods = Mods {
    primary: true,
    ..Mods::NONE
};

const SECONDARY: Mods = Mods {
    secondary: true,
    ..Mods::NONE
};

fn tap(n: &mut NumberInput, key: KeyName<'_>) -> Outcome {
    let down = n.on_key(&press(key));
    let up = n.on_key_up();
    Outcome {
        handled: down.handled,
        changed: down.changed,
        committed: up.committed,
    }
}

fn changed(value: f64) -> Outcome {
    Outcome {
        handled: true,
        changed: Some(value),
        committed: None,
    }
}

#[test]
fn the_field_shows_the_value_with_the_grids_decimals_and_its_groups() {
    assert_eq!(amount(0.0).text(), "1,234.50");
    let german = NumberInput::new(Grid::new(0.0, 5000.0, 0.01).unwrap(), german(), 1234.5);
    assert_eq!(german.unwrap().text(), "1.234,50");
    assert_eq!(quantity().text(), "1");
}

#[test]
fn a_starting_value_snaps_to_the_grid_and_nan_is_refused() {
    assert_eq!(input(0.0, 10.0, 3.0, 4.6).value(), 6.0);
    assert_eq!(input(0.0, 10.0, 3.0, f64::INFINITY).value(), 9.0);
    let grid = Grid::new(0.0, 10.0, 1.0).unwrap();
    assert_eq!(NumberInput::new(grid, english(), f64::NAN), Err(NotANumber));
}

#[test]
fn up_and_down_step_the_value_live_and_the_release_commits() {
    let mut n = quantity();
    assert_eq!(n.on_key(&press(KeyName::Up)), changed(2.0));
    assert_eq!(n.text(), "2");
    assert_eq!(n.on_key_up().committed, Some(2.0));
    n.on_key(&press(KeyName::Up)).changed.unwrap();
    n.on_key(&press(KeyName::Down)).changed.unwrap();
    assert_eq!(
        n.on_key_up(),
        Outcome {
            handled: true,
            changed: None,
            committed: None,
        },
        "a key gesture that comes back to its start commits nothing"
    );
    assert_eq!(n.value(), 2.0);
}

#[test]
fn held_key_repeats_change_live_and_commit_once() {
    let mut n = quantity();
    for expected in [2.0, 3.0, 4.0] {
        let repeat = KeyPress {
            repeat: expected > 2.0,
            ..press(KeyName::Up)
        };
        assert_eq!(n.on_key(&repeat), changed(expected));
    }
    assert_eq!(n.on_key_up().committed, Some(4.0));
    assert_eq!(n.on_key_up(), Outcome::default());
}

#[test]
fn shift_with_an_arrow_and_the_page_keys_take_the_large_step() {
    let mut n = quantity();
    assert_eq!(n.on_key(&with(KeyName::Up, SHIFT)).changed, Some(11.0));
    assert_eq!(n.on_key(&press(KeyName::PageUp)).changed, Some(21.0));
    assert_eq!(n.on_key(&press(KeyName::PageDown)).changed, Some(11.0));
    assert_eq!(n.on_key(&with(KeyName::Down, SHIFT)).changed, Some(1.0));
    let mut n = quantity().with_large_step(NonZeroU32::new(5).unwrap());
    assert_eq!(n.on_key(&press(KeyName::PageUp)).changed, Some(6.0));
}

#[test]
fn home_and_end_go_to_the_minimum_and_the_highest_value_on_the_grid() {
    let mut n = quantity();
    assert_eq!(tap(&mut n, KeyName::End).changed, Some(99.0));
    assert_eq!(tap(&mut n, KeyName::Home).changed, Some(1.0));
    let mut n = input(0.0, 10.0, 3.0, 3.0);
    assert_eq!(tap(&mut n, KeyName::End).committed, Some(9.0));
    assert!(n.at_bound(Stepper::Increment));
    assert!(!n.can_step(Stepper::Increment));
    assert!(n.can_step(Stepper::Decrement));
}

#[test]
fn steps_stop_at_the_bounds_and_the_key_is_still_the_inputs() {
    let mut n = quantity();
    let held = Outcome {
        handled: true,
        changed: None,
        committed: None,
    };
    assert_eq!(n.on_key(&press(KeyName::Down)), held);
    assert_eq!(n.on_key(&press(KeyName::Home)), held);
    assert_eq!(n.on_key_up(), Outcome::default());
    assert_eq!(n.text(), "1");
}

#[test]
fn steps_keep_cents_exact() {
    let mut n = amount(0.0);
    for _ in 0..3 {
        n.on_key(&press(KeyName::Up)).changed.unwrap();
    }
    assert_eq!(n.text(), "1,234.53");
    assert_eq!(n.value(), 1234.53);
}

#[test]
fn alt_with_an_arrow_takes_a_plain_step_and_alt_leaves_the_rest_to_the_caret() {
    let mut n = quantity();
    assert_eq!(n.on_key(&with(KeyName::Up, ALT)).changed, Some(2.0));
    for key in [
        KeyName::Home,
        KeyName::End,
        KeyName::PageUp,
        KeyName::PageDown,
    ] {
        assert_eq!(n.on_key(&with(key, ALT)), Outcome::default());
    }
}

#[test]
fn left_right_and_keys_with_the_primary_or_secondary_modifier_are_not_the_inputs() {
    let mut n = quantity();
    for key in [
        with(KeyName::Left, Mods::NONE),
        with(KeyName::Right, Mods::NONE),
        with(KeyName::Up, PRIMARY),
        with(KeyName::Down, SECONDARY),
        with(KeyName::Shortcut('a'), PRIMARY),
        with(KeyName::Text("5"), Mods::NONE),
    ] {
        assert_eq!(n.on_key(&key), Outcome::default());
    }
    assert_eq!(n.value(), 1.0);
}

#[test]
fn typing_follows_the_value_only_while_it_is_a_number_within_the_bounds() {
    let mut n = input(1.0, 10.0, 1.0, 5.0);
    assert_eq!(n.on_text("7"), changed(7.0));
    assert_eq!(
        n.on_text("70"),
        Outcome {
            handled: true,
            changed: None,
            committed: None,
        }
    );
    assert_eq!((n.value(), n.text()), (7.0, "70"));
    assert_eq!(
        n.on_blur(),
        Outcome {
            handled: true,
            changed: Some(10.0),
            committed: Some(10.0),
        }
    );
    assert_eq!(n.text(), "10");
}

#[test]
fn a_typed_number_above_the_last_grid_value_waits_for_the_commit() {
    let mut n = input(1.0, 10.0, 2.0, 5.0);
    assert_eq!(n.on_text("10").changed, None);
    assert!(n.invalid());
    assert_eq!(n.on_blur().committed, Some(9.0));
}

#[test]
fn typed_text_in_the_format_is_read_and_written_back_on_blur() {
    let mut n = amount(0.0);
    assert_eq!(n.on_text("2,000").changed, Some(2000.0));
    assert_eq!(n.on_blur().committed, Some(2000.0));
    assert_eq!(n.text(), "2,000.00");

    let grid = Grid::new(0.0, 5000.0, 0.01).unwrap();
    let mut n = NumberInput::new(grid, german(), 1234.5).unwrap();
    n.on_text("2.000,25").changed.unwrap();
    n.on_blur().committed.unwrap();
    assert_eq!((n.value(), n.text()), (2000.25, "2.000,25"));
}

#[test]
fn full_width_digits_from_an_input_method_commit_on_enter() {
    let mut n = quantity();
    assert_eq!(n.on_text("").changed, None);
    assert_eq!(n.on_text("１２").changed, Some(12.0));
    let enter = n.on_key(&press(KeyName::Enter));
    assert_eq!(
        enter,
        Outcome {
            handled: false,
            changed: None,
            committed: Some(12.0),
        },
        "Enter commits and goes on to the field's own handling"
    );
    assert_eq!(n.text(), "12");
}

#[test]
fn clearing_a_number_typed_between_grid_values_commits_the_value_snapped() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_text("5.5").changed, Some(5.5));
    assert_eq!(n.on_text("").changed, None);
    assert_eq!(
        n.on_blur(),
        Outcome {
            handled: true,
            changed: Some(6.0),
            committed: Some(6.0),
        }
    );
    assert_eq!((n.value(), n.text()), (6.0, "6"));
}

#[test]
fn a_typed_number_between_grid_values_snaps_to_the_nearer_the_greater_of_two() {
    let mut n = input(0.0, 10.0, 1.0, 1.0);
    assert_eq!(n.on_text("2.5").changed, Some(2.5));
    assert!(!n.invalid());
    assert_eq!(n.on_blur().committed, Some(3.0));
    n.on_text("2.4").changed.unwrap();
    assert_eq!(n.on_blur().committed, Some(2.0));
}

#[test]
fn text_that_cannot_become_a_number_is_refused() {
    let mut n = quantity();
    for text in ["1a", "-", "1.2.3", "x"] {
        assert_eq!(n.on_text(text), Outcome::default(), "{text}");
        assert_eq!(n.text(), "1");
    }
    let mut n = amount(-100.0);
    assert!(
        n.on_text("-").handled,
        "a minus sign where min is below zero"
    );
}

#[test]
fn text_that_is_not_a_number_goes_back_to_the_value_on_blur() {
    let mut n = amount(-100.0);
    assert_eq!(n.on_text("-").changed, None);
    assert!(n.invalid());
    assert_eq!(
        n.on_blur(),
        Outcome {
            handled: true,
            changed: None,
            committed: None,
        }
    );
    assert_eq!(n.text(), "1,234.50");
    assert!(!n.invalid());

    let mut n = quantity();
    assert_eq!(n.on_text("").changed, None);
    assert!(n.invalid());
    assert_eq!(n.on_blur().committed, None);
    assert_eq!((n.value(), n.text()), (1.0, "1"));
}

#[test]
fn invalid_is_typed_text_out_of_range_or_not_a_number() {
    let mut n = quantity();
    assert!(!n.invalid());
    assert_eq!(n.on_text("150").changed, None);
    assert!(n.invalid());
    n.on_text("15").changed.unwrap();
    assert!(!n.invalid());
    assert_eq!(n.on_text("0").changed, None);
    assert!(n.invalid(), "below min");
    assert_eq!(
        n.on_blur().committed,
        None,
        "15 typed, then 0 snaps to the start"
    );
    assert!(!n.invalid());
}

#[test]
fn a_step_starts_from_the_typed_text() {
    let mut n = quantity();
    n.on_text("7").changed.unwrap();
    assert_eq!(n.on_key(&press(KeyName::Up)).changed, Some(8.0));
    assert_eq!(n.text(), "8");
    assert_eq!(n.on_key_up().committed, Some(8.0));

    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_text("150").changed, None);
    assert_eq!(n.on_key(&press(KeyName::Down)).changed, Some(99.0));

    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_text("0").changed, None);
    assert_eq!(n.on_key(&press(KeyName::Up)).changed, Some(1.0));
}

#[test]
fn a_step_toward_the_bound_the_value_is_at_keeps_the_value_and_the_typed_text() {
    let nothing = Outcome {
        handled: true,
        changed: None,
        committed: None,
    };
    let mut n = input(1.0, 99.0, 1.0, 99.0);
    assert_eq!(n.on_text("0").changed, None);
    assert_eq!(n.on_key(&press(KeyName::Up)), nothing);
    assert_eq!(n.on_key_up(), Outcome::default());
    assert_eq!(n.press(Stepper::Increment, false), Outcome::default());
    assert_eq!(n.adjust(1), nothing);
    assert_eq!((n.value(), n.text(), n.invalid()), (99.0, "0", true));

    let mut n = quantity();
    assert_eq!(n.on_text("150").changed, None);
    assert_eq!(n.on_key(&press(KeyName::PageDown)), nothing);
    assert_eq!((n.value(), n.text(), n.invalid()), (1.0, "150", true));
}

#[test]
fn the_value_commits_when_focus_leaves_and_blur_without_an_edit_commits_nothing() {
    let mut n = quantity();
    assert_eq!(n.on_text("5").committed, None);
    assert_eq!(n.on_blur().committed, Some(5.0));
    assert_eq!(
        n.on_blur(),
        Outcome {
            handled: true,
            changed: None,
            committed: None,
        }
    );
}

#[test]
fn typing_the_same_value_again_after_an_app_set_commits_again() {
    let mut n = input(-10.0, 10.0, 1.0, 4.0);
    n.on_text("6").changed.unwrap();
    assert_eq!(n.on_blur().committed, Some(6.0));
    n.set_value(4.0).unwrap();
    n.on_text("6").changed.unwrap();
    assert_eq!(n.on_blur().committed, Some(6.0));
}

#[test]
fn escape_puts_back_the_value_from_before_the_edit_and_then_is_not_the_inputs() {
    let mut n = input(1.0, 10.0, 1.0, 5.0);
    n.on_text("7").changed.unwrap();
    assert_eq!(n.on_key(&press(KeyName::Escape)), changed(5.0));
    assert_eq!(n.text(), "5");
    assert_eq!(n.on_blur().committed, None);
    assert_eq!(n.on_key(&press(KeyName::Escape)), Outcome::default());

    assert_eq!(n.on_text("70").changed, None);
    let reverted = n.on_key(&press(KeyName::Escape));
    assert_eq!(
        (reverted.handled, reverted.changed, n.text()),
        (true, None, "5"),
        "text that never moved the value goes back too"
    );
}

#[test]
fn a_stepper_press_steps_and_its_release_commits() {
    let mut n = quantity();
    assert_eq!(n.press(Stepper::Increment, false), changed(2.0));
    assert_eq!(n.press(Stepper::Increment, false), changed(3.0));
    assert_eq!(n.release(DragEnd::Commit).committed, Some(3.0));
    assert_eq!(n.release(DragEnd::Commit), Outcome::default());
    assert_eq!(n.press(Stepper::Decrement, true).changed, Some(1.0));
    assert_eq!(n.release(DragEnd::Commit).committed, Some(1.0));
}

#[test]
fn a_cancelled_stepper_press_puts_back_the_value_from_before_it_and_commits_nothing() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    for expected in [6.0, 7.0, 8.0] {
        assert_eq!(n.press(Stepper::Increment, false), changed(expected));
    }
    assert_eq!(n.release(DragEnd::Cancel), changed(5.0));
    assert_eq!((n.value(), n.text()), (5.0, "5"));
    assert_eq!(n.release(DragEnd::Cancel), Outcome::default());
    assert_eq!(n.on_blur().committed, None);

    n.on_text("7").changed.unwrap();
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.release(DragEnd::Cancel), changed(7.0));
    assert_eq!((n.value(), n.text(), n.invalid()), (7.0, "7", false));
    assert_eq!(
        n.on_key(&press(KeyName::Escape)),
        changed(5.0),
        "the typed edit under the press is still uncommitted"
    );
    assert_eq!(n.on_blur().committed, None);
}

#[test]
fn a_cancelled_press_puts_back_typed_text_that_a_blur_then_commits() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_text("150").changed, None);
    assert_eq!(n.press(Stepper::Decrement, false), changed(99.0));
    assert_eq!(n.release(DragEnd::Cancel), changed(5.0));
    assert_eq!((n.value(), n.text(), n.invalid()), (5.0, "150", true));
    assert_eq!(
        n.on_blur(),
        Outcome {
            handled: true,
            changed: Some(99.0),
            committed: Some(99.0),
        }
    );
}

#[test]
fn a_blur_during_a_press_commits_nothing_until_the_press_ends() {
    let nothing = Outcome {
        handled: true,
        changed: None,
        committed: None,
    };
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    n.press(Stepper::Increment, false).changed.unwrap();
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.on_blur(), nothing);
    assert_eq!((n.value(), n.text()), (7.0, "7"));
    assert_eq!(n.release(DragEnd::Cancel), changed(5.0));
    assert_eq!((n.value(), n.text()), (5.0, "5"));

    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.on_blur(), nothing);
    assert_eq!(n.release(DragEnd::Commit).committed, Some(6.0));

    n.on_text("8").changed.unwrap();
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.on_blur(), nothing);
    assert_eq!(
        n.release(DragEnd::Cancel),
        Outcome {
            handled: true,
            changed: Some(8.0),
            committed: Some(8.0),
        },
        "the cancel puts back the typed 8, and the blur commits it"
    );
    assert_eq!((n.value(), n.text()), (8.0, "8"));
}

#[test]
fn a_blur_during_a_press_commits_the_snapped_text_only_when_it_left_the_start() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    n.on_text("8").changed.unwrap();
    n.press(Stepper::Increment, false).changed.unwrap();
    n.on_text("5.2").changed.unwrap();
    let _ = n.on_blur();
    assert_eq!(
        n.release(DragEnd::Commit),
        changed(5.0),
        "5.2 snaps back to the 5 the edit started from"
    );
    assert_eq!((n.value(), n.text()), (5.0, "5"));
}

#[test]
fn a_key_release_during_a_press_leaves_the_key_step_under_it_to_a_blur() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_key(&press(KeyName::Up)).changed, Some(6.0));
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.on_key_up().committed, None);
    assert_eq!(n.release(DragEnd::Cancel), changed(6.0));
    assert_eq!(
        tap(&mut n, KeyName::Left).committed,
        None,
        "Left moves the caret"
    );
    assert_eq!(n.on_blur().committed, Some(6.0));
}

#[test]
fn a_repeat_after_the_app_ended_the_press_does_nothing() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.repeat(Stepper::Increment, false), changed(7.0));
    n.set_value(30.0).unwrap();
    assert_eq!(n.repeat(Stepper::Increment, false), Outcome::default());
    assert_eq!(n.release(DragEnd::Commit), Outcome::default());
    assert_eq!(n.value(), 30.0);

    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.set_disabled(true).committed, Some(31.0));
    assert_eq!(n.set_disabled(false), Outcome::default());
    assert_eq!(n.repeat(Stepper::Increment, false), Outcome::default());
    assert_eq!(n.release(DragEnd::Commit), Outcome::default());
    assert_eq!(n.value(), 31.0);
}

#[test]
fn a_commit_during_a_press_is_what_its_cancel_puts_back() {
    let mut n = input(1.0, 99.0, 1.0, 5.0);
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.on_key(&press(KeyName::Up)).changed, Some(7.0));
    assert_eq!(n.on_key_up().committed, Some(7.0));
    n.press(Stepper::Increment, false).changed.unwrap();
    assert_eq!(n.release(DragEnd::Cancel), changed(7.0));
    assert_eq!(n.on_blur().committed, None);
}

#[test]
fn a_stepper_at_its_bound_refuses_its_press_and_its_release_ends_nothing() {
    let mut n = quantity();
    n.on_text("5").changed.unwrap();
    n.set_value(1.0).unwrap();
    assert!(n.at_bound(Stepper::Decrement));
    assert_eq!(n.press(Stepper::Decrement, false), Outcome::default());
    assert_eq!(n.release(DragEnd::Commit), Outcome::default());
}

#[test]
fn a_held_stepper_stops_at_its_bound_and_still_commits_on_release() {
    let mut n = input(0.0, 3.0, 1.0, 1.0);
    n.press(Stepper::Increment, false).changed.unwrap();
    n.press(Stepper::Increment, false).changed.unwrap();
    assert!(!n.can_step(Stepper::Increment));
    assert_eq!(n.press(Stepper::Increment, false), Outcome::default());
    assert_eq!(n.release(DragEnd::Commit).committed, Some(3.0));
}

#[test]
fn a_stepper_press_steps_from_typed_text_and_commits_it() {
    let mut n = quantity();
    n.on_text("7").changed.unwrap();
    assert_eq!(n.press(Stepper::Increment, false).changed, Some(8.0));
    assert_eq!(n.release(DragEnd::Commit).committed, Some(8.0));
    assert_eq!(n.on_blur().committed, None);
}

#[test]
fn assistive_steps_and_set_values_commit_at_once() {
    let mut n = input(0.0, 10.0, 1.0, 5.0);
    assert_eq!(
        n.adjust(1),
        Outcome {
            handled: true,
            changed: Some(6.0),
            committed: Some(6.0),
        }
    );
    assert_eq!(n.adjust(-2).committed, Some(4.0));
    assert_eq!(n.set_to(7.5).committed, Some(8.0));
    assert_eq!(n.set_to(7.4).committed, Some(7.0));
    assert_eq!(n.set_to(1000.0).committed, Some(10.0));
    assert_eq!(n.adjust(1).committed, None, "at the end");
    assert_eq!(n.set_to(f64::NAN), Outcome::default());
}

#[test]
fn a_refused_assistive_step_keeps_the_typed_edit_and_commits_nothing() {
    let nothing = Outcome {
        handled: true,
        changed: None,
        committed: None,
    };
    let mut n = quantity();
    assert_eq!(n.on_text("99").changed, Some(99.0));
    assert_eq!(n.on_text("999").changed, None);
    assert_eq!(n.adjust(1), nothing);
    assert_eq!((n.value(), n.text(), n.invalid()), (99.0, "999", true));
    assert_eq!(n.on_blur().committed, Some(99.0));

    let mut n = input(1.0, 99.0, 1.0, 5.0);
    assert_eq!(n.on_text("1").changed, Some(1.0));
    assert_eq!(n.on_text("0").changed, None);
    assert_eq!(n.adjust(-1), nothing);
    assert_eq!((n.value(), n.text(), n.invalid()), (1.0, "0", true));
    assert_eq!(n.on_key(&press(KeyName::Escape)), changed(5.0));
}

#[test]
fn a_disabled_input_refuses_every_input_and_disabling_commits_the_typed_text() {
    let mut n = quantity();
    n.on_text("5").changed.unwrap();
    assert_eq!(n.set_disabled(true).committed, Some(5.0));
    assert!(n.disabled());
    assert!(!n.can_step(Stepper::Increment) && !n.can_step(Stepper::Decrement));
    assert_eq!(n.on_text("6"), Outcome::default());
    assert_eq!(n.on_key(&press(KeyName::Up)), Outcome::default());
    assert_eq!(n.press(Stepper::Increment, false), Outcome::default());
    assert_eq!(n.adjust(1), Outcome::default());
    assert_eq!(n.set_to(9.0), Outcome::default());
    assert_eq!(n.set_disabled(true), Outcome::default());
    assert_eq!((n.value(), n.text()), (5.0, "5"));
    assert_eq!(n.set_disabled(false), Outcome::default());
    assert_eq!(n.on_key(&press(KeyName::Up)).changed, Some(6.0));
}

#[test]
fn an_app_set_value_snaps_drops_typed_text_and_reports_nothing() {
    let mut n = input(0.0, 10.0, 0.5, 1.0);
    n.on_text("3").changed.unwrap();
    n.set_value(7.3).unwrap();
    assert_eq!((n.value(), n.text()), (7.5, "7.5"));
    assert_eq!(n.on_blur().committed, None);
    assert_eq!(n.set_value(f64::NAN), Err(NotANumber));
}
