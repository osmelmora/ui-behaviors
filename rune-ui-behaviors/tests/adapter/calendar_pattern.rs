use std::num::NonZeroU8;

use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    CalendarDate, CalendarPattern, ExpectedCalendarMode, Pattern, PatternError, check_pattern,
};
use rune_ui_behaviors::ui_behaviors::calendar::{Config, Mode, PageBy, RangeRules, Value};
use rune_ui_behaviors::ui_behaviors::date::{Date, Month, Weekday};
use rune_ui_behaviors::ui_behaviors::{self, LayoutDirection};
use rune_ui_behaviors::{Calendar, CalendarState, CalendarWords, lens};

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// What the app sets up, from which both the calendar and the pattern are built.
#[derive(Clone)]
struct Setup {
    mode: ExpectedCalendarMode,
    months: u8,
    page_by_page: bool,
    week_start: u8,
    fixed_weeks: bool,
    show_outside_days: bool,
    first_month: (i32, u32),
    today: Option<CalendarDate>,
    value: Vec<CalendarDate>,
    min: Option<CalendarDate>,
    max: Option<CalendarDate>,
    unavailable: fn(i32, u32, u32) -> bool,
    rtl: bool,
    read_only: bool,
    disabled: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Broken {
    /// The kit hides each day's look, and with it the day, from assistive technology.
    HiddenDays,
    /// The kit puts a focusable dot in each day, a Tab stop of its own.
    FocusableInside,
    /// The kit's dot in each day takes focus outside the Tab order.
    FocusableOffTab,
    /// The kit's Previous and Next swallow Enter before the button's press.
    ButtonsEatEnter,
    /// The app forgets to count its change callbacks.
    ForgetsChanges,
}

struct App {
    calendar: CalendarState,
    setup: Setup,
    broken: Option<Broken>,
    changes: usize,
    app_keys: usize,
}

fn none(_: i32, _: u32, _: u32) -> bool {
    false
}

fn weekend(y: i32, m: u32, d: u32) -> bool {
    let weekday = Date::new(y, m, d).unwrap().weekday();
    matches!(weekday, Weekday::Saturday | Weekday::Sunday)
}

fn date((y, m, d): CalendarDate) -> Date {
    Date::new(y, m, d).unwrap()
}

fn iso_month(y: i32, m: u32) -> String {
    format!("{y:04}-{m:02}")
}

fn words() -> CalendarWords<App> {
    CalendarWords {
        month: |_, m| iso_month(i32::from(m.year()), u32::from(m.month())),
        heading: |_, first, last| {
            let (first, last) = (
                iso_month(i32::from(first.year()), u32::from(first.month())),
                iso_month(i32::from(last.year()), u32::from(last.month())),
            );
            if first == last {
                first
            } else {
                format!("{first} to {last}")
            }
        },
        weekday: |_, w| WEEKDAYS[w.index()].to_owned(),
        date: |_, d| d.to_string(),
        ..CalendarWords::default()
    }
}

fn calendar() -> Calendar<App> {
    Calendar::new("cal", lens!(App => calendar))
        .words(words())
        .day(|s: &App, day| {
            let look = el()
                .size(30.0, 24.0)
                .child(text(day.date.day().to_string()));
            match s.broken {
                Some(Broken::HiddenDays) => look.a11y_hidden(),
                Some(Broken::FocusableInside) => look.child(
                    el().key(format!("dot-{}", day.date))
                        .focusable(true)
                        .size(4.0, 4.0),
                ),
                Some(Broken::FocusableOffTab) => look.child(
                    el().key(format!("dot-{}", day.date))
                        .role("button")
                        .label(format!("Note on {}", day.date))
                        .focusable(true)
                        .tab_index(-1)
                        .on_press(|_: &mut App| {})
                        .size(4.0, 4.0),
                ),
                _ => look,
            }
        })
        .blank(|_| el().size(30.0, 24.0))
        .button(|s: &App, b| {
            let look = text(if b.forward { "›" } else { "‹" });
            if s.broken == Some(Broken::ButtonsEatEnter) {
                look.on_key(|_: &mut App, ev: &KeyEvent, _: &mut Tx| ev.key == Key::Enter)
            } else {
                look
            }
        })
        .today(|s: &App| s.setup.today.map(date))
        .unavailable(|s: &App, d: Date| {
            (s.setup.unavailable)(
                i32::from(d.year()),
                u32::from(d.month()),
                u32::from(d.day()),
            )
        })
        .on_change(|s: &mut App, _: &Value, _: &mut Tx| {
            if s.broken != Some(Broken::ForgetsChanges) {
                s.changes += 1;
            }
        })
}

fn count(key: &'static str, words: String) -> El {
    el().key(key).role("status").label(words).size(40.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dir = if s.setup.rtl {
        LayoutDirection::RightToLeft
    } else {
        LayoutDirection::LeftToRight
    };
    let parts = calendar().view(s, cx, dir);
    col()
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            if ev.key == Key::Tab {
                return false;
            }
            s.app_keys += 1;
            false
        })
        .child(el().key("before").focusable(true).size(30.0, 24.0))
        .child(
            row()
                .child(parts.previous)
                .child(parts.heading)
                .child(parts.next),
        )
        .child(row().gap(8.0).children(parts.grids))
        .child(el().key("after").focusable(true).size(30.0, 24.0))
        .child(count("changes", s.changes.to_string()))
        .child(count("app-keys", s.app_keys.to_string()))
}

