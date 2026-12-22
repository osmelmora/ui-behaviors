//! The Rune `0424025` behavior `InlineEdit` relies on: what a double press runs, when a field
//! that a key opens starts hearing keys, where focus goes as a focused field is removed, which
//! keys a field's key handler keeps from everything around it, what an accessibility action adds
//! to an element, when a list item has a name, when a held key stops repeating, what a field
//! that moves hears, and what ends a composition.
//! `combobox_rune_facts.rs` pins that a field's key handler hears a key pressed while an input
//! method composes, with the composition still open.

use crate::common;

use common::drive::{FRAME, SHIFT, center, drawn, focus, focused, has, node, plain};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::json;
use rune::{
    Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, Tx, col, el, text,
    text_input,
};

#[derive(Default)]
struct S {
    edit: TextEdit,
    /// The field is mounted, in the row.
    open: bool,
    multiline: bool,
    /// The field's key handler takes every key, without acting on it.
    take: bool,
    /// The field's key handler closes it on Enter, asking for these, in order.
    close: Option<Vec<Ask>>,
    /// The field closes as it loses focus.
    close_on_blur: bool,
    no_value: bool,
    no_sibling: bool,
    log: Vec<String>,
}

#[derive(Clone, Copy)]
enum Ask {
    Focus(&'static str),
    Return(&'static str),
}

fn carry(asks: &[Ask], tx: &mut Tx) {
    for ask in asks {
        match *ask {
            Ask::Focus(key) => tx.focus(key, true),
            Ask::Return(key) => tx.return_focus(key, true),
        }
    }
}

fn stop(key: &str) -> El {
    el().key(key)
        .label(key)
        .focusable(true)
        .size(80.0, 20.0)
        .child(text("x"))
}

fn field(s: &S) -> El {
    let field = text_input(&s.edit, TextStyle::new(14.0, 400.0));
    let field = match s.multiline {
        true => field,
        false => field.single_line(),
    };
    field
        .key("field")
        .label("Name")
        .size(160.0, 24.0)
        .focus_return("value")
        .on_edit(|s: &mut S| &mut s.edit)
        .on_input_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if let (Key::Enter, Some(asks)) = (&ev.key, &s.close) {
                carry(asks, tx);
                s.open = false;
                return true;
            }
            s.take
        })
        .on_focus_change(|s: &mut S, focused, tx: &mut Tx| {
            s.log.push(format!("field:{focused}:{:?}", tx.focused()));
            s.open &= focused || !s.close_on_blur;
        })
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let value = stop("value")
        .on_double_press(|s: &mut S, tx: &mut Tx| s.log.push(format!("double:{:?}", tx.focused())))
        .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Key::Text(typed) = &ev.key else {
                return false;
            };
            s.edit = TextEdit::new(typed.clone());
            s.edit.set_selection(typed.len(), typed.len());
            s.open = true;
            tx.focus("field", true);
            true
        });
    let mut row = col()
        .key("row")
        .label("Row")
        .min_h(24.0)
        .focusable(true)
        .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("row:{:?}", ev.key));
            false
        });
    if s.open {
        row = row.child(field(s));
    }
    if !s.no_sibling {
        row = row.child(stop("sibling"));
    }
    let mut page = col().size(300.0, 300.0).child(stop("before"));
    if !s.no_value {
        page = page.child(value);
    }
    page.child(row)
        .child(stop("after"))
        .child(
            el().key("ok")
                .role("button")
                .label("OK")
                .size(80.0, 20.0)
                .default_button()
                .on_press(|s: &mut S| s.log.push("default".into())),
        )
        .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("page:{:?}", ev.key));
            false
        })
}

fn modal_view(s: &S, cx: &mut Cx<S>) -> El {
    view(s, cx).modal(false, |s: &mut S| s.log.push("dismissed".into()))
}

fn runtime_over(s: S, view: fn(&S, &mut Cx<S>) -> El) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (300.0, 300.0), Env::default());
    rt.frame(0.0);
    rt
}

fn runtime(s: S) -> Runtime<S> {
    runtime_over(s, view)
}

/// The field is open, focused and holds "Ada", with the log empty.
fn editing(s: S) -> Runtime<S> {
    editing_over(s, view)
}

