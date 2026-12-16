use crate::common;

use common::drive::*;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::ui_behaviors::calendar::{Calendar, Config, Mode, RangeRules, Value};
use rune_ui_behaviors::ui_behaviors::date::{Date, FieldOrder, Month};
use rune_ui_behaviors::ui_behaviors::{self, Overlays};
use rune_ui_behaviors::{
    DatePicker, DatePickerState, DatePickerWords, Layer, Window, lens, window,
};

const WINDOW: Window<App> = window!(App => overlays);

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

struct App {
    overlays: Overlays,
    picker: DatePickerState,
    changes: Vec<Value>,
    /// The value each press of the form's default button saw.
    submits: Vec<Value>,
    day_first: bool,
    /// Rune's web focus, where an element with a press takes focus unless it says otherwise.
    web: bool,
    clear: ClearSetup,
    /// The one day that can't be picked.
    unavailable: Date,
}

/// How the app words and draws Clear.
#[derive(Clone, Copy, PartialEq)]
enum ClearSetup {
    /// The default words and look.
    Default,
    /// French words, the default look.
    Words,
    /// A look of its own, given before the French words.
    LookThenWords,
    /// A look of its own, given after the French words.
    WordsThenLook,
}

fn french() -> DatePickerWords<App> {
    DatePickerWords {
        clear: |_| "Effacer".to_owned(),
        ..DatePickerWords::default()
    }
}

fn own_clear(_: &App) -> El {
    el().size(60.0, 24.0).child(text("×"))
}

fn d(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

fn picker(s: &App) -> DatePicker<App> {
    let range = s.picker.model().is_range();
    let picker = DatePicker::new("due", WINDOW, lens!(App => picker))
        .transition(Transition::none())
        .today(|_| Some(d(2026, 10, 16)))
        .unavailable(|s: &App, date| date == s.unavailable)
        .day(|_, day| {
            el().size(32.0, 24.0)
                .child(text(day.date.day().to_string()))
        })
        .blank(|_| el().size(32.0, 24.0))
        .field(|_, field| field.size(160.0, 24.0))
        .surface(|_| col())
        .presets(move |_| match range {
            false => vec![
                ("Christmas".to_owned(), Value::Single(Some(d(2026, 12, 25)))),
                ("Closed".to_owned(), Value::Single(Some(d(2026, 10, 24)))),
            ],
            true => vec![(
                "Week".to_owned(),
                Value::Range(Some((d(2026, 11, 2), d(2026, 11, 8)))),
            )],
        })
        .on_change(|s: &mut App, value: &Value, _: &mut Tx| s.changes.push(value.clone()));
    let picker = match s.clear {
        ClearSetup::Default => picker,
        ClearSetup::Words => picker.words(french()),
        ClearSetup::LookThenWords => picker.clear(own_clear).words(french()),
        ClearSetup::WordsThenLook => picker.words(french()).clear(own_clear),
    };
    match s.day_first {
        true => picker.numeric(FieldOrder::Dmy, '.'),
        false => picker,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.web {
        cx.web_focus();
    }
    let mut layer = Layer::new(WINDOW, s);
    let parts = picker(s).view(s, cx, &mut layer);
    let submit = el()
        .key("submit")
        .role("button")
        .label("Submit")
        .size(80.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| {
            let value = s.picker.model().calendar().value().clone();
            s.submits.push(value);
        });
    let page = col()
        .child(button("before"))
        .child(
            row()
                .child(parts.input)
                .children(parts.end_input)
                .child(parts.trigger)
                .child(parts.clear),
        )
        .child(parts.hint)
        .child(submit)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn app_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    WINDOW.on_key(s, ev, tx)
}

fn state(mode: Mode, value: Value, close_on_select: bool) -> DatePickerState {
    let config = Config {
        mode,
        ..Config::default()
    };
    let calendar = Calendar::new(config, value, Month::new(2026, 10).unwrap()).unwrap();
    let mut model = ui_behaviors::DatePicker::new(calendar).unwrap();
    model.set_close_on_select(close_on_select);
    DatePickerState::new(model)
}

fn runtime(picker: DatePickerState, day_first: bool, web: bool) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        picker,
        changes: Vec::new(),
        submits: Vec::new(),
        day_first,
        web,
        clear: ClearSetup::Default,
        unavailable: d(2026, 10, 24),
    };
    let mut rt = Runtime::new(app, view, (900.0, 600.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(app_key);
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

const SINGLE: Mode = Mode::Single {
    deselectable: false,
};

fn single(value: Option<Date>) -> Runtime<App> {
    runtime(state(SINGLE, Value::Single(value), true), false, false)
}

fn range(value: Option<(Date, Date)>) -> Runtime<App> {
    let mode = Mode::Range(RangeRules::default());
    runtime(state(mode, Value::Range(value), true), false, false)
}

fn open(rt: &Runtime<App>) -> bool {
    mounted(rt, "due-popup")
}

fn value(rt: &Runtime<App>, key: &str) -> String {
    node(rt, key)["value"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn invalid(rt: &Runtime<App>, key: &str) -> bool {
    states(&node(rt, key)).contains(&"invalid")
}

fn picked(rt: &Runtime<App>) -> &Value {
    rt.state.picker.model().calendar().value()
}

/// Types `text` in the field keyed `field`, from the field's own text.
fn type_in(rt: &mut Runtime<App>, field: &'static str, text: &str) {
    focus(rt, field);
    typed(rt, text);
}

fn open_by_keyboard(rt: &mut Runtime<App>) {
    focus(rt, "due");
    plain(rt, Key::Enter);
    settle(rt);
    assert!(open(rt));
}

#[test]
fn a_typed_date_commits_on_enter_and_shows_as_the_app_writes_it() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "2026-10-20");
    assert!(rt.state.changes.is_empty(), "typing changes only the text");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.changes, [Value::Single(Some(d(2026, 10, 20)))]);
    assert_eq!(value(&rt, "due/input"), "2026-10-20");
    assert_eq!(
        rt.state.submits,
        [Value::Single(Some(d(2026, 10, 20)))],
        "Enter goes on to the form's default button, after the commit"
    );
}

#[test]
fn a_typed_date_commits_as_focus_leaves_the_field() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "2026-11-05");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "due(ring)");
    assert_eq!(picked(&rt), &Value::Single(Some(d(2026, 11, 5))));
}

