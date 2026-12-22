use crate::common;

use std::cell::Cell;

use common::drive::{FRAME, center, focus, focused, node, plain, states};
use rune::rune_a11y::Role;
use rune::rune_json::{Value, json};
use rune::{Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, Runtime, TouchPhase, Tx, col, el};

#[derive(Default)]
struct Rig {
    log: Vec<String>,
    samples: Vec<([f32; 2], f64)>,
    disabled: bool,
    pad_drags: bool,
    /// The pad focuses the thumb on a press and keeps focus as it is, as the adapter's elements do.
    grab: bool,
    modal_on_move: bool,
    modal: bool,
    views: Cell<u64>,
    /// Each pad drag event's phase, whether it was cancelled, and its window point.
    phases: Vec<(Phase, bool, [f32; 2])>,
    /// Each pad drag event and thumb blur, with the clock and the views run before it.
    events: Vec<(String, f64, u64)>,
}

fn phase(d: &Drag) -> &'static str {
    match d.phase {
        Phase::Down => "Down",
        Phase::Move => "Move",
        Phase::Up if d.cancelled() => "Up cancelled",
        Phase::Up => "Up",
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut Rig, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    s.views.set(s.views.get() + 1);
    let mut thumb = el()
        .key("thumb")
        .size(16.0, 16.0)
        .absolute(52.0, 22.0)
        .role("slider")
        .role_description_static("2D slider")
        .label("Mix")
        .range_value(30.0, 0.0, 100.0)
        .a11y_value("Warmth 30%, Energy 70%")
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("thumb {:?}", ev.key));
            false
        })
        .on_step(|s: &mut Rig, d, tx: &mut Tx| {
            s.log.push(format!("step {d} keys={}", tx.by_keys()));
        })
        .on_focus_change(|s: &mut Rig, focused, tx: &mut Tx| {
            if !focused {
                s.events
                    .push(("thumb blur".into(), tx.clock(), s.views.get()));
            }
        });
    if s.disabled {
        thumb = thumb.aria_disabled(true).tab_index(-1);
    }
    let mut pad = el().key("pad").size(200.0, 100.0).absolute(50.0, 40.0);
    if s.pad_drags {
        pad = pad
            .touch_drags_at_once()
            .preserve_focus_on_press(s.grab)
            .on_drag(|s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
                s.log.push(format!("pad {}", phase(d)));
                s.samples.push((d.window_point(), tx.clock()));
                s.phases.push((d.phase, d.cancelled(), d.window_point()));
                let event = format!("pad {}", phase(d));
                s.events.push((event, tx.clock(), s.views.get()));
                if s.grab && d.phase == Phase::Down {
                    tx.focus("thumb", false);
                }
                s.modal |= s.modal_on_move && d.phase == Phase::Move;
            });
    }
    let stage = el()
        .key("box")
        .size(300.0, 150.0)
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("box {:?}", ev.key));
            false
        })
        .child(pad.child(thumb));
    let root = col()
        .size(300.0, 200.0)
        .child(stop("before"))
        .child(stage)
        .child(stop("after"));
    match s.modal {
        true => root.child(
            el().key("modal")
                .size(60.0, 30.0)
                .absolute(200.0, 0.0)
                .modal(true, |s: &mut Rig| s.modal = false),
        ),
        false => root,
    }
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

fn press(rt: &mut Runtime<Rig>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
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

fn mods(alt: bool, ctrl: bool, cmd: bool) -> Mods {
    Mods {
        shift: false,
        ctrl,
        alt,
        cmd,
        logo: false,
    }
}

#[test]
fn an_on_step_thumb_with_no_step_offers_increment_and_decrement_and_no_set_value() {
    let rt = run(Rig::default());
    let thumb = node(&rt, "thumb");
    assert_eq!(thumb["role"], "slider");
    assert_eq!(thumb["range"], json!([30.0, 0.0, 100.0, null]));
    assert_eq!(thumb["value"], "Warmth 30%, Energy 70%");
    assert_eq!(actions(&thumb), ["focus", "increment", "decrement"]);
}

#[test]
fn a_role_description_reads_on_the_sliders_own_node() {
    let rt = run(Rig::default());
    let thumb = node(&rt, "thumb");
    assert_eq!(thumb["role"], "slider");
    assert_eq!(thumb["roleDescription"], "2D slider");
    let tree = rt.accessibility_tree();
    let (_, ak) = (tree.nodes.iter())
        .find(|(_, n)| n.author_id() == Some("thumb"))
        .expect("the thumb's AccessKit node");
    assert_eq!(
        (ak.role(), ak.role_description()),
        (Role::Slider, Some("2D slider"))
    );
}

#[test]
fn a_key_the_thumb_passes_reaches_its_ancestors_then_on_step_unless_a_modifier_is_held() {
    let mut rt = run(Rig::default());
    focus(&mut rt, "thumb");
    take(&mut rt);
    press(&mut rt, Key::Right, Mods::default());
    press(&mut rt, Key::Right, mods(true, false, false));
    press(&mut rt, Key::Up, mods(false, true, false));
    press(&mut rt, Key::PageDown, mods(false, false, true));
    press(&mut rt, Key::Home, mods(true, false, false));
    assert_eq!(
        take(&mut rt),
        [
            "thumb Right",
            "box Right",
            "step 1 keys=true",
            "thumb Right",
            "box Right",
            "app Right",
            "thumb Up",
            "box Up",
            "app Up",
            "thumb PageDown",
            "box PageDown",
            "app PageDown",
            "thumb Home",
            "box Home",
            "app Home",
        ]
    );
}

#[test]
fn an_aria_disabled_thumb_out_of_tab_order_keeps_focus_offers_focus_and_skips_on_step() {
    let mut rt = run(Rig::default());
    focus(&mut rt, "thumb");
    assert_eq!(focused(&rt), "thumb(ring)");
    rt.update(|s, _| s.disabled = true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "thumb(ring)");
    let thumb = node(&rt, "thumb");
    assert_eq!(states(&thumb), ["focused", "disabled"]);
    assert_eq!(actions(&thumb), ["focus"]);
    take(&mut rt);
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(take(&mut rt), ["thumb Right", "box Right", "app Right"]);

    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn a_held_surface_that_drops_on_drag_hears_one_cancelled_up_and_nothing_after() {
    let mut rt = run(Rig {
        pad_drags: true,
        ..Rig::default()
    });
    rt.pointer_down(200.0, 100.0);
    rt.pointer_move(210.0, 100.0);
    rt.frame(FRAME);
    rt.update(|s, _| s.pad_drags = false);
    rt.frame(FRAME);
    rt.pointer_move(220.0, 100.0);
    rt.pointer_up(220.0, 100.0);
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["pad Down", "pad Move", "pad Up cancelled"]);
}

#[test]
fn a_touch_on_a_held_mouse_drag_cancels_that_drag_then_presses_there_in_one_frame() {
    let mut rt = run(Rig {
        pad_drags: true,
        ..Rig::default()
    });
    rt.pointer_down(200.0, 100.0);
    rt.pointer_move(210.0, 100.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Started, 80.0, 120.0, 1.0);
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        ["pad Down", "pad Move", "pad Up cancelled", "pad Down"]
    );
    let samples = &rt.state.samples;
    assert_eq!(
        samples[2], samples[3],
        "the cancel comes at the touch's point"
    );
    assert_eq!(samples[3].0, [80.0, 120.0]);
    assert_ne!(samples[1].1, samples[2].1);
}

