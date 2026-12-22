use crate::common;

use common::drive::{FRAME, find, rect};
use rune::rune_json::{Value, json};
use rune::{
    Cx, Drag, El, ElementInfo, Env, LiveRegion, Phase, Picked, Runtime, ScrollSpec, TouchPhase, Tx,
    col, el, text,
};

#[derive(Debug, PartialEq)]
struct SeenAtMove {
    picked: Option<Option<String>>,
    read: Option<[f32; 4]>,
}

#[derive(Debug, PartialEq)]
struct Heard {
    clock: f64,
    focused: Option<String>,
}

#[derive(Default)]
struct Rig {
    log: Vec<String>,
    picked: Option<Option<String>>,
    read: Option<[f32; 4]>,
    at_move: Vec<SeenAtMove>,
    points: Vec<(Phase, [f32; 2], [f32; 2])>,
    samples: Vec<(Phase, [f32; 2], f64)>,
    /// Each surface drag event's phase, and "Up cancelled" for a cancelled release.
    events: Vec<String>,
    heard: Vec<Heard>,
    rectangle: bool,
    pressable_item: bool,
    focusable_surface: bool,
    scale: f32,
    say: bool,
}

fn heard(tx: &Tx) -> Heard {
    Heard {
        clock: tx.clock(),
        focused: tx.focused().map(str::to_owned),
    }
}

