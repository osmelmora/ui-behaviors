use std::num::NonZeroU32;

use ui_behaviors::slider::{
    Axis, ConfigError, DragEnd, Grid, Outcome, PointerPosition, Press, StepDelta, Steps, ThumbId,
};
use ui_behaviors::{KeyName, KeyPress, KeyRelease, LayoutDirection, Mods, Orientation, Slider};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

fn grid(min: f64, max: f64, step: f64) -> Grid {
    Grid::new(min, max, step).unwrap()
}

fn slider(min: f64, max: f64, step: f64, values: &[f64]) -> Slider {
    Slider::new(grid(min, max, step), values.iter().copied()).unwrap()
}

fn id(s: &Slider, i: usize) -> ThumbId {
    s.thumbs()[i].id
}

fn press(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn release(key: KeyName<'_>, mods: Mods) -> KeyRelease<'_> {
    KeyRelease {
        key,
        mods,
        now: 0.0,
    }
}

fn plain(key: KeyName<'_>) -> KeyPress<'_> {
    press(key, Mods::default())
}

fn plain_up(key: KeyName<'_>) -> KeyRelease<'_> {
    release(key, Mods::default())
}

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

fn at(fraction: f64) -> PointerPosition {
    PointerPosition::new(fraction).unwrap()
}

fn moved(out: &Outcome) -> Option<Vec<f64>> {
    out.changed.as_ref().map(|c| c.values().to_vec())
}

fn committed(out: &Outcome) -> Option<Vec<f64>> {
    out.committed.as_ref().map(|c| c.values().to_vec())
}

#[test]
fn a_grid_ends_on_the_last_whole_step_at_or_below_max() {
    for (min, max, step, steps, end) in [
        (0.0, 100.0, 1.0, 100, 100.0),
        (1.0, 10.0, 2.0, 4, 9.0),
        (0.0, 0.3, 0.1, 3, 0.3),
        (-12.0, 12.0, 0.5, 48, 12.0),
        (-5.0, -1.0, 3.0, 1, -2.0),
        (5.0, 5.0, 1.0, 0, 5.0),
        (0.0, 0.5, 1.0, 0, 0.0),
        (0.0, 1.0, 0.1, 10, 1.0),
    ] {
        let g = grid(min, max, step);
        assert_eq!((g.steps(), g.end()), (steps, end), "{min}..{max} by {step}");
        assert_eq!((g.min(), g.max(), g.step()), (min, max, step));
    }
}

#[test]
fn a_grid_refuses_what_it_cannot_count_exactly() {
    for (min, max, step, error) in [
        (f64::NAN, 1.0, 1.0, ConfigError::NonFinite),
        (0.0, f64::INFINITY, 1.0, ConfigError::NonFinite),
        (0.0, 1.0, f64::NAN, ConfigError::NonFinite),
        (-f64::MAX, f64::MAX, 1e300, ConfigError::NonFinite),
        (0.0, 1.0, 0.0, ConfigError::NonPositiveStep),
        (0.0, 1.0, -0.1, ConfigError::NonPositiveStep),
        (1.0, 0.0, 0.1, ConfigError::ReversedRange),
        (0.0, 2_147_483_648.0, 1.0, ConfigError::TooManySteps),
        (0.0, 1.0, 1e-12, ConfigError::TooManySteps),
        (1e-30, 1e30, 1e20, ConfigError::UnresolvableStep),
    ] {
        assert_eq!(
            Grid::new(min, max, step),
            Err(error),
            "{min}..{max} by {step}"
        );
    }
    assert_eq!(
        grid(0.0, 2_147_483_647.0, 1.0).steps(),
        i32::MAX as u32,
        "exactly i32::MAX steps fit one assistive-technology request"
    );
}

#[test]
fn a_grid_refuses_a_step_not_above_the_f64_spacing_at_its_largest_value() {
    let two_53 = 2f64.powi(53);
    for (min, max, step) in [
        (1e16, 1e16 + 4.0, 1.0),
        (-1e16 - 4.0, -1e16, 1.0),
        (two_53, two_53 + 6.0, 1.5),
        (two_53 - 1.0, two_53 + 6.0, 2.0),
    ] {
        assert_eq!(
            Grid::new(min, max, step),
            Err(ConfigError::StepBelowPrecision),
            "{min}..{max} by {step}"
        );
    }
    assert_eq!(
        grid(1e16, 1e16, 1.0).steps(),
        0,
        "one value has no neighbour"
    );
}

#[test]
fn a_grid_just_above_the_f64_spacing_gives_every_step_a_distinct_value() {
    let mut s = slider(1e16, 1e16 + 10.0, 2.5, &[1e16]);
    let mut values = s.values();
    for _ in 0..s.grid().steps() {
        let out = s.adjust(id(&s, 0), StepDelta::new(1));
        assert_eq!(moved(&out), Some(s.values()));
        values.extend(s.values());
    }
    assert!(
        values.windows(2).all(|w| w[0] < w[1]),
        "every step lands on a larger f64: {values:?}"
    );
}

#[test]
fn a_grid_knows_the_decimals_its_values_need() {
    for (min, step, decimals) in [
        (0.0, 1.0, 0),
        (0.0, 5.0, 0),
        (0.0, 0.1, 1),
        (0.0, 0.25, 2),
        (0.05, 0.1, 2),
        (-12.0, 0.5, 1),
    ] {
        assert_eq!(
            grid(min, 100.0, step).decimals(),
            decimals,
            "{min} by {step}"
        );
    }
}

#[test]
fn values_are_the_decimals_the_grid_names_after_any_number_of_steps() {
    let mut s = slider(0.0, 1.0, 0.1, &[0.0]);
    let thumb = id(&s, 0);
    for _ in 0..3 {
        let _ = s.on_key(thumb, &plain(KeyName::Right), LTR);
    }
    assert_eq!(s.values(), [0.3], "not 0.30000000000000004");
    for _ in 0..4 {
        let _ = s.adjust(thumb, StepDelta::new(1));
    }
    assert_eq!(s.values(), [0.7]);
    let s = slider(0.0, 0.3, 0.1, &[0.3]);
    assert_eq!(s.values(), [0.3], "0..0.3 by 0.1 reaches 0.3");
}

#[test]
fn values_from_outside_snap_to_the_nearest_step_a_half_step_rounding_up() {
    let snapped = |min, max, step, value| slider(min, max, step, &[value]).values()[0];
    for (min, max, step, value, expected) in [
        (0.0, 1.0, 0.1, 0.15, 0.2),
        (0.0, 1.0, 0.1, 0.149_99, 0.1),
        (0.0, 1.0, 0.1, 0.25, 0.3),
        (0.0, 1.0, 0.1, 0.30000000000000004, 0.3),
        (0.0, 1.0, 0.1, -5.0, 0.0),
        (0.0, 1.0, 0.1, 7.0, 1.0),
        (1.0, 10.0, 2.0, 10.0, 9.0),
        (1.0, 10.0, 2.0, 2.0, 3.0),
        (1.0, 10.0, 2.0, 1.999, 1.0),
        (-12.0, 12.0, 0.5, -0.25, 0.0),
        (-12.0, 12.0, 0.5, -0.2500001, -0.5),
        (0.0, 1.0, 0.1, 1e-300, 0.0),
    ] {
        assert_eq!(
            snapped(min, max, step, value),
            expected,
            "{value} on {min}..{max} by {step}"
        );
    }
}

#[test]
fn a_value_the_grid_made_stays_on_its_step() {
    let one_up = 1e15 + 0.25;
    let mut s = slider(1e15, 1e15 + 1.0, 0.2, &[one_up]);
    assert_eq!(s.values(), [one_up], "the f64 nearest 1e15 + 0.2");
    let thumb = id(&s, 0);
    let _ = s.on_key(thumb, &plain(KeyName::Down), LTR);
    assert_eq!(s.values(), [1e15]);
    let _ = s.set_to(thumb, one_up);
    assert_eq!(s.values(), [one_up]);
}

#[test]
fn a_slider_needs_finite_values_and_sorts_them() {
    let g = || grid(0.0, 100.0, 1.0);
    assert_eq!(Slider::new(g(), []).err(), Some(ConfigError::EmptyValues));
    assert_eq!(
        Slider::new(g(), [1.0, f64::NAN]).err(),
        Some(ConfigError::NonFinite)
    );
    assert_eq!(
        Slider::new(g(), [80.0, 20.0]).unwrap().values(),
        [20.0, 80.0]
    );
}

#[test]
fn a_gap_spreads_thumbs_set_too_close_and_refuses_one_the_range_cannot_hold() {
    let gapped = |values: &[f64], gap| {
        Slider::new(grid(0.0, 10.0, 1.0), values.iter().copied())
            .unwrap()
            .with_min_gap(Steps::new(gap))
            .map(|s| s.values())
    };
    assert_eq!(gapped(&[0.0, 0.0], 2), Ok(vec![0.0, 2.0]));
    assert_eq!(gapped(&[10.0, 10.0], 2), Ok(vec![8.0, 10.0]));
    assert_eq!(gapped(&[5.0, 5.0, 5.0], 2), Ok(vec![5.0, 7.0, 9.0]));
    assert_eq!(gapped(&[9.0, 9.0, 9.0], 2), Ok(vec![6.0, 8.0, 10.0]));
    assert_eq!(
        gapped(&[0.0, 0.0, 0.0], 5),
        Ok(vec![0.0, 5.0, 10.0]),
        "an exact fit"
    );
    assert_eq!(gapped(&[0.0, 0.0, 0.0], 6), Err(ConfigError::ImpossibleGap));
    assert_eq!(
        gapped(&[3.0], u32::MAX),
        Ok(vec![3.0]),
        "one thumb has no neighbour"
    );
}

#[test]
fn an_axis_reverses_left_and_right_only_when_horizontal_right_to_left() {
    let step = |orientation, dir, key| {
        let mut s = slider(0.0, 10.0, 1.0, &[5.0]).with_orientation(orientation);
        let thumb = id(&s, 0);
        let _ = s.on_key(thumb, &plain(key), dir);
        s.values()[0] - 5.0
    };
    use KeyName::{Down, Left, Right, Up};
    use Orientation::{Horizontal, Vertical};
    for (orientation, dir, key, expected) in [
        (Horizontal, LTR, Right, 1.0),
        (Horizontal, LTR, Left, -1.0),
        (Horizontal, LTR, Up, 1.0),
        (Horizontal, LTR, Down, -1.0),
        (Horizontal, RTL, Right, -1.0),
        (Horizontal, RTL, Left, 1.0),
        (Horizontal, RTL, Up, 1.0),
        (Horizontal, RTL, Down, -1.0),
        (Vertical, LTR, Right, 1.0),
        (Vertical, LTR, Left, -1.0),
        (Vertical, RTL, Right, 1.0),
        (Vertical, RTL, Left, -1.0),
        (Vertical, RTL, Up, 1.0),
        (Vertical, RTL, Down, -1.0),
    ] {
        assert_eq!(
            step(orientation, dir, key),
            expected,
            "{orientation:?} {dir:?} {key:?}"
        );
    }
    assert_eq!(
        Axis::new(Vertical, RTL),
        Axis::Vertical,
        "a vertical axis has no direction"
    );
}

#[test]
fn an_axis_maps_a_physical_fraction_from_the_left_the_right_or_the_bottom() {
    for (axis, physical, toward_max) in [
        (Axis::Horizontal(LTR), 0.25, 0.25),
        (Axis::Horizontal(RTL), 0.25, 0.75),
        (Axis::Vertical, 0.25, 0.75),
        (Axis::Horizontal(LTR), 1.5, 1.5),
    ] {
        assert_eq!(axis.pointer(physical).map(|p| p.get()), Some(toward_max));
        assert_eq!(axis.physical(toward_max), physical);
    }
    assert_eq!(Axis::Vertical.pointer(f64::NAN), None);
}

#[test]
fn shift_arrows_and_page_keys_take_the_large_step_and_alt_a_plain_one() {
    let after = |key, mods| {
        let mut s = slider(0.0, 100.0, 1.0, &[50.0]).with_large_step(NonZeroU32::new(6).unwrap());
        let thumb = id(&s, 0);
        let out = s.on_key(thumb, &press(key, mods), LTR);
        (out.handled, s.values()[0])
    };
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let primary = Mods {
        primary: true,
        ..Mods::default()
    };
    let secondary = Mods {
        secondary: true,
        ..Mods::default()
    };
    assert_eq!(after(KeyName::Right, SHIFT), (true, 56.0));
    assert_eq!(after(KeyName::Down, SHIFT), (true, 44.0));
    assert_eq!(after(KeyName::PageUp, Mods::default()), (true, 56.0));
    assert_eq!(after(KeyName::PageDown, Mods::default()), (true, 44.0));
    assert_eq!(after(KeyName::PageUp, SHIFT), (true, 56.0));
    assert_eq!(after(KeyName::Right, alt), (true, 51.0));
    assert_eq!(
        after(KeyName::Right, primary),
        (false, 50.0),
        "the app's shortcut"
    );
    assert_eq!(
        after(KeyName::Right, secondary),
        (false, 50.0),
        "secondary-modified keys pass through to the app"
    );
    assert_eq!(after(KeyName::Enter, Mods::default()), (false, 50.0));
    assert_eq!(after(KeyName::Text("a"), Mods::default()), (false, 50.0));
    let s = slider(0.0, 100.0, 1.0, &[50.0]);
    assert_eq!(s.large_step().get(), 10, "vercel's default");
}

#[test]
fn a_large_step_past_the_end_stops_there() {
    let mut s = slider(0.0, 5.0, 1.0, &[2.0]).with_large_step(NonZeroU32::new(100).unwrap());
    let thumb = id(&s, 0);
    let _ = s.on_key(thumb, &plain(KeyName::PageUp), LTR);
    assert_eq!(s.values(), [5.0]);
}

#[test]
fn a_key_move_changes_live_and_commits_once_on_release_and_a_key_at_a_bound_does_neither() {
    let mut s = slider(0.0, 10.0, 1.0, &[9.0]);
    let thumb = id(&s, 0);
    let out = s.on_key(thumb, &plain(KeyName::Right), LTR);
    assert_eq!(
        (out.handled, moved(&out), committed(&out), out.focus),
        (true, Some(vec![10.0]), None, None)
    );
    let out = s.on_key_up(thumb, &plain_up(KeyName::Right));
    assert_eq!(
        (out.handled, moved(&out), committed(&out), out.focus),
        (true, None, Some(vec![10.0]), None)
    );
    let out = s.on_key(thumb, &plain(KeyName::Right), LTR);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    );
    let out = s.on_key_up(thumb, &plain_up(KeyName::Right));
    assert_eq!(
        out,
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    );
    let out = s.on_key(thumb, &plain(KeyName::End), LTR);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            ..Outcome::default()
        }
    );
}

#[test]
fn a_held_key_commits_once_on_release_and_returning_to_start_commits_nothing() {
    let mut s = slider(0.0, 10.0, 1.0, &[5.0]);
    let thumb = id(&s, 0);
    let mut repeat = plain(KeyName::Right);
    repeat.repeat = true;

    let first = s.on_key(thumb, &plain(KeyName::Right), LTR);
    let second = s.on_key(thumb, &repeat, LTR);
    let third = s.on_key(thumb, &repeat, LTR);
    assert_eq!((moved(&first), committed(&first)), (Some(vec![6.0]), None));
    assert_eq!(
        (moved(&second), committed(&second)),
        (Some(vec![7.0]), None)
    );
    assert_eq!((moved(&third), committed(&third)), (Some(vec![8.0]), None));

    let up = s.on_key_up(thumb, &plain_up(KeyName::Right));
    assert_eq!(
        (up.handled, moved(&up), committed(&up)),
        (true, None, Some(vec![8.0]))
    );

    // Stepping away and back before releasing commits nothing.
    let _ = s.on_key(thumb, &plain(KeyName::Right), LTR);
    let _ = s.on_key(thumb, &plain(KeyName::Left), LTR);
    let up = s.on_key_up(thumb, &plain_up(KeyName::Left));
    assert_eq!((up.handled, moved(&up), committed(&up)), (true, None, None));
}

#[test]
fn blur_and_disable_commit_an_uncommitted_key_hold_once() {
    let mut s = slider(0.0, 10.0, 1.0, &[5.0]);
    let thumb = id(&s, 0);
    let _ = s.on_key(thumb, &plain(KeyName::Right), LTR);
    let blur = s.on_blur(thumb);
    assert_eq!(
        (blur.handled, moved(&blur), committed(&blur)),
        (false, None, Some(vec![6.0]))
    );
    assert_eq!(
        s.on_key_up(thumb, &plain_up(KeyName::Right)),
        Outcome {
            handled: true,
            ..Outcome::default()
        },
        "a late key-up does not commit a second time"
    );

    let _ = s.on_key(thumb, &plain(KeyName::Right), LTR);
    let disabled = s.set_disabled(true);
    assert_eq!(
        (moved(&disabled), committed(&disabled)),
        (None, Some(vec![7.0]))
    );
    assert_eq!(s.values(), [7.0]);
    assert_eq!(
        s.on_key_up(thumb, &plain_up(KeyName::Right)),
        Outcome::default()
    );
}

#[test]
fn home_and_end_go_to_the_thumbs_own_bounds_and_thumbs_never_cross() {
    let mut s = slider(0.0, 100.0, 1.0, &[20.0, 50.0, 80.0])
        .with_min_gap(Steps::new(5))
        .unwrap();
    let mid = id(&s, 1);
    let _ = s.on_key(mid, &plain(KeyName::Home), LTR);
    assert_eq!(s.values(), [20.0, 25.0, 80.0]);
    let _ = s.on_key(mid, &plain(KeyName::End), LTR);
    assert_eq!(s.values(), [20.0, 75.0, 80.0]);
    let _ = s.on_key(mid, &plain(KeyName::PageUp), LTR);
    assert_eq!(
        s.values(),
        [20.0, 75.0, 80.0],
        "held at the neighbour less the gap"
    );
    let low = id(&s, 0);
    let _ = s.adjust(low, StepDelta::new(1000));
    assert_eq!(s.values(), [70.0, 75.0, 80.0]);
    let thumbs = s.thumbs();
    assert_eq!(
        thumbs.iter().map(|t| (t.min, t.max)).collect::<Vec<_>>(),
        [(0.0, 70.0), (75.0, 75.0), (80.0, 100.0)],
        "each thumb's own bounds"
    );
}

#[test]
fn at_steps_move_by_any_count_clamped_and_commit_once() {
    let mut s = slider(0.0, 100.0, 5.0, &[20.0]);
    let thumb = id(&s, 0);
    for (delta, expected) in [
        (1, 25.0),
        (-1, 20.0),
        (12, 80.0),
        (-3, 65.0),
        (i64::MAX, 100.0),
        (i64::MIN, 0.0),
    ] {
        let out = s.adjust(thumb, StepDelta::new(delta));
        assert_eq!(
            (moved(&out), committed(&out), out.focus),
            (Some(vec![expected]), Some(vec![expected]), None),
            "{delta}"
        );
    }
    let out = s.adjust(thumb, StepDelta::new(0));
    assert_eq!((out.changed, out.committed), (None, None));
}

#[test]
fn an_at_set_value_lands_where_a_pointer_would_and_commits_once() {
    let mut s = slider(0.0, 100.0, 5.0, &[20.0, 60.0]);
    let low = id(&s, 0);
    for (value, expected) in [
        (37.0, 35.0),
        (37.5, 40.0),
        (17.5, 20.0),
        (12.4, 10.0),
        (-50.0, 0.0),
        (500.0, 60.0),
    ] {
        let before = s.values()[0];
        let out = s.set_to(low, value);
        assert_eq!(s.values()[0], expected, "{value}");
        let change = (expected != before).then(|| vec![expected, 60.0]);
        assert_eq!(
            (moved(&out), committed(&out), out.focus),
            (change.clone(), change, None),
            "{value}"
        );
    }
    let before = s.values();
    for value in [f64::NAN, f64::INFINITY] {
        assert_eq!(s.set_to(low, value), Outcome::default(), "{value}");
    }
    assert_eq!(s.values(), before);
}

#[test]
fn a_disabled_slider_takes_no_key_no_at_step_and_no_press() {
    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let thumb = id(&s, 0);
    assert_eq!(s.set_disabled(true), Outcome::default());
    assert_eq!(
        s.on_key(thumb, &plain(KeyName::Right), LTR),
        Outcome::default()
    );
    assert_eq!(s.adjust(thumb, StepDelta::new(1)), Outcome::default());
    assert_eq!(s.begin_drag(Press::Track, at(0.9)).drag, None);
    assert_eq!(s.values(), [50.0]);
    assert!(s.disabled());
}

#[test]
fn a_track_press_moves_the_nearest_thumb_there_and_focuses_it() {
    let mut s = slider(0.0, 100.0, 1.0, &[20.0, 80.0]);
    let began = s.begin_drag(Press::Track, at(0.6));
    assert!(began.drag.is_some());
    assert_eq!(began.outcome.focus, Some(id(&s, 1)));
    assert_eq!(moved(&began.outcome), Some(vec![20.0, 60.0]));
    assert_eq!(began.outcome.committed, None);

    let mut s = slider(0.0, 100.0, 1.0, &[25.0, 75.0]);
    let began = s.begin_drag(Press::Track, at(0.5));
    assert_eq!(
        began.outcome.focus,
        Some(id(&s, 0)),
        "a tie goes to the lower thumb"
    );
    assert_eq!(moved(&began.outcome), Some(vec![50.0, 75.0]));
}

#[test]
fn a_track_press_beside_a_stack_moves_the_thumb_on_its_side_and_one_on_it_waits() {
    let began = |pressed| {
        let mut s = slider(0.0, 100.0, 1.0, &[50.0, 50.0]);
        let b = s.begin_drag(Press::Track, at(pressed));
        (b.outcome.focus.map(ThumbId::index), moved(&b.outcome))
    };
    assert_eq!(began(0.3), (Some(0), Some(vec![30.0, 50.0])));
    assert_eq!(began(0.7), (Some(1), Some(vec![50.0, 70.0])));
    assert_eq!(
        began(0.5),
        (Some(0), None),
        "on the stack: no move yet, the lowest focused"
    );
}

#[test]
fn the_first_move_off_a_stack_picks_its_lowest_or_highest_thumb_and_focuses_it() {
    for (values, down, up) in [
        (vec![50.0, 50.0], 0, 1),
        (vec![50.0, 50.0, 50.0], 0, 2),
        (vec![0.0, 0.0], 0, 1),
        (vec![100.0, 100.0], 0, 1),
    ] {
        for (to, picked) in [(-0.1, down), (0.1, up)] {
            let mut s = slider(0.0, 100.0, 1.0, &values);
            let hit = id(&s, values.len() - 1);
            let start = values[0] / 100.0;
            let drag = s.begin_drag(Press::Thumb(hit), at(start)).drag.unwrap();
            let out = s.drag_to(drag, at(start));
            assert_eq!(out.changed, None, "no motion, no pick");
            let out = s.drag_to(drag, at(start + to));
            let mut expected = values.clone();
            expected[picked] = (values[picked] + to * 100.0).clamp(0.0, 100.0);
            let moves = expected != values;
            assert_eq!(
                out.focus.map(ThumbId::index),
                Some(picked),
                "{values:?} by {to}"
            );
            assert_eq!(moved(&out), moves.then_some(expected), "{values:?} by {to}");
        }
    }
}

#[test]
fn a_first_move_back_to_the_press_point_on_a_stack_picks_nothing_wherever_it_was_grabbed() {
    let mut wrong = Vec::new();
    for v in (0..=20).chain(80..=100) {
        for grab in 1..=7 {
            let v = f64::from(v);
            let mut s = slider(0.0, 100.0, 1.0, &[v, v]);
            let pressed = at(v / 100.0 + f64::from(grab) / 200.0);
            let drag = s.begin_drag(Press::Thumb(id(&s, 1)), pressed).drag.unwrap();
            let still = s.drag_to(drag, pressed);
            let down = s.drag_to(drag, at(pressed.get() - 0.5));
            if still.focus.is_some() || still.changed.is_some() || down.focus != Some(id(&s, 0)) {
                wrong.push((v, grab));
            }
        }
    }
    assert_eq!(wrong, [], "(stack, grab in half percents)");
}

#[test]
fn a_thumb_press_keeps_its_offset_and_a_drag_clamps_off_the_track() {
    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let thumb = id(&s, 0);
    let began = s.begin_drag(Press::Thumb(thumb), at(0.53));
    assert_eq!(began.outcome.changed, None, "a thumb press doesn't jump");
    assert_eq!(began.outcome.focus, Some(thumb));
    let drag = began.drag.unwrap();
    assert!(s.thumbs()[0].active);
    assert_eq!(moved(&s.drag_to(drag, at(0.63))), Some(vec![60.0]));
    assert_eq!(
        s.drag_to(drag, at(0.63)),
        Outcome {
            handled: true,
            ..Outcome::default()
        },
        "the same point again"
    );
    assert_eq!(moved(&s.drag_to(drag, at(1.7))), Some(vec![100.0]));
    assert_eq!(moved(&s.drag_to(drag, at(-3.0))), Some(vec![0.0]));
    assert_eq!(
        moved(&s.drag_to(drag, at(1.03))),
        Some(vec![100.0]),
        "reaches the end held off centre"
    );
}

#[test]
fn a_pointer_maps_along_the_requested_range_not_to_the_last_step() {
    let mut s = slider(1.0, 10.0, 2.0, &[9.0]);
    assert_eq!(
        s.thumbs()[0].fraction,
        8.0 / 9.0,
        "9 sits at 8/9 of a 1..10 track"
    );
    let drag = s.begin_drag(Press::Track, at(0.0)).drag.unwrap();
    for (pointer, expected) in [
        (0.7, 7.0),
        (0.75, 7.0),
        (0.8, 9.0),
        (0.25, 3.0),
        (0.2, 3.0),
        (0.1, 1.0),
    ] {
        let _ = s.drag_to(drag, at(pointer));
        assert_eq!(s.values(), [expected], "1 + {pointer} × 9 snapped");
    }
}

#[test]
fn a_release_commits_only_values_unlike_the_start() {
    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let drag = s.begin_drag(Press::Track, at(0.9)).drag.unwrap();
    let _ = s.drag_to(drag, at(0.7));
    let out = s.end_drag(drag, DragEnd::Commit);
    assert_eq!(
        (out.changed.clone(), committed(&out)),
        (None, Some(vec![70.0]))
    );
    assert_eq!(
        s.end_drag(drag, DragEnd::Commit),
        Outcome::default(),
        "a second release"
    );

    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let thumb = id(&s, 0);
    let drag = s.begin_drag(Press::Thumb(thumb), at(0.5)).drag.unwrap();
    assert!(s.drag_to(drag, at(0.8)).changed.is_some());
    assert!(s.drag_to(drag, at(0.5)).changed.is_some());
    let out = s.end_drag(drag, DragEnd::Commit);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            ..Outcome::default()
        },
        "back where it began"
    );
}

