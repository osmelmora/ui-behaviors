use crate::common;

use std::num::NonZeroU32;

use common::drive::{FRAME, SHIFT, focus, focused, key, node, plain, rect};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::{Value, json};
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode, Runtime, ScrollSpec,
    TouchPhase, Tx, col, el,
};
use rune_ui_behaviors::{Slider, SliderState, ThumbAlignment, ThumbSize, lens};
use ui_behaviors::slider::{Grid, Steps};
use ui_behaviors::{LayoutDirection, Orientation, Slider as Model};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;
const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};
const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};
const LOGO: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: true,
};

#[derive(Clone, Copy, PartialEq)]
enum Show {
    Volume,
    Price,
    Gain,
    Span,
    Fine,
}

struct App {
    show: Show,
    dir: LayoutDirection,
    scroll: bool,
    scale: Option<f32>,
    track_width: f32,
    inside: bool,
    hidden: bool,
    modal: bool,
    volume: SliderState,
    price: SliderState,
    gain: SliderState,
    span: SliderState,
    fine: SliderState,
    log: Vec<String>,
    reset_above: Option<f64>,
    disable_above: Option<f64>,
    reset_on_change: bool,
}

fn app(show: Show) -> App {
    let grid = |min, max, step| Grid::new(min, max, step).unwrap();
    App {
        show,
        dir: LTR,
        scroll: false,
        scale: None,
        track_width: 200.0,
        inside: false,
        hidden: false,
        modal: false,
        volume: SliderState::new(Model::new(grid(0.0, 100.0, 1.0), [35.0]).unwrap()),
        price: SliderState::new(
            Model::new(grid(0.0, 500.0, 5.0), [100.0, 300.0])
                .unwrap()
                .with_min_gap(Steps::new(2))
                .unwrap(),
        ),
        gain: SliderState::new(
            Model::new(grid(-12.0, 12.0, 0.5), [0.0])
                .unwrap()
                .with_orientation(Orientation::Vertical)
                .with_large_step(NonZeroU32::new(6).unwrap()),
        ),
        span: SliderState::new(Model::new(grid(0.0, 100.0, 1.0), [50.0, 50.0]).unwrap()),
        fine: SliderState::new(Model::new(grid(0.0, 1.0, 0.1), [0.2]).unwrap()),
        log: Vec::new(),
        reset_above: None,
        disable_above: None,
        reset_on_change: false,
    }
}

fn logged(slider: Slider<App>) -> Slider<App> {
    slider
        .on_change(|s, change, tx| {
            s.log.push(format!(
                "change {} {:?}",
                change.thumb().index(),
                change.values()
            ));
            if s.reset_on_change {
                s.reset_on_change = false;
                volume().set_values(s, [0.0]).unwrap();
            }
            if s.reset_above.is_some_and(|v| change.value() > v) {
                volume().set_values(s, [35.0]).unwrap();
            }
            if s.disable_above.is_some_and(|v| change.value() > v) {
                volume().set_disabled(s, true, tx);
            }
        })
        .on_commit(|s, change, _| {
            s.log.push(format!(
                "commit {} {:?}",
                change.thumb().index(),
                change.values()
            ));
        })
}

fn volume() -> Slider<App> {
    logged(Slider::new("volume", lens!(App => volume)))
        .value_text(|_, t| format!("{} percent", t.value))
}

fn price() -> Slider<App> {
    logged(Slider::new("price", lens!(App => price)))
        .thumb_size(ThumbSize::new(18.0, 20.0).unwrap())
        .thumb_label(|_, t| {
            if t.index == 0 {
                "Minimum price"
            } else {
                "Maximum price"
            }
            .into()
        })
        .value_text(|_, t| format!("${}", t.value))
}

fn gain() -> Slider<App> {
    logged(Slider::new("gain", lens!(App => gain))).value_text(|_, t| format!("{:+.1} dB", t.value))
}

fn span() -> Slider<App> {
    logged(Slider::new("span", lens!(App => span)))
        .thumb_label(|_, t| format!("Thumb {}", t.index + 1))
}