#[test]
fn day_first_reads_and_writes_day_first_and_its_hint_says_so() {
    let model = state(SINGLE, Value::Single(None), true);
    let mut rt = runtime(model, true, false);
    assert_eq!(node(&rt, "due/hint")["name"], "DD.MM.YYYY");
    assert_eq!(node(&rt, "due/input")["description"], "DD.MM.YYYY");
    type_in(&mut rt, "due/input", "3.12.2026");
    plain(&mut rt, Key::Enter);
    assert_eq!(picked(&rt), &Value::Single(Some(d(2026, 12, 3))));
    assert_eq!(value(&rt, "due/input"), "03.12.2026");
    // The trigger opens on its month.
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2026-12-03(ring)");
}

#[test]
fn text_that_isnt_a_pickable_date_stays_as_typed_and_reads_invalid() {
    let mut rt = single(Some(d(2026, 10, 16)));
    assert_eq!(node(&rt, "due/input")["description"], "YYYY-MM-DD");
    focus(&mut rt, "due/input");
    for _ in 0.."2026-10-16".len() {
        plain(&mut rt, Key::Backspace);
    }
    typed(&mut rt, "2026-10-24");
    plain(&mut rt, Key::Enter);
    assert!(invalid(&rt, "due/input"));
    assert_eq!(value(&rt, "due/input"), "2026-10-24");
    assert_eq!(picked(&rt), &Value::Single(Some(d(2026, 10, 16))));
    assert!(rt.state.changes.is_empty());
}

#[test]
fn a_value_that_cant_be_picked_reads_invalid_in_the_field_that_shows_it() {
    let rt = single(Some(d(2026, 10, 24)));
    assert!(invalid(&rt, "due/input"), "an unavailable day");

    let mut rt = single(Some(d(2026, 10, 20)));
    assert!(!invalid(&rt, "due/input"));
    rt.update(|s, _| s.unavailable = d(2026, 10, 20));
    rt.frame(FRAME);
    assert!(invalid(&rt, "due/input"), "a chosen day the app closes");
    focus(&mut rt, "due/input");
    plain(&mut rt, Key::Backspace);
    typed(&mut rt, "1");
    plain(&mut rt, Key::Enter);
    assert!(!invalid(&rt, "due/input"), "a day that can be picked");

    let rt = range(Some((d(2026, 10, 20), d(2026, 10, 24))));
    assert!(!invalid(&rt, "due/input"));
    assert!(invalid(&rt, "due/end-input"), "the range's end alone");

    let config = Config {
        mode: SINGLE,
        min: Some(d(2026, 10, 10)),
        ..Config::default()
    };
    let value = Value::Single(Some(d(2026, 10, 3)));
    let calendar = Calendar::new(config, value, Month::new(2026, 10).unwrap()).unwrap();
    let model = ui_behaviors::DatePicker::new(calendar).unwrap();
    let rt = runtime(DatePickerState::new(model), false, false);
    assert!(invalid(&rt, "due/input"), "a day before the earliest one");
}

