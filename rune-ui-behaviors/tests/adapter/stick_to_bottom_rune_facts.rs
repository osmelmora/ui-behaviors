use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::rune_json::Value;
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, Runtime, ScrollPos, ScrollSource, ScrollSpec, Tx, WheelEvent,
    col, el,
};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct App {
    rows: Vec<String>,
    stick: bool,
    button_inside: bool,
    scroller_inside: bool,
    above: f32,
    wheels: Vec<f32>,
    keys: Vec<Key>,
    reports: Vec<[f32; 4]>,
    reported: Vec<&'static str>,
    jump_on_report: Option<f32>,
    ancestor: bool,
    tall: bool,
    told_first: Rc<Cell<usize>>,
    told: Rc<RefCell<Vec<(f32, ScrollSource)>>>,
    told_at_report: Vec<(&'static str, Option<(f32, ScrollSource)>)>,
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let rows: Vec<El> = s
        .rows
        .iter()
        .map(|r| el().key(r.clone()).w_full().h(20.0))
        .collect();
    let button = el()
        .key("button")
        .role("button")
        .label("Button")
        .focusable(true)
        .w_full()
        .h(20.0);
    let scroller = col()
        .key("inner")
        .w_full()
        .h(80.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(
            col()
                .key("inner-content")
                .child(el().h(160.0))
                .child(el().key("inner-button").focusable(true).h(20.0)),
        );
    let content = col()
        .key("content")
        .w_full()
        .instant_changes()
        .children(rows)
        .children(s.button_inside.then_some(button))
        .children(s.scroller_inside.then_some(scroller))
        .on_layout_tx(|s: &mut App, rect, tx: &mut Tx| {
            s.reports.push(rect);
            s.reported.push("content");
            let told = s.told.borrow().last().copied();
            s.told_at_report.push(("content", told));
            if let Some(y) = s.jump_on_report.take() {
                tx.scroll_to_y("log", y);
            }
        });
    let log = col()
        .key("log")
        .role("log")
        .label("Log")
        .w(300.0)
        .h(if s.tall { 200.0 } else { 100.0 })
        .focusable(true)
        .scroll(ScrollSpec {
            stick_bottom: s.stick,
        })
        .scroll_anchor()
        .on_layout(|s: &mut App, _| {
            s.reported.push("log");
            let told = s.told.borrow().last().copied();
            s.told_at_report.push(("log", told));
        })
        .on_wheel(|s: &mut App, ev: WheelEvent, _: &mut Tx| {
            s.wheels.push(ev.dy);
            false
        })
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.keys.push(ev.key.clone());
            false
        })
        .on_scroll_offset({
            let first = s.told_first.clone();
            move |_| first.set(first.get() + 1)
        })
        .chain_scroll_offset({
            let told = s.told.clone();
            move |at: ScrollPos| told.borrow_mut().push((at.offset[1], at.source))
        })
        .child(content);
    let page = col().w_full().child(el().h(s.above)).child(log);
    if s.ancestor {
        col()
            .key("ancestor")
            .w_full()
            .h_full()
            .scroll(ScrollSpec::default())
            .child(page.child(el().h(500.0)))
    } else {
        page.h_full()
    }
}

fn runtime(rows: usize, stick: bool) -> Runtime<App> {
    start(App {
        rows: (0..rows).map(|i| format!("r{i}")).collect(),
        stick,
        above: 10.0,
        ..App::default()
    })
}

fn start(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..60 {
        rt.frame(FRAME);
    }
}

fn y(rt: &Runtime<App>, key: &str) -> f32 {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .rect[1]
}

fn offset(rt: &Runtime<App>) -> f32 {
    y(rt, "log") - y(rt, "content")
}

fn update(rt: &mut Runtime<App>, f: impl FnOnce(&mut App, &mut Tx) + 'static) {
    rt.update(f);
    settle(rt);
}

fn press(rt: &mut Runtime<App>, key: Key) {
    press_with(rt, key, Mods::default());
}

