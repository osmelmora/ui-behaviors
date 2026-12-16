//! What Rune does where `Carousel` leans on it: how a scroll under mandatory snapping rests and
//! what it reports, what a wheel and a finger tell the viewport, and where focus goes when its
//! slide turns inert.

use std::cell::Cell;
use std::rc::Rc;

use rune::{
    Cx, Direction, El, Env, PointerButton, PointerEvent, Runtime, ScrollSnapAlign, ScrollSnapStop,
    ScrollSnapType, TouchPhase, Tx, WheelEvent, col, el, row,
};

use crate::common::drive::{FRAME, drawn, focus, focused, rect};

const WINDOW: (f32, f32) = (300.0, 200.0);
const WIDTH: f32 = 300.0;
const VIEW: &str = "view";

struct App {
    slides: usize,
    per_page: usize,
    dir: Direction,
    opens_at: Option<usize>,
    inert: Option<usize>,
    /// The wheel handler releases the wheel and returns true, where it else declines it.
    releases: bool,
    wheels: usize,
    log: Vec<String>,
}

impl Default for App {
    fn default() -> Self {
        App {
            slides: 5,
            per_page: 1,
            dir: Direction::Ltr,
            opens_at: None,
            inert: None,
            releases: false,
            wheels: 0,
            log: Vec::new(),
        }
    }
}

/// A row of slides, each a share of the viewport wide. Only the first slide of a page snaps.
fn view(s: &App, _: &mut Cx<App>) -> El {
    let slide = |i: usize| {
        let button = el()
            .key(format!("b{i}"))
            .role("button")
            .label("Open")
            .focusable(true)
            .size(40.0, 20.0);
        let slide = col()
            .key(format!("s{i}"))
            .focusable(true)
            .tab_index(-1)
            .child(button)
            .w_frac(1.0 / s.per_page as f32)
            .h_full();
        let slide = match s.inert == Some(i) {
            true => slide.inert(),
            false => slide,
        };
        match i % s.per_page {
            0 => slide
                .scroll_snap_align(ScrollSnapAlign::Start)
                .scroll_snap_stop(ScrollSnapStop::Always),
            _ => slide,
        }
    };
    let opens_at = s.opens_at;
    let viewport = row()
        .key(VIEW)
        .dir(s.dir)
        .w_full()
        .h(100.0)
        .scroll_x()
        .scroll_snap_type(ScrollSnapType::x_mandatory())
        .children((0..s.slides).map(slide))
        .on_mount(move |_: &mut App, tx: &mut Tx| {
            let Some(slide) = opens_at else {
                return;
            };
            let viewport = Rc::new(Cell::new(None));
            let laid = Rc::clone(&viewport);
            tx.read_layout(VIEW, move |_: &mut App, rect, _: &mut Tx| laid.set(rect));
            tx.read_layout(
                format!("s{slide}"),
                move |_: &mut App, rect, tx: &mut Tx| {
                    let (view, slide) = (viewport.get().unwrap(), rect.unwrap());
                    tx.scroll_to_instant(VIEW, slide[0] - view[0], 0.0);
                },
            );
        })
        .on_scroll_snap(|s: &mut App, slide| {
            s.log.push(format!("rests on {}", slide.unwrap_or("none")));
        })
        .on_wheel(|s: &mut App, _: WheelEvent, tx: &mut Tx| {
            s.wheels += 1;
            if s.releases {
                tx.release_wheel_owner();
            }
            s.releases
        })
        .on_any_press(
            |s: &mut App, _: PointerButton, p: PointerEvent, _: &mut Tx| {
                let by = if p.touch() { "finger" } else { "mouse" };
                s.log.push(format!("{by} at {},{}", p.x, p.y));
            },
        );
    let wheels = el().key(format!("wheels-{}", s.wheels)).size(10.0, 10.0);
    col().w_full().h_full().child(viewport).child(wheels)
}

fn run(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, WINDOW, Env::default());
    frames(&mut rt, 2);
    rt
}

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(FRAME);
    }
}

/// More frames than a glide across every slide takes.
fn come_to_rest(rt: &mut Runtime<App>) {
    frames(rt, 120);
}