#[test]
fn a_value_from_elsewhere_replaces_typed_text_and_the_field_edits_from_it() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "nope");
    plain(&mut rt, Key::Enter);
    assert!(invalid(&rt, "due/input"));
    rt.update(|s, _| {
        let p = picker(s);
        p.set_value(s, Value::Single(Some(d(2026, 11, 5)))).unwrap();
    });
    rt.frame(FRAME);
    assert_eq!(value(&rt, "due/input"), "2026-11-05");
    assert!(!invalid(&rt, "due/input"));
    assert!(
        rt.state.changes.is_empty(),
        "the app's own call calls nothing back"
    );
    plain(&mut rt, Key::Backspace);
    assert_eq!(value(&rt, "due/input"), "2026-11-0");
}

#[test]
fn the_trigger_is_named_by_the_value_and_opens_a_dialog_named_on_its_own() {
    let mut rt = single(Some(d(2026, 10, 16)));
    assert_eq!(
        node(&rt, "due")["name"],
        "Choose date, Friday, October 16, 2026"
    );
    click(&mut rt, "due");
    settle(&mut rt);
    let dialog = node(&rt, "due-popup");
    assert_eq!(
        (dialog["role"].as_str(), dialog["name"].as_str()),
        (Some("dialog"), Some("Choose date"))
    );
    assert_eq!(
        focused(&rt),
        "due/d/2026-10-16",
        "the selected day, without the ring"
    );
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "due");
}

#[test]
fn opening_focuses_the_selected_day_else_today_never_previous() {
    let mut rt = single(None);
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2026-10-16(ring)");
    // Focus left on another day is forgotten on the next opening.
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::PageDown);
    assert_eq!(focused(&rt), "due/d/2026-11-17(ring)");
    plain(&mut rt, Key::Escape);
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2026-10-16(ring)");

    let mut rt = single(Some(d(2027, 3, 9)));
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2027-03-09(ring)");
}

#[test]
fn alt_down_in_the_field_opens_on_the_tab_stop() {
    let mut rt = single(None);
    focus(&mut rt, "due/input");
    key(&mut rt, Key::Down, ALT);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(focused(&rt), "due/d/2026-10-16(ring)");
}

#[test]
fn a_typed_date_opens_the_calendar_on_its_month() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "2027-03-09");
    click(&mut rt, "due");
    settle(&mut rt);
    assert_eq!(picked(&rt), &Value::Single(Some(d(2027, 3, 9))));
    assert_eq!(focused(&rt), "due/d/2027-03-09");
    assert_eq!(node(&rt, "due/heading")["name"], "March 2027");
}

#[test]
fn picking_a_day_fills_the_field_closes_and_returns_focus_to_the_trigger() {
    let mut rt = single(None);
    open_by_keyboard(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(value(&rt, "due/input"), "2026-10-17");
    assert_eq!(focused(&rt), "due(ring)");
    assert!(
        rt.state.submits.is_empty(),
        "Enter on a day reaches no default button"
    );

    click(&mut rt, "due");
    settle(&mut rt);
    click(&mut rt, "due/d/2026-10-22");
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(value(&rt, "due/input"), "2026-10-22");
    assert_eq!(focused(&rt), "due");
}

#[test]
fn enter_on_next_in_the_open_popup_turns_the_month_and_keeps_it_open() {
    let mut rt = single(None);
    open_by_keyboard(&mut rt);
    focus(&mut rt, "due/next");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(node(&rt, "due/heading")["name"], "November 2026");
    assert_eq!(focused(&rt), "due/next(ring)");
    assert!(rt.state.submits.is_empty());
}

#[test]
fn with_close_on_select_off_a_pick_keeps_it_open() {
    let mut rt = runtime(state(SINGLE, Value::Single(None), false), false, false);
    open_by_keyboard(&mut rt);
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(value(&rt, "due/input"), "2026-10-16");
    click(&mut rt, "due/preset/0");
    settle(&mut rt);
    assert!(open(&rt), "a preset keeps it open too");
}

#[test]
fn a_range_takes_each_end_from_its_own_field_and_waits_for_both() {
    let mut rt = range(None);
    assert_eq!(node(&rt, "due/input")["name"], "Start date");
    assert_eq!(node(&rt, "due/end-input")["name"], "End date");
    type_in(&mut rt, "due/input", "2026-10-20");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.changes.is_empty());
    assert_eq!(value(&rt, "due/input"), "2026-10-20");
    type_in(&mut rt, "due/end-input", "2026-10-23");
    plain(&mut rt, Key::Enter);
    let both = Value::Range(Some((d(2026, 10, 20), d(2026, 10, 23))));
    assert_eq!(rt.state.changes, [both]);
    assert_eq!(
        node(&rt, "due")["name"],
        "Choose dates, Tuesday, October 20, 2026 to Friday, October 23, 2026"
    );
    open_by_keyboard(&mut rt);
    assert_eq!(node(&rt, "due-popup")["name"], "Choose dates");
}