fn fine() -> Slider<App> {
    logged(Slider::new("fine", lens!(App => fine)))
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let horizontal = || el().size(s.track_width, 20.0).absolute(50.0, 50.0);
    let aligned = |slider: Slider<App>| match s.inside {
        true => slider.thumb_alignment(ThumbAlignment::Edge),
        false => slider,
    };
    let slider = match s.show {
        Show::Volume => aligned(volume()).view(s, cx, "Volume", s.dir, horizontal()),
        Show::Price => aligned(price()).view(s, cx, "Price", s.dir, horizontal()),
        Show::Span => aligned(span()).view(s, cx, "Span", s.dir, horizontal()),
        Show::Fine => aligned(fine()).view(s, cx, "Fine", s.dir, horizontal()),
        Show::Gain => aligned(gain()).view(
            s,
            cx,
            "Gain",
            s.dir,
            el().size(20.0, 200.0).absolute(50.0, 50.0),
        ),
    };
    let mut stage = el().size(300.0, 300.0);
    if !s.hidden {
        stage = stage.child(slider);
    }
    if s.modal {
        stage = stage.child(
            el().key("dialog")
                .size(100.0, 60.0)
                .absolute(150.0, 200.0)
                .modal(false, |s: &mut App| s.modal = false)
                .child(stop("ok")),
        );
    }
    if let Some(k) = s.scale {
        stage = stage.scale(k);
    }
    let body = col()
        .child(stop("before"))
        .child(stage)
        .child(stop("after"))
        .child(el().key("marker").size(10.0, 10.0))
        .child(el().size(10.0, 2000.0));
    if s.scroll {
        col().size(400.0, 400.0).child(
            col()
                .key("page")
                .size(400.0, 400.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
    } else {
        col().size(400.0, 400.0).child(body)
    }
}

fn run(s: App) -> Runtime<App> {
    let mut rt = Runtime::new(s, view, (400.0, 400.0), Env::default());
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, _| {
        s.log.push(format!("app {:?}", ev.key));
        false
    });
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn frame(rt: &mut Runtime<App>) {
    rt.frame(FRAME);
}

fn take(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn range(rt: &Runtime<App>, key: &str) -> Value {
    node(rt, key)["range"].clone()
}

fn at(rt: &Runtime<App>, key: &str, across: f32, down: f32) -> (f32, f32) {
    let r = rect(rt, key);
    (r[0] + across * r[2], r[1] + down * r[3])
}

fn center(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    at(rt, key, 0.5, 0.5)
}

fn down(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    frame(rt);
}

fn move_to(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    frame(rt);
}

fn up(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    frame(rt);
    frame(rt);
}

fn tab_order(rt: &mut Runtime<App>, mods: Mods, presses: usize) -> Vec<String> {
    (0..presses)
        .map(|_| {
            key(rt, Key::Tab, mods);
            focused(rt)
        })
        .collect()
}

fn release_key(rt: &mut Runtime<App>, k: Key, mods: Mods) {
    rt.key_up(KeyEvent { key: k, mods });
    frame(rt);
    frame(rt);
}

fn tap(rt: &mut Runtime<App>, k: Key) {
    plain(rt, k.clone());
    release_key(rt, k, Mods::default());
}

fn physical_key(
    rt: &mut Runtime<App>,
    code: PhysicalKeyCode,
    k: Key,
    mods: Mods,
    pressed: bool,
    repeat: bool,
) {
    rt.physical_key_input(
        PhysicalInput::Key {
            key: code,
            mods,
            pressed,
            repeat,
            text: None,
            consumed_mods: Mods::default(),
        },
        KeyEvent { key: k, mods },
        None,
    );
    frame(rt);
    frame(rt);
}

#[test]
fn thumbs_inside_the_track_meet_its_ends_and_a_press_lands_under_the_pointer() {
    let mut rt = run(App {
        inside: true,
        ..app(Show::Volume)
    });
    let track = rect(&rt, "volume");
    focus(&mut rt, "volume/thumb/0");
    tap(&mut rt, Key::Home);
    let thumb = rect(&rt, "volume/thumb/0");
    assert_eq!(
        thumb[0], track[0],
        "at 0 its start edge meets the track's start"
    );
    tap(&mut rt, Key::End);
    let thumb = rect(&rt, "volume/thumb/0");
    assert_eq!(
        thumb[0] + thumb[2],
        track[0] + track[2],
        "at 100 its end edge meets the track's end"
    );
    take(&mut rt);
    // 75 sits 8 + 0.75 × (200 - 16) = 146 points in, where a centred thumb's 75 is 150.
    let at = (track[0] + 146.0, track[1] + 10.0);
    down(&mut rt, at);
    up(&mut rt, at);
    assert_eq!(take(&mut rt), ["change 0 [75.0]", "commit 0 [75.0]"]);
    let landed = center(&rt, "volume/thumb/0");
    assert_eq!(landed.0, at.0, "under the pointer");
    down(&mut rt, landed);
    up(&mut rt, landed);
    assert!(
        take(&mut rt).is_empty(),
        "a press on the thumb moves nothing"
    );
}

#[test]
fn thumbs_inside_the_track_meet_its_ends_right_to_left_and_upright() {
    let mut rt = run(App {
        inside: true,
        dir: RTL,
        ..app(Show::Volume)
    });
    let track = rect(&rt, "volume");
    focus(&mut rt, "volume/thumb/0");
    tap(&mut rt, Key::End);
    assert_eq!(
        rect(&rt, "volume/thumb/0")[0],
        track[0],
        "right to left, 100 is at the left"
    );
    let mut rt = run(App {
        inside: true,
        ..app(Show::Gain)
    });
    let track = rect(&rt, "gain");
    focus(&mut rt, "gain/thumb/0");
    tap(&mut rt, Key::End);
    assert_eq!(rect(&rt, "gain/thumb/0")[1], track[1], "the top");
    tap(&mut rt, Key::Home);
    let thumb = rect(&rt, "gain/thumb/0");
    assert_eq!(thumb[1] + thumb[3], track[1] + track[3], "the bottom");
}

#[test]
fn quickstart_tab_reaches_the_thumb_and_an_arrow_changes_live_then_commits() {
    let mut rt = run(app(Show::Volume));
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "volume/thumb/0(ring)");
    plain(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["change 0 [36.0]"]);
    release_key(&mut rt, Key::Right, Mods::default());
    assert_eq!(take(&mut rt), ["commit 0 [36.0]"]);
    let thumb = node(&rt, "volume/thumb/0");
    assert_eq!(
        (
            &thumb["role"],
            &thumb["name"],
            &thumb["value"],
            &thumb["range"]
        ),
        (
            &json!("slider"),
            &json!("Volume"),
            &json!("36 percent"),
            &json!([36.0, 0.0, 100.0, 1.0])
        )
    );
    assert_eq!(node(&rt, "volume")["role"], "group");
    assert_eq!(node(&rt, "volume")["name"], "Volume");
}

#[test]
fn each_thumb_is_a_tab_stop_with_full_keyboard_access_on_or_off_and_the_track_is_none() {
    for fka in [true, false] {
        let mut rt = run(app(Show::Price));
        rt.set_full_keyboard_access(fka);
        focus(&mut rt, "before");
        assert_eq!(
            tab_order(&mut rt, Mods::default(), 3),
            ["price/thumb/0(ring)", "price/thumb/1(ring)", "after(ring)"],
            "full keyboard access {fka}"
        );
        assert_eq!(
            tab_order(&mut rt, SHIFT, 3),
            ["price/thumb/1(ring)", "price/thumb/0(ring)", "before(ring)"]
        );
    }
}

#[test]
fn a_thumb_reads_its_own_bounds_and_its_neighbours_follow_a_move() {
    let mut rt = run(app(Show::Price));
    assert_eq!(range(&rt, "price/thumb/0"), json!([100.0, 0.0, 290.0, 5.0]));
    assert_eq!(
        range(&rt, "price/thumb/1"),
        json!([300.0, 110.0, 500.0, 5.0])
    );
    assert_eq!(node(&rt, "price/thumb/0")["name"], "Minimum price");
    assert_eq!(node(&rt, "price/thumb/1")["name"], "Maximum price");
    assert_eq!(node(&rt, "price/thumb/1")["value"], "$300");
    focus(&mut rt, "price/thumb/0");
    tap(&mut rt, Key::Right);
    assert_eq!(
        range(&rt, "price/thumb/1"),
        json!([300.0, 115.0, 500.0, 5.0])
    );
    tap(&mut rt, Key::End);
    assert_eq!(range(&rt, "price/thumb/0"), json!([290.0, 0.0, 290.0, 5.0]));
    assert_eq!(
        take(&mut rt)[2..],
        ["change 0 [290.0, 300.0]", "commit 0 [290.0, 300.0]"],
        "End stops the gap short of the neighbour; the thumbs never cross"
    );
}

#[test]
fn the_thumbs_keys_take_a_custom_large_step_and_a_vertical_slider_ignores_right_to_left() {
    let mut s = app(Show::Gain);
    s.dir = RTL;
    let mut rt = run(s);
    focus(&mut rt, "gain/thumb/0");
    let value = |rt: &Runtime<App>| range(rt, "gain/thumb/0")[0].as_f64().unwrap();
    for (k, mods, expected) in [
        (Key::PageUp, Mods::default(), 3.0),
        (Key::Up, SHIFT, 6.0),
        (Key::Left, Mods::default(), 5.5),
        (Key::Right, Mods::default(), 6.0),
        (Key::Down, Mods::default(), 5.5),
        (Key::PageDown, Mods::default(), 2.5),
        (Key::Left, SHIFT, -0.5),
        (Key::Home, Mods::default(), -12.0),
        (Key::End, Mods::default(), 12.0),
    ] {
        key(&mut rt, k.clone(), mods);
        release_key(&mut rt, k.clone(), mods);
        assert_eq!(value(&rt), expected, "{k:?} {mods:?}");
    }
    assert_eq!(node(&rt, "gain/thumb/0")["value"], "+12.0 dB");
    take(&mut rt);
    key(&mut rt, Key::Right, CMD);
    assert_eq!(
        take(&mut rt),
        ["app Right"],
        "a key with the primary modifier is the app's"
    );
}

#[test]
fn keys_at_a_bound_are_still_the_thumbs_and_never_scroll_the_page() {
    let mut s = app(Show::Volume);
    s.scroll = true;
    let mut rt = run(s);
    focus(&mut rt, "volume/thumb/0");
    tap(&mut rt, Key::Home);
    take(&mut rt);
    let top = rect(&rt, "marker")[1];
    for k in [Key::Down, Key::PageDown, Key::Home, Key::Left] {
        tap(&mut rt, k);
    }
    for _ in 0..20 {
        frame(&mut rt);
    }
    assert_eq!(rect(&rt, "marker")[1], top);
    assert!(
        take(&mut rt).is_empty(),
        "no change, no commit, nothing for the app"
    );
}

#[test]
fn right_to_left_reverses_a_horizontal_sliders_arrows_and_its_pointer() {
    let mut s = app(Show::Price);
    s.dir = RTL;
    let mut rt = run(s);
    focus(&mut rt, "price/thumb/0");
    tap(&mut rt, Key::Left);
    assert_eq!(range(&rt, "price/thumb/0")[0], 105.0);
    take(&mut rt);
    let lo = center(&rt, "price/thumb/0");
    let hi = center(&rt, "price/thumb/1");
    assert!(
        lo.0 > hi.0,
        "the minimum thumb is on the right: {lo:?} {hi:?}"
    );
    let track = rect(&rt, "price");
    assert_eq!(
        lo.0,
        track[0] + track[2] * (1.0 - 105.0 / 500.0),
        "mirrored once"
    );
    let p = at(&rt, "price", 0.1, 0.5);
    down(&mut rt, p);
    up(&mut rt, p);
    assert_eq!(
        take(&mut rt),
        ["change 1 [105.0, 450.0]", "commit 1 [105.0, 450.0]"],
        "a press near the left end is near the maximum"
    );
}

#[test]
fn a_vertical_slider_grows_from_the_bottom() {
    let mut rt = run(app(Show::Gain));
    let track = rect(&rt, "gain");
    assert_eq!(center(&rt, "gain/thumb/0").1, track[1] + track[3] / 2.0);
    let p = at(&rt, "gain", 0.5, 0.25);
    down(&mut rt, p);
    up(&mut rt, p);
    assert_eq!(take(&mut rt), ["change 0 [6.0]", "commit 0 [6.0]"]);
    assert_eq!(center(&rt, "gain/thumb/0").1, track[1] + track[3] * 0.25);
}

#[test]
fn at_steps_and_any_set_value_move_the_thumb_and_commit_without_moving_focus() {
    let mut rt = run(app(Show::Price));
    focus(&mut rt, "before");
    let act = |rt: &mut Runtime<App>, key: &str, action, data| {
        assert!(rt.accessibility_action(key, action, data));
        frame(rt);
        frame(rt);
        take(rt)
    };
    assert_eq!(
        act(&mut rt, "price/thumb/0", Ak::Increment, None),
        ["change 0 [105.0, 300.0]", "commit 0 [105.0, 300.0]"]
    );
    assert_eq!(
        act(&mut rt, "price/thumb/1", Ak::Decrement, None),
        ["change 1 [105.0, 295.0]", "commit 1 [105.0, 295.0]"]
    );
    let set = |v| Some(ActionData::NumericValue(v));
    assert_eq!(
        act(&mut rt, "price/thumb/0", Ak::SetValue, set(167.0)),
        ["change 0 [165.0, 295.0]", "commit 0 [165.0, 295.0]"],
        "twelve steps at once, to the grid's nearest step"
    );
    assert_eq!(
        act(&mut rt, "price/thumb/0", Ak::SetValue, set(157.5)),
        ["change 0 [160.0, 295.0]", "commit 0 [160.0, 295.0]"],
        "halfway between two steps, the greater, as a pointer there"
    );
    assert_eq!(
        act(&mut rt, "price/thumb/0", Ak::SetValue, set(1000.0)),
        ["change 0 [285.0, 295.0]", "commit 0 [285.0, 295.0]"],
        "held at the neighbour less the gap"
    );
    assert_eq!(
        focused(&rt),
        "before(ring)",
        "assistive technology moves no focus"
    );
}

#[test]
fn a_disabled_slider_takes_no_at_step_key_or_press_and_leaves_tab() {
    let mut rt = run(app(Show::Volume));
    rt.update(|s, tx| volume().set_disabled(s, true, tx));
    frame(&mut rt);
    let actions = node(&rt, "volume/thumb/0")["actions"].clone();
    assert!(
        !actions
            .as_array()
            .is_some_and(|a| a.contains(&json!("increment"))),
        "{actions}"
    );
    rt.accessibility_action("volume/thumb/0", Ak::Increment, None);
    frame(&mut rt);
    let p = at(&rt, "volume", 0.9, 0.5);
    down(&mut rt, p);
    up(&mut rt, p);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    assert_eq!(range(&rt, "volume/thumb/0")[0], 35.0);
    assert!(take(&mut rt).is_empty());
}

#[test]
fn a_track_press_moves_the_nearest_thumb_there_and_focuses_it_without_the_ring() {
    let mut rt = run(app(Show::Price));
    focus(&mut rt, "price/thumb/0");
    let p = at(&rt, "price", 0.9, 0.5);
    down(&mut rt, p);
    assert_eq!(focused(&rt), "price/thumb/1");
    assert_eq!(take(&mut rt), ["change 1 [100.0, 450.0]"]);
    up(&mut rt, p);
    assert_eq!(take(&mut rt), ["commit 1 [100.0, 450.0]"]);
    assert_eq!(focused(&rt), "price/thumb/1");
}

#[test]
fn a_thumb_drag_keeps_its_grab_follows_off_the_window_and_commits_where_released() {
    let mut rt = run(app(Show::Volume));
    let track = rect(&rt, "volume");
    let (x, y) = center(&rt, "volume/thumb/0");
    down(&mut rt, (x + 4.0, y));
    assert_eq!(focused(&rt), "volume/thumb/0");
    assert!(take(&mut rt).is_empty(), "a thumb press doesn't jump");
    move_to(&mut rt, (x + 4.0 + 0.2 * track[2], y + 50.0));
    assert_eq!(
        take(&mut rt),
        ["change 0 [55.0]"],
        "the grab offset is kept"
    );
    move_to(&mut rt, (x + 4.0 + 0.2 * track[2], y + 50.0));
    move_to(&mut rt, (900.0, y));
    move_to(&mut rt, (-500.0, y));
    assert_eq!(take(&mut rt), ["change 0 [100.0]", "change 0 [0.0]"]);
    up(&mut rt, (x + 4.0 + 0.1 * track[2], y));
    assert_eq!(
        take(&mut rt),
        ["change 0 [45.0]", "commit 0 [45.0]"],
        "Up carries the final point"
    );
}

#[test]
fn escape_and_window_blur_put_the_values_from_before_a_track_press_back_with_no_commit() {
    for blur in [false, true] {
        let mut rt = run(app(Show::Volume));
        let p = at(&rt, "volume", 0.9, 0.5);
        down(&mut rt, p);
        let q = at(&rt, "volume", 0.95, 0.5);
        move_to(&mut rt, q);
        assert_eq!(take(&mut rt), ["change 0 [90.0]", "change 0 [95.0]"]);
        if blur {
            rt.window_focus(false);
            frame(&mut rt);
        } else {
            plain(&mut rt, Key::Escape);
        }
        up(&mut rt, p);
        assert_eq!(take(&mut rt), ["change 0 [35.0]"], "blur {blur}");
        assert_eq!(range(&rt, "volume/thumb/0")[0], 35.0);
    }
}

#[test]
fn a_release_where_the_drag_began_changes_live_but_commits_nothing() {
    let mut rt = run(app(Show::Volume));
    let p = center(&rt, "volume/thumb/0");
    down(&mut rt, p);
    let q = at(&rt, "volume", 0.8, 0.5);
    move_to(&mut rt, q);
    up(&mut rt, p);
    assert_eq!(take(&mut rt), ["change 0 [80.0]", "change 0 [35.0]"]);
}

#[test]
fn a_touch_drags_at_once_commits_once_and_a_cancelled_touch_restores() {
    let mut rt = run(app(Show::Volume));
    let (x, y) = center(&rt, "volume/thumb/0");
    let w = rect(&rt, "volume")[2];
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    frame(&mut rt);
    rt.touch(1, TouchPhase::Moved, x + 0.02 * w, y, 0.02);
    frame(&mut rt);
    rt.touch(1, TouchPhase::Moved, x + 0.1 * w, y, 0.04);
    frame(&mut rt);
    rt.touch(1, TouchPhase::Ended, x + 0.1 * w, y, 0.06);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        ["change 0 [37.0]", "change 0 [45.0]", "commit 0 [45.0]"],
        "a 2 point move counts, the lift's repeated move changes nothing"
    );

    let (x, y) = center(&rt, "volume/thumb/0");
    rt.touch(2, TouchPhase::Started, x, y, 1.0);
    frame(&mut rt);
    rt.touch(2, TouchPhase::Moved, x + 0.1 * w, y, 1.02);
    frame(&mut rt);
    rt.touch(2, TouchPhase::Cancelled, x + 0.1 * w, y, 1.04);
    frame(&mut rt);
    assert_eq!(take(&mut rt), ["change 0 [55.0]", "change 0 [45.0]"]);
}

#[test]
fn a_press_on_stacked_thumbs_waits_and_the_first_moves_direction_picks_one() {
    for (to, picked, values) in [(-0.2, 0, "[30.0, 50.0]"), (0.2, 1, "[50.0, 70.0]")] {
        let mut rt = run(app(Show::Span));
        let p = center(&rt, "span/thumb/1");
        down(&mut rt, p);
        assert_eq!(focused(&rt), "span/thumb/0", "the stack's lowest first");
        assert!(take(&mut rt).is_empty());
        let q = at(&rt, "span", 0.5 + to, 0.5);
        move_to(&mut rt, q);
        assert_eq!(focused(&rt), format!("span/thumb/{picked}"));
        let q = at(&rt, "span", 0.5 + to, 0.5);
        up(&mut rt, q);
        assert_eq!(
            take(&mut rt),
            [
                format!("change {picked} {values}"),
                format!("commit {picked} {values}")
            ]
        );
    }
    let mut rt = run(app(Show::Span));
    rt.update(|s, _| span().set_values(s, [100.0, 100.0]).unwrap());
    for _ in 0..120 {
        frame(&mut rt);
    }
    let p = center(&rt, "span/thumb/1");
    down(&mut rt, p);
    let q = at(&rt, "span", 0.6, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "span", 0.6, 0.5);
    up(&mut rt, q);
    assert_eq!(
        take(&mut rt)[1],
        "commit 0 [60.0, 100.0]",
        "a stack at the end still parts downward"
    );
}

#[test]
fn a_reset_or_disable_from_a_live_callback_ends_the_drag_with_no_commit() {
    let mut s = app(Show::Volume);
    s.reset_above = Some(60.0);
    let mut rt = run(s);
    let p = at(&rt, "volume", 0.5, 0.5);
    down(&mut rt, p);
    let q = at(&rt, "volume", 0.7, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "volume", 0.9, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "volume", 0.95, 0.5);
    up(&mut rt, q);
    assert_eq!(take(&mut rt), ["change 0 [50.0]", "change 0 [70.0]"]);
    assert_eq!(range(&rt, "volume/thumb/0")[0], 35.0, "the reset stands");

    let mut s = app(Show::Volume);
    s.disable_above = Some(60.0);
    let mut rt = run(s);
    down(&mut rt, p);
    let q = at(&rt, "volume", 0.7, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "volume", 0.9, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "volume", 0.95, 0.5);
    up(&mut rt, q);
    assert_eq!(
        take(&mut rt),
        ["change 0 [50.0]", "change 0 [70.0]", "change 0 [35.0]"],
        "disabling restores the values from before the press, once"
    );
}

#[test]
fn a_callback_that_resets_the_slider_leaves_the_commit_its_own_snapshot() {
    let mut s = app(Show::Volume);
    s.reset_on_change = true;
    let mut rt = run(s);
    assert!(rt.accessibility_action("volume/thumb/0", Ak::Increment, None));
    frame(&mut rt);
    frame(&mut rt);
    assert_eq!(take(&mut rt), ["change 0 [36.0]", "commit 0 [36.0]"]);
    assert_eq!(range(&rt, "volume/thumb/0")[0], 0.0);

    // On a keyboard step, resetting during `on_change` ends the pending key gesture so the
    // later key-up commits nothing, matching a drag reset.
    let mut s = app(Show::Volume);
    s.reset_on_change = true;
    let mut rt = run(s);
    focus(&mut rt, "volume/thumb/0");
    tap(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["change 0 [36.0]"]);
    assert_eq!(range(&rt, "volume/thumb/0")[0], 0.0);
}

#[test]
fn a_held_key_commits_once_on_release_and_blur_commits_without_double_committing() {
    let mut rt = run(app(Show::Volume));
    focus(&mut rt, "volume/thumb/0");

    physical_key(
        &mut rt,
        PhysicalKeyCode::ArrowRight,
        Key::Right,
        Mods::default(),
        true,
        false,
    );
    physical_key(
        &mut rt,
        PhysicalKeyCode::ArrowRight,
        Key::Right,
        Mods::default(),
        true,
        true,
    );
    physical_key(
        &mut rt,
        PhysicalKeyCode::ArrowRight,
        Key::Right,
        Mods::default(),
        true,
        true,
    );
    assert_eq!(
        take(&mut rt),
        ["change 0 [36.0]", "change 0 [37.0]", "change 0 [38.0]"],
        "repeats fire on_change live without committing"
    );
    physical_key(
        &mut rt,
        PhysicalKeyCode::ArrowRight,
        Key::Right,
        Mods::default(),
        false,
        false,
    );
    assert_eq!(take(&mut rt), ["commit 0 [38.0]"]);

    // Returning to the starting value before key-up commits nothing.
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Left);
    release_key(&mut rt, Key::Left, Mods::default());
    assert_eq!(take(&mut rt), ["change 0 [39.0]", "change 0 [38.0]"]);

    // Tabbing away before key-up commits once on blur, and the late release does not repeat it.
    plain(&mut rt, Key::Right);
    assert_eq!(take(&mut rt), ["change 0 [39.0]"]);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    assert_eq!(take(&mut rt), ["commit 0 [39.0]"]);
    release_key(&mut rt, Key::Right, Mods::default());
    assert!(take(&mut rt).is_empty());
}