fn offset(rt: &Runtime<App>) -> f64 {
    rt.scroll_offset_f64(VIEW).expect("a scrolled viewport").0
}

fn log(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

/// Asks for a glide and stops while it is under way.
fn glide_part_of_the_way(rt: &mut Runtime<App>, to: f32) {
    let from = offset(rt);
    rt.update(move |_, tx| tx.scroll_to(VIEW, to, 0.0));
    frames(rt, 6);
    let at = offset(rt);
    assert!(
        at != from && at != f64::from(to),
        "not in mid-glide, at {at}"
    );
}

fn drag(rt: &mut Runtime<App>, from: f32, to: f32, start: f64) {
    const STEPS: u32 = 10;
    rt.touch(1, TouchPhase::Started, from, 50.0, start);
    rt.frame(FRAME);
    for step in 1..=STEPS {
        let x = from + (to - from) * step as f32 / STEPS as f32;
        let t = start + f64::from(step) * FRAME;
        rt.touch(1, TouchPhase::Moved, x, 50.0, t);
        rt.frame(FRAME);
    }
    // Held still before it lifts, so it flings nothing.
    let lifted = start + f64::from(STEPS) * FRAME + 0.5;
    rt.touch(1, TouchPhase::Moved, to, 50.0, lifted - 0.01);
    rt.touch(1, TouchPhase::Ended, to, 50.0, lifted);
}

#[test]
fn a_slide_is_its_share_of_the_viewport_wide() {
    for per_page in [1, 3] {
        let rt = run(App {
            per_page,
            ..App::default()
        });
        let wide = WIDTH / per_page as f32;
        for i in 0..3 {
            let [x, _, w, _] = rect(&rt, &format!("s{i}"));
            assert_eq!((x, w), (i as f32 * wide, wide), "s{i} of {per_page} a page");
        }
    }
}

#[test]
fn a_scroll_to_a_slide_rests_on_it_and_reports_it_once() {
    let mut rt = run(App::default());
    assert_eq!(log(&mut rt), ["rests on s0"]);
    rt.update(|_, tx| tx.scroll_to(VIEW, 2.0 * WIDTH, 0.0));
    let mut last = 0.0;
    let mut seen = 0;
    for _ in 0..120 {
        rt.frame(FRAME);
        let at = offset(&rt);
        assert!(at >= last, "it went back from {last} to {at}");
        if at > 0.0 && at < f64::from(2.0 * WIDTH) {
            seen += 1;
            assert_eq!(rt.state.log, [""; 0], "reported in mid-glide, at {at}");
        }
        last = at;
    }
    assert!(seen > 5, "it glided for {seen} frames");
    assert_eq!(last, f64::from(2.0 * WIDTH));
    assert_eq!(log(&mut rt), ["rests on s2"]);
}

#[test]
fn a_scroll_to_the_last_page_rests_at_the_end_and_reports_its_first_slide() {
    let mut rt = run(App {
        slides: 7,
        per_page: 3,
        ..App::default()
    });
    log(&mut rt);
    for (leader, rests_at) in [(3, 3.0), (6, 4.0), (3, 3.0), (0, 0.0), (6, 4.0)] {
        let wide = WIDTH / 3.0;
        rt.update(move |_, tx| tx.scroll_to(VIEW, leader as f32 * wide, 0.0));
        come_to_rest(&mut rt);
        assert_eq!(offset(&rt), f64::from(rests_at * wide), "s{leader}");
        assert_eq!(log(&mut rt), [format!("rests on s{leader}")]);
    }
}

#[test]
fn a_finger_that_takes_a_glide_back_reports_no_rest() {
    let mut rt = run(App::default());
    log(&mut rt);
    glide_part_of_the_way(&mut rt, WIDTH);
    drag(&mut rt, 50.0, 280.0, 1.0);
    come_to_rest(&mut rt);
    assert_eq!(offset(&rt), 0.0);
    let log = log(&mut rt);
    assert!(
        !log.iter().any(|line| line.starts_with("rests")),
        "it said s0 last, so it says nothing: {log:?}"
    );
}

#[test]
fn a_wheel_declined_or_released_still_scrolls_and_only_a_released_one_draws_what_it_changed() {
    for releases in [false, true] {
        let mut rt = run(App {
            releases,
            ..App::default()
        });
        log(&mut rt);
        rt.wheel_event(
            WheelEvent::new(-60.0, 0.0)
                .at(WIDTH / 2.0, 50.0)
                .notch(true),
        );
        frames(&mut rt, 2);
        assert_eq!(rt.state.wheels, 1);
        assert_eq!(drawn(&rt, "wheels-1"), releases);
        come_to_rest(&mut rt);
        assert_eq!(offset(&rt), f64::from(WIDTH));
        assert_eq!(rt.state.wheels, 1, "it hears the wheel once");
        assert_eq!(log(&mut rt), ["rests on s1"]);
    }
}

#[test]
fn a_finger_on_the_viewport_is_a_press_it_sees_and_stops_no_glide_until_it_moves() {
    let mut rt = run(App::default());
    log(&mut rt);
    glide_part_of_the_way(&mut rt, WIDTH);
    rt.touch(1, TouchPhase::Started, 120.0, 50.0, 1.0);
    rt.frame(FRAME);
    assert_eq!(log(&mut rt), ["finger at 120,50"]);
    rt.touch(1, TouchPhase::Ended, 120.0, 50.0, 1.1);
    come_to_rest(&mut rt);
    assert_eq!(offset(&rt), f64::from(WIDTH));
    assert_eq!(log(&mut rt), ["rests on s1"]);
}

#[test]
fn a_press_anywhere_in_the_window_reaches_the_viewport_with_where_it_was() {
    let mut rt = run(App::default());
    log(&mut rt);
    rt.pointer_down(120.0, 150.0);
    rt.pointer_up(120.0, 150.0);
    rt.frame(FRAME);
    assert_eq!(log(&mut rt), ["mouse at 120,150"]);
}

#[test]
fn an_instant_scroll_on_mount_knows_the_layout_and_lands_before_the_first_report() {
    let mut rt = Runtime::new(
        App {
            opens_at: Some(3),
            ..App::default()
        },
        view,
        WINDOW,
        Env::default(),
    );
    rt.frame(FRAME);
    assert_eq!(offset(&rt), f64::from(3.0 * WIDTH), "in its first frame");
    come_to_rest(&mut rt);
    assert_eq!(log(&mut rt), ["rests on s3"]);
}

#[test]
fn right_to_left_an_offset_counts_from_the_right_edge() {
    let mut rt = run(App {
        dir: Direction::Rtl,
        per_page: 3,
        ..App::default()
    });
    let [view, first, fourth] = [VIEW, "s0", "s3"].map(|key| rect(&rt, key));
    let right = |r: [f32; 4]| r[0] + r[2];
    assert_eq!(right(first), right(view), "the first slide is at the right");
    let to = right(view) - right(fourth);
    assert_eq!(to, WIDTH);
    log(&mut rt);
    rt.update(move |_, tx| tx.scroll_to(VIEW, to, 0.0));
    come_to_rest(&mut rt);
    assert_eq!(log(&mut rt), ["rests on s3"]);
}

#[test]
fn focus_in_a_slide_that_turns_inert_is_dropped() {
    let mut rt = run(App::default());
    focus(&mut rt, "b0");
    assert_eq!(focused(&rt), "b0(ring)");
    rt.update(|s, _| s.inert = Some(0));
    frames(&mut rt, 2);
    assert_eq!(focused(&rt), "");
}

#[test]
fn focus_asked_for_as_its_slide_turns_inert_lands_and_leaves_the_glide_alone() {
    let mut rt = run(App::default());
    focus(&mut rt, "b0");
    log(&mut rt);
    rt.update(|s, tx| {
        s.inert = Some(0);
        tx.scroll_to(VIEW, WIDTH, 0.0);
        tx.focus("s1", true);
    });
    frames(&mut rt, 6);
    assert_eq!(focused(&rt), "s1(ring)");
    let at = offset(&rt);
    assert!(at > 0.0 && at < f64::from(WIDTH), "it glides on, at {at}");
    come_to_rest(&mut rt);
    assert_eq!(log(&mut rt), ["rests on s1"]);
}
