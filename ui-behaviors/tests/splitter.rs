use std::time::{Duration, Instant};

use ui_behaviors::splitter::{ConfigError, DragEnd, HandleId, Outcome, Panel, PanelId, Position};
use ui_behaviors::{KeyName, KeyPress, KeyRelease, LayoutDirection, Mods, Orientation, Splitter};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;
const H0: HandleId = HandleId::new(0);
const H1: HandleId = HandleId::new(1);
const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

fn free() -> Panel {
    Panel::default()
}

fn panel(min: f64, max: f64) -> Panel {
    Panel::new(min, max).unwrap()
}

fn collapses_to_zero(min: f64) -> Panel {
    panel(min, 100.0).collapsible(0.0).unwrap()
}

fn splitter(panels: &[Panel], sizes: &[f64]) -> Splitter {
    Splitter::new(panels.iter().copied(), sizes.iter().copied()).unwrap()
}

fn at(percent: f64) -> Position {
    Position::new(percent).unwrap()
}

fn press(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn plain(key: KeyName<'_>) -> KeyPress<'_> {
    press(key, Mods::NONE)
}

fn up(key: KeyName<'_>) -> KeyRelease<'_> {
    KeyRelease {
        key,
        mods: Mods::NONE,
        now: 0.0,
    }
}

fn assert_sizes(observed: &[f64], expected: &[f64]) {
    assert_eq!(
        observed.len(),
        expected.len(),
        "{observed:?} vs {expected:?}"
    );
    for (o, e) in observed.iter().zip(expected) {
        assert!((o - e).abs() < 1e-9, "{observed:?} vs {expected:?}");
    }
}

fn changed(out: &Outcome) -> Vec<f64> {
    out.changed.clone().expect("a change")
}

fn committed(out: &Outcome) -> Vec<f64> {
    out.committed.clone().expect("a commit")
}

fn drag(s: &mut Splitter, h: HandleId, by: f64) -> Outcome {
    let id = s.begin_drag(h, at(50.0)).drag.expect("a drag");
    let _ = s.drag_to(id, at(50.0 + by));
    s.end_drag(id, DragEnd::Commit)
}

#[test]
fn a_drag_gives_one_side_what_it_takes_from_the_other() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = drag(&mut s, H0, 10.0);
    assert_sizes(s.sizes(), &[40.0, 60.0]);
    let _ = drag(&mut s, H0, -20.0);
    assert_sizes(s.sizes(), &[20.0, 80.0]);
}

#[test]
fn a_panel_at_its_minimum_passes_the_rest_on_to_the_next() {
    let mut s = splitter(&[free(), panel(20.0, 100.0), free()], &[20.0, 30.0, 50.0]);
    let _ = drag(&mut s, H0, 30.0);
    assert_sizes(s.sizes(), &[50.0, 20.0, 30.0]);
}

#[test]
fn the_growing_panel_stops_at_its_maximum() {
    let mut s = splitter(&[panel(0.0, 40.0), free()], &[20.0, 80.0]);
    let _ = drag(&mut s, H0, 50.0);
    assert_sizes(s.sizes(), &[40.0, 60.0]);
}

#[test]
fn a_drag_past_half_way_to_collapsed_collapses_and_the_neighbour_takes_it_all() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(35.0));
    assert_sizes(s.sizes(), &[20.0, 80.0]);
    let _ = s.drag_to(id, at(29.0));
    assert_sizes(s.sizes(), &[0.0, 100.0]);
    assert!(s.is_collapsed(PanelId::new(0)));
    let _ = s.drag_to(id, at(45.0));
    assert_sizes(s.sizes(), &[25.0, 75.0]);
}

#[test]
fn dragging_a_collapsed_panel_open_snaps_it_to_its_minimum() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[0.0, 100.0]);
    let id = s.begin_drag(H0, at(0.0)).drag.unwrap();
    let out = s.drag_to(id, at(5.0));
    assert!(out.handled);
    assert_eq!(out.changed, None);
    let _ = s.drag_to(id, at(12.0));
    assert_sizes(s.sizes(), &[20.0, 80.0]);
}

#[test]
fn a_collapse_that_frees_more_than_the_other_panel_takes_stops_at_the_minimum() {
    let mut s = splitter(&[collapses_to_zero(20.0), panel(0.0, 95.0)], &[25.0, 75.0]);
    let _ = drag(&mut s, H0, -20.0);
    assert_sizes(s.sizes(), &[20.0, 80.0]);
}

#[test]
fn a_collapsed_panel_stays_shut_when_its_neighbours_cannot_free_its_minimum() {
    let mut s = splitter(
        &[collapses_to_zero(30.0), panel(80.0, 100.0)],
        &[0.0, 100.0],
    );
    let _ = drag(&mut s, H0, 40.0);
    assert_sizes(s.sizes(), &[0.0, 100.0]);
}

#[test]
fn a_release_commits_once_and_a_cancel_puts_the_sizes_back() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let began = s.begin_drag(H0, at(50.0));
    assert_eq!(began.outcome.changed, None);
    let id = began.drag.unwrap();
    assert!(s.dragging());
    assert!(s.handle(H0).unwrap().active);
    let moved = s.drag_to(id, at(60.0));
    assert_sizes(&changed(&moved), &[40.0, 60.0]);
    assert_eq!(moved.committed, None);
    let released = s.end_drag(id, DragEnd::Commit);
    assert_eq!(released.changed, None);
    assert_sizes(&committed(&released), &[40.0, 60.0]);
    assert!(!s.dragging());
    assert_eq!(s.end_drag(id, DragEnd::Commit), Outcome::default());

    let id = s.begin_drag(H0, at(10.0)).drag.unwrap();
    let _ = s.drag_to(id, at(30.0));
    assert_sizes(s.sizes(), &[60.0, 40.0]);
    let cancelled = s.end_drag(id, DragEnd::Cancel);
    assert_sizes(&changed(&cancelled), &[40.0, 60.0]);
    assert_eq!(cancelled.committed, None);
}