#[test]
fn secondary_modifier_and_newly_forwarded_keys_reach_the_app_untouched() {
    let mut rt = run(app(Show::Volume));
    focus(&mut rt, "volume/thumb/0");
    for (k, mods, expected) in [
        (Key::Right, CTRL, "app Right"),
        (Key::Up, LOGO, "app Up"),
        (Key::Backspace, Mods::default(), "app Backspace"),
        (Key::Delete, Mods::default(), "app Delete"),
        (Key::Function(1), Mods::default(), "app Function(1)"),
        (Key::Function(12), Mods::default(), "app Function(12)"),
    ] {
        key(&mut rt, k.clone(), mods);
        release_key(&mut rt, k, mods);
        assert_eq!(take(&mut rt), [expected]);
    }
    assert_eq!(range(&rt, "volume/thumb/0")[0], 35.0);
}

#[test]
fn the_default_value_text_has_the_grids_decimals() {
    let mut rt = run(app(Show::Fine));
    assert_eq!(node(&rt, "fine/thumb/0")["value"], "0.2");
    focus(&mut rt, "fine/thumb/0");
    tap(&mut rt, Key::Right);
    assert_eq!(node(&rt, "fine/thumb/0")["value"], "0.3");
    assert_eq!(
        node(&rt, "fine/thumb/0")["name"],
        "Fine",
        "one thumb takes the slider's name"
    );
}

