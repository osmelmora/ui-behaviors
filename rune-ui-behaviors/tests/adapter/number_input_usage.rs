use crate::common;

use common::drive::{FRAME, SHIFT, center, focus, focused, key, node, plain, states, typed};
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::json;
use rune::{Color, Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, Tx, col, el, row};
use rune_ui_behaviors::{NumberInput, NumberInputState, lens};
use ui_behaviors::NumberInput as Model;
use ui_behaviors::number::{Grid, Separators};

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

struct App {
    quantity: NumberInputState,
    price: NumberInputState,
    log: Vec<String>,
    disable_at: Option<f64>,
    modal: bool,
}

fn english() -> Separators {
    Separators::new('.', Some(',')).unwrap()
}

fn app() -> App {
    let quantity = Model::new(Grid::new(1.0, 99.0, 1.0).unwrap(), english(), 5.0).unwrap();
    let price = Model::new(Grid::new(-100.0, 5000.0, 0.01).unwrap(), english(), 1234.5).unwrap();
    App {
        quantity: NumberInputState::new(quantity),
        price: NumberInputState::new(price),
        log: Vec::new(),
        disable_at: None,
        modal: false,
    }
}

fn logged(input: NumberInput<App>) -> NumberInput<App> {
    input
        .on_change(|s: &mut App, value, tx: &mut Tx| {
            s.log.push(format!("change {value}"));
            if s.disable_at == Some(value) {
                quantity().set_disabled(s, true, tx);
            }
        })
        .on_commit(|s: &mut App, value, _: &mut Tx| s.log.push(format!("commit {value}")))
}

fn quantity() -> NumberInput<App> {
    logged(NumberInput::new("quantity", lens!(App => quantity)))
        .field(|_, field| field.size(80.0, 24.0))
        .increment("Increase quantity", |_, _| {
            el().size(24.0, 24.0)
                .hover(Color::BLACK)
                .press(Color::BLACK)
        })
        .decrement("Decrease quantity", |_, _| el().size(24.0, 24.0))
}

fn price() -> NumberInput<App> {
    logged(NumberInput::new("price", lens!(App => price))).field(|_, field| field.size(120.0, 24.0))
}

fn stop(key: &'static str) -> El {
    el().key(key).size(40.0, 20.0).label(key).focusable(true)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let q = quantity().view(s, cx, "Quantity");
    let p = price().view(s, cx, "Price");
    let page = col()
        .size(400.0, 300.0)
        .child(stop("before"))
        .child(row().child(q.decrement).child(q.field).child(q.increment))
        .child(row().child(p.field))
        .child(stop("after"));
    if !s.modal {
        return page;
    }
    page.child(
        col()
            .key("dialog")
            .role("dialog")
            .label("Dialog")
            .modal(true, |s: &mut App| s.modal = false)
            .child(stop("dialog-first")),
    )
}

