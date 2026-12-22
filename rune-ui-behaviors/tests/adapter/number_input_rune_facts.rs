use crate::common;

use std::time::Duration;

use common::drive::{FRAME, center, focus, focused, node, plain, states, typed};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::{
    Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, PhysicalInput, Runtime, TextEdit, TextStyle, Tx,
    col, el, text_input,
};

#[derive(Default)]
struct S {
    edit: TextEdit,
    log: Vec<String>,
    take_keys: bool,
    invalid: bool,
    refuse_letters: bool,
    kept_caret: (usize, usize),
}

fn field(s: &S) -> El {
    text_input(&s.edit, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("field")
        .role("spinbutton")
        .label("Amount")
        .size(160.0, 24.0)
        .range_value(5.0, 0.0, 10.0)
        .range_step(1.0)
        .invalid(s.invalid)
        .on_edit(|s: &mut S| &mut s.edit)
        .on_input_change(|s: &mut S, _: &mut Tx| {
            s.log.push(format!("change:{}", s.edit.text));
            if s.refuse_letters && s.edit.text.contains('x') {
                s.edit.replace_text(s.edit.text.replace('x', ""));
                s.edit.set_selection(s.kept_caret.0, s.kept_caret.1);
            }
        })
        .on_input_selection(|s: &mut S, _: &mut Tx| {
            s.log.push(format!(
                "caret:{}:{}:{}",
                s.edit.text, s.edit.anchor, s.edit.focus
            ));
            s.kept_caret = (s.edit.anchor, s.edit.focus);
        })
        .on_input_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("key:{:?}", ev.key));
            s.take_keys
        })
        .on_key_up(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("up:{:?}", ev.key));
            true
        })
        .on_step(|s: &mut S, delta, tx: &mut Tx| {
            s.log.push(format!("step:{delta}:by_keys={}", tx.by_keys()))
        })
        .on_set_value(|s: &mut S, value, _: &mut Tx| s.log.push(format!("set:{value}")))
        .on_focus_change(|s: &mut S, focused, _: &mut Tx| s.log.push(format!("focus:{focused}")))
}

fn stepper(disabled: bool) -> El {
    el().key("inc")
        .role("button")
        .label("Increase")
        .size(40.0, 24.0)
        .controls("field")
        .focusable(false)
        .preserve_focus_on_press(true)
        .disabled(disabled)
        .on_drag(|s: &mut S, d: &mut Drag, tx: &mut Tx| {
            let on_it = (0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y);
            let what = match d.phase {
                Phase::Down => format!("down:shift={}", tx.mods().shift),
                Phase::Move if tx.drag_repeat() => format!("repeat:on_it={on_it}"),
                Phase::Move => format!("move:on_it={on_it}"),
                Phase::Up => format!("up:cancelled={}", d.cancelled()),
            };
            s.log.push(what);
            if d.phase == Phase::Down || tx.drag_repeat() {
                tx.drag_repeat_after(Duration::from_millis(100));
            }
        })
        .on_press(|s: &mut S, tx: &mut Tx| {
            s.log
                .push(format!("press:at_point={}", tx.press_point().is_some()))
        })
}

fn sentinel(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(40.0, 20.0)
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    col()
        .size(300.0, 200.0)
        .child(sentinel("before"))
        .child(field(s))
        .child(stepper(false))
        .child(stepper(true).key("off"))
        .child(sentinel("after"))
}

