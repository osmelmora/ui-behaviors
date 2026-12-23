//! The Rune `4013600` behavior `Viewport` relies on: which presses, wheels and keys reach a pane
//! from what it holds, what focus on a clipped element scrolls, when a queued read runs, and what
//! a read says about an element's place under a moved and scaled plane.

use crate::common;

use common::drive::{FRAME, center, focused, plain, rect};
use rune::rune_a11y::Action;
use rune::{
    Cx, Drag, El, ElementInfo, Env, Key, KeyEvent, MagnifyEvent, Mods, Phase, PointerButton,
    Runtime, ScrollSpec, TextEdit, TextStyle, Tx, WheelEvent, col, el, text_input,
};

const ZOOM: f32 = 2.0;
const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

/// A focus that reached an element, as its handler and the read it queued saw it.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    key: &'static str,
    ring: bool,
    /// `target` less the plane's, with the scrolls between them taken out at the plane's scale.
    laid: [f32; 4],
    /// `rect` less the plane's, over the plane's scale.
    drawn: [f32; 4],
}

struct Rig {
    log: Vec<String>,
    seen: Vec<Seen>,
    at: [f32; 2],
    springs: bool,
    moves_in_the_read: bool,
    far: [f32; 2],
    added: Option<[f32; 2]>,
    /// A read asks for another.
    looks_again: bool,
    field: TextEdit,
    keys: Vec<Key>,
    wheels: Vec<([f32; 4], Mods)>,
    pinches: Vec<([f32; 3], bool)>,
}

fn place(e: &ElementInfo, from: &ElementInfo) -> ([f32; 4], [f32; 4]) {
    let k = from.scale;
    let scrolled = |axis: usize| (e.scrolled[axis] - from.scrolled[axis]) / k;
    let laid = [
        e.target[0] - from.target[0] - scrolled(0),
        e.target[1] - from.target[1] - scrolled(1),
        e.target[2],
        e.target[3],
    ];
    let drawn = [
        (e.rect[0] - from.rect[0]) / k,
        (e.rect[1] - from.rect[1]) / k,
        e.rect[2] / k,
        e.rect[3] / k,
    ];
    (laid, drawn)
}

fn watched(key: &'static str, el: El) -> El {
    el.key(key)
        .chain_on_focus_within_change(move |_: &mut Rig, focused: bool, tx: &mut Tx| {
            if focused {
                look(key, tx.focus_visible(), tx);
            }
        })
}

fn look(key: &'static str, ring: bool, tx: &mut Tx) {
    tx.read_elements(move |s: &mut Rig, elements: &[ElementInfo], tx: &mut Tx| {
        if std::mem::take(&mut s.looks_again) {
            look(key, ring, tx);
        }
        let keyed = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key));
        let Some(e) = keyed(key) else {
            return;
        };
        let (laid, drawn) = place(e, keyed("plane").unwrap());
        s.seen.push(Seen {
            key,
            ring,
            laid,
            drawn,
        });
        if s.moves_in_the_read {
            s.at = [-500.0, -300.0];
        }
    });
}

fn hears(name: &'static str) -> impl Fn(&mut Rig, &mut Drag, &mut Tx) {
    move |s, d, tx| {
        if d.phase != Phase::Move {
            s.log
                .push(format!("{name} {:?} {:?}", d.phase, tx.button()));
        }
    }
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let rows = (0..10).map(|i| el().key(format!("row-{i}")).size(40.0, 20.0));
    let list = col()
        .key("list")
        .absolute(85.0, 45.0)
        .size(35.0, 30.0)
        .children(rows)
        .child(watched("last", el().size(40.0, 20.0).focusable(true)))
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let mut canvas = el()
        .key("canvas")
        .size(1000.0, 800.0)
        .child(
            el().key("card")
                .absolute(20.0, 10.0)
                .size(40.0, 30.0)
                .on_press(|s: &mut Rig| s.log.push("card pressed".into()))
                .on_drag(hears("card")),
        )
        .child(el().key("plain").absolute(70.0, 10.0).size(40.0, 30.0))
        .child(
            text_input(&s.field, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("field")
                .label("Name")
                .absolute(20.0, 50.0)
                .size(60.0, 24.0)
                .on_edit(|s: &mut Rig| &mut s.field),
        )
        .child(list);
    if let Some([x, y]) = s.added {
        let added = el().absolute(x, y).size(50.0, 30.0).focusable(true);
        canvas = canvas.child(watched("added", added));
    }
    let [x, y] = s.far;
    let far = el().absolute(x, y).size(40.0, 30.0).focusable(true);
    let canvas = canvas.child(watched("far", far));
    let mut plane = el()
        .key("plane")
        .absolute(s.at[0], s.at[1])
        .origin(0.0, 0.0)
        .scale(ZOOM)
        .child(canvas);
    if !s.springs {
        plane = plane.instant_changes();
    }
    let pane = el()
        .key("pane")
        .size(240.0, 160.0)
        .clip_soft(0.0)
        .focusable(true)
        .pointer_buttons([PointerButton::Middle])
        .on_drag(hears("pane"))
        .on_wheel(|s: &mut Rig, ev: WheelEvent, _: &mut Tx| {
            s.wheels.push(([ev.dx, ev.dy, ev.x, ev.y], ev.mods));
            true
        })
        .on_magnify(|s: &mut Rig, ev: MagnifyEvent, _: &mut Tx| {
            s.pinches.push(([ev.delta, ev.x, ev.y], ev.wheel));
            true
        })
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.keys.push(ev.key.clone());
            false
        })
        .child(plane);
    col()
        .key("page")
        .size(300.0, 200.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(el().key("above").size(300.0, 30.0))
        .child(pane)
        .child(el().key("below").size(300.0, 900.0))
}

