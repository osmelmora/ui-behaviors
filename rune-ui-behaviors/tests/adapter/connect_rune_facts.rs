//! What `Connect` relies on Rune for, each pinned at Rune's revision.

use crate::common;

use common::drive::{FRAME, center, focus, rect};
use rune::rune_json::Value;
use rune::{Cx, Drag, El, ElementInfo, Env, Key, KeyEvent, LiveRegion, Mods, Phase, Runtime};
use rune::{TouchPhase, Tx, el};

#[derive(Default)]
struct Rig {
    /// Each port's drag phases, presses and focus-within changes, in the order they ran.
    log: Vec<String>,
    /// Where a drag on `a` was, in window points, at each phase, and how far it had come.
    points: Vec<(Phase, [f32; 2], [f32; 2])>,
    /// Each port's place in the board's points, read as `Connect` reads it.
    places: Vec<[f32; 4]>,
    scale: f32,
    /// Announce from a `read_elements` callback on a press.
    say_later: bool,
    /// Each port's `click_slop`.
    slop: Option<f32>,
    /// Draw `b` inert.
    b_inert: bool,
    /// Take `b` out of the Tab order, as `SpatialFocus` does each item but one.
    b_off_tab: bool,
}

fn port(s: &Rig, name: &'static str, x: f32, y: f32) -> El {
    // A port big enough that a move past a wide slop still releases on it.
    let (el, size) = match s.slop {
        Some(slop) => (el().click_slop(slop), 40.0),
        None => (el(), 10.0),
    };
    let el = match (name, s.b_inert, s.b_off_tab) {
        ("b", true, _) => el.inert(),
        ("b", _, true) => el.tab_index(-1),
        _ => el,
    };
    el.key(name)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .absolute(x, y)
        .size(size, size)
        .touch_drags_at_once()
        .on_press(move |s: &mut Rig, tx: &mut Tx| {
            s.log.push(format!("press {name}"));
            if s.say_later {
                tx.read_elements(|_: &mut Rig, _: &[ElementInfo], tx: &mut Tx| {
                    tx.announce("Connecting from a.", LiveRegion::Assertive);
                });
            }
        })
        .on_drag(move |s: &mut Rig, d: &mut Drag, _: &mut Tx| {
            let phase = match d.cancelled() {
                true => "Up cancelled".to_owned(),
                false => format!("{:?}", d.phase),
            };
            s.log.push(format!("drag {name} {phase}"));
            if name == "a" {
                s.points.push((d.phase, d.window_point(), [d.dx, d.dy]));
            }
        })
        .on_key(move |s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("key {name} {:?}", ev.key));
            false
        })
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    el().child(
        el().key("board")
            .absolute(20.0, 20.0)
            .size(200.0, 100.0)
            .scale(s.scale)
            .chain_on_focus_within_change(|s: &mut Rig, now: bool, _: &mut Tx| {
                s.log.push(format!("within {now}"));
            })
            .child(port(s, "a", 40.0, 20.0))
            .child(port(s, "b", 120.0, 60.0)),
    )
    .child(
        el().key("outside")
            .absolute(20.0, 160.0)
            .size(40.0, 20.0)
            .focusable(true),
    )
}