#[test]
fn a_drag_uses_the_shared_drag_token_and_end_and_sliders_driven_alike_end_equal() {
    let idle = slider(0.0, 100.0, 1.0, &[50.0]);
    let (mut s, mut twin) = (idle.clone(), idle.clone());
    let drag: ui_behaviors::drag::DragId = s.begin_drag(Press::Track, at(0.7)).drag.unwrap();
    assert_ne!(s, idle, "an open drag is part of the slider's state");
    let twin_drag = twin.begin_drag(Press::Track, at(0.7)).drag.unwrap();
    assert_ne!(drag, twin_drag, "each slider's drag has its own token");
    assert_eq!(s.values(), twin.values());
    let out = s.end_drag(drag, ui_behaviors::drag::DragEnd::Commit);
    assert_eq!(committed(&out), Some(vec![70.0]));
    let _ = twin.end_drag(twin_drag, DragEnd::Commit);
    assert_eq!(s, twin);
}

#[test]
fn a_cancel_restores_the_values_from_before_the_track_jump_and_commits_nothing() {
    let mut s = slider(0.0, 100.0, 1.0, &[20.0, 80.0]);
    let drag = s.begin_drag(Press::Track, at(0.9)).drag.unwrap();
    let _ = s.drag_to(drag, at(0.95));
    let out = s.end_drag(drag, DragEnd::Cancel);
    assert_eq!(
        (
            moved(&out),
            out.changed.as_ref().map(|c| c.thumb().index()),
            out.committed.clone()
        ),
        (Some(vec![20.0, 80.0]), Some(1), None)
    );
    assert_eq!(s.values(), [20.0, 80.0]);
    assert_eq!(s.end_drag(drag, DragEnd::Cancel), Outcome::default());

    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let thumb = id(&s, 0);
    let drag = s.begin_drag(Press::Thumb(thumb), at(0.5)).drag.unwrap();
    let out = s.end_drag(drag, DragEnd::Cancel);
    assert_eq!(out.changed, None, "nothing moved, nothing to restore");
}

