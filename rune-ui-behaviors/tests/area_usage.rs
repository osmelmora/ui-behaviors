mod common;

use common::drive::{FRAME, SHIFT, center, focus, focused, key, node, plain, rect, states};
use rune::accesskit::Action;
use rune::{
    Cx, Direction, El, Env, Key, KeyEvent, Live, Mods, Runtime, ScrollSpec, TouchPhase, Tx, col, el,
};
use rune_ui_behaviors::{Area, AreaState, lens};
use serde_json::{Value, json};
use ui_behaviors::area::{Change, Reason};
use ui_behaviors::number::Grid;
use ui_behaviors::{Area as Model, LayoutDirection, Point};

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Mix,
    Color,
    Plain,
    RightToLeft,
    Scrolled,
    Look,
}

struct App {
    setup: Setup,
    value: Point,
    area: AreaState,
    changes: Vec<Change>,
    commits: Vec<Change>,
    refuse: bool,
    keys_past_the_area: usize,
    position: Live<[f32; 2]>,
    disable_on_drag: bool,
    width: f32,
    thumb_scale: f32,
    modal: bool,
    modal_on_drag: bool,
}

fn area(setup: Setup) -> Area<App> {
    let area = Area::new("pad", lens!(App => area), |s: &App| s.value)
        .on_change(|s: &mut App, change, tx: &mut Tx| {
            s.changes.push(change);
            if s.refuse {
                return false;
            }
            s.value = change.value;
            if s.disable_on_drag && change.reason == Reason::Drag {
                area(s.setup).set_disabled(s, true, tx);
            }
            s.modal |= s.modal_on_drag && change.reason == Reason::Drag;
            true
        })
        .on_commit(|s: &mut App, commit, _: &mut Tx| s.commits.push(commit));
    match setup {
        Setup::Mix | Setup::RightToLeft => area.axis_labels("Warmth", "Energy"),
        Setup::Color => area.value_text(|_, view| {
            let v = view.value;
            format!("{}% saturation, {}% brightness", v.x, v.y)
        }),
        Setup::Plain | Setup::Scrolled => area,
        Setup::Look => area.thumb(|s: &App, _| el().scale(s.thumb_scale).animate_layout()),
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let (name, dir) = match s.setup {
        Setup::Color => ("Color", LayoutDirection::LeftToRight),
        Setup::RightToLeft => ("Mix", LayoutDirection::RightToLeft),
        Setup::Mix | Setup::Plain | Setup::Scrolled | Setup::Look => {
            ("Mix", LayoutDirection::LeftToRight)
        }
    };
    let surface = el().size(s.width, 100.0).live_offset(&s.position);
    let pad = area(s.setup)
        .view(s, cx, name, dir, surface)
        .absolute(100.0, 50.0);
    let stage = match s.setup {
        Setup::Scrolled => el()
            .key("scroll")
            .size(340.0, 170.0)
            .scroll(ScrollSpec::default())
            .child(el().size(340.0, 420.0).child(pad)),
        _ => pad,
    };
    let mut root = col()
        .size(640.0, 400.0)
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.keys_past_the_area += 1;
            false
        })
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(stage)
        .child(
            el().key("after")
                .focusable(true)
                .size(10.0, 10.0)
                .absolute(0.0, 300.0),
        );
    if s.modal {
        root = root.child(
            el().key("modal")
                .size(200.0, 100.0)
                .absolute(400.0, 0.0)
                .modal(true, |s: &mut App| s.modal = false),
        );
    }
    match dir {
        LayoutDirection::LeftToRight => root,
        LayoutDirection::RightToLeft => root.dir(Direction::Rtl),
    }
}