fn surface_drag(s: &mut Rig, d: &mut Drag, tx: &mut Tx) {
    s.points.push((d.phase, [d.x, d.y], [d.start_x, d.start_y]));
    s.samples.push((d.phase, d.window_point(), tx.clock()));
    s.events.push(match d.cancelled() {
        true => format!("{:?} cancelled", d.phase),
        false => format!("{:?}", d.phase),
    });
    match d.phase {
        Phase::Down => {
            s.heard.push(heard(tx));
            let [x, y] = d.window_point();
            tx.element_at(x, y, |s: &mut Rig, picked: Option<Picked>, _: &mut Tx| {
                s.log.push("picked".into());
                s.picked = Some(picked.and_then(|p| p.key().map(str::to_owned)));
            });
            tx.read_elements(|s: &mut Rig, elements: &[ElementInfo], tx: &mut Tx| {
                s.heard.push(heard(tx));
                s.log.push("read".into());
                let item = elements.iter().find(|e| e.key.as_deref() == Some("item"));
                let surface = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some("surface"));
                s.read = item.zip(surface).map(|(i, o)| {
                    let k = o.scale;
                    let [ix, iy, iw, ih] = i.rect;
                    let [ox, oy, _, _] = o.rect;
                    [(ix - ox) / k, (iy - oy) / k, iw / k, ih / k]
                });
            });
        }
        Phase::Move => s.at_move.push(SeenAtMove {
            picked: s.picked.clone(),
            read: s.read,
        }),
        Phase::Up => {
            if s.say {
                tx.announce("2 items selected.", LiveRegion::Polite);
            }
        }
    }
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let mut item = el()
        .key("item")
        .role("checkbox")
        .label("Circle")
        .absolute(20.0, 30.0)
        .size(40.0, 40.0)
        .center()
        .child(text("Circle"));
    if s.pressable_item {
        item = item.focusable(true).on_press(|_: &mut Rig| {});
    }
    let mut surface = el()
        .key("surface")
        .label("Shapes")
        .size(200.0, 150.0)
        .scale(s.scale)
        .origin(0.0, 0.0)
        .touch_drags_at_once()
        .on_drag(surface_drag)
        .child(item);
    if s.focusable_surface {
        surface = surface.focusable(true);
    }
    if s.rectangle {
        let rectangle = el()
            .key("rectangle")
            .absolute(100.0, 80.0)
            .size(60.0, 40.0)
            .inert()
            .a11y_hidden();
        surface = surface.child(rectangle);
    }
    let page = col()
        .size(300.0, 220.0)
        .child(el().size(300.0, 40.0))
        .child(surface);
    col()
        .key("scroller")
        .size(300.0, 160.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

fn run(rig: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(rig, view, (320.0, 200.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn plain() -> Rig {
    Rig {
        scale: 1.0,
        ..Rig::default()
    }
}

fn one_frame_drag(rt: &mut Runtime<Rig>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 20.0, y + 10.0);
    rt.pointer_up(x + 20.0, y + 10.0);
    rt.frame(FRAME);
}

fn surface_corner(rt: &Runtime<Rig>) -> (f32, f32) {
    let [x, y, _, _] = rect(rt, "surface");
    (x, y)
}

#[test]
fn a_press_on_a_child_with_no_handler_reaches_its_parent_s_drag() {
    let mut rt = run(plain());
    let (ox, oy) = surface_corner(&rt);
    one_frame_drag(&mut rt, (ox + 30.0, oy + 40.0));
    let phases: Vec<Phase> = rt.state.points.iter().map(|(phase, ..)| *phase).collect();
    assert_eq!(phases, [Phase::Down, Phase::Move, Phase::Up]);
    assert_eq!(rt.state.points[0].1, [30.0, 40.0]);
    assert_eq!(rt.state.points[1].1, [50.0, 50.0]);
    assert_eq!(rt.state.points[1].2, [30.0, 40.0]);
}

#[test]
fn a_pick_and_a_read_a_press_queues_answer_in_order_before_a_move_in_the_same_frame() {
    let mut rt = run(plain());
    let (ox, oy) = surface_corner(&rt);
    one_frame_drag(&mut rt, (ox + 120.0, oy + 100.0));
    assert_eq!(rt.state.log, ["picked", "read"]);
    let seen = SeenAtMove {
        picked: Some(Some("surface".to_owned())),
        read: Some([20.0, 30.0, 40.0, 40.0]),
    };
    assert_eq!(rt.state.at_move, [seen]);
}

#[test]
fn a_pick_on_a_child_finds_the_child_and_on_its_unkeyed_text_finds_no_key() {
    let mut rt = run(plain());
    let [x, y, w, h] = rect(&rt, "item");
    one_frame_drag(&mut rt, (x + w / 2.0, y + h - 1.0));
    assert_eq!(rt.state.picked, Some(Some("item".to_owned())));
    let mut rt = run(plain());
    one_frame_drag(&mut rt, (x + w / 2.0, y + h / 2.0));
    assert_eq!(rt.state.picked, Some(None));
}

#[test]
fn an_inert_hidden_child_is_out_of_the_accessibility_tree_and_a_press_on_it_reaches_its_parent() {
    let mut rt = run(Rig {
        rectangle: true,
        ..plain()
    });
    let tree = rt.accessibility_json();
    assert!(find(&tree, "rectangle").is_none());
    let surface = find(&tree, "surface").expect("the surface reads");
    let children: Vec<&Value> = surface["children"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(children.len(), 1, "only the item reads: {children:?}");
    let [x, y, w, h] = rect(&rt, "rectangle");
    one_frame_drag(&mut rt, (x + w / 2.0, y + h / 2.0));
    assert_eq!(rt.state.points.len(), 3, "the surface hears the press");
    assert_eq!(rt.state.picked, Some(Some("rectangle".to_owned())));
}

#[test]
fn a_drawn_rect_over_its_parent_s_scale_is_in_the_parent_s_points_as_a_drag_s_are() {
    let mut rt = run(Rig {
        scale: 2.0,
        ..plain()
    });
    let (ox, oy) = surface_corner(&rt);
    one_frame_drag(&mut rt, (ox + 120.0, oy + 100.0));
    assert_eq!(rt.state.at_move[0].read, Some([20.0, 30.0, 40.0, 40.0]));
    assert_eq!(rt.state.points[0].1, [60.0, 50.0]);
}

#[test]
fn a_drag_s_points_follow_its_element_as_a_scroll_moves_it_during_the_drag() {
    let mut rt = run(plain());
    let (ox, oy) = surface_corner(&rt);
    let at = (ox + 120.0, oy + 60.0);
    rt.pointer_move(at.0, at.1);
    rt.pointer_down(at.0, at.1);
    rt.frame(FRAME);
    rt.update(|_, tx| tx.scroll_to_instant("scroller", 0.0, 20.0));
    rt.frame(FRAME);
    rt.pointer_move(at.0, at.1);
    rt.frame(FRAME);
    rt.pointer_up(at.0, at.1);
    rt.frame(FRAME);
    let moves: Vec<([f32; 2], [f32; 2])> = (rt.state.points.iter())
        .filter(|(phase, ..)| *phase == Phase::Move)
        .map(|(_, at, start)| (*at, *start))
        .collect();
    assert_eq!(moves.first(), Some(&([120.0, 80.0], [120.0, 60.0])));
}

#[test]
fn a_polite_announcement_reads_as_a_status_node_with_no_key() {
    let mut rt = run(Rig {
        say: true,
        ..plain()
    });
    let (ox, oy) = surface_corner(&rt);
    one_frame_drag(&mut rt, (ox + 120.0, oy + 100.0));
    rt.frame(FRAME);
    fn statuses(v: &Value, out: &mut Vec<Value>) {
        if v["role"] == "status" {
            out.push(v.clone());
        }
        for child in v["children"].as_array().into_iter().flatten() {
            statuses(child, out);
        }
    }
    let mut found = Vec::new();
    statuses(&rt.accessibility_json(), &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["name"], "2 items selected.");
    assert_eq!(found[0].get("key"), None);
    assert_eq!(found[0]["states"], json!(["live-polite"]));
}

#[test]
fn a_pick_s_callback_runs_with_clock_0_and_no_focus() {
    let mut rt = run(Rig {
        focusable_surface: true,
        ..plain()
    });
    let (ox, oy) = surface_corner(&rt);
    rt.pointer_move(ox + 120.0, oy + 100.0);
    rt.pointer_down(ox + 120.0, oy + 100.0);
    rt.frame(FRAME);
    let [press, read] = &rt.state.heard[..] else {
        panic!("{:?}", rt.state.heard);
    };
    assert!(press.clock > 0.0, "{press:?}");
    assert_eq!(press.focused.as_deref(), Some("surface"));
    assert_eq!(
        *read,
        Heard {
            clock: 0.0,
            focused: None,
        }
    );
}

fn mouse_drag_then_touch(rt: &mut Runtime<Rig>, touch: (f32, f32)) {
    let (ox, oy) = surface_corner(rt);
    rt.pointer_move(ox + 120.0, oy + 100.0);
    rt.pointer_down(ox + 120.0, oy + 100.0);
    rt.frame(FRAME);
    rt.pointer_move(ox + 150.0, oy + 110.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Started, touch.0, touch.1, 1.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, touch.0, touch.1, 1.1);
    rt.frame(FRAME);
}

#[test]
fn a_touch_on_the_surface_cancels_a_held_mouse_drag_then_presses_there_in_one_frame() {
    let mut rt = run(plain());
    let (ox, oy) = surface_corner(&rt);
    let touch = (ox + 180.0, oy + 20.0);
    mouse_drag_then_touch(&mut rt, touch);
    assert_eq!(
        rt.state.events,
        ["Down", "Move", "Up cancelled", "Down", "Up"]
    );
    let samples = &rt.state.samples;
    assert_eq!(samples[2], (Phase::Up, [touch.0, touch.1], samples[3].2));
    assert_eq!(samples[3].1, [touch.0, touch.1]);
    assert_ne!(samples[1].2, samples[2].2);
}

#[test]
fn a_second_mouse_press_with_no_release_where_the_mouse_moved_in_its_frame_cancels_the_drag_as_a_touch_does()
 {
    let heard = [false, true].map(|touch| {
        let mut rt = run(plain());
        let (ox, oy) = surface_corner(&rt);
        rt.pointer_move(ox + 120.0, oy + 100.0);
        rt.pointer_down(ox + 120.0, oy + 100.0);
        rt.frame(FRAME);
        rt.pointer_move(ox + 150.0, oy + 110.0);
        rt.frame(FRAME);
        rt.state.samples.clear();
        rt.state.events.clear();
        let (x, y) = (ox + 180.0, oy + 20.0);
        match touch {
            true => rt.touch(1, TouchPhase::Started, x, y, 1.0),
            false => {
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
            }
        }
        rt.frame(FRAME);
        let samples = std::mem::take(&mut rt.state.samples);
        (std::mem::take(&mut rt.state.events), samples)
    });
    assert_eq!(heard[0].0, ["Move", "Up cancelled", "Down"]);
    assert_eq!(heard[0].0[1..], heard[1].0);
    assert_eq!(heard[0].1[1..], heard[1].1);
}

#[test]
fn a_touch_off_the_surface_cancels_a_held_mouse_drag_and_the_surface_hears_nothing_more() {
    let mut rt = run(plain());
    let (ox, oy) = surface_corner(&rt);
    let touch = (ox + 260.0, oy + 20.0);
    mouse_drag_then_touch(&mut rt, touch);
    assert_eq!(rt.state.events, ["Down", "Move", "Up cancelled"]);
    assert_eq!(rt.state.samples[2].1, [touch.0, touch.1]);
}

#[test]
fn a_touch_on_a_child_with_a_press_of_its_own_cancels_a_held_mouse_drag() {
    let mut rt = run(Rig {
        pressable_item: true,
        ..plain()
    });
    let [x, y, w, h] = rect(&rt, "item");
    let touch = (x + w / 2.0, y + h / 2.0);
    mouse_drag_then_touch(&mut rt, touch);
    rt.pointer_up(touch.0, touch.1);
    rt.frame(FRAME);
    assert_eq!(rt.state.events, ["Down", "Move", "Up cancelled"]);
    assert_eq!(rt.state.samples[2].1, [touch.0, touch.1]);
}