#[test]
fn a_press_a_key_or_an_at_step_during_a_drag_cancels_it_first_then_acts() {
    #[derive(Debug)]
    enum Input {
        Key(Mods),
        At(i64),
        Track(f64),
        Thumb(f64),
    }
    const PRIMARY: Mods = Mods {
        primary: true,
        ..Mods::NONE
    };
    const SECONDARY: Mods = Mods {
        secondary: true,
        ..Mods::NONE
    };
    for (input, values, change, commit, dragging) in [
        (
            Input::Key(Mods::default()),
            [51.0],
            Some([51.0]),
            None,
            false,
        ),
        (Input::At(3), [53.0], Some([53.0]), Some([53.0]), false),
        (Input::At(0), [50.0], Some([50.0]), None, false),
        (Input::Track(0.2), [20.0], Some([20.0]), None, true),
        (Input::Thumb(0.7), [50.0], Some([50.0]), None, true),
        (Input::Key(PRIMARY), [70.0], None, None, true),
        (Input::Key(SECONDARY), [70.0], None, None, true),
    ] {
        let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
        let thumb = id(&s, 0);
        let stale = s.begin_drag(Press::Thumb(thumb), at(0.5)).drag.unwrap();
        let _ = s.drag_to(stale, at(0.7));
        let out = match input {
            Input::Key(mods) => s.on_key(thumb, &press(KeyName::Right, mods), LTR),
            Input::At(steps) => s.adjust(thumb, StepDelta::new(steps)),
            Input::Track(p) => s.begin_drag(Press::Track, at(p)).outcome,
            Input::Thumb(p) => s.begin_drag(Press::Thumb(thumb), at(p)).outcome,
        };
        assert_eq!(
            (s.values(), moved(&out), committed(&out), s.dragging()),
            (
                values.to_vec(),
                change.map(|v| v.to_vec()),
                commit.map(|v| v.to_vec()),
                dragging
            ),
            "{input:?}"
        );
        if !matches!(input, Input::Key(PRIMARY | SECONDARY)) {
            assert_eq!(s.drag_to(stale, at(0.9)), Outcome::default(), "{input:?}");
            assert_eq!(s.end_drag(stale, DragEnd::Commit), Outcome::default());
            assert_eq!(s.values(), values, "{input:?}: the old token moves nothing");
        }
    }
}