/// Each drag event's phase, whether it was cancelled, and its window point.
fn events(drags: &[(Phase, bool, [f32; 2])]) -> Vec<String> {
    drags
        .iter()
        .map(|(phase, cancelled, at)| format!("{phase:?} {cancelled} {at:?}"))
        .collect()
}

#[test]
fn a_second_mouse_press_with_no_release_between_cancels_a_drag_as_a_touch_on_it_does() {
    let heard = [false, true].map(|touch| {
        let mut rt = run(Rig {
            pad_drags: true,
            ..Rig::default()
        });
        rt.pointer_down(200.0, 100.0);
        rt.pointer_move(210.0, 100.0);
        rt.frame(FRAME);
        rt.state.phases.clear();
        match touch {
            true => rt.touch(1, TouchPhase::Started, 80.0, 120.0, 1.0),
            false => {
                rt.pointer_move(80.0, 120.0);
                rt.pointer_down(80.0, 120.0);
            }
        }
        rt.frame(FRAME);
        events(&std::mem::take(&mut rt.state.phases))
    });
    assert_eq!(
        heard[0],
        [
            "Move false [80.0, 120.0]",
            "Up true [80.0, 120.0]",
            "Down false [80.0, 120.0]"
        ],
        "the mouse moves the drag, which then ends as under a touch"
    );
    assert_eq!(heard[0][1..], heard[1]);
}

fn names(rt: &Runtime<Rig>) -> Vec<&str> {
    rt.state
        .events
        .iter()
        .map(|(name, ..)| name.as_str())
        .collect()
}

#[test]
fn a_touch_elsewhere_cancels_a_drag_in_its_frame_and_takes_focus_at_its_lift_after_a_view() {
    let mut rt = run(Rig {
        pad_drags: true,
        grab: true,
        ..Rig::default()
    });
    rt.pointer_down(200.0, 100.0);
    rt.pointer_move(210.0, 100.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "thumb");
    rt.state.events.clear();
    let (x, y) = center(&rt, "after");
    rt.touch(1, TouchPhase::Started, x, y, 1.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(names(&rt), ["pad Up cancelled"]);
    assert_eq!(focused(&rt), "thumb");
    rt.touch(1, TouchPhase::Ended, x, y, 1.05);
    rt.frame(FRAME);
    assert_eq!(names(&rt), ["pad Up cancelled", "thumb blur"]);
    let [cancelled, blurred] = [0, 1].map(|i| &rt.state.events[i]);
    assert!(cancelled.1 < blurred.1 && cancelled.2 < blurred.2);
    assert_eq!(focused(&rt), "after");
}

#[test]
fn a_modal_opened_from_a_drag_move_takes_focus_after_a_view_and_cancels_the_drag_a_frame_later() {
    let mut rt = run(Rig {
        pad_drags: true,
        grab: true,
        modal_on_move: true,
        ..Rig::default()
    });
    rt.pointer_down(200.0, 100.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.state.events.clear();
    rt.pointer_move(210.0, 100.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(names(&rt), ["pad Move", "thumb blur", "pad Up cancelled"]);
    let [moved, blurred, cancelled] = [0, 1, 2].map(|i| &rt.state.events[i]);
    assert_eq!(moved.1, blurred.1);
    assert!(blurred.2 > moved.2);
    assert!(cancelled.1 > blurred.1);
}