fn run() -> Runtime<App> {
    let mut rt = Runtime::new(app(), view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt
}

fn take(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn release(rt: &mut Runtime<App>, k: Key) {
    rt.key_up(KeyEvent::from(k));
    rt.frame(FRAME);
}

fn text(rt: &Runtime<App>, key: &str) -> String {
    node(rt, key)["value"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn select_all_and_type(rt: &mut Runtime<App>, words: &str) {
    key(rt, Key::Command('a'), CMD);
    for c in words.chars() {
        typed(rt, &c.to_string());
    }
}

fn press(rt: &mut Runtime<App>, key: &str) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    (x, y)
}

fn lift(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

fn hold(rt: &mut Runtime<App>, seconds: f64) {
    for _ in 0..(seconds / FRAME).round() as usize {
        rt.frame(FRAME);
    }
}

type Cancel = fn(&mut Runtime<App>);

fn open_modal(rt: &mut Runtime<App>) {
    rt.update(|s, _| s.modal = true);
    hold(rt, 0.1);
}

fn close_modal(rt: &mut Runtime<App>) {
    rt.update(|s, _| s.modal = false);
    hold(rt, 0.1);
}

fn blur_window(rt: &mut Runtime<App>) {
    rt.window_focus(false);
    hold(rt, 0.1);
}

fn escape(rt: &mut Runtime<App>) {
    plain(rt, Key::Escape);
}

#[test]
fn quickstart_tab_reaches_the_field_and_up_changes_live_then_commits_on_release() {
    let mut rt = run();
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "quantity(ring)");
    plain(&mut rt, Key::Up);
    assert_eq!(take(&mut rt), ["change 6"]);
    release(&mut rt, Key::Up);
    assert_eq!(take(&mut rt), ["commit 6"]);
    let field = node(&rt, "quantity");
    assert_eq!(
        (
            &field["role"],
            &field["name"],
            &field["value"],
            &field["range"]
        ),
        (
            &json!("spin-button"),
            &json!("Quantity"),
            &json!("6"),
            &json!([6.0, 1.0, 99.0, 1.0])
        )
    );
    let increment = node(&rt, "quantity/increment");
    assert_eq!(
        (
            &increment["role"],
            &increment["name"],
            &increment["controls"]
        ),
        (
            &json!("button"),
            &json!("Increase quantity"),
            &json!(["quantity"])
        )
    );
}

#[test]
fn the_field_is_the_one_tab_stop_and_the_steppers_take_none() {
    let mut rt = run();
    focus(&mut rt, "before");
    let mut order = Vec::new();
    for _ in 0..3 {
        plain(&mut rt, Key::Tab);
        order.push(focused(&rt));
    }
    assert_eq!(order, ["quantity(ring)", "price(ring)", "after(ring)"]);
}

#[test]
fn typing_changes_the_value_live_and_leaving_the_field_commits_it_formatted() {
    let mut rt = run();
    focus(&mut rt, "price");
    select_all_and_type(&mut rt, "2,000");
    assert_eq!(
        take(&mut rt),
        ["change 2", "change 20", "change 200", "change 2000"]
    );
    assert_eq!(text(&rt, "price"), "2,000");
    plain(&mut rt, Key::Tab);
    assert_eq!(take(&mut rt), ["commit 2000"]);
    assert_eq!(text(&rt, "price"), "2,000.00");
}

#[test]
fn enter_commits_the_text_snapped_and_clamped_and_keeps_focus() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "150");
    assert_eq!(take(&mut rt), ["change 1", "change 15"]);
    assert!(states(&node(&rt, "quantity")).contains(&"invalid"));
    plain(&mut rt, Key::Enter);
    assert_eq!(take(&mut rt), ["change 99", "commit 99"]);
    assert_eq!(text(&rt, "quantity"), "99");
    assert!(!states(&node(&rt, "quantity")).contains(&"invalid"));
    assert_eq!(focused(&rt), "quantity(ring)");
}

#[test]
fn clearing_a_fractional_edit_commits_the_value_snapped_to_the_grid() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "5.5");
    assert_eq!(take(&mut rt).last().map(String::as_str), Some("change 5.5"));
    key(&mut rt, Key::Command('a'), CMD);
    plain(&mut rt, Key::Backspace);
    plain(&mut rt, Key::Tab);
    assert_eq!(take(&mut rt), ["change 6", "commit 6"]);
    let field = node(&rt, "quantity");
    assert_eq!(
        (&field["value"], &field["range"][0]),
        (&json!("6"), &json!(6.0))
    );
}

#[test]
fn up_at_the_maximum_keeps_the_value_and_the_typed_text_and_commits_nothing() {
    let mut rt = run();
    rt.update(|s, _| quantity().set_value(s, 99.0).unwrap());
    rt.frame(FRAME);
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "0");
    plain(&mut rt, Key::Up);
    release(&mut rt, Key::Up);
    assert_eq!(take(&mut rt), Vec::<String>::new());
    let field = node(&rt, "quantity");
    assert_eq!(
        (&field["value"], &field["range"][0]),
        (&json!("0"), &json!(99.0))
    );
    assert!(states(&field).contains(&"invalid"));
}

#[test]
fn a_letter_is_refused_and_the_caret_stays_where_it_was() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    plain(&mut rt, Key::Left);
    typed(&mut rt, "x");
    assert_eq!(text(&rt, "quantity"), "5");
    assert!(take(&mut rt).is_empty());
    typed(&mut rt, "1");
    assert_eq!(
        text(&rt, "quantity"),
        "15",
        "typing goes on at the caret before the 5"
    );
}

