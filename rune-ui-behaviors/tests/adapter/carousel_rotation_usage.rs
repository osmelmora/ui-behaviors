//! A rotating `Carousel` driven through Rune: when it turns by itself, what holds the page, and
//! what stops it.

use crate::common;

use std::num::NonZeroUsize;
use std::time::Duration;

use common::drive::{
    FRAME, button, click, focus, has, hover, listening, node, plain, read_out, rect,
};
use rune::{
    Cx, El, Env, Key, Runtime, ScrollSpec, TextEdit, TextStyle, TouchPhase, Tx, WheelEvent, col,
    el, row, text_input,
};
use rune_ui_behaviors::{Carousel, CarouselState, lens};
use ui_behaviors::carousel::Reason;
use ui_behaviors::{Carousel as Model, Edge, Item, LayoutDirection};

const WINDOW: (f32, f32) = (300.0, 300.0);
const LTR: LayoutDirection = LayoutDirection::LeftToRight;
/// How long each page shows.
const INTERVAL: f64 = 5.0;

struct Photo(&'static str);

impl Item for Photo {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

struct App {
    photos: Vec<Photo>,
    carousel: CarouselState<&'static str>,
    caption: TextEdit,
    drawn: bool,
    /// The room over the carousel, in a page that scrolls.
    above: f32,
    /// What the app's own handlers on the body heard.
    body_heard: Vec<&'static str>,
    heard: Vec<(usize, Reason)>,
}

impl App {
    fn new(model: Model<&'static str>) -> Self {
        App {
            photos: Vec::from(["A", "B", "C"].map(Photo)),
            carousel: CarouselState::new(model),
            caption: TextEdit::new("at the lake"),
            drawn: true,
            above: 0.0,
            body_heard: Vec::new(),
            heard: Vec::new(),
        }
    }

    fn rotating() -> Self {
        let still = Model::new(NonZeroUsize::MIN, Edge::Clamp);
        App::new(still.rotating(Duration::from_secs_f64(INTERVAL)))
    }
}

fn carousel() -> Carousel<App, Vec<Photo>> {
    Carousel::new("photos", lens!(App => photos, carousel))
        .slide(|s: &App, _| {
            let caption = text_input(&s.caption, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("caption")
                .label("Caption")
                .w(80.0)
                .on_edit(|s: &mut App| &mut s.caption);
            col().w_full().h_full().child(caption)
        })
        .on_page(|s: &mut App, moved, _: &mut Tx| s.heard.push((moved.page, moved.reason)))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let room = |h: f32| el().w_full().h(h).shrink_by(0.0);
    let photos = s.drawn.then(|| {
        let carousel = carousel();
        let parts = carousel.view(s, cx, LTR);
        let body = col()
            .w_full()
            .shrink_by(0.0)
            .on_hover_change(|s: &mut App, _, _: &mut Tx| s.body_heard.push("hover"))
            .on_focus_within_change(|s: &mut App, _, _: &mut Tx| s.body_heard.push("focus"))
            .children(parts.play)
            .child(parts.viewport.w_full().h(120.0))
            .child(row().child(parts.previous).child(parts.next))
            .child(parts.indicators);
        carousel.root(s, "Photos", LTR, body)
    });
    col()
        .key("page")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(room(s.above))
        .children(photos)
        .child(button("outside"))
        .child(room(800.0))
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    carousel().poll(s, now, tx)
}

fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, WINDOW, Env::default());
    rt.poll = Some(poll);
    rt
}

/// The carousel as it opens, its first page just on screen.
fn run(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(FRAME);
    }
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    frames(rt, (seconds / FRAME).round() as usize);
}

fn page(rt: &Runtime<App>) -> usize {
    let app = &rt.state;
    app.carousel.model().page(&app.photos).expect("a page")
}

fn playing(rt: &Runtime<App>) -> bool {
    rt.state.carousel.model().playing()
}

/// How long it takes to turn, unless nothing does within two intervals.
fn time_to_turn(rt: &mut Runtime<App>) -> Option<f64> {
    let at = page(rt);
    let turned = (1..=(2.0 * INTERVAL / FRAME) as usize).find(|_| {
        rt.frame(FRAME);
        page(rt) != at
    });
    turned.map(|frames| frames as f64 * FRAME)
}

