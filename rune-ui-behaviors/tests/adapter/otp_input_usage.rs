//! `OtpInput` driven through Rune: what the field holds and selects, and what the app hears,
//! after each key, edit, paste and press.

use crate::common;

use std::num::NonZeroU8;

use common::drive::{FRAME, center, focus, focused, node, plain, rect, typed};
use rune::{Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, col, el, text};
use rune_ui_behaviors::{OtpInput, OtpInputState, lens};
use ui_behaviors::LayoutDirection;
use ui_behaviors::otp::{Charset, Otp};

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

struct App {
    code: OtpInputState,
    dir: LayoutDirection,
    heard: Vec<String>,
}

fn input() -> OtpInput<App> {
    OtpInput::new("code", lens!(App => code))
        .slot(|_, slot| {
            let shown = slot.char.map_or(String::new(), String::from);
            el().size(30.0, 40.0).child(text(shown))
        })
        .slots(|_, row| row.gap(10.0))
        .on_change(|s: &mut App, code, _| s.heard.push(format!("change {code}")))
        .on_complete(|s: &mut App, code, _| s.heard.push(format!("complete {code}")))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let page = col()
        .size(400.0, 200.0)
        .child(
            el().key("before")
                .role("button")
                .label("Before")
                .focusable(true)
                .size(60.0, 20.0),
        )
        .child(input().view(s, cx, s.dir));
    match s.dir {
        LayoutDirection::LeftToRight => page,
        LayoutDirection::RightToLeft => page.dir(rune::Direction::Rtl),
    }
}

fn runtime(length: u8, charset: Charset, value: &str, dir: LayoutDirection) -> Runtime<App> {
    let model = Otp::new(NonZeroU8::new(length).unwrap(), charset, value);
    let app = App {
        code: OtpInputState::new(model),
        dir,
        heard: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 200.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn six(value: &str) -> Runtime<App> {
    runtime(6, Charset::Digits, value, LayoutDirection::LeftToRight)
}

/// The code and the selection in chars, as the field holds them.
fn field(rt: &Runtime<App>) -> (String, usize, usize) {
    let edit = &rt.state.code;
    let model = edit.model();
    let (start, end) = model.selection();
    (model.value().to_owned(), start, end)
}

fn heard(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.heard)
}

fn type_all(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        typed(rt, &c.to_string());
    }
}

fn press_slot(rt: &mut Runtime<App>, index: usize) {
    let (x, y) = center(rt, &format!("code/slot/{index}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn selection_in_tree(rt: &Runtime<App>) -> rune::rune_json::Value {
    node(rt, "code")["selection"].clone()
}

#[test]
fn typing_fills_the_slots_in_order_and_refuses_what_doesnt_fit() {
    let mut rt = six("");
    focus(&mut rt, "code");
    assert_eq!(field(&rt), ("".into(), 0, 0));
    type_all(&mut rt, "1a2 ");
    assert_eq!(field(&rt), ("12".into(), 2, 2));
    assert_eq!(rt.state.code.model().value(), "12");
    assert_eq!(heard(&mut rt), ["change 1", "change 12"]);
    type_all(&mut rt, "3456");
    assert_eq!(field(&rt), ("123456".into(), 5, 6));
    assert_eq!(
        heard(&mut rt),
        [
            "change 123",
            "change 1234",
            "change 12345",
            "change 123456",
            "complete 123456"
        ]
    );
    assert_eq!(selection_in_tree(&rt), rune::rune_json::json!([1, 5, 1, 6]));
}

#[test]
fn backspace_deletes_the_last_character() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "1234");
    plain(&mut rt, Key::Backspace);
    assert_eq!(field(&rt), ("123".into(), 3, 3));
}

#[test]
fn arrow_left_goes_back_a_slot_and_typing_replaces_its_character() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "1234");
    plain(&mut rt, Key::Left);
    assert_eq!(field(&rt), ("1234".into(), 3, 4));
    typed(&mut rt, "9");
    assert_eq!(field(&rt), ("1239".into(), 4, 4));
    plain(&mut rt, Key::Home);
    assert_eq!(field(&rt), ("1239".into(), 0, 1));
    plain(&mut rt, Key::End);
    assert_eq!(field(&rt), ("1239".into(), 4, 4));
}

#[test]
fn right_to_left_arrow_right_goes_back_a_slot() {
    let mut rt = runtime(6, Charset::Digits, "", LayoutDirection::RightToLeft);
    focus(&mut rt, "code");
    type_all(&mut rt, "1234");
    plain(&mut rt, Key::Right);
    assert_eq!(field(&rt), ("1234".into(), 3, 4));
    typed(&mut rt, "9");
    assert_eq!(field(&rt).0, "1239");
    let first = rect(&rt, "code/slot/0");
    let last = rect(&rt, "code/slot/5");
    assert!(first[0] > last[0], "the first slot is on the right");
}

