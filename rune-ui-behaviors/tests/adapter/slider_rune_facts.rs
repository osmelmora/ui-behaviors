use crate::common;

use common::drive::{FRAME, SHIFT, focused, node, plain};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::{
    Cx, Direction, Drag, El, Env, Key, KeyEvent, Mods, Phase, Runtime, ScrollSpec, TouchPhase, Tx,
    col, el,
};

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

const TRACK_X: f32 = 50.0;
const TRACK_Y: f32 = 40.0;
const TRACK_W: f32 = 200.0;
const TRACK_H: f32 = 20.0;
const THUMB: f32 = 20.0;
const LO_LOCAL_X: f32 = 90.0;
const HI_LOCAL_X: f32 = 150.0;

const SLIDER_KEYS: [Key; 8] = [
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
];

#[derive(Clone, Copy, Default, PartialEq)]
enum OnKey {
    #[default]
    None,
    Pass,
    Take,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Disabled {
    #[default]
    No,
    BeforeOnStep,
    AfterOnStep,
}

#[derive(Default)]
struct Rig {
    log: Vec<String>,
    thumbs: usize,
    stacked: bool,
    value: f64,
    max: f64,
    step: f64,
    on_step: bool,
    step_moves_value: bool,
    on_key: OnKey,
    disabled: Disabled,
    thumb_drag: bool,
    track_drag: bool,
    focus_on_down: bool,
    at_once: bool,
    rtl: bool,
    ltr_plane: bool,
    scroll: bool,
    scale: Option<f32>,
    hidden: bool,
    modal: bool,
    thumb_moves_with_drag: bool,
    moved: f32,
    drawn: Vec<[f32; 4]>,
    laid: Vec<[f32; 4]>,
}

fn rig() -> Rig {
    Rig {
        thumbs: 1,
        value: 50.0,
        max: 100.0,
        step: 5.0,
        on_step: true,
        ..Rig::default()
    }
}

fn phase(d: &Drag) -> &'static str {
    match d.phase {
        Phase::Down => "Down",
        Phase::Move => "Move",
        Phase::Up if d.cancelled() => "Up cancelled",
        Phase::Up => "Up",
    }
}

fn thumb(s: &Rig, i: usize) -> El {
    let key = if i == 0 { "lo" } else { "hi" };
    let x = if i == 0 || s.stacked {
        LO_LOCAL_X
    } else {
        HI_LOCAL_X
    };
    let mut t = el()
        .key(key)
        .size(THUMB, THUMB)
        .absolute(x + s.moved, 0.0)
        .label(key)
        .range_value(s.value, 0.0, s.max)
        .range_step(s.step)
        .a11y_value(format!("{} percent", s.value));
    if s.disabled == Disabled::BeforeOnStep {
        t = t.disabled(true);
    }
    match s.on_key {
        OnKey::None => {}
        OnKey::Pass | OnKey::Take => {
            let take = s.on_key == OnKey::Take;
            t = t.on_key(move |s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
                let m = ev.mods;
                s.log.push(format!(
                    "{key} key {:?} shift={} alt={}",
                    ev.key, m.shift, m.alt
                ));
                take
            });
        }
    }
    if s.on_step {
        t = t.on_step(move |s: &mut Rig, d, tx: &mut Tx| {
            s.log.push(format!("{key} step {d} keys={}", tx.by_keys()));
            if s.step_moves_value {
                s.value += f64::from(d) * s.step;
            }
        });
    }
    if s.thumb_drag {
        let moves = s.thumb_moves_with_drag;
        t = t.on_drag(move |s: &mut Rig, d: &mut Drag, _: &mut Tx| {
            let w = d.window_point();
            s.log.push(format!(
                "{key} {} x={} dx={} at=({},{})",
                phase(d),
                d.x,
                d.dx,
                w[0],
                w[1]
            ));
            if moves && d.phase == Phase::Move {
                s.moved = d.dx;
            }
        });
    }
    if s.at_once {
        t = t.touch_drags_at_once();
    }
    if s.disabled == Disabled::AfterOnStep {
        t = t.disabled(true);
    }
    t
}

