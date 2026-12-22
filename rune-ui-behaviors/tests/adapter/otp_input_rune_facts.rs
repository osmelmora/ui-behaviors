//! The Rune `0424025` text-field behavior `OtpInput` relies on: how an edit, an input method,
//! a paste and a press reach the app, what the field's node says, and that hidden slots add
//! no nodes. F17 also pins why the field has no `max_len`. F21 pins the undo history that
//! tells `OtpInput` an edit's kind.

use crate::common;

use common::drive::{FRAME, focus, focused, has, node};
use rune::{
    ClipboardContent, Cx, El, Env, Ime, InputPress, Key, KeyEvent, Mods, Runtime, TextEdit,
    TextStyle, Tx, col, el, row, text, text_input,
};

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

#[derive(Default)]
struct S {
    edit: TextEdit,
    log: Vec<String>,
    max_len: Option<usize>,
    /// Keeps only ASCII digits, through `amend_text`.
    digits_only: bool,
    /// Selects the character after a collapsed caret.
    snap: bool,
    /// Takes a paste, writing it with `replace_text_recorded`.
    take_paste: bool,
    /// Takes a press, selecting this and focusing the field without the ring.
    press_select: Option<(usize, usize)>,
}

fn state(s: &S) -> String {
    let composing = s.edit.is_composing();
    format!(
        "{}:{}:{}:c={composing}",
        s.edit.text, s.edit.anchor, s.edit.focus
    )
}

fn field(s: &S) -> El {
    let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("field")
        .label("Code")
        .size(200.0, 32.0)
        .on_edit(|s: &mut S| &mut s.edit)
        .on_input_change(|s: &mut S, _: &mut Tx| {
            s.log.push(format!("change:{}", state(s)));
            if s.digits_only {
                let kept: String = s.edit.text.chars().filter(char::is_ascii_digit).collect();
                s.edit.amend_text(kept);
                s.log.push(format!("amended:{}", state(s)));
            }
        })
        .on_input_selection(|s: &mut S, _: &mut Tx| {
            s.log.push(format!("sel:{}", state(s)));
            let at = s.edit.focus;
            if s.snap && s.edit.anchor == at && at < s.edit.text.len() {
                s.edit.set_selection(at, at + 1);
                s.log.push(format!("snapped:{}", state(s)));
            }
        })
        .on_input_paste(|s: &mut S, content: &ClipboardContent, _: &mut Tx| {
            s.log.push(format!("paste:{}:{}", content.text(), state(s)));
            if s.take_paste {
                s.edit.replace_text_recorded(content.text().to_owned());
            }
            s.take_paste
        })
        .on_input_press(|s: &mut S, press: &InputPress, tx: &mut Tx| {
            s.log.push(format!(
                "press:x={}:{}",
                press.pointer().x.round(),
                state(s)
            ));
            let Some((anchor, focus)) = s.press_select else {
                return false;
            };
            s.edit.set_selection(anchor, focus);
            if tx.focused() != Some("field") {
                tx.focus("field", false);
            }
            true
        })
        .on_focus_change(|s: &mut S, focused, _: &mut Tx| {
            s.log.push(format!("focus:{focused}:{}", state(s)));
        });
    match s.max_len {
        Some(n) => field.max_len(n),
        None => field,
    }
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let slot = |i: usize| {
        el().key(format!("slot{i}"))
            .role("button")
            .label(format!("Slot {i}"))
            .size(20.0, 20.0)
            .child(text("x"))
    };
    col()
        .size(300.0, 200.0)
        .child(
            el().key("before")
                .role("button")
                .label("before")
                .focusable(true)
                .size(40.0, 20.0),
        )
        .child(field(s))
        .child(row().key("slots").a11y_hidden().children((0..3).map(slot)))
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    rt
}