#[test]
fn escape_puts_back_the_value_from_before_typing_and_a_second_escape_blurs() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "42");
    assert_eq!(take(&mut rt), ["change 4", "change 42"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(take(&mut rt), ["change 5"]);
    assert_eq!(text(&rt, "quantity"), "5");
    assert_eq!(focused(&rt), "quantity(ring)");
    plain(&mut rt, Key::Escape);
    assert!(take(&mut rt).is_empty(), "nothing to commit");
    assert_eq!(focused(&rt), "");
}

#[test]
fn page_keys_home_and_end_step_and_command_with_an_arrow_is_left_to_the_app() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    plain(&mut rt, Key::PageUp);
    key(&mut rt, Key::Up, SHIFT);
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Home);
    plain(&mut rt, Key::Down);
    key(&mut rt, Key::Up, CMD);
    release(&mut rt, Key::Up);
    assert_eq!(
        take(&mut rt),
        [
            "change 15",
            "change 25",
            "change 99",
            "change 1",
            "commit 1"
        ]
    );
}

#[test]
fn a_stepper_click_steps_puts_focus_in_the_field_without_the_ring_and_commits() {
    let mut rt = run();
    focus(&mut rt, "before");
    let at = press(&mut rt, "quantity/increment");
    assert_eq!(take(&mut rt), ["change 6"]);
    assert_eq!(focused(&rt), "quantity");
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["commit 6"]);
    assert_eq!(text(&rt, "quantity"), "6");
}

#[test]
fn a_held_stepper_repeats_after_its_delay_and_stops_at_its_end() {
    let mut rt = run();
    rt.update(|s, _| {
        s.quantity = NumberInputState::new(
            Model::new(Grid::new(1.0, 10.0, 1.0).unwrap(), english(), 4.0).unwrap(),
        )
    });
    rt.frame(FRAME);
    let at = press(&mut rt, "quantity/increment");
    hold(&mut rt, 0.3);
    assert_eq!(take(&mut rt), ["change 5"], "no repeat before 400 ms");
    hold(&mut rt, 1.0);
    assert_eq!(
        take(&mut rt),
        ["change 6", "change 7", "change 8", "change 9", "change 10"]
    );
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["commit 10"]);
    assert!(states(&node(&rt, "quantity/increment")).contains(&"disabled"));
}

#[test]
fn a_stepper_look_paints_its_own_hover_and_press() {
    let paint = |rt: &Runtime<App>| {
        let all = rt.elements();
        let key = Some("quantity/increment");
        let look = all.iter().find(|e| e.key.as_deref() == key).unwrap();
        (look.hover, look.press)
    };
    let mut rt = run();
    assert_eq!(paint(&rt), (0.0, 0.0));
    let (x, y) = center(&rt, "quantity/increment");
    rt.pointer_move(x, y);
    hold(&mut rt, 0.5);
    assert_eq!(paint(&rt), (1.0, 0.0));
    rt.pointer_down(x, y);
    hold(&mut rt, 0.3);
    assert_eq!(paint(&rt), (1.0, 1.0));
    lift(&mut rt, (x, y));
    hold(&mut rt, 0.5);
    assert_eq!(paint(&rt), (1.0, 0.0));
}

#[test]
fn escape_during_a_held_stepper_puts_back_the_value_keeps_focus_and_commits_nothing() {
    let mut rt = run();
    let at = press(&mut rt, "quantity/increment");
    hold(&mut rt, 0.5);
    plain(&mut rt, Key::Escape);
    lift(&mut rt, at);
    assert_eq!(
        take(&mut rt),
        ["change 6", "change 7", "change 8", "change 5"]
    );
    assert_eq!(text(&rt, "quantity"), "5");
    assert_eq!(focused(&rt), "quantity");
}

#[test]
fn a_modal_or_a_window_blur_during_a_held_stepper_puts_back_the_value_and_commits_nothing() {
    let cancels: [(&str, Cancel); 2] = [("a modal", open_modal), ("a window blur", blur_window)];
    let holds: [(f64, &[&str]); 2] = [
        (0.0, &["change 6"]),
        (0.5, &["change 6", "change 7", "change 8"]),
    ];
    for (name, cancel) in cancels {
        for (seconds, steps) in holds {
            let mut rt = run();
            rt.window_focus(true);
            rt.frame(FRAME);
            let at = press(&mut rt, "quantity/increment");
            hold(&mut rt, seconds);
            assert_eq!(take(&mut rt), steps, "{name} after {seconds} s");
            cancel(&mut rt);
            lift(&mut rt, at);
            hold(&mut rt, 0.5);
            assert_eq!(take(&mut rt), ["change 5"], "{name} after {seconds} s");
            close_modal(&mut rt);
            assert_eq!(text(&rt, "quantity"), "5", "{name} after {seconds} s");
            assert!(take(&mut rt).is_empty(), "{name} after {seconds} s");
        }
    }
}

