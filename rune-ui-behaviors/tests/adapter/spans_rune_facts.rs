use crate::common;

use common::drive::{FRAME, center, focus, focused, plain, rect};
use rune::{
    Cx, Drag, El, Env, Key, KeyEvent, Phase, Runtime, ScrollSpec, TouchPhase, Tx, col, el, row,
};

#[derive(Default)]
struct Rig {
    log: Vec<String>,
    at: f32,
    gone: bool,
    moved: bool,
    grip_focuses: bool,
}

fn phase(d: &Drag) -> &'static str {
    match d.phase {
        Phase::Down => "down",
        Phase::Move => "move",
        Phase::Up if d.cancelled() => "cancelled",
        Phase::Up => "up",
    }
}

fn stop(key: &'static str) -> El {
    el().key(key).focusable(true).size(10.0, 10.0)
}

fn view(s: &Rig, cx: &mut Cx<Rig>) -> El {
    let grip = el()
        .key("span/end")
        .a11y_hidden()
        .absolute(0.0, 34.0)
        .size(40.0, 12.0)
        .on_drag(|s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
            s.log.push(format!("grip {} {} {}", phase(d), d.x, d.y));
            if s.grip_focuses && d.phase == Phase::Down {
                tx.focus("span", false);
            }
        });
    let top = cx.layout("frame").map_or(f32::NAN, |[_, y, ..]| y) + s.at;
    let span = el()
        .key("span")
        .role("group")
        .label("Gym")
        .focusable(true)
        .focus_return("span")
        .instant_changes()
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("key {:?}", ev.key));
            false
        })
        .absolute(0.0, s.at)
        .size(40.0, 40.0)
        .on_drag(move |s: &mut Rig, d: &mut Drag, _: &mut Tx| {
            s.log.push(format!(
                "span {} {} {} at {}",
                phase(d),
                d.x,
                d.y,
                top + d.y
            ));
            if d.phase == Phase::Move {
                s.at += 30.0;
            }
        })
        .child(grip);
    let locked = el()
        .key("locked")
        .role("group")
        .label("Board")
        .focusable(true)
        .aria_disabled(true)
        .absolute(50.0, 40.0)
        .size(40.0, 40.0);
    let frame = el()
        .key("frame")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .a11y_hidden();
    let mut track = el()
        .size(100.0, 300.0)
        .preserve_focus_on_press(true)
        .on_drag(|s: &mut Rig, d: &mut Drag, _: &mut Tx| {
            s.log.push(format!("track {} {} {}", phase(d), d.x, d.y));
        })
        .child(frame);
    let mut other = el().size(100.0, 300.0);
    match (s.gone, s.moved) {
        (true, _) => {}
        (false, false) => track = track.child(span),
        (false, true) => other = other.child(span),
    }
    let board = col()
        .key("board")
        .size(120.0, 200.0)
        .scroll(ScrollSpec::default())
        .child(el().size(100.0, 20.0))
        .child(track.child(locked))
        .child(other);
    row()
        .child(stop("before"))
        .child(board)
        .child(stop("after"))
}