#[test]
fn a_release_where_the_drag_started_commits_nothing() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(70.0));
    let _ = s.drag_to(id, at(50.0));
    assert_eq!(s.end_drag(id, DragEnd::Commit).committed, None);
}

#[test]
fn a_press_during_a_drag_is_refused() {
    let mut s = splitter(&[free(), free(), free()], &[30.0, 40.0, 30.0]);
    let first = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let second = s.begin_drag(H1, at(50.0));
    assert_eq!(second.drag, None);
    assert!(!second.outcome.handled);
    let _ = s.drag_to(first, at(55.0));
    assert_sizes(s.sizes(), &[35.0, 35.0, 30.0]);
}

#[test]
fn a_key_during_a_drag_cancels_the_drag_then_steps() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(60.0));
    let out = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert_sizes(&changed(&out), &[31.0, 69.0]);
    assert!(!s.dragging());
    assert_eq!(s.end_drag(id, DragEnd::Commit), Outcome::default());
}

#[test]
fn home_and_end_during_a_drag_go_from_the_sizes_at_the_press() {
    for (travel, key, lands) in [
        (-20.0, KeyName::Home, [0.0, 100.0]),
        (20.0, KeyName::End, [100.0, 0.0]),
    ] {
        let mut s = splitter(&[free(), free()], &[50.0, 50.0]);
        let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
        let _ = s.drag_to(id, at(50.0 + travel));
        let out = s.on_key(H0, &plain(key), LTR);
        assert!(!s.dragging(), "{key:?}");
        assert_sizes(&changed(&out), &lands);
    }
}

#[test]
fn enter_or_a_double_click_during_a_drag_cancels_it_when_nothing_collapses() {
    for enter in [true, false] {
        let mut s = splitter(&[free(), free()], &[50.0, 50.0]);
        let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
        let _ = s.drag_to(id, at(70.0));
        let out = if enter {
            s.on_key(H0, &plain(KeyName::Enter), LTR)
        } else {
            s.toggle(H0)
        };
        assert!(out.handled);
        assert!(!s.dragging(), "enter {enter}");
        assert_sizes(&changed(&out), &[50.0, 50.0]);
        assert_eq!(out.committed, None);
    }
}

#[test]
fn a_double_click_puts_a_handle_with_no_collapsible_panel_back_where_the_layout_started() {
    let mut s = splitter(&[free(), free(), free()], &[25.0, 50.0, 25.0]);
    assert_sizes(&committed(&drag(&mut s, H0, 15.0)), &[40.0, 35.0, 25.0]);
    assert_sizes(&committed(&drag(&mut s, H1, 10.0)), &[40.0, 45.0, 15.0]);
    let out = s.double_click(H0);
    assert!(out.handled);
    assert_sizes(&changed(&out), &[25.0, 60.0, 15.0]);
    assert_sizes(&committed(&out), &[25.0, 60.0, 15.0]);
    let out = s.double_click(H1);
    assert_sizes(&committed(&out), &[25.0, 50.0, 25.0]);
    assert_eq!(
        s.double_click(H0),
        Outcome {
            handled: true,
            changed: None,
            committed: None,
        },
        "a handle where it started stays"
    );
}

#[test]
fn a_reset_stops_where_a_panels_bounds_stop_it() {
    let panels = [panel(10.0, 100.0), panel(20.0, 55.0), free()];
    let mut s = splitter(&panels, &[25.0, 50.0, 25.0]);
    assert_sizes(&committed(&drag(&mut s, H0, 40.0)), &[65.0, 20.0, 15.0]);
    // The panel after it stops at its maximum of 55, 5 short of putting the handle back.
    assert_sizes(&committed(&s.double_click(H0)), &[30.0, 55.0, 15.0]);
}

#[test]
fn a_reset_goes_back_to_the_fitted_sizes_new_got_whatever_the_app_set_since() {
    let mut s = splitter(&[free(), free()], &[1.0, 3.0]);
    s.set_layout([30.0, 70.0]).unwrap();
    assert_sizes(&committed(&s.double_click(H0)), &[25.0, 75.0]);
}

#[test]
fn a_double_click_during_a_drag_cancels_it_then_puts_the_handle_back() {
    let mut s = splitter(&[free(), free()], &[50.0, 50.0]);
    let _ = drag(&mut s, H0, 10.0);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(60.0));
    assert_sizes(s.sizes(), &[70.0, 30.0]);
    let out = s.double_click(H0);
    assert!(!s.dragging());
    assert_sizes(&changed(&out), &[50.0, 50.0]);
    assert_sizes(&committed(&out), &[50.0, 50.0]);
}

#[test]
fn a_double_click_beside_a_collapsible_panel_collapses_and_restores_it() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let _ = drag(&mut s, H0, 10.0);
    assert_sizes(&committed(&s.double_click(H0)), &[0.0, 100.0]);
    assert_sizes(&committed(&s.double_click(H0)), &[40.0, 60.0]);
}