/// It turns after `seconds`, give or take the few frames an input takes.
#[track_caller]
fn turns_in(rt: &mut Runtime<App>, seconds: f64) {
    let took = time_to_turn(rt);
    let close = took.is_some_and(|took| (took - seconds).abs() < 0.12);
    assert!(close, "it took {took:?}, not {seconds}");
}

#[track_caller]
fn stays(rt: &mut Runtime<App>) {
    assert_eq!(time_to_turn(rt), None);
}

fn scroll_page(rt: &mut Runtime<App>, to: f32) {
    rt.update(move |_, tx| tx.scroll_to_instant("page", 0.0, to));
    frames(rt, 2);
}

fn play_name(rt: &Runtime<App>) -> String {
    node(rt, "photos/play")["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn it_turns_through_every_page_and_back_to_the_first_and_says_nothing() {
    let mut rt = run(App::rotating());
    let mut link = listening(&mut rt);
    for at in [1, 2, 0, 1] {
        turns_in(&mut rt, INTERVAL);
        assert_eq!(page(&rt), at);
        assert_eq!(
            std::mem::take(&mut rt.state.heard),
            [(at, Reason::Rotation)]
        );
    }
    wait(&mut rt, 2.0);
    for (slide, shows) in [("A", false), ("B", true), ("C", false)] {
        assert_eq!(has(&rt, &format!("photos/slide/{slide}")), shows, "{slide}");
    }
    let [x, ..] = common::drive::rect(&rt, "photos/slide/B");
    assert_eq!(x, 0.0, "the slides are there");
    assert_eq!(read_out(&mut rt, &mut link), [""; 0]);
}

/// Draws only the frames a window would: the next one while Rune wants one, then the one a wake
/// asks for. Returns when the page turned, unless the window came to rest first.
fn turn_in_a_window(rt: &mut Runtime<App>) -> Option<f64> {
    let at = page(rt);
    let mut wants_more = rt.frame(FRAME);
    while page(rt) == at {
        let wait = match wants_more {
            true => FRAME,
            false => (rt.wake_deadline()? - rt.clock()).max(FRAME),
        };
        wants_more = rt.frame(wait);
    }
    Some(rt.clock())
}

#[test]
fn it_asks_for_the_frame_that_turns_it_and_for_none_while_it_waits() {
    let mut rt = runtime(App::rotating());
    let mut last = 0.0;
    for at in [1, 2, 0] {
        let turned_at = turn_in_a_window(&mut rt).expect("a turn");
        assert!((turned_at - last - INTERVAL).abs() < 0.12, "{turned_at}");
        assert_eq!(page(&rt), at);
        last = turned_at;
    }
    hover(&mut rt, "photos/viewport");
    assert_eq!(turn_in_a_window(&mut rt), None);
}

#[test]
fn it_asks_for_the_frame_when_it_comes_on_screen_or_starts() {
    let below = App {
        above: 400.0,
        ..App::rotating()
    };
    let mut rt = runtime(below);
    assert_eq!(turn_in_a_window(&mut rt), None);
    rt.update(|_, tx| tx.scroll_to_instant("page", 0.0, 400.0));
    assert!(turn_in_a_window(&mut rt).is_some());
    rt.update(|s, tx| carousel().set_playing(s, false, tx));
    assert_eq!(turn_in_a_window(&mut rt), None);
    rt.update(|s, tx| carousel().set_playing(s, true, tx));
    assert!(turn_in_a_window(&mut rt).is_some());
}

#[test]
fn with_no_other_page_it_waits_for_one_the_app_adds() {
    let mut app = App::rotating();
    app.photos.truncate(1);
    let mut rt = run(app);
    stays(&mut rt);
    rt.update(|s, _| s.photos.push(Photo("B")));
    assert!(time_to_turn(&mut rt).is_some());
}

#[test]
fn the_pointer_over_it_holds_the_page_which_keeps_the_time_left() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    hover(&mut rt, "photos/next");
    stays(&mut rt);
    hover(&mut rt, "photos/viewport");
    stays(&mut rt);
    assert_eq!(play_name(&rt), "Stop slide rotation", "it only waits");
    hover(&mut rt, "outside");
    turns_in(&mut rt, 3.0);
    wait(&mut rt, 1.0);
    hover(&mut rt, "photos/viewport");
    stays(&mut rt);
    rt.pointer_leave();
    turns_in(&mut rt, 4.0);
}

