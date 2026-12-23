//! `Carousel` driven through Rune: which slides show and which page it says it's on, after each
//! wheel, swipe, press, key and change of the app's.

use crate::common;

use std::num::NonZeroUsize;

use common::drive::{
    FRAME, SHIFT, click, focus, focused, has, listening, node, plain, read_out, rect, typed,
};
use rune::rune_a11y::Action as Ak;
use rune::{
    Cx, El, Env, Key, Runtime, ScrollSnapAlign, ScrollSpec, TextEdit, TextStyle, TouchPhase, Tx,
    WheelEvent, col, el, row, text_input,
};
use rune_ui_behaviors::{Carousel, CarouselState, SlideAlign, lens};
use ui_behaviors::carousel::Reason;
use ui_behaviors::{Carousel as Model, Edge, Item, LayoutDirection, Orientation};

const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 120.0;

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
    orientation: Orientation,
    dir: LayoutDirection,
    align: SlideAlign,
    /// How much of its share of the viewport a slide takes.
    share: f32,
    /// The app made the viewport a Tab stop.
    viewport_stop: bool,
    /// The look gives every slide a snap alignment of its own.
    look_snaps: bool,
    /// The page around the carousel is taller than the window and scrolls.
    page_scrolls: bool,
    /// The app adds this slide and goes to it when a scroll turns the page.
    adds: Option<&'static str>,
    caption: TextEdit,
    drawn: bool,
    heard: Vec<(usize, Reason)>,
}