#[test]
fn a_reset_passes_the_start_where_a_collapsible_panel_on_the_way_collapses() {
    let fold = Panel::new(20.0, 100.0).unwrap().collapsible(0.0).unwrap();
    let near = Panel::new(10.0, 100.0).unwrap();
    let mut s = Splitter::new(
        [Panel::default(), fold, near, Panel::default()],
        [25.0, 20.0, 10.0, 45.0],
    )
    .unwrap();
    s.set_layout([35.0, 20.0, 10.0, 35.0]).unwrap();
    let out = s.double_click(HandleId::new(2));
    assert_eq!(out.committed, out.changed);
    let before: f64 = s.sizes()[..3].iter().sum();
    assert_eq!(before, 45.0, "past the start at 55: {:?}", s.sizes());
    assert_eq!(s.sizes()[1], 0.0, "the panel on the way collapsed");
}

#[test]
fn a_press_commits_held_keys() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let began = s.begin_drag(H0, at(50.0));
    assert_sizes(&committed(&began.outcome), &[31.0, 69.0]);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Right)).committed, None);
}

#[test]
fn a_double_click_while_a_key_is_held_commits_the_keys_then_the_collapse() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let mut commits = Vec::new();
    for _ in 0..2 {
        let began = s.begin_drag(H0, at(50.0));
        commits.extend(began.outcome.committed);
        let id = began.drag.unwrap();
        commits.extend(s.drag_to(id, at(50.0)).committed);
        commits.extend(s.end_drag(id, DragEnd::Commit).committed);
    }
    commits.extend(s.toggle(H0).committed);
    commits.extend(s.on_key_up(H0, &up(KeyName::Right)).committed);
    assert_eq!(commits, [vec![31.0, 69.0], vec![0.0, 100.0]]);
}

#[test]
fn an_arrow_steps_by_the_step_and_shift_by_the_large_step() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let out = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert!(out.handled);
    assert_sizes(&changed(&out), &[31.0, 69.0]);
    let _ = s.on_key(H0, &press(KeyName::Right, SHIFT), LTR);
    assert_sizes(s.sizes(), &[41.0, 59.0]);
    let _ = s.on_key(H0, &plain(KeyName::Left), LTR);
    assert_sizes(s.sizes(), &[40.0, 60.0]);

    let mut s = splitter(&[free(), free()], &[30.0, 70.0])
        .with_steps(2.5, 5.0)
        .unwrap();
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert_sizes(s.sizes(), &[32.5, 67.5]);
    let _ = s.on_key(H0, &press(KeyName::Left, SHIFT), LTR);
    assert_sizes(s.sizes(), &[27.5, 72.5]);
}

#[test]
fn arrows_follow_the_axis_and_swap_right_to_left() {
    fn first(mut s: Splitter, key: KeyName<'_>, mods: Mods, dir: LayoutDirection) -> (bool, f64) {
        let out = s.on_key(H0, &press(key, mods), dir);
        (out.handled, s.sizes()[0])
    }
    let horizontal = || splitter(&[free(), free()], &[50.0, 50.0]);
    let vertical = || horizontal().with_orientation(Orientation::Vertical);
    assert_eq!(
        first(horizontal(), KeyName::Right, Mods::NONE, LTR),
        (true, 51.0)
    );
    assert_eq!(
        first(horizontal(), KeyName::Right, Mods::NONE, RTL),
        (true, 49.0)
    );
    assert_eq!(
        first(horizontal(), KeyName::Left, Mods::NONE, RTL),
        (true, 51.0)
    );
    assert_eq!(
        first(horizontal(), KeyName::Down, Mods::NONE, LTR),
        (false, 50.0)
    );
    assert_eq!(
        first(horizontal(), KeyName::Up, Mods::NONE, LTR),
        (false, 50.0)
    );
    assert_eq!(
        first(vertical(), KeyName::Down, Mods::NONE, LTR),
        (true, 51.0)
    );
    assert_eq!(first(vertical(), KeyName::Up, SHIFT, RTL), (true, 40.0));
    assert_eq!(
        first(vertical(), KeyName::Right, Mods::NONE, LTR),
        (false, 50.0)
    );
    assert_eq!(
        first(horizontal(), KeyName::PageUp, Mods::NONE, LTR),
        (false, 50.0)
    );
}

#[test]
fn alt_and_the_modifiers_leave_the_key_to_the_app() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    for mods in [
        Mods {
            alt: true,
            ..Mods::NONE
        },
        Mods {
            primary: true,
            ..Mods::NONE
        },
        Mods {
            secondary: true,
            ..Mods::NONE
        },
    ] {
        for key in [KeyName::Right, KeyName::Home, KeyName::Enter] {
            let out = s.on_key(H0, &press(key, mods), LTR);
            assert_eq!(out, Outcome::default(), "{key:?} with {mods:?}");
        }
    }
    assert_sizes(s.sizes(), &[30.0, 70.0]);
}