#[test]
fn a_hidden_window_holds_the_page() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    rt.set_live_visible(false);
    stays(&mut rt);
    rt.set_live_visible(true);
    turns_in(&mut rt, 3.0);
}

#[test]
fn scrolling_it_out_of_view_holds_the_page() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    scroll_page(&mut rt, 200.0);
    stays(&mut rt);
    scroll_page(&mut rt, 0.0);
    turns_in(&mut rt, 3.0);
}

#[test]
fn one_that_opens_out_of_view_waits_there() {
    let below = App {
        above: 400.0,
        ..App::rotating()
    };
    let mut rt = run(below);
    stays(&mut rt);
    scroll_page(&mut rt, 400.0);
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn keyboard_focus_that_comes_in_stops_it() {
    for part in ["photos/play", "photos/next", "photos/page/0", "caption"] {
        let mut rt = run(App::rotating());
        focus(&mut rt, part);
        assert_eq!(play_name(&rt), "Start slide rotation", "{part}");
        stays(&mut rt);
        focus(&mut rt, "outside");
        stays(&mut rt);
    }
}

#[test]
fn a_press_in_a_text_field_of_a_slide_stops_it() {
    let mut rt = run(App::rotating());
    click(&mut rt, "caption");
    assert!(!playing(&rt));
}

#[test]
fn the_button_stops_it_and_starts_it_with_a_full_interval() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    assert_eq!(play_name(&rt), "Stop slide rotation");
    click(&mut rt, "photos/play");
    assert_eq!(play_name(&rt), "Start slide rotation");
    hover(&mut rt, "outside");
    stays(&mut rt);
    click(&mut rt, "photos/play");
    assert_eq!(play_name(&rt), "Stop slide rotation");
    stays(&mut rt);
    hover(&mut rt, "outside");
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn the_button_starts_it_from_the_keyboard_and_focus_there_holds_nothing() {
    let mut rt = run(App::rotating());
    focus(&mut rt, "photos/play");
    plain(&mut rt, Key::Enter);
    assert!(playing(&rt));
    turns_in(&mut rt, INTERVAL);
    plain(&mut rt, Key::Enter);
    assert!(!playing(&rt));
}

#[test]
fn whatever_the_user_turns_the_page_with_stops_it() {
    type Input = fn(&mut Runtime<App>);
    let inputs: [(&str, Input); 5] = [
        ("Next", |rt| click(rt, "photos/next")),
        ("a disabled Previous", |rt| click(rt, "photos/previous")),
        ("an indicator", |rt| click(rt, "photos/page/2")),
        ("an arrow", |rt| {
            focus(rt, "photos/play");
            plain(rt, Key::Enter);
            assert!(playing(rt));
            plain(rt, Key::Right);
        }),
        ("a wheel", |rt| {
            rt.wheel_event(WheelEvent::new(-60.0, 0.0).at(150.0, 80.0).notch(true));
            wait(rt, 2.0);
            assert_eq!(page(rt), 1);
        }),
    ];
    for (input, turn) in inputs {
        let mut rt = run(App::rotating());
        turn(&mut rt);
        assert!(!playing(&rt), "{input}");
        rt.pointer_leave();
        stays(&mut rt);
    }
}

#[test]
fn a_tap_gives_the_page_its_full_time_and_holds_nothing() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 3.0);
    rt.touch(1, TouchPhase::Started, 200.0, 100.0, 1.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, 200.0, 100.0, 1.05);
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn the_app_going_to_a_page_gives_it_its_full_time() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 4.0);
    rt.update(|s, tx| assert!(carousel().go(s, 2, tx)));
    rt.frame(FRAME);
    assert_eq!(page(&rt), 2);
    turns_in(&mut rt, INTERVAL);
    assert_eq!(rt.state.heard, [(0, Reason::Rotation)]);
}

