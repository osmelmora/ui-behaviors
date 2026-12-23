use crate::common;

use common::drive::{FRAME, center, focus, focused, plain};
use rune::rune_json::Value;
use rune::{Cx, Drag, El, Env, Key, LiveRegion, Phase, Runtime, Tx, col, el};

#[derive(Default)]
struct Rig {
    order: Vec<&'static str>,
    on_move: Option<fn(&mut Vec<&'static str>, &'static str)>,
    log: Vec<String>,
    labels_list_with_b_layout: bool,
}

fn to_end(order: &mut Vec<&'static str>, key: &'static str) {
    order.retain(|k| *k != key);
    order.push(key);
}

fn remove(order: &mut Vec<&'static str>, key: &'static str) {
    order.retain(|k| *k != key);
}

fn row(key: &'static str) -> El {
    el().key(key)
        .size(100.0, 40.0)
        .label(key)
        .role("button")
        .focusable(true)
        .on_key(move |s: &mut Rig, ev: &rune::KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Enter {
                return false;
            }
            tx.announce(format!("Picked up {key}"), LiveRegion::Assertive);
            s.order.reverse();
            true
        })
        .on_drag(move |s: &mut Rig, d: &mut Drag, _: &mut Tx| {
            let phase = match d.phase {
                Phase::Down => "down",
                Phase::Move => "move",
                Phase::Up if d.cancelled() => "cancelled",
                Phase::Up => "up",
            };
            s.log.push(format!("{key} {phase}"));
            if let (Phase::Move, Some(on_move)) = (d.phase, s.on_move) {
                on_move(&mut s.order, key);
            }
        })
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    if s.labels_list_with_b_layout {
        let read = rune::memo::window_layout("b");
        return col()
            .key("list")
            .label(format!("{read:?}"))
            .children(s.order.iter().map(|&k| row(k)));
    }
    col().key("list").children(s.order.iter().map(|&k| row(k)))
}

fn run(rig: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(rig, view, (200.0, 400.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn rig(on_move: Option<fn(&mut Vec<&'static str>, &'static str)>) -> Rig {
    Rig {
        order: vec!["a", "b", "c"],
        on_move,
        ..Rig::default()
    }
}

fn press_and_move(rt: &mut Runtime<Rig>, key: &str, by: f32) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x, y + by);
    rt.frame(FRAME);
    (x, y + by)
}

fn list_name(rt: &Runtime<Rig>) -> String {
    fn find(v: &Value) -> Option<String> {
        if v["key"] == "list" {
            return v["name"].as_str().map(str::to_owned);
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&rt.accessibility_json()).unwrap_or_default()
}

#[test]
fn a_drag_keeps_going_when_its_keyed_element_moves_past_its_siblings() {
    let mut rt = run(rig(Some(to_end)));
    let (x, y) = press_and_move(&mut rt, "a", 20.0);
    assert_eq!(
        rt.state.order,
        ["b", "c", "a"],
        "the move put the dragged row last"
    );
    rt.pointer_move(x, y + 10.0);
    rt.frame(FRAME);
    rt.pointer_up(x, y + 10.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["a down", "a move", "a move", "a up"]);
}

#[test]
fn a_drag_whose_element_leaves_the_view_hears_a_cancelled_release() {
    let mut rt = run(rig(Some(remove)));
    let (x, y) = press_and_move(&mut rt, "a", 20.0);
    assert_eq!(rt.state.order, ["b", "c"]);
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["a down", "a move", "a cancelled"]);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.log.len(),
        3,
        "the release that follows hears nothing"
    );
}

#[test]
fn escape_cancels_a_drag_and_reaches_no_key_handler() {
    let mut rt = run(rig(None));
    focus(&mut rt, "c");
    press_and_move(&mut rt, "a", 20.0);
    plain(&mut rt, Key::Escape);
    assert_eq!(rt.state.log, ["a down", "a move", "a cancelled"]);
}

#[test]
fn focus_stays_on_a_keyed_element_its_siblings_move_past() {
    let mut rt = run(rig(None));
    focus(&mut rt, "a");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.order, ["c", "b", "a"]);
    assert_eq!(focused(&rt), "a(ring)");
}

#[test]
fn a_press_focuses_a_focusable_element_that_drags_without_the_ring() {
    let mut rt = run(rig(None));
    press_and_move(&mut rt, "b", 0.0);
    let ring: Vec<(Option<String>, bool)> = rt
        .elements()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| (e.key, e.focus_visible))
        .collect();
    assert_eq!(ring, [(Some("b".to_owned()), false)]);
}

#[test]
fn a_view_reads_the_last_layout_of_an_element_in_window_points() {
    let mut rig = rig(Some(to_end));
    rig.labels_list_with_b_layout = true;
    let mut rt = run(rig);
    assert_eq!(list_name(&rt), "Some([0.0, 40.0, 100.0, 40.0])");
    press_and_move(&mut rt, "b", 20.0);
    assert_eq!(rt.state.order, ["a", "c", "b"]);
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    assert_eq!(
        list_name(&rt),
        "Some([0.0, 80.0, 100.0, 40.0])",
        "the view runs again once the row is laid out in its new place"
    );
}

#[test]
fn an_announcement_reads_as_a_status_node_with_no_key() {
    let mut rt = run(rig(None));
    focus(&mut rt, "a");
    plain(&mut rt, Key::Enter);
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
    assert_eq!(found[0]["name"], "Picked up a");
    assert_eq!(found[0].get("key"), None);
    assert_eq!(
        found[0]["states"],
        rune::rune_json::json!(["live-assertive"])
    );
}

#[test]
fn a_release_away_from_the_last_move_is_a_move_there_then_the_up() {
    let mut rt = run(rig(None));
    let (x, y) = center(&rt, "a");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_up(x, y + 60.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["a down", "a move", "a up"]);
}

#[test]
fn a_raised_element_stacks_under_one_raised_later_and_over_one_not_raised() {
    fn view(later_raised: &bool, _: &mut Cx<bool>) -> El {
        let square = |key: &'static str| el().key(key).absolute(0.0, 0.0).size(50.0, 50.0);
        let popup = match *later_raised {
            true => square("popup").raise(),
            false => square("popup"),
        };
        col()
            .size(200.0, 200.0)
            .child(col().child(square("copy").raise()))
            .child(popup)
    }
    let top = |later_raised: bool| {
        let mut rt = Runtime::new(later_raised, view, (200.0, 200.0), Env::default());
        rt.frame(FRAME);
        rt.element_at(10.0, 10.0)
            .and_then(|picked| picked.key().map(str::to_owned))
    };
    assert_eq!(top(true).as_deref(), Some("popup"));
    assert_eq!(top(false).as_deref(), Some("copy"));
}
