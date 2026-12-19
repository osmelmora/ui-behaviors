use crate::common;

use common::drive::{FRAME, center, focus, focused, plain, rect};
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

#[derive(Default)]
struct Watched {
    lists: [Vec<&'static str>; 2],
    heard: Vec<String>,
    moved_focus_at: f64,
    reorders_at_once: bool,
}

/// An item as the drag adapters key one, around its handle. Down moves it on in its list and
/// Right moves it to the other one, and both then ask for focus on the handle. Left gathers the
/// other list's items after it, as a group's pickup does, and asks for no focus.
fn watched(key: &'static str) -> El {
    let (item, handle) = (format!("board/row/{key}"), format!("board/handle/{key}"));
    let (within, refocus) = (item.clone(), handle.clone());
    let handle = el()
        .key(handle.clone())
        .size(20.0, 20.0)
        .label(key)
        .role("button")
        .focusable(true)
        .focus_return(handle)
        .on_key(move |s: &mut Watched, ev: &rune::KeyEvent, tx: &mut Tx| {
            match ev.key {
                Key::Down => s.lists.iter_mut().for_each(|list| list.reverse()),
                Key::Right => to_other_list(&mut s.lists, key),
                Key::Left => return gather_after(&mut s.lists, key),
                _ => return false,
            }
            tx.focus(refocus.clone(), true);
            true
        })
        .on_drag(move |s: &mut Watched, d: &mut Drag, tx: &mut Tx| {
            if d.phase == Phase::Down {
                let same = tx.clock() == s.moved_focus_at;
                s.heard.push(format!("{key} pressed, same time {same}"));
            }
        });
    row()
        .key(item)
        .size(100.0, 40.0)
        .on_focus_within_change(move |s: &mut Watched, inside, tx: &mut Tx| {
            s.moved_focus_at = tx.clock();
            let change = if inside { "entered" } else { "left" };
            let (on, within) = (tx.focused(), tx.focus_within(&within));
            s.heard
                .push(format!("{key} {change}, focus on {on:?}, inside {within}"));
            if s.reorders_at_once {
                s.lists[0].reverse();
                tx.instant();
            }
        })
        .child(handle)
}

fn watched_view(s: &Watched, _: &mut Cx<Watched>) -> El {
    let list = |at: usize| {
        col()
            .size(100.0, 200.0)
            .children(s.lists[at].iter().map(|&k| watched(k)))
    };
    col()
        .size(400.0, 400.0)
        .child(row().key("board").child(list(0)).child(list(1)))
        .child(el().key("field").focusable(true).size(40.0, 20.0))
}

/// Focus is on a's handle, and what the items heard so far is cleared.
fn run_watched() -> Runtime<Watched> {
    let rig = Watched {
        lists: [vec!["a", "b"], vec!["c"]],
        ..Watched::default()
    };
    let mut rt = Runtime::new(rig, watched_view, (400.0, 400.0), Env::default());
    rt.frame(FRAME);
    focus(&mut rt, "board/handle/a");
    rt.state.heard.clear();
    rt
}

#[test]
fn an_element_its_siblings_move_past_hears_no_focus_change() {
    let mut rt = run_watched();
    plain(&mut rt, Key::Down);
    assert_eq!(rt.state.lists, [vec!["b", "a"], vec!["c"]]);
    assert_eq!(focused(&rt), "board/handle/a(ring)");
    assert!(rt.state.heard.is_empty(), "{:?}", rt.state.heard);
}

#[test]
fn an_element_that_moves_to_another_list_hears_focus_leave_with_focus_already_inside_it() {
    let mut rt = run_watched();
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.lists, [vec!["b"], vec!["c", "a"]]);
    assert_eq!(
        rt.state.heard,
        [
            r#"a left, focus on Some("board/handle/a"), inside true"#,
            r#"a entered, focus on Some("board/handle/a"), inside true"#,
        ]
    );
}

#[test]
fn an_element_focus_leaves_reads_where_focus_went() {
    let mut rt = run_watched();
    focus(&mut rt, "field");
    assert_eq!(
        rt.state.heard,
        [r#"a left, focus on Some("field"), inside false"#]
    );
}

#[test]
fn a_press_moves_focus_before_the_element_pressed_hears_the_press_at_the_same_time() {
    let mut rt = run_watched();
    let (x, y) = center(&rt, "board/handle/b");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.heard,
        [
            r#"a left, focus on Some("board/handle/b"), inside false"#,
            r#"b entered, focus on Some("board/handle/b"), inside true"#,
            "b pressed, same time true",
        ]
    );
}

#[test]
fn a_press_on_blank_space_leaves_focus_nowhere_and_an_element_hears_nothing_of_where_it_goes_next()
{
    let mut rt = run_watched();
    rt.pointer_move(390.0, 390.0);
    rt.pointer_down(390.0, 390.0);
    rt.pointer_up(390.0, 390.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.heard, ["a left, focus on None, inside false"]);
    focus(&mut rt, "field");
    assert_eq!(rt.state.heard.len(), 1, "{:?}", rt.state.heard);
}

#[test]
fn what_an_element_reorders_as_focus_leaves_it_glides_though_it_asks_for_an_instant_change() {
    for by_press in [false, true] {
        let mut rt = run_watched();
        rt.state.reorders_at_once = true;
        if by_press {
            let (x, y) = center(&rt, "field");
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(FRAME);
        } else {
            focus(&mut rt, "field");
        }
        assert_eq!(rt.state.lists[0], ["b", "a"], "by press {by_press}");
        let top = rect(&rt, "board/row/a")[1];
        assert!(top < 40.0, "by press {by_press}: {top}");
        rt.settle_all();
        rt.frame(FRAME);
        assert_eq!(rect(&rt, "board/row/a")[1], 40.0, "by press {by_press}");
    }
}

#[test]
fn a_window_blur_moves_no_focus() {
    let mut rt = run_watched();
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.window_focus(true);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "board/handle/a(ring)");
    assert!(rt.state.heard.is_empty(), "{:?}", rt.state.heard);
}

fn gather_after(lists: &mut [Vec<&'static str>; 2], key: &'static str) -> bool {
    let home = lists.iter().position(|l| l.contains(&key)).unwrap();
    let joining = std::mem::take(&mut lists[1 - home]);
    let at = lists[home].iter().position(|&k| k == key).unwrap() + 1;
    lists[home].splice(at..at, joining);
    true
}

#[test]
fn an_element_that_others_join_from_another_list_keeps_focus_and_hears_no_focus_change() {
    let mut rt = run_watched();
    plain(&mut rt, Key::Left);
    assert_eq!(rt.state.lists, [vec!["a", "c", "b"], vec![]]);
    assert_eq!(focused(&rt), "board/handle/a(ring)");
    assert!(rt.state.heard.is_empty(), "{:?}", rt.state.heard);
}
