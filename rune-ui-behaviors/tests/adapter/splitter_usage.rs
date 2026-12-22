use crate::common;

use common::drive::{FRAME, center, focus, focused, has, key, node, plain, rect, states};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::json;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el};
use rune_ui_behaviors::{Splitter, SplitterState, lens};
use ui_behaviors::splitter::{Panel, PanelId};
use ui_behaviors::{LayoutDirection, Orientation, Splitter as Model};

const NAMES: [&str; 2] = ["Resize sidebar", "Resize main"];
const SHARED_POINTS: f32 = 300.0;
const HANDLE_POINTS: f32 = 8.0;
const LONG: f32 = SHARED_POINTS + 2.0 * HANDLE_POINTS;
const ACROSS: f32 = 100.0;

struct App {
    split: SplitterState,
    dir: LayoutDirection,
    scale: Option<f32>,
    log: Vec<String>,
}

fn app(orientation: Orientation, dir: LayoutDirection) -> App {
    let panels = [
        Panel::new(10.0, 100.0).unwrap().collapsible(0.0).unwrap(),
        Panel::new(20.0, 100.0).unwrap(),
        Panel::new(0.0, 40.0).unwrap(),
    ];
    let model = Model::new(panels, [20.0, 50.0, 30.0])
        .unwrap()
        .with_orientation(orientation);
    App {
        split: SplitterState::new(model),
        dir,
        scale: None,
        log: Vec::new(),
    }
}

fn splitter() -> Splitter<App> {
    Splitter::new("split", lens!(App => split))
        .handle_label(|_, h| NAMES[h.index].into())
        .value_text(|_, h| format!("{:.0} percent", h.value))
        .on_change(|s: &mut App, sizes, _| s.log.push(format!("change {sizes:?}")))
        .on_commit(|s: &mut App, sizes, _| s.log.push(format!("commit {sizes:?}")))
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let panels = vec![
        el().label("Sidebar").child(stop("sidebar-button")),
        el().label("Main"),
        el().label("Preview"),
    ];
    let vertical = s.split.model().orientation() == Orientation::Vertical;
    let (w, h) = if vertical {
        (ACROSS, LONG)
    } else {
        (LONG, ACROSS)
    };
    let mut stage = el()
        .size(400.0, 400.0)
        .child(splitter().view(s, cx, s.dir, panels).size(w, h));
    if let Some(k) = s.scale {
        stage = stage.scale(k);
    }
    col()
        .size(800.0, 800.0)
        .child(stop("before"))
        .child(stage)
        .child(stop("after"))
}

fn run(s: App) -> Runtime<App> {
    let mut rt = Runtime::new(s, view, (800.0, 800.0), Env::default());
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, _| {
        s.log.push(format!("app {:?}", ev.key));
        false
    });
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn take(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn release(rt: &mut Runtime<App>, k: Key) {
    rt.key_up(KeyEvent {
        key: k,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
}

fn tab_order(rt: &mut Runtime<App>, presses: usize) -> Vec<String> {
    (0..presses)
        .map(|_| {
            plain(rt, Key::Tab);
            focused(rt)
        })
        .collect()
}

fn press(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
}

fn move_to(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.frame(FRAME);
}

fn lift(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn quickstart_a_handle_reads_as_a_splitter_and_an_arrow_resizes_live_then_commits() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    let handle = node(&rt, "split/handle/0");
    assert_eq!(
        (
            &handle["role"],
            &handle["name"],
            &handle["orientation"],
            &handle["controls"],
            &handle["range"],
            &handle["value"],
        ),
        (
            &json!("splitter"),
            &json!("Resize sidebar"),
            &json!("vertical"),
            &json!(["split/panel/0"]),
            &json!([20.0, 0.0, 80.0, 1.0]),
            &json!("20 percent"),
        )
    );
    assert_eq!(
        node(&rt, "split/handle/1")["range"],
        json!([50.0, 40.0, 80.0, 1.0])
    );
    let widths: Vec<f32> = (0..3)
        .map(|i| rect(&rt, &format!("split/panel/{i}"))[2])
        .collect();
    assert_eq!(widths, [60.0, 150.0, 90.0]);

    focus(&mut rt, "before");
    assert_eq!(
        tab_order(&mut rt, 4),
        [
            "sidebar-button(ring)",
            "split/handle/0(ring)",
            "split/handle/1(ring)",
            "after(ring)"
        ]
    );
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["change [21.0, 49.0, 30.0]"]);
    release(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["commit [21.0, 49.0, 30.0]"]);
    assert_eq!(node(&rt, "split/handle/0")["value"], "21 percent");
}

#[test]
fn keys_with_a_modifier_reach_the_app_and_runes_step_handler_swallows_the_cross_arrows() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "split/handle/1");
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::PageDown);
    key(&mut rt, Key::Right, alt);
    assert_eq!(take(&mut rt), ["app Right"]);
    plain(&mut rt, Key::End);
    assert_eq!(take(&mut rt), ["change [20.0, 80.0, 0.0]"]);
}