fn run() -> Runtime<Rig> {
    let rig = Rig {
        log: Vec::new(),
        seen: Vec::new(),
        at: [-10.0, -20.0],
        springs: false,
        moves_in_the_read: false,
        far: [600.0, 500.0],
        added: None,
        looks_again: false,
        field: TextEdit::default(),
        keys: Vec::new(),
        wheels: Vec::new(),
        pinches: Vec::new(),
    };
    let mut rt = Runtime::new(rig, view, (300.0, 200.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn focus(rt: &mut Runtime<Rig>, key: &'static str, ring: bool) {
    rt.update(move |_, tx| tx.focus(key, ring));
    rt.frame(FRAME);
}

fn press(rt: &mut Runtime<Rig>, key: &str, button: PointerButton) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.button_down(x, y, button);
    rt.frame(FRAME);
    rt.pointer_move(x + 12.0, y);
    rt.frame(FRAME);
    rt.button_up(x + 12.0, y, button);
    rt.frame(FRAME);
}

#[test]
fn a_middle_press_on_a_card_that_takes_presses_drives_the_drag_of_the_pane_around_it() {
    let mut rt = run();
    press(&mut rt, "card", PointerButton::Middle);
    assert_eq!(rt.state.log, ["pane Down Middle", "pane Up Middle"]);
    rt.state.log.clear();
    press(&mut rt, "card", PointerButton::Primary);
    assert_eq!(rt.state.log, ["card Down Primary", "card Up Primary"]);
    rt.state.log.clear();
    press(&mut rt, "plain", PointerButton::Primary);
    assert_eq!(rt.state.log, ["pane Down Primary", "pane Up Primary"]);
}

#[test]
fn focus_an_app_moves_onto_an_element_the_pane_clips_scrolls_neither_the_pane_nor_the_page() {
    let mut rt = run();
    let before = (rect(&rt, "plane"), rect(&rt, "pane"));
    focus(&mut rt, "far", true);
    for _ in 0..30 {
        rt.frame(FRAME);
    }
    assert_eq!(focused(&rt), "far(ring)");
    assert_eq!((rect(&rt, "plane"), rect(&rt, "pane")), before);
}

#[test]
fn tab_scrolls_the_page_to_where_the_plane_draws_an_element_after_what_its_read_changed() {
    for (moves, plane_y) in [(false, -20.0), (true, -300.0)] {
        let mut rt = run();
        rt.state.moves_in_the_read = moves;
        let before = rect(&rt, "pane")[1];
        rt.update(|_, tx| tx.focus("last", false));
        rt.frame(FRAME);
        rt.update(|s, _| s.at = [-10.0, -20.0]);
        rt.frame(FRAME);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "far(ring)");
        assert_eq!(rt.state.at[1], plane_y);
        let bottom = before + plane_y + 530.0 * ZOOM;
        assert_eq!(before - rect(&rt, "pane")[1], bottom - 200.0, "{moves}");
    }
}

#[test]
fn a_wheel_with_command_or_control_reaches_on_wheel_in_the_pane_s_points() {
    let mut rt = run();
    let [x, y, _, _] = rect(&rt, "pane");
    let cmd = Mods { cmd: true, ..PLAIN };
    let ctrl = Mods {
        ctrl: true,
        ..PLAIN
    };
    for mods in [PLAIN, cmd, ctrl] {
        let ev = WheelEvent::new(3.0, -7.0).mods(mods);
        rt.wheel_event(ev.at(x + 60.0, y + 40.0));
        rt.frame(FRAME);
        assert_eq!(
            rt.state.wheels.pop(),
            Some(([3.0, -7.0, 60.0, 40.0], mods)),
            "{mods:?}"
        );
    }
}

#[test]
fn a_pinch_reaches_on_magnify_in_the_pane_s_points_from_a_wheel_too() {
    let mut rt = run();
    let [x, y, _, _] = rect(&rt, "pane");
    for wheel in [false, true] {
        let ev = MagnifyEvent::new(0.25).wheel(wheel);
        rt.magnify_event(ev.at(x + 60.0, y + 40.0));
        rt.frame(FRAME);
        assert_eq!(rt.state.pinches.pop(), Some(([0.25, 60.0, 40.0], wheel)));
    }
    assert!(rt.state.wheels.is_empty());
}

#[test]
fn a_plane_with_instant_changes_lands_at_once_in_a_commit_that_animates_the_rest() {
    let card = |rt: &Runtime<Rig>| rect(rt, "card")[0];
    let moved = |springs: bool| {
        let mut rt = run();
        rt.state.springs = springs;
        rt.update(|_, tx| tx.instant());
        rt.frame(FRAME);
        let before = card(&rt);
        rt.update(|s, tx| {
            tx.animated();
            s.at[0] -= 100.0;
        });
        rt.frame(FRAME);
        before - card(&rt)
    };
    assert_eq!(moved(false), 100.0);
    let springing = moved(true);
    assert!(springing < 100.0, "the plane springs: {springing}");
}

#[test]
fn a_read_queued_by_a_focus_change_runs_in_its_frame_and_what_it_changes_is_drawn() {
    let mut rt = run();
    rt.state.moves_in_the_read = true;
    focus(&mut rt, "far", true);
    assert_eq!(rt.state.seen.len(), 1);
    let [x, y, _, _] = rect(&rt, "pane");
    assert_eq!(rect(&rt, "plane")[..2], [x - 500.0, y - 300.0]);
}

#[test]
fn a_read_s_target_places_an_element_out_of_sight_on_the_plane_at_any_scale() {
    let mut rt = run();
    focus(&mut rt, "far", true);
    assert_eq!(rt.state.seen[0].laid, [600.0, 500.0, 40.0, 30.0]);
    assert_eq!(rt.state.seen[0].drawn, rt.state.seen[0].laid);
}

#[test]
fn a_read_places_an_element_where_its_frame_moves_it_and_one_a_read_asks_for_waits_for_the_next() {
    let mut rt = run();
    rt.state.looks_again = true;
    rt.update(|s, tx| {
        s.far = [650.0, 520.0];
        tx.focus("far", true);
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.seen.len(), 1);
    assert_eq!(rt.state.seen[0].laid, [650.0, 520.0, 40.0, 30.0]);
    rt.frame(FRAME);
    assert_eq!(rt.state.seen.len(), 2);
    assert_eq!(rt.state.seen[1].laid, [650.0, 520.0, 40.0, 30.0]);
}

#[test]
fn a_read_lists_an_element_the_focus_s_own_commit_mounted_from_the_next_frame() {
    let mut rt = run();
    rt.state.looks_again = true;
    rt.update(|s, tx| {
        s.added = Some([700.0, 400.0]);
        tx.focus("added", true);
    });
    rt.frame(FRAME);
    assert!(!rt.state.looks_again && rt.state.seen.is_empty());
    rt.frame(FRAME);
    assert_eq!(rt.state.seen[0].laid, [700.0, 400.0, 50.0, 30.0]);
}

#[test]
fn a_read_s_scrolled_counts_a_scroll_on_the_plane_at_the_plane_s_scale_in_sight_or_not() {
    let mut rt = run();
    rt.update(|_, tx| tx.scroll_to_instant("list", 0.0, 180.0));
    rt.frame(FRAME);
    rt.frame(FRAME);
    focus(&mut rt, "last", true);
    let place = [85.0, 45.0 + 200.0 - 180.0, 40.0, 20.0];
    assert_eq!(rt.state.seen[0].laid, place);
    assert_eq!(rt.state.seen[0].drawn, place);
    focus(&mut rt, "pane", true);
    rt.update(|s, _| s.at = [-900.0, -700.0]);
    rt.frame(FRAME);
    focus(&mut rt, "last", true);
    assert_eq!(rt.state.seen[1].laid, place);
}

#[test]
fn focus_shows_its_ring_to_its_handler_for_the_keyboard_and_assistive_focus_not_a_press() {
    let mut rt = run();
    rt.update(|s, _| s.at = [-1100.0, -900.0]);
    rt.frame(FRAME);
    let (x, y) = center(&rt, "far");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "far");
    rt.update(|_, tx| tx.blur());
    rt.frame(FRAME);
    rt.accessibility_action("far", Action::Focus, None);
    rt.frame(FRAME);
    let rings: Vec<bool> = rt.state.seen.iter().map(|s| s.ring).collect();
    assert_eq!(rings, [false, true]);
}

#[test]
fn a_text_field_keeps_the_zoom_keys_it_types() {
    let mut rt = run();
    focus(&mut rt, "field", true);
    for typed in ["+", "-", "0"] {
        plain(&mut rt, Key::Text(typed.into()));
    }
    assert_eq!(rt.state.field.text, "+-0");
    assert!(rt.state.keys.is_empty(), "{:?}", rt.state.keys);
    focus(&mut rt, "pane", true);
    plain(&mut rt, Key::Text("+".into()));
    assert_eq!(rt.state.keys, [Key::Text("+".into())]);
}