fn press_with(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

const SHIFT: Mods = Mods {
    shift: true,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};

#[test]
fn a_stick_bottom_viewport_opens_at_its_end_and_follows_rows_added_there() {
    let mut rt = runtime(10, true);
    assert_eq!(offset(&rt), 100.0);
    update(&mut rt, |s, _| s.rows.push("new".into()));
    assert_eq!(offset(&rt), 120.0);
    let rt = runtime(10, false);
    assert_eq!(offset(&rt), 0.0, "without stick_bottom it opens at its top");
}

#[test]
fn on_wheel_hears_a_wheel_event_first_and_the_viewport_still_scrolls_when_it_declines() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel_event(WheelEvent::new(0.0, 30.0).at(150.0, 60.0));
    settle(&mut rt);
    assert_eq!(rt.state.wheels, [30.0], "positive dy turns toward the top");
    assert_eq!(offset(&rt), 70.0);
    update(&mut rt, |s, _| s.rows.push("new".into()));
    assert_eq!(offset(&rt), 70.0, "off its end it follows nothing");
}

#[test]
fn a_two_finger_touch_pan_reaches_on_wheel_and_scrolls_nothing() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    let mut pan = WheelEvent::new(0.0, 30.0).at(150.0, 60.0);
    pan.touch = true;
    rt.wheel_event(pan);
    settle(&mut rt);
    assert_eq!(rt.state.wheels, [30.0]);
    assert_eq!(offset(&rt), 100.0);
}

#[test]
fn a_delta_sent_with_runtime_wheel_reaches_no_wheel_handler() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel(150.0, 60.0, 30.0);
    settle(&mut rt);
    assert_eq!(rt.state.wheels, Vec::<f32>::new());
    assert_eq!(offset(&rt), 70.0);
}

#[test]
fn the_content_reports_its_rect_after_scrolling_and_a_scroll_asked_for_there_lands() {
    let mut rt = runtime(10, true);
    assert_eq!(rt.state.reports.last(), Some(&[0.0, -90.0, 300.0, 200.0]));
    rt.pointer_move(150.0, 60.0);
    rt.wheel(150.0, 60.0, 30.0);
    settle(&mut rt);
    assert_eq!(rt.state.reports.last(), Some(&[0.0, -60.0, 300.0, 200.0]));
    update(&mut rt, |s, _| {
        s.jump_on_report = Some(15.0);
        s.rows.push("new".into());
    });
    assert_eq!(rt.state.reports.last(), Some(&[0.0, -5.0, 300.0, 220.0]));
    assert_eq!(offset(&rt), 15.0);
}

#[test]
fn a_viewport_that_moves_in_the_window_reports_before_its_content_in_the_same_frame() {
    let mut rt = runtime(10, true);
    rt.state.reported.clear();
    for above in [65.0, 30.0] {
        rt.update(move |s, _| s.above = above);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(rt.state.reported, ["log", "content"], "to {above}");
        rt.state.reported.clear();
        settle(&mut rt);
        assert_eq!(rt.state.reported, Vec::<&str>::new());
        assert_eq!(offset(&rt), 100.0);
    }
}

#[test]
fn rows_inserted_or_removed_above_keep_the_rows_in_view_still_in_one_frame() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel(150.0, 60.0, 50.0);
    settle(&mut rt);
    assert_eq!(offset(&rt), 50.0);
    let reports = rt.state.reports.len();
    let before = y(&rt, "r3");
    update(&mut rt, |s, _| s.rows.insert(0, "older".into()));
    assert_eq!(offset(&rt), 70.0);
    assert_eq!(y(&rt, "r3"), before);
    assert_eq!(
        rt.state.reports.len(),
        reports + 1,
        "one report for the move"
    );
    update(&mut rt, |s, _| {
        s.rows.drain(0..2);
    });
    assert_eq!(offset(&rt), 30.0);
    assert_eq!(y(&rt, "r3"), before);
}

#[test]
fn at_its_very_top_a_viewport_anchors_nothing() {
    let mut rt = runtime(10, false);
    update(&mut rt, |s, _| s.rows.insert(0, "older".into()));
    assert_eq!(offset(&rt), 0.0);
    assert_eq!(
        y(&rt, "r0"),
        30.0,
        "the first row moved down by the new one"
    );
}

