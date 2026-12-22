//! The Rune `4013600` behavior `Field` relies on: words appended to a finished control reach
//! its description, while its other states stop at a wrapper, what a live error says, where
//! `Tx::focus` goes for a group and for a control that takes no focus, and what a press on a
//! label does to focus.

use std::collections::HashMap;

use crate::common;

use common::drive::{FRAME, click, focus, focused, node, plain, states};
use rune::{
    Cx, El, Env, Key, LiveRegion, Runtime, TextEdit, TextStyle, Tx, col, el, row, text, text_input,
};

#[derive(Default)]
struct S {
    /// Rune blurs a field whose `TextEdit::focused` is false, so each field has its own.
    edits: HashMap<&'static str, TextEdit>,
    error: Option<(&'static str, LiveRegion)>,
    web_focus: bool,
    disabled: bool,
    log: Vec<String>,
}

fn input(s: &S, key: &'static str) -> El {
    let edit = s.edits.get(key).cloned().unwrap_or_default();
    text_input(&edit, TextStyle::new(14.0, 400.0))
        .single_line()
        .key(key)
        .label(key)
        .size(120.0, 24.0)
        .on_edit(move |s: &mut S| s.edits.entry(key).or_default())
}

fn described(control: El) -> El {
    control
        .description("Its own words")
        .append_control_description("The hint")
        .append_control_description("The error")
}

fn radios() -> El {
    let radio = |key: &'static str, checked: bool| {
        el().key(key)
            .role("radio")
            .label(key)
            .checked(checked)
            .focusable(true)
            .focus_selected(checked)
            .size(80.0, 20.0)
    };
    col()
        .key("radios")
        .role("radiogroup")
        .label("radios")
        .focus_group()
        .child(radio("first", false))
        .child(radio("second", true))
}

fn view(s: &S, cx: &mut Cx<S>) -> El {
    if s.web_focus {
        cx.web_focus();
    }
    let select = el()
        .key("select")
        .role("combobox")
        .label("select")
        .focusable(true)
        .size(120.0, 24.0)
        .on_press(|_: &mut S| {})
        .child(text("Latte"));
    let wrapper = col()
        .child(row().a11y_hidden().child(text("drawn")))
        .child(input(s, "wrapped"))
        .append_control_description("The hint")
        .required(true)
        .invalid(true);
    let label = text("A label")
        .key("label")
        .focusable(false)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut S, tx: &mut Tx| {
            s.log.push(format!("label by_keys={}", tx.by_keys()));
            tx.focus("watched", false);
        });
    let watched = input(s, "watched")
        .disabled(s.disabled)
        .on_focus_change(|s: &mut S, focused, _: &mut Tx| s.log.push(format!("focused={focused}")));
    let sibling = input(s, "radios/sibling");
    let error = s.error.map(|(words, live)| {
        col()
            .child(
                row()
                    .key("named")
                    .role("status")
                    .label(words)
                    .live_region(live)
                    .child(text("!"))
                    .child(text(words)),
            )
            .child(
                row()
                    .key("status")
                    .role("status")
                    .child(text("!"))
                    .child(text(words)),
            )
            .child(
                row()
                    .key("unnamed")
                    .live_region(live)
                    .child(text("!"))
                    .child(text(words)),
            )
    });
    col()
        .size(400.0, 500.0)
        .child(label)
        .child(watched)
        .child(described(input(s, "textbox")))
        .child(described(input(s, "combobox").role("combobox")))
        .child(described(
            input(s, "spinbutton")
                .role("spinbutton")
                .range_value(1.0, 0.0, 9.0),
        ))
        .child(described(select))
        .child(described(radios()))
        .child(sibling)
        .child(wrapper)
        .children(error)
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (400.0, 500.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn log(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

#[test]
fn appended_words_follow_a_finished_controls_own_description_whatever_its_role() {
    let rt = runtime(S::default());
    for key in ["textbox", "combobox", "spinbutton", "select", "radios"] {
        assert_eq!(
            node(&rt, key)["description"],
            "Its own words. The hint. The error",
            "{key}"
        );
    }
}

#[test]
fn appended_words_walk_into_a_plain_wrapper_and_required_and_invalid_stop_at_it() {
    let rt = runtime(S::default());
    let wrapped = node(&rt, "wrapped");
    assert_eq!(wrapped["description"], "The hint");
    assert!(!states(&wrapped).contains(&"required"), "{wrapped}");
    assert!(!states(&wrapped).contains(&"invalid"), "{wrapped}");
}

#[test]
fn an_error_that_appears_or_changes_is_live_and_one_that_is_off_is_not() {
    let mut rt = runtime(S::default());
    for (words, live, announced) in [
        ("Too short", LiveRegion::Polite, true),
        ("Too long", LiveRegion::Polite, true),
        ("Too long", LiveRegion::Off, false),
    ] {
        rt.update(move |s, _| s.error = Some((words, live)));
        rt.frame(FRAME);
        let error = node(&rt, "named");
        assert_eq!(error["name"], words);
        assert_eq!(
            states(&error).contains(&"live-polite"),
            announced,
            "{words} {live:?}: a status is polite unless it is told it is off"
        );
    }
}

/// AccessKit announces a live node by its name, so a live row says nothing unless it has one,
/// and a status that isn't given one says all it holds.
#[test]
fn a_live_row_has_no_name_of_its_own_and_a_status_takes_its_icon_into_its_name() {
    let mut rt = runtime(S::default());
    rt.update(|s, _| s.error = Some(("Too short", LiveRegion::Polite)));
    rt.frame(FRAME);
    let row = node(&rt, "unnamed");
    assert!(states(&row).contains(&"live-polite"), "{row}");
    assert_eq!(row["name"].as_str().unwrap_or_default(), "", "{row}");
    let status = node(&rt, "status");
    assert!(states(&status).contains(&"live-polite"), "{status}");
    assert_eq!(status["name"], "! Too short");
}

#[test]
fn focus_asked_for_a_group_goes_to_its_first_focusable_child_not_the_checked_one() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "radios");
    assert_eq!(focused(&rt), "first(ring)");
}

