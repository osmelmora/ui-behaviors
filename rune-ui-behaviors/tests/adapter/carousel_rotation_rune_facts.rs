//! What Rune does where a rotating `Carousel` leans on it: when half of an element comes on screen
//! and leaves, through `on_intersection` with a 0.5 threshold, what hover and focus tell it, and
//! what an element that a poll added hears as it mounts.

use rune::{
    Cx, El, Env, IntersectionEntry, IntersectionSpec, Runtime, ScrollSpec, TouchPhase, Tx, col, el,
};

use crate::common::drive::{FRAME, button, click, drawn, focus, hover};

const WINDOW: (f32, f32) = (300.0, 200.0);

struct App {
    /// The room above the watched box.
    above: f32,
    /// The watched box's height.
    tall: f32,
    shows: bool,
    /// The next poll adds an element to the watched box.
    adds: bool,
    added: usize,
    log: Vec<String>,
}

impl Default for App {
    fn default() -> Self {
        App {
            above: 40.0,
            tall: 100.0,
            shows: true,
            adds: false,
            added: 0,
            log: Vec::new(),
        }
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let added = (s.added > 0).then(|| {
        el().key(format!("added-{}", s.added))
            .on_mount(|s: &mut App, tx: &mut Tx| s.log.push(format!("added at {}", tx.clock())))
    });
    let watched = s.shows.then(|| {
        col()
            .key("watched")
            .w_full()
            .h(s.tall)
            .shrink_by(0.0)
            .child(button("one"))
            .child(button("two"))
            .children(added)
            .on_mount(|s: &mut App, _: &mut Tx| s.log.push("mount".into()))
            .on_intersection(
                IntersectionSpec::new().threshold(0.5),
                |s: &mut App, seen: IntersectionEntry, _: &mut Tx| {
                    let half = seen.intersection_ratio >= 0.5;
                    s.log.push(format!("visible {half}"));
                },
            )
            .on_hover_change(|s: &mut App, on, _: &mut Tx| s.log.push(format!("hover {on}")))
            .on_focus_within_change(|s: &mut App, on, tx: &mut Tx| {
                let ring = tx.focus_visible();
                s.log.push(format!("focus {on}, ring {ring}"));
            })
    });
    let room = |h: f32| el().w_full().h(h).shrink_by(0.0);
    let reduced = cx.system_reduced_motion();
    let page = col()
        .key("page")
        .w_full()
        .h(180.0)
        .scroll(ScrollSpec::default())
        .child(room(s.above))
        .children(watched)
        .child(button("outside"))
        .child(room(400.0));
    let reduced = el().key(format!("reduced-{reduced}")).size(10.0, 10.0);
    col().w_full().h_full().child(page).child(reduced)
}

fn run(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, WINDOW, Env::default());
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(FRAME);
    }
}