fn runtime(take_keys: bool) -> Runtime<S> {
    let mut rt = Runtime::new(
        S {
            edit: TextEdit::new("5"),
            take_keys,
            ..S::default()
        },
        view,
        (300.0, 200.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt
}

fn take(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn down(rt: &mut Runtime<S>, key: &str) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    (x, y)
}

fn up(rt: &mut Runtime<S>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

fn wait(rt: &mut Runtime<S>, frames: usize) {
    for _ in 0..frames {
        rt.frame(FRAME);
    }
}

#[test]
fn a_spinbutton_text_field_reads_its_text_as_value_its_range_with_step_and_invalid() {
    let mut rt = runtime(false);
    let read = node(&rt, "field");
    assert_eq!(read["role"], "spin-button");
    assert_eq!(read["name"], "Amount");
    assert_eq!(read["value"], "5", "its text");
    assert_eq!(read["range"], rune::rune_json::json!([5.0, 0.0, 10.0, 1.0]));
    assert!(!states(&read).contains(&"invalid"));
    rt.update(|s, _| s.invalid = true);
    rt.frame(FRAME);
    assert!(states(&node(&rt, "field")).contains(&"invalid"));
}

#[test]
fn the_fields_key_handler_hears_every_key_first_and_one_it_takes_reaches_nothing_else() {
    let mut rt = runtime(true);
    focus(&mut rt, "field");
    take(&mut rt);
    for key in [
        Key::Up,
        Key::Down,
        Key::PageUp,
        Key::PageDown,
        Key::Home,
        Key::End,
        Key::Enter,
        Key::Escape,
    ] {
        plain(&mut rt, key);
    }
    assert_eq!(
        take(&mut rt),
        [
            "key:Up",
            "key:Down",
            "key:PageUp",
            "key:PageDown",
            "key:Home",
            "key:End",
            "key:Enter",
            "key:Escape"
        ]
    );
    assert_eq!(
        focused(&rt),
        "field(ring)",
        "a taken Escape leaves the field focused"
    );
}

#[test]
fn a_key_the_field_passes_reaches_on_step_by_keys_and_an_escape_it_passes_blurs_it() {
    let mut rt = runtime(false);
    focus(&mut rt, "field");
    take(&mut rt);
    for key in [Key::Up, Key::PageDown, Key::Home] {
        plain(&mut rt, key);
    }
    assert_eq!(
        take(&mut rt),
        [
            "key:Up",
            "step:1:by_keys=true",
            "key:PageDown",
            "step:-10:by_keys=true",
            "key:Home",
            "caret:5:0:0"
        ],
        "Home without a step limit moves the caret"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(take(&mut rt), ["key:Escape", "focus:false"]);
    assert_eq!(focused(&rt), "");
}

#[test]
fn the_field_hears_its_key_releases() {
    let mut rt = runtime(true);
    focus(&mut rt, "field");
    take(&mut rt);
    plain(&mut rt, Key::Up);
    rt.key_up(KeyEvent::from(Key::Up));
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["key:Up", "up:Up"]);
}

#[test]
fn assistive_steps_reach_on_step_not_by_keys_a_number_reaches_on_set_value_within_the_range_and_text_focuses_and_edits()
 {
    let mut rt = runtime(false);
    focus(&mut rt, "before");
    take(&mut rt);
    assert!(rt.accessibility_action("field", Ak::Increment, None));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("field", Ak::Decrement, None));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("field", Ak::SetValue, Some(ActionData::NumericValue(7.4))));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("field", Ak::SetValue, Some(ActionData::NumericValue(20.0))));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("field", Ak::SetValue, Some(ActionData::Value("3".into()))));
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        [
            "step:1:by_keys=false",
            "step:-1:by_keys=false",
            "set:7.4",
            "set:10",
            "focus:true",
            "change:3"
        ],
        "a number past the range arrives clamped, and text focuses the field first"
    );
    assert_eq!(focused(&rt), "field(ring)");
}

#[test]
fn an_edit_put_back_in_the_change_handler_keeps_the_caret_set_there_and_the_selection_handler_reads_it()
 {
    let mut rt = runtime(false);
    rt.update(|s, _| s.refuse_letters = true);
    focus(&mut rt, "field");
    rt.update(|s, _| {
        s.edit.set_caret(0);
        s.kept_caret = (0, 0);
    });
    rt.frame(FRAME);
    take(&mut rt);
    typed(&mut rt, "x");
    assert_eq!(
        take(&mut rt),
        ["key:Text(\"x\")", "change:x5"],
        "a caret put back where it was is no caret move"
    );
    assert_eq!((rt.state.edit.text.as_str(), rt.state.edit.focus), ("5", 0));
    typed(&mut rt, "1");
    assert_eq!(
        take(&mut rt),
        ["key:Text(\"1\")", "change:15", "caret:15:1:1"],
        "an edit kept moves the caret after its change"
    );
}

#[test]
fn a_pointers_press_runs_the_drag_then_the_press_at_a_point_and_assistive_click_only_the_press_with_none()
 {
    let mut rt = runtime(false);
    take(&mut rt);
    let at = down(&mut rt, "inc");
    up(&mut rt, at);
    assert_eq!(
        take(&mut rt),
        [
            "down:shift=false",
            "up:cancelled=false",
            "press:at_point=true"
        ]
    );
    assert!(rt.accessibility_action("inc", Ak::Click, None));
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["press:at_point=false"]);
}