fn take(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn key(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
}

fn ime(rt: &mut Runtime<S>, ime: Ime) {
    rt.ime(ime);
    rt.frame(FRAME);
}

fn undo(rt: &mut Runtime<S>) {
    key(rt, Key::Command('z'), CMD);
}

/// F14.
#[test]
fn amend_text_in_the_change_handler_drops_a_refused_character_and_fires_no_selection_event() {
    let mut rt = runtime(S {
        digits_only: true,
        ..S::default()
    });
    focus(&mut rt, "field");
    take(&mut rt);
    key(&mut rt, Key::Text("1".into()), Mods::default());
    key(&mut rt, Key::Text("2".into()), Mods::default());
    take(&mut rt);
    key(&mut rt, Key::Text("a".into()), Mods::default());
    assert_eq!(
        take(&mut rt),
        ["change:12a:3:3:c=false", "amended:12:2:2:c=false"]
    );
    assert_eq!(state(&rt.state), "12:2:2:c=false");
}

/// F15.
#[test]
fn an_input_method_leaves_the_text_alone_while_it_composes_and_its_commit_reaches_the_change_handler_whole()
 {
    let mut rt = runtime(S {
        digits_only: true,
        edit: TextEdit::new("12"),
        ..S::default()
    });
    focus(&mut rt, "field");
    take(&mut rt);
    ime(&mut rt, Ime::Preedit("３".into(), None, Vec::new()));
    assert!(take(&mut rt).iter().all(|line| !line.starts_with("change")));
    assert_eq!(rt.state.edit.text, "12");
    ime(&mut rt, Ime::Commit("３４".into()));
    assert_eq!(
        take(&mut rt),
        ["change:12３４:8:8:c=false", "amended:12:2:2:c=false"]
    );
}

/// F16.
#[test]
fn a_selection_set_in_the_selection_handler_holds_and_fires_no_second_event() {
    let mut rt = runtime(S {
        snap: true,
        edit: TextEdit::new("123456"),
        ..S::default()
    });
    focus(&mut rt, "field");
    take(&mut rt);
    key(&mut rt, Key::Left, Mods::default());
    assert_eq!(
        take(&mut rt),
        ["sel:123456:5:5:c=false", "snapped:123456:5:6:c=false"]
    );
    rt.frame(FRAME);
    assert!(take(&mut rt).is_empty());
    assert_eq!(state(&rt.state), "123456:5:6:c=false");
}

/// F17, rewritten: why `OtpInput` sets no `max_len`. On a full field with one character
/// selected, `max_len` lets one character of a six-character commit through, so a whole code
/// an input method commits never reaches the change handler whole. A paste the handler takes is
/// one step undo takes back.
#[test]
fn max_len_cuts_an_input_methods_commit_before_the_change_handler_and_a_taken_paste_is_one_undo_step()
 {
    let mut rt = runtime(S {
        max_len: Some(6),
        edit: TextEdit::new("123456"),
        ..S::default()
    });
    focus(&mut rt, "field");
    rt.update(|s, _| s.edit.set_selection(2, 3));
    take(&mut rt);
    ime(&mut rt, Ime::Preedit("654321".into(), None, Vec::new()));
    ime(&mut rt, Ime::Commit("654321".into()));
    let heard = take(&mut rt);
    assert!(
        heard.contains(&"change:126456:3:3:c=false".to_owned()),
        "{heard:?}"
    );
    rt.paste("987654");
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["paste:987654:126456:3:3:c=false"]);
    assert_eq!(
        rt.state.edit.text, "126456",
        "a full field takes none of the paste"
    );

    let mut rt = runtime(S {
        take_paste: true,
        edit: TextEdit::new("12"),
        ..S::default()
    });
    focus(&mut rt, "field");
    take(&mut rt);
    rt.paste("654321");
    rt.frame(FRAME);
    let heard = take(&mut rt);
    assert_eq!(
        heard[..2],
        ["paste:654321:12:2:2:c=false", "change:654321:6:6:c=false"]
    );
    undo(&mut rt);
    assert_eq!(rt.state.edit.text, "12");
    key(&mut rt, Key::Command('z'), Mods { shift: true, ..CMD });
    assert_eq!(rt.state.edit.text, "654321");
}