fn view(s: &Rig, cx: &mut Cx<Rig>) -> El {
    let size = cx.layout_size("track");
    VIEW_SIZES.with(|sizes| sizes.borrow_mut().push(size));
    let thumbs: Vec<El> = (0..s.thumbs).map(|i| thumb(s, i)).collect();
    let mut track = el()
        .key("track")
        .size(TRACK_W, TRACK_H)
        .absolute(TRACK_X, TRACK_Y)
        .on_layout(|s: &mut Rig, r| s.laid.push(r))
        .on_drawn_layout(|s: &mut Rig, r| s.drawn.push(r));
    if s.track_drag {
        let focus_on_down = s.focus_on_down;
        track = track.on_drag(move |s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
            let w = d.window_point();
            s.log.push(format!(
                "track {} x={} w={} dx={} at=({},{})",
                phase(d),
                d.x,
                d.w,
                d.dx,
                w[0],
                w[1]
            ));
            if focus_on_down && d.phase == Phase::Down {
                tx.focus("lo", false);
            }
        });
        if s.at_once {
            track = track.touch_drags_at_once();
        }
    }
    if s.rtl {
        track = track.dir(Direction::Rtl);
    }
    track = if s.ltr_plane {
        track.child(
            el().key("plane")
                .absolute(0.0, 0.0)
                .size(TRACK_W, TRACK_H)
                .dir(Direction::Ltr)
                .children(thumbs),
        )
    } else {
        track.children(thumbs)
    };
    let before = el()
        .key("before")
        .size(40.0, 20.0)
        .label("before")
        .focusable(true)
        .on_key(|_: &mut Rig, _: &KeyEvent, _: &mut Tx| false);
    let mut stage = el().size(300.0, 200.0).absolute(0.0, 0.0);
    if !s.hidden {
        stage = stage.child(track);
    }
    if s.modal {
        stage = stage.child(
            el().key("dialog")
                .size(100.0, 60.0)
                .absolute(150.0, 120.0)
                .modal(false, |s: &mut Rig| s.modal = false)
                .child(
                    el().key("ok")
                        .size(40.0, 20.0)
                        .label("OK")
                        .focusable(true)
                        .on_key(|_: &mut Rig, _: &KeyEvent, _: &mut Tx| false),
                ),
        );
    }
    if let Some(k) = s.scale {
        stage = stage.scale(k);
    }
    let body = col()
        .size(300.0, 2000.0)
        .child(before)
        .child(stage)
        .child(el().key("marker").size(10.0, 10.0));
    if s.scroll {
        col().size(300.0, 200.0).child(
            col()
                .key("sv")
                .size(300.0, 200.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
    } else {
        col().size(300.0, 200.0).child(body)
    }
}

thread_local! {
    static VIEW_SIZES: std::cell::RefCell<Vec<Option<[f32; 2]>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn run(s: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(s, view, (300.0, 200.0), Env::default());
    rt.on_key = Some(|s: &mut Rig, ev: &KeyEvent, _| {
        s.log.push(format!("app {:?}", ev.key));
        false
    });
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.state.log.clear();
    rt
}

fn take(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn frame(rt: &mut Runtime<Rig>) {
    rt.frame(FRAME);
}

fn tab_through(rt: &mut Runtime<Rig>, presses: usize) -> Vec<String> {
    (0..presses)
        .map(|_| {
            plain(rt, Key::Tab);
            focused(rt)
        })
        .collect()
}

fn focus_lo(rt: &mut Runtime<Rig>) {
    rt.update(|_, tx| tx.focus("lo", true));
    frame(rt);
    frame(rt);
    take(rt);
}

fn press(rt: &mut Runtime<Rig>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    frame(rt);
}

#[test]
fn an_on_step_thumb_reads_as_a_slider_with_its_range_step_and_value_text() {
    let rt = run(Rig {
        value: 30.0,
        ..rig()
    });
    let lo = node(&rt, "lo");
    assert_eq!(lo["role"], "slider", "on_step makes the thumb a slider");
    assert_eq!(
        lo["range"],
        rune::rune_json::json!([30.0, 0.0, 100.0, 5.0]),
        "value, min, max and step"
    );
    assert_eq!(lo["value"], "30 percent", "a11y_value is the value text");
    let actions: Vec<&str> = lo["actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a.as_str())
        .collect();
    for action in ["focus", "increment", "decrement", "set-value"] {
        assert!(actions.contains(&action), "{action} in {actions:?}");
    }
    assert!(
        lo.get("orientation").is_none(),
        "Rune has no orientation to say (#1159): {lo}"
    );
}

#[test]
fn at_increment_and_decrement_reach_on_step_as_one_step_not_by_keys_and_move_no_focus() {
    let mut rt = run(rig());
    assert!(rt.accessibility_action("lo", Ak::Increment, None));
    frame(&mut rt);
    assert!(rt.accessibility_action("lo", Ak::Decrement, None));
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        ["lo step 1 keys=false", "lo step -1 keys=false"]
    );
    assert_eq!(focused(&rt), "", "an AT step moves no focus");
}

#[test]
fn at_set_value_is_one_on_step_of_the_rounded_steps_from_the_reported_value_within_its_range() {
    let mut rt = run(Rig {
        value: 20.0,
        max: 60.0,
        ..rig()
    });
    let set = |rt: &mut Runtime<Rig>, target: f64| {
        let queued =
            rt.accessibility_action("lo", Ak::SetValue, Some(ActionData::NumericValue(target)));
        frame(rt);
        (queued, take(rt))
    };
    assert_eq!(
        set(&mut rt, 87.0),
        (true, vec!["lo step 8 keys=false".to_owned()]),
        "clamped to the reported max 60 first: (60 - 20) / 5"
    );
    assert_eq!(
        set(&mut rt, 52.0),
        (true, vec!["lo step 6 keys=false".to_owned()]),
        "(52 - 20) / 5 = 6.4 rounds to 6, any size in one call"
    );
    assert_eq!(
        set(&mut rt, 22.0),
        (false, vec![]),
        "within half a step: refused"
    );
}

#[test]
fn at_set_value_rounds_half_a_step_away_from_zero_and_drops_a_target_float_noise_rounds_to_none() {
    let set = |value: f64, max: f64, step: f64, target: f64| {
        let mut rt = run(Rig {
            value,
            max,
            step,
            ..rig()
        });
        let queued =
            rt.accessibility_action("lo", Ak::SetValue, Some(ActionData::NumericValue(target)));
        frame(&mut rt);
        (queued, take(&mut rt))
    };
    assert_eq!(
        set(80.0, 100.0, 10.0, 75.0),
        (true, vec!["lo step -1 keys=false".to_owned()]),
        "(75 - 80) / 10 = -0.5 rounds away from zero, a step below where a pointer snaps"
    );
    assert_eq!(
        set(0.3, 1.0, 0.1, 0.35),
        (false, vec![]),
        "(0.35 - 0.3) / 0.1 is just under 0.5 in f64: no step, and on_step never runs"
    );
}

/// Since anomalyco/rune#1306, set values before a frame don't stack: they make one step, to
/// the last one's target.
#[test]
fn at_set_values_before_a_frame_make_one_step_to_the_last_target() {
    let mut rt = run(Rig {
        value: 20.0,
        step: 1.0,
        step_moves_value: true,
        ..rig()
    });
    for target in [50.0, 60.0] {
        let data = Some(ActionData::NumericValue(target));
        assert!(rt.accessibility_action("lo", Ak::SetValue, data));
    }
    frame(&mut rt);
    assert_eq!(take(&mut rt), ["lo step 40 keys=false"]);
    assert_eq!(rt.state.value, 60.0);
}

/// Rune refuses an assistive step on a disabled thumb, so `on_step` never runs.
#[test]
fn at_increment_on_a_disabled_thumb_is_refused() {
    let mut rt = run(Rig {
        disabled: Disabled::AfterOnStep,
        ..rig()
    });
    assert!(!rt.accessibility_action("lo", Ak::Increment, None));
    frame(&mut rt);
    assert_eq!(take(&mut rt), Vec::<String>::new());
}

#[test]
fn a_thumbs_on_key_hears_every_slider_key_first_and_one_it_takes_never_reaches_on_step() {
    let mut rt = run(Rig {
        on_key: OnKey::Pass,
        ..rig()
    });
    focus_lo(&mut rt);
    press(&mut rt, Key::Right, Mods::default());
    press(&mut rt, Key::Home, Mods::default());
    assert_eq!(
        take(&mut rt),
        [
            "lo key Right shift=false alt=false",
            "lo step 1 keys=true",
            "lo key Home shift=false alt=false",
            "app Home",
        ],
        "on_key runs before on_step; Home without on_step_limit goes on to the app"
    );

    let mut rt = run(Rig {
        on_key: OnKey::Take,
        ..rig()
    });
    focus_lo(&mut rt);
    for key in SLIDER_KEYS {
        press(&mut rt, key, Mods::default());
    }
    press(&mut rt, Key::Right, SHIFT);
    press(&mut rt, Key::PageUp, SHIFT);
    press(&mut rt, Key::Right, ALT);
    let log = take(&mut rt);
    assert_eq!(log.len(), 11, "{log:?}");
    assert!(
        log.iter().all(|e| e.starts_with("lo key")),
        "a taking on_key hides every key, Shift and Alt ones too, from on_step and the app: {log:?}"
    );
    assert!(log[8].contains("shift=true") && log[10].contains("alt=true"));
}

#[test]
fn on_step_alone_steps_pages_by_a_fixed_ten_and_leaves_shift_arrows_and_home_to_the_app() {
    let mut rt = run(rig());
    focus_lo(&mut rt);
    for key in SLIDER_KEYS {
        press(&mut rt, key, Mods::default());
    }
    press(&mut rt, Key::Right, SHIFT);
    press(&mut rt, Key::PageUp, SHIFT);
    assert_eq!(
        take(&mut rt),
        [
            "lo step -1 keys=true",
            "lo step 1 keys=true",
            "lo step 1 keys=true",
            "lo step -1 keys=true",
            "lo step 10 keys=true",
            "lo step -10 keys=true",
            "app Home",
            "app End",
            "app Right",
            "app PageUp",
        ]
    );
}

#[test]
fn on_step_swaps_left_and_right_right_to_left_and_knows_no_axis() {
    let mut rt = run(Rig { rtl: true, ..rig() });
    focus_lo(&mut rt);
    for key in [Key::Left, Key::Right, Key::Up, Key::Down] {
        press(&mut rt, key, Mods::default());
    }
    assert_eq!(
        take(&mut rt),
        [
            "lo step 1 keys=true",
            "lo step -1 keys=true",
            "lo step 1 keys=true",
            "lo step -1 keys=true",
        ],
        "a vertical thumb under a right-to-left window would get these too"
    );
}

#[test]
fn keys_a_thumb_passes_scroll_the_page_around_it_and_keys_it_takes_do_not() {
    for (on_key, key, scrolls) in [
        (OnKey::Pass, Key::Down, false),
        (OnKey::Pass, Key::End, true),
        (OnKey::Take, Key::End, false),
    ] {
        let mut rt = run(Rig {
            on_key,
            scroll: true,
            ..rig()
        });
        focus_lo(&mut rt);
        assert_eq!(focused(&rt), "lo(ring)");
        let before = common::drive::rect(&rt, "marker")[1];
        press(&mut rt, key.clone(), Mods::default());
        for _ in 0..30 {
            frame(&mut rt);
        }
        let after = common::drive::rect(&rt, "marker")[1];
        assert_eq!(
            after != before,
            scrolls,
            "{key:?}: on_step takes Down, End goes on; marker {before} -> {after}"
        );
    }
}

#[test]
fn without_full_keyboard_access_tab_skips_an_on_step_thumb_but_visits_each_with_on_key() {
    let mut rt = run(Rig { thumbs: 2, ..rig() });
    rt.set_full_keyboard_access(false);
    assert_eq!(tab_through(&mut rt, 3), ["before(ring)"; 3]);

    for fka in [false, true] {
        let mut rt = run(Rig {
            thumbs: 2,
            on_key: OnKey::Pass,
            ..rig()
        });
        rt.set_full_keyboard_access(fka);
        assert_eq!(
            tab_through(&mut rt, 4),
            ["before(ring)", "lo(ring)", "hi(ring)", "before(ring)"],
            "full keyboard access {fka}"
        );
    }
}

#[test]
fn disabled_takes_a_thumb_out_of_tab_before_or_after_on_step() {
    // Order-independent since anomalyco/rune#2132.
    let visits = vec!["before(ring)", "before(ring)", "before(ring)"];
    for disabled in [Disabled::AfterOnStep, Disabled::BeforeOnStep] {
        let mut rt = run(Rig {
            thumbs: 2,
            on_key: OnKey::Pass,
            disabled,
            ..rig()
        });
        rt.set_full_keyboard_access(true);
        assert_eq!(tab_through(&mut rt, 3), visits);
    }
}

#[test]
fn a_drag_reports_window_points_off_the_track_and_outside_the_window_and_ends_where_released() {
    let mut rt = run(Rig {
        thumb_drag: true,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    frame(&mut rt);
    rt.pointer_move(260.0, 90.0);
    frame(&mut rt);
    rt.pointer_move(400.0, 50.0);
    frame(&mut rt);
    rt.pointer_leave();
    frame(&mut rt);
    rt.pointer_move(-30.0, 50.0);
    frame(&mut rt);
    rt.pointer_up(-30.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        [
            "lo Down x=10 dx=0 at=(150,50)",
            "lo Move x=120 dx=110 at=(260,90)",
            "lo Move x=260 dx=250 at=(400,50)",
            "lo Move x=-170 dx=-180 at=(-30,50)",
            "lo Up x=-170 dx=-180 at=(-30,50)",
        ]
    );
    assert_eq!(
        focused(&rt),
        "lo",
        "a press focuses the thumb without the ring"
    );
}

#[test]
fn escape_and_window_blur_end_a_drag_with_one_cancelled_up_and_nothing_after() {
    for blur in [false, true] {
        let mut rt = run(Rig {
            thumb_drag: true,
            on_key: OnKey::Pass,
            ..rig()
        });
        rt.pointer_down(150.0, 50.0);
        rt.pointer_move(170.0, 50.0);
        frame(&mut rt);
        take(&mut rt);
        if blur {
            rt.window_focus(false);
            frame(&mut rt);
        } else {
            press(&mut rt, Key::Escape, Mods::default());
        }
        rt.pointer_move(190.0, 50.0);
        rt.pointer_up(190.0, 50.0);
        frame(&mut rt);
        assert_eq!(
            take(&mut rt),
            ["lo Up cancelled x=30 dx=20 at=(170,50)"],
            "blur {blur}: the Escape reaches no handler, later moves nothing"
        );
    }
}

#[test]
fn a_press_on_a_thumb_never_reaches_the_track() {
    for thumb_drag in [false, true] {
        let mut rt = run(Rig {
            track_drag: true,
            thumb_drag,
            ..rig()
        });
        rt.pointer_down(150.0, 50.0);
        rt.pointer_up(150.0, 50.0);
        frame(&mut rt);
        let log = take(&mut rt);
        assert!(
            log.iter().all(|e| !e.starts_with("track")),
            "thumb drags {thumb_drag}: {log:?}"
        );
    }
}

#[test]
fn focusing_a_thumb_in_the_tracks_down_keeps_it_without_the_ring_and_without_it_a_press_blurs() {
    let mut rt = run(Rig {
        track_drag: true,
        focus_on_down: true,
        ..rig()
    });
    focus_lo(&mut rt);
    rt.pointer_down(70.0, 50.0);
    frame(&mut rt);
    assert_eq!(focused(&rt), "lo", "focused in the Down's own frame");
    rt.pointer_up(70.0, 50.0);
    frame(&mut rt);
    assert_eq!(focused(&rt), "lo");

    let mut rt = run(Rig {
        track_drag: true,
        ..rig()
    });
    focus_lo(&mut rt);
    rt.pointer_down(70.0, 50.0);
    rt.pointer_up(70.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        focused(&rt),
        "",
        "the track takes no focus and blurs the thumb"
    );
}

#[test]
fn a_moving_thumbs_local_x_stays_put_while_window_travel_follows_the_pointer() {
    let mut rt = run(Rig {
        thumb_drag: true,
        thumb_moves_with_drag: true,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    frame(&mut rt);
    for x in [170.0, 190.0] {
        rt.pointer_move(x, 50.0);
        frame(&mut rt);
    }
    assert_eq!(
        take(&mut rt),
        [
            "lo Down x=10 dx=0 at=(150,50)",
            "lo Move x=30 dx=20 at=(170,50)",
            "lo Move x=30 dx=40 at=(190,50)",
        ],
        "local x is read against where the thumb was drawn, which the drag moved"
    );
}

#[test]
fn right_to_left_mirrors_absolute_placement_but_not_drag_points_and_a_ltr_plane_undoes_it() {
    let thumb_x = |rtl, ltr_plane| {
        let rt = run(Rig {
            rtl,
            ltr_plane,
            moved: -60.0,
            ..rig()
        });
        common::drive::rect(&rt, "lo")[0]
    };
    assert_eq!(thumb_x(false, false), 80.0, "local x 30 on a track at 50");
    assert_eq!(thumb_x(true, false), 200.0, "mirrored: local 200 - 30 - 20");
    assert_eq!(
        thumb_x(true, true),
        80.0,
        "a left-to-right plane keeps it physical"
    );

    let mut rt = run(Rig {
        rtl: true,
        ltr_plane: true,
        track_drag: true,
        ..rig()
    });
    rt.pointer_down(200.0, 50.0);
    rt.pointer_up(200.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt)[0],
        "track Down x=150 w=200 dx=0 at=(200,50)",
        "physical local x right to left, through a plane with no handler"
    );
}

#[test]
fn a_view_reads_the_tracks_size_in_its_first_run_and_its_rect_reports_arrive_a_frame_later() {
    VIEW_SIZES.with(|sizes| sizes.borrow_mut().clear());
    let mut rt = Runtime::new(rig(), view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    let last = VIEW_SIZES.with(|sizes| sizes.borrow().last().copied());
    assert_eq!(
        last,
        Some(Some([200.0, 20.0])),
        "layout_size settles within the first frame"
    );
    assert!(rt.state.laid.is_empty() && rt.state.drawn.is_empty());
    rt.frame(FRAME);
    assert_eq!(rt.state.laid, [[50.0, 40.0, 200.0, 20.0]]);
    assert_eq!(rt.state.drawn, [[50.0, 40.0, 200.0, 20.0]]);
    for _ in 0..5 {
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.drawn.len(), 1, "no report on idle frames");
}

#[test]
fn under_a_scaled_parent_the_drawn_rect_and_window_points_share_a_space_and_layout_does_not() {
    let mut rt = run(Rig {
        scale: Some(1.5),
        track_drag: true,
        ..rig()
    });
    for _ in 0..30 {
        frame(&mut rt);
    }
    assert_eq!(
        rt.state.laid.last(),
        Some(&[50.0, 40.0, 200.0, 20.0]),
        "layout is unscaled"
    );
    assert_eq!(
        rt.state.drawn.last(),
        Some(&[0.0, 10.0, 300.0, 30.0]),
        "drawn 1.5 times about the stage's centre (150, 100)"
    );
    rt.pointer_down(75.0, 25.0);
    frame(&mut rt);
    rt.pointer_move(105.0, 25.0);
    frame(&mut rt);
    rt.pointer_up(105.0, 25.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt)[..2],
        [
            "track Down x=50 w=200 dx=0 at=(75,25)",
            "track Move x=70 w=200 dx=30 at=(105,25)",
        ],
        "local points are unscaled, travel and the pointer are window points"
    );
    let [drawn_x, _, drawn_width, _] = rt.state.drawn.last().copied().unwrap();
    let layout_width = rt.state.laid.last().unwrap()[2];
    assert_eq!(
        (75.0 - drawn_x) / drawn_width,
        50.0 / layout_width,
        "a window point's fraction of the drawn rect is its local x's fraction of the layout"
    );
    assert_eq!(
        30.0 / drawn_width,
        20.0 / layout_width,
        "window travel over the drawn width is local travel over the layout width"
    );
    assert_ne!(
        30.0 / layout_width,
        20.0 / layout_width,
        "window travel over the layout width overshoots"
    );
}

#[test]
fn stacked_thumbs_send_a_press_to_the_later_child_and_tab_in_tree_order() {
    let mut rt = run(Rig {
        thumbs: 2,
        stacked: true,
        thumb_drag: true,
        on_key: OnKey::Pass,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    rt.pointer_up(150.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        [
            "hi Down x=10 dx=0 at=(150,50)",
            "hi Up x=10 dx=0 at=(150,50)"
        ]
    );
    assert_eq!(
        tab_through(&mut rt, 3),
        ["before(ring)", "lo(ring)", "hi(ring)"],
        "from the pressed hi, the last stop, Tab wraps and goes in tree order"
    );
}

#[test]
fn a_held_drag_hears_every_move_even_to_the_same_point_and_up_adds_none() {
    let mut rt = run(Rig {
        thumb_drag: true,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    rt.pointer_move(152.0, 50.0);
    rt.pointer_move(152.0, 50.0);
    frame(&mut rt);
    rt.pointer_up(152.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        [
            "lo Down x=10 dx=0 at=(150,50)",
            "lo Move x=12 dx=2 at=(152,50)",
            "lo Move x=12 dx=2 at=(152,50)",
            "lo Up x=12 dx=2 at=(152,50)",
        ]
    );
}

#[test]
fn touch_waits_out_a_slop_unless_it_drags_at_once_focuses_only_on_a_tap_and_a_lift_adds_no_move() {
    let touch = |at_once: bool, to: f32| {
        let mut rt = run(Rig {
            thumb_drag: true,
            at_once,
            ..rig()
        });
        rt.touch(1, TouchPhase::Started, 150.0, 50.0, 0.0);
        frame(&mut rt);
        if to != 150.0 {
            rt.touch(1, TouchPhase::Moved, 152.0, 50.0, 0.02);
            frame(&mut rt);
            rt.touch(1, TouchPhase::Moved, to, 50.0, 0.04);
            frame(&mut rt);
        }
        rt.touch(1, TouchPhase::Ended, to, 50.0, 0.06);
        frame(&mut rt);
        (take(&mut rt), focused(&rt))
    };
    let (log, focus) = touch(false, 170.0);
    assert!(
        !log.iter().any(|e| e.contains("dx=2 ")),
        "no Move inside the 8 pt slop: {log:?}"
    );
    assert_eq!(focus, "", "a touch drag focuses nothing");
    assert_eq!(touch(false, 150.0).1, "lo", "a tap focuses");
    assert_eq!(touch(true, 150.0).1, "", "a tap that drags at once doesn't");
    let (log, _) = touch(true, 170.0);
    assert_eq!(
        log,
        [
            "lo Down x=10 dx=0 at=(150,50)",
            "lo Move x=12 dx=2 at=(152,50)",
            "lo Move x=30 dx=20 at=(170,50)",
            "lo Up x=30 dx=20 at=(170,50)",
        ],
        "at once: every move, then the lift's Up with no Move of its own"
    );
}

#[test]
fn a_touch_tap_on_the_track_delivers_down_and_up_without_dragging_at_once() {
    let mut rt = run(Rig {
        track_drag: true,
        ..rig()
    });
    rt.touch(1, TouchPhase::Started, 70.0, 50.0, 0.0);
    frame(&mut rt);
    rt.touch(1, TouchPhase::Ended, 70.0, 50.0, 0.05);
    frame(&mut rt);
    let log = take(&mut rt);
    assert_eq!(
        log.iter().filter(|e| e.starts_with("track Down")).count(),
        1,
        "{log:?}"
    );
    assert_eq!(
        log.last().map(String::as_str),
        Some("track Up x=20 w=200 dx=0 at=(70,50)")
    );
}

#[test]
fn a_thumb_disabled_mid_drag_ends_the_drag_at_once_with_a_cancelled_up() {
    let mut rt = run(Rig {
        thumb_drag: true,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    rt.pointer_move(160.0, 50.0);
    frame(&mut rt);
    rt.update(|s, _| s.disabled = Disabled::AfterOnStep);
    frame(&mut rt);
    rt.pointer_move(170.0, 50.0);
    frame(&mut rt);
    rt.pointer_up(170.0, 50.0);
    frame(&mut rt);
    let log = take(&mut rt);
    assert_eq!(
        log.last().map(String::as_str),
        Some("lo Up cancelled x=20 dx=10 at=(160,50)"),
        "{log:?}"
    );
}

#[test]
fn a_release_away_from_the_last_move_is_a_move_there_then_up() {
    let mut rt = run(Rig {
        thumb_drag: true,
        ..rig()
    });
    rt.pointer_down(150.0, 50.0);
    frame(&mut rt);
    rt.pointer_up(170.0, 50.0);
    frame(&mut rt);
    assert_eq!(
        take(&mut rt),
        [
            "lo Down x=10 dx=0 at=(150,50)",
            "lo Move x=30 dx=20 at=(170,50)",
            "lo Up x=30 dx=20 at=(170,50)",
        ],
        "the adapter still applies Up's point, which this Move already brought"
    );
}

fn phases(log: Vec<String>) -> Vec<String> {
    log.iter()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect()
}

/// Since anomalyco/rune#1101, the drag ends with one cancelled Up, and the release after it
/// reaches nothing.
#[test]
fn a_modal_opening_mid_drag_ends_the_press_with_one_cancelled_up() {
    for (pressed, x) in [("lo", 150.0), ("track", 100.0)] {
        let mut rt = run(Rig {
            thumb_drag: true,
            track_drag: true,
            ..rig()
        });
        rt.pointer_down(x, 50.0);
        rt.pointer_move(x + 10.0, 50.0);
        frame(&mut rt);
        rt.update(|s, _| s.modal = true);
        frame(&mut rt);
        rt.pointer_move(x + 20.0, 50.0);
        rt.pointer_up(x + 20.0, 50.0);
        frame(&mut rt);
        rt.update(|s, _| s.modal = false);
        frame(&mut rt);
        let log = take(&mut rt);
        assert_eq!(
            phases(log.clone()),
            [
                format!("{pressed} Down"),
                format!("{pressed} Move"),
                format!("{pressed} Up")
            ],
            "a press on {pressed}"
        );
        assert!(log[2].contains("Up cancelled"), "{log:?}");
    }
}

/// Since anomalyco/rune#528, the drag ends with one cancelled Up, and nothing reaches the
/// element when it comes back.
#[test]
fn a_dragged_element_that_leaves_the_view_hears_one_cancelled_up() {
    for (pressed, x) in [("lo", 150.0), ("track", 100.0)] {
        let mut rt = run(Rig {
            thumb_drag: true,
            track_drag: true,
            ..rig()
        });
        rt.pointer_down(x, 50.0);
        rt.pointer_move(x + 10.0, 50.0);
        frame(&mut rt);
        rt.update(|s, _| s.hidden = true);
        frame(&mut rt);
        rt.pointer_up(x + 10.0, 50.0);
        frame(&mut rt);
        rt.update(|s, _| s.hidden = false);
        frame(&mut rt);
        frame(&mut rt);
        let log = take(&mut rt);
        assert_eq!(
            phases(log.clone()),
            [
                format!("{pressed} Down"),
                format!("{pressed} Move"),
                format!("{pressed} Up")
            ],
            "a press on {pressed}"
        );
        assert!(log[2].contains("Up cancelled"), "{log:?}");
    }
}
