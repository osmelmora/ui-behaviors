use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{DatePickerPattern, Pattern, PatternError, check_pattern};
use rune_ui_behaviors::{
    DatePicker, DatePickerState, DatePickerWords, Layer, Window, lens, window,
};
use ui_behaviors::calendar::{Calendar, Config, Mode, RangeRules, Value};
use ui_behaviors::date::{Date, FieldOrder, Month};
use ui_behaviors::{DatePicker as Model, Overlays};

const WINDOW: Window<App> = window!(App => overlays);

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The test's own English name for a date, by Sakamoto's weekday rule.
fn english(y: i32, m: u32, d: u32) -> String {
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if m < 3 { y - 1 } else { y };
    let weekday =
        (year + year / 4 - year / 100 + year / 400 + SHIFT[m as usize - 1] + d as i32) % 7;
    let (weekday, month) = (WEEKDAYS[weekday as usize], MONTHS[m as usize - 1]);
    format!("{weekday}, {month} {d}, {y}")
}

fn iso(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn day_first(y: i32, m: u32, d: u32) -> String {
    format!("{d:02}.{m:02}.{y:04}")
}

#[derive(Clone, Copy)]
struct Setup {
    range: bool,
    day_first: bool,
    value: &'static [(i32, u32, u32)],
}

const SINGLE: Setup = Setup {
    range: false,
    day_first: false,
    value: &[],
};

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    /// The trigger is named without the date.
    TriggerWithoutDate,
    /// A pick leaves the popup open.
    StaysOpen,
    /// The app gives no today: focus opens on the first day.
    NoToday,
    /// The fields show dates in ISO 8601 where the app's format is day first.
    WrongFormat,
    /// The app's reader reads nothing.
    ReadsNothing,
    /// The hint is empty.
    NoHint,
    /// The app forgets its unavailable date.
    UnavailableForgotten,
    /// A Clear of the app's own empties the value and leaves focus on it, calling nothing back.
    ClearOfItsOwn,
    /// The day's look swallows a press on every day that can be picked.
    DayPressSwallowed,
}

