use rune::rune_json::Value;
use rune::{
    AppHandle, Cx, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, TouchPhase, Tx, WheelEvent,
    col, el, text,
};
use rune_ui_behaviors::ui_behaviors::stick_to_bottom::Options;
use rune_ui_behaviors::{StickToBottom, StickToBottomState, lens};

const FRAME: f64 = 1.0 / 60.0;
const LINE: f32 = 20.0;
const LOG: &str = "build";
const JUMP: &str = "build/jump";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Heard {
    following: bool,
    at_bottom: bool,
    unseen: bool,
}

struct App {
    lines: Vec<String>,
    log: StickToBottomState,
    heard: Vec<Heard>,
    inside: Option<fn() -> El>,
    above: f32,
    touch_clock: f64,
    in_scroll_area: bool,
    tall: bool,
}

fn app(lines: usize, options: Options) -> App {
    App {
        lines: (1..=lines).map(|n| format!("line {n}")).collect(),
        log: StickToBottomState::new(options),
        heard: Vec::new(),
        inside: None,
        above: 24.0,
        touch_clock: 0.0,
        in_scroll_area: false,
        tall: false,
    }
}

fn stick() -> StickToBottom<App> {
    StickToBottom::new(LOG, lens!(App => log)).on_change(|s: &mut App, status, _: &mut Tx| {
        s.heard.push(Heard {
            following: status.following,
            at_bottom: status.at_bottom,
            unseen: status.unseen,
        })
    })
}

fn takes_up_page_up_and_home() -> El {
    el().key("caret")
        .role("button")
        .label("Caret")
        .focusable(true)
        .w_full()
        .h(LINE)
        .on_key(|_: &mut App, ev: &KeyEvent, _: &mut Tx| {
            matches!(ev.key, Key::Up | Key::PageUp | Key::Home)
        })
}

fn button() -> El {
    el().key("retry")
        .role("button")
        .label("Retry")
        .focusable(true)
        .w_full()
        .h(LINE)
}