impl App {
    fn new(photos: &[&'static str], per_page: usize, edge: Edge) -> Self {
        let per_page = NonZeroUsize::new(per_page).unwrap();
        App {
            photos: photos.iter().copied().map(Photo).collect(),
            carousel: CarouselState::new(Model::new(per_page, edge)),
            orientation: Orientation::Horizontal,
            dir: LayoutDirection::LeftToRight,
            align: SlideAlign::Start,
            share: 1.0,
            viewport_stop: false,
            look_snaps: false,
            page_scrolls: false,
            adds: None,
            caption: TextEdit::new("at the lake"),
            drawn: true,
            heard: Vec::new(),
        }
    }

    fn five() -> Self {
        App::new(&["A", "B", "C", "D", "E"], 1, Edge::Clamp)
    }

    fn seven_by_three() -> Self {
        App::new(&["A", "B", "C", "D", "E", "F", "G"], 3, Edge::Clamp)
    }

    fn opens_on(mut self, page: usize) -> Self {
        let mut model = self.carousel.model().clone();
        let _ = model.go(&self.photos, page, Reason::App, 0.0);
        self.carousel = CarouselState::new(model);
        self
    }
}

fn carousel(s: &App) -> Carousel<App, Vec<Photo>> {
    Carousel::new("photos", lens!(App => photos, carousel))
        .orientation(s.orientation)
        .align(s.align)
        .slide(|s: &App, slide| {
            let share = s.share / s.carousel.model().per_page().get() as f32;
            let content = match slide.index {
                0 => text_input(&s.caption, TextStyle::new(14.0, 400.0))
                    .single_line()
                    .key("caption")
                    .label("Caption")
                    .w(80.0)
                    .on_edit(|s: &mut App| &mut s.caption),
                i => el()
                    .key(format!("open-{i}"))
                    .role("button")
                    .label("Open")
                    .size(40.0, 20.0)
                    .focusable(true)
                    .on_press(|_: &mut App, _: &mut Tx| {}),
            };
            let slide = match s.orientation {
                Orientation::Horizontal => col().w_frac(share).h_full(),
                Orientation::Vertical => col().h_frac(share).w_full(),
            };
            let slide = match s.look_snaps {
                true => slide.scroll_snap_align(ScrollSnapAlign::Start),
                false => slide,
            };
            slide.child(content)
        })
        .on_page(|s: &mut App, moved, tx: &mut Tx| {
            s.heard.push((moved.page, moved.reason));
            if moved.reason == Reason::Scroll
                && let Some(photo) = s.adds.take()
            {
                s.photos.push(Photo(photo));
                let last = s.photos.len() - 1;
                assert!(carousel(s).go(s, last, tx));
            }
        })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let page = col().w_full().h_full();
    if !s.drawn {
        return page;
    }
    let carousel = carousel(s);
    let parts = carousel.view(s, cx, s.dir);
    let viewport = match s.viewport_stop {
        true => parts.viewport.focusable(true),
        false => parts.viewport,
    };
    let body = col()
        .w_full()
        .child(viewport.w_full().h(HEIGHT))
        .child(row().child(parts.previous).child(parts.next))
        .child(parts.indicators);
    let page = page.child(carousel.root(s, "Photos", s.dir, body));
    match s.page_scrolls {
        true => page
            .key("page")
            .scroll(ScrollSpec::default())
            .child(el().w_full().h(800.0).shrink_by(0.0)),
        false => page,
    }
}

fn run(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (WIDTH, 300.0), Env::default());
    frames(&mut rt, 3);
    assert_eq!(rt.state.heard, [], "it opens with no page change");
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

fn page(rt: &Runtime<App>) -> usize {
    let app = &rt.state;
    app.carousel.model().page(&app.photos).expect("a page")
}

/// The slides a reader finds, in order.
fn read(rt: &Runtime<App>) -> String {
    let names = rt.state.photos.iter().map(|photo| photo.0);
    names
        .filter(|name| has(rt, &format!("photos/slide/{name}")))
        .collect()
}

/// The slides that lie whole inside the viewport, in order.
fn in_view(rt: &Runtime<App>) -> String {
    let [x, y, w, h] = rect(rt, "photos/viewport");
    let names = rt.state.photos.iter().map(|photo| photo.0);
    names
        .filter(|name| {
            let [sx, sy, sw, sh] = rect(rt, &format!("photos/slide/{name}"));
            let inside = |from: f32, size: f32, start: f32, whole: f32| {
                from >= start - 0.5 && from + size <= start + whole + 0.5
            };
            inside(sx, sw, x, w) && inside(sy, sh, y, h)
        })
        .collect()
}

/// At rest on `page`, whose slides are the ones in view and the ones a reader finds.
#[track_caller]
fn rests_on(rt: &mut Runtime<App>, at: usize, slides: &str) {
    come_to_rest(rt);
    assert_eq!(
        (page(rt), in_view(rt).as_str(), read(rt).as_str()),
        (at, slides, slides)
    );
}

#[track_caller]
fn heard(rt: &mut Runtime<App>, expected: &[(usize, Reason)]) {
    assert_eq!(std::mem::take(&mut rt.state.heard), expected);
}

fn press_next(rt: &mut Runtime<App>) {
    click(rt, "photos/next");
}

fn wheel(rt: &mut Runtime<App>, dx: f32, dy: f32) {
    rt.wheel_event(
        WheelEvent::new(dx, dy)
            .at(WIDTH / 2.0, HEIGHT / 2.0)
            .notch(true),
    );
}

#[test]
fn a_wheel_along_the_carousel_turns_the_page() {
    let mut rt = run(App::five());
    let mut link = listening(&mut rt);
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 1, "B");
    heard(&mut rt, &[(1, Reason::Scroll)]);
    assert_eq!(read_out(&mut rt, &mut link), ["Page 2 of 5"]);
    wheel(&mut rt, 60.0, 0.0);
    rests_on(&mut rt, 0, "A");
    heard(&mut rt, &[(0, Reason::Scroll)]);
}

#[test]
fn a_wheel_back_in_mid_glide_leaves_the_page_it_came_from() {
    let mut rt = run(App::five());
    press_next(&mut rt);
    assert_eq!((page(&rt), read(&rt).as_str()), (1, "B"), "at once");
    heard(&mut rt, &[(1, Reason::Next)]);
    frames(&mut rt, 3);
    rt.wheel_event(
        WheelEvent::new(400.0, 0.0)
            .at(WIDTH / 2.0, HEIGHT / 2.0)
            .notch(true),
    );
    rests_on(&mut rt, 0, "A");
    heard(&mut rt, &[(0, Reason::Scroll)]);
}