/// Rune `272a23c` anchored nothing there until a jump moved the viewport, which
/// `StickToBottom::release` still makes.
#[test]
fn a_viewport_on_its_end_anchors_once_stick_bottom_goes_and_after_a_jump() {
    let mut rt = runtime(10, true);
    update(&mut rt, |s, _| s.stick = false);
    update(&mut rt, |s, _| s.rows.push("new".into()));
    assert_eq!(offset(&rt), 100.0, "it no longer follows");
    update(&mut rt, |s, _| s.rows.insert(0, "older".into()));
    assert_eq!(offset(&rt), 120.0, "it anchors");
    update(&mut rt, |_, tx| tx.scroll_to_y("log", 100.0));
    update(&mut rt, |s, _| s.rows.insert(0, "oldest".into()));
    assert_eq!(
        offset(&rt),
        120.0,
        "a jump to where it stands lets it anchor"
    );
}

#[test]
fn scroll_to_bottom_glides_to_the_end_and_follows_again() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel(150.0, 60.0, 60.0);
    settle(&mut rt);
    rt.update(|_, tx| tx.scroll_to_bottom("log"));
    rt.frame(FRAME);
    let early = offset(&rt);
    assert!(early > 40.0 && early < 100.0, "on its way: {early}");
    settle(&mut rt);
    assert_eq!(offset(&rt), 100.0);
    update(&mut rt, |s, _| s.rows.push("new".into()));
    assert_eq!(offset(&rt), 120.0);
}

#[test]
fn a_focused_viewport_scrolls_by_up_page_up_home_and_end_its_on_key_declines() {
    let mut rt = runtime(10, true);
    update(&mut rt, |_, tx| tx.focus("log", true));
    for (key, at) in [
        (Key::Up, 60.0),
        (Key::End, 100.0),
        (Key::PageUp, 10.0),
        (Key::Home, 0.0),
        (Key::Down, 40.0),
    ] {
        press(&mut rt, key.clone());
        assert_eq!(offset(&rt), at, "{key:?}");
    }
    assert_eq!(
        rt.state.keys,
        [Key::Up, Key::End, Key::PageUp, Key::Home, Key::Down]
    );
    press(&mut rt, Key::End);
    press_with(&mut rt, Key::Text(" ".into()), SHIFT);
    assert_eq!(offset(&rt), 10.0, "Shift+Space pages it up");
    press_with(&mut rt, Key::Up, SHIFT);
    assert_eq!(offset(&rt), 10.0, "Shift+Up scrolls nothing");
}