#[test]
fn the_app_setting_the_value_or_disabling_ends_a_held_stepper() {
    let mut rt = run();
    let at = press(&mut rt, "quantity/increment");
    hold(&mut rt, 0.5);
    assert_eq!(take(&mut rt), ["change 6", "change 7", "change 8"]);
    rt.update(|s, _| quantity().set_value(s, 30.0).unwrap());
    hold(&mut rt, 0.5);
    lift(&mut rt, at);
    hold(&mut rt, 0.5);
    assert_eq!(text(&rt, "quantity"), "30");
    assert!(
        take(&mut rt).is_empty(),
        "the ended press neither repeats nor commits"
    );

    let at = press(&mut rt, "quantity/increment");
    assert_eq!(take(&mut rt), ["change 31"]);
    rt.update(|s, tx| {
        quantity().set_disabled(s, true, tx);
        quantity().set_disabled(s, false, tx);
    });
    hold(&mut rt, 0.5);
    lift(&mut rt, at);
    hold(&mut rt, 0.5);
    assert_eq!(text(&rt, "quantity"), "31");
    assert_eq!(take(&mut rt), ["commit 31"], "only the disabling commits");
}

#[test]
fn a_cancelled_stepper_press_keeps_the_typed_edit_under_it_for_escape() {
    let cancels: [(&str, Cancel); 2] = [("Escape", escape), ("a window blur", blur_window)];
    for (name, cancel) in cancels {
        let mut rt = run();
        rt.window_focus(true);
        rt.frame(FRAME);
        focus(&mut rt, "quantity");
        select_all_and_type(&mut rt, "8");
        assert_eq!(take(&mut rt), ["change 8"]);
        let at = press(&mut rt, "quantity/increment");
        cancel(&mut rt);
        lift(&mut rt, at);
        assert_eq!(take(&mut rt), ["change 9", "change 8"], "{name}");
        assert_eq!(text(&rt, "quantity"), "8", "{name}");
        rt.window_focus(true);
        rt.frame(FRAME);
        plain(&mut rt, Key::Escape);
        assert_eq!(take(&mut rt), ["change 5"], "{name}");
        assert_eq!(text(&rt, "quantity"), "5", "{name}");
    }
}

#[test]
fn a_modal_during_a_held_stepper_puts_back_the_typed_edit_and_its_blur_commits_it() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "8");
    let at = press(&mut rt, "quantity/increment");
    open_modal(&mut rt);
    lift(&mut rt, at);
    assert_eq!(
        take(&mut rt),
        ["change 8", "change 9", "change 8", "commit 8"]
    );
    assert_eq!(focused(&rt), "dialog-first");
    close_modal(&mut rt);
    assert_eq!(text(&rt, "quantity"), "8");
    assert!(take(&mut rt).is_empty());
}

#[test]
fn a_held_stepper_waits_while_the_pointer_is_off_it() {
    let mut rt = run();
    let at = press(&mut rt, "quantity/decrement");
    let (x, y) = center(&rt, "after");
    rt.pointer_move(x, y);
    hold(&mut rt, 1.0);
    assert_eq!(take(&mut rt), ["change 4"]);
    rt.pointer_move(at.0, at.1);
    hold(&mut rt, 0.2);
    assert!(take(&mut rt).len() >= 2, "repeats go on back on it");
    lift(&mut rt, at);
    assert_eq!(take(&mut rt).len(), 1);
}

#[test]
fn shift_with_a_stepper_press_takes_the_large_step() {
    let mut rt = run();
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rt.physical_input(PhysicalInput::Modifiers(shift));
    rt.frame(FRAME);
    let at = press(&mut rt, "quantity/increment");
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["change 15", "commit 15"]);
}

#[test]
fn a_stepper_at_its_end_reads_disabled_and_a_press_on_it_does_nothing() {
    let mut rt = run();
    rt.update(|s, _| quantity().set_value(s, 1.0).unwrap());
    rt.frame(FRAME);
    assert!(states(&node(&rt, "quantity/decrement")).contains(&"disabled"));
    assert!(!states(&node(&rt, "quantity/increment")).contains(&"disabled"));
    focus(&mut rt, "before");
    let at = press(&mut rt, "quantity/decrement");
    lift(&mut rt, at);
    assert!(take(&mut rt).is_empty());
    assert_eq!(focused(&rt), "before", "a refused press moves no focus");
}