#[test]
fn keys_collapse_one_step_past_the_minimum_and_open_one_step_out() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[20.0, 80.0]);
    let _ = s.on_key(H0, &plain(KeyName::Left), LTR);
    assert_sizes(s.sizes(), &[0.0, 100.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert_sizes(s.sizes(), &[20.0, 80.0]);
}

#[test]
fn home_and_end_go_as_far_as_the_panels_allow() {
    let panels = [
        panel(10.0, 60.0).collapsible(0.0).unwrap(),
        panel(30.0, 100.0),
    ];
    let s = splitter(&panels, &[30.0, 70.0]);
    let handle = s.handle(H0).unwrap();
    assert_eq!((handle.value, handle.min, handle.max), (30.0, 0.0, 60.0));
    let mut home = s.clone();
    let _ = home.on_key(H0, &plain(KeyName::Home), LTR);
    assert_sizes(home.sizes(), &[0.0, 100.0]);
    let mut end = s;
    let _ = end.on_key(H0, &plain(KeyName::End), LTR);
    assert_sizes(end.sizes(), &[60.0, 40.0]);

    let s = splitter(&[panel(10.0, 100.0), panel(50.0, 100.0)], &[30.0, 70.0]);
    let handle = s.handle(H0).unwrap();
    assert_eq!((handle.min, handle.max), (10.0, 50.0));
}

#[test]
fn a_handles_range_reaches_past_the_panel_beside_it() {
    let s = splitter(&[free(), panel(20.0, 100.0), free()], &[20.0, 30.0, 50.0]);
    let handles = s.handles();
    assert_eq!(handles.len(), 2);
    assert_eq!((handles[0].min, handles[0].max), (0.0, 80.0));
    assert_eq!(handles[1].id, H1);
    assert_eq!(handles[1].value, 30.0);
    assert_eq!((handles[1].min, handles[1].max), (20.0, 80.0));
    assert_eq!(s.handle(HandleId::new(2)), None);
}

#[test]
fn a_key_at_a_limit_is_handled_and_changes_nothing() {
    let mut s = splitter(&[panel(0.0, 40.0), free()], &[40.0, 60.0]);
    let out = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert!(out.handled);
    assert_eq!(out.changed, None);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Right)).committed, None);
}

#[test]
fn held_keys_change_live_and_commit_once_when_a_key_comes_up() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let first = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert_eq!(first.committed, None);
    let repeat = KeyPress {
        repeat: true,
        ..plain(KeyName::Right)
    };
    let second = s.on_key(H0, &repeat, LTR);
    assert_sizes(&changed(&second), &[32.0, 68.0]);
    assert_eq!(second.committed, None);
    let released = s.on_key_up(H0, &up(KeyName::Right));
    assert!(released.handled);
    assert_sizes(&committed(&released), &[32.0, 68.0]);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Right)).committed, None);
}

#[test]
fn keys_that_come_back_commit_nothing() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let _ = s.on_key(H0, &plain(KeyName::Left), LTR);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Left)).committed, None);
}

#[test]
fn a_blur_commits_held_keys() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Left), LTR);
    assert_eq!(s.on_blur(H1), Outcome::default());
    let blurred = s.on_blur(H0);
    assert!(!blurred.handled);
    assert_sizes(&committed(&blurred), &[29.0, 71.0]);
}

#[test]
fn keys_on_a_second_handle_commit_the_first_handles_keys() {
    let mut s = splitter(&[free(), free(), free()], &[30.0, 40.0, 30.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let out = s.on_key(H1, &plain(KeyName::Right), LTR);
    assert_sizes(&committed(&out), &[31.0, 39.0, 30.0]);
    assert_sizes(&changed(&out), &[31.0, 40.0, 29.0]);
}

#[test]
fn enter_collapses_the_panel_before_and_restores_its_size() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let collapsed = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(&changed(&collapsed), &[0.0, 100.0]);
    assert_sizes(&committed(&collapsed), &[0.0, 100.0]);
    assert!(s.is_collapsed(PanelId::new(0)));
    assert_eq!(s.on_key_up(H0, &up(KeyName::Enter)).committed, None);
    let restored = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(&committed(&restored), &[30.0, 70.0]);
    assert!(!s.is_collapsed(PanelId::new(0)));
}

#[test]
fn enter_collapses_the_panel_after_when_only_it_collapses() {
    let mut s = splitter(&[free(), collapses_to_zero(20.0)], &[70.0, 30.0]);
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_eq!(s.handle(H0).unwrap().value, 100.0);
    assert!(s.is_collapsed(PanelId::new(1)));
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_eq!(s.handle(H0).unwrap().value, 70.0);
}

#[test]
fn enter_between_panels_that_never_collapse_is_handled_and_changes_nothing() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let out = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert!(out.handled);
    assert_eq!((out.changed, out.committed), (None, None));
}

#[test]
fn a_double_click_collapses_and_restores_as_enter_does() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    assert_sizes(&committed(&s.toggle(H0)), &[0.0, 100.0]);
    assert_sizes(&committed(&s.toggle(H0)), &[30.0, 70.0]);
}

#[test]
fn a_restore_after_a_drag_collapsed_a_panel_opens_it_to_its_size_at_the_press() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(40.0));
    assert_sizes(s.sizes(), &[20.0, 80.0]);
    let _ = s.drag_to(id, at(25.0));
    assert_sizes(s.sizes(), &[0.0, 100.0]);
    assert_sizes(&committed(&s.end_drag(id, DragEnd::Commit)), &[0.0, 100.0]);
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(s.sizes(), &[30.0, 70.0]);
}

#[test]
fn a_cancelled_drag_puts_back_the_size_a_restore_opens_to() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[40.0, 60.0]);
    let _ = s.collapse(PanelId::new(0));
    let id = s.begin_drag(H0, at(0.0)).drag.unwrap();
    let _ = s.drag_to(id, at(25.0));
    assert_sizes(s.sizes(), &[25.0, 75.0]);
    let _ = s.end_drag(id, DragEnd::Cancel);
    assert_sizes(s.sizes(), &[0.0, 100.0]);
    assert_sizes(&committed(&s.expand(PanelId::new(0))), &[40.0, 60.0]);
}