#[test]
fn a_key_that_pages_the_viewport_is_told_as_a_hands_in_its_frame_and_reported_a_frame_later() {
    let mut rt = runtime(10, true);
    update(&mut rt, |_, tx| tx.focus("log", true));
    rt.state.told_at_report.clear();
    rt.key(KeyEvent {
        key: Key::PageUp,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(
        rt.state.told.borrow().last(),
        Some(&(10.0, ScrollSource::Direct))
    );
    assert_eq!(rt.state.reports.last(), Some(&[0.0, -90.0, 300.0, 200.0]));
    rt.frame(FRAME);
    assert_eq!(
        rt.state.reports.last(),
        Some(&[0.0, 0.0, 300.0, 200.0]),
        "reported a frame later"
    );
    assert_eq!(
        rt.state.told_at_report,
        [("content", Some((10.0, ScrollSource::Direct)))],
        "told before the report"
    );
}

#[test]
fn page_up_from_inside_a_scroller_inside_the_viewport_pages_only_that_scroller() {
    let mut rt = runtime(10, true);
    update(&mut rt, |s, _| s.scroller_inside = true);
    update(&mut rt, |_, tx| tx.focus("inner-button", true));
    assert_eq!(offset(&rt), 180.0);
    rt.state.told.borrow_mut().clear();
    let inner = |rt: &Runtime<App>| y(rt, "inner") - y(rt, "inner-content");
    assert_eq!(inner(&rt), 100.0);
    press(&mut rt, Key::PageUp);
    assert_eq!(inner(&rt), 28.0);
    assert_eq!(offset(&rt), 180.0);
    assert_eq!(rt.state.keys, [Key::PageUp], "it still reaches on_key");
    assert!(
        rt.state.told.borrow().iter().all(|&(at, _)| at == 180.0),
        "its observer hears no move of its own"
    );
}

#[test]
fn from_a_button_inside_up_scrolls_nothing_and_page_up_pages_the_viewport() {
    let mut rt = runtime(10, true);
    update(&mut rt, |s, _| s.button_inside = true);
    assert_eq!(offset(&rt), 120.0);
    update(&mut rt, |_, tx| tx.focus("button", true));
    press(&mut rt, Key::Up);
    assert_eq!(offset(&rt), 120.0);
    press(&mut rt, Key::PageUp);
    assert_eq!(offset(&rt), 30.0);
    assert_eq!(
        rt.state.keys,
        [Key::Up, Key::PageUp],
        "both reach its on_key"
    );
}

#[test]
fn an_observer_chained_after_on_scroll_offset_runs_with_it() {
    let rt = runtime(10, true);
    assert!(rt.state.told_first.get() > 0);
    assert_eq!(
        rt.state.told.borrow().len(),
        rt.state.told_first.get(),
        "the chained one hears every call the first one does"
    );
    assert_eq!(rt.state.told.borrow().last().map(|t| t.0), Some(100.0));
}

#[test]
fn an_ancestors_scroll_moves_the_viewport_in_the_window_and_tells_its_observer_no_move() {
    let mut rt = start(App {
        rows: (0..10).map(|i| format!("r{i}")).collect(),
        stick: true,
        above: 10.0,
        ancestor: true,
        ..App::default()
    });
    let top = y(&rt, "log");
    rt.state.told.borrow_mut().clear();
    update(&mut rt, |_, tx| tx.scroll_to_y("ancestor", 40.0));
    assert_eq!(y(&rt, "log"), top - 40.0);
    assert_eq!(offset(&rt), 100.0);
    assert!(
        rt.state.told.borrow().iter().all(|&(at, _)| at == 100.0),
        "{:?}",
        rt.state.told.borrow()
    );
}

#[test]
fn a_wheel_and_a_scroll_no_handler_hears_are_told_as_a_hands() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel_event(WheelEvent::new(0.0, 30.0).at(150.0, 60.0));
    settle(&mut rt);
    assert!(
        rt.state
            .told
            .borrow()
            .contains(&(70.0, ScrollSource::Direct))
    );
    rt.wheel(150.0, 60.0, -10.0);
    settle(&mut rt);
    assert!(
        rt.state
            .told
            .borrow()
            .contains(&(80.0, ScrollSource::Direct))
    );
}

#[test]
fn the_anchor_is_told_as_programmatic_as_a_jump_is_and_a_frame_after_the_content_reports_it() {
    let mut rt = runtime(10, true);
    rt.pointer_move(150.0, 60.0);
    rt.wheel(150.0, 60.0, 50.0);
    settle(&mut rt);
    assert_eq!(offset(&rt), 50.0);
    rt.state.told_at_report.clear();
    update(&mut rt, |s, _| s.rows.insert(0, "older".into()));
    assert_eq!(offset(&rt), 70.0);
    assert_eq!(
        rt.state.told_at_report[0],
        ("content", Some((50.0, ScrollSource::None))),
        "the content reports the anchored rect while the observer holds the old offset"
    );
    assert_eq!(rt.state.reports[rt.state.reports.len() - 1][1], -60.0);
    assert!(
        rt.state
            .told
            .borrow()
            .contains(&(70.0, ScrollSource::Programmatic))
    );
    update(&mut rt, |_, tx| tx.scroll_to_y("log", 30.0));
    assert!(
        rt.state
            .told
            .borrow()
            .contains(&(30.0, ScrollSource::Programmatic))
    );
}

#[test]
fn a_viewport_grown_past_its_end_is_told_the_clamped_offset_before_it_reports_its_height() {
    let mut rt = runtime(20, false);
    update(&mut rt, |_, tx| tx.scroll_to_y("log", 280.0));
    rt.state.told_at_report.clear();
    update(&mut rt, |s, _| s.tall = true);
    assert_eq!(offset(&rt), 200.0);
    assert_eq!(
        rt.state.told_at_report[0],
        ("log", Some((200.0, ScrollSource::Programmatic)))
    );
}

#[test]
fn a_log_reads_as_a_polite_live_region() {
    fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let rt = runtime(10, true);
    let tree = rt.accessibility_json();
    let log = find(&tree, "log").expect("the log");
    assert_eq!(log["role"], "log");
    assert_eq!(log["name"], "Log");
    let states = log["states"].as_array().expect("states");
    assert!(states.iter().any(|s| s == "live-polite"), "{states:?}");
}