fn log(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn scroll(rt: &mut Runtime<App>, to: f32) {
    rt.update(move |_, tx| tx.scroll_to_instant("page", 0.0, to));
    frames(rt, 3);
}

/// The 0.5 threshold of `on_intersection` counts the element's own area, so a box more than twice
/// as tall as the page it scrolls in never reaches it. `on_visible` counts half of what fits in the
/// window.
#[test]
fn a_box_more_than_twice_as_tall_as_its_page_never_shows_half_of_itself() {
    let mut rt = run(App {
        above: 0.0,
        tall: 400.0,
        ..App::default()
    });
    assert_eq!(log(&mut rt), ["mount"], "180 of its 400 points show");
    scroll(&mut rt, 100.0);
    assert_eq!(log(&mut rt), [""; 0], "180 still do");
}

#[test]
fn an_element_comes_on_screen_with_half_of_it_and_leaves_with_less() {
    let mut rt = run(App {
        above: 140.0,
        ..App::default()
    });
    assert_eq!(log(&mut rt), ["mount"], "40 of its 100 points show");
    scroll(&mut rt, 20.0);
    assert_eq!(log(&mut rt), ["visible true"], "60 do");
    scroll(&mut rt, 40.0);
    assert_eq!(log(&mut rt), [""; 0]);
    scroll(&mut rt, 200.0);
    assert_eq!(log(&mut rt), ["visible false"], "40 do, at the top");
}

#[test]
fn an_element_the_view_leaves_out_says_nothing_and_comes_on_screen_again_when_it_is_back() {
    let mut rt = run(App::default());
    assert_eq!(log(&mut rt), ["mount", "visible true"], "in this order");
    rt.update(|s, _| s.shows = false);
    frames(&mut rt, 30);
    assert_eq!(log(&mut rt), [""; 0]);
    rt.update(|s, _| s.shows = true);
    frames(&mut rt, 3);
    assert_eq!(log(&mut rt), ["mount", "visible true"]);
}

#[test]
fn hover_comes_and_goes_once_whatever_is_inside_and_ends_with_the_element() {
    let mut rt = run(App::default());
    log(&mut rt);
    hover(&mut rt, "one");
    assert_eq!(log(&mut rt), ["hover true"]);
    hover(&mut rt, "two");
    assert_eq!(log(&mut rt), [""; 0]);
    hover(&mut rt, "outside");
    assert_eq!(log(&mut rt), ["hover false"]);
    hover(&mut rt, "one");
    log(&mut rt);
    rt.update(|s, _| s.shows = false);
    frames(&mut rt, 3);
    assert_eq!(log(&mut rt), ["hover false"]);
}

#[test]
fn a_finger_hovers_nothing_while_it_is_down_or_after() {
    let mut rt = run(App::default());
    log(&mut rt);
    rt.touch(1, TouchPhase::Started, 200.0, 100.0, 1.0);
    frames(&mut rt, 3);
    rt.touch(1, TouchPhase::Ended, 200.0, 100.0, 1.2);
    frames(&mut rt, 3);
    assert_eq!(log(&mut rt), [""; 0]);
}

#[test]
fn focus_that_comes_in_says_whether_a_key_or_a_pointer_brought_it() {
    let mut rt = run(App::default());
    log(&mut rt);
    focus(&mut rt, "one");
    assert_eq!(log(&mut rt), ["focus true, ring true"]);
    focus(&mut rt, "two");
    assert_eq!(log(&mut rt), [""; 0], "it was inside already");
    focus(&mut rt, "outside");
    assert_eq!(log(&mut rt), ["focus false, ring true"]);
    click(&mut rt, "one");
    let heard = log(&mut rt);
    assert!(
        heard.contains(&"focus true, ring false".into()),
        "{heard:?}"
    );
}

#[test]
fn a_window_that_loses_focus_and_gets_it_back_brings_no_focus_in() {
    let mut rt = run(App::default());
    rt.window_focus(true);
    focus(&mut rt, "one");
    log(&mut rt);
    for on in [false, true] {
        rt.window_focus(on);
        frames(&mut rt, 3);
        assert_eq!(log(&mut rt), [""; 0], "window focus {on}");
    }
}

#[test]
fn what_a_poll_adds_mounts_in_that_frame_at_the_time_the_poll_was_told() {
    let mut rt = run(App::default());
    rt.poll = Some(|s: &mut App, now, _: &mut Tx| {
        let adds = std::mem::take(&mut s.adds);
        if adds {
            s.added += 1;
            s.log.push(format!("poll at {now}"));
        }
        adds
    });
    for shows in [true, false] {
        rt.update(move |s, _| s.shows = shows);
        frames(&mut rt, 30);
        log(&mut rt);
        rt.state.adds = true;
        rt.frame(FRAME);
        let now = rt.clock();
        let heard = [format!("poll at {now}"), format!("added at {now}")];
        let in_view = if shows { 2 } else { 1 };
        assert_eq!(log(&mut rt), heard[..in_view], "in the view: {shows}");
    }
}

#[test]
fn the_view_reads_whether_the_system_asks_for_less_motion() {
    let mut rt = run(App::default());
    assert!(drawn(&rt, "reduced-false"));
    rt.set_system_reduced_motion(true);
    frames(&mut rt, 2);
    assert!(drawn(&rt, "reduced-true"));
}