#[test]
fn a_press_under_a_scaled_parent_maps_by_the_drawn_track() {
    let mut s = app(Show::Volume);
    s.scale = Some(1.5);
    let mut rt = run(s);
    for _ in 0..30 {
        frame(&mut rt);
    }
    let p = at(&rt, "volume", 0.25, 0.5);
    down(&mut rt, p);
    let q = at(&rt, "volume", 0.75, 0.5);
    move_to(&mut rt, q);
    let q = at(&rt, "volume", 0.75, 0.5);
    up(&mut rt, q);
    assert_eq!(
        take(&mut rt),
        ["change 0 [25.0]", "change 0 [75.0]", "commit 0 [75.0]"]
    );
}

#[test]
fn thumbs_inside_a_scaled_track_take_a_press_where_the_value_is_drawn() {
    let mut s = app(Show::Volume);
    s.scale = Some(1.5);
    s.inside = true;
    let mut rt = run(s);
    for _ in 0..30 {
        frame(&mut rt);
    }
    let [x, y, w, h] = rect(&rt, "volume");
    let [_, _, thumb, _] = rect(&rt, "volume/thumb/0");
    assert!(
        (w - 300.0).abs() < 0.5 && (thumb - 24.0).abs() < 0.5,
        "{w} {thumb}"
    );
    let target = (x + thumb / 2.0 + 0.1 * (w - thumb), y + h / 2.0);
    down(&mut rt, target);
    up(&mut rt, target);
    assert_eq!(take(&mut rt), ["change 0 [10.0]", "commit 0 [10.0]"]);
    let (centre, _) = center(&rt, "volume/thumb/0");
    assert!(
        (centre - target.0).abs() < 0.5,
        "{centre} drawn, pressed at {}",
        target.0
    );
}