#[test]
fn pressing_a_filled_slot_lets_you_retype_it() {
    let mut rt = six("123456");
    press_slot(&mut rt, 2);
    assert_eq!(focused(&rt), "code", "focus without the ring");
    assert_eq!(field(&rt), ("123456".into(), 2, 3));
    typed(&mut rt, "9");
    assert_eq!(field(&rt), ("129456".into(), 3, 4));
    assert_eq!(heard(&mut rt), ["change 129456", "complete 129456"]);
    press_slot(&mut rt, 4);
    assert_eq!(field(&rt), ("129456".into(), 4, 5));
}

#[test]
fn a_press_past_the_code_selects_the_empty_slot_after_it() {
    let mut rt = six("12");
    press_slot(&mut rt, 5);
    assert_eq!(field(&rt), ("12".into(), 2, 2));
    let mut rtl = runtime(6, Charset::Digits, "1234", LayoutDirection::RightToLeft);
    press_slot(&mut rtl, 1);
    assert_eq!(field(&rtl), ("1234".into(), 1, 2));
}

#[test]
fn correcting_a_middle_character_keeps_the_others_in_their_slots() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "123456");
    press_slot(&mut rt, 2);
    plain(&mut rt, Key::Backspace);
    assert_eq!(
        field(&rt),
        ("12456".into(), 2, 2),
        "the caret stays where 3 was"
    );
    typed(&mut rt, "9");
    assert_eq!(field(&rt), ("129456".into(), 3, 4));
}

#[test]
fn pasting_a_code_with_a_dash_fills_every_slot_and_undo_takes_it_back() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "12");
    heard(&mut rt);
    rt.paste("654-321");
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("654321".into(), 5, 6));
    assert_eq!(heard(&mut rt), ["change 654321", "complete 654321"]);
    rt.key(KeyEvent {
        key: Key::Command('z'),
        mods: CMD,
    });
    rt.frame(FRAME);
    assert_eq!(field(&rt).0, "12", "one undo step");
    assert_eq!(heard(&mut rt), ["change 12"]);
}

#[test]
fn a_paste_that_isnt_a_code_changes_nothing() {
    let mut rt = six("12");
    focus(&mut rt, "code");
    rt.paste("Your code is 123456");
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("12".into(), 2, 2));
    assert!(heard(&mut rt).is_empty());
}

#[test]
fn one_full_code_pasted_over_another_completes_again() {
    let mut rt = six("123456");
    focus(&mut rt, "code");
    rt.paste("654321");
    rt.frame(FRAME);
    assert_eq!(heard(&mut rt), ["change 654321", "complete 654321"]);
    rt.paste("654321");
    rt.frame(FRAME);
    assert!(heard(&mut rt).is_empty(), "the same code again");
}

#[test]
fn a_whole_code_an_input_method_commits_over_a_slot_replaces_the_code() {
    let mut rt = six("123456");
    press_slot(&mut rt, 2);
    rt.ime(Ime::Preedit("６５４３２１".into(), None, Vec::new()));
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("123456".into(), 2, 3), "composing");
    rt.ime(Ime::Commit("６５４３２１".into()));
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("654321".into(), 5, 6));
    assert_eq!(rt.state.code.model().value(), "654321");
    assert_eq!(heard(&mut rt), ["change 654321", "complete 654321"]);
}

#[test]
fn full_width_digits_from_an_input_method_become_digits() {
    let mut rt = six("");
    focus(&mut rt, "code");
    rt.ime(Ime::Preedit("１２３".into(), None, Vec::new()));
    rt.frame(FRAME);
    rt.ime(Ime::Commit("１２３".into()));
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("123".into(), 3, 3));
}

#[test]
fn a_code_of_letters_and_digits_takes_both() {
    let mut rt = runtime(4, Charset::Alphanumeric, "", LayoutDirection::LeftToRight);
    focus(&mut rt, "code");
    type_all(&mut rt, "a1-B2");
    assert_eq!(field(&rt).0, "a1B2");
}

#[test]
fn a_disabled_code_takes_no_focus_and_no_press() {
    let mut rt = six("12");
    rt.update(|s, _| input().set_disabled(s, true));
    rt.frame(FRAME);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_ne!(focused(&rt), "code");
    press_slot(&mut rt, 0);
    assert_ne!(focused(&rt), "code");
    assert_eq!(field(&rt).0, "12");
}

