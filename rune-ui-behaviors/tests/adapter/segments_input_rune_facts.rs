//! The Rune `0424025` text-field behavior `SegmentsInput` relies on: which edits reach the
//! change handler, where a caret the selection handler sets stays, that a focus move reaches
//! the next key of the same frame, and what an empty field says. Facts 1 and 3 carry the
//! design: without them a typed digit is lost or lands in the wrong segment.
//!
//! Pinned elsewhere: a step, a number and text from assistive technology, and keys that reach
//! the key handler before a step, in `number_input_rune_facts`. Enter passed on presses the
//! default button once, in `date_picker_rune_facts` f12. Hidden separators add no nodes, in
//! `otp_input_rune_facts` F20.

use crate::common;

use common::drive::{FRAME, SHIFT, button, focus, focused, node, rect};
use rune::rune_a11y::{Action, ActionData};
use rune::{
    Color, Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, Tx, col, row, text,
    text_input,
};

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

const KEYS: [&str; 3] = ["a", "b", "c"];

#[derive(Default)]
struct S {
    edits: [TextEdit; 3],
    log: Vec<String>,
    /// The selection handler puts the caret after the text.
    caret_at_end: bool,
    /// A change in one field focuses the next one.
    advance: bool,
    read_only: bool,
}

fn field(s: &S, i: usize) -> El {
    let key = KEYS[i];
    text_input(&s.edits[i], TextStyle::new(14.0, 400.0))
        .single_line()
        .key(key)
        .role("spinbutton")
        .label(key)
        .size(60.0, 24.0)
        .range_value(s.edits[i].text.parse().unwrap_or(f64::NAN), 1.0, 12.0)
        .description(if s.edits[i].text.is_empty() {
            "Empty"
        } else {
            ""
        })
        .placeholder("mm", Color::BLACK)
        .read_only(s.read_only)
        .on_edit(move |s: &mut S| &mut s.edits[i])
        .on_input_change(move |s: &mut S, tx: &mut Tx| {
            let by_keys = tx.by_keys();
            s.log
                .push(format!("{key} change:{}:keys={by_keys}", s.edits[i].text));
            if s.advance && i + 1 < KEYS.len() {
                tx.focus(KEYS[i + 1], by_keys);
            }
        })
        .on_input_selection(move |s: &mut S, _: &mut Tx| {
            let end = s.edits[i].text.len();
            if s.caret_at_end {
                s.edits[i].set_caret(end);
            }
        })
        .on_input_key(move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("{key} key:{:?}", ev.key));
            false
        })
        .on_set_value(move |s: &mut S, value, _: &mut Tx| s.log.push(format!("{key} set:{value}")))
        .on_focus_change(move |s: &mut S, focused, _: &mut Tx| {
            s.log.push(format!("{key} focus:{focused}"));
        })
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let slash = |key: &'static str| text("/").key(key).size(20.0, 24.0).a11y_hidden();
    let group = row()
        .key("group")
        .role("group")
        .label("Date")
        .on_background_press(|s: &mut S, tx: &mut Tx| {
            let x = tx.press_point().map(|p| p.window_x);
            s.log.push(format!("background:{x:?}"));
        })
        .preserve_focus_on_press(true)
        .children([
            field(s, 0),
            slash("slash"),
            field(s, 1),
            slash("dash"),
            field(s, 2),
        ]);
    col()
        .size(300.0, 200.0)
        .child(button("before"))
        .child(group)
        .child(button("after"))
}

