use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::{Drawer, DrawerState, Layer, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::drawer::{self, Side, SnapPoint, SnapReason};
use ui_behaviors::overlay::PopupId;
use ui_behaviors::popup::{CloseReason, Input};

const FRAME: f64 = 1.0 / 60.0;
const SETTLE_WITHIN_FRAMES: usize = 120;
const STILL_FRAMES: usize = 10;
const WINDOW: Window<App> = window!(App => overlays);
const HEIGHT: f32 = 800.0;
const FRACTIONS: [SnapPoint; 3] = [
    SnapPoint::Fraction(0.25),
    SnapPoint::Fraction(0.5),
    SnapPoint::Fraction(1.0),
];

struct App {
    overlays: Overlays,
    sheet: DrawerState,
    more: DrawerState,
    modal: bool,
    rtl: bool,
    locked: bool,
    page_presses: usize,
    log: Vec<String>,
    allows_after_a_swipe: bool,
    hooks_on_the_surface: bool,
}

fn sheet(modal: bool) -> Drawer<App> {
    Drawer::new("sheet", WINDOW, lens!(App => sheet))
        .modal(modal)
        .transition(Transition::none())
        .surface(|s: &App| {
            let surface = col().h(HEIGHT);
            if !s.hooks_on_the_surface {
                return surface;
            }
            surface
                .on_focus_within_change(|s: &mut App, within, _: &mut Tx| {
                    s.log.push(format!("app focus within {within}"));
                })
                .on_key_preview(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                    let escape = ev.key == Key::Escape;
                    if escape {
                        s.log.push("app took Escape".into());
                    }
                    escape
                })
        })
        .dismissible(|s: &App| !s.locked)
        .on_dismiss_refused(|s: &mut App, reason: CloseReason, _: &mut Tx| {
            s.log.push(format!("refused {reason:?}"));
        })
        .on_snap_change(
            |s: &mut App, point: SnapPoint, reason: SnapReason, _: &mut Tx| {
                s.log.push(format!("{point:?} {reason:?}"));
                if s.allows_after_a_swipe && reason == SnapReason::Swipe {
                    s.locked = false;
                }
            },
        )
}

fn more() -> Drawer<App> {
    Drawer::new("more", WINDOW, lens!(App => more))
        .transition(Transition::none())
        .surface(|_| col().h(200.0))
}

fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(100.0, 30.0)
}

fn content(s: &App, cx: &mut Cx<App>, inner: &mut Layer<App>) -> El {
    let handle = sheet(s.modal).handle(s, inner, "Resize", el().size(60.0, 10.0));
    let nested = more().view(s, cx, "More options", inner, |_, _, inner| {
        col()
            .child(inner.title(text("More options")))
            .child(button("deeper"))
    });
    col()
        .child(handle)
        .child(inner.title(text("Move goal")))
        .child(inner.description(text("Set your daily activity goal.")))
        .child(button("submit"))
        .child(nested)
        .child(button("close").on_press(|s: &mut App, tx: &mut Tx| {
            let modal = s.modal;
            sheet(modal).dispatch(s, Input::Close(CloseReason::Programmatic), tx);
        }))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let trigger = sheet(s.modal).view(s, cx, "Move goal", &mut layer, content);
    let page = col()
        .gap(10.0)
        .child(button("page").on_press(|s: &mut App| s.page_presses += 1))
        .child(trigger)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime_with(side: Side, points: Vec<SnapPoint>, modal: bool, rtl: bool) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        sheet: DrawerState::new(drawer::Drawer::new(side, points)),
        more: DrawerState::new(drawer::Drawer::new(Side::Bottom, vec![])),
        modal,
        rtl,
        locked: false,
        page_presses: 0,
        log: Vec::new(),
        allows_after_a_swipe: false,
        hooks_on_the_surface: false,
    };
    let mut rt = Runtime::new(app, view, (400.0, f64::from(HEIGHT) as f32), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn runtime(points: Vec<SnapPoint>) -> Runtime<App> {
    runtime_with(Side::Bottom, points, true, false)
}

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(FRAME);
    }
}

fn key(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    frames(rt, 3);
}

fn rect(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .map(|e| e.rect)
}

fn focused(rt: &Runtime<App>) -> Option<(String, bool)> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .map(|e| (e.key.unwrap_or_default(), e.focus_visible))
}

