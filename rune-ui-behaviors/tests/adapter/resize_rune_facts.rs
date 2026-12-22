use crate::common;

use common::drive::{FRAME, focus, focused, node, rect};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{
    Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, PhysicalInput, Runtime, ScrollSpec, Tx, col, el,
};

#[derive(Default)]
struct Rig {
    log: Vec<(&'static str, Phase, bool, bool)>,
}

fn logged(who: &'static str) -> impl Fn(&mut Rig, &mut Drag, &mut Tx) + 'static {
    move |s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
        s.log.push((who, d.phase, d.cancelled(), tx.mods().shift));
    }
}

fn view(_: &Rig, _: &mut Cx<Rig>) -> El {
    let handle = el()
        .key("handle")
        .role("button")
        .label("Resize bottom right")
        .focusable(true)
        .absolute(94.0, 54.0)
        .size(12.0, 12.0)
        .on_drag(logged("handle"));
    let boxed = el()
        .key("box")
        .role("group")
        .label("Frame")
        .absolute(20.0, 20.0)
        .size(80.0, 40.0)
        .on_drag(logged("box"))
        .child(handle);
    col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(el().key("area").size(300.0, 200.0).child(boxed))
}

fn run() -> Runtime<Rig> {
    let mut rt = Runtime::new(Rig::default(), view, (300.0, 220.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn press_and_drag<S: 'static>(rt: &mut Runtime<S>, at: (f32, f32)) {
    rt.pointer_move(at.0, at.1);
    rt.pointer_down(at.0, at.1);
    rt.frame(FRAME);
    rt.pointer_move(at.0 + 20.0, at.1 + 10.0);
    rt.frame(FRAME);
    rt.pointer_up(at.0 + 20.0, at.1 + 10.0);
    rt.frame(FRAME);
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn down(who: &'static str, shift: bool) -> [(&'static str, Phase, bool, bool); 3] {
    [
        (who, Phase::Down, false, shift),
        (who, Phase::Move, false, shift),
        (who, Phase::Up, false, shift),
    ]
}

#[test]
fn a_press_on_a_handle_in_a_draggable_box_drags_only_the_handle_and_focuses_it_without_a_ring() {
    let mut rt = run();
    focus(&mut rt, "before");
    let [x, y, w, h] = rect(&rt, "handle");
    press_and_drag(&mut rt, (x + w / 2.0, y + h / 2.0));
    assert_eq!(rt.state.log, down("handle", false));
    assert_eq!(focused(&rt), "handle");
}

#[test]
fn a_handle_takes_presses_on_its_part_outside_its_box() {
    let mut rt = run();
    let [bx, by, bw, bh] = rect(&rt, "box");
    let [x, y, w, h] = rect(&rt, "handle");
    let outside = (x + w - 1.0, y + h - 1.0);
    assert!(outside.0 > bx + bw && outside.1 > by + bh);
    press_and_drag(&mut rt, outside);
    assert_eq!(rt.state.log, down("handle", false));
}

#[test]
fn a_press_on_a_box_that_takes_no_focus_clears_focus_as_a_browser_press_does() {
    let mut rt = run();
    focus(&mut rt, "handle");
    let [bx, by, _, _] = rect(&rt, "box");
    press_and_drag(&mut rt, (bx + 10.0, by + 10.0));
    assert_eq!(rt.state.log, down("box", false));
    assert_eq!(focused(&rt), "");
}

#[test]
fn a_drag_handler_reads_shift_held_during_the_drag() {
    let mut rt = run();
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rt.physical_input(PhysicalInput::Modifiers(shift));
    let [bx, by, _, _] = rect(&rt, "box");
    press_and_drag(&mut rt, (bx + 10.0, by + 10.0));
    assert_eq!(rt.state.log, down("box", true));
}

#[test]
fn a_focusable_button_with_no_press_offers_focus_and_no_click() {
    let mut rt = run();
    let handle = node(&rt, "handle");
    assert_eq!(handle["role"], "button");
    assert_eq!(actions(&handle), ["focus"]);
    assert!(!rt.accessibility_action("handle", Action::Click, None));
}

#[derive(Default)]
struct Paged {
    heard: Vec<Key>,
}

fn paged(_: &Paged, _: &mut Cx<Paged>) -> El {
    let handle = el()
        .key("handle")
        .role("button")
        .label("Resize bottom")
        .focusable(true)
        .size(20.0, 20.0)
        .on_key(|s: &mut Paged, ev: &KeyEvent, _: &mut Tx| {
            s.heard.push(ev.key.clone());
            matches!(ev.key, Key::PageUp | Key::PageDown | Key::Home)
        });
    col()
        .key("scroll")
        .size(200.0, 100.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(handle)
        .child(el().key("tall").size(200.0, 1000.0))
}

#[test]
fn a_focused_handle_in_a_scroll_area_hears_the_page_keys_first_and_one_it_leaves_pages_it() {
    let mut rt = Runtime::new(Paged::default(), paged, (300.0, 200.0), Env::default());
    rt.frame(FRAME);
    focus(&mut rt, "handle");
    let top = rect(&rt, "handle")[1];
    let press = |rt: &mut Runtime<Paged>, key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        for _ in 0..30 {
            rt.frame(FRAME);
        }
    };
    press(&mut rt, Key::PageDown);
    press(&mut rt, Key::Home);
    press(&mut rt, Key::PageUp);
    assert_eq!(rect(&rt, "handle")[1], top, "the handle took them");
    press(&mut rt, Key::End);
    assert_eq!(
        rt.state.heard,
        [Key::PageDown, Key::Home, Key::PageUp, Key::End]
    );
    assert!(
        rect(&rt, "handle")[1] < top - 800.0,
        "End, which it left, scrolled the area to its end"
    );
}

#[derive(Default)]
struct Stacked {
    heard: Vec<&'static str>,
}

/// A box filled by a Move handle, a corner handle after it, and an area that hears keys.
fn stacked(_: &Stacked, _: &mut Cx<Stacked>) -> El {
    let grip = |key: &'static str, at: (f32, f32), size: (f32, f32)| {
        el().key(key)
            .role("button")
            .focusable(true)
            .absolute(at.0, at.1)
            .size(size.0, size.1)
            .on_key(move |s: &mut Stacked, ev: &KeyEvent, _: &mut Tx| {
                s.heard.push(key);
                matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down)
            })
            .on_drag(move |s: &mut Stacked, d: &mut Drag, _: &mut Tx| {
                if d.phase == Phase::Down {
                    s.heard.push(key);
                }
            })
    };
    let boxed = el()
        .key("box")
        .role("group")
        .absolute(20.0, 20.0)
        .size(80.0, 40.0)
        .child(grip("move", (0.0, 0.0), (80.0, 40.0)))
        .child(grip("se", (74.0, 34.0), (12.0, 12.0)));
    el().key("area")
        .role("group")
        .size(300.0, 200.0)
        .on_key(|s: &mut Stacked, _: &KeyEvent, _: &mut Tx| {
            s.heard.push("area");
            true
        })
        .child(boxed)
}

fn run_stacked() -> Runtime<Stacked> {
    let mut rt = Runtime::new(Stacked::default(), stacked, (300.0, 220.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

#[test]
fn a_handle_after_one_that_fills_the_box_takes_the_press_where_they_overlap() {
    let mut rt = run_stacked();
    let [x, y, _, _] = rect(&rt, "se");
    let [mx, my, mw, mh] = rect(&rt, "move");
    let overlap = (x + 2.0, y + 2.0);
    assert!(overlap.0 < mx + mw && overlap.1 < my + mh);
    press_and_drag(&mut rt, overlap);
    assert_eq!(rt.state.heard, ["se"]);
    assert_eq!(focused(&rt), "se");
    press_and_drag(&mut rt, (mx + mw / 2.0, my + mh / 2.0));
    assert_eq!(rt.state.heard, ["se", "move"]);
    assert_eq!(focused(&rt), "move");
}

#[test]
fn a_key_the_focused_handle_leaves_reaches_the_areas_on_key() {
    let mut rt = run_stacked();
    focus(&mut rt, "move");
    for key in [Key::Left, Key::Home, Key::Text("+".into())] {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.heard, ["move", "move", "area", "move", "area"]);
}