fn runtime(texts: [&str; 3], setup: impl FnOnce(&mut S)) -> Runtime<S> {
    let mut s = S {
        edits: texts.map(TextEdit::new),
        ..S::default()
    };
    setup(&mut s);
    let mut rt = Runtime::new(s, view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    rt
}

fn focused_at(texts: [&str; 3], key: &'static str, setup: impl FnOnce(&mut S)) -> Runtime<S> {
    let mut rt = runtime(texts, setup);
    focus(&mut rt, key);
    take(&mut rt);
    rt
}

fn take(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn changes(rt: &mut Runtime<S>) -> Vec<String> {
    let mut log = take(rt);
    log.retain(|line| line.contains("change:"));
    log
}

fn digit(text: &str) -> KeyEvent {
    KeyEvent::from(Key::Text(text.into()))
}

fn texts(rt: &Runtime<S>) -> [&str; 3] {
    [0, 1, 2].map(|i| rt.state.edits[i].text.as_str())
}

fn selection(rt: &Runtime<S>, i: usize) -> (usize, usize) {
    (rt.state.edits[i].anchor, rt.state.edits[i].focus)
}

/// Fact 1. Why the caret stays after the text: over a selection, a digit equal to the text
/// changes nothing, so no handler hears it.
#[test]
fn a_digit_typed_over_the_same_digit_reaches_no_change_handler_and_one_typed_after_it_does() {
    let mut rt = focused_at(["1", "", ""], "a", |_| {});
    rt.update(|s, _| s.edits[0].set_selection(0, 1));
    rt.frame(FRAME);
    take(&mut rt);
    rt.key(digit("1"));
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["a key:Text(\"1\")"], "selected");
    assert_eq!(texts(&rt)[0], "1");

    let mut rt = focused_at(["1", "", ""], "a", |_| {});
    assert_eq!(
        selection(&rt, 0),
        (1, 1),
        "focus leaves the caret at the end"
    );
    rt.key(digit("1"));
    rt.frame(FRAME);
    assert_eq!(changes(&mut rt), ["a change:11:keys=true"]);
}

/// Facts 1 and 8.
#[test]
fn an_input_methods_commit_after_the_text_reaches_the_change_handler_and_is_not_by_keys() {
    let mut rt = focused_at(["1", "", ""], "a", |_| {});
    rt.ime(Ime::Commit("1".into()));
    rt.frame(FRAME);
    assert_eq!(changes(&mut rt), ["a change:11:keys=false"]);

    let mut rt = focused_at(["1", "", ""], "a", |_| {});
    rt.update(|s, _| s.edits[0].set_selection(0, 1));
    rt.frame(FRAME);
    take(&mut rt);
    rt.ime(Ime::Commit("1".into()));
    rt.frame(FRAME);
    assert!(changes(&mut rt).is_empty(), "selected");
}

/// Fact 2.
#[test]
fn a_caret_set_in_the_selection_handler_holds_after_a_press_a_double_press_a_drag_and_select_all() {
    let mut rt = runtime(["2026", "", ""], |s| s.caret_at_end = true);
    let [x, y, w, _] = rect(&rt, "a");
    let at = |rt: &mut Runtime<S>, dx: f32, down: bool| {
        rt.pointer_move(x + dx, y + 10.0);
        match down {
            true => rt.pointer_down(x + dx, y + 10.0),
            false => rt.pointer_up(x + dx, y + 10.0),
        }
        rt.frame(FRAME);
    };
    for what in ["a press", "a double press", "a triple press"] {
        at(&mut rt, 1.0, true);
        at(&mut rt, 1.0, false);
        rt.frame(FRAME);
        assert_eq!(selection(&rt, 0), (4, 4), "{what}");
    }
    at(&mut rt, 1.0, true);
    for step in 1..6 {
        rt.pointer_move(x + w * step as f32 / 6.0, y + 10.0);
        rt.frame(FRAME);
    }
    at(&mut rt, w - 1.0, false);
    assert_eq!(selection(&rt, 0), (4, 4), "a drag");
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: CMD,
    });
    rt.frame(FRAME);
    assert_eq!(selection(&rt, 0), (4, 4), "select all");
}

/// Fact 3.
#[test]
fn two_digits_in_one_frame_reach_two_fields_when_the_first_moves_focus() {
    let mut rt = focused_at(["", "", ""], "a", |s| s.advance = true);
    rt.key(digit("4"));
    rt.key(digit("5"));
    rt.frame(FRAME);
    assert_eq!(texts(&rt), ["4", "5", ""], "keys");

    let mut rt = focused_at(["", "", ""], "a", |s| s.advance = true);
    rt.ime(Ime::Commit("4".into()));
    rt.ime(Ime::Commit("5".into()));
    rt.frame(FRAME);
    assert_eq!(texts(&rt), ["4", "5", ""], "an input method's commits");
}