#[test]
fn a_restore_after_home_collapsed_a_panel_opens_it_to_its_size_before_the_key() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[25.0, 75.0]);
    let _ = s.on_key(H0, &plain(KeyName::Home), LTR);
    assert_sizes(s.sizes(), &[0.0, 100.0]);
    assert_sizes(
        &committed(&s.on_key_up(H0, &up(KeyName::Home))),
        &[0.0, 100.0],
    );
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(s.sizes(), &[25.0, 75.0]);
}

#[test]
fn a_panel_that_starts_collapsed_opens_to_its_minimum() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[0.0, 100.0]);
    assert!(s.is_collapsed(PanelId::new(0)));
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(s.sizes(), &[20.0, 80.0]);
}

#[test]
fn enter_while_a_key_is_held_commits_once_from_before_the_key() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let out = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(&committed(&out), &[0.0, 100.0]);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Right)).committed, None);
    let _ = s.on_key(H0, &plain(KeyName::Enter), LTR);
    assert_sizes(s.sizes(), &[31.0, 69.0]);
}

#[test]
fn the_app_collapses_and_expands_a_panel() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    let out = s.collapse(PanelId::new(0));
    assert!(out.handled);
    assert_sizes(&changed(&out), &[0.0, 100.0]);
    assert_sizes(&committed(&out), &[0.0, 100.0]);
    assert_eq!(s.collapse(PanelId::new(0)), Outcome::default());
    assert_eq!(s.collapse(PanelId::new(1)), Outcome::default());
    assert_eq!(s.collapse(PanelId::new(2)), Outcome::default());
    assert_sizes(&committed(&s.expand(PanelId::new(0))), &[30.0, 70.0]);
    assert_eq!(s.expand(PanelId::new(0)), Outcome::default());

    let mut s = splitter(
        &[free(), free(), collapses_to_zero(20.0)],
        &[30.0, 40.0, 30.0],
    );
    let _ = s.collapse(PanelId::new(2));
    assert_sizes(s.sizes(), &[30.0, 70.0, 0.0]);
}

#[test]
fn the_app_collapses_through_the_handle_before_when_the_panel_after_is_full() {
    let mut s = splitter(
        &[free(), collapses_to_zero(20.0), panel(0.0, 30.0)],
        &[40.0, 30.0, 30.0],
    );
    assert_sizes(&committed(&s.collapse(PanelId::new(1))), &[70.0, 0.0, 30.0]);
}

#[test]
fn increment_and_decrement_step_and_commit_at_once() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let out = s.adjust(H0, 1);
    assert_sizes(&changed(&out), &[31.0, 69.0]);
    assert_sizes(&committed(&out), &[31.0, 69.0]);
    let _ = s.adjust(H0, -2);
    assert_sizes(s.sizes(), &[29.0, 71.0]);
}

#[test]
fn an_assistive_step_commits_held_keys_with_its_own_change() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    let out = s.adjust(H0, 1);
    assert_sizes(&committed(&out), &[32.0, 68.0]);
    assert_eq!(s.on_key_up(H0, &up(KeyName::Right)).committed, None);
}

#[test]
fn a_set_size_lands_where_a_drag_would() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    assert_sizes(&committed(&s.set_size(H0, 15.0)), &[20.0, 80.0]);
    assert_sizes(&committed(&s.set_size(H0, 5.0)), &[0.0, 100.0]);
    let _ = s.set_size(H0, 45.5);
    assert_sizes(s.sizes(), &[45.5, 54.5]);
    assert_eq!(s.set_size(H0, f64::NAN), Outcome::default());
    assert_eq!(s.set_size(H1, 10.0), Outcome::default());
}

#[test]
fn a_disabled_splitter_refuses_keys_drags_and_assistive_steps() {
    let mut s = splitter(&[collapses_to_zero(20.0), free()], &[30.0, 70.0]);
    assert_eq!(s.set_disabled(true), Outcome::default());
    assert!(s.disabled());
    assert_eq!(
        s.on_key(H0, &plain(KeyName::Right), LTR),
        Outcome::default()
    );
    assert_eq!(
        s.on_key(H0, &plain(KeyName::Enter), LTR),
        Outcome::default()
    );
    assert_eq!(s.toggle(H0), Outcome::default());
    assert_eq!(s.double_click(H0), Outcome::default());
    assert_eq!(s.begin_drag(H0, at(10.0)).drag, None);
    assert_eq!(s.adjust(H0, 1), Outcome::default());
    assert_eq!(s.set_size(H0, 50.0), Outcome::default());
    assert_sizes(s.sizes(), &[30.0, 70.0]);
    assert_eq!(s.set_disabled(false), Outcome::default());
    assert!(s.on_key(H0, &plain(KeyName::Right), LTR).handled);
}

#[test]
fn disabling_mid_drag_ends_it_with_its_sizes_and_commits_them() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(60.0));
    let out = s.set_disabled(true);
    assert_eq!(out.changed, None);
    assert_sizes(&committed(&out), &[40.0, 60.0]);
    assert!(!s.dragging());
    assert_eq!(s.drag_to(id, at(80.0)), Outcome::default());
}

#[test]
fn disabling_commits_held_keys() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let _ = s.on_key(H0, &plain(KeyName::Right), LTR);
    assert_sizes(&committed(&s.set_disabled(true)), &[31.0, 69.0]);
}