fn editing_over(s: S, view: fn(&S, &mut Cx<S>) -> El) -> Runtime<S> {
    let mut rt = runtime_over(
        S {
            open: true,
            edit: TextEdit::new("Ada"),
            ..s
        },
        view,
    );
    focus(&mut rt, "field");
    assert_eq!(focused(&rt), "field(ring)");
    rt.state.log.clear();
    rt
}

fn take(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn press(rt: &mut Runtime<S>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

/// F1.
#[test]
fn a_double_press_runs_on_the_second_press_after_the_first_focused_the_element() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "after");
    let at = center(&rt, "value");
    press(&mut rt, at);
    assert_eq!((take(&mut rt), focused(&rt)), (vec![], "value".to_owned()));
    press(&mut rt, at);
    assert_eq!(take(&mut rt), ["double:Some(\"value\")"]);
}

/// F2. Rune resolves the focus a handler asked for before it routes the next queued key.
#[test]
fn keys_queued_in_the_frame_a_key_opens_a_field_in_reach_the_field() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "value");
    for typed in ["x", "y", "z"] {
        rt.key(KeyEvent {
            key: Key::Text(typed.into()),
            mods: rune::Mods::default(),
        });
    }
    rt.frame(FRAME);
    assert_eq!(rt.state.edit.text, "xyz");
    assert_eq!(focused(&rt), "field(ring)");
}

/// F3.
#[test]
fn the_last_focus_a_handler_asks_for_wins_and_a_return_yields_to_it() {
    use Ask::{Focus, Return};
    for (asks, lands) in [
        (vec![Focus("before"), Focus("after")], "after(ring)"),
        (vec![Focus("before"), Return("after")], "before(ring)"),
        (vec![Return("after"), Focus("before")], "before(ring)"),
        (vec![Return("after")], "after(ring)"),
        (vec![Return("before"), Return("after")], "after(ring)"),
    ] {
        let mut rt = editing(S {
            close: Some(asks),
            ..S::default()
        });
        plain(&mut rt, Key::Enter);
        assert!(!drawn(&rt, "field"));
        assert_eq!(focused(&rt), lands);
    }
}

/// F4.
#[test]
fn a_return_to_an_element_that_is_gone_leaves_the_removed_fields_focus_return_to_it() {
    for asks in [vec![], vec![Ask::Return("gone")]] {
        let mut rt = editing(S {
            close: Some(asks),
            ..S::default()
        });
        plain(&mut rt, Key::Enter);
        assert_eq!(focused(&rt), "value(ring)");
    }
}

/// F5.
#[test]
fn with_no_element_to_return_to_focus_stays_in_the_row_around_the_field() {
    let gone = || S {
        close: Some(vec![Ask::Return("gone")]),
        no_value: true,
        ..S::default()
    };
    let mut rt = editing(gone());
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "sibling(ring)");

    let mut rt = editing(S {
        no_sibling: true,
        ..gone()
    });
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "row(ring)");
}

/// F6.
#[test]
fn a_removed_field_hears_that_it_lost_focus() {
    let mut rt = editing(S::default());
    rt.update(|s, _| s.open = false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["field:false:Some(\"value\")"]);
}

/// F7. A field that closes as a press on blank space takes its focus hands that focus on.
#[test]
fn a_press_on_blank_space_takes_focus_from_a_field_and_a_closing_field_hands_it_on() {
    for (close_on_blur, lands) in [(false, ""), (true, "value")] {
        let mut rt = editing(S {
            close_on_blur,
            ..S::default()
        });
        press(&mut rt, (290.0, 290.0));
        assert_eq!(take(&mut rt), ["field:false:None"]);
        assert_eq!(focused(&rt), lands);
    }
}

/// F14.
#[test]
fn a_window_going_to_the_back_takes_no_focus_from_a_field() {
    let mut rt = editing(S::default());
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), Vec::<String>::new());
}

/// F15. So no handler of the field or around it hears them.
#[test]
fn enter_and_escape_stay_with_an_input_method_that_composes() {
    let mut rt = editing_over(
        S {
            close: Some(vec![]),
            ..S::default()
        },
        modal_view,
    );
    rt.ime(Ime::Preedit("か".into(), None, Vec::new()));
    rt.frame(FRAME);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Escape);
    assert_eq!(take(&mut rt), Vec::<String>::new());
    assert!(drawn(&rt, "field"));
}