/// Facts 4 and 10.
#[test]
fn an_empty_field_says_its_range_without_a_number_its_placeholder_and_its_description() {
    let rt = runtime(["", "5", ""], |_| {});
    let empty = node(&rt, "a");
    assert_eq!(empty["role"], "spin-button");
    let range = rune::rune_json::json!([null, 1.0, 12.0, null]);
    assert_eq!(empty["range"], range, "{empty}");
    assert_eq!(empty["placeholder"], "mm");
    assert_eq!(empty["description"], "Empty");
    let filled = node(&rt, "b");
    assert_eq!(
        filled["range"],
        rune::rune_json::json!([5.0, 1.0, 12.0, null])
    );
    assert_eq!(filled["value"], "5");
    assert!(filled["description"].is_null(), "{filled}");
}

/// Fact 5, for a field without a number yet.
#[test]
fn a_number_from_assistive_technology_reaches_an_empty_field() {
    let mut rt = runtime(["", "", ""], |_| {});
    let seven = Some(ActionData::NumericValue(7.0));
    assert!(rt.accessibility_action("a", Action::SetValue, seven));
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["a set:7"]);
}

/// Fact 7.
#[test]
fn a_press_between_the_fields_reaches_the_group_at_its_point_and_keeps_focus_and_one_on_a_field_does_not()
 {
    let press = |rt: &mut Runtime<S>, key: &str| {
        let (x, y) = common::drive::center(rt, key);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        rt.frame(FRAME);
        x
    };
    let mut rt = focused_at(["", "", ""], "a", |_| {});
    let x = press(&mut rt, "slash");
    assert_eq!(take(&mut rt), [format!("background:{:?}", Some(x))]);
    assert_eq!(focused(&rt), "a", "the field keeps focus");
    press(&mut rt, "b");
    assert_eq!(take(&mut rt), ["a focus:false", "b focus:true"]);

    let group = node(&rt, "group");
    assert_eq!(group["role"], "group");
    let inside = group["children"].as_array().expect("children");
    let inside: Vec<_> = inside.iter().map(|child| &child["key"]).collect();
    assert_eq!(inside, KEYS, "the separators add no nodes");
}

/// Fact 9.
#[test]
fn a_read_only_field_hears_its_keys_and_takes_no_edit() {
    let mut rt = focused_at(["5", "", ""], "a", |s| s.read_only = true);
    rt.key(KeyEvent::from(Key::Up));
    rt.key(digit("1"));
    rt.ime(Ime::Commit("1".into()));
    rt.frame(FRAME);
    let heard = take(&mut rt);
    assert_eq!(heard, ["a key:Up", "a key:Text(\"1\")"]);
    assert_eq!(texts(&rt)[0], "5");
}

/// Shift+Tab and a press end the composition of the field they leave. Focus that its change asks
/// for wins over where they went.
#[test]
fn focus_a_composition_s_end_asks_for_wins_over_the_move_that_ended_it() {
    let landed = |advance: bool, leave: &dyn Fn(&mut Runtime<S>)| {
        let mut rt = focused_at(["", "", ""], "b", |s| s.advance = advance);
        rt.ime(Ime::Preedit("4".into(), None, Vec::new()));
        rt.frame(FRAME);
        assert!(changes(&mut rt).is_empty(), "composing changes no text");
        leave(&mut rt);
        assert_eq!(texts(&rt), ["", "4", ""]);
        focused(&rt)
    };
    let shift_tab = |rt: &mut Runtime<S>| common::drive::key(rt, Key::Tab, SHIFT);
    let press = |rt: &mut Runtime<S>| common::drive::click(rt, "a");
    assert_eq!(
        [landed(false, &shift_tab), landed(false, &press)],
        ["a(ring)", "a"],
        "it asks for none"
    );
    assert_eq!(
        [landed(true, &shift_tab), landed(true, &press)],
        ["c", "c"],
        "it asks for c"
    );
}