#[test]
fn a_range_end_before_its_start_reads_invalid() {
    let mut rt = range(Some((d(2026, 10, 20), d(2026, 10, 23))));
    focus(&mut rt, "due/end-input");
    for _ in 0..2 {
        plain(&mut rt, Key::Backspace);
    }
    typed(&mut rt, "10");
    plain(&mut rt, Key::Enter);
    assert!(invalid(&rt, "due/end-input"));
    assert!(!invalid(&rt, "due/input"));
    assert_eq!(
        picked(&rt),
        &Value::Range(Some((d(2026, 10, 20), d(2026, 10, 23))))
    );
}

#[test]
fn picking_a_range_shows_its_start_while_the_end_is_picked_and_closes_after_the_end() {
    let mut rt = range(None);
    click(&mut rt, "due");
    settle(&mut rt);
    click(&mut rt, "due/d/2026-10-12");
    assert_eq!(value(&rt, "due/input"), "2026-10-12");
    assert_eq!(value(&rt, "due/end-input"), "");
    assert!(open(&rt));
    click(&mut rt, "due/d/2026-10-15");
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(value(&rt, "due/end-input"), "2026-10-15");
}

#[test]
fn escape_twice_after_a_range_start_drops_the_start_then_closes() {
    let mut rt = range(None);
    type_in(&mut rt, "due/input", "2026-10-20");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.picker.model().calendar().anchor(),
        Some(d(2026, 10, 20))
    );
    key(&mut rt, Key::Down, ALT);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(
        focused(&rt),
        "due/d/2026-10-16(ring)",
        "today: a range's start is no Tab stop"
    );
    plain(&mut rt, Key::Escape);
    assert!(open(&rt), "the first Escape drops the start");
    assert_eq!(rt.state.picker.model().calendar().anchor(), None);
    assert_eq!(value(&rt, "due/input"), "");
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "due(ring)");
}

#[test]
fn presets_pick_their_value_read_pressed_and_close() {
    let mut rt = single(None);
    open_by_keyboard(&mut rt);
    let christmas = node(&rt, "due/preset/0");
    assert_eq!(christmas["role"], "button");
    assert!(!states(&christmas).contains(&"checked"), "{christmas}");
    let closed = node(&rt, "due/preset/1");
    assert!(states(&closed).contains(&"disabled"), "{closed}");
    click(&mut rt, "due/preset/1");
    assert!(
        open(&rt) && rt.state.changes.is_empty(),
        "a disabled preset picks nothing"
    );

    click(&mut rt, "due/preset/0");
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(rt.state.changes, [Value::Single(Some(d(2026, 12, 25)))]);
    assert_eq!(value(&rt, "due/input"), "2026-12-25");
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2026-12-25(ring)");
    assert!(
        states(&node(&rt, "due/preset/0")).contains(&"checked"),
        "pressed"
    );
}

#[test]
fn clear_empties_the_value_and_focuses_the_field() {
    let mut rt = single(Some(d(2026, 10, 20)));
    assert_eq!(node(&rt, "due/clear")["name"], "Clear");
    click(&mut rt, "due/clear");
    assert_eq!(rt.state.changes, [Value::Single(None)]);
    assert_eq!(value(&rt, "due/input"), "");
    assert_eq!(focused(&rt), "due/input");
}