fn run(rig: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(rig, view, (320.0, 240.0), Env::default());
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

/// A mouse press on `a`, moved by `by` in one move, then released there.
fn mouse_drag(rt: &mut Runtime<Rig>, by: (f32, f32)) {
    let (x, y) = center(rt, "a");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    if by != (0.0, 0.0) {
        rt.pointer_move(x + by.0, y + by.1);
        rt.frame(FRAME);
    }
    rt.pointer_up(x + by.0, y + by.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn touch_drag(rt: &mut Runtime<Rig>, by: (f32, f32)) {
    let (x, y) = center(rt, "a");
    rt.touch(1, TouchPhase::Started, x, y, 1.0);
    rt.frame(FRAME);
    if by != (0.0, 0.0) {
        rt.touch(1, TouchPhase::Moved, x + by.0, y + by.1, 1.05);
        rt.frame(FRAME);
    }
    rt.touch(1, TouchPhase::Ended, x + by.0, y + by.1, 1.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn presses(rt: &Runtime<Rig>) -> Vec<&str> {
    let log = rt.state.log.iter().filter(|l| !l.starts_with("within"));
    log.map(String::as_str).collect()
}

#[test]
fn a_mouse_press_runs_on_press_after_the_drag_s_release_only_within_4_points_on_each_axis() {
    for (by, pressed) in [
        ((0.0, 0.0), true),
        ((4.0, 4.0), true),
        ((-4.0, 3.0), true),
        ((4.5, 0.0), false),
        ((0.0, -6.0), false),
        ((30.0, 30.0), false),
    ] {
        let mut rt = run(plain());
        mouse_drag(&mut rt, by);
        let mut expected = vec!["drag a Down", "drag a Move", "drag a Up"];
        if by == (0.0, 0.0) {
            expected.retain(|l| *l != "drag a Move");
        }
        if pressed {
            expected.push("press a");
        }
        assert_eq!(presses(&rt), expected, "{by:?}");
    }
}

#[test]
fn a_finger_on_a_port_that_drags_at_once_taps_to_press_and_drags_past_8_points_without() {
    for (by, pressed) in [
        ((0.0, 0.0), true),
        ((9.0, 0.0), false),
        ((20.0, 20.0), false),
    ] {
        let mut rt = run(plain());
        touch_drag(&mut rt, by);
        let log = presses(&rt);
        assert_eq!(log.first(), Some(&"drag a Down"), "{by:?} {log:?}");
        assert!(log.contains(&"drag a Up"), "{by:?} {log:?}");
        assert_eq!(log.contains(&"press a"), pressed, "{by:?} {log:?}");
        let up = log.iter().position(|l| *l == "drag a Up");
        let press = log.iter().position(|l| *l == "press a");
        assert!(press.is_none_or(|p| up < Some(p)), "{by:?} {log:?}");
    }
}

#[test]
fn a_port_s_rect_less_the_board_s_over_the_board_s_scale_is_its_place_and_a_drag_is_in_the_window()
{
    for scale in [1.0, 2.0, 0.5] {
        let mut rt = run(Rig { scale, ..plain() });
        rt.update(|_, tx| {
            tx.read_elements(|s: &mut Rig, elements: &[ElementInfo], _: &mut Tx| {
                let get = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key));
                let (Some(board), Some(a), Some(b)) = (get("board"), get("a"), get("b")) else {
                    return;
                };
                let ([ox, oy, _, _], k) = (board.rect, board.scale);
                for port in [a, b] {
                    let [x, y, w, h] = port.rect;
                    s.places.push([(x - ox) / k, (y - oy) / k, w / k, h / k]);
                }
            });
        });
        rt.frame(FRAME);
        let places = &rt.state.places;
        assert_eq!(
            places,
            &[[40.0, 20.0, 10.0, 10.0], [120.0, 60.0, 10.0, 10.0]],
            "{scale}"
        );
        // 2 points right of the middle of a, and 5 of the board's points on: the window point
        // less the board's, over its scale, is the board's point at every scale.
        let [x, y, w, h] = rect(&rt, "a");
        let at = (x + w / 2.0 + 2.0 * scale, y + h / 2.0);
        rt.pointer_move(at.0, at.1);
        rt.pointer_down(at.0, at.1);
        rt.frame(FRAME);
        rt.pointer_move(at.0 + 5.0 * scale, at.1);
        rt.frame(FRAME);
        let [ox, oy, _, _] = rect(&rt, "board");
        let on_board: Vec<_> = (rt.state.points.iter())
            .map(|(_, [x, y], travel)| ([(x - ox) / scale, (y - oy) / scale], *travel))
            .collect();
        assert_eq!(
            on_board,
            [
                ([47.0, 25.0], [0.0, 0.0]),
                ([52.0, 25.0], [5.0 * scale, 0.0])
            ],
            "{scale}"
        );
    }
}

#[test]
fn a_press_on_a_second_port_moves_focus_inside_the_board_with_no_moment_outside() {
    let mut rt = run(plain());
    focus(&mut rt, "a");
    assert_eq!(rt.state.log, ["within true"]);
    rt.state.log.clear();
    let (x, y) = center(&rt, "b");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    let focused: Vec<_> = (rt.elements().into_iter())
        .filter(|e| e.focused)
        .map(|e| e.key)
        .collect();
    assert_eq!(focused, [Some("b".to_owned())]);
    assert_eq!(rt.state.log, ["drag b Down", "drag b Up", "press b"]);
    // Focus going outside is heard.
    focus(&mut rt, "outside");
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("within false")
    );
}

#[test]
fn enter_and_space_on_a_port_reach_its_key_handler_then_its_press() {
    let mut rt = run(plain());
    focus(&mut rt, "a");
    rt.state.log.clear();
    for key in [Key::Enter, Key::Text(" ".into())] {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
    }
    assert_eq!(
        rt.state.log,
        ["key a Enter", "press a", "key a Text(\" \")", "press a"]
    );
}

#[test]
fn an_announcement_made_in_a_read_of_the_elements_is_heard() {
    let mut rt = run(Rig {
        say_later: true,
        ..plain()
    });
    focus(&mut rt, "a");
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    fn status(v: &Value) -> Option<&Value> {
        if v["role"] == "status" && v.get("key").is_none() {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(status)
    }
    let tree = rt.accessibility_json();
    let said = status(&tree).expect("a status node");
    assert_eq!(said["name"], "Connecting from a.");
    assert_eq!(said["states"], rune::rune_json::json!(["live-assertive"]));
}

#[test]
fn an_element_s_click_slop_is_where_its_press_gives_way_to_a_drag() {
    for (by, pressed) in [
        ((12.0, 12.0), true),
        ((-12.0, 5.0), true),
        ((12.5, 0.0), false),
        ((0.0, 13.0), false),
    ] {
        let mut rt = run(Rig {
            slop: Some(12.0),
            ..plain()
        });
        mouse_drag(&mut rt, by);
        assert_eq!(presses(&rt).contains(&"press a"), pressed, "{by:?}");
        assert!(presses(&rt).contains(&"drag a Move"), "{by:?}");
    }
}

#[test]
fn the_last_frame_marks_an_inert_port_unfocusable_and_one_off_the_tab_order_focusable() {
    let read = |rig: Rig| {
        let rt = run(rig);
        let b = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("b"));
        b.map(|b| (b.inert, b.focusable, b.disabled))
    };
    assert_eq!(read(plain()), Some((false, true, false)));
    assert_eq!(
        read(Rig {
            b_inert: true,
            ..plain()
        }),
        Some((true, false, false))
    );
    assert_eq!(
        read(Rig {
            b_off_tab: true,
            ..plain()
        }),
        Some((false, true, false))
    );
}