#[test]
fn a_press_during_a_drag_starts_a_gesture_whose_cancel_restores_the_values_before_both() {
    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let stale = s.begin_drag(Press::Track, at(0.7)).drag.unwrap();
    let next = s.begin_drag(Press::Track, at(0.2)).drag.unwrap();
    assert_ne!(next, stale);
    assert_eq!(s.values(), [20.0]);
    let out = s.end_drag(next, DragEnd::Cancel);
    assert_eq!((moved(&out), committed(&out)), (Some(vec![50.0]), None));
}

#[test]
fn a_thumb_press_during_a_drag_grabs_the_thumb_where_it_was_drawn() {
    let mut s = slider(0.0, 100.0, 1.0, &[35.0]);
    s.begin_drag(Press::Track, at(0.7)).drag.unwrap();
    let thumb = s.thumbs()[0].id;
    let next = s.begin_drag(Press::Thumb(thumb), at(0.72)).drag.unwrap();
    assert_eq!(s.values(), [35.0], "the press cancels the stale drag");
    let out = s.drag_to(next, at(0.52));
    assert_eq!(
        moved(&out),
        Some(vec![50.0]),
        "the thumb keeps the offset from where it was drawn under the press"
    );
}

#[test]
fn replacing_values_ends_a_drag_silently_and_a_refused_replacement_changes_nothing() {
    let mut s = slider(0.0, 100.0, 1.0, &[20.0, 80.0])
        .with_min_gap(Steps::new(10))
        .unwrap();
    let drag = s.begin_drag(Press::Track, at(0.9)).drag.unwrap();
    assert_eq!(s.replace_values([1.0]), Err(ConfigError::ThumbCountChanged));
    assert_eq!(
        s.replace_values([1.0, f64::NAN]),
        Err(ConfigError::NonFinite)
    );
    assert_eq!(s.values(), [20.0, 90.0]);
    assert!(s.dragging(), "a refused replacement leaves the drag going");
    assert_eq!(s.replace_values([95.0, 30.0]), Ok(()));
    assert_eq!(s.values(), [30.0, 95.0]);
    assert!(!s.dragging());
    assert_eq!(s.drag_to(drag, at(0.5)), Outcome::default());
    assert_eq!(
        s.end_drag(drag, DragEnd::Cancel),
        Outcome::default(),
        "no restore over the app's values"
    );
    assert_eq!(s.values(), [30.0, 95.0]);
    assert_eq!(s.replace_values([50.0, 50.0]), Ok(()));
    assert_eq!(s.values(), [50.0, 60.0], "spread to the gap");
}