#[test]
fn thumbs_inside_a_track_no_longer_than_a_thumb_take_keys_but_no_press_or_drag() {
    for scale in [None, Some(1.5)] {
        let mut s = app(Show::Volume);
        s.scale = scale;
        s.inside = true;
        s.track_width = 12.0;
        let mut rt = run(s);
        for _ in 0..30 {
            frame(&mut rt);
        }
        let from = center(&rt, "volume");
        down(&mut rt, from);
        move_to(&mut rt, (from.0 + 8.0, from.1));
        up(&mut rt, (from.0 + 8.0, from.1));
        assert!(take(&mut rt).is_empty(), "{scale:?}");
        focus(&mut rt, "volume/thumb/0");
        tap(&mut rt, Key::Right);
        assert_eq!(take(&mut rt), ["change 0 [36.0]", "commit 0 [36.0]"]);
    }
}

#[test]
fn thumbs_follow_the_track_when_it_resizes() {
    let mut rt = run(app(Show::Volume));
    rt.update(|s, _| s.track_width = 300.0);
    for _ in 0..120 {
        frame(&mut rt);
    }
    let track = rect(&rt, "volume");
    assert_eq!(track[2], 300.0);
    assert_eq!(center(&rt, "volume/thumb/0").0, track[0] + 0.35 * 300.0);
    let p = at(&rt, "volume", 0.6, 0.5);
    down(&mut rt, p);
    up(&mut rt, p);
    assert_eq!(take(&mut rt)[1], "commit 0 [60.0]");
}