struct App {
    overlays: Overlays,
    picker: DatePickerState,
    setup: Setup,
    broken: Option<NegativeControl>,
    changes: usize,
}

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn descriptor(s: &App) -> DatePicker<App> {
    let broken = s.broken;
    let picker = DatePicker::new("due", WINDOW, lens!(App => picker))
        .transition(Transition::none())
        .day(move |_, day| {
            let number = text(day.date.day().to_string());
            let inner = match broken {
                Some(NegativeControl::DayPressSwallowed) if day.date != d(2026, 10, 24) => el()
                    .size(32.0, 24.0)
                    .preserve_focus_on_press(true)
                    .on_press(|_: &mut App| {})
                    .child(number),
                _ => number,
            };
            el().size(32.0, 24.0).child(inner)
        })
        .blank(|_| el().size(32.0, 24.0))
        .field(|_, field| field.size(160.0, 24.0))
        .trigger(|_, _| el().size(32.0, 24.0).child(text("▾")))
        .surface(|_| col())
        .on_change(|s: &mut App, _: &Value, _: &mut Tx| s.changes += 1);
    let picker = match broken {
        Some(NegativeControl::NoToday) => picker,
        _ => picker.today(|_| Some(d(2026, 10, 16))),
    };
    let picker = match broken {
        Some(NegativeControl::UnavailableForgotten) => picker,
        _ => picker.unavailable(|_, date| date == d(2026, 10, 24)),
    };
    let picker = match (s.setup.day_first, broken) {
        (true, Some(NegativeControl::WrongFormat)) => picker
            .numeric(FieldOrder::Dmy, '.')
            .format(|_, date| date.to_string()),
        (true, _) => picker.numeric(FieldOrder::Dmy, '.'),
        (false, _) => picker,
    };
    match broken {
        Some(NegativeControl::TriggerWithoutDate) => picker.words(DatePickerWords {
            trigger: |_, dialog, _| dialog.to_owned(),
            ..DatePickerWords::default()
        }),
        Some(NegativeControl::ReadsNothing) => picker.parse(|_, _| None),
        Some(NegativeControl::NoHint) => picker.hint(|_| String::new()),
        _ => picker,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 24.0)
        .on_press(|_: &mut App| {})
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let picker = descriptor(s);
    let parts = picker.view(s, cx, &mut layer);
    let clear = match s.broken {
        Some(NegativeControl::ClearOfItsOwn) => el()
            .key("due/clear")
            .role("button")
            .label("Clear")
            .size(60.0, 24.0)
            .focusable(true)
            .on_press(|s: &mut App, _: &mut Tx| {
                let empty = Value::empty(s.picker.model().calendar().config().mode);
                let _ = descriptor(s).set_value(s, empty);
            }),
        _ => parts.clear,
    };
    let page = col()
        .child(stop("before"))
        .child(
            row()
                .child(parts.input)
                .children(parts.end_input)
                .child(parts.trigger)
                .child(clear),
        )
        .child(parts.hint)
        .child(stop("after"))
        .child(text(s.changes.to_string()).key("changes"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn run(setup: Setup, broken: Option<NegativeControl>) -> Runtime<App> {
    let mode = match setup.range {
        true => Mode::Range(RangeRules::default()),
        false => Mode::Single {
            deselectable: false,
        },
    };
    let dates: Vec<Date> = setup
        .value
        .iter()
        .map(|&(y, m, day)| d(y, m, day))
        .collect();
    let value = match (setup.range, dates.as_slice()) {
        (true, [start, end]) => Value::Range(Some((*start, *end))),
        (true, _) => Value::Range(None),
        (false, dates) => Value::Single(dates.first().copied()),
    };
    let config = Config {
        mode,
        ..Config::default()
    };
    let calendar = Calendar::new(config, value, Month::new(2026, 10).unwrap()).unwrap();
    let mut model = Model::new(calendar).unwrap();
    model.set_close_on_select(broken != Some(NegativeControl::StaysOpen));
    let app = App {
        overlays: Overlays::new(),
        picker: DatePickerState::new(model),
        setup,
        broken,
        changes: 0,
    };
    let mut rt = Runtime::new(app, view, (900.0, 600.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev, tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn pattern(setup: Setup) -> Pattern {
    let (field_names, end_input_key, dialog_name) = match setup.range {
        true => (
            vec!["Start date".to_owned(), "End date".to_owned()],
            Some("due/end-input".to_owned()),
            "Choose dates",
        ),
        false => (vec!["Date".to_owned()], None, "Choose date"),
    };
    let (format, hint): (fn(i32, u32, u32) -> String, _) = match setup.day_first {
        true => (day_first, "DD.MM.YYYY"),
        false => (iso, "YYYY-MM-DD"),
    };
    Pattern::DatePicker(Box::new(DatePickerPattern {
        before_key: "before".to_owned(),
        after_key: "after".to_owned(),
        input_key: "due/input".to_owned(),
        end_input_key,
        trigger_key: "due".to_owned(),
        clear_key: "due/clear".to_owned(),
        field_names,
        dialog_name: dialog_name.to_owned(),
        hint: hint.to_owned(),
        today: (2026, 10, 16),
        value: setup.value.to_vec(),
        refused: (2026, 10, 24),
        unreadable: "not a date".to_owned(),
        format,
        day_name: english,
        changes_key: "changes".to_owned(),
    }))
}

fn passes(setup: Setup) {
    let mut rt = run(setup, None);
    match check_pattern(&mut rt, pattern(setup)) {
        Ok(report) => assert!(report.assertions > 100, "{report:?}"),
        Err(error) => panic!("{error:?}"),
    }
}

fn fails_at(setup: Setup, broken: NegativeControl, step: &str) {
    let mut rt = run(setup, Some(broken));
    match check_pattern(&mut rt, pattern(setup)) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("the broken date picker passed: {other:?}"),
    }
}

#[test]
fn a_single_date() {
    passes(SINGLE);
}

#[test]
fn a_single_date_set_at_the_start() {
    passes(Setup {
        value: &[(2026, 10, 20)],
        ..SINGLE
    });
}

#[test]
fn a_range() {
    passes(Setup {
        range: true,
        ..SINGLE
    });
}

#[test]
fn a_range_set_at_the_start() {
    passes(Setup {
        range: true,
        value: &[(2026, 10, 19), (2026, 10, 21)],
        ..SINGLE
    });
}

const HELD_AND_REFUSED: Setup = Setup {
    value: &[(2026, 10, 24)],
    ..SINGLE
};

#[test]
fn a_single_date_that_cant_be_picked_set_at_the_start() {
    passes(HELD_AND_REFUSED);
}

#[test]
fn a_range_whose_end_cant_be_picked_set_at_the_start() {
    passes(Setup {
        range: true,
        value: &[(2026, 10, 21), (2026, 10, 24)],
        ..SINGLE
    });
}

#[test]
fn a_range_from_a_day_that_cant_be_picked_into_the_next_month_set_at_the_start() {
    passes(Setup {
        range: true,
        value: &[(2026, 10, 24), (2026, 11, 5)],
        ..SINGLE
    });
}

#[test]
fn a_held_date_that_cant_be_picked_and_reads_valid_fails() {
    fails_at(
        HELD_AND_REFUSED,
        NegativeControl::UnavailableForgotten,
        "start: due/input's role, name, value, description and invalid state",
    );
}

#[test]
fn a_single_date_day_first() {
    passes(Setup {
        day_first: true,
        ..SINGLE
    });
}

#[test]
fn a_trigger_named_without_the_date_fails() {
    fails_at(
        SINGLE,
        NegativeControl::TriggerWithoutDate,
        "Enter picks the day: the trigger's role and name",
    );
}

#[test]
fn a_pick_that_leaves_the_popup_open_fails() {
    fails_at(
        SINGLE,
        NegativeControl::StaysOpen,
        "Enter picks the day: dialogs open",
    );
}

#[test]
fn focus_opening_on_the_first_day_fails() {
    fails_at(
        SINGLE,
        NegativeControl::NoToday,
        "a press on the trigger opens: focus on the day",
    );
}

#[test]
fn a_format_other_than_the_apps_fails() {
    let setup = Setup {
        day_first: true,
        ..SINGLE
    };
    fails_at(
        setup,
        NegativeControl::WrongFormat,
        "Enter picks the day: due/input's role, name, value",
    );
}

#[test]
fn a_reader_that_reads_nothing_fails() {
    fails_at(
        SINGLE,
        NegativeControl::ReadsNothing,
        "Enter commits a typed date: due/input's role, name, value",
    );
}

#[test]
fn a_field_without_its_hint_fails() {
    fails_at(
        SINGLE,
        NegativeControl::NoHint,
        "start: due/input's role, name, value, description",
    );
}

#[test]
fn a_date_that_cant_be_picked_typed_and_taken_fails() {
    fails_at(
        SINGLE,
        NegativeControl::UnavailableForgotten,
        "the refused date typed reads invalid: due/input's role, name, value",
    );
}

#[test]
fn a_clear_that_leaves_focus_and_calls_nothing_back_fails() {
    fails_at(SINGLE, NegativeControl::ClearOfItsOwn, "Clear: focus");
}

#[test]
fn a_single_date_set_the_day_before_the_refused_date() {
    passes(Setup {
        value: &[(2026, 10, 23)],
        ..SINGLE
    });
}

#[test]
fn a_day_that_swallows_presses_fails() {
    fails_at(
        SINGLE,
        NegativeControl::DayPressSwallowed,
        "a press on a day picks it: dialogs open",
    );
}

#[test]
fn a_range_whose_days_swallow_presses_fails() {
    let setup = Setup {
        range: true,
        ..SINGLE
    };
    fails_at(
        setup,
        NegativeControl::DayPressSwallowed,
        "a press on a day starts a range: due/end-input's role, name, value",
    );
}