fn run(setup: Setup) -> Runtime<App> {
    let hundred = Grid::new(0.0, 100.0, 1.0).unwrap();
    let (model, value) = match setup {
        Setup::Plain => (Model::default(), Point::new(0.125, 0.5)),
        Setup::Color => (Model::new(hundred.clone(), hundred), Point::new(60.0, 80.0)),
        Setup::Mix | Setup::RightToLeft => {
            (Model::new(hundred.clone(), hundred), Point::new(30.0, 70.0))
        }
        Setup::Scrolled | Setup::Look => {
            let fine = Grid::new(0.0, 100.0, 0.01).unwrap();
            (Model::new(fine.clone(), fine), Point::new(25.0, 75.0))
        }
    };
    let app = App {
        setup,
        value,
        area: AreaState::new(model),
        changes: Vec::new(),
        commits: Vec::new(),
        refuse: false,
        keys_past_the_area: 0,
        position: Live::new([0.0, 0.0]),
        disable_on_drag: false,
        width: 200.0,
        thumb_scale: 1.0,
        modal: false,
        modal_on_drag: false,
    };
    let mut rt = Runtime::new(app, view, (640.0, 400.0), Env::default());
    tick(&mut rt);
    rt
}

fn tick(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

fn at(rt: &Runtime<App>, fx: f32, fy: f32) -> (f32, f32) {
    let [x, y, w, h] = rect(rt, "pad");
    (x + w * fx, y + h * fy)
}

fn press(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(rt);
}

fn move_to(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    tick(rt);
}

fn release(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    tick(rt);
}

fn press_at(rt: &mut Runtime<App>, fx: f32, fy: f32) {
    let point = at(rt, fx, fy);
    press(rt, point);
}

fn move_to_at(rt: &mut Runtime<App>, fx: f32, fy: f32) {
    let point = at(rt, fx, fy);
    move_to(rt, point);
}

fn release_at(rt: &mut Runtime<App>, fx: f32, fy: f32) {
    let point = at(rt, fx, fy);
    release(rt, point);
}

fn change(x: f64, y: f64, reason: Reason) -> Change {
    Change {
        value: Point::new(x, y),
        reason,
    }
}

fn last(changes: &[Change]) -> Option<Change> {
    changes.last().copied()
}

fn thumb(rt: &Runtime<App>) -> Value {
    node(rt, "pad/thumb")
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn set(rt: &mut Runtime<App>, to: Point) {
    let setup = rt.state.setup;
    rt.update(move |s, tx| {
        area(setup).set(s, to, tx);
    });
    tick(rt);
}

fn set_disabled(rt: &mut Runtime<App>, disabled: bool) {
    let setup = rt.state.setup;
    rt.update(move |s, tx| area(setup).set_disabled(s, disabled, tx));
    tick(rt);
}

fn mods(alt: bool, ctrl: bool, cmd: bool) -> Mods {
    Mods {
        shift: false,
        ctrl,
        alt,
        cmd,
        logo: false,
    }
}

#[test]
fn a_press_moves_the_thumb_there_and_arrows_step_it() {
    let mut rt = run(Setup::Mix);
    let point = at(&rt, 0.75, 0.75);
    press(&mut rt, point);
    release(&mut rt, point);
    assert_eq!(rt.state.changes, [change(75.0, 25.0, Reason::TrackPress)]);
    assert_eq!(rt.state.commits, [change(75.0, 25.0, Reason::TrackPress)]);
    assert_eq!(focused(&rt), "pad/thumb");
    plain(&mut rt, Key::Up);
    assert_eq!(
        last(&rt.state.changes),
        Some(change(75.0, 26.0, Reason::StepKey))
    );
    assert_eq!(
        last(&rt.state.commits),
        Some(change(75.0, 26.0, Reason::StepKey))
    );
    let thumb = thumb(&rt);
    assert_eq!(thumb["role"], "slider");
    assert_eq!(thumb["name"], "Mix");
    assert_eq!(thumb["value"], "Warmth 75%, Energy 26%");
    assert_eq!(thumb["range"], json!([75.0, 0.0, 100.0, null]));
}

#[test]
fn the_thumb_is_a_tab_stop_centered_on_the_value_and_overhangs_a_corner() {
    let mut rt = run(Setup::Mix);
    assert_eq!(rect(&rt, "pad"), [100.0, 50.0, 200.0, 100.0]);
    assert_eq!(rect(&rt, "pad/thumb"), [152.0, 72.0, 16.0, 16.0]);
    let thumb = thumb(&rt);
    assert_eq!(thumb["value"], "Warmth 30%, Energy 70%");
    assert_eq!(actions(&thumb), ["focus", "increment", "decrement"]);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "pad/thumb(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    set(&mut rt, Point::new(0.0, 0.0));
    assert_eq!(rect(&rt, "pad/thumb"), [92.0, 142.0, 16.0, 16.0]);
    assert!(rt.state.commits.is_empty());
}

#[test]
fn the_saved_color_changes_when_a_drag_ends_reset_sets_it_and_lock_stops_changes() {
    let mut rt = run(Setup::Color);
    assert_eq!(thumb(&rt)["name"], "Color");
    assert_eq!(thumb(&rt)["value"], "60% saturation, 80% brightness");
    let (x, y) = at(&rt, 0.5, 0.5);
    press(&mut rt, (x, y));
    for i in 1..=10 {
        move_to(&mut rt, (x - 5.0 * i as f32, y));
    }
    assert_eq!(thumb(&rt)["value"], "25% saturation, 50% brightness");
    assert!(rt.state.commits.is_empty());
    release(&mut rt, (x - 50.0, y));
    assert_eq!(rt.state.commits, [change(25.0, 50.0, Reason::Drag)]);
    plain(&mut rt, Key::Right);
    assert_eq!(
        last(&rt.state.commits),
        Some(change(26.0, 50.0, Reason::StepKey))
    );
    set(&mut rt, Point::new(60.0, 80.0));
    assert_eq!(
        last(&rt.state.changes),
        Some(change(60.0, 80.0, Reason::Imperative))
    );
    assert_eq!(thumb(&rt)["value"], "60% saturation, 80% brightness");
    assert_eq!(rt.state.commits.len(), 2);
    set_disabled(&mut rt, true);
    assert!(states(&thumb(&rt)).contains(&"disabled"));
    let heard = rt.state.changes.len();
    press(&mut rt, (x, y));
    move_to(&mut rt, (x - 50.0, y));
    release(&mut rt, (x - 50.0, y));
    assert_eq!(thumb(&rt)["value"], "60% saturation, 80% brightness");
    assert_eq!(rt.state.changes.len(), heard);
    assert_eq!(rt.state.commits.len(), 2);
}

#[test]
fn a_drag_past_each_edge_holds_the_value_at_the_bounds() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    move_to(&mut rt, (340.0, 10.0));
    assert_eq!(rt.state.value, Point::new(100.0, 100.0));
    move_to(&mut rt, (60.0, 190.0));
    assert_eq!(rt.state.value, Point::new(0.0, 0.0));
    release(&mut rt, (60.0, 190.0));
    assert_eq!(rt.state.commits, [change(0.0, 0.0, Reason::Drag)]);
}

#[test]
fn a_press_on_the_thumb_jumps_the_value_under_the_pointer() {
    let mut rt = run(Setup::Mix);
    press(&mut rt, (165.0, 85.0));
    release(&mut rt, (165.0, 85.0));
    assert_eq!(rt.state.changes, [change(33.0, 65.0, Reason::TrackPress)]);
    assert_eq!(rt.state.commits, [change(33.0, 65.0, Reason::TrackPress)]);
    assert_eq!(focused(&rt), "pad/thumb");
}

#[test]
fn keys_step_each_axis_and_shift_pages_home_and_end_jump() {
    let mut rt = run(Setup::Mix);
    focus(&mut rt, "pad/thumb");
    let steps = [
        (Key::Right, Mods::default(), (31.0, 70.0)),
        (Key::Right, SHIFT, (41.0, 70.0)),
        (Key::Down, Mods::default(), (41.0, 69.0)),
        (Key::Up, SHIFT, (41.0, 79.0)),
        (Key::PageUp, Mods::default(), (41.0, 89.0)),
        (Key::PageDown, Mods::default(), (41.0, 79.0)),
        (Key::Home, Mods::default(), (0.0, 79.0)),
        (Key::End, Mods::default(), (100.0, 79.0)),
    ];
    let count = steps.len();
    for (k, m, (x, y)) in steps {
        key(&mut rt, k.clone(), m);
        assert_eq!(
            last(&rt.state.commits),
            Some(change(x, y, Reason::StepKey)),
            "{k:?}"
        );
    }
    plain(&mut rt, Key::End);
    assert_eq!(rt.state.commits.len(), count);
    assert_eq!(rt.state.keys_past_the_area, 0);
    assert_eq!(focused(&rt), "pad/thumb(ring)");
}

#[test]
fn keys_with_alt_control_or_command_go_on_to_the_app() {
    let mut rt = run(Setup::Mix);
    focus(&mut rt, "pad/thumb");
    key(&mut rt, Key::Right, mods(true, false, false));
    key(&mut rt, Key::Up, mods(false, true, false));
    key(&mut rt, Key::Home, mods(false, false, true));
    assert_eq!(rt.state.value, Point::new(30.0, 70.0));
    assert!(rt.state.changes.is_empty());
    assert_eq!(rt.state.keys_past_the_area, 3);
}

#[test]
fn assistive_increment_and_decrement_step_x_and_commit_as_a_key_does() {
    let mut rt = run(Setup::Mix);
    assert!(rt.accessibility_action("pad/thumb", Action::Increment, None));
    tick(&mut rt);
    assert_eq!(rt.state.commits, [change(31.0, 70.0, Reason::StepKey)]);
    assert!(rt.accessibility_action("pad/thumb", Action::Decrement, None));
    tick(&mut rt);
    assert_eq!(
        last(&rt.state.commits),
        Some(change(30.0, 70.0, Reason::StepKey))
    );
    assert_eq!(thumb(&rt)["range"], json!([30.0, 0.0, 100.0, null]));
}

#[test]
fn escape_or_a_window_blur_ends_a_drag_and_commits_where_it_was() {
    for blur in [false, true] {
        let mut rt = run(Setup::Mix);
        press_at(&mut rt, 0.75, 0.75);
        move_to_at(&mut rt, 0.5, 0.5);
        if blur {
            rt.window_focus(false);
            tick(&mut rt);
        } else {
            plain(&mut rt, Key::Escape);
        }
        let to = at(&rt, 0.25, 0.25);
        move_to(&mut rt, to);
        release(&mut rt, to);
        assert_eq!(rt.state.value, Point::new(50.0, 50.0), "blur {blur}");
        assert_eq!(
            rt.state.commits,
            [change(50.0, 50.0, Reason::Drag)],
            "blur {blur}"
        );
    }
}

#[test]
fn an_area_disabled_mid_drag_commits_where_it_was_and_keeps_focus() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.75, 0.75);
    move_to_at(&mut rt, 0.5, 0.5);
    set_disabled(&mut rt, true);
    assert_eq!(rt.state.commits, [change(50.0, 50.0, Reason::Drag)]);
    let to = at(&rt, 0.25, 0.25);
    move_to(&mut rt, to);
    release(&mut rt, to);
    assert_eq!(rt.state.value, Point::new(50.0, 50.0));
    assert_eq!(rt.state.commits.len(), 1);
    assert_eq!(focused(&rt), "pad/thumb");
}