fn open(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus("sheet", true));
    frames(rt, 1);
    key(rt, Key::Enter);
    assert!(is_open(rt, "sheet"), "the trigger opens it");
}

fn is_open(rt: &Runtime<App>, id: &'static str) -> bool {
    rt.state.overlays.is_open(PopupId(id))
}

fn rest(rt: &mut Runtime<App>) {
    let (mut drawn, mut still) = (rect(rt, "sheet-popup"), 0);
    for _ in 0..SETTLE_WITHIN_FRAMES {
        rt.frame(FRAME);
        let now = rect(rt, "sheet-popup");
        still = if now == drawn { still + 1 } else { 0 };
        if still == STILL_FRAMES {
            return;
        }
        drawn = now;
    }
    panic!("the drawer kept moving: {drawn:?}");
}

fn top(rt: &mut Runtime<App>) -> f32 {
    rest(rt);
    rect(rt, "sheet-popup").expect("the drawer shows")[1]
}

fn placed(rt: &mut Runtime<App>) -> [f32; 4] {
    rest(rt);
    rect(rt, "sheet-popup").expect("the drawer shows")
}

fn drag(rt: &mut Runtime<App>, by: (f32, f32), steps: usize, interval: f64) {
    let (x, y) = hold(rt, by, steps, interval);
    rt.pointer_up(x, y);
    rt.frame(interval);
    frames(rt, 3);
}

fn hold(rt: &mut Runtime<App>, (dx, dy): (f32, f32), steps: usize, interval: f64) -> (f32, f32) {
    let [x, y, w, h] = rect(rt, "sheet/title").expect("the title shows");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(interval);
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        rt.pointer_move(x + dx * t, y + dy * t);
        rt.frame(interval);
    }
    (x + dx, y + dy)
}

#[test]
fn it_opens_against_the_bottom_at_its_first_snap_point() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    frames(&mut rt, 2);
    assert_eq!(top(&mut rt), HEIGHT * 0.75);
}

#[test]
fn a_drag_down_past_the_smallest_snap_point_dismisses_it_and_focus_returns() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    open(&mut rt);
    drag(&mut rt, (0.0, 320.0), 20, 0.03);
    assert!(!is_open(&rt, "sheet"));
    assert_eq!(focused(&rt), Some(("sheet".into(), false)));
    assert_eq!(rt.state.log, Vec::<String>::new());
}

#[test]
fn a_short_drag_snaps_back_and_reports_nothing() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    open(&mut rt);
    drag(&mut rt, (0.0, 40.0), 10, 0.03);
    assert!(is_open(&rt, "sheet"));
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    assert_eq!(rt.state.log, Vec::<String>::new());
}

#[test]
fn a_slow_drag_up_settles_on_the_nearest_snap_point_and_reports_the_swipe() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    drag(&mut rt, (0.0, -HEIGHT * 0.22), 20, 0.03);
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    assert_eq!(rt.state.log, ["Fraction(0.5) Swipe"]);
}

#[test]
fn a_drag_across_the_axis_moves_nothing() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    let (x, y) = hold(&mut rt, (120.0, 10.0), 10, 0.03);
    assert_eq!(top(&mut rt), HEIGHT * 0.75, "while the pointer is down");
    rt.pointer_up(x, y);
    frames(&mut rt, 3);
    assert_eq!(top(&mut rt), HEIGHT * 0.75);
    assert_eq!(rt.state.log, Vec::<String>::new());
}

#[test]
fn a_swipe_the_app_refuses_springs_back_and_is_reported() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    rt.state.locked = true;
    open(&mut rt);
    drag(&mut rt, (0.0, 300.0), 20, 0.03);
    assert!(is_open(&rt, "sheet"));
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    assert_eq!(rt.state.log, ["refused Swipe"]);
}

#[test]
fn a_drag_on_a_button_in_it_is_the_buttons() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    open(&mut rt);
    let [x, y, w, h] = rect(&rt, "submit").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.03);
    rt.pointer_move(x, y + 200.0);
    rt.frame(0.03);
    rt.pointer_up(x, y + 200.0);
    frames(&mut rt, 3);
    assert!(is_open(&rt, "sheet"));
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
}