#[test]
fn the_app_stops_it_and_starts_it() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    rt.update(|s, tx| carousel().set_playing(s, false, tx));
    stays(&mut rt);
    rt.update(|s, tx| carousel().set_playing(s, true, tx));
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn less_motion_keeps_it_stopped_until_someone_starts_it() {
    let mut rt = runtime(App::rotating());
    rt.set_system_reduced_motion(true);
    frames(&mut rt, 3);
    assert_eq!(play_name(&rt), "Start slide rotation");
    stays(&mut rt);
    click(&mut rt, "photos/play");
    rt.pointer_leave();
    turns_in(&mut rt, INTERVAL);
    for drawn in [false, true] {
        rt.update(move |s, _| s.drawn = drawn);
        frames(&mut rt, 30);
    }
    assert!(playing(&rt), "the user started it");

    let mut rt = runtime(App::rotating());
    rt.set_system_reduced_motion(true);
    rt.update(|s, tx| carousel().set_playing(s, true, tx));
    frames(&mut rt, 3);
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn out_of_the_view_it_turns_nothing_and_back_in_it_gives_the_page_its_full_time() {
    for away in [1.0, 3.0 * INTERVAL] {
        let mut rt = run(App::rotating());
        wait(&mut rt, 3.0);
        rt.update(|s, _| s.drawn = false);
        wait(&mut rt, away);
        assert_eq!(page(&rt), 0);
        rt.update(|s, _| s.drawn = true);
        turns_in(&mut rt, INTERVAL);
        assert_eq!(rt.state.heard, [(1, Reason::Rotation)]);
    }
}

#[test]
fn one_that_comes_back_out_of_view_waits_there() {
    let mut rt = run(App::rotating());
    rt.update(|s, _| s.drawn = false);
    frames(&mut rt, 30);
    rt.update(|s, _| {
        s.drawn = true;
        s.above = 400.0;
    });
    stays(&mut rt);
}

#[test]
fn a_stopped_one_comes_back_stopped() {
    let mut rt = run(App::rotating());
    rt.update(|s, tx| carousel().set_playing(s, false, tx));
    for drawn in [false, true] {
        rt.update(move |s, _| s.drawn = drawn);
        frames(&mut rt, 30);
    }
    stays(&mut rt);
}

#[test]
fn the_handlers_of_the_body_still_run() {
    let mut rt = run(App::rotating());
    hover(&mut rt, "photos/viewport");
    focus(&mut rt, "photos/next");
    assert_eq!(rt.state.body_heard, ["hover", "focus"]);
}

#[test]
fn a_carousel_that_does_not_rotate_has_no_button_and_never_turns() {
    let mut rt = run(App::new(Model::new(NonZeroUsize::MIN, Edge::Wrap)));
    assert!(!has(&rt, "photos/play"));
    rt.update(|s, tx| carousel().set_playing(s, true, tx));
    stays(&mut rt);
    assert_eq!(rt.wake_deadline(), None);
}

#[test]
fn a_viewport_taller_than_the_window_turns_once_half_of_its_own_area_shows() {
    let app = App {
        above: 200.0,
        ..App::rotating()
    };
    let mut rt = Runtime::new(app, view, (300.0, 100.0), Env::default());
    rt.poll = Some(poll);
    frames(&mut rt, 3);
    let top = rect(&rt, "photos/viewport")[1];
    scroll_page(&mut rt, top - 50.0);
    let [_, y, _, h] = rect(&rt, "photos/viewport");
    assert_eq!(
        (y, h),
        (50.0, 120.0),
        "50 of its 120 points show: half the window's 100"
    );
    stays(&mut rt);
    scroll_page(&mut rt, top - 40.0);
    turns_in(&mut rt, INTERVAL);
}

#[test]
fn a_new_interval_on_the_model_it_has_keeps_it_turning() {
    let mut rt = run(App::rotating());
    wait(&mut rt, 2.0);
    rt.update(|s, _| {
        let model = s.carousel.model().clone().rotating(Duration::from_secs(7));
        s.carousel = CarouselState::new(model);
    });
    turns_in(&mut rt, INTERVAL - 2.0);
    turns_in(&mut rt, 7.0);
}

#[test]
fn a_model_made_anew_waits_for_the_viewport_to_come_on_screen_again() {
    let mut rt = run(App::rotating());
    rt.update(|s, _| *s = App::rotating());
    stays(&mut rt);
    scroll_page(&mut rt, 400.0);
    scroll_page(&mut rt, 0.0);
    turns_in(&mut rt, INTERVAL);
}