#[test]
fn a_disabled_area_reads_disabled_leaves_the_tab_order_and_takes_no_press_or_key() {
    let mut rt = run(Setup::Mix);
    set_disabled(&mut rt, true);
    let thumb = thumb(&rt);
    assert_eq!(states(&thumb), ["disabled"]);
    assert_eq!(actions(&thumb), ["focus"]);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    let point = at(&rt, 0.75, 0.75);
    press(&mut rt, point);
    release(&mut rt, point);
    assert_eq!(focused(&rt), "");
    press(&mut rt, (160.0, 80.0));
    release(&mut rt, (160.0, 80.0));
    assert_eq!(focused(&rt), "pad/thumb");
    let past = rt.state.keys_past_the_area;
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.keys_past_the_area, past + 1);
    assert!(rt.state.changes.is_empty());
    assert!(rt.state.commits.is_empty());
    set_disabled(&mut rt, false);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "pad/thumb(ring)");
}

#[test]
fn right_to_left_counts_x_from_the_right_and_swaps_left_and_right() {
    let mut rt = run(Setup::RightToLeft);
    assert_eq!(rect(&rt, "pad"), [340.0, 50.0, 200.0, 100.0]);
    assert_eq!(rect(&rt, "pad/thumb"), [472.0, 72.0, 16.0, 16.0]);
    let point = at(&rt, 0.75, 0.75);
    press(&mut rt, point);
    release(&mut rt, point);
    assert_eq!(rt.state.commits, [change(25.0, 25.0, Reason::TrackPress)]);
    plain(&mut rt, Key::Left);
    assert_eq!(rt.state.value, Point::new(26.0, 25.0));
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.value, Point::new(24.0, 25.0));
}