#[test]
fn a_hard_swipe_turns_one_page() {
    let mut rt = run(App::five());
    rt.fling_xy(WIDTH / 2.0, HEIGHT / 2.0, -6000.0, 0.0);
    rests_on(&mut rt, 1, "B");
    heard(&mut rt, &[(1, Reason::Scroll)]);
}

#[test]
fn a_finger_drags_the_slides_to_the_next_page() {
    let mut rt = run(App::five());
    rt.touch(1, TouchPhase::Started, 250.0, 80.0, 1.0);
    rt.frame(FRAME);
    for step in 1..=10_u32 {
        let x = 250.0 - 20.0 * step as f32;
        rt.touch(1, TouchPhase::Moved, x, 80.0, 1.0 + f64::from(step) * FRAME);
        rt.frame(FRAME);
    }
    assert_eq!(page(&rt), 0, "until it lets go");
    rt.touch(1, TouchPhase::Ended, 50.0, 80.0, 1.5);
    rests_on(&mut rt, 1, "B");
    heard(&mut rt, &[(1, Reason::Scroll)]);
}

#[test]
fn a_tap_in_mid_glide_still_ends_on_the_page_the_glide_goes_to() {
    let mut rt = run(App::five());
    press_next(&mut rt);
    frames(&mut rt, 3);
    rt.touch(1, TouchPhase::Started, 200.0, 80.0, 1.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, 200.0, 80.0, 1.05);
    rests_on(&mut rt, 1, "B");
    let last = rt.state.heard.last().copied();
    assert_eq!(last, Some((1, Reason::Scroll)));
}

#[test]
fn a_press_at_any_moment_of_a_glide_goes_on_to_the_next_page() {
    for wait in 0..60 {
        let mut rt = run(App::five());
        press_next(&mut rt);
        frames(&mut rt, wait);
        press_next(&mut rt);
        assert_eq!(page(&rt), 2, "{wait} frames later");
        rests_on(&mut rt, 2, "C");
        heard(&mut rt, &[(1, Reason::Next), (2, Reason::Next)]);
    }
}

#[test]
fn a_press_at_any_moment_after_a_wheel_steps_from_the_page_shown() {
    let mut ends = Vec::new();
    for wait in 0..60 {
        let mut rt = run(App::five());
        wheel(&mut rt, -60.0, 0.0);
        frames(&mut rt, wait);
        press_next(&mut rt);
        come_to_rest(&mut rt);
        let at = page(&rt);
        rests_on(&mut rt, at, ["A", "B", "C"][at]);
        ends.push(at);
    }
    assert_eq!((ends[0], ends[59]), (1, 2), "from A, then from B");
    assert!(ends.is_sorted(), "B counts once the slides rest on it");
}

#[test]
fn a_tap_at_any_moment_after_a_wheel_leaves_the_reader_the_slide_in_view() {
    for wait in 0..60 {
        let mut rt = run(App::five());
        wheel(&mut rt, -60.0, 0.0);
        frames(&mut rt, wait);
        rt.touch(1, TouchPhase::Started, 200.0, 80.0, 1.0);
        rt.frame(FRAME);
        rt.touch(1, TouchPhase::Ended, 200.0, 80.0, 1.05);
        come_to_rest(&mut rt);
        // A finger that comes down early enough stops the wheel short of B.
        let at = page(&rt);
        rests_on(&mut rt, at, ["A", "B"][at]);
    }
}

#[test]
fn seven_slides_by_three_end_on_the_last_three() {
    let mut rt = run(App::seven_by_three());
    rests_on(&mut rt, 0, "ABC");
    press_next(&mut rt);
    rests_on(&mut rt, 1, "DEF");
    press_next(&mut rt);
    rests_on(&mut rt, 2, "EFG");
    click(&mut rt, "photos/previous");
    rests_on(&mut rt, 1, "DEF");
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 2, "EFG");
}