#[test]
fn set_layout_fits_the_sizes_to_the_panels() {
    let mut s = splitter(&[free(), free()], &[50.0, 50.0]);
    s.set_layout([1.0, 3.0]).unwrap();
    assert_sizes(s.sizes(), &[25.0, 75.0]);

    let mut s = splitter(&[panel(20.0, 100.0), free()], &[50.0, 50.0]);
    s.set_layout([10.0, 90.0]).unwrap();
    assert_sizes(s.sizes(), &[20.0, 80.0]);

    let mut s = splitter(&[panel(0.0, 30.0), free()], &[30.0, 70.0]);
    s.set_layout([50.0, 50.0]).unwrap();
    assert_sizes(s.sizes(), &[30.0, 70.0]);

    let s = splitter(
        &[collapses_to_zero(20.0), free(), free()],
        &[0.0, 50.0, 50.0],
    );
    assert_sizes(s.sizes(), &[0.0, 50.0, 50.0]);
}

#[test]
fn what_fitting_leaves_opens_a_collapsed_panel_where_it_fits() {
    let s = splitter(&[panel(0.0, 66.7), collapses_to_zero(20.0)], &[100.0, 0.0]);
    assert_sizes(s.sizes(), &[66.7, 33.3]);
}

#[test]
fn a_collapsed_panel_stays_collapsed_when_an_open_panel_takes_what_fitting_leaves() {
    let s = splitter(
        &[free(), panel(35.0, 100.0).collapsible(0.0).unwrap()],
        &[90.0, 10.0],
    );
    assert_sizes(s.sizes(), &[100.0, 0.0]);
}

#[test]
fn fitting_keeps_every_panel_in_bounds_when_some_sizes_can() {
    let bounded = Panel::new(20.0, 60.0).unwrap().collapsible(0.0).unwrap();
    assert_laid_out(&splitter(&[bounded, bounded], &[0.0, 0.0]), "new [0, 0]");
    let mut s = splitter(&[bounded, bounded], &[50.0, 50.0]);
    s.set_layout([0.0, 0.0]).unwrap();
    assert_laid_out(&s, "set_layout [0, 0]");
    let s = splitter(
        &[
            panel(0.0, 90.0),
            panel(35.0, 100.0).collapsible(0.0).unwrap(),
        ],
        &[100.0, 0.0],
    );
    assert_laid_out(&s, "a collapsed panel that must open");
}

fn folds(p: &Panel) -> bool {
    p.collapsed_size().is_some_and(|c| c < p.min())
}

fn bounds_reach_100(panels: &[Panel], shut: &[bool]) -> (bool, bool) {
    let (least, most) =
        panels
            .iter()
            .zip(shut)
            .fold((0.0, 0.0), |(least, most), (p, &shut)| {
                match p.collapsed_size().filter(|_| shut) {
                    Some(c) => (least + c, most + c),
                    None => (least + p.min(), most + p.max()),
                }
            });
    (least <= 100.0 + 1e-9, most >= 100.0 - 1e-9)
}

fn states_fitting_picks(panels: &[Panel], asked: &[f64]) -> Vec<bool> {
    let total: f64 = asked.iter().sum();
    let scale = if total > 0.0 { 100.0 / total } else { 1.0 };
    // A share between the collapsed size and the minimum snaps to the nearer of the two.
    let snaps_shut = |p: &Panel, size: f64| {
        let halfway = (p.collapsed_size().unwrap() + p.min()) / 2.0;
        size * scale < halfway
    };
    let mut shut: Vec<bool> = panels
        .iter()
        .zip(asked)
        .map(|(p, &size)| folds(p) && snaps_shut(p, size))
        .collect();
    match bounds_reach_100(panels, &shut) {
        (_, false) => {
            for i in 0..panels.len() {
                if bounds_reach_100(panels, &shut).1 {
                    break;
                }
                let mut opened = shut.clone();
                opened[i] = false;
                if bounds_reach_100(panels, &opened).0 {
                    shut = opened;
                }
            }
        }
        (false, _) => {
            for i in (0..panels.len()).rev() {
                if bounds_reach_100(panels, &shut).0 {
                    break;
                }
                let mut collapsed = shut.clone();
                collapsed[i] |= folds(&panels[i]);
                if bounds_reach_100(panels, &collapsed).1 {
                    shut = collapsed;
                }
            }
        }
        (true, true) => {}
    }
    shut
}

#[test]
fn fitting_passes_over_a_panel_whose_minimum_would_overshoot_and_opens_the_next() {
    let fixed = |size: f64| panel(size, size).collapsible(0.0).unwrap();
    let panels = [fixed(60.0), fixed(60.0), fixed(40.0)];
    let s = splitter(&panels, &[0.0, 0.0, 0.0]);
    assert_eq!(s.sizes(), [60.0, 0.0, 40.0]);
}