fn run() -> Runtime<Rig> {
    let mut rt = Runtime::new(Rig::default(), view, (400.0, 400.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn take(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn press(rt: &mut Runtime<Rig>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
}

fn release(rt: &mut Runtime<Rig>, x: f32, y: f32) {
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

#[test]
fn a_press_on_an_unfocusable_grip_in_a_track_that_keeps_focus_moves_none_unless_its_handler_does() {
    for grip_focuses in [false, true] {
        let mut rt = run();
        rt.state.grip_focuses = grip_focuses;
        focus(&mut rt, "before");
        let [x, y, ..] = rect(&rt, "span/end");
        press(&mut rt, x + 5.0, y + 5.0);
        let expected = if grip_focuses { "span" } else { "before" };
        assert_eq!(focused(&rt), expected);
        release(&mut rt, x + 5.0, y + 5.0);
        assert_eq!(take(&mut rt), ["grip down 5 5", "grip up 5 5"]);
    }
}

#[test]
fn a_press_on_a_focusable_child_with_no_drag_handler_focuses_it_and_drags_nothing() {
    let mut rt = run();
    focus(&mut rt, "before");
    let [x, y, ..] = rect(&rt, "locked");
    press(&mut rt, x + 5.0, y + 5.0);
    rt.pointer_move(x + 40.0, y + 5.0);
    rt.frame(FRAME);
    release(&mut rt, x + 40.0, y + 5.0);
    assert_eq!(take(&mut rt), Vec::<String>::new());
    assert_eq!(focused(&rt), "locked");
}

#[test]
fn a_press_on_a_track_that_keeps_focus_on_press_leaves_focus_where_it_was_without_the_ring() {
    let mut rt = run();
    focus(&mut rt, "before");
    let [x, y, ..] = rect(&rt, "frame");
    press(&mut rt, x + 80.0, y + 120.0);
    release(&mut rt, x + 80.0, y + 120.0);
    assert_eq!(focused(&rt), "before");
    assert_eq!(take(&mut rt), ["track down 80 120", "track up 80 120"]);
}

#[test]
fn a_sample_is_local_to_where_layout_puts_the_dragged_element_after_it_moves_and_scrolls() {
    let mut rt = run();
    rt.update(|_, tx| tx.scroll_to_instant("board", 0.0, 15.0));
    rt.frame(FRAME);
    let [x, y, ..] = rect(&rt, "span");
    press(&mut rt, x + 10.0, y + 10.0);
    rt.pointer_move(x + 10.0, y + 20.0);
    rt.frame(FRAME);
    assert_eq!(rect(&rt, "span")[1], y + 30.0);
    rt.pointer_move(x + 10.0, y + 25.0);
    rt.pointer_up(x + 10.0, y + 25.0);
    rt.frame(FRAME);
    let laid_out = |window_y: f32| window_y + 15.0;
    assert_eq!(
        take(&mut rt),
        [
            format!("span down 10 10 at {}", laid_out(y + 10.0)),
            format!("span move 10 20 at {}", laid_out(y + 20.0)),
            format!("span move 10 -5 at {}", laid_out(y + 25.0)),
            format!("span up 10 -5 at {}", laid_out(y + 25.0)),
        ]
    );
}

fn heard(rt: &mut Runtime<Rig>) -> Vec<String> {
    let words = |line: &String| line.split(' ').take(2).collect::<Vec<_>>().join(" ");
    take(rt).iter().map(words).collect()
}

fn press_and_drag_the_span(rt: &mut Runtime<Rig>) -> (f32, f32) {
    let [x, y, ..] = rect(rt, "span");
    press(rt, x + 10.0, y + 10.0);
    rt.pointer_move(x + 10.0, y + 20.0);
    rt.frame(FRAME);
    (x + 10.0, y + 20.0)
}

#[test]
fn escape_while_rune_holds_a_drag_cancels_it_and_reaches_no_key_handler() {
    let mut rt = run();
    let (x, y) = press_and_drag_the_span(&mut rt);
    assert_eq!(focused(&rt), "span");
    plain(&mut rt, Key::Escape);
    assert!(!rt.pressing());
    release(&mut rt, x, y);
    plain(&mut rt, Key::Escape);
    let expected = ["span down", "span move", "span cancelled", "key Escape"];
    assert_eq!(heard(&mut rt), expected);
}

#[test]
fn a_touch_on_a_focusable_element_cancels_a_held_mouse_drag_and_escape_reaches_the_keys() {
    let mut rt = run();
    press_and_drag_the_span(&mut rt);
    let (x, y) = center(&rt, "after");
    rt.touch(1, TouchPhase::Started, x, y, 0.1);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, x, y, 0.12);
    rt.frame(FRAME);
    release(&mut rt, x, y);
    assert!(!rt.pressing());
    assert_eq!(focused(&rt), "after");
    focus(&mut rt, "span");
    plain(&mut rt, Key::Escape);
    let expected = ["span down", "span move", "span cancelled", "key Escape"];
    assert_eq!(heard(&mut rt), expected);
}

#[test]
fn focus_on_an_element_whose_focus_return_names_itself_falls_to_the_next_tab_stop_when_it_leaves() {
    let mut rt = run();
    focus(&mut rt, "span");
    rt.update(|s: &mut Rig, _| s.gone = true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "locked(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn focus_stays_on_a_keyed_element_that_moves_into_another_unkeyed_parent() {
    let mut rt = run();
    focus(&mut rt, "span");
    let [_, top, ..] = rect(&rt, "span");
    rt.update(|s: &mut Rig, _| s.moved = true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rect(&rt, "span")[1] - top, 300.0);
    assert_eq!(focused(&rt), "span(ring)");
}