#[test]
fn the_handle_cycles_steps_by_key_and_reports_each_move() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    rt.update(|_, tx| tx.focus("sheet/handle", true));
    frames(&mut rt, 1);
    key(&mut rt, Key::Up);
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    key(&mut rt, Key::End);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Home);
    key(&mut rt, Key::Down);
    assert_eq!(top(&mut rt), HEIGHT * 0.75);
    key(&mut rt, Key::Text(" ".into()));
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.log,
        [
            "Fraction(0.5) HandleKey",
            "Fraction(1.0) HandleKey",
            "Fraction(0.25) HandleKey",
            "Fraction(0.5) HandlePress",
            "Fraction(1.0) HandlePress",
            "Fraction(0.25) HandlePress",
        ]
    );
    assert_eq!(focused(&rt), Some(("sheet/handle".into(), true)));
}

#[test]
fn a_drag_on_the_handle_moves_the_drawer_and_presses_nothing() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    let [x, y, w, h] = rect(&rt, "sheet/handle").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.03);
    for step in 1..=20 {
        rt.pointer_move(x, y - 8.8 * step as f32);
        rt.frame(0.03);
    }
    rt.pointer_up(x, y - 176.0);
    frames(&mut rt, 3);
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    assert_eq!(rt.state.log, ["Fraction(0.5) Swipe"]);
}

#[test]
fn a_snap_point_the_app_sets_while_closed_is_where_it_opens() {
    let mut rt = runtime(FRACTIONS.into());
    rt.update(|s, tx| {
        assert!(sheet(true).set_snap_point(s, SnapPoint::Fraction(1.0), tx));
    });
    open(&mut rt);
    frames(&mut rt, 2);
    assert_eq!(top(&mut rt), 0.0);
    assert_eq!(rt.state.log, ["Fraction(1.0) Programmatic"]);
    key(&mut rt, Key::Escape);
    open(&mut rt);
    frames(&mut rt, 2);
    assert_eq!(
        top(&mut rt),
        HEIGHT * 0.75,
        "the next open starts at the first again"
    );
}

#[test]
fn escape_closes_a_modal_drawer_and_focus_returns_with_its_ring() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    open(&mut rt);
    key(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "sheet"));
    assert_eq!(focused(&rt), Some(("sheet".into(), true)));
}

#[test]
fn a_non_modal_drawer_leaves_the_page_usable_and_closes_on_escape_from_inside_only() {
    let mut rt = runtime_with(Side::Bottom, vec![SnapPoint::Fraction(0.5)], false, false);
    open(&mut rt);
    assert_eq!(focused(&rt), Some(("sheet-popup".into(), true)));
    let [x, y, w, h] = rect(&rt, "page").unwrap();
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    frames(&mut rt, 3);
    assert_eq!(rt.state.page_presses, 1, "the press reached the page");
    assert!(is_open(&rt, "sheet"), "and left the drawer open");
    rt.update(|_, tx| tx.focus("page", true));
    frames(&mut rt, 1);
    key(&mut rt, Key::Escape);
    assert!(
        is_open(&rt, "sheet"),
        "an Escape on the page leaves it open"
    );
    rt.update(|_, tx| tx.focus("submit", true));
    frames(&mut rt, 1);
    key(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "sheet"));
    assert_eq!(focused(&rt), Some(("sheet".into(), true)));
}

#[test]
fn a_right_drawer_stays_on_the_right_right_to_left_and_a_drag_toward_it_dismisses() {
    let mut rt = runtime_with(Side::Right, vec![], true, true);
    open(&mut rt);
    let [x, _, w, _] = placed(&mut rt);
    assert_eq!(x + w, 400.0);
    drag(&mut rt, (240.0, 0.0), 20, 0.03);
    assert!(!is_open(&rt, "sheet"));
}

#[test]
fn a_start_drawer_comes_from_the_right_right_to_left() {
    let mut rt = runtime_with(Side::Start, vec![], true, true);
    open(&mut rt);
    let [x, _, w, _] = placed(&mut rt);
    assert_eq!(x + w, 400.0);
    let mut rt = runtime_with(Side::Start, vec![], true, false);
    open(&mut rt);
    assert_eq!(placed(&mut rt)[0], 0.0);
}