#[test]
#[should_panic(expected = "needs a thumb_label")]
fn a_range_without_thumb_labels_is_refused() {
    struct Bare {
        range: SliderState,
    }
    let grid = Grid::new(0.0, 10.0, 1.0).unwrap();
    let state = Bare {
        range: SliderState::new(Model::new(grid, [2.0, 8.0]).unwrap()),
    };
    let view = |s: &Bare, cx: &mut Cx<Bare>| {
        Slider::new("bare", lens!(Bare => range)).view(s, cx, "Range", LTR, el().size(100.0, 20.0))
    };
    let mut rt = Runtime::new(state, view, (200.0, 100.0), Env::default());
    rt.frame(0.0);
}

#[test]
fn a_thumb_size_is_finite_and_positive() {
    assert!(ThumbSize::new(18.0, 24.0).is_ok());
    for (w, h) in [
        (0.0, 10.0),
        (10.0, -1.0),
        (f32::NAN, 10.0),
        (10.0, f32::INFINITY),
    ] {
        assert!(ThumbSize::new(w, h).is_err(), "{w} × {h}");
    }
}

fn drag_volume_then(rt: &mut Runtime<App>, lose_the_release: impl FnOnce(&mut Runtime<App>)) {
    down(rt, at(rt, "volume", 0.5, 0.5));
    move_to(rt, at(rt, "volume", 0.7, 0.5));
    assert_eq!(take(rt), ["change 0 [50.0]", "change 0 [70.0]"]);
    lose_the_release(rt);
    for _ in 0..5 {
        frame(rt);
    }
    assert_eq!(
        take(rt),
        ["change 0 [35.0]"],
        "Rune's cancelled release puts the values back, as Escape does"
    );
    assert!(!rt.state.volume.model().dragging());
}