#[test]
fn a_refused_change_keeps_the_value_and_the_release_commits_it_naming_the_press() {
    let mut rt = run(Setup::Mix);
    rt.state.refuse = true;
    press_at(&mut rt, 0.75, 0.75);
    move_to_at(&mut rt, 0.5, 0.5);
    release_at(&mut rt, 0.5, 0.5);
    assert_eq!(
        rt.state.changes,
        [
            change(75.0, 25.0, Reason::TrackPress),
            change(50.0, 50.0, Reason::Drag)
        ]
    );
    assert_eq!(rt.state.commits, [change(30.0, 70.0, Reason::TrackPress)]);
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.commits.len(), 1);
    assert_eq!(rect(&rt, "pad/thumb"), [152.0, 72.0, 16.0, 16.0]);
}

#[test]
fn the_default_text_names_x_and_y_with_percentages_rounded_half_up() {
    let rt = run(Setup::Plain);
    let thumb = thumb(&rt);
    assert_eq!(thumb["value"], "X 13%, Y 50%");
    assert_eq!(thumb["range"], json!([0.125, 0.0, 1.0, null]));
}

#[test]
fn a_drag_during_a_gliding_scroll_reads_the_surface_where_it_is_drawn() {
    for on_thumb in [false, true] {
        let mut rt = run(Setup::Scrolled);
        let resting = rect(&rt, "pad")[1];
        let start = match on_thumb {
            true => center(&rt, "pad/thumb"),
            false => at(&rt, 0.5, 0.5),
        };
        press(&mut rt, start);
        rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 45.0));
        for _ in 0..4 {
            rt.frame(FRAME);
        }
        let [x, y, w, h] = rect(&rt, "pad");
        assert!(
            (resting - 44.5..resting - 0.5).contains(&y),
            "the scroll glides, at {y}"
        );
        let point = (x + w * 0.55, y + h / 2.0);
        move_to(&mut rt, point);
        release(&mut rt, point);
        let heard = thumb(&rt)["value"].clone();
        assert_eq!(heard, "X 55%, Y 50%", "on the thumb {on_thumb}");
        assert_eq!(
            rt.state.commits,
            [change(55.0, 50.0, Reason::Drag)],
            "on the thumb {on_thumb}"
        );
    }
}