#[test]
fn a_new_gap_ends_a_drag_silently_so_its_later_cancel_restores_nothing() {
    let mut s = slider(0.0, 10.0, 1.0, &[0.0, 0.0]);
    let drag = s.begin_drag(Press::Thumb(id(&s, 0)), at(0.0)).drag.unwrap();
    let mut s = s.with_min_gap(Steps::new(2)).unwrap();
    assert_eq!(s.values(), [0.0, 2.0]);
    assert!(!s.dragging(), "the new gap ended the drag");
    assert_eq!(s.drag_to(drag, at(0.5)), Outcome::default());
    assert_eq!(
        s.end_drag(drag, DragEnd::Cancel),
        Outcome::default(),
        "no restore of values closer than the new gap"
    );
    assert_eq!(s.values(), [0.0, 2.0]);
    let bounds: Vec<_> = s.thumbs().iter().map(|t| (t.min, t.max)).collect();
    assert_eq!(bounds, [(0.0, 0.0), (2.0, 10.0)]);
}

#[test]
fn disabling_mid_drag_restores_once_and_later_ends_do_nothing() {
    let mut s = slider(0.0, 100.0, 1.0, &[50.0]);
    let drag = s.begin_drag(Press::Track, at(0.9)).drag.unwrap();
    let out = s.set_disabled(true);
    assert_eq!(
        (moved(&out), out.committed.clone()),
        (Some(vec![50.0]), None)
    );
    assert_eq!(s.set_disabled(true), Outcome::default());
    assert_eq!(s.end_drag(drag, DragEnd::Commit), Outcome::default());
    assert_eq!(s.values(), [50.0]);
    assert_eq!(s.set_disabled(false), Outcome::default());
    assert!(s.begin_drag(Press::Track, at(0.2)).drag.is_some());
}