#[test]
fn assistive_steps_set_values_and_stepper_clicks_commit_at_once_and_move_no_focus() {
    let mut rt = run();
    focus(&mut rt, "before");
    rt.accessibility_action("quantity", Ak::Increment, None);
    rt.frame(FRAME);
    rt.accessibility_action(
        "quantity",
        Ak::SetValue,
        Some(ActionData::NumericValue(20.5)),
    );
    rt.frame(FRAME);
    rt.accessibility_action("quantity/decrement", Ak::Click, None);
    rt.frame(FRAME);
    assert_eq!(
        take(&mut rt),
        [
            "change 6",
            "commit 6",
            "change 21",
            "commit 21",
            "change 20",
            "commit 20"
        ]
    );
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn a_refused_assistive_step_keeps_the_typed_edit_and_commits_nothing() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "99");
    key(&mut rt, Key::Command('a'), CMD);
    typed(&mut rt, "999");
    assert_eq!(take(&mut rt), ["change 9", "change 99"]);
    rt.accessibility_action("quantity", Ak::Increment, None);
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), Vec::<String>::new());
    let field = node(&rt, "quantity");
    assert_eq!(
        (&field["value"], &field["range"][0]),
        (&json!("999"), &json!(99.0))
    );
    assert!(states(&field).contains(&"invalid"));
    plain(&mut rt, Key::Tab);
    assert_eq!(take(&mut rt), ["commit 99"]);
}

#[test]
fn set_value_writes_the_field_and_calls_back_nothing() {
    let mut rt = run();
    focus(&mut rt, "quantity");
    select_all_and_type(&mut rt, "7");
    take(&mut rt);
    rt.update(|s, _| quantity().set_value(s, 33.4).unwrap());
    rt.frame(FRAME);
    assert_eq!(text(&rt, "quantity"), "33");
    plain(&mut rt, Key::Tab);
    assert!(take(&mut rt).is_empty());
}

#[test]
fn disabling_from_a_change_commits_and_leaves_the_field_out_of_tab() {
    let mut rt = run();
    rt.update(|s, _| s.disable_at = Some(6.0));
    focus(&mut rt, "quantity");
    plain(&mut rt, Key::Up);
    assert_eq!(take(&mut rt), ["change 6", "commit 6"]);
    let field = node(&rt, "quantity");
    assert!(states(&field).contains(&"disabled"));
    for part in ["quantity/increment", "quantity/decrement"] {
        assert!(states(&node(&rt, part)).contains(&"disabled"));
    }
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "price(ring)");
    rt.accessibility_action("quantity", Ak::Increment, None);
    rt.frame(FRAME);
    assert!(take(&mut rt).is_empty());
}

#[test]
fn a_touch_steps_and_repeats_and_a_cancelled_one_puts_the_value_back() {
    use rune::TouchPhase;
    let mut rt = run();
    let (x, y) = center(&rt, "quantity/increment");
    rt.touch(1, TouchPhase::Started, x, y, 0.1);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, x, y, 0.15);
    rt.frame(FRAME);
    assert_eq!(take(&mut rt), ["change 6", "commit 6"]);
    rt.touch(2, TouchPhase::Started, x, y, 1.0);
    hold(&mut rt, 0.55);
    let held = take(&mut rt);
    rt.touch(2, TouchPhase::Cancelled, x, y, 1.55);
    hold(&mut rt, 0.5);
    assert!(held.len() > 1, "held: {held:?}");
    assert_eq!(take(&mut rt), ["change 6"]);
    assert_eq!(text(&rt, "quantity"), "6");
}

#[test]
fn a_stepper_at_its_end_or_disabled_offers_no_click_and_takes_no_press() {
    for disable in [false, true] {
        let mut rt = run();
        rt.update(|s, tx| {
            quantity().set_value(s, 99.0).unwrap();
            if disable {
                quantity().set_disabled(s, true, tx);
            }
        });
        rt.frame(FRAME);
        focus(&mut rt, "before");
        let k = "quantity/increment";
        let info = node(&rt, k);
        let queued = rt.accessibility_action(k, Ak::Click, None);
        rt.frame(FRAME);
        let at = press(&mut rt, k);
        hold(&mut rt, 0.6);
        lift(&mut rt, at);
        assert!(take(&mut rt).is_empty());
        assert_eq!(focused(&rt), "before");
        assert!(
            !queued && !info["actions"].to_string().to_lowercase().contains("click"),
            "wholly disabled {disable}: {info} queued {queued}"
        );
    }
}