fn run(setup: &Setup, broken: Option<Broken>) -> Runtime<App> {
    let mode = match setup.mode {
        ExpectedCalendarMode::Single { deselectable } => Mode::Single { deselectable },
        ExpectedCalendarMode::Multiple => Mode::Multiple,
        ExpectedCalendarMode::Range {
            min_days,
            max_days,
            allow_unavailable,
        } => Mode::Range(RangeRules {
            min_days,
            max_days,
            allow_unavailable,
        }),
    };
    let dates: Vec<Date> = setup.value.iter().copied().map(date).collect();
    let value = match mode {
        Mode::Single { .. } => Value::Single(dates.first().copied()),
        Mode::Multiple => Value::Multiple(dates),
        Mode::Range(_) => Value::Range(dates.first().zip(dates.last()).map(|(s, e)| (*s, *e))),
    };
    let config = Config {
        mode,
        months: NonZeroU8::new(setup.months).unwrap(),
        page_by: if setup.page_by_page {
            PageBy::Page
        } else {
            PageBy::Month
        },
        week_start: Weekday::from_index(usize::from(setup.week_start)).unwrap(),
        fixed_weeks: setup.fixed_weeks,
        show_outside_days: setup.show_outside_days,
        min: setup.min.map(date),
        max: setup.max.map(date),
    };
    let (y, m) = setup.first_month;
    let mut model = ui_behaviors::Calendar::new(config, value, Month::new(y, m).unwrap()).unwrap();
    model.set_read_only(setup.read_only);
    model.set_disabled(setup.disabled);
    let app = App {
        calendar: CalendarState::new(model),
        setup: setup.clone(),
        broken,
        changes: 0,
        app_keys: 0,
    };
    let width = 260.0 * f32::from(setup.months) + 40.0;
    let mut rt = Runtime::new(app, view, (width, 400.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn pattern(setup: &Setup) -> CalendarPattern {
    CalendarPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        previous_name: "Previous month".into(),
        next_name: "Next month".into(),
        mode: setup.mode,
        months: setup.months,
        page_by_page: setup.page_by_page,
        week_start: setup.week_start,
        fixed_weeks: setup.fixed_weeks,
        show_outside_days: setup.show_outside_days,
        first_month: setup.first_month,
        today: setup.today,
        value: setup.value.clone(),
        min: setup.min,
        max: setup.max,
        unavailable: setup.unavailable,
        rtl: setup.rtl,
        read_only: setup.read_only,
        disabled: setup.disabled,
        day_name: |y, m, d| format!("{y:04}-{m:02}-{d:02}"),
        grid_name: iso_month,
        heading: |(fy, fm), (ly, lm)| {
            if (fy, fm) == (ly, lm) {
                iso_month(fy, fm)
            } else {
                format!("{} to {}", iso_month(fy, fm), iso_month(ly, lm))
            }
        },
        weekday_names: WEEKDAYS.map(str::to_owned),
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
    }
}

fn single() -> Setup {
    Setup {
        mode: ExpectedCalendarMode::Single {
            deselectable: false,
        },
        months: 1,
        page_by_page: false,
        week_start: 1,
        fixed_weeks: false,
        show_outside_days: true,
        first_month: (2026, 10),
        today: Some((2026, 10, 16)),
        value: Vec::new(),
        min: None,
        max: None,
        unavailable: none,
        rtl: false,
        read_only: false,
        disabled: false,
    }
}

fn range(min_days: Option<u32>, max_days: Option<u32>) -> ExpectedCalendarMode {
    ExpectedCalendarMode::Range {
        min_days,
        max_days,
        allow_unavailable: false,
    }
}

fn passes(setup: &Setup, least: usize) {
    let mut rt = run(setup, None);
    match check_pattern(&mut rt, Pattern::Calendar(Box::new(pattern(setup)))) {
        Ok(report) => assert!(report.assertions > least, "{}", report.assertions),
        other => panic!("{other:?}"),
    }
}

fn fails_at(setup: &Setup, broken: Option<Broken>, expected: &CalendarPattern, step: &str) {
    let mut rt = run(setup, broken);
    match check_pattern(&mut rt, Pattern::Calendar(Box::new(expected.clone()))) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("the broken calendar passed: {other:?}"),
    }
}

#[test]
fn one_month_single_from_monday() {
    passes(&single(), 1100);
}

#[test]
fn a_deselectable_date_right_to_left_from_sunday() {
    passes(
        &Setup {
            mode: ExpectedCalendarMode::Single { deselectable: true },
            week_start: 0,
            value: vec![(2026, 10, 20)],
            rtl: true,
            ..single()
        },
        1100,
    );
}

#[test]
fn multiple_dates_in_six_weeks_with_no_outside_days() {
    passes(
        &Setup {
            mode: ExpectedCalendarMode::Multiple,
            value: vec![(2026, 10, 2), (2026, 10, 28)],
            fixed_weeks: true,
            show_outside_days: false,
            ..single()
        },
        1100,
    );
}

#[test]
fn a_range_across_two_months_with_rules_and_unavailable_weekends() {
    passes(
        &Setup {
            mode: range(Some(2), Some(7)),
            months: 2,
            unavailable: weekend,
            value: vec![(2026, 10, 6), (2026, 10, 8)],
            ..single()
        },
        2000,
    );
}

#[test]
fn a_range_turning_by_pages_of_three_months() {
    passes(
        &Setup {
            mode: range(None, None),
            months: 3,
            page_by_page: true,
            ..single()
        },
        2000,
    );
}

#[test]
fn bookings_between_min_and_max_with_unavailable_weekends() {
    passes(
        &Setup {
            min: Some((2026, 10, 5)),
            max: Some((2026, 11, 20)),
            unavailable: weekend,
            months: 2,
            ..single()
        },
        2000,
    );
}

#[test]
fn a_page_of_three_months_at_year_one() {
    passes(
        &Setup {
            mode: range(None, Some(10)),
            months: 3,
            first_month: (1, 1),
            today: None,
            fixed_weeks: true,
            ..single()
        },
        2300,
    );
}

#[test]
fn a_page_of_three_months_at_year_9999_with_a_range_to_the_last_date() {
    passes(
        &Setup {
            mode: range(None, None),
            months: 3,
            first_month: (9999, 10),
            today: Some((9999, 12, 30)),
            week_start: 0,
            ..single()
        },
        3000,
    );
}

#[test]
fn read_only_focuses_and_picks_nothing() {
    passes(
        &Setup {
            read_only: true,
            value: vec![(2026, 10, 12)],
            ..single()
        },
        1100,
    );
}

#[test]
fn disabled_has_no_tab_stop_and_picks_nothing() {
    passes(
        &Setup {
            disabled: true,
            ..single()
        },
        50,
    );
}

#[test]
fn the_checker_fails_a_calendar_unlike_its_fixture() {
    let setup = Setup {
        mode: range(Some(2), Some(7)),
        months: 2,
        unavailable: weekend,
        ..single()
    };
    let expected = pattern(&setup);
    let cases: Vec<(&str, CalendarPattern, &str)> = vec![
        (
            "a week from Sunday",
            CalendarPattern {
                week_start: 0,
                ..expected.clone()
            },
            "start: 2026-10's first row",
        ),
        (
            "one month",
            CalendarPattern {
                months: 1,
                ..expected.clone()
            },
            "start: the grids' names",
        ),
        (
            "single selection",
            CalendarPattern {
                mode: ExpectedCalendarMode::Single {
                    deselectable: false,
                },
                ..expected.clone()
            },
            "start: 2026-10's disabled, read-only and multiselectable states",
        ),
        (
            "a min",
            CalendarPattern {
                min: Some((2026, 10, 9)),
                ..expected.clone()
            },
            "start: 2026-10's weeks",
        ),
        (
            "nothing unavailable",
            CalendarPattern {
                unavailable: none,
                ..expected.clone()
            },
            "start: 2026-10's weeks",
        ),
        (
            "another today",
            CalendarPattern {
                today: Some((2026, 10, 15)),
                ..expected.clone()
            },
            "start: 2026-10's weeks",
        ),
        (
            "no outside days",
            CalendarPattern {
                show_outside_days: false,
                ..expected.clone()
            },
            "start: 2026-10's weeks",
        ),
        (
            "six weeks",
            CalendarPattern {
                fixed_weeks: true,
                ..expected.clone()
            },
            // October's sixth week is next month's, which only the last grid shows, and
            // November 2026 takes six weeks.
            "Shift+PageDown from",
        ),
        (
            "another heading",
            CalendarPattern {
                heading: |(y, m), _| iso_month(y, m),
                ..expected.clone()
            },
            "start: the heading",
        ),
        (
            "right to left",
            CalendarPattern {
                rtl: true,
                ..expected.clone()
            },
            "Right from",
        ),
        (
            "pages of two months",
            CalendarPattern {
                page_by_page: true,
                ..expected.clone()
            },
            // PageDown from October stays on the page, and a year on turns it.
            "Shift+PageDown from",
        ),
        (
            "ranges up to three days",
            CalendarPattern {
                mode: range(Some(2), Some(3)),
                ..expected.clone()
            },
            "Enter starts a range",
        ),
        (
            "read only",
            CalendarPattern {
                read_only: true,
                ..expected.clone()
            },
            "start: 2026-10's disabled, read-only",
        ),
    ];
    for (what, broken, step) in cases {
        let mut rt = run(&setup, None);
        match check_pattern(&mut rt, Pattern::Calendar(Box::new(broken))) {
            Err(PatternError::Assertion { step: at, .. }) => {
                assert!(
                    at.starts_with(step),
                    "{what}: failed at {at:?}, not {step:?}"
                );
            }
            other => panic!("{what}: the calendar passed: {other:?}"),
        }
    }
}

#[test]
fn the_checker_fails_a_kit_that_hides_the_days() {
    let setup = single();
    fails_at(
        &setup,
        Some(Broken::HiddenDays),
        &pattern(&setup),
        "start: 2026-10's weeks",
    );
}

#[test]
fn the_checker_fails_a_kit_that_adds_tab_stops_to_the_days() {
    let setup = single();
    fails_at(
        &setup,
        Some(Broken::FocusableInside),
        &pattern(&setup),
        "start: 2026-10's days hold nothing that takes focus",
    );
}

#[test]
fn the_checker_fails_a_kit_whose_days_hold_a_control_that_takes_focus() {
    let setup = single();
    fails_at(
        &setup,
        Some(Broken::FocusableOffTab),
        &pattern(&setup),
        "start: 2026-10's days hold nothing that takes focus",
    );
}

#[test]
fn the_checker_fails_a_kit_whose_buttons_swallow_enter() {
    let setup = single();
    fails_at(
        &setup,
        Some(Broken::ButtonsEatEnter),
        &pattern(&setup),
        "Enter on Next",
    );
}

#[test]
fn a_one_day_range() {
    passes(
        &Setup {
            mode: range(Some(1), None),
            value: vec![(2026, 10, 16), (2026, 10, 16)],
            ..single()
        },
        1100,
    );
}

#[test]
fn the_checker_fails_an_app_that_misses_changes() {
    let setup = single();
    fails_at(
        &setup,
        Some(Broken::ForgetsChanges),
        &pattern(&setup),
        "Enter picks the focused day: change callbacks",
    );
}

#[test]
fn the_checker_fails_a_deselectable_calendar_it_expects_to_keep_its_date() {
    let setup = Setup {
        mode: ExpectedCalendarMode::Single { deselectable: true },
        ..single()
    };
    let expected = CalendarPattern {
        mode: ExpectedCalendarMode::Single {
            deselectable: false,
        },
        ..pattern(&setup)
    };
    fails_at(&setup, None, &expected, "Space on it again");
}