fn scroller_at_its_end() -> El {
    col()
        .key("inner")
        .w_full()
        .h(80.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(
            col().key("inner/content").child(el().h(160.0)).child(
                el().key("inner/button")
                    .role("button")
                    .label("Inner")
                    .focusable(true)
                    .h(LINE),
            ),
        )
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let lines: Vec<El> = s
        .lines
        .iter()
        .map(|line| text(line.clone()).key(line.clone()).w_full().h(LINE))
        .collect();
    let content = col()
        .w_full()
        .children(lines)
        .children(s.inside.map(|inside| inside()));
    let host = match s.tall {
        true => col().w(300.0).h_full(),
        false => col().w(300.0).h(100.0),
    };
    let parts = stick().view(s, cx, host, content, "Build output", "Jump to latest");
    let page = col()
        .w_full()
        .child(
            el().key("before")
                .role("button")
                .label("Before")
                .focusable(true)
                .h(s.above),
        )
        .child(parts.log)
        .children(parts.jump);
    match s.in_scroll_area {
        true => col()
            .key("area")
            .w_full()
            .h_full()
            .scroll(ScrollSpec::default())
            .child(page.child(el().h(500.0))),
        false => page.h_full(),
    }
}

fn runtime(app: App) -> Runtime<App> {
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

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect
}

fn offset(rt: &Runtime<App>) -> f32 {
    rect(rt, LOG)[1] - rect(rt, "build/content")[1]
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn has(v: &Value, list: &str, item: &str) -> bool {
    v[list]
        .as_array()
        .is_some_and(|items| items.iter().any(|i| i == item))
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[track_caller]
fn check(rt: &mut Runtime<App>, step: &str, at: f32, heard: &[Heard], jump: bool) {
    let off = offset(rt);
    assert!(
        (off - at).abs() < 0.5,
        "{step}: offset {off}, expected {at}"
    );
    assert_eq!(rt.state.heard, heard, "{step}: what the app heard");
    rt.state.heard.clear();
    let tree = rt.accessibility_json();
    let log = find(&tree, LOG).unwrap_or_else(|| panic!("{step}: no log"));
    assert_eq!(log["role"], "log", "{step}");
    assert_eq!(log["name"], "Build output", "{step}");
    assert!(has(log, "states", "live-polite"), "{step}: {log}");
    assert!(has(log, "actions", "focus"), "{step}: a Tab stop");
    match find(&tree, JUMP) {
        Some(button) if jump => {
            assert_eq!(button["role"], "button", "{step}");
            assert_eq!(button["name"], "Jump to latest", "{step}");
        }
        Some(_) => panic!("{step}: the jump button shows at the end"),
        None if jump => panic!("{step}: no jump button away from the end"),
        None => {}
    }
}

fn press(rt: &mut Runtime<App>, key: Key) {
    press_with(rt, key, Mods::default());
}

fn press_with(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    settle(rt);
}

fn wheel(rt: &mut Runtime<App>, dy: f32) {
    let [x, y, w, h] = rect(rt, LOG);
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.wheel_event(WheelEvent::new(0.0, dy).at(x + w / 2.0, y + h / 2.0));
    settle(rt);
}

fn two_finger_touch_pan(rt: &mut Runtime<App>, dy: f32) {
    let [x, y, w, h] = rect(rt, LOG);
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    let mut pan = WheelEvent::new(0.0, dy).at(x + w / 2.0, y + h / 2.0);
    pan.touch = true;
    rt.wheel_event(pan);
    settle(rt);
}

/// A finger dragged `dy` points down the log, then held still before it lifts, so it flings
/// nothing.
fn touch_pan(rt: &mut Runtime<App>, dy: f32) {
    const STEPS: usize = 6;
    let [x, y, w, h] = rect(rt, LOG);
    let (x, from) = (x + w / 2.0, y + h / 2.0 - dy / 2.0);
    let at = |rt: &mut Runtime<App>, phase, y, wait: f64| {
        rt.state.touch_clock += wait;
        let clock = rt.state.touch_clock;
        rt.touch(1, phase, x, y, clock);
        rt.frame(FRAME);
    };
    at(rt, TouchPhase::Started, from, 1.0);
    for step in 1..=STEPS {
        at(
            rt,
            TouchPhase::Moved,
            from + dy * step as f32 / STEPS as f32,
            FRAME,
        );
    }
    at(rt, TouchPhase::Moved, from + dy, 0.5);
    at(rt, TouchPhase::Ended, from + dy, FRAME);
    settle(rt);
}

fn append(rt: &mut Runtime<App>, line: &str) {
    let line = line.to_owned();
    rt.update(move |s, _| s.lines.push(line));
    settle(rt);
}

fn insert_above(rt: &mut Runtime<App>, lines: &[&str]) {
    let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    rt.update(move |s, _| {
        s.lines.splice(0..0, lines);
    });
    settle(rt);
}

fn window_y(rt: &Runtime<App>, key: &str) -> f32 {
    rect(rt, key)[1]
}

/// A scroll of the scroll area around the log that no handler hears, `dy` points toward its top.
fn scroll_the_area(rt: &mut Runtime<App>, dy: f32) {
    let [x, y, w, h] = rect(rt, "area");
    rt.wheel(x + w * 0.95, y + h * 0.75, dy);
}

fn move_log(rt: &mut Runtime<App>, dy: f32) {
    rt.update(move |s, _| s.above += dy);
    settle(rt);
}

const fn heard(following: bool, at_bottom: bool, unseen: bool) -> Heard {
    Heard {
        following,
        at_bottom,
        unseen,
    }
}

const LET_GO_AT_END: Heard = heard(false, true, false);
const AWAY: Heard = heard(false, false, false);
const UNSEEN: Heard = heard(false, false, true);
const FOLLOWING_AWAY: Heard = heard(true, false, false);
const FOLLOWING_UNSEEN: Heard = heard(true, false, true);
const AT_END: Heard = heard(true, true, false);

#[test]
fn new_lines_follow_until_the_wheel_turns_up_and_the_jump_button_brings_them_back() {
    let mut rt = runtime(app(10, Options::default()));
    check(&mut rt, "start", 100.0, &[], false);
    append(&mut rt, "line 11");
    check(&mut rt, "a line at the end follows", 120.0, &[], false);
    wheel(&mut rt, 30.0);
    check(
        &mut rt,
        "the wheel up lets go before its scroll lands",
        90.0,
        &[LET_GO_AT_END, AWAY],
        true,
    );
    append(&mut rt, "line 12");
    check(
        &mut rt,
        "a line below stays below, unseen",
        90.0,
        &[UNSEEN],
        true,
    );
    focus(&mut rt, JUMP);
    press(&mut rt, Key::Enter);
    check(
        &mut rt,
        "Enter on the jump button glides to the end",
        140.0,
        &[FOLLOWING_UNSEEN, AT_END],
        false,
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(LOG),
        "focus goes back to the log"
    );
    append(&mut rt, "line 13");
    check(&mut rt, "it follows again", 160.0, &[], false);
}

#[test]
fn a_touch_pan_up_lets_go_where_it_lands() {
    let mut rt = runtime(app(10, Options::default()));
    touch_pan(&mut rt, 40.0);
    check(&mut rt, "a pan up", 60.0, &[AWAY], true);
    append(&mut rt, "line 11");
    check(&mut rt, "a line below stays below", 60.0, &[UNSEEN], true);
    focus(&mut rt, JUMP);
    press(&mut rt, Key::Text(" ".into()));
    check(
        &mut rt,
        "Space on the jump button glides to the end",
        120.0,
        &[FOLLOWING_UNSEEN, AT_END],
        false,
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(LOG),
        "focus goes back to the log"
    );
}

#[test]
fn a_scroll_back_within_the_threshold_follows_the_next_line_to_the_end() {
    let mut rt = runtime(app(10, Options::default()));
    wheel(&mut rt, 60.0);
    check(&mut rt, "up 60", 40.0, &[LET_GO_AT_END, AWAY], true);
    touch_pan(&mut rt, -50.0);
    check(
        &mut rt,
        "back to 10 points from the end",
        90.0,
        &[AT_END],
        false,
    );
    append(&mut rt, "line 11");
    check(
        &mut rt,
        "the next line pulls it to the end",
        120.0,
        &[],
        false,
    );
}

#[test]
fn lines_above_keep_the_lines_in_view_still_and_only_lines_below_are_unseen() {
    let mut rt = runtime(app(20, Options::default()));
    check(&mut rt, "start", 300.0, &[], false);
    wheel(&mut rt, 100.0);
    check(&mut rt, "up 100", 200.0, &[LET_GO_AT_END, AWAY], true);
    let y = window_y(&rt, "line 11");
    insert_above(&mut rt, &["older 1", "older 2", "older 3"]);
    check(&mut rt, "three older lines above", 260.0, &[], true);
    assert_eq!(window_y(&rt, "line 11"), y, "the line in view stays still");
    rt.update(|s, _| {
        s.lines.drain(0..2);
    });
    settle(&mut rt);
    check(&mut rt, "two lines gone from the top", 220.0, &[], true);
    assert_eq!(window_y(&rt, "line 11"), y);
    rt.update(|s, _| {
        s.lines.remove(0);
        s.lines.push("line 21".into());
        s.lines.push("line 22".into());
    });
    settle(&mut rt);
    check(
        &mut rt,
        "a line gone above while two arrive below",
        200.0,
        &[UNSEEN],
        true,
    );
    assert_eq!(window_y(&rt, "line 11"), y);
    focus(&mut rt, LOG);
    press(&mut rt, Key::End);
    check(
        &mut rt,
        "End scrolls to the end and follows",
        340.0,
        &[AT_END],
        false,
    );
}

#[test]
fn up_page_up_home_and_shift_space_on_the_log_let_go_and_end_follows_again() {
    let mut rt = runtime(app(10, Options::default()));
    focus(&mut rt, LOG);
    check(&mut rt, "focus on the log", 100.0, &[], false);
    press(&mut rt, Key::Up);
    check(&mut rt, "Up", 60.0, &[LET_GO_AT_END, AWAY], true);
    press(&mut rt, Key::End);
    check(&mut rt, "End", 100.0, &[AT_END], false);
    press(&mut rt, Key::PageUp);
    check(&mut rt, "Page Up", 10.0, &[LET_GO_AT_END, AWAY], true);
    press(&mut rt, Key::End);
    check(&mut rt, "End again", 100.0, &[AT_END], false);
    press(&mut rt, Key::Home);
    check(&mut rt, "Home", 0.0, &[LET_GO_AT_END, AWAY], true);
    press(&mut rt, Key::End);
    check(&mut rt, "End a third time", 100.0, &[AT_END], false);
    press_with(
        &mut rt,
        Key::Text(" ".into()),
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    check(&mut rt, "Shift+Space", 10.0, &[LET_GO_AT_END, AWAY], true);
    press(&mut rt, Key::Home);
    check(&mut rt, "Home again", 0.0, &[], true);
    press(&mut rt, Key::Down);
    check(&mut rt, "Down scrolls without following", 40.0, &[], true);
    assert_eq!(focused(&rt).as_deref(), Some(LOG));
}

#[test]
fn a_widget_inside_the_log_that_uses_the_keys_keeps_it_following() {
    let mut app = app(10, Options::default());
    app.inside = Some(takes_up_page_up_and_home);
    let mut rt = runtime(app);
    check(&mut rt, "start", 120.0, &[], false);
    focus(&mut rt, "caret");
    for key in [Key::Up, Key::PageUp, Key::Home] {
        press(&mut rt, key.clone());
        check(
            &mut rt,
            &format!("{key:?} in the widget"),
            120.0,
            &[],
            false,
        );
    }
    append(&mut rt, "line 11");
    check(&mut rt, "still following", 140.0, &[], false);
}

#[test]
fn page_up_from_a_button_inside_the_log_pages_it_and_lets_go() {
    let mut app = app(10, Options::default());
    app.inside = Some(button);
    let mut rt = runtime(app);
    focus(&mut rt, "retry");
    check(&mut rt, "focus on the button", 120.0, &[], false);
    press(&mut rt, Key::Up);
    check(
        &mut rt,
        "Up on the button scrolls nothing",
        120.0,
        &[],
        false,
    );
    press(&mut rt, Key::PageUp);
    check(
        &mut rt,
        "Page Up pages the log",
        30.0,
        &[LET_GO_AT_END, AWAY],
        true,
    );
}

#[test]
fn page_up_in_a_scroller_inside_the_log_pages_only_that_scroller() {
    let mut app = app(10, Options::default());
    app.inside = Some(scroller_at_its_end);
    let mut rt = runtime(app);
    focus(&mut rt, "inner/button");
    check(&mut rt, "focus in the inner scroller", 180.0, &[], false);
    let inner = |rt: &Runtime<App>| window_y(rt, "inner") - window_y(rt, "inner/content");
    assert_eq!(inner(&rt), 100.0);
    press(&mut rt, Key::PageUp);
    assert_eq!(inner(&rt), 28.0, "Page Up pages the inner scroller");
    check(&mut rt, "the log stays where it was", 180.0, &[], false);
    append(&mut rt, "line 11");
    check(&mut rt, "and follows the next line", 200.0, &[], false);
}

#[test]
fn a_two_finger_touch_pan_scrolls_nothing_and_lets_go_of_nothing() {
    let mut rt = runtime(app(10, Options::default()));
    two_finger_touch_pan(&mut rt, 30.0);
    check(&mut rt, "a two-finger pan up", 100.0, &[], false);
    append(&mut rt, "line 11");
    check(&mut rt, "it still follows", 120.0, &[], false);
}

#[test]
fn moving_the_log_in_the_window_scrolls_nothing() {
    let mut rt = runtime(app(10, Options::default()));
    move_log(&mut rt, -20.0);
    check(&mut rt, "the log moved up", 100.0, &[], false);
    move_log(&mut rt, 55.0);
    check(&mut rt, "the log moved down", 100.0, &[], false);
    append(&mut rt, "line 11");
    check(&mut rt, "it still follows", 120.0, &[], false);
    wheel(&mut rt, 45.0);
    check(&mut rt, "up 45", 75.0, &[LET_GO_AT_END, AWAY], true);
    move_log(&mut rt, 30.0);
    check(&mut rt, "the log moved down again", 75.0, &[], true);
    move_log(&mut rt, -60.0);
    check(&mut rt, "and up again", 75.0, &[], true);
    append(&mut rt, "line 12");
    check(&mut rt, "a line below stays below", 75.0, &[UNSEEN], true);
}

#[test]
fn release_lets_go_at_the_end_and_the_lines_in_view_then_keep_their_place() {
    let mut rt = runtime(app(10, Options::default()));
    rt.update(|s, tx| stick().release(s, tx));
    settle(&mut rt);
    check(&mut rt, "release", 100.0, &[LET_GO_AT_END], false);
    rt.update(|s, _| s.lines.extend(["line 11".into(), "line 12".into()]));
    settle(&mut rt);
    check(
        &mut rt,
        "two lines below are unseen",
        100.0,
        &[UNSEEN],
        true,
    );
    insert_above(&mut rt, &["older 1", "older 2"]);
    check(&mut rt, "two older lines above", 140.0, &[], true);
}

#[test]
fn a_log_that_starts_released_opens_at_the_top_and_prepend_keeps_it_there() {
    let mut rt = runtime(app(
        10,
        Options {
            initial: false,
            ..Options::default()
        },
    ));
    check(&mut rt, "start", 0.0, &[AWAY], true);
    rt.update(|s, _| {
        stick().prepend(s);
        s.lines
            .splice(0..0, ["older 1".into(), "older 2".into(), "older 3".into()]);
    });
    settle(&mut rt);
    check(&mut rt, "three older lines with prepend", 60.0, &[], true);
    assert_eq!(window_y(&rt, "line 1"), rect(&rt, LOG)[1]);
    rt.update(|s, tx| stick().scroll_to_bottom(s, tx));
    settle(&mut rt);
    check(
        &mut rt,
        "scroll_to_bottom",
        160.0,
        &[FOLLOWING_AWAY, AT_END],
        false,
    );
}

#[test]
fn a_scroll_area_scrolling_around_the_log_while_up_reaches_a_button_inside_keeps_it_following() {
    let mut app = app(20, Options::default());
    app.in_scroll_area = true;
    app.inside = Some(button);
    let mut rt = runtime(app);
    rt.update(|_, tx| tx.scroll_to_y("area", 75.0));
    settle(&mut rt);
    focus(&mut rt, "retry");
    check(&mut rt, "focus on the button", 320.0, &[], false);
    let top = window_y(&rt, LOG);
    scroll_the_area(&mut rt, 35.0);
    rt.key(KeyEvent {
        key: Key::Up,
        mods: Mods::default(),
    });
    settle(&mut rt);
    assert_eq!(window_y(&rt, LOG), top + 35.0, "the area scrolled");
    check(
        &mut rt,
        "Up on the button as the area scrolls",
        320.0,
        &[],
        false,
    );
    append(&mut rt, "line 21");
    check(&mut rt, "it still follows", 340.0, &[], false);
}

#[test]
fn page_up_while_the_scroll_area_around_moves_the_log_the_other_way_lets_go() {
    let mut app = app(20, Options::default());
    app.in_scroll_area = true;
    let mut rt = runtime(app);
    focus(&mut rt, LOG);
    check(&mut rt, "focus on the log", 300.0, &[], false);
    let (top, content) = (window_y(&rt, LOG), window_y(&rt, "build/content"));
    scroll_the_area(&mut rt, -90.0);
    rt.key(KeyEvent {
        key: Key::PageUp,
        mods: Mods::default(),
    });
    settle(&mut rt);
    assert_eq!(window_y(&rt, LOG), top - 90.0, "the area scrolled");
    assert_eq!(
        window_y(&rt, "build/content"),
        content,
        "the lines stay put in the window"
    );
    check(&mut rt, "Page Up", 210.0, &[LET_GO_AT_END, AWAY], true);
    append(&mut rt, "line 21");
    check(&mut rt, "a line below stays below", 210.0, &[UNSEEN], true);
}

#[test]
fn shift_space_then_end_in_one_frame_keeps_following() {
    let mut rt = runtime(app(20, Options::default()));
    focus(&mut rt, LOG);
    for (key, shift) in [(Key::Text(" ".into()), true), (Key::End, false)] {
        rt.key(KeyEvent {
            key,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        });
    }
    settle(&mut rt);
    check(&mut rt, "Shift+Space then End", 300.0, &[], false);
    append(&mut rt, "line 21");
    check(&mut rt, "a line follows", 320.0, &[], false);
    append(&mut rt, "line 22");
    check(&mut rt, "and another", 340.0, &[], false);
}

#[test]
fn a_one_point_scroll_to_the_end_after_lines_go_above_follows_again() {
    let mut rt = runtime(app(
        20,
        Options {
            threshold: 0.0,
            ..Options::default()
        },
    ));
    wheel(&mut rt, 1.0);
    check(&mut rt, "up 1", 299.0, &[LET_GO_AT_END, AWAY], true);
    rt.update(|s, _| {
        s.lines.remove(0);
    });
    settle(&mut rt);
    check(&mut rt, "a line gone from the top", 279.0, &[], true);
    let [x, y, w, h] = rect(&rt, LOG);
    rt.wheel_event(
        WheelEvent::new(0.0, -1.0)
            .at(x + w / 2.0, y + h / 2.0)
            .precise(true),
    );
    settle(&mut rt);
    check(&mut rt, "down 1 to the end", 280.0, &[AT_END], false);
    append(&mut rt, "line 21");
    check(&mut rt, "the next line follows", 300.0, &[], false);
}

#[test]
fn a_taller_log_that_shows_its_end_keeps_a_released_log_released() {
    let mut app = app(
        40,
        Options {
            threshold: 0.0,
            ..Options::default()
        },
    );
    app.tall = true;
    let mut rt = runtime(app);
    wheel(&mut rt, 70.0);
    check(&mut rt, "up 70", 430.0, &[LET_GO_AT_END, AWAY], true);
    rt.set_viewport((400.0, 400.0), 1.0);
    settle(&mut rt);
    check(
        &mut rt,
        "the window grows and the log with it, to its end",
        400.0,
        &[LET_GO_AT_END],
        false,
    );
    append(&mut rt, "line 41");
    check(&mut rt, "a line below stays below", 400.0, &[UNSEEN], true);
}

#[test]
fn up_on_a_button_inside_the_log_leaves_a_later_touch_pan_to_be_judged_on_its_own() {
    let mut app = app(20, Options::default());
    app.inside = Some(button);
    let mut rt = runtime(app);
    focus(&mut rt, "retry");
    check(&mut rt, "focus on the button", 320.0, &[], false);
    press(&mut rt, Key::Up);
    check(
        &mut rt,
        "Up on the button scrolls nothing",
        320.0,
        &[],
        false,
    );
    let [x, y, _, h] = rect(&rt, LOG);
    let (x, y) = (x + 80.0, y + h / 3.0);
    rt.touch(1, TouchPhase::Started, x, y, 1.0);
    rt.touch(1, TouchPhase::Moved, x, y + 12.0, 1.02);
    rt.touch(1, TouchPhase::Moved, x, y + 13.0, 1.04);
    rt.update(|s, _| s.lines.push("line 21".into()));
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Cancelled, x, y + 13.0, 1.2);
    settle(&mut rt);
    check(
        &mut rt,
        "a later pan of 13 as a line arrives, within the threshold, follows it",
        340.0,
        &[],
        false,
    );
}

#[test]
fn a_host_can_prepare_the_log_state_on_another_thread_and_hand_it_to_rune() {
    fn send_and_sync<T: Send + Sync>() {}
    /// Rune's `AppHandle::update` takes only a `Send` closure.
    fn hand_over(handle: &AppHandle<Option<StickToBottomState>>, log: StickToBottomState) {
        handle.update(move |state, _| *state = Some(log));
    }
    send_and_sync::<StickToBottomState>();
    let _ = hand_over;
    let log = std::thread::spawn(StickToBottomState::default)
        .join()
        .expect("the thread prepares the state");
    assert!(log.status().following);
}
