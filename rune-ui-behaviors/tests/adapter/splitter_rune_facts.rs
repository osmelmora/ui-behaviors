use crate::common;

use common::drive::{FRAME, center, focus, focused, has, node, plain};
use rune::rune_json::json;
use rune::{Cx, Drag, El, Env, Key, KeyEvent, Phase, Runtime, Tx, col, el, row};

#[derive(Default)]
struct Rig {
    drags: bool,
    hidden: bool,
    emptied: bool,
    log: Vec<String>,
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut Rig, _: &KeyEvent, _: &mut Tx| false)
}

fn grip(s: &Rig) -> El {
    let grip = el()
        .key("grip")
        .size(8.0, 100.0)
        .role("separator")
        .label("Resize")
        .controls("pane")
        .range_value(30.0, 0.0, 100.0)
        .range_step(1.0)
        .on_key(|_: &mut Rig, _: &KeyEvent, _: &mut Tx| false)
        .on_step(|s: &mut Rig, delta, _: &mut Tx| s.log.push(format!("step {delta}")))
        .on_set_value(|s: &mut Rig, value, _: &mut Tx| s.log.push(format!("set {value}")))
        .preserve_focus_on_press(true);
    if !s.drags {
        return grip;
    }
    grip.on_drag(|s: &mut Rig, d: &mut Drag, _: &mut Tx| {
        let phase = match d.phase {
            Phase::Down => "down",
            Phase::Move => "move",
            Phase::Up => "up",
        };
        s.log.push(phase.into());
    })
    .on_double_press(|s: &mut Rig| s.log.push("double".into()))
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let mut pane = el().key("pane").size(100.0, 100.0).label("Pane");
    if s.hidden {
        pane = pane.inert().a11y_hidden();
    }
    if s.emptied {
        pane = el()
            .key("pane")
            .size(0.0, 100.0)
            .child(stop("inside").inert().a11y_hidden());
    }
    col()
        .size(400.0, 400.0)
        .child(stop("before"))
        .child(row().child(pane).child(grip(s)))
        .child(stop("after"))
}

fn run(s: Rig) -> Runtime<Rig> {
    let mut rt = Runtime::new(s, view, (400.0, 400.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn click(rt: &mut Runtime<Rig>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

#[test]
fn a_separator_with_a_drag_reads_as_a_splitter_with_its_value_and_adjust_actions() {
    let rt = run(Rig {
        drags: true,
        ..Rig::default()
    });
    let grip = node(&rt, "grip");
    assert_eq!(
        (
            &grip["role"],
            &grip["range"],
            &grip["controls"],
            &grip["actions"]
        ),
        (
            &json!("splitter"),
            &json!([30.0, 0.0, 100.0, 1.0]),
            &json!(["pane"]),
            &json!(["focus", "increment", "decrement", "set-value"]),
        )
    );
    let rt = run(Rig::default());
    assert_eq!(
        node(&rt, "grip")["role"],
        "splitter",
        "without a drag, a focusable separator is a splitter too. Rune `272a23c` read it as a \
         plain group"
    );
}

#[test]
fn a_press_on_a_focusable_separator_that_preserves_focus_leaves_focus_where_it_was() {
    let mut rt = run(Rig {
        drags: true,
        ..Rig::default()
    });
    focus(&mut rt, "before");
    let at = center(&rt, "grip");
    click(&mut rt, at);
    assert_eq!(focused(&rt), "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "grip(ring)", "it is still a Tab stop");
}

#[test]
fn a_double_press_runs_after_the_second_of_two_whole_drags() {
    let mut rt = run(Rig {
        drags: true,
        ..Rig::default()
    });
    let at = center(&rt, "grip");
    click(&mut rt, at);
    click(&mut rt, at);
    assert_eq!(rt.state.log, ["down", "up", "down", "up", "double"]);
}

#[test]
fn controls_names_nothing_while_its_target_is_hidden_from_the_tree() {
    let rt = run(Rig {
        drags: true,
        hidden: true,
        ..Rig::default()
    });
    assert!(!has(&rt, "pane"));
    assert_eq!(node(&rt, "grip")["controls"], json!(null));
}

#[test]
fn controls_names_a_target_at_zero_size_whose_content_is_hidden_and_inert() {
    let mut rt = run(Rig {
        drags: true,
        emptied: true,
        ..Rig::default()
    });
    assert_eq!(node(&rt, "pane")["bounds"][2], json!(0.0));
    assert!(!has(&rt, "inside"));
    assert_eq!(node(&rt, "grip")["controls"], json!(["pane"]));
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "grip(ring)", "Tab skips the inert content");
}