fn open_a_modal_and_release(rt: &mut Runtime<App>) {
    rt.update(|s, _| s.modal = true);
    frame(rt);
    let (x, y) = at(rt, "volume", 0.7, 0.5);
    rt.pointer_up(x, y);
    frame(rt);
    rt.update(|s, _| s.modal = false);
}

fn hide_the_slider_and_release(rt: &mut Runtime<App>) {
    let (x, y) = at(rt, "volume", 0.7, 0.5);
    rt.update(|s, _| s.hidden = true);
    frame(rt);
    rt.pointer_up(x, y);
    frame(rt);
    rt.update(|s, _| s.hidden = false);
}

fn key_at_step_and_thumb_drag(rt: &mut Runtime<App>) -> [Vec<String>; 3] {
    focus(rt, "volume/thumb/0");
    tap(rt, Key::Right);
    let key = take(rt);
    rt.accessibility_action("volume/thumb/0", Ak::Increment, None);
    frame(rt);
    let assistive = take(rt);
    let (x, y) = center(rt, "volume/thumb/0");
    let w = rect(rt, "volume")[2];
    down(rt, (x, y));
    move_to(rt, (x - 0.2 * w, y));
    up(rt, (x - 0.2 * w, y));
    [key, assistive, take(rt)]
}

#[test]
fn a_drag_a_modal_ends_is_cancelled_and_then_keys_at_and_drags_work() {
    let mut rt = run(app(Show::Volume));
    drag_volume_then(&mut rt, open_a_modal_and_release);
    assert_eq!(
        key_at_step_and_thumb_drag(&mut rt),
        [
            vec!["change 0 [36.0]", "commit 0 [36.0]"],
            vec!["change 0 [37.0]", "commit 0 [37.0]"],
            vec!["change 0 [17.0]", "commit 0 [17.0]"],
        ],
        "Right steps from the values before the press, then AT and a thumb drag work"
    );
}

