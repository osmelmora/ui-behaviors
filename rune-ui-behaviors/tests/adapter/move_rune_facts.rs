use crate::common;

use common::drive::{FRAME, focus, node, rect};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, Runtime, Tx, col, el};

#[derive(Default)]
struct Rig {
    x: f32,
    offset: f32,
    instant: bool,
    keys: Vec<(Key, bool, bool)>,
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let item = el()
        .key("item")
        .role("group")
        .label("Item")
        .focusable(true)
        .size(40.0, 40.0)
        .absolute(s.x, 20.0)
        .offset(s.offset, 0.0)
        .on_key(|s: &mut Rig, ev: &KeyEvent, tx: &mut Tx| {
            s.keys.push((ev.key.clone(), ev.mods.alt, ev.mods.shift));
            if ev.key == Key::Right {
                s.x += 40.0;
                if s.instant {
                    tx.instant();
                }
            }
            true
        })
        .on_drag(|s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
            if s.instant {
                tx.instant();
            }
            match d.phase {
                Phase::Move => s.offset = d.dx,
                Phase::Up => {
                    s.x += s.offset;
                    s.offset = 0.0;
                }
                Phase::Down => {}
            }
        });
    col().child(el().key("board").size(300.0, 200.0).child(item))
}

fn run(instant: bool) -> Runtime<Rig> {
    let rig = Rig {
        x: 20.0,
        instant,
        ..Rig::default()
    };
    let mut rt = Runtime::new(rig, view, (300.0, 200.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn alt_with_an_arrow_reaches_the_focused_elements_on_key_with_alt_and_shift() {
    let mut rt = run(true);
    focus(&mut rt, "item");
    for shift in [false, true] {
        let mods = Mods {
            alt: true,
            shift,
            ..Mods::default()
        };
        rt.key(KeyEvent {
            key: Key::Down,
            mods,
        });
        rt.frame(FRAME);
    }
    assert_eq!(
        rt.state.keys,
        [(Key::Down, true, false), (Key::Down, true, true)]
    );
}

#[test]
fn a_focusable_group_that_drags_offers_focus_and_no_click() {
    let mut rt = run(true);
    let item = node(&rt, "item");
    assert_eq!(item["role"], "group");
    assert_eq!(actions(&item), ["focus"]);
    assert!(!rt.accessibility_action("item", Action::Click, None));
}

#[test]
fn a_drag_lands_an_element_it_moves_and_whose_offset_it_clears_at_once() {
    let mut rt = run(false);
    rt.pointer_move(40.0, 40.0);
    rt.pointer_down(40.0, 40.0);
    rt.frame(FRAME);
    rt.pointer_move(80.0, 40.0);
    rt.frame(FRAME);
    assert_eq!(rect(&rt, "item")[0], 60.0, "drawn moved by its offset");
    rt.pointer_up(80.0, 40.0);
    rt.frame(FRAME);
    assert_eq!(
        rect(&rt, "item")[0],
        60.0,
        "laid out where the offset drew it"
    );
    assert_eq!(rt.state.x, 60.0);
}

#[test]
fn an_element_a_key_moves_springs_there_unless_the_commit_is_instant() {
    for instant in [false, true] {
        let mut rt = run(instant);
        focus(&mut rt, "item");
        rt.key(KeyEvent {
            key: Key::Right,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        let x = rect(&rt, "item")[0];
        assert_eq!(x == 60.0, instant, "instant {instant}: drawn at {x}");
    }
}