#[test]
fn right_to_left_the_slides_and_the_arrows_go_left() {
    let mut rt = run(App {
        dir: LayoutDirection::RightToLeft,
        ..App::seven_by_three()
    });
    rests_on(&mut rt, 0, "ABC");
    let [a, b] = ["A", "B"].map(|slide| rect(&rt, &format!("photos/slide/{slide}"))[0]);
    assert!(a > b, "A is right of B");
    focus(&mut rt, "photos/next");
    plain(&mut rt, Key::Left);
    rests_on(&mut rt, 1, "DEF");
    plain(&mut rt, Key::End);
    rests_on(&mut rt, 2, "EFG");
    plain(&mut rt, Key::Right);
    rests_on(&mut rt, 1, "DEF");
}

#[test]
fn it_opens_on_the_page_the_app_chose() {
    for dir in [LayoutDirection::LeftToRight, LayoutDirection::RightToLeft] {
        let app = App {
            dir,
            ..App::seven_by_three().opens_on(1)
        };
        let mut rt = Runtime::new(app, view, (WIDTH, 300.0), Env::default());
        rt.frame(0.0);
        assert_eq!(in_view(&rt), "DEF", "{dir:?}, in its first frame");
        rests_on(&mut rt, 1, "DEF");
        heard(&mut rt, &[]);
    }
}

#[test]
fn drawn_again_it_is_on_the_page_it_was_on() {
    let mut rt = run(App::five());
    press_next(&mut rt);
    press_next(&mut rt);
    rests_on(&mut rt, 2, "C");
    rt.update(|s, _| s.drawn = false);
    frames(&mut rt, 30);
    rt.update(|s, _| s.drawn = true);
    rests_on(&mut rt, 2, "C");
}

#[test]
fn a_resize_keeps_the_page() {
    let mut rt = run(App::seven_by_three());
    press_next(&mut rt);
    rests_on(&mut rt, 1, "DEF");
    rt.state.heard.clear();
    for width in [210.0, 480.0] {
        rt.set_viewport((width, 300.0), 1.0);
        rests_on(&mut rt, 1, "DEF");
    }
    heard(&mut rt, &[]);
}

#[test]
fn a_resize_in_mid_glide_ends_on_the_page_it_went_to() {
    let mut rt = run(App::five());
    press_next(&mut rt);
    frames(&mut rt, 3);
    rt.set_viewport((210.0, 300.0), 1.0);
    come_to_rest(&mut rt);
    let at = page(&rt);
    rests_on(&mut rt, at, ["A", "B"][at]);
}

#[test]
fn a_text_field_in_a_slide_keeps_its_arrows() {
    let mut rt = run(App::five());
    focus(&mut rt, "caption");
    for key in [Key::Home, Key::Left, Key::Right, Key::End, Key::Right] {
        plain(&mut rt, key.clone());
        assert_eq!(
            (page(&rt), focused(&rt).as_str()),
            (0, "caption(ring)"),
            "{key:?}"
        );
    }
    typed(&mut rt, "!");
    assert_eq!(rt.state.caption.text, "at the lake!");
}

#[test]
fn a_control_in_a_slide_lets_the_arrows_turn_the_page_and_focus_follows() {
    let mut rt = run(App::seven_by_three().opens_on(1));
    focus(&mut rt, "open-3");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "photos/slide/A(ring)");
    rests_on(&mut rt, 0, "ABC");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "photos/slide/D(ring)");
    rests_on(&mut rt, 1, "DEF");
    heard(&mut rt, &[(0, Reason::Keys), (1, Reason::Keys)]);
}

#[test]
fn focus_stays_in_a_slide_both_pages_show() {
    let mut rt = run(App::seven_by_three().opens_on(1));
    focus(&mut rt, "open-5");
    plain(&mut rt, Key::Right);
    rests_on(&mut rt, 2, "EFG");
    assert_eq!(focused(&rt), "open-5(ring)");
}

#[test]
fn focus_in_a_slide_a_wheel_takes_away_goes_to_the_new_page() {
    let mut rt = run(App::five().opens_on(1));
    focus(&mut rt, "open-1");
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 2, "C");
    assert_eq!(focused(&rt), "photos/slide/C(ring)");
}