#[test]
fn escape_closes_only_the_nested_drawer_on_top() {
    let mut rt = runtime(vec![SnapPoint::Fraction(1.0)]);
    open(&mut rt);
    rt.update(|_, tx| tx.focus("more", true));
    frames(&mut rt, 1);
    key(&mut rt, Key::Enter);
    assert!(is_open(&rt, "more"));
    key(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "more"));
    assert!(is_open(&rt, "sheet"));
    assert_eq!(focused(&rt), Some(("more".into(), true)));
    key(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "sheet"));
}

#[test]
fn the_close_button_closes_it_whatever_the_app_allows() {
    let mut rt = runtime(vec![SnapPoint::Fraction(0.5)]);
    rt.state.locked = true;
    open(&mut rt);
    key(&mut rt, Key::Escape);
    assert!(is_open(&rt, "sheet"), "a refused Escape");
    rt.update(|_, tx| tx.focus("close", true));
    frames(&mut rt, 1);
    key(&mut rt, Key::Text(" ".into()));
    assert!(!is_open(&rt, "sheet"));
    assert_eq!(rt.state.log, ["refused Escape"]);
}

#[test]
fn a_short_flick_toward_the_edge_dismisses_it_though_its_projection_falls_short() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    drag(&mut rt, (0.0, 12.0), 2, 0.01);
    assert!(!is_open(&rt, "sheet"));
}

#[test]
fn a_flick_is_measured_by_its_moves_however_late_the_pointer_lets_go() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    let [x, y, w, h] = rect(&rt, "sheet/title").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.pointer_move(x, y + 20.0);
    rt.frame(0.01);
    rt.pointer_up(x, y + 20.0);
    rt.frame(0.029);
    assert!(!is_open(&rt, "sheet"));
}

#[test]
fn a_refused_swipe_stays_refused_when_the_app_allows_dismissal_as_it_hears_the_snap() {
    let mut rt = runtime(FRACTIONS.into());
    rt.state.locked = true;
    rt.state.allows_after_a_swipe = true;
    rt.update(|s, tx| {
        assert!(sheet(true).set_snap_point(s, SnapPoint::Fraction(0.5), tx));
    });
    open(&mut rt);
    drag(&mut rt, (0.0, 360.0), 20, 0.05);
    assert!(is_open(&rt, "sheet"));
    assert_eq!(top(&mut rt), HEIGHT * 0.75);
    assert_eq!(
        rt.state.log,
        [
            "Fraction(0.5) Programmatic",
            "Fraction(0.25) Swipe",
            "refused Swipe"
        ]
    );
}

#[test]
fn tab_to_a_control_its_snap_point_leaves_unshown_moves_it_to_show_the_control() {
    let points = vec![
        SnapPoint::Points(25.0),
        SnapPoint::Fraction(0.5),
        SnapPoint::Content,
    ];
    let mut rt = runtime(points);
    open(&mut rt);
    key(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), Some(("submit".into(), true)));
    assert_eq!(top(&mut rt), HEIGHT * 0.5);
    let [_, y, _, h] = rect(&rt, "submit").unwrap();
    assert!(y + h <= HEIGHT, "{y} + {h}");
    assert_eq!(rt.state.log, ["Fraction(0.5) Focus"]);
}

#[test]
fn a_snap_point_set_under_a_press_that_has_not_dragged_holds_through_its_drag() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    let [x, y, w, h] = rect(&rt, "sheet/title").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.03);
    rt.update(|s, tx| {
        assert!(sheet(true).set_snap_point(s, SnapPoint::Fraction(1.0), tx));
    });
    assert_eq!(top(&mut rt), 0.0);
    rt.pointer_move(x, y - 12.0);
    rt.frame(0.03);
    rt.frame(0.1);
    rt.pointer_up(x, y - 12.0);
    rt.frame(0.034);
    assert_eq!(top(&mut rt), 0.0);
    assert_eq!(rt.state.log, ["Fraction(1.0) Programmatic"]);
}

#[test]
fn the_same_snap_point_set_twice_while_closed_is_reported_once() {
    let mut rt = runtime(FRACTIONS.into());
    rt.update(|s, tx| {
        assert!(sheet(true).set_snap_point(s, SnapPoint::Fraction(0.5), tx));
        assert!(!sheet(true).set_snap_point(s, SnapPoint::Fraction(0.5), tx));
    });
    assert_eq!(rt.state.log, ["Fraction(0.5) Programmatic"]);
}