/// F8. Enter, Escape and Tab would otherwise press the default button, dismiss the modal and
/// move focus.
#[test]
fn a_key_the_fields_key_handler_takes_goes_no_further() {
    let mut rt = editing_over(
        S {
            take: true,
            ..S::default()
        },
        modal_view,
    );
    for key in [Key::Enter, Key::Escape, Key::Tab] {
        plain(&mut rt, key);
    }
    assert_eq!(take(&mut rt), Vec::<String>::new());
    assert_eq!(focused(&rt), "field(ring)");

    let mut rt = editing_over(S::default(), modal_view);
    plain(&mut rt, Key::Enter);
    assert_eq!(take(&mut rt), ["default"]);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "sibling(ring)");
    focus(&mut rt, "field");
    rt.state.log.clear();
    plain(&mut rt, Key::Escape);
    assert!(take(&mut rt).contains(&"dismissed".to_owned()));
}

/// F9.
#[test]
fn a_focused_fields_keys_dont_reach_the_key_handlers_around_it() {
    let mut rt = editing(S::default());
    for key in [Key::Text("x".into()), Key::Function(2), Key::Left] {
        plain(&mut rt, key);
    }
    assert_eq!(take(&mut rt), Vec::<String>::new());

    focus(&mut rt, "sibling");
    rt.state.log.clear();
    plain(&mut rt, Key::Left);
    assert_eq!(take(&mut rt), ["row:Left", "page:Left"]);
}

/// F10.
#[test]
fn shift_enter_is_a_new_line_in_a_field_of_several_lines_only() {
    for (multiline, text) in [(true, "Ada\nB"), (false, "AdaB")] {
        let mut rt = editing(S {
            multiline,
            ..S::default()
        });
        rt.state.edit.set_selection(3, 3);
        common::drive::key(&mut rt, Key::Enter, SHIFT);
        plain(&mut rt, Key::Text("B".into()));
        assert_eq!(rt.state.edit.text, text);
    }
}

/// F11.
#[test]
fn a_field_that_mounts_focused_keeps_the_selection_in_its_editor() {
    for (anchor, focus) in [(0, 3), (3, 3), (1, 2)] {
        let mut rt = runtime(S::default());
        rt.update(move |s, tx| {
            s.edit = TextEdit::new("Ada");
            s.edit.set_selection(anchor, focus);
            s.open = true;
            tx.focus("field", true);
        });
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(focused(&rt), "field(ring)");
        assert_eq!((rt.state.edit.anchor, rt.state.edit.focus), (anchor, focus));
    }
}

/// F12.
#[test]
fn an_accessibility_action_adds_itself_and_leaves_the_elements_role_and_name() {
    let view = |_: &S, _: &mut Cx<S>| {
        let item = |key: &str| {
            el().key(key)
                .role("listitem")
                .focusable(true)
                .child(text("Ada"))
        };
        col()
            .role("list")
            .label("Names")
            .child(item("plain"))
            .child(item("acts").description("Press Enter to edit").a11y_action(
                "edit",
                "Edit",
                |s: &mut S, tx: &mut Tx| {
                    s.log
                        .push(format!("edit:{:?}:{}", tx.focused(), tx.by_keys()));
                },
            ))
    };
    let mut rt = runtime_over(S::default(), view);
    let (plain, acts) = (node(&rt, "plain"), node(&rt, "acts"));
    for read in ["role", "name"] {
        assert_eq!(plain[read], acts[read]);
    }
    assert_eq!(
        (&acts["role"], &acts["name"]),
        (&json!("list-item"), &json!("Ada"))
    );
    assert_eq!(acts["description"], "Press Enter to edit");
    assert_eq!(plain["customActions"], json!(null));
    assert_eq!(acts["customActions"][0]["description"], "Edit");

    let id = acts["customActions"][0]["id"].as_i64().unwrap();
    let data = ActionData::CustomAction(i32::try_from(id).unwrap());
    assert!(rt.accessibility_action("acts", Ak::CustomAction, Some(data)));
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["edit:None:false"]);
    assert!(has(&rt, "acts"));
}