#[test]
fn focus_outside_the_slides_stays() {
    let mut rt = run(App::five());
    focus(&mut rt, "photos/next");
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 1, "B");
    assert_eq!(focused(&rt), "photos/next(ring)");
}

#[test]
fn a_press_on_a_slide_focuses_nothing() {
    let mut rt = run(App::five().opens_on(1));
    rt.pointer_move(200.0, 80.0);
    rt.pointer_down(200.0, 80.0);
    rt.pointer_up(200.0, 80.0);
    frames(&mut rt, 2);
    assert_eq!(focused(&rt), "");
}

#[test]
fn next_on_the_last_page_stops_or_goes_back_to_the_first() {
    for (edge, to, slides) in [(Edge::Clamp, 2, "C"), (Edge::Wrap, 0, "A")] {
        let mut rt = run(App::new(&["A", "B", "C"], 1, edge).opens_on(2));
        press_next(&mut rt);
        rests_on(&mut rt, to, slides);
    }
}

#[test]
fn the_app_goes_to_a_page_and_hears_no_echo() {
    let mut rt = run(App::five());
    let mut link = listening(&mut rt);
    rt.update(|s, tx| assert!(carousel(s).go(s, 3, tx)));
    rests_on(&mut rt, 3, "D");
    heard(&mut rt, &[]);
    assert_eq!(read_out(&mut rt, &mut link), ["Page 4 of 5"]);
    rt.update(|s, tx| assert!(!carousel(s).go(s, 3, tx), "it is there"));
    rt.update(|s, tx| assert!(!carousel(s).go(s, 5, tx), "no such page"));
    rests_on(&mut rt, 3, "D");
}

#[test]
fn the_app_goes_to_a_slide_it_adds_in_the_same_handler() {
    let mut rt = run(App::five());
    rt.update(|s, tx| {
        s.photos.push(Photo("F"));
        assert!(carousel(s).go(s, 5, tx));
    });
    rests_on(&mut rt, 5, "F");
}

#[test]
fn slides_added_before_the_page_leave_it_on_its_slide() {
    let mut rt = run(App::five().opens_on(2));
    rt.update(|s, _| s.photos.insert(0, Photo("X")));
    rests_on(&mut rt, 3, "C");
}

#[test]
fn a_slide_removed_under_the_page_leaves_the_one_after_it() {
    let mut rt = run(App::five().opens_on(2));
    rt.update(|s, _| {
        s.photos.remove(2);
    });
    rests_on(&mut rt, 2, "D");
    rt.update(|s, _| s.photos.truncate(2));
    rests_on(&mut rt, 1, "B");
}

#[test]
fn a_centered_slide_shows_its_neighbors_which_no_reader_finds() {
    let mut rt = run(App {
        align: SlideAlign::Center,
        share: 0.8,
        ..App::five()
    });
    press_next(&mut rt);
    rests_on(&mut rt, 1, "B");
    let [x, _, w, _] = rect(&rt, "photos/slide/B");
    assert_eq!((x, x + w), (30.0, 270.0));
    press_next(&mut rt);
    rests_on(&mut rt, 2, "C");
}

/// How far `slide` lies into the viewport, as a share of the room it leaves there.
fn rests_at(rt: &Runtime<App>, slide: &str) -> f32 {
    let [x, y, w, h] = rect(rt, "photos/viewport");
    let [sx, sy, sw, sh] = rect(rt, &format!("photos/slide/{slide}"));
    match (rt.state.orientation, rt.state.dir) {
        (Orientation::Vertical, _) => (sy - y) / (h - sh),
        (_, LayoutDirection::LeftToRight) => (sx - x) / (w - sw),
        (_, LayoutDirection::RightToLeft) => (x + w - sx - sw) / (w - sw),
    }
}