#[test]
fn a_drag_moves_the_handle_by_the_pointers_travel_without_taking_focus() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "before");
    let (x, y) = center(&rt, "split/handle/1");
    press(&mut rt, (x, y));
    assert_eq!(focused(&rt), "before");
    move_to(&mut rt, (x + 30.0, y));
    assert_eq!(take(&mut rt), ["change [20.0, 60.0, 20.0]"]);
    assert_eq!(rect(&rt, "split/panel/1")[2], 180.0);
    lift(&mut rt, (x + 30.0, y));
    assert_eq!(take(&mut rt), ["commit [20.0, 60.0, 20.0]"]);

    let (x, y) = center(&rt, "split/handle/1");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x - 45.0, y));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    lift(&mut rt, (x - 45.0, y));
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 45.0, 35.0]", "change [20.0, 60.0, 20.0]"]
    );
}

#[test]
fn under_a_scaled_parent_a_drag_counts_window_points() {
    let mut s = app(Orientation::Horizontal, LayoutDirection::LeftToRight);
    s.scale = Some(2.0);
    let mut rt = run(s);
    let (x, y) = center(&rt, "split/handle/1");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 60.0, y));
    lift(&mut rt, (x + 60.0, y));
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 60.0, 20.0]", "commit [20.0, 60.0, 20.0]"]
    );
}

#[test]
fn right_to_left_the_first_panel_sits_at_the_right_and_left_grows_it() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::RightToLeft));
    let x = |rt: &Runtime<App>, i: usize| rect(rt, &format!("split/panel/{i}"))[0];
    assert!(x(&rt, 0) > x(&rt, 1) && x(&rt, 1) > x(&rt, 2));
    let (hx, hy) = center(&rt, "split/handle/0");
    press(&mut rt, (hx, hy));
    move_to(&mut rt, (hx - 30.0, hy));
    lift(&mut rt, (hx - 30.0, hy));
    assert_eq!(
        take(&mut rt),
        ["change [30.0, 40.0, 30.0]", "commit [30.0, 40.0, 30.0]"]
    );
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(
        take(&mut rt),
        [
            "change [31.0, 39.0, 30.0]",
            "change [30.0, 40.0, 30.0]",
            "change [29.0, 41.0, 30.0]"
        ]
    );
}

#[test]
fn a_vertical_group_stacks_its_panels_and_takes_up_and_down() {
    let mut rt = run(app(Orientation::Vertical, LayoutDirection::LeftToRight));
    let heights: Vec<f32> = (0..3)
        .map(|i| rect(&rt, &format!("split/panel/{i}"))[3])
        .collect();
    assert_eq!(heights, [60.0, 150.0, 90.0]);
    assert_eq!(node(&rt, "split/handle/0")["orientation"], "horizontal");
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    key(&mut rt, Key::Up, common::drive::SHIFT);
    assert_eq!(
        take(&mut rt),
        ["change [21.0, 49.0, 30.0]", "change [11.0, 59.0, 30.0]"]
    );
    let (x, y) = center(&rt, "split/handle/0");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x, y + 27.0));
    lift(&mut rt, (x, y + 27.0));
    assert_eq!(
        take(&mut rt),
        [
            "commit [11.0, 59.0, 30.0]",
            "change [20.0, 50.0, 30.0]",
            "commit [20.0, 50.0, 30.0]"
        ],
        "the press commits the keys still held"
    );
}