#[test]
fn the_apps_own_focus_and_key_hooks_on_the_surface_run_and_its_escape_stays_its_own() {
    let mut rt = runtime(FRACTIONS.into());
    rt.state.hooks_on_the_surface = true;
    open(&mut rt);
    key(&mut rt, Key::Escape);
    assert!(is_open(&rt, "sheet"));
    assert_eq!(rt.state.log, ["app focus within true", "app took Escape"]);
}

#[test]
fn a_key_that_moves_no_focus_leaves_the_snap_point_the_app_set() {
    let mut rt = runtime(vec![SnapPoint::Points(25.0), SnapPoint::Content]);
    rt.update(|s, tx| {
        sheet(true).set_snap_point(s, SnapPoint::Content, tx);
    });
    open(&mut rt);
    key(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), Some(("submit".into(), true)));
    rt.update(|s, tx| {
        sheet(true).set_snap_point(s, SnapPoint::Points(25.0), tx);
    });
    assert_eq!(top(&mut rt), HEIGHT - 25.0);
    key(&mut rt, Key::Text("x".into()));
    assert_eq!(top(&mut rt), HEIGHT - 25.0);
    assert_eq!(
        rt.state.log,
        ["Content Programmatic", "Points(25.0) Programmatic"]
    );
}

#[test]
fn focus_assistive_technology_or_the_app_moves_in_it_moves_it_to_show_the_control() {
    for by_the_app in [false, true] {
        let mut rt = runtime(vec![SnapPoint::Points(25.0), SnapPoint::Content]);
        open(&mut rt);
        if by_the_app {
            rt.update(|_, tx| tx.focus("submit", true));
        } else {
            let focus = rune::rune_a11y::Action::Focus;
            assert!(rt.accessibility_action("submit", focus, None));
        }
        frames(&mut rt, 3);
        assert_eq!(focused(&rt).map(|(key, _)| key), Some("submit".into()));
        rest(&mut rt);
        let [_, y, _, h] = rect(&rt, "submit").unwrap();
        assert!(y + h <= HEIGHT, "by the app {by_the_app}: {y} + {h}");
        assert_eq!(rt.state.log, ["Content Focus"], "by the app {by_the_app}");
    }
}

#[test]
fn the_snap_point_it_opens_on_set_while_closed_reports_nothing() {
    let mut rt = runtime(FRACTIONS.into());
    rt.update(|s, tx| {
        assert!(!sheet(true).set_snap_point(s, FRACTIONS[0], tx));
    });
    assert_eq!(rt.state.log, Vec::<String>::new());
}

#[test]
fn focus_a_press_brings_to_a_control_it_shows_in_part_moves_nothing_held_or_released() {
    let mut rt = runtime(vec![SnapPoint::Points(50.0), SnapPoint::Content]);
    open(&mut rt);
    assert_eq!(top(&mut rt), HEIGHT - 50.0);
    let [x, y, w, _] = rect(&rt, "submit").unwrap();
    assert!(y < HEIGHT && y + 30.0 > HEIGHT, "submit shows in part: {y}");
    let (x, y) = (x + w / 2.0, (y + HEIGHT) / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    frames(&mut rt, 5);
    assert_eq!(focused(&rt), Some(("submit".into(), false)));
    assert_eq!(rect(&rt, "sheet-popup").unwrap()[1], HEIGHT - 50.0, "held");
    rt.pointer_up(x, y);
    assert_eq!(top(&mut rt), HEIGHT - 50.0, "released");
    assert_eq!(rt.state.log, Vec::<String>::new());
}

#[test]
fn a_key_on_a_pressed_handle_shows_its_ring() {
    let mut rt = runtime(FRACTIONS.into());
    open(&mut rt);
    rest(&mut rt);
    let [x, y, w, h] = rect(&rt, "sheet/handle").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rest(&mut rt);
    assert_eq!(focused(&rt), Some(("sheet/handle".into(), false)));
    key(&mut rt, Key::Home);
    assert_eq!(top(&mut rt), HEIGHT * 0.75);
    assert_eq!(focused(&rt), Some(("sheet/handle".into(), true)));
}