#[test]
fn a_drag_on_a_slider_that_leaves_the_view_is_cancelled_and_then_keys_at_and_drags_work() {
    let mut rt = run(app(Show::Volume));
    drag_volume_then(&mut rt, hide_the_slider_and_release);
    assert_eq!(
        key_at_step_and_thumb_drag(&mut rt),
        [
            vec!["change 0 [36.0]", "commit 0 [36.0]"],
            vec!["change 0 [37.0]", "commit 0 [37.0]"],
            vec!["change 0 [17.0]", "commit 0 [17.0]"],
        ]
    );
}

#[test]
fn after_a_drag_that_left_the_view_a_track_press_drags_from_the_values_before_it() {
    let mut rt = run(app(Show::Volume));
    drag_volume_then(&mut rt, hide_the_slider_and_release);
    let p = at(&rt, "volume", 0.2, 0.5);
    down(&mut rt, p);
    up(&mut rt, p);
    assert_eq!(take(&mut rt), ["change 0 [20.0]", "commit 0 [20.0]"]);
    assert!(!rt.state.volume.model().dragging());
}

#[test]
fn after_a_drag_that_left_the_view_a_thumb_press_drags_it_from_where_it_was_put_back() {
    let mut rt = run(app(Show::Volume));
    drag_volume_then(&mut rt, hide_the_slider_and_release);
    let (x, y) = center(&rt, "volume/thumb/0");
    let w = rect(&rt, "volume")[2];
    down(&mut rt, (x, y));
    move_to(&mut rt, (x - 0.2 * w, y));
    up(&mut rt, (x - 0.2 * w, y));
    assert_eq!(
        take(&mut rt),
        ["change 0 [15.0]", "commit 0 [15.0]"],
        "the thumb, back at 35, follows the pointer to 15"
    );
}

fn stacked_span(v: f64) -> Runtime<App> {
    let mut s = app(Show::Span);
    s.span = SliderState::new(Model::new(Grid::new(0.0, 100.0, 1.0).unwrap(), [v, v]).unwrap());
    run(s)
}

#[test]
fn a_drag_down_off_a_stack_moves_the_lower_thumb_after_a_move_to_the_press_point() {
    let mut wrong = Vec::new();
    for v in (1..=20).map(f64::from) {
        for grab in 1..=7 {
            let mut rt = stacked_span(v);
            let (x, y) = center(&rt, "span/thumb/1");
            let p = (x + grab as f32, y);
            down(&mut rt, p);
            move_to(&mut rt, p);
            let left = at(&rt, "span", -0.5, 0.5);
            move_to(&mut rt, left);
            up(&mut rt, left);
            let log = take(&mut rt);
            if log.first() != Some(&format!("change 0 [0.0, {v:?}]")) {
                wrong.push(format!("stack at {v}, grabbed {grab} pt right: {log:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_move_to_the_press_point_on_a_stack_at_1_keeps_the_lower_thumb_focused_and_waiting() {
    for zero_move in [false, true] {
        let mut rt = stacked_span(1.0);
        let (x, y) = center(&rt, "span/thumb/1");
        let p = (x + 5.0, y);
        down(&mut rt, p);
        if zero_move {
            move_to(&mut rt, p);
        }
        assert_eq!(focused(&rt), "span/thumb/0", "zero move {zero_move}");
        let left = at(&rt, "span", -0.5, 0.5);
        move_to(&mut rt, left);
        up(&mut rt, left);
        assert_eq!(
            take(&mut rt),
            ["change 0 [0.0, 1.0]", "commit 0 [0.0, 1.0]"],
            "zero move {zero_move}"
        );
    }
}