#[test]
fn a_double_click_while_an_arrow_is_held_commits_the_arrow_then_the_collapse() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["change [21.0, 49.0, 30.0]"]);
    let at = center(&rt, "split/handle/0");
    for _ in 0..2 {
        press(&mut rt, at);
        lift(&mut rt, at);
    }
    release(&mut rt, Key::Right);
    assert_eq!(
        take(&mut rt),
        [
            "commit [21.0, 49.0, 30.0]",
            "change [0.0, 70.0, 30.0]",
            "commit [0.0, 70.0, 30.0]"
        ]
    );
}

#[test]
fn escape_after_the_keys_came_up_elsewhere_leaves_one_commit_for_the_keys() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Right);
    key(&mut rt, Key::Left, common::drive::SHIFT);
    let (x, y) = center(&rt, "split/handle/0");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 30.0, y));
    focus(&mut rt, "before");
    release(&mut rt, Key::Left);
    release(&mut rt, Key::Right);
    plain(&mut rt, Key::Escape);
    lift(&mut rt, (x + 30.0, y));
    assert_eq!(
        take(&mut rt),
        [
            "change [21.0, 49.0, 30.0]",
            "change [11.0, 59.0, 30.0]",
            "commit [11.0, 59.0, 30.0]",
            "change [21.0, 49.0, 30.0]",
            "change [11.0, 59.0, 30.0]"
        ]
    );
    assert!(!rt.state.split.model().dragging());
}

#[test]
fn escape_cancels_a_drag_that_a_refused_app_collapse_left_open() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    let (x, y) = center(&rt, "split/handle/0");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 30.0, y));
    rt.update(|s, tx| splitter().collapse(s, PanelId::new(9), tx));
    rt.frame(FRAME);
    plain(&mut rt, Key::Escape);
    lift(&mut rt, (x + 30.0, y));
    assert_eq!(
        take(&mut rt),
        ["change [30.0, 40.0, 30.0]", "change [20.0, 50.0, 30.0]"]
    );
    assert!(!rt.state.split.model().dragging());
    let interval = rt.double_click_interval;
    rt.frame(interval + FRAME);
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 30.0, y));
    lift(&mut rt, (x + 30.0, y));
    assert_eq!(
        take(&mut rt),
        ["change [30.0, 40.0, 30.0]", "commit [30.0, 40.0, 30.0]"]
    );
}

fn short_content_view(s: &App, cx: &mut Cx<App>) -> El {
    let short = el()
        .key("short-content")
        .h(40.0)
        .role("button")
        .label("Short content")
        .on_press(|s: &mut App| s.log.push("content pressed".to_owned()));
    let panels = vec![short, el().label("Main"), el().label("Preview")];
    splitter().view(s, cx, s.dir, panels).size(LONG, ACROSS)
}

#[test]
fn a_panels_content_keeps_its_own_height_and_hit_area_across_the_group() {
    let s = app(Orientation::Horizontal, LayoutDirection::LeftToRight);
    let mut rt = Runtime::new(s, short_content_view, (LONG, ACROSS), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    assert_eq!(rect(&rt, "split/panel/0")[3], ACROSS);
    assert_eq!(rect(&rt, "short-content")[3], 40.0);
    let [x, y, _, _] = rect(&rt, "split/panel/0");
    press(&mut rt, (x + 20.0, y + 80.0));
    lift(&mut rt, (x + 20.0, y + 80.0));
    assert!(take(&mut rt).is_empty(), "a click below the content");
    let interval = rt.double_click_interval;
    rt.frame(interval + FRAME);
    press(&mut rt, (x + 20.0, y + 20.0));
    lift(&mut rt, (x + 20.0, y + 20.0));
    assert_eq!(take(&mut rt), ["content pressed"]);
}

#[test]
fn enter_collapses_the_sidebar_out_of_the_tab_order_and_its_handle_still_controls_it() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "split/handle/0");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        ["change [0.0, 70.0, 30.0]", "commit [0.0, 70.0, 30.0]"]
    );
    assert_eq!(rect(&rt, "split/panel/0")[2], 0.0);
    assert!(!has(&rt, "sidebar-button"));
    assert_eq!(
        node(&rt, "split/handle/0")["controls"],
        json!(["split/panel/0"])
    );
    assert_eq!(node(&rt, "split/handle/0")["range"][0], 0.0);
    focus(&mut rt, "before");
    assert_eq!(tab_order(&mut rt, 1), ["split/handle/0(ring)"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 50.0, 30.0]", "commit [20.0, 50.0, 30.0]"]
    );
    assert!(has(&rt, "sidebar-button"));
    assert_eq!(
        node(&rt, "split/handle/0")["controls"],
        json!(["split/panel/0"])
    );
}