#[test]
fn a_drag_reads_a_surface_moved_by_a_fraction_of_a_point_where_it_is_drawn() {
    let mut rt = run(Setup::Scrolled);
    press_at(&mut rt, 0.5, 0.5);
    rt.update(|s, tx| {
        s.position.set([0.4, 0.0]);
        tx.live_only();
    });
    tick(&mut rt);
    let [x, y, _, _] = rect(&rt, "pad");
    assert!(x.fract() > 0.0 && x.fract() < 0.5, "drawn at {x}");
    move_to(&mut rt, (x.floor() + 120.0, y + 32.0));
    assert_eq!(rt.state.value, Point::new(59.8, 68.0));
}

#[test]
fn a_touch_on_the_area_takes_the_pointer_from_a_mouse_drag_which_commits_where_the_mouse_left_it() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    move_to_at(&mut rt, 0.7, 0.2);
    let (x, y) = at(&rt, 0.3, 0.8);
    rt.touch(1, TouchPhase::Started, x, y, 1.0);
    tick(&mut rt);
    assert_eq!(rt.state.commits, [change(70.0, 80.0, Reason::Drag)]);
    assert_eq!(rt.state.value, Point::new(30.0, 20.0));
    let (x, y) = at(&rt, 0.4, 0.7);
    rt.touch(1, TouchPhase::Moved, x, y, 1.02);
    tick(&mut rt);
    rt.touch(1, TouchPhase::Ended, x, y, 1.04);
    tick(&mut rt);
    assert_eq!(
        rt.state.changes,
        [
            change(50.0, 50.0, Reason::TrackPress),
            change(70.0, 80.0, Reason::Drag),
            change(30.0, 20.0, Reason::Drag),
            change(70.0, 80.0, Reason::Drag),
            change(30.0, 20.0, Reason::TrackPress),
            change(40.0, 30.0, Reason::Drag),
        ]
    );
    assert_eq!(
        rt.state.commits,
        [
            change(70.0, 80.0, Reason::Drag),
            change(40.0, 30.0, Reason::Drag)
        ]
    );
}