#[test]
fn a_stepper_that_takes_no_focus_and_preserves_it_leaves_the_field_focused_and_is_no_tab_stop() {
    let mut rt = runtime(false);
    focus(&mut rt, "field");
    take(&mut rt);
    let at = down(&mut rt, "inc");
    up(&mut rt, at);
    assert!(!take(&mut rt).iter().any(|line| line.starts_with("focus:")));
    assert_eq!(
        focused(&rt),
        "field",
        "the field keeps focus and drops its ring"
    );

    focus(&mut rt, "before");
    let at = down(&mut rt, "inc");
    up(&mut rt, at);
    assert_eq!(focused(&rt), "before", "it moves no focus of its own");

    focus(&mut rt, "field");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn a_disabled_stepper_offers_no_action_and_runs_no_click_but_its_handlers_still_hear_a_pointer() {
    let mut rt = runtime(false);
    let read = node(&rt, "off");
    assert!(states(&read).contains(&"disabled"));
    assert!(read["actions"].as_array().is_none_or(|a| a.is_empty()));
    take(&mut rt);
    let at = down(&mut rt, "off");
    up(&mut rt, at);
    rt.accessibility_action("off", Ak::Click, None);
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        [
            "down:shift=false",
            "up:cancelled=false",
            "press:at_point=true"
        ],
        "assistive technology's Click on a disabled stepper runs nothing"
    );
}

#[test]
fn shift_held_with_a_press_shows_in_the_drags_modifiers() {
    let mut rt = runtime(false);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rt.physical_input(PhysicalInput::Modifiers(shift));
    rt.frame(FRAME);
    take(&mut rt);
    let at = down(&mut rt, "inc");
    up(&mut rt, at);
    assert_eq!(take(&mut rt)[0], "down:shift=true");
}

#[test]
fn a_held_press_off_the_stepper_still_repeats_with_the_pointer_off_it() {
    let mut rt = runtime(false);
    take(&mut rt);
    let at = down(&mut rt, "inc");
    let (x, y) = center(&rt, "after");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    wait(&mut rt, 8);
    up(&mut rt, at);
    let log = take(&mut rt);
    assert_eq!(log[0], "down:shift=false");
    assert_eq!(log[1], "move:on_it=false");
    assert!(log.contains(&"repeat:on_it=false".to_owned()), "{log:?}");
    assert!(!log.contains(&"repeat:on_it=true".to_owned()), "{log:?}");
}

#[test]
fn escape_during_a_held_press_cancels_it_and_never_reaches_the_focused_field() {
    let mut rt = runtime(true);
    focus(&mut rt, "field");
    take(&mut rt);
    down(&mut rt, "inc");
    plain(&mut rt, Key::Escape);
    wait(&mut rt, 10);
    assert_eq!(
        take(&mut rt),
        ["down:shift=false", "up:cancelled=true"],
        "the cancel takes the Escape"
    );
    assert_eq!(focused(&rt), "field", "the press dropped the ring");
}

mod in_a_modal {
    use super::*;

    #[derive(Default)]
    struct M {
        edit: TextEdit,
        dismissals: usize,
        heard: usize,
    }

    fn view(s: &M, _: &mut Cx<M>) -> El {
        let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("field")
            .role("spinbutton")
            .label("Amount")
            .size(160.0, 24.0)
            .on_edit(|s: &mut M| &mut s.edit)
            .on_input_key(|s: &mut M, _: &KeyEvent, _: &mut Tx| {
                s.heard += 1;
                false
            });
        col().size(300.0, 200.0).child(
            col()
                .key("dialog")
                .role("dialog")
                .label("Edit")
                .size(200.0, 100.0)
                .child(field)
                .modal(true, |s: &mut M| s.dismissals += 1),
        )
    }

    #[test]
    fn an_escape_the_fields_key_handler_passes_reaches_the_modals_dismissal() {
        let mut rt = Runtime::new(
            M {
                edit: TextEdit::new("5"),
                ..M::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "field");
        plain(&mut rt, Key::Escape);
        assert_eq!((rt.state.heard, rt.state.dismissals), (1, 1));
    }
}
