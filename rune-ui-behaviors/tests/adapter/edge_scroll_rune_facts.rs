//! What Rune does with a scroll area while an `El::on_drag` press holds the pointer near its
//! edge, and what the drag adapters read to follow the content.

use crate::common;

use common::drive::{FRAME, rect};
use rune::{
    Cx, Drag, DragAutoScroll, El, Env, Key, KeyEvent, Mods, Phase, Runtime, ScrollSpec, Tx, col, el,
};

#[derive(Clone, Debug, PartialEq)]
struct Sample {
    phase: &'static str,
    window: [f32; 2],
    travel: [f32; 2],
    local: f32,
}

#[derive(Default)]
struct Rig {
    edges: Option<DragAutoScroll>,
    log: Vec<Sample>,
    /// What each handler's `Tx::read_layout` gave for the mark and for the area.
    reads: Vec<[Option<[f32; 4]>; 2]>,
    /// An element this far down the content, in the area itself or in an empty element there.
    below: Option<(f32, Parent)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Parent {
    Area,
    Mark,
}

const TOP: f32 = 100.0;
const BOTTOM: f32 = 300.0;
const FURTHEST: f32 = 600.0;

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let content =
        el().key("content")
            .size(200.0, 800.0)
            .on_drag(|s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
                s.log.push(Sample {
                    phase: match (d.phase, d.cancelled()) {
                        (Phase::Down, _) => "down",
                        (Phase::Move, _) => "move",
                        (Phase::Up, false) => "up",
                        (Phase::Up, true) => "cancelled",
                    },
                    window: d.window_point(),
                    travel: [d.dx, d.dy],
                    local: d.y,
                });
                tx.read_layout("mark", |s: &mut Rig, mark, tx: &mut Tx| {
                    s.reads.push([mark, None]);
                    tx.live_only();
                });
                tx.read_layout("area", |s: &mut Rig, area, _: &mut Tx| {
                    if let Some(read) = s.reads.last_mut() {
                        read[1] = area;
                    }
                });
            });
    let below = |at: f32| el().key("below").absolute(0.0, at).size(20.0, 20.0);
    let inside = |parent| {
        s.below
            .filter(|(_, p)| *p == parent)
            .map(|(at, _)| below(at))
    };
    let mark = el()
        .key("mark")
        .absolute(0.0, 0.0)
        .inert()
        .a11y_hidden()
        .children(inside(Parent::Mark));
    let mut area = col()
        .key("area")
        .size(200.0, BOTTOM - TOP)
        .scroll(ScrollSpec::default())
        .child(content)
        .child(mark)
        .children(inside(Parent::Area));
    if let Some(edges) = s.edges {
        area = area.scroll_drag_auto_scroll(edges);
    }
    col()
        .size(200.0, 400.0)
        .child(el().size(200.0, TOP))
        .child(area)
}

fn run(rig: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(rig, view, (200.0, 400.0), Env::default());
    frames(&mut rt, 2);
    rt
}

fn on() -> Option<DragAutoScroll> {
    Some(DragAutoScroll::default().on_pointer_drag(true))
}

fn turned_on() -> Runtime<Rig> {
    run(Rig {
        edges: on(),
        ..Rig::default()
    })
}

fn frames(rt: &mut Runtime<Rig>, count: usize) {
    for _ in 0..count {
        rt.frame(FRAME);
    }
}

fn scrolled(rt: &Runtime<Rig>) -> f32 {
    TOP - rect(rt, "content")[1]
}

/// Presses `inside` points from the area's bottom edge, moves the pointer a point sideways and
/// runs `count` frames.
fn hold(rt: &mut Runtime<Rig>, inside: f32, count: usize) {
    rt.pointer_move(50.0, BOTTOM - inside);
    rt.pointer_down(50.0, BOTTOM - inside);
    rt.frame(FRAME);
    rt.pointer_move(51.0, BOTTOM - inside);
    frames(rt, count);
}

#[test]
fn an_area_scrolls_under_a_held_drag_only_once_it_turns_that_on_and_the_pointer_moves() {
    let mut rt = run(Rig::default());
    hold(&mut rt, 10.0, 20);
    assert_eq!(scrolled(&rt), 0.0, "the default");

    let mut rt = turned_on();
    rt.pointer_move(50.0, BOTTOM - 10.0);
    rt.pointer_down(50.0, BOTTOM - 10.0);
    frames(&mut rt, 20);
    assert_eq!(scrolled(&rt), 0.0, "a press that never moved");
    rt.pointer_move(50.0, BOTTOM - 9.0);
    frames(&mut rt, 20);
    assert!(
        scrolled(&rt) > 100.0,
        "a point is enough: {}",
        scrolled(&rt)
    );
}