#[test]
fn a_second_mouse_press_with_no_release_where_the_mouse_moved_in_its_frame_puts_the_move_back() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    let (x, y) = at(&rt, 0.7, 0.2);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(&mut rt);
    release(&mut rt, (x, y));
    assert_eq!(
        rt.state.changes,
        [
            change(50.0, 50.0, Reason::TrackPress),
            change(70.0, 80.0, Reason::Drag),
            change(50.0, 50.0, Reason::Drag),
            change(70.0, 80.0, Reason::TrackPress),
        ]
    );
    assert_eq!(
        rt.state.commits,
        [
            change(50.0, 50.0, Reason::Drag),
            change(70.0, 80.0, Reason::TrackPress)
        ]
    );
}

#[test]
fn a_second_mouse_press_with_no_release_between_in_a_later_frame_commits_the_drag_where_it_was() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    move_to_at(&mut rt, 0.7, 0.2);
    let (x, y) = at(&rt, 0.7, 0.2);
    rt.pointer_down(x, y);
    tick(&mut rt);
    release(&mut rt, (x, y));
    assert_eq!(
        rt.state.changes,
        [
            change(50.0, 50.0, Reason::TrackPress),
            change(70.0, 80.0, Reason::Drag)
        ]
    );
    assert_eq!(
        rt.state.commits,
        [
            change(70.0, 80.0, Reason::Drag),
            change(70.0, 80.0, Reason::TrackPress)
        ]
    );
}

#[test]
fn a_touch_on_another_control_ends_a_mouse_drag_where_the_mouse_left_it() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    move_to_at(&mut rt, 0.7, 0.2);
    let (x, y) = center(&rt, "after");
    rt.touch(1, TouchPhase::Started, x, y, 1.0);
    tick(&mut rt);
    rt.touch(1, TouchPhase::Ended, x, y, 1.02);
    tick(&mut rt);
    assert_eq!(rt.state.value, Point::new(70.0, 80.0));
    assert_eq!(
        rt.state.changes,
        [
            change(50.0, 50.0, Reason::TrackPress),
            change(70.0, 80.0, Reason::Drag),
            change(0.0, 0.0, Reason::Drag),
            change(70.0, 80.0, Reason::Drag),
        ]
    );
    assert_eq!(rt.state.commits, [change(70.0, 80.0, Reason::Drag)]);
    assert_eq!(focused(&rt), "after");
}

#[test]
fn a_modal_the_app_opens_from_a_drag_change_ends_the_drag_where_the_move_took_it() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    rt.state.modal_on_drag = true;
    move_to_at(&mut rt, 0.7, 0.2);
    move_to_at(&mut rt, 0.6, 0.5);
    release_at(&mut rt, 0.6, 0.5);
    assert!(rt.state.modal);
    assert_eq!(rt.state.value, Point::new(70.0, 80.0));
    assert_eq!(rt.state.commits, [change(70.0, 80.0, Reason::Drag)]);
}