/// F13.
#[test]
fn a_consumed_key_reaches_no_handler_chained_after_it() {
    let view = |s: &S, _: &mut Cx<S>| {
        text_input(&s.edit, TextStyle::new(14.0, 400.0))
            .key("field")
            .label("Name")
            .size(160.0, 24.0)
            .on_edit(|s: &mut S| &mut s.edit)
            .on_input_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.log.push("first".into());
                ev.key == Key::Enter
            })
            .chain_on_input_key(|s: &mut S, _: &KeyEvent, _: &mut Tx| {
                s.log.push("second".into());
                true
            })
    };
    let mut rt = runtime_over(S::default(), view);
    focus(&mut rt, "field");
    plain(&mut rt, Key::Enter);
    assert_eq!(take(&mut rt), ["first"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(take(&mut rt), ["first", "second"]);
}

/// F16. The value of a list item is heard either way: as its name, or as a text in it.
#[test]
fn a_list_item_that_takes_no_focus_has_no_name_and_its_text_reads_in_it() {
    let view = |_: &S, _: &mut Cx<S>| {
        let item = |key: &str| el().key(key).role("listitem").child(text("Ada"));
        col()
            .role("list")
            .label("Names")
            .child(item("still"))
            .child(item("stop").focusable(true))
    };
    let rt = runtime_over(S::default(), view);
    let names = |key: &str| {
        let item = node(&rt, key);
        let inside = item["children"]
            .as_array()
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        let inside: Vec<_> = inside.iter().map(|n| n["name"].clone()).collect();
        (item["name"].as_str().map(str::to_owned), inside)
    };
    assert_eq!(names("still"), (None, vec![json!("Ada")]));
    assert_eq!(names("stop").0.as_deref(), Some("Ada"));
}

/// F17. So the press that opens or closes the field doesn't act again on what it focused.
#[test]
fn a_held_enter_or_escape_stops_repeating_once_focus_moved() {
    let view = |_: &S, _: &mut Cx<S>| {
        let logs = |key: &'static str| {
            stop(key).on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                s.log.push(format!("{key}:{:?}", ev.key));
                tx.focus("second", true);
                true
            })
        };
        col().child(logs("first")).child(logs("second"))
    };
    for held in [Key::Enter, Key::Escape] {
        let mut rt = runtime_over(S::default(), view);
        let repeat = |rt: &mut Runtime<S>| {
            for _ in 0..2 {
                let mods = Mods::default();
                let key = held.clone();
                rt.repeat_key(KeyEvent { key, mods });
                rt.frame(FRAME);
            }
        };
        focus(&mut rt, "first");
        plain(&mut rt, held.clone());
        repeat(&mut rt);
        assert_eq!(take(&mut rt), [format!("first:{held:?}")]);
        // Pressed where focus stays, it does repeat.
        plain(&mut rt, held.clone());
        repeat(&mut rt);
        assert_eq!(take(&mut rt), vec![format!("second:{held:?}"); 3]);
    }
}

/// F18. So the handler can tell a field that moved from one that was left.
#[test]
fn a_focused_field_drawn_under_another_parent_hears_it_lost_focus_to_its_own_key() {
    let view = |s: &S, _: &mut Cx<S>| {
        let place = if s.multiline { "one" } else { "other" };
        col()
            .size(300.0, 300.0)
            .child(stop("value"))
            .child(col().key(place).child(field(s)))
    };
    let mut rt = editing_over(S::default(), view);
    rt.update(|s, tx| {
        s.multiline = true;
        tx.focus("field", true);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "field(ring)");
    let log = take(&mut rt);
    assert!(
        log.contains(&"field:false:Some(\"field\")".to_owned()),
        "{log:?}"
    );
}

/// F19.
#[test]
fn a_finished_composition_is_in_the_editors_text() {
    let mut rt = editing(S::default());
    rt.ime(Ime::Preedit("か".into(), None, Vec::new()));
    rt.frame(FRAME);
    assert!(!rt.state.edit.text.contains('か'));
    rt.update(|s, _| assert!(s.edit.finish_composition()));
    assert!(rt.state.edit.text.contains('か'));
    assert!(!rt.state.edit.is_composing());
}