/// F18.
#[test]
fn a_press_the_field_takes_keeps_the_selection_the_handler_sets_through_the_focus_it_asks_for() {
    let mut rt = runtime(S {
        press_select: Some((1, 2)),
        edit: TextEdit::new("123"),
        ..S::default()
    });
    let [x, y, ..] = common::drive::rect(&rt, "field");
    rt.pointer_move(x + 50.0, y + 10.0);
    rt.pointer_down(x + 50.0, y + 10.0);
    rt.frame(FRAME);
    let heard = take(&mut rt);
    assert_eq!(heard[0], "press:x=50:123:3:3:c=false", "field-local");
    assert!(
        heard.contains(&"focus:true:123:1:2:c=false".to_owned()),
        "{heard:?}"
    );
    rt.pointer_up(x + 50.0, y + 10.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(state(&rt.state), "123:1:2:c=false");
    assert_eq!(focused(&rt), "field", "no ring");
}

/// F19.
#[test]
fn the_fields_node_is_a_named_text_input_whose_value_is_the_text_and_whose_selection_is_the_editors()
 {
    let mut rt = runtime(S {
        snap: true,
        edit: TextEdit::new("123456"),
        ..S::default()
    });
    focus(&mut rt, "field");
    key(&mut rt, Key::Left, Mods::default());
    let field = node(&rt, "field");
    assert_eq!(field["role"], "text-input");
    assert_eq!(field["name"], "Code");
    assert_eq!(field["value"], "123456");
    assert_eq!(field["selection"], rune::rune_json::json!([1, 5, 1, 6]));
    let actions = field["actions"].to_string();
    for action in ["set-value", "replace-selected-text", "set-text-selection"] {
        assert!(actions.contains(action), "{action} in {actions}");
    }
}

/// F20.
#[test]
fn slots_under_a11y_hidden_add_no_nodes_but_are_drawn() {
    let rt = runtime(S::default());
    for key in ["slots", "slot0", "slot1", "slot2"] {
        assert!(!has(&rt, key), "{key} has a node");
        assert!(common::drive::drawn(&rt, key), "{key} is drawn");
    }
    let tree = rt.accessibility_json().to_string();
    assert!(!tree.contains("Slot 0"), "{tree}");
}

/// The newest undo step and the format's version, from `history_json(1, 0)` as `OtpInput`
/// reads it: the selection before the step as `(anchor, focus)`, the text's length before and
/// after it, and `v`.
fn newest_step(edit: &TextEdit) -> ((u64, u64), u64, u64, u64) {
    let history = edit.history_json(1, 0).expect("a history");
    let step = &history["undo"][0];
    let at = |v: &rune::rune_json::Value| v.as_u64().expect("a number");
    (
        (at(&step["b"]["a"]), at(&step["b"]["f"])),
        at(&step["bl"]),
        at(&step["al"]),
        at(&history["v"]),
    )
}

/// F21.
#[test]
fn the_newest_undo_step_gives_the_selection_before_it_and_undo_grows_redo() {
    use rune::rune_a11y::{Action, ActionData};
    let start = || {
        let mut rt = runtime(S {
            edit: TextEdit::new("12"),
            ..S::default()
        });
        focus(&mut rt, "field");
        rt.update(|s, _| s.edit.set_selection(2, 2));
        rt.frame(FRAME);
        assert_eq!(state(&rt.state), "12:2:2:c=false");
        rt
    };
    let mut rt = start();
    let value = ActionData::Value("12-345678".into());
    assert!(rt.accessibility_action("field", Action::SetValue, Some(value)));
    rt.frame(FRAME);
    assert_eq!(rt.state.edit.text, "12-345678");
    assert_eq!(
        newest_step(&rt.state.edit),
        ((0, 2), 2, 9, 2),
        "SetValue: a step over all of the old text"
    );
    let mut rt = start();
    key(&mut rt, Key::Text("3".into()), Mods::default());
    assert_eq!(
        newest_step(&rt.state.edit),
        ((2, 2), 2, 3, 2),
        "typing: a step from the caret"
    );
    assert_eq!(rt.state.edit.history_len(), (1, 0));
    undo(&mut rt);
    assert_eq!(rt.state.edit.text, "12");
    assert_eq!(
        rt.state.edit.history_len(),
        (0, 1),
        "undo moves the step to redo"
    );
}