#[test]
fn a_change_holds_its_own_values_whatever_happens_after() {
    let mut s = slider(0.0, 100.0, 1.0, &[20.0, 80.0]);
    let high = id(&s, 1);
    let change = s.adjust(high, StepDelta::new(5)).changed.unwrap();
    let _ = s.replace_values([0.0, 1.0]);
    assert_eq!(
        (change.thumb(), change.value(), change.values()),
        (high, 85.0, &[20.0, 85.0][..])
    );
    assert_eq!(s.thumb(high).map(|t| t.value), Some(1.0));
}

#[test]
fn every_small_slider_keeps_its_invariants_through_every_input() {
    fn check(s: &Slider, last: u32, gap: u32, step: &str) {
        let values = s.values();
        for (i, t) in s.thumbs().iter().enumerate() {
            assert_eq!(t.value, values[i], "{step}");
            assert!(
                t.value.fract() == 0.0 && (0.0..=f64::from(last)).contains(&t.value),
                "{step}: {values:?}"
            );
            assert!(t.min <= t.value && t.value <= t.max, "{step}: {t:?}");
            if i > 0 {
                assert!(
                    values[i] - values[i - 1] >= f64::from(gap),
                    "{step}: {values:?}"
                );
            }
        }
    }
    let keys = [
        plain(KeyName::Left),
        plain(KeyName::Right),
        plain(KeyName::Home),
        plain(KeyName::End),
        plain(KeyName::PageUp),
        plain(KeyName::PageDown),
        press(KeyName::Up, SHIFT),
    ];
    let mut runs = 0;
    for last in 0..=4u32 {
        for n in 1..=3usize {
            for gap in 0..=2u32 {
                if gap * (n as u32 - 1) > last {
                    continue;
                }
                let starts = (0..(last + 1).pow(n as u32)).map(|code| {
                    (0..n)
                        .map(|i| f64::from(code / (last + 1).pow(i as u32) % (last + 1)))
                        .collect::<Vec<_>>()
                });
                for start in starts {
                    let fresh = || {
                        Slider::new(grid(0.0, f64::from(last), 1.0), start.iter().copied())
                            .unwrap()
                            .with_min_gap(Steps::new(gap))
                            .unwrap()
                            .with_large_step(NonZeroU32::new(2).unwrap())
                    };
                    let mut s = fresh();
                    check(&s, last, gap, "start");
                    for i in 0..n {
                        for k in &keys {
                            let thumb = id(&s, i);
                            let _ = s.on_key(thumb, k, RTL);
                            check(&s, last, gap, "key");
                        }
                        for delta in [-3, -1, 1, 3] {
                            let thumb = id(&s, i);
                            let _ = s.adjust(thumb, StepDelta::new(delta));
                            check(&s, last, gap, "at");
                        }
                    }
                    for p in 0..=4 {
                        let mut s = fresh();
                        let before = s.values();
                        let drag = s
                            .begin_drag(Press::Track, at(f64::from(p) / 4.0))
                            .drag
                            .unwrap();
                        for q in [-1.0, 0.3, 0.6, 2.0] {
                            let _ = s.drag_to(drag, at(q));
                            check(&s, last, gap, "drag");
                        }
                        let _ = s.end_drag(drag, DragEnd::Cancel);
                        assert_eq!(s.values(), before, "a cancel restores");
                        let _ = s.replace_values(start.iter().rev().copied());
                        check(&s, last, gap, "replace");
                        runs += 1;
                    }
                }
            }
        }
    }
    assert!(runs > 1000, "{runs}");
}