#[test]
fn with_web_focus_tab_runs_field_trigger_popup_and_out() {
    let model = state(SINGLE, Value::Single(None), true);
    let mut rt = runtime(model, false, true);
    focus(&mut rt, "before");
    for stop in [
        "due/input(ring)",
        "due(ring)",
        "due/clear(ring)",
        "submit(ring)",
    ] {
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), stop);
    }
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "due/d/2026-10-16(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "due/preset/0(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    key(&mut rt, Key::Tab, SHIFT);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "due/previous(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "due(ring)");
}

#[test]
fn a_disabled_picker_takes_no_typing_and_opens_nothing() {
    let mut rt = single(Some(d(2026, 10, 20)));
    rt.update(|s, _| picker(s).set_disabled(s, true));
    rt.frame(FRAME);
    for part in ["due/input", "due", "due/clear"] {
        assert!(states(&node(&rt, part)).contains(&"disabled"), "{part}");
    }
    click(&mut rt, "due");
    settle(&mut rt);
    assert!(!open(&rt));
}

#[test]
fn escape_in_a_field_blurs_it_as_any_wrapped_field_and_the_blur_commits() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "2026-10-20");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "");
    assert_eq!(picked(&rt), &Value::Single(Some(d(2026, 10, 20))));
    assert!(!open(&rt));
}

#[test]
fn enter_on_clear_clears_and_never_submits_the_form() {
    let mut rt = single(Some(d(2026, 10, 20)));
    focus(&mut rt, "due/clear");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        (picked(&rt), &rt.state.submits),
        (&Value::Single(None), &Vec::new()),
    );
    assert_eq!(focused(&rt), "due/input(ring)");
}

#[test]
fn enter_on_a_preset_picks_it_and_never_submits_the_form() {
    let mut rt = single(None);
    open_by_keyboard(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "due/preset/0(ring)");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(
        (picked(&rt), &rt.state.submits, open(&rt)),
        (&Value::Single(Some(d(2026, 12, 25))), &Vec::new(), false),
    );
    assert_eq!(focused(&rt), "due(ring)");
}

#[test]
fn text_left_behind_by_a_dropped_range_start_stays_gone() {
    let mut rt = range(None);
    type_in(&mut rt, "due/end-input", "bad date");
    plain(&mut rt, Key::Enter);
    assert!(invalid(&rt, "due/end-input"));
    open_by_keyboard(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(value(&rt, "due/end-input"), "");
    assert!(!invalid(&rt, "due/end-input"));
    plain(&mut rt, Key::Escape);
    assert!(open(&rt));
    assert_eq!(rt.state.picker.model().calendar().anchor(), None);
    assert_eq!(
        (value(&rt, "due/end-input"), invalid(&rt, "due/end-input")),
        (String::new(), false),
    );
}

#[test]
fn text_left_behind_stays_gone_when_the_app_sets_the_old_value_back() {
    let mut rt = single(None);
    type_in(&mut rt, "due/input", "bad date");
    plain(&mut rt, Key::Enter);
    assert!(invalid(&rt, "due/input"));
    rt.update(|s, _| {
        picker(s)
            .set_value(s, Value::Single(Some(d(2026, 11, 5))))
            .unwrap();
    });
    rt.frame(FRAME);
    assert_eq!(value(&rt, "due/input"), "2026-11-05");
    rt.update(|s, _| picker(s).set_value(s, Value::Single(None)).unwrap());
    rt.frame(FRAME);
    assert_eq!(
        (value(&rt, "due/input"), invalid(&rt, "due/input")),
        (String::new(), false),
    );
}

#[test]
fn clear_shows_and_is_named_by_the_app_s_words_unless_the_app_draws_it() {
    let clear_text = |setup| {
        let mut rt = single(None);
        rt.update(|s, _| s.clear = setup);
        rt.frame(FRAME);
        let clear = node(&rt, "due/clear");
        let shown: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some("due/clear"))
            .filter_map(|e| e.text)
            .collect();
        (clear["name"].as_str().unwrap_or_default().to_owned(), shown)
    };
    let words = |name: &str, shown: &[&str]| {
        (
            name.to_owned(),
            shown.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(clear_text(ClearSetup::Default), words("Clear", &["Clear"]));
    assert_eq!(
        clear_text(ClearSetup::Words),
        words("Effacer", &["Effacer"])
    );
    assert_eq!(clear_text(ClearSetup::LookThenWords), words("Effacer", &[]));
    assert_eq!(clear_text(ClearSetup::WordsThenLook), words("Effacer", &[]));
}