#[test]
fn a_slide_narrower_than_half_the_viewport_rests_where_the_alignment_says() {
    let ways = [
        (Orientation::Horizontal, LayoutDirection::LeftToRight),
        (Orientation::Horizontal, LayoutDirection::RightToLeft),
        (Orientation::Vertical, LayoutDirection::LeftToRight),
    ];
    for (orientation, dir) in ways {
        for (align, share) in [
            (SlideAlign::Start, 0.0),
            (SlideAlign::Center, 0.5),
            (SlideAlign::End, 1.0),
        ] {
            let seven = App::new(&["A", "B", "C", "D", "E", "F", "G"], 1, Edge::Clamp);
            let mut rt = run(App {
                orientation,
                dir,
                align,
                share: 0.4,
                ..seven.opens_on(3)
            });
            let rests = |rt: &mut Runtime<App>, at: usize, slide: &str| {
                come_to_rest(rt);
                let what = format!("{slide}, {align:?}, {orientation:?}, {dir:?}");
                assert_eq!((page(rt), read(rt).as_str()), (at, slide), "{what}");
                let rests_at = rests_at(rt, slide);
                assert!((rests_at - share).abs() < 0.01, "{what}: at {rests_at}");
            };
            rests(&mut rt, 3, "D");
            click(&mut rt, "photos/previous");
            rests(&mut rt, 2, "C");
            press_next(&mut rt);
            rests(&mut rt, 3, "D");
        }
    }
}

#[test]
fn the_app_adds_a_slide_and_goes_to_it_as_it_hears_of_a_page_change() {
    let mut rt = run(App {
        adds: Some("F"),
        ..App::five()
    });
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 5, "F");
    heard(&mut rt, &[(1, Reason::Scroll)]);
}

#[test]
fn a_wheel_that_scrolls_the_page_around_the_slides_leaves_their_glide_alone() {
    let mut rt = run(App {
        page_scrolls: true,
        ..App::five()
    });
    press_next(&mut rt);
    frames(&mut rt, 3);
    let mostly_down = WheelEvent::new(-1.0, -60.0).precise(true);
    rt.wheel_event(mostly_down.at(WIDTH / 2.0, HEIGHT / 2.0));
    rests_on(&mut rt, 1, "B");
    heard(&mut rt, &[(1, Reason::Next)]);
    let (_, down) = rt.scroll_offset_f64("page").expect("the page scrolls");
    assert!(down > 0.0, "the page took the wheel");
}

#[test]
fn shift_with_a_mouse_wheel_turns_a_horizontal_carousel_and_no_vertical_one() {
    for (orientation, end) in [(Orientation::Horizontal, 0), (Orientation::Vertical, 1)] {
        let mut rt = run(App {
            orientation,
            ..App::five()
        });
        press_next(&mut rt);
        heard(&mut rt, &[(1, Reason::Next)]);
        frames(&mut rt, 3);
        let back = WheelEvent::new(0.0, 400.0).mods(SHIFT).notch(true);
        rt.wheel_event(back.at(WIDTH / 2.0, HEIGHT / 2.0));
        rests_on(&mut rt, end, ["A", "B"][end]);
        let turned: &[_] = match end {
            0 => &[(0, Reason::Scroll)],
            _ => &[],
        };
        heard(&mut rt, turned);
    }
}

#[test]
fn a_press_on_an_indicator_focuses_it_and_shows_a_ring_for_a_reader_not_a_mouse() {
    let mut rt = run(App::five());
    focus(&mut rt, "photos/next");
    assert!(rt.accessibility_action("photos/page/2", Ak::Click, None));
    rests_on(&mut rt, 2, "C");
    assert_eq!(focused(&rt), "photos/page/2(ring)");
    click(&mut rt, "photos/page/3");
    rests_on(&mut rt, 3, "D");
    assert_eq!(focused(&rt), "photos/page/3");
    heard(&mut rt, &[(2, Reason::Indicator), (3, Reason::Indicator)]);
}

#[test]
fn the_indicator_of_the_page_shown_names_its_first_slide_and_the_others_name_none() {
    let mut rt = run(App::seven_by_three());
    let slides = ["A", "D", "G"];
    for (at, slide) in slides.into_iter().enumerate() {
        come_to_rest(&mut rt);
        for page in 0..slides.len() {
            let named = match page == at {
                true => rune::rune_json::json!([format!("photos/slide/{slide}")]),
                false => rune::rune_json::Value::Null,
            };
            let indicator = node(&rt, &format!("photos/page/{page}"));
            assert_eq!(indicator["controls"], named, "page {page} on page {at}");
        }
        press_next(&mut rt);
    }
}