#[test]
fn a_held_stepper_that_moves_among_its_siblings_still_commits() {
    fn swapping(s: &App, cx: &mut Cx<App>) -> El {
        let q = quantity().view(s, cx, "Quantity");
        let p = price()
            .increment("Price up", |_, _| el().size(24.0, 24.0))
            .view(s, cx, "Price");
        let actions = if s.modal {
            row().child(p.increment).child(q.increment)
        } else {
            row().child(q.increment).child(p.increment)
        };
        col().child(q.field).child(p.field).child(actions)
    }
    let mut rt = Runtime::new(app(), swapping, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    let at = press(&mut rt, "quantity/increment");
    assert_eq!(take(&mut rt), ["change 6"]);
    rt.update(|s, _| s.modal = true);
    rt.frame(FRAME);
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["commit 6"]);
}

#[test]
fn a_stepper_goes_where_its_look_places_it() {
    fn absolute(s: &App, cx: &mut Cx<App>) -> El {
        let q = quantity()
            .increment("Plus", |_, _| el().absolute(140.0, 20.0).size(24.0, 24.0))
            .view(s, cx, "Quantity");
        col().size(300.0, 180.0).child(q.field).child(q.increment)
    }
    let mut rt = Runtime::new(app(), absolute, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    let at = press(&mut rt, "quantity/increment");
    lift(&mut rt, at);
    assert_eq!(
        (at, take(&mut rt)),
        (
            (152.0, 32.0),
            vec!["change 6".to_owned(), "commit 6".to_owned()]
        )
    );
}

#[test]
fn a_press_beside_a_stepper_in_a_tall_row_steps_nothing() {
    fn tall(s: &App, cx: &mut Cx<App>) -> El {
        let q = quantity().view(s, cx, "Quantity");
        row().size(280.0, 100.0).child(q.field).child(q.increment)
    }
    let mut rt = Runtime::new(app(), tall, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    let (x, y) = center(&rt, "quantity/increment");
    let other = if y > 50.0 { 4.0 } else { 96.0 };
    rt.pointer_down(x, other);
    rt.frame(FRAME);
    lift(&mut rt, (x, other));
    assert!(
        rt.state.log.is_empty(),
        "({x},{other}) outside ({x},{y}) logged {:?}",
        rt.state.log
    );
}

#[test]
fn escape_cancels_a_stepper_held_at_its_end() {
    let mut rt = run();
    rt.update(|s, _| quantity().set_value(s, 98.0).unwrap());
    rt.frame(FRAME);
    let at = press(&mut rt, "quantity/increment");
    hold(&mut rt, 0.6);
    plain(&mut rt, Key::Escape);
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["change 99", "change 98"]);
}

#[test]
fn a_press_on_a_disabled_stepper_goes_to_nothing_around_it() {
    fn enclosing(s: &App, cx: &mut Cx<App>) -> El {
        let q = quantity().view(s, cx, "Quantity");
        col().child(q.field).child(
            row()
                .size(200.0, 50.0)
                .child(q.increment)
                .on_press(|s: &mut App| s.log.push("parent".to_owned())),
        )
    }
    let mut rt = Runtime::new(app(), enclosing, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.update(|s, tx| quantity().set_disabled(s, true, tx));
    rt.frame(FRAME);
    let at = press(&mut rt, "quantity/increment");
    lift(&mut rt, at);
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
}

#[test]
fn a_held_stepper_the_view_drops_puts_the_value_back() {
    fn swapping(s: &App, cx: &mut Cx<App>) -> El {
        let q = quantity().view(s, cx, "Quantity");
        let p = price()
            .increment("Price up", |_, _| el().size(24.0, 24.0))
            .view(s, cx, "Price");
        let actions = if s.modal { p.increment } else { q.increment };
        col().child(q.field).child(p.field).child(actions)
    }
    let mut rt = Runtime::new(app(), swapping, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    let at = press(&mut rt, "quantity/increment");
    assert_eq!(take(&mut rt), ["change 6"]);
    rt.update(|s, _| s.modal = true);
    rt.frame(FRAME);
    lift(&mut rt, at);
    assert_eq!(take(&mut rt), ["change 5"]);
}