/// A read that a read asks for waits a frame, so a chain of them finds the focus its handler
/// asked for, in the elements: the `Tx` of a read names no focus. The radio it lands on reads
/// nothing of its group's description.
#[test]
fn reads_that_ask_for_the_next_find_focus_once_it_lands() {
    fn chain(left: usize, tx: &mut Tx) {
        tx.read_elements(move |s: &mut S, elements, tx| {
            let focused = elements.iter().find(|e| e.focused);
            let within = focused.and_then(|e| elements[e.parent?].key.as_deref());
            let key = focused.and_then(|e| e.key.as_deref());
            s.log.push(format!("{key:?} in {within:?}"));
            if left > 0 {
                chain(left - 1, tx);
            }
        });
    }
    let mut rt = runtime(S::default());
    rt.update(|_, tx| {
        tx.focus("radios", true);
        chain(3, tx);
    });
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    let mut seen = log(&mut rt);
    seen.dedup();
    assert_eq!(
        seen,
        ["None in None", "Some(\"first\") in Some(\"radios\")"]
    );
    assert_eq!(node(&rt, "first").get("description"), None);
}

#[test]
fn focus_on_a_sibling_keyed_under_a_group_is_not_within_it() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "radios/sibling");
    assert_eq!(focused(&rt), "radios/sibling(ring)");
    let mut within = None;
    rt.update(|_, tx| {
        within = Some((tx.focus_within("radios"), tx.focus_within("radios/sibling")))
    });
    assert_eq!(within, Some((false, true)));
}

#[test]
fn focus_asked_for_a_control_that_takes_none_stays_where_it_is() {
    let mut rt = runtime(S {
        disabled: true,
        ..S::default()
    });
    focus(&mut rt, "textbox");
    focus(&mut rt, "watched");
    assert_eq!(focused(&rt), "textbox(ring)");
}

#[test]
fn a_press_that_preserves_focus_leaves_the_field_until_its_handler_moves_it() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "watched");
    log(&mut rt);
    click(&mut rt, "label");
    assert_eq!(log(&mut rt), ["label by_keys=false"], "no blur between");
    assert_eq!(focused(&rt), "watched");
}

#[test]
fn a_pressable_label_that_opts_out_of_focus_is_no_button_and_no_tab_stop_under_web_focus() {
    let mut rt = runtime(S {
        web_focus: true,
        ..S::default()
    });
    assert_eq!(node(&rt, "label")["role"], "label");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "watched(ring)");
}