#[test]
fn turning_it_on_under_a_still_pointer_waits_for_the_pointers_next_move() {
    let mut rt = run(Rig::default());
    hold(&mut rt, 10.0, 2);
    rt.update(|s, _| s.edges = on());
    frames(&mut rt, 20);
    assert_eq!(scrolled(&rt), 0.0);
    rt.pointer_move(50.0, BOTTOM - 10.0);
    frames(&mut rt, 20);
    assert!(scrolled(&rt) > 100.0, "{}", scrolled(&rt));
}

#[test]
fn the_zone_is_48_points_and_the_speed_grows_as_its_square_up_to_900_a_second() {
    for (inside, expected) in [(49.0_f32, 0.0_f32), (24.0, 225.0), (12.0, 506.25)] {
        let mut rt = turned_on();
        hold(&mut rt, inside, 11);
        let before = scrolled(&rt);
        frames(&mut rt, 10);
        let speed = (scrolled(&rt) - before) / (10.0 * FRAME as f32);
        assert!((speed - expected).abs() < 1.0, "{inside} inside: {speed}");
    }
}

#[test]
fn each_step_sends_the_drag_a_move_at_the_still_pointer_with_its_new_place_in_the_content() {
    let mut rt = turned_on();
    hold(&mut rt, 10.0, 1);
    let from = rt.state.log.len();
    frames(&mut rt, 10);
    let sent = &rt.state.log[from..];
    assert!(sent.len() >= 9, "{sent:?}");
    let still = |s: &Sample| {
        s.phase == "move" && s.window == [51.0, BOTTOM - 10.0] && s.travel == [1.0, 0.0]
    };
    assert!(sent.iter().all(still), "{sent:?}");
    assert!(sent.is_sorted_by(|a, b| a.local < b.local), "{sent:?}");
}

#[test]
fn leaving_the_area_a_release_and_escape_each_stop_it() {
    let mut rt = turned_on();
    hold(&mut rt, 10.0, 5);
    rt.pointer_move(51.0, BOTTOM + 10.0);
    rt.frame(FRAME);
    let left = scrolled(&rt);
    frames(&mut rt, 10);
    assert_eq!(scrolled(&rt), left, "outside the area");
    rt.pointer_move(51.0, BOTTOM - 10.0);
    frames(&mut rt, 5);
    assert!(scrolled(&rt) > left, "back in the area");
    rt.pointer_up(51.0, BOTTOM - 10.0);
    rt.frame(FRAME);
    let released = scrolled(&rt);
    frames(&mut rt, 10);
    assert_eq!(scrolled(&rt), released, "released");

    let mut rt = turned_on();
    hold(&mut rt, 10.0, 5);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    let escaped = scrolled(&rt);
    frames(&mut rt, 10);
    assert_eq!(scrolled(&rt), escaped, "Escape");
    assert_eq!(rt.state.log.last().unwrap().phase, "cancelled");
}

#[test]
fn an_area_scrolls_as_far_as_its_own_children_reach_and_not_as_far_as_theirs() {
    for (parent, furthest) in [(Parent::Mark, FURTHEST), (Parent::Area, 820.0)] {
        let mut rt = run(Rig {
            edges: on(),
            below: Some((1000.0, parent)),
            ..Rig::default()
        });
        hold(&mut rt, 10.0, 300);
        assert_eq!(scrolled(&rt), furthest);
    }
}

#[test]
fn a_child_of_an_empty_element_that_scrolled_out_of_view_still_shows() {
    let mut rt = run(Rig {
        edges: on(),
        below: Some((700.0, Parent::Mark)),
        ..Rig::default()
    });
    hold(&mut rt, 10.0, 300);
    let drawn = rt.elements();
    let visible = |key: &str| {
        let e = drawn.iter().find(|e| e.key.as_deref() == Some(key));
        e.expect(key).visible
    };
    assert_eq!(visible("mark")[3], 0.0);
    assert_eq!(visible("below"), [0.0, TOP + 700.0 - FURTHEST, 20.0, 20.0]);
}

/// Both reads run after the handler, where a drag adapter takes its pointer from.
#[test]
fn a_handler_reads_where_an_elements_scrolls_carry_it_and_not_its_own_scroll() {
    let mut rt = turned_on();
    hold(&mut rt, 10.0, 10);
    rt.pointer_move(51.0, 200.0);
    rt.frame(FRAME);
    let at = scrolled(&rt);
    assert!(at > 0.0);
    let read = *rt.state.reads.last().unwrap();
    let off = read[0].unwrap()[1] - (TOP - at);
    assert!(off.abs() < 0.05, "the mark, {off} off");
    assert_eq!(read[1].map(|r| r[1]), Some(TOP), "the area");
}