#[test]
fn a_read_only_code_takes_focus_and_the_arrows_but_no_change() {
    let mut rt = six("12");
    rt.update(|s, _| input().set_read_only(s, true));
    rt.frame(FRAME);
    focus(&mut rt, "code");
    typed(&mut rt, "3");
    rt.paste("3456");
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("12".into(), 2, 2));
    plain(&mut rt, Key::Left);
    assert_eq!(field(&rt), ("12".into(), 1, 2));
    assert!(heard(&mut rt).is_empty());
}

#[test]
fn the_apps_code_goes_into_the_field_and_calls_back_nothing() {
    let mut rt = six("");
    focus(&mut rt, "code");
    rt.update(|s, _| input().set_value(s, "98 7654"));
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("987654".into(), 5, 6));
    assert_eq!(node(&rt, "code")["value"], "987654");
    assert!(heard(&mut rt).is_empty());
}

#[test]
fn the_code_is_one_textbox_and_the_slots_add_no_nodes() {
    let mut rt = six("12");
    focus(&mut rt, "code");
    let code = node(&rt, "code");
    assert_eq!(
        (&code["role"], &code["name"], &code["value"]),
        (
            &rune::rune_json::json!("text-input"),
            &rune::rune_json::json!("Verification code"),
            &rune::rune_json::json!("12")
        )
    );
    let text = rune::rune_json::to_string(&rt.accessibility_json()).unwrap();
    assert!(!text.contains("code/slot"), "{text}");
}

/// Cmd+Z, or with Shift Cmd+Shift+Z.
fn undo(rt: &mut Runtime<App>, shift: bool) {
    rt.key(KeyEvent {
        key: Key::Command('z'),
        mods: Mods { shift, ..CMD },
    });
    rt.frame(FRAME);
}

#[test]
fn a_value_assistive_technology_sets_is_read_whole() {
    use rune::rune_a11y::{Action, ActionData};
    let mut rt = six("12");
    focus(&mut rt, "code");
    let value = ActionData::Value("12-345678".into());
    assert!(rt.accessibility_action("code", Action::SetValue, Some(value)));
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("123456".into(), 5, 6));
    assert_eq!(node(&rt, "code")["value"], "123456");
    assert_eq!(heard(&mut rt), ["change 123456", "complete 123456"]);
}

#[test]
fn undoing_a_paste_puts_the_caret_back_where_a_character_was_deleted() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "1234");
    press_slot(&mut rt, 1);
    plain(&mut rt, Key::Delete);
    assert_eq!(field(&rt), ("134".into(), 1, 1));
    rt.paste("987-654");
    rt.frame(FRAME);
    assert_eq!(field(&rt), ("987654".into(), 5, 6));
    undo(&mut rt, false);
    assert_eq!(field(&rt), ("134".into(), 1, 1));
    assert_eq!(selection_in_tree(&rt), rune::rune_json::json!([1, 1, 1, 1]));
    undo(&mut rt, true);
    assert_eq!(field(&rt), ("987654".into(), 5, 6), "redo");
    undo(&mut rt, false);
    assert_eq!(field(&rt), ("134".into(), 1, 1), "undo again");
}

#[test]
fn a_refused_keystroke_keeps_redo() {
    let mut rt = six("");
    focus(&mut rt, "code");
    type_all(&mut rt, "123");
    undo(&mut rt, false);
    assert_eq!(field(&rt).0, "");
    typed(&mut rt, "x");
    assert_eq!(field(&rt).0, "");
    undo(&mut rt, true);
    assert_eq!(field(&rt).0, "123");
}

#[test]
fn a_custom_charset_types_a_dash_it_takes() {
    let mut rt = runtime(
        6,
        Charset::Custom(|c| c == '-'),
        "",
        LayoutDirection::LeftToRight,
    );
    focus(&mut rt, "code");
    typed(&mut rt, "-");
    assert_eq!(field(&rt), ("-".into(), 1, 1));
    assert_eq!(heard(&mut rt), ["change -"]);
}

#[test]
fn right_to_left_lays_out_the_slots_without_a_right_to_left_page() {
    fn page(s: &App, cx: &mut Cx<App>) -> El {
        col().child(input().view(s, cx, LayoutDirection::RightToLeft))
    }
    let model = Otp::new(NonZeroU8::new(6).unwrap(), Charset::Digits, "1234");
    let app = App {
        code: OtpInputState::new(model),
        dir: LayoutDirection::RightToLeft,
        heard: Vec::new(),
    };
    let mut rt = Runtime::new(app, page, (400.0, 200.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    let (first, _) = center(&rt, "code/slot/0");
    let (second, _) = center(&rt, "code/slot/1");
    assert!(
        first > second,
        "the first slot at {first} is right of the second at {second}"
    );
    press_slot(&mut rt, 0);
    plain(&mut rt, Key::Left);
    assert_eq!(
        field(&rt),
        ("1234".into(), 1, 2),
        "Left moves left on screen"
    );
}
