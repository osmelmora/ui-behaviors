use crate::common;

use common::drive::{FRAME, center, focus, focused, plain};
use rune::{Cx, Drag, El, ElementInfo, Env, Key, Phase, Runtime, ScrollSpec, Tx, col, el, row};

#[derive(Default)]
struct Rig {
    lists: [Vec<&'static str>; 2],
    keyed_lists: bool,
    log: Vec<String>,
}

fn to_other_list(lists: &mut [Vec<&'static str>; 2], key: &'static str) {
    let from = usize::from(!lists[0].contains(&key));
    lists[from].retain(|k| *k != key);
    lists[1 - from].push(key);
}

fn item(key: &'static str) -> El {
    el().key(key)
        .size(100.0, 40.0)
        .label(key)
        .role("button")
        .focusable(true)
        .focus_return(key)
        .on_key(move |s: &mut Rig, ev: &rune::KeyEvent, _: &mut Tx| {
            if ev.key != Key::Enter {
                return false;
            }
            to_other_list(&mut s.lists, key);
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
            if d.phase == Phase::Move && s.log.len() == 2 {
                to_other_list(&mut s.lists, key);
            }
        })
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let list = |at: usize| {
        let frame = el()
            .key(["first-frame", "second-frame"][at])
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .inert()
            .a11y_hidden();
        let list = col()
            .size(100.0, 200.0)
            .padding(4.0)
            .role("list")
            .child(frame)
            .children(s.lists[at].iter().map(|&k| item(k)));
        match s.keyed_lists {
            true => list.key(["first", "second"][at]),
            false => list,
        }
    };
    row().key("board").gap(20.0).child(list(0)).child(list(1))
}

fn run(keyed_lists: bool) -> Runtime<Rig> {
    let rig = Rig {
        lists: [vec!["a", "b"], vec!["c"]],
        keyed_lists,
        log: Vec::new(),
    };
    let mut rt = Runtime::new(rig, view, (400.0, 400.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn drag_into_the_other_list(rt: &mut Runtime<Rig>) {
    let (x, y) = center(rt, "a");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    for step in 1..=3 {
        rt.pointer_move(x + 40.0 * step as f32, y);
        rt.frame(FRAME);
    }
    rt.pointer_up(x + 120.0, y);
    rt.frame(FRAME);
}

#[test]
fn a_drag_whose_element_moves_into_another_keyed_list_hears_a_cancelled_release() {
    let mut rt = run(true);
    drag_into_the_other_list(&mut rt);
    assert_eq!(rt.state.lists, [vec!["b"], vec!["c", "a"]]);
    assert_eq!(rt.state.log, ["a down", "a move", "a cancelled"]);
}

#[test]
fn a_drag_keeps_going_when_its_element_moves_into_another_unkeyed_list() {
    let mut rt = run(false);
    drag_into_the_other_list(&mut rt);
    assert_eq!(rt.state.lists, [vec!["b"], vec!["c", "a"]]);
    assert_eq!(
        rt.state.log,
        ["a down", "a move", "a move", "a move", "a up"]
    );
}

#[test]
fn focus_follows_an_element_that_moves_into_another_list_to_its_focus_return() {
    for keyed_lists in [true, false] {
        let mut rt = run(keyed_lists);
        focus(&mut rt, "a");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.lists, [vec!["b"], vec!["c", "a"]]);
        assert_eq!(focused(&rt), "a(ring)", "keyed lists: {keyed_lists}");
    }
}

#[test]
fn a_pressed_element_that_moves_into_another_unkeyed_list_keeps_focus_without_the_ring() {
    let mut rt = run(false);
    let (x, y) = center(&rt, "a");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "a");
    rt.pointer_move(x + 40.0, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.lists, [vec!["b"], vec!["c", "a"]]);
    assert_eq!(focused(&rt), "a");
}

#[test]
fn a_pinned_inert_element_spans_its_parents_box_and_takes_no_press() {
    let rt = run(false);
    let rects: Vec<[f32; 4]> = ["first-frame", "second-frame"]
        .iter()
        .map(|&key| common::drive::rect(&rt, key))
        .collect();
    assert_eq!(
        rects,
        [[0.0, 0.0, 100.0, 200.0], [120.0, 0.0, 100.0, 200.0]]
    );
    let (x, y) = center(&rt, "a");
    let picked = rt.element_at(x, y).and_then(|e| e.key().map(str::to_owned));
    assert_eq!(picked.as_deref(), Some("a"));
}

#[derive(Default)]
struct Reads {
    read: Option<[f32; 4]>,
    at_move: Vec<Option<[f32; 4]>>,
}

fn reads_at_the_press(_: &Reads, _: &mut Cx<Reads>) -> El {
    let handle =
        el().key("handle")
            .size(100.0, 40.0)
            .on_drag(|s: &mut Reads, d: &mut Drag, tx: &mut Tx| match d.phase {
                Phase::Down => {
                    tx.read_elements(|s: &mut Reads, elements: &[ElementInfo], _: &mut Tx| {
                        let target = elements.iter().find(|e| e.key.as_deref() == Some("target"));
                        s.read = target.map(|e| e.target);
                    })
                }
                Phase::Move => s.at_move.push(s.read),
                Phase::Up => {}
            });
    col()
        .child(handle)
        .child(el().key("target").size(100.0, 40.0))
}

#[test]
fn a_read_a_press_queues_answers_before_the_move_that_follows_it_in_the_same_frame() {
    let mut rt = Runtime::new(
        Reads::default(),
        reads_at_the_press,
        (400.0, 400.0),
        Env::default(),
    );
    rt.frame(FRAME);
    let (x, y) = center(&rt, "handle");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x, y + 40.0);
    rt.pointer_up(x, y + 40.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.at_move, [Some([0.0, 40.0, 100.0, 40.0])]);
}

#[derive(Default)]
struct Scrolled {
    elements: Vec<(String, [f32; 4], [f32; 2])>,
    laid_out: Vec<Option<[f32; 4]>>,
}

const ROWS: [&str; 6] = ["row-0", "row-1", "row-2", "row-3", "row-4", "row-5"];

fn scrolled(_: &Scrolled, _: &mut Cx<Scrolled>) -> El {
    let rows = ROWS.map(|key| el().key(key).size(100.0, 40.0).min_h(40.0));
    let list = col()
        .key("list")
        .size(100.0, 100.0)
        .scroll(ScrollSpec::default())
        .children(rows);
    row()
        .key("page")
        .scroll_x()
        .child(el().size(100.0, 200.0))
        .child(list)
        .child(el().size(400.0, 200.0))
}

#[test]
fn a_read_element_s_target_less_its_scroll_is_where_layout_puts_it_in_the_window() {
    let mut rt = Runtime::new(
        Scrolled::default(),
        scrolled,
        (400.0, 400.0),
        Env::default(),
    );
    rt.frame(FRAME);
    rt.update(|_, tx| tx.scroll_to_instant("page", 60.0, 0.0));
    rt.frame(FRAME);
    rt.update(|_, tx| tx.scroll_to_instant("list", 0.0, 140.0));
    rt.frame(FRAME);
    rt.update(|_, tx| {
        tx.read_elements(|s: &mut Scrolled, elements: &[ElementInfo], _: &mut Tx| {
            s.elements = (elements.iter())
                .filter_map(|e| Some((e.key.clone()?, e.target, e.scrolled)))
                .filter(|(key, ..)| key.starts_with("row-"))
                .collect();
        });
        for key in ROWS {
            tx.read_layout(key, |s: &mut Scrolled, rect, _: &mut Tx| {
                s.laid_out.push(rect)
            });
        }
    });
    let read: Vec<Option<[f32; 4]>> = (rt.state.elements.iter())
        .map(|(_, [x, y, w, h], [dx, dy])| Some([x - dx, y - dy, *w, *h]))
        .collect();
    let keys: Vec<&str> = rt
        .state
        .elements
        .iter()
        .map(|(key, ..)| key.as_str())
        .collect();
    assert_eq!(
        keys, ROWS,
        "rows scrolled out of the list's viewport are read too"
    );
    assert_eq!(read, rt.state.laid_out);
    assert_eq!(read[5], Some([40.0, 60.0, 100.0, 40.0]));
}