#[test]
fn fitting_opens_in_order_or_collapses_from_the_end_until_the_bounds_reach_100() {
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    let (mut satisfiable, mut left_out) = (0, 0);
    for run in 0..4000 {
        let count = 2 + random.below(5) as usize;
        let mut cuts: Vec<f64> = (1..count).map(|_| random.unit() * 100.0).collect();
        cuts.sort_by(f64::total_cmp);
        let edges: Vec<f64> = [0.0].into_iter().chain(cuts).chain([100.0]).collect();
        let open_fits = run % 2 == 0;
        let panels: Vec<Panel> = edges
            .windows(2)
            .map(|edge| {
                let fits = edge[1] - edge[0];
                let p = if open_fits {
                    panel(fits * random.unit(), fits + (100.0 - fits) * random.unit())
                } else {
                    let min = random.unit() * 60.0;
                    panel(min, min + (100.0 - min) * random.unit())
                };
                match random.below(3) {
                    0 => p.collapsible(p.min() * random.unit()).unwrap(),
                    _ => p,
                }
            })
            .collect();
        let asked: Vec<f64> = panels
            .iter()
            .map(|_| match random.below(3) {
                0 => 0.0,
                _ => random.unit() * 100.0,
            })
            .collect();
        let s = splitter(&panels, &asked);
        let what = format!("run {run}: {panels:?} asked {asked:?}");
        let shut = states_fitting_picks(&panels, &asked);
        if bounds_reach_100(&panels, &shut) == (true, true) {
            assert_laid_out(&s, &what);
            let collapsed: Vec<bool> = (0..panels.len())
                .map(|i| s.is_collapsed(PanelId::new(i)))
                .collect();
            assert_eq!(collapsed, shut, "{what}");
        }
        let some_layout = (0..1u32 << panels.len()).any(|bits| {
            let shut: Vec<bool> = (0..panels.len())
                .map(|i| bits >> i & 1 == 1 && folds(&panels[i]))
                .collect();
            bounds_reach_100(&panels, &shut) == (true, true)
        });
        if some_layout {
            satisfiable += 1;
            let in_bounds = s
                .sizes()
                .iter()
                .zip(&panels)
                .all(|(&size, p)| in_bounds(size, p));
            left_out += usize::from(!in_bounds);
        }
    }
    eprintln!("fitting left {left_out} of {satisfiable} satisfiable layouts out of bounds");
}

#[test]
fn fitting_many_collapsible_panels_takes_well_under_a_millisecond() {
    for count in [30, 100] {
        let opened = count / 2 - 1;
        let fixed = 100.0 / (opened as f64 + 0.5);
        let shut_or_fixed = |size: f64| panel(size, size).collapsible(0.0).unwrap();
        let mut panels = vec![shut_or_fixed(fixed); count];
        panels[0] = shut_or_fixed(fixed / 2.0);
        let zeros = vec![0.0; count];
        let expected: Vec<f64> = [fixed / 2.0]
            .into_iter()
            .chain(std::iter::repeat_n(fixed, opened))
            .chain(std::iter::repeat_n(0.0, count - opened - 1))
            .collect();
        let (mut new, mut set_layout) = (Duration::MAX, Duration::MAX);
        for _ in 0..20 {
            let started = Instant::now();
            let mut s = Splitter::new(panels.iter().copied(), zeros.iter().copied()).unwrap();
            new = new.min(started.elapsed());
            assert_sizes(s.sizes(), &expected);
            let started = Instant::now();
            s.set_layout(zeros.iter().copied()).unwrap();
            set_layout = set_layout.min(started.elapsed());
            assert_sizes(s.sizes(), &expected);
        }
        eprintln!("{count} collapsible panels: new {new:?}, set_layout {set_layout:?}");
        let limit = Duration::from_micros(100);
        assert!(new < limit && set_layout < limit, "{count} panels");
    }
}

#[test]
fn equal_starting_sizes_share_the_length_evenly() {
    let s = splitter(&[free(), free(), free()], &[1.0, 1.0, 1.0]);
    assert_sizes(s.sizes(), &[100.0 / 3.0; 3]);
}

#[test]
fn set_layout_ends_a_drag_without_restoring_or_committing() {
    let mut s = splitter(&[free(), free()], &[30.0, 70.0]);
    let id = s.begin_drag(H0, at(50.0)).drag.unwrap();
    let _ = s.drag_to(id, at(60.0));
    s.set_layout([50.0, 50.0]).unwrap();
    assert!(!s.dragging());
    assert_eq!(s.end_drag(id, DragEnd::Cancel), Outcome::default());
    assert_sizes(s.sizes(), &[50.0, 50.0]);
}

#[test]
fn the_boundary_refuses_what_it_cannot_lay_out() {
    let new = |panels: &[Panel], sizes: &[f64]| {
        Splitter::new(panels.iter().copied(), sizes.iter().copied()).map(|_| ())
    };
    assert_eq!(new(&[free()], &[100.0]), Err(ConfigError::TooFewPanels));
    assert_eq!(
        new(&[free(), free()], &[100.0]),
        Err(ConfigError::SizeCount)
    );
    assert_eq!(
        new(&[free(), free()], &[f64::NAN, 1.0]),
        Err(ConfigError::NonFinite)
    );
    assert_eq!(
        Panel::new(f64::INFINITY, 100.0),
        Err(ConfigError::NonFinite)
    );
    assert_eq!(free().collapsible(f64::NAN), Err(ConfigError::NonFinite));
    let s = || splitter(&[free(), free()], &[30.0, 70.0]);
    assert_eq!(
        s().with_steps(0.0, 10.0).map(|_| ()),
        Err(ConfigError::NonPositiveStep)
    );
    assert_eq!(
        s().with_steps(1.0, f64::NAN).map(|_| ()),
        Err(ConfigError::NonFinite)
    );
    let mut kept = s();
    assert_eq!(kept.set_layout([50.0]), Err(ConfigError::SizeCount));
    assert_sizes(kept.sizes(), &[30.0, 70.0]);
}