#[test]
fn a_look_that_snaps_every_slide_leaves_the_pages_whole() {
    let mut rt = run(App {
        look_snaps: true,
        ..App::seven_by_three()
    });
    wheel(&mut rt, -60.0, 0.0);
    rests_on(&mut rt, 1, "DEF");
}

#[test]
fn slides_sorted_into_other_pages_leave_the_reader_the_ones_in_view() {
    let nine = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
    let mut rt = run(App::new(&nine, 3, Edge::Clamp).opens_on(1));
    rt.update(|s, _| {
        let first_shown = s.photos.remove(3);
        s.photos.push(first_shown);
    });
    come_to_rest(&mut rt);
    let at = page(&rt);
    rests_on(&mut rt, at, ["ABC", "EFG", "HID"][at]);
}

#[test]
fn a_vertical_carousel_turns_by_up_down_page_down_and_a_wheel() {
    let mut rt = run(App {
        orientation: Orientation::Vertical,
        ..App::five()
    });
    focus(&mut rt, "photos/next");
    plain(&mut rt, Key::Down);
    rests_on(&mut rt, 1, "B");
    plain(&mut rt, Key::Right);
    rests_on(&mut rt, 1, "B");
    plain(&mut rt, Key::Up);
    rests_on(&mut rt, 0, "A");
    wheel(&mut rt, 0.0, -60.0);
    rests_on(&mut rt, 1, "B");
    focus(&mut rt, "open-1");
    plain(&mut rt, Key::PageDown);
    rests_on(&mut rt, 2, "C");
    plain(&mut rt, Key::PageUp);
    rests_on(&mut rt, 1, "B");
}

#[test]
fn a_viewport_the_app_makes_a_tab_stop_turns_the_page_by_keys_and_keeps_focus() {
    for orientation in [Orientation::Horizontal, Orientation::Vertical] {
        let mut rt = run(App {
            orientation,
            viewport_stop: true,
            ..App::five()
        });
        focus(&mut rt, "photos/viewport");
        for (key, at, slide) in [(Key::End, 4, "E"), (Key::Home, 0, "A")] {
            plain(&mut rt, key);
            rests_on(&mut rt, at, slide);
            heard(&mut rt, &[(at, Reason::Keys)]);
            assert_eq!(focused(&rt), "photos/viewport(ring)");
        }
    }
}

#[test]
fn page_up_in_mid_glide_goes_back_from_the_page_the_glide_goes_to() {
    let mut rt = run(App {
        orientation: Orientation::Vertical,
        ..App::five()
    });
    focus(&mut rt, "caption");
    rt.update(|s, tx| assert!(carousel(s).go(s, 1, tx)));
    frames(&mut rt, 3);
    plain(&mut rt, Key::PageUp);
    rests_on(&mut rt, 0, "A");
    heard(&mut rt, &[(0, Reason::Keys)]);
}

#[test]
fn an_arrow_shows_the_ring_on_a_pressed_control_in_a_slide_that_stays() {
    let mut rt = run(App::seven_by_three().opens_on(1));
    click(&mut rt, "open-5");
    assert_eq!(focused(&rt), "open-5");
    plain(&mut rt, Key::Right);
    rests_on(&mut rt, 2, "EFG");
    assert_eq!(focused(&rt), "open-5(ring)");
}

#[test]
fn an_arrow_past_the_last_page_shows_the_ring_on_a_pressed_control_in_a_slide() {
    let mut rt = run(App::five().opens_on(4));
    click(&mut rt, "open-4");
    assert_eq!(focused(&rt), "open-4");
    plain(&mut rt, Key::Right);
    assert_eq!(page(&rt), 4);
    assert_eq!(focused(&rt), "open-4(ring)");
}