#[test]
fn a_double_click_on_a_handle_collapses_and_restores_as_enter_does() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    let (x, y) = center(&rt, "split/handle/0");
    for _ in 0..2 {
        press(&mut rt, (x, y));
        lift(&mut rt, (x, y));
    }
    assert_eq!(
        take(&mut rt),
        ["change [0.0, 70.0, 30.0]", "commit [0.0, 70.0, 30.0]"]
    );
    let (x, y) = center(&rt, "split/handle/0");
    rt.frame(1.0);
    for _ in 0..2 {
        press(&mut rt, (x, y));
        lift(&mut rt, (x, y));
    }
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 50.0, 30.0]", "commit [20.0, 50.0, 30.0]"]
    );
}

#[test]
fn a_double_click_on_a_handle_with_no_collapsible_panel_puts_it_back_where_it_started() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "split/handle/1");
    plain(&mut rt, Key::Right);
    release(&mut rt, Key::Right);
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 51.0, 29.0]", "commit [20.0, 51.0, 29.0]"]
    );
    rt.frame(1.0);
    let (x, y) = center(&rt, "split/handle/1");
    for _ in 0..2 {
        press(&mut rt, (x, y));
        lift(&mut rt, (x, y));
    }
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 50.0, 30.0]", "commit [20.0, 50.0, 30.0]"]
    );
}

#[test]
fn the_app_collapses_expands_and_sets_the_layout() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    rt.update(|s, tx| splitter().collapse(s, PanelId::new(0), tx));
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        ["change [0.0, 70.0, 30.0]", "commit [0.0, 70.0, 30.0]"]
    );
    rt.update(|s, tx| splitter().expand(s, PanelId::new(0), tx));
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 50.0, 30.0]", "commit [20.0, 50.0, 30.0]"]
    );
    rt.update(|s, _| splitter().set_layout(s, [1.0, 2.0, 1.0]).unwrap());
    rt.frame(FRAME);
    assert!(take(&mut rt).is_empty());
    assert_eq!(rt.state.split.model().sizes(), [25.0, 50.0, 25.0]);
}

#[test]
fn assistive_technology_steps_and_sets_a_value_without_moving_focus() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    focus(&mut rt, "before");
    rt.accessibility_action("split/handle/1", Ak::Increment, None);
    rt.frame(FRAME);
    rt.accessibility_action(
        "split/handle/1",
        Ak::SetValue,
        Some(ActionData::NumericValue(45.0)),
    );
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        [
            "change [20.0, 51.0, 29.0]",
            "commit [20.0, 51.0, 29.0]",
            "change [20.0, 45.0, 35.0]",
            "commit [20.0, 45.0, 35.0]"
        ]
    );
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn disabled_handles_are_no_tab_stops_and_refuse_every_input() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    rt.update(|s, tx| splitter().set_disabled(s, true, tx));
    rt.frame(FRAME);
    let handle = node(&rt, "split/handle/0");
    assert!(states(&handle).contains(&"disabled"));
    focus(&mut rt, "before");
    assert_eq!(
        tab_order(&mut rt, 2),
        ["sidebar-button(ring)", "after(ring)"]
    );
    rt.accessibility_action("split/handle/0", Ak::Increment, None);
    rt.frame(FRAME);
    let (x, y) = center(&rt, "split/handle/0");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 30.0, y));
    lift(&mut rt, (x + 30.0, y));
    assert!(take(&mut rt).is_empty());
    assert_eq!(rt.state.split.model().sizes(), [20.0, 50.0, 30.0]);
}

#[test]
fn disabling_mid_drag_commits_the_dragged_sizes() {
    let mut rt = run(app(Orientation::Horizontal, LayoutDirection::LeftToRight));
    let (x, y) = center(&rt, "split/handle/1");
    press(&mut rt, (x, y));
    move_to(&mut rt, (x + 30.0, y));
    rt.update(|s, tx| splitter().set_disabled(s, true, tx));
    rt.frame(FRAME);
    move_to(&mut rt, (x + 60.0, y));
    lift(&mut rt, (x + 60.0, y));
    assert_eq!(
        take(&mut rt),
        ["change [20.0, 60.0, 20.0]", "commit [20.0, 60.0, 20.0]"]
    );
}