#[test]
fn a_handle_past_the_last_is_refused() {
    let mut s = splitter(&[free(), free()], &[50.0, 50.0]);
    for h in [H1, HandleId::new(usize::MAX)] {
        assert_eq!(s.handle(h), None);
        assert_eq!(s.begin_drag(h, at(0.0)).drag, None);
        assert_eq!(s.on_key(h, &plain(KeyName::Right), LTR), Outcome::default());
        assert_eq!(s.on_key_up(h, &up(KeyName::Right)), Outcome::default());
        assert_eq!(s.on_blur(h), Outcome::default());
        assert_eq!(s.toggle(h), Outcome::default());
        assert_eq!(s.double_click(h), Outcome::default());
        assert_eq!(s.adjust(h, 1), Outcome::default());
        assert_eq!(s.set_size(h, 10.0), Outcome::default());
    }
    assert_sizes(s.sizes(), &[50.0, 50.0]);
}

#[test]
fn panel_bounds_are_held_in_order() {
    let p = Panel::new(30.0, 20.0).unwrap().collapsible(40.0).unwrap();
    assert_eq!(
        (p.min(), p.max(), p.collapsed_size()),
        (30.0, 30.0, Some(30.0))
    );
    let p = Panel::new(-5.0, 150.0).unwrap();
    assert_eq!((p.min(), p.max(), p.collapsed_size()), (0.0, 100.0, None));
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn random_panels(random: &mut Xorshift) -> Vec<Panel> {
    let count = 2 + random.below(5) as usize;
    let min_below_an_even_share = 100.0 / (count + 1) as f64;
    let grows_to_the_whole = random.below(count as u64) as usize;
    (0..count)
        .map(|i| {
            let min = if random.below(3) == 0 {
                0.0
            } else {
                random.unit() * min_below_an_even_share
            };
            if i == grows_to_the_whole {
                return panel(min, 100.0);
            }
            let max = min + random.unit() * (100.0 - min);
            let p = panel(min, max);
            match random.below(3) {
                0 => p.collapsible(0.0).unwrap(),
                1 => p.collapsible(min / 2.0).unwrap(),
                _ => p,
            }
        })
        .collect()
}

fn in_bounds(size: f64, p: &Panel) -> bool {
    let open = size >= p.min() - 1e-6 && size <= p.max() + 1e-6;
    open || p.collapsed_size().is_some_and(|c| (size - c).abs() < 1e-6)
}

fn assert_laid_out(s: &Splitter, what: &str) {
    let sum: f64 = s.sizes().iter().sum();
    assert!(
        (sum - 100.0).abs() < 1e-9,
        "{what}: the sizes add up to {sum}: {:?}",
        s.sizes()
    );
    for (i, (&size, p)) in s.sizes().iter().zip(s.panels()).enumerate() {
        assert!(
            in_bounds(size, p),
            "{what}: panel {i} at {size} outside {p:?}"
        );
    }
    for h in s.handles() {
        assert!(
            h.min <= h.value + 1e-9 && h.value <= h.max + 1e-9,
            "{what}: handle {:?} reads {} outside {}..{}",
            h.id,
            h.value,
            h.min,
            h.max
        );
    }
}

#[test]
fn sizes_add_up_to_the_whole_stay_in_bounds_and_a_cancel_restores_them() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    let keys = [
        KeyName::Left,
        KeyName::Right,
        KeyName::Home,
        KeyName::End,
        KeyName::Enter,
    ];
    let mut cancels = 0;
    for run in 0..400 {
        let panels = random_panels(&mut random);
        let sizes: Vec<f64> = panels.iter().map(|_| random.unit() * 100.0).collect();
        let mut s = splitter(&panels, &sizes);
        assert_laid_out(&s, &format!("run {run} start"));
        for step in 0..60 {
            let handle = HandleId::new(random.below(panels.len() as u64 - 1) as usize);
            let what = format!("run {run} step {step}");
            match random.below(6) {
                0 | 1 => {
                    let key = keys[random.below(keys.len() as u64) as usize];
                    let mods = if random.below(2) == 0 {
                        SHIFT
                    } else {
                        Mods::NONE
                    };
                    let _ = s.on_key(handle, &press(key, mods), LTR);
                    if random.below(2) == 0 {
                        let _ = s.on_key_up(handle, &up(key));
                    }
                }
                2 => {
                    let before = s.sizes().to_vec();
                    let start = random.unit() * 100.0;
                    let id = s.begin_drag(handle, at(start)).drag.expect("a press");
                    for _ in 0..1 + random.below(4) {
                        let _ = s.drag_to(id, at(start + (random.unit() - 0.5) * 240.0));
                        assert_laid_out(&s, &format!("{what}, mid-drag"));
                    }
                    if random.below(2) == 0 {
                        let _ = s.end_drag(id, DragEnd::Cancel);
                        assert_eq!(s.sizes(), before.as_slice(), "{what}: a cancel");
                        cancels += 1;
                    } else {
                        let _ = s.end_drag(id, DragEnd::Commit);
                    }
                }
                3 => {
                    let _ = s.adjust(handle, random.below(21) as i32 - 10);
                }
                4 => {
                    let _ = s.set_size(handle, random.unit() * 120.0 - 10.0);
                }
                _ => {
                    let p = PanelId::new(random.below(panels.len() as u64) as usize);
                    let _ = if random.below(2) == 0 {
                        s.collapse(p)
                    } else {
                        s.expand(p)
                    };
                }
            }
            assert_laid_out(&s, &what);
        }
    }
    assert!(cancels > 1000, "only {cancels} cancels ran");
}