#[test]
fn a_press_and_drag_on_a_scaled_thumb_read_the_surface_under_the_pointer() {
    let mut rt = run(Setup::Look);
    rt.update(|s, tx| {
        s.thumb_scale = 2.0;
        tx.instant();
    });
    tick(&mut rt);
    assert_eq!(rect(&rt, "pad/thumb"), [134.0, 59.0, 32.0, 32.0]);
    press(&mut rt, (158.0, 75.0));
    assert_eq!(rt.state.value, Point::new(29.0, 75.0));
    move_to(&mut rt, (220.0, 90.0));
    release(&mut rt, (220.0, 90.0));
    assert_eq!(rt.state.commits, [change(60.0, 60.0, Reason::Drag)]);
}

#[test]
fn a_press_on_a_thumb_gliding_to_a_value_the_app_set_reads_the_surface_under_the_pointer() {
    let mut rt = run(Setup::Look);
    rt.update(|s, tx| {
        s.value = Point::new(75.0, 75.0);
        tx.animated();
    });
    rt.frame(FRAME);
    let [x, y, w, h] = rect(&rt, "pad/thumb");
    assert!(x > 142.0 && x < 242.0, "the thumb glides, at {x}");
    let point = (x + w / 2.0, y + h / 2.0);
    press(&mut rt, point);
    release(&mut rt, point);
    assert_eq!(rt.state.commits, [change(27.42, 75.0, Reason::TrackPress)]);
}

#[test]
fn a_press_where_a_gliding_thumb_overhangs_the_surface_at_its_value_reads_the_surface_there() {
    let mut rt = run(Setup::Look);
    rt.update(|s, tx| {
        s.value = Point::new(75.0, 98.0);
        tx.animated();
    });
    rt.frame(FRAME);
    let [x, y, _, _] = rect(&rt, "pad/thumb");
    assert!(x < 242.0 && y > 44.0, "the thumb glides, at {x}, {y}");
    press(&mut rt, (250.0, 47.0));
    release(&mut rt, (250.0, 47.0));
    assert_eq!(rt.state.commits, [change(75.0, 100.0, Reason::TrackPress)]);
}

#[test]
fn a_drag_from_the_thumb_reads_a_surface_resized_and_moved_where_it_is_drawn() {
    for (value, start, pressed) in [
        (
            Point::new(25.0, 75.0),
            (154.0, 75.0),
            Point::new(27.0, 75.0),
        ),
        (
            Point::new(27.0, 98.0),
            (154.0, 47.0),
            Point::new(27.0, 100.0),
        ),
    ] {
        let mut rt = run(Setup::Look);
        set(&mut rt, value);
        press(&mut rt, start);
        assert_eq!(rt.state.value, pressed, "from {start:?}");
        rt.update(|s, tx| {
            s.width = 120.0;
            s.position.set([0.4, 9.0]);
            tx.instant();
        });
        tick(&mut rt);
        let [x, y, w, h] = rect(&rt, "pad");
        assert!(x.fract() > 0.0, "drawn at {x}");
        let point = (x + w * 0.6, y + h * 0.4);
        move_to(&mut rt, point);
        release(&mut rt, point);
        assert_eq!(
            rt.state.commits,
            [change(60.0, 60.0, Reason::Drag)],
            "from {start:?}"
        );
    }
}

#[test]
fn disabling_the_area_while_taking_a_drag_change_commits_the_reason_from_before_it() {
    let mut rt = run(Setup::Mix);
    press_at(&mut rt, 0.5, 0.5);
    rt.state.disable_on_drag = true;
    move_to_at(&mut rt, 0.7, 0.2);
    assert!(rt.state.area.model().disabled());
    assert_eq!(rt.state.value, Point::new(70.0, 80.0));
    assert_eq!(rt.state.commits, [change(70.0, 80.0, Reason::TrackPress)]);
}
