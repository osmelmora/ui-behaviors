//! Ported from the test names in vercel-labs/ui's `packages/core/test/calendar.test.ts`, with the
//! rulings of the pickers design review. vercel's tests of the page's language, server markup,
//! canceled focus and anchor changes, Safari's presses, the controlled month, the month and year
//! selects and re-render counts have nothing to port: those features are left out or the
//! adapter's.

use std::num::NonZeroU8;

use ui_behaviors::calendar::{
    Calendar, Config, ConfigError, DayView, Days, Mode, Outcome, PageBy, RangeRules, Refused, Value,
};
use ui_behaviors::date::{self, Date, Matcher, Month, Weekday};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

fn d(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

fn m(year: i32, month: u32) -> Month {
    Month::new(year, month).unwrap()
}

fn months(n: u8) -> NonZeroU8 {
    NonZeroU8::new(n).unwrap()
}

/// vercel's tests run on Sunday weeks with today 2026-10-16.
fn sunday() -> Config {
    Config {
        week_start: Weekday::Sunday,
        ..Config::default()
    }
}

fn single() -> Value {
    Value::Single(None)
}

fn range(rules: RangeRules) -> Config {
    Config {
        mode: Mode::Range(rules),
        ..sunday()
    }
}

fn calendar(config: Config, value: Value, month: Month) -> Calendar {
    Calendar::new(config, value, month).unwrap()
}

fn nothing(_: Date) -> bool {
    false
}

fn today() -> Days<'static> {
    Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &nothing,
    }
}

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    with(key, Mods::NONE)
}

fn with(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

/// A key on the focused day, which must exist.
fn key(c: &mut Calendar, name: KeyName<'_>, days: &Days<'_>) -> Outcome {
    key_with(c, with(name, Mods::NONE), LTR, days)
}

fn key_with(c: &mut Calendar, k: KeyPress<'_>, dir: LayoutDirection, days: &Days<'_>) -> Outcome {
    let on = c.focused().expect("a focused day");
    c.on_key(on, &k, dir, days)
}

fn day(c: &Calendar, date: Date, days: &Days<'_>) -> DayView {
    c.day(date, days)
}

fn shown(c: &Calendar, days: &Days<'_>) -> Vec<Date> {
    c.grids(days)
        .iter()
        .flat_map(|grid| grid.weeks.iter().flatten().flatten())
        .map(|view| view.date)
        .collect()
}

// The calendar model.

#[test]
fn matchers_name_dates_by_data_or_by_function() {
    let list = [
        Matcher::On(d(2026, 10, 24)),
        Matcher::Between(d(2026, 12, 24), d(2026, 12, 26)),
        Matcher::Weekdays([true, false, false, false, false, false, false]),
    ];
    let unavailable = |date: Date| date::matches(&list, date) || date.day() == 13;
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let c = calendar(sunday(), single(), m(2026, 10));
    for (date, expected) in [
        (d(2026, 10, 24), true),
        (d(2026, 12, 25), true),
        (d(2026, 10, 18), true),
        (d(2026, 11, 13), true),
        (d(2026, 10, 16), false),
    ] {
        assert_eq!(day(&c, date, &days).unavailable, expected, "{date}");
    }
}

#[test]
fn keys_move_by_day_week_month_and_year_and_stop_at_min_and_max() {
    let days = Days::NONE;
    let mut c = calendar(sunday(), single(), m(2026, 10));
    let from = |c: &mut Calendar, at: Date, k: KeyPress<'_>, dir| {
        c.on_key(at, &k, dir, &days).focus.unwrap_or(at)
    };
    assert_eq!(
        from(&mut c, d(2026, 10, 31), press(KeyName::Right), LTR),
        d(2026, 11, 1)
    );
    assert_eq!(
        from(&mut c, d(2026, 10, 31), press(KeyName::Left), RTL),
        d(2026, 11, 1)
    );
    assert_eq!(
        from(&mut c, d(2026, 10, 1), press(KeyName::Up), LTR),
        d(2026, 9, 24)
    );
    assert_eq!(
        from(&mut c, d(2026, 10, 16), press(KeyName::Home), LTR),
        d(2026, 10, 11)
    );
    assert_eq!(
        from(&mut c, d(2026, 1, 31), press(KeyName::PageDown), LTR),
        d(2026, 2, 28)
    );
    assert_eq!(
        from(&mut c, d(2028, 2, 29), with(KeyName::PageUp, SHIFT), LTR),
        d(2027, 2, 28)
    );
    let mut monday = calendar(Config::default(), single(), m(2026, 10));
    assert_eq!(
        from(&mut monday, d(2026, 10, 16), press(KeyName::End), LTR),
        d(2026, 10, 18)
    );
    let mut bounded = calendar(
        Config {
            max: Some(d(2026, 10, 30)),
            ..sunday()
        },
        single(),
        m(2026, 10),
    );
    assert_eq!(
        from(&mut bounded, d(2026, 10, 28), press(KeyName::Down), LTR),
        d(2026, 10, 30)
    );
    let out = c.on_key(d(2026, 10, 28), &press(KeyName::Text("a")), LTR, &days);
    assert_eq!(out, Outcome::default(), "a key the grid doesn't use");
}

#[test]
fn a_key_with_alt_the_primary_or_the_secondary_modifier_passes_on() {
    let days = Days::NONE;
    let mut c = calendar(sunday(), single(), m(2026, 10));
    for mods in [
        Mods {
            alt: true,
            ..Mods::NONE
        },
        Mods {
            primary: true,
            ..Mods::NONE
        },
        Mods {
            secondary: true,
            ..Mods::NONE
        },
    ] {
        for name in [KeyName::Right, KeyName::PageDown, KeyName::Enter] {
            let out = c.on_key(d(2026, 10, 16), &with(name, mods), LTR, &days);
            assert!(!out.handled, "{name:?} with {mods:?}");
        }
    }
    let shift_right = c.on_key(d(2026, 10, 16), &with(KeyName::Right, SHIFT), LTR, &days);
    assert_eq!(shift_right.focus, Some(d(2026, 10, 17)));
}

#[test]
fn the_months_turn_only_as_far_as_a_date_needs() {
    let turned = |count: u8, page_by: PageBy, to: Date| {
        let config = Config {
            months: months(count),
            page_by,
            ..sunday()
        };
        let mut c = calendar(config, single(), m(2026, 10));
        let _ = c.reveal(to);
        c.month()
    };
    assert_eq!(turned(1, PageBy::Month, d(2026, 11, 1)), m(2026, 11));
    assert_eq!(turned(2, PageBy::Month, d(2026, 11, 1)), m(2026, 10));
    assert_eq!(turned(2, PageBy::Month, d(2026, 12, 1)), m(2026, 11));
    assert_eq!(turned(2, PageBy::Page, d(2026, 12, 1)), m(2026, 12));
    assert_eq!(turned(2, PageBy::Page, d(2026, 9, 30)), m(2026, 8));
}

#[test]
fn a_range_starts_ends_on_either_side_of_its_start_and_keeps_its_start_through_an_end_the_rules_refuse()
 {
    let unavailable = |date: Date| date == d(2026, 10, 20);
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let rules = RangeRules {
        min_days: Some(2),
        ..RangeRules::default()
    };
    let start = |rules| {
        let mut c = calendar(range(rules), Value::Range(None), m(2026, 10));
        let _ = c.press(d(2026, 10, 16), &days);
        assert_eq!(c.anchor(), Some(d(2026, 10, 16)));
        assert_eq!(c.value(), &Value::Range(None));
        c
    };
    let mut c = start(rules);
    let _ = c.press(d(2026, 10, 18), &days);
    assert_eq!(
        (c.anchor(), c.value()),
        (
            None,
            &Value::Range(Some((d(2026, 10, 16), d(2026, 10, 18))))
        )
    );
    let mut c = start(rules);
    let _ = c.press(d(2026, 10, 14), &days);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 14), d(2026, 10, 16))))
    );
    for refused in [d(2026, 10, 16), d(2026, 10, 22)] {
        let mut c = start(rules);
        let out = c.press(refused, &days);
        assert!(!out.picked && out.value.is_none(), "{refused}");
        assert_eq!(c.anchor(), Some(d(2026, 10, 16)), "{refused}");
    }
    let mut c = start(RangeRules {
        allow_unavailable: true,
        ..rules
    });
    let _ = c.press(d(2026, 10, 22), &days);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 16), d(2026, 10, 22))))
    );
}

#[test]
fn outside_days_show_only_at_the_outer_edges_of_the_months_shown() {
    let config = Config {
        months: months(3),
        ..sunday()
    };
    let c = calendar(config, single(), m(2026, 9));
    let grids = c.grids(&Days::NONE);
    let september = &grids[0].weeks;
    let leading = september[0][..2]
        .iter()
        .map(|v| v.map(|v| (v.date, v.outside)));
    assert!(leading.eq([Some((d(2026, 8, 30), true)), Some((d(2026, 8, 31), true))]));
    let hidden = &september.last().unwrap()[4..];
    assert!(
        hidden.iter().all(Option::is_none),
        "September hides October's days"
    );
    let october = &grids[1].weeks;
    assert!(
        october[0][..4].iter().all(Option::is_none),
        "October hides September's days"
    );
    assert_eq!(october[0][4].map(|v| v.date), Some(d(2026, 10, 1)));
    let trailing = grids[2].weeks.last().unwrap().iter().flatten();
    assert_eq!(trailing.filter(|v| v.outside).count(), 5, "December 1 to 5");
    let hidden = Config {
        show_outside_days: false,
        ..sunday()
    };
    let c = calendar(hidden, single(), m(2026, 10));
    let shown = shown(&c, &Days::NONE);
    assert!(shown.iter().all(|date| date.of_month() == m(2026, 10)));
    assert_eq!(shown.len(), 31);
}

// The calendar.

#[test]
fn renders_a_month_with_its_weekdays_and_weeks() {
    let c = calendar(sunday(), single(), m(2026, 10));
    let grids = c.grids(&today());
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0].month, m(2026, 10));
    assert_eq!(grids[0].weekdays[0], Weekday::Sunday);
    assert_eq!(grids[0].weekdays[6], Weekday::Saturday);
    assert_eq!(grids[0].weeks.len(), 5);
    let view = day(&c, d(2026, 10, 16), &today());
    assert!(view.today && view.focusable && !view.outside);
    let outside = day(&c, d(2026, 9, 27), &today());
    assert!(outside.outside && !outside.focusable && !outside.tab_stop);
    let fixed = Config {
        fixed_weeks: true,
        ..sunday()
    };
    assert_eq!(
        calendar(fixed, single(), m(2026, 10)).grids(&today())[0]
            .weeks
            .len(),
        6
    );
}

#[test]
fn the_first_weekday_is_the_apps_and_monday_by_default() {
    assert_eq!(Config::default().week_start, Weekday::Monday);
    let c = calendar(Config::default(), single(), m(2026, 10));
    let grid = &c.grids(&Days::NONE)[0];
    assert_eq!(grid.weekdays[0], Weekday::Monday);
    assert_eq!(grid.weeks[0][0].map(|v| v.date), Some(d(2026, 9, 28)));
}

#[test]
fn the_tab_stop_starts_on_the_selection_else_today_else_the_first_date_that_can_be_picked() {
    let c = calendar(sunday(), Value::Single(Some(d(2026, 10, 20))), m(2026, 10));
    assert_eq!(c.tab_stop(&today()), Some(d(2026, 10, 20)));
    let c = calendar(sunday(), single(), m(2026, 10));
    assert_eq!(c.tab_stop(&today()), Some(d(2026, 10, 16)));
    let bounded = Config {
        min: Some(d(2026, 11, 3)),
        ..sunday()
    };
    let c = calendar(bounded, single(), m(2026, 11));
    assert_eq!(c.tab_stop(&today()), Some(d(2026, 11, 3)));
    let unavailable = |date: Date| date < d(2026, 11, 7);
    let days = Days {
        today: Some(d(2026, 11, 2)),
        unavailable: &unavailable,
    };
    assert_eq!(c.tab_stop(&days), Some(d(2026, 11, 7)));
    let mut c = calendar(sunday(), single(), m(2026, 10));
    c.focus_landed(d(2026, 10, 3));
    assert_eq!(
        c.tab_stop(&today()),
        Some(d(2026, 10, 3)),
        "the day focused last"
    );
    c.reset_focus();
    assert_eq!(c.focused(), None);
    assert_eq!(
        c.tab_stop(&today()),
        Some(d(2026, 10, 16)),
        "today, once focus is forgotten"
    );
}

#[test]
fn every_day_unavailable_still_leaves_the_first_focusable_day_a_tab_stop() {
    let everything = |_: Date| true;
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &everything,
    };
    let c = calendar(sunday(), single(), m(2026, 10));
    assert_eq!(c.tab_stop(&days), Some(d(2026, 10, 1)));
    let bounded = Config {
        min: Some(d(2026, 10, 12)),
        ..sunday()
    };
    let c = calendar(bounded, single(), m(2026, 10));
    assert_eq!(c.tab_stop(&days), Some(d(2026, 10, 12)));
    let last = calendar(sunday(), single(), m(9999, 12));
    assert_eq!(
        last.tab_stop(&days),
        Some(d(9999, 12, 1)),
        "the scan stops at Date::MAX"
    );
    let past = Config {
        max: Some(d(2026, 9, 30)),
        ..sunday()
    };
    let c = calendar(past, single(), m(2026, 10));
    assert_eq!(c.tab_stop(&days), None, "no visible day takes focus");
}

#[test]
fn arrow_keys_move_by_day_and_week_into_the_next_month() {
    let days = today();
    let mut c = calendar(sunday(), Value::Single(Some(d(2026, 10, 30))), m(2026, 10));
    c.focus_landed(d(2026, 10, 30));
    assert_eq!(
        key(&mut c, KeyName::Right, &days).focus,
        Some(d(2026, 10, 31))
    );
    let out = key(&mut c, KeyName::Right, &days);
    assert_eq!(
        (out.focus, out.month),
        (Some(d(2026, 11, 1)), Some(m(2026, 11)))
    );
    assert_eq!(c.tab_stop(&days), Some(d(2026, 11, 1)));
    let out = key(&mut c, KeyName::Up, &days);
    assert_eq!(
        (out.focus, out.month),
        (Some(d(2026, 10, 25)), Some(m(2026, 10)))
    );
}

#[test]
fn page_up_and_down_turn_months_with_shift_years_and_home_and_end_go_to_the_weeks_ends() {
    let days = today();
    let mut c = calendar(sunday(), Value::Single(Some(d(2026, 10, 16))), m(2026, 10));
    c.focus_landed(d(2026, 10, 16));
    let out = key(&mut c, KeyName::PageDown, &days);
    assert_eq!((out.focus, c.month()), (Some(d(2026, 11, 16)), m(2026, 11)));
    let out = key_with(&mut c, with(KeyName::PageDown, SHIFT), LTR, &days);
    assert_eq!((out.focus, c.month()), (Some(d(2027, 11, 16)), m(2027, 11)));
    assert_eq!(
        key(&mut c, KeyName::Home, &days).focus,
        Some(d(2027, 11, 14))
    );
    assert_eq!(
        key(&mut c, KeyName::End, &days).focus,
        Some(d(2027, 11, 20))
    );
}

#[test]
fn left_and_right_swap_right_to_left() {
    let days = today();
    let mut c = calendar(sunday(), single(), m(2026, 10));
    c.focus_landed(d(2026, 10, 16));
    let out = key_with(&mut c, press(KeyName::Left), RTL, &days);
    assert_eq!(out.focus, Some(d(2026, 10, 17)));
}

#[test]
fn keys_stop_at_min_and_max_and_so_do_previous_and_next() {
    let days = today();
    let config = Config {
        min: Some(d(2026, 10, 10)),
        max: Some(d(2026, 10, 20)),
        ..sunday()
    };
    let mut c = calendar(config, Value::Single(Some(d(2026, 10, 10))), m(2026, 10));
    c.focus_landed(d(2026, 10, 10));
    let out = key(&mut c, KeyName::Left, &days);
    assert!(out.handled);
    assert_eq!((out.focus, c.focused()), (None, Some(d(2026, 10, 10))));
    assert_eq!(
        key(&mut c, KeyName::PageDown, &days).focus,
        Some(d(2026, 10, 20))
    );
    assert!(!c.can_step(false) && !c.can_step(true));
    assert_eq!(c.step(true), Outcome::default());
    let past = day(&c, d(2026, 10, 21), &days);
    assert!(past.disabled && past.out_of_bounds && !past.focusable);
}

#[test]
fn previous_and_next_turn_the_month_and_keep_the_tab_stop_in_the_grid() {
    let days = today();
    let mut c = calendar(sunday(), single(), m(2026, 10));
    let out = c.step(true);
    assert_eq!(out.month, Some(m(2026, 11)));
    assert_eq!(c.tab_stop(&days), Some(d(2026, 11, 1)));
    let _ = c.step(false);
    assert_eq!(c.tab_stop(&days), Some(d(2026, 10, 16)));
}

#[test]
fn a_press_or_enter_selects_one_date() {
    let days = today();
    let mut c = calendar(sunday(), single(), m(2026, 10));
    let out = c.press(d(2026, 10, 20), &days);
    assert_eq!(out.value, Some(Value::Single(Some(d(2026, 10, 20)))));
    assert!(out.picked && out.handled);
    assert_eq!(out.focus, Some(d(2026, 10, 20)));
    assert!(day(&c, d(2026, 10, 20), &days).selected);
    let _ = key(&mut c, KeyName::Right, &days);
    let out = key(&mut c, KeyName::Enter, &days);
    assert_eq!(c.value(), &Value::Single(Some(d(2026, 10, 21))));
    assert!(out.picked);
    let again = key(&mut c, KeyName::Space, &days);
    assert!(
        again.picked && again.value.is_none(),
        "picking the selected date picks it again"
    );
}

#[test]
fn multiple_mode_toggles_dates_and_keeps_them_sorted() {
    let days = today();
    let config = Config {
        mode: Mode::Multiple,
        ..sunday()
    };
    let mut c = calendar(config, Value::Multiple(Vec::new()), m(2026, 10));
    let _ = c.press(d(2026, 10, 20), &days);
    let out = c.press(d(2026, 10, 2), &days);
    assert!(!out.picked);
    assert_eq!(
        c.value(),
        &Value::Multiple(vec![d(2026, 10, 2), d(2026, 10, 20)])
    );
    let _ = c.press(d(2026, 10, 20), &days);
    assert_eq!(c.value(), &Value::Multiple(vec![d(2026, 10, 2)]));
}

#[test]
fn a_range_previews_as_the_end_moves_changes_once_both_ends_are_picked_and_escape_drops_its_start()
{
    let days = today();
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(2026, 10),
    );
    let out = c.press(d(2026, 10, 16), &days);
    assert!(out.value.is_none() && out.anchor_changed);
    assert!(c.hover(Some(d(2026, 10, 19))));
    let middle = day(&c, d(2026, 10, 17), &days);
    assert!(middle.in_range && middle.preview && middle.selected);
    assert!(day(&c, d(2026, 10, 19), &days).range_end);
    let out = c.press(d(2026, 10, 19), &days);
    assert_eq!(
        out.value,
        Some(Value::Range(Some((d(2026, 10, 16), d(2026, 10, 19)))))
    );
    assert!(out.picked);
    let middle = day(&c, d(2026, 10, 17), &days);
    assert!(middle.selected && !middle.preview);
    let _ = key(&mut c, KeyName::Enter, &days);
    assert_eq!(c.anchor(), Some(d(2026, 10, 19)));
    let _ = key(&mut c, KeyName::Right, &days);
    assert_eq!(c.hover_date(), Some(d(2026, 10, 20)));
    let out = key(&mut c, KeyName::Escape, &days);
    assert!(out.handled && out.anchor_changed);
    assert_eq!(c.anchor(), None);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 16), d(2026, 10, 19))))
    );
    assert!(
        !key(&mut c, KeyName::Escape, &days).handled,
        "with no start, Escape passes on"
    );
}

#[test]
fn a_range_keeps_to_min_days_max_days_and_unavailable_dates_keeping_its_start_through_an_end_they_refuse()
 {
    let unavailable = |date: Date| date == d(2026, 10, 21);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let rules = RangeRules {
        min_days: Some(3),
        max_days: Some(5),
        allow_unavailable: false,
    };
    let mut c = calendar(range(rules), Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 16), &days);
    let _ = c.press(d(2026, 10, 17), &days);
    assert_eq!(
        (c.anchor(), c.value()),
        (Some(d(2026, 10, 16)), &Value::Range(None))
    );
    let _ = c.press(d(2026, 10, 23), &days);
    assert_eq!(
        (c.anchor(), c.value()),
        (Some(d(2026, 10, 16)), &Value::Range(None))
    );
    let _ = c.press(d(2026, 10, 18), &days);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 16), d(2026, 10, 18))))
    );
    let _ = c.press(d(2026, 10, 19), &days);
    let _ = c.press(d(2026, 10, 23), &days);
    assert_eq!(c.anchor(), Some(d(2026, 10, 19)));
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 16), d(2026, 10, 18))))
    );
}

#[test]
fn while_a_range_is_picked_the_days_that_cant_end_it_read_as_disabled() {
    let unavailable = |date: Date| date == d(2026, 10, 21);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let rules = RangeRules {
        min_days: Some(3),
        max_days: Some(5),
        allow_unavailable: false,
    };
    let mut c = calendar(range(rules), Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 16), &days);
    let disabled = |c: &Calendar, date| day(c, date, &days).disabled;
    for date in [
        d(2026, 10, 12),
        d(2026, 10, 14),
        d(2026, 10, 16),
        d(2026, 10, 20),
    ] {
        assert!(!disabled(&c, date), "{date}");
    }
    for date in [
        d(2026, 10, 11),
        d(2026, 10, 15),
        d(2026, 10, 17),
        d(2026, 10, 22),
    ] {
        assert!(disabled(&c, date), "{date}");
    }
    let grid_disabled: Vec<Date> = c
        .grids(&days)
        .iter()
        .flat_map(|g| g.weeks.iter().flatten().flatten())
        .filter(|v| v.disabled && !v.outside)
        .map(|v| v.date)
        .collect();
    let expected: Vec<Date> = (1..=31)
        .map(|n| d(2026, 10, n))
        .filter(|&date| ![12, 13, 14, 16, 18, 19, 20].contains(&date.day()))
        .collect();
    assert_eq!(grid_disabled, expected, "the grid reads them as `day` does");
    let _ = c.press(d(2026, 10, 18), &days);
    assert!(!disabled(&c, d(2026, 10, 17)));
}

#[test]
fn while_a_range_is_picked_an_outside_day_reads_as_its_press_would_end_it() {
    let unavailable = |date: Date| date == d(2026, 10, 3);
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let fixed = Config {
        fixed_weeks: true,
        ..range(RangeRules::default())
    };
    let mut c = calendar(fixed, Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 20), &days);
    let trailing = c.grids(&days)[0].weeks[5][6].unwrap();
    assert_eq!((trailing.date, trailing.outside), (d(2026, 11, 7), true));
    assert!(
        !trailing.disabled,
        "past the visible months, within the days drawn"
    );
    assert!(
        day(&c, d(2026, 9, 30), &days).disabled,
        "past the unavailable 2026-10-03"
    );
    let mut c = calendar(fixed, Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 5), &days);
    let leading = c.grids(&days)[0].weeks[0][0].unwrap();
    assert!(
        leading.disabled,
        "2026-09-27, before the unavailable 2026-10-03"
    );
    assert!(c.press(d(2026, 11, 7), &days).picked);
}

#[test]
fn a_range_ends_before_its_start_which_then_becomes_its_end_and_previews_that_way() {
    let days = today();
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(2026, 10),
    );
    let _ = c.press(d(2026, 10, 20), &days);
    let _ = c.hover(Some(d(2026, 10, 17)));
    assert!(day(&c, d(2026, 10, 17), &days).range_start);
    assert!(day(&c, d(2026, 10, 18), &days).in_range);
    assert!(day(&c, d(2026, 10, 20), &days).range_end);
    let _ = c.press(d(2026, 10, 17), &days);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 17), d(2026, 10, 20))))
    );
}

#[test]
fn the_state_follows_the_tab_stop_and_a_ranges_start() {
    let days = today();
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(2026, 10),
    );
    let _ = c.set_month(m(2026, 12));
    let _ = c.set_month(m(2026, 10));
    assert_eq!(c.focused(), None);
    c.focus_landed(d(2026, 10, 15));
    let _ = key(&mut c, KeyName::Right, &days);
    assert_eq!(c.focused(), Some(d(2026, 10, 16)));
    let out = c.focus(d(2026, 10, 20));
    assert_eq!(out.focus, Some(d(2026, 10, 20)));
    let _ = key(&mut c, KeyName::Enter, &days);
    assert_eq!(
        (c.focused(), c.anchor()),
        (Some(d(2026, 10, 20)), Some(d(2026, 10, 20)))
    );
    let _ = key(&mut c, KeyName::Escape, &days);
    assert_eq!(c.anchor(), None);
}

#[test]
fn pressing_another_months_day_before_min_keeps_the_month_and_focus_where_they_were() {
    let days = today();
    let config = Config {
        min: Some(d(2026, 10, 1)),
        ..sunday()
    };
    let mut c = calendar(config, single(), m(2026, 10));
    c.focus_landed(d(2026, 10, 16));
    let out = c.press(d(2026, 9, 28), &days);
    assert_eq!((out.focus, out.month, out.value), (None, None, None));
    assert_eq!(
        (c.month(), c.focused()),
        (m(2026, 10), Some(d(2026, 10, 16)))
    );
}

#[test]
fn pressing_another_months_day_after_max_keeps_the_month() {
    let config = Config {
        max: Some(d(2026, 11, 30)),
        ..sunday()
    };
    let mut c = calendar(config, single(), m(2026, 11));
    let _ = c.press(d(2026, 12, 2), &today());
    assert_eq!(c.month(), m(2026, 11));
}

#[test]
fn pressing_another_months_day_before_a_min_in_the_middle_of_that_month_keeps_the_month() {
    let config = Config {
        min: Some(d(2026, 9, 29)),
        ..sunday()
    };
    let mut c = calendar(config, single(), m(2026, 10));
    let _ = c.press(d(2026, 9, 28), &today());
    assert_eq!(c.month(), m(2026, 10));
}

#[test]
fn pressing_another_months_unavailable_day_within_min_and_max_still_shows_its_month_picking_nothing()
 {
    let unavailable = |date: Date| date == d(2026, 9, 28);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let mut c = calendar(sunday(), single(), m(2026, 10));
    let out = c.press(d(2026, 9, 28), &days);
    assert_eq!(c.month(), m(2026, 9));
    assert_eq!((out.value, out.focus), (None, Some(d(2026, 9, 28))));
}

#[test]
fn an_unavailable_day_still_takes_focus_from_a_press() {
    let unavailable = |date: Date| date == d(2026, 10, 5);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let mut c = calendar(sunday(), single(), m(2026, 10));
    assert!(day(&c, d(2026, 10, 5), &days).focusable);
    let out = c.press(d(2026, 10, 5), &days);
    assert_eq!((out.focus, out.value), (Some(d(2026, 10, 5)), None));
}

#[test]
fn deselectable_clears_the_selected_date_when_its_pressed_again() {
    let config = Config {
        mode: Mode::Single { deselectable: true },
        ..sunday()
    };
    let mut c = calendar(config, Value::Single(Some(d(2026, 10, 16))), m(2026, 10));
    let out = c.press(d(2026, 10, 16), &today());
    assert_eq!(out.value, Some(Value::Single(None)));
    assert!(!out.picked);
    let _ = c.press(d(2026, 10, 16), &today());
    assert_eq!(c.value(), &Value::Single(Some(d(2026, 10, 16))));
}

#[test]
fn unavailable_dates_are_focusable_but_cant_be_picked() {
    let weekends = [Matcher::Weekdays([
        true, false, false, false, false, false, true,
    ])];
    let unavailable = |date: Date| date::matches(&weekends, date);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let mut c = calendar(sunday(), Value::Single(Some(d(2026, 10, 16))), m(2026, 10));
    let saturday = day(&c, d(2026, 10, 17), &days);
    assert!(saturday.disabled && saturday.unavailable && saturday.focusable);
    c.focus_landed(d(2026, 10, 16));
    assert_eq!(
        key(&mut c, KeyName::Right, &days).focus,
        Some(d(2026, 10, 17))
    );
    let out = key(&mut c, KeyName::Enter, &days);
    assert!(out.handled && out.value.is_none() && !out.picked);
    assert!(c.press(d(2026, 10, 17), &days).value.is_none());
    assert_eq!(c.value(), &Value::Single(Some(d(2026, 10, 16))));
}

#[test]
fn two_months_show_side_by_side_with_outside_days_only_at_the_edges() {
    let days = today();
    let config = Config {
        months: months(2),
        ..sunday()
    };
    let mut c = calendar(config, single(), m(2026, 10));
    let all = shown(&c, &days);
    for date in [d(2026, 10, 31), d(2026, 11, 1)] {
        assert_eq!(all.iter().filter(|&&x| x == date).count(), 1, "{date}");
    }
    c.focus_landed(d(2026, 10, 31));
    let out = key(&mut c, KeyName::Right, &days);
    assert_eq!((out.focus, out.month), (Some(d(2026, 11, 1)), None));
    let out = key(&mut c, KeyName::PageDown, &days);
    assert_eq!(
        (out.focus, out.month),
        (Some(d(2026, 12, 1)), Some(m(2026, 11)))
    );
}

#[test]
fn pressing_a_day_of_the_next_month_selects_it_and_turns_to_it() {
    let mut c = calendar(sunday(), single(), m(2026, 9));
    let out = c.press(d(2026, 10, 1), &today());
    assert_eq!(c.value(), &Value::Single(Some(d(2026, 10, 1))));
    assert_eq!(
        (out.month, out.focus),
        (Some(m(2026, 10)), Some(d(2026, 10, 1)))
    );
    assert_eq!(c.focused(), Some(d(2026, 10, 1)));
}

#[test]
fn a_controller_selects_turns_months_and_focuses_dates() {
    let days = today();
    let mut c = calendar(sunday(), single(), m(2026, 10));
    assert_eq!(c.step(true).month, Some(m(2026, 11)));
    let out = c.focus(d(2027, 1, 5));
    assert_eq!(
        (out.month, out.focus),
        (Some(m(2027, 1)), Some(d(2027, 1, 5)))
    );
    let out = c
        .set_value(Value::Single(Some(d(2027, 1, 7))), &days)
        .unwrap();
    assert_eq!(out.value, Some(Value::Single(Some(d(2027, 1, 7)))));
    assert!(!out.picked, "the app's change completes no pick");
}

#[test]
fn a_controller_cant_select_a_date_people_cant_pick() {
    let unavailable = |date: Date| date == d(2026, 10, 24);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let config = Config {
        min: Some(d(2026, 10, 5)),
        ..sunday()
    };
    let mut c = calendar(config, single(), m(2026, 10));
    for date in [d(2026, 10, 1), d(2026, 10, 24)] {
        assert_eq!(
            c.set_value(Value::Single(Some(date)), &days),
            Err(Refused::Blocked(date))
        );
    }
    assert_eq!(c.value(), &Value::Single(None));
    assert!(
        c.set_value(Value::Single(Some(d(2026, 10, 23))), &days)
            .is_ok()
    );
    assert_eq!(
        c.set_value(Value::Multiple(vec![d(2026, 10, 23)]), &days),
        Err(Refused::ValueForAnotherMode)
    );
}

#[test]
fn a_controller_cant_select_a_range_the_rules_refuse_and_orders_one_they_allow() {
    let rules = RangeRules {
        max_days: Some(3),
        ..RangeRules::default()
    };
    let mut c = calendar(range(rules), Value::Range(None), m(2026, 10));
    let long = Value::Range(Some((d(2026, 10, 10), d(2026, 10, 20))));
    assert_eq!(c.set_value(long, &today()), Err(Refused::RangeRules));
    let backward = Value::Range(Some((d(2026, 10, 12), d(2026, 10, 10))));
    let out = c.set_value(backward, &today()).unwrap();
    assert_eq!(
        out.value,
        Some(Value::Range(Some((d(2026, 10, 10), d(2026, 10, 12)))))
    );
}

#[test]
fn a_controller_cant_select_on_a_disabled_or_read_only_calendar() {
    let pick = Value::Single(Some(d(2026, 10, 20)));
    let mut c = calendar(sunday(), single(), m(2026, 10));
    c.set_disabled(true);
    assert_eq!(c.set_value(pick.clone(), &today()), Err(Refused::Disabled));
    c.set_disabled(false);
    c.set_read_only(true);
    assert_eq!(c.set_value(pick, &today()), Err(Refused::ReadOnly));
    assert_eq!(c.value(), &Value::Single(None));
}

#[test]
fn disabled_leaves_no_tab_stop_and_picks_nothing_read_only_focuses_but_picks_nothing() {
    let days = today();
    let mut c = calendar(sunday(), single(), m(2026, 10));
    c.set_disabled(true);
    assert_eq!(c.tab_stop(&days), None);
    assert_eq!(c.press(d(2026, 10, 20), &days), Outcome::default());
    assert!(!c.can_step(true) && !c.can_step(false));
    let view = day(&c, d(2026, 10, 20), &days);
    assert!(view.disabled && !view.focusable);
    let mut c = calendar(sunday(), single(), m(2026, 10));
    c.set_read_only(true);
    let out = c.press(d(2026, 10, 20), &days);
    assert_eq!((out.value, out.focus), (None, Some(d(2026, 10, 20))));
    assert_eq!(c.tab_stop(&days), Some(d(2026, 10, 20)));
    assert_eq!(
        key(&mut c, KeyName::Right, &days).focus,
        Some(d(2026, 10, 21))
    );
    assert!(key(&mut c, KeyName::Enter, &days).value.is_none());
}

#[test]
fn a_value_of_the_wrong_shape_for_its_mode_is_refused() {
    let range_config = range(RangeRules::default());
    assert_eq!(
        Calendar::new(
            range_config,
            Value::Single(Some(d(2026, 10, 16))),
            m(2026, 10)
        ),
        Err(ConfigError::ValueForAnotherMode)
    );
    let multiple = Config {
        mode: Mode::Multiple,
        ..sunday()
    };
    let c = calendar(
        multiple,
        Value::Multiple(vec![d(2026, 10, 20), d(2026, 10, 2), d(2026, 10, 20)]),
        m(2026, 10),
    );
    assert_eq!(
        c.value(),
        &Value::Multiple(vec![d(2026, 10, 2), d(2026, 10, 20)])
    );
    let reversed = Config {
        min: Some(d(2026, 10, 20)),
        max: Some(d(2026, 10, 2)),
        ..sunday()
    };
    assert_eq!(
        Calendar::new(reversed, single(), m(2026, 10)),
        Err(ConfigError::ReversedBounds)
    );
    let rules = range(RangeRules {
        min_days: Some(5),
        max_days: Some(2),
        allow_unavailable: false,
    });
    assert_eq!(
        Calendar::new(rules, Value::Range(None), m(2026, 10)),
        Err(ConfigError::ReversedRangeRules)
    );
}

#[test]
fn the_month_opens_on_the_selection_else_today_within_min_and_max() {
    let today = d(2026, 10, 16);
    let value = Value::Range(Some((d(2027, 3, 2), d(2027, 3, 9))));
    assert_eq!(
        Calendar::initial_month(&value, today, None, None),
        m(2027, 3)
    );
    assert_eq!(
        Calendar::initial_month(&Value::Single(None), today, None, None),
        m(2026, 10)
    );
    assert_eq!(
        Calendar::initial_month(&Value::Single(None), today, Some(d(2027, 1, 4)), None),
        m(2027, 1)
    );
}

// The range transition a date picker's typed range drives.

#[test]
fn a_typed_start_then_a_press_ends_the_range() {
    let days = today();
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(Some((d(2026, 10, 1), d(2026, 10, 3)))),
        m(2026, 10),
    );
    let out = c.set_range(Some(d(2026, 10, 16)), None, &days).unwrap();
    assert_eq!(out.value, Some(Value::Range(None)));
    assert!(out.anchor_changed);
    assert_eq!(
        (c.anchor(), c.hover_date()),
        (Some(d(2026, 10, 16)), Some(d(2026, 10, 16)))
    );
    let preview = day(&c, d(2026, 10, 16), &days);
    assert!(preview.preview && preview.range_start && preview.range_end);
    let out = c.press(d(2026, 10, 12), &days);
    assert!(out.picked);
    assert_eq!(
        c.value(),
        &Value::Range(Some((d(2026, 10, 12), d(2026, 10, 16))))
    );
    assert_eq!(c.anchor(), None);
}

#[test]
fn the_end_typed_first_waits_and_both_ends_set_the_range() {
    let days = today();
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(2026, 10),
    );
    let _ = c.press(d(2026, 10, 2), &days);
    let out = c.set_range(None, Some(d(2026, 10, 19)), &days).unwrap();
    assert!(out.anchor_changed, "a lone end drops a start still waiting");
    assert_eq!((c.anchor(), c.value()), (None, &Value::Range(None)));
    assert_eq!(
        c.set_range(Some(d(2026, 10, 20)), Some(d(2026, 10, 19)), &days),
        Err(Refused::Reversed),
        "an end before its start"
    );
    let out = c
        .set_range(Some(d(2026, 10, 16)), Some(d(2026, 10, 19)), &days)
        .unwrap();
    assert_eq!(
        out.value,
        Some(Value::Range(Some((d(2026, 10, 16), d(2026, 10, 19)))))
    );
    assert!(!out.picked);
    let out = c.set_range(None, None, &days).unwrap();
    assert_eq!(out.value, Some(Value::Range(None)));
}

#[test]
fn the_range_transition_checks_both_ends_by_the_inclusive_range_rules() {
    let unavailable = |date: Date| date == d(2026, 10, 21);
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let rules = RangeRules {
        min_days: Some(3),
        max_days: Some(5),
        allow_unavailable: false,
    };
    let config = Config {
        min: Some(d(2026, 10, 5)),
        max: Some(d(2026, 10, 28)),
        ..range(rules)
    };
    let mut c = calendar(config, Value::Range(None), m(2026, 10));
    let refused = [
        (
            (d(2026, 10, 4), d(2026, 10, 6)),
            Refused::Blocked(d(2026, 10, 4)),
        ),
        (
            (d(2026, 10, 27), d(2026, 10, 29)),
            Refused::Blocked(d(2026, 10, 29)),
        ),
        (
            (d(2026, 10, 19), d(2026, 10, 21)),
            Refused::Blocked(d(2026, 10, 21)),
        ),
        ((d(2026, 10, 10), d(2026, 10, 11)), Refused::RangeRules),
        ((d(2026, 10, 10), d(2026, 10, 15)), Refused::RangeRules),
        ((d(2026, 10, 19), d(2026, 10, 22)), Refused::RangeRules),
    ];
    for ((start, end), why) in refused {
        assert_eq!(
            c.set_range(Some(start), Some(end), &days),
            Err(why),
            "{start}..{end}"
        );
    }
    assert_eq!(
        c.set_range(Some(d(2026, 10, 21)), None, &days),
        Err(Refused::Blocked(d(2026, 10, 21)))
    );
    for (start, end) in [
        (d(2026, 10, 10), d(2026, 10, 12)),
        (d(2026, 10, 10), d(2026, 10, 14)),
    ] {
        assert!(
            c.set_range(Some(start), Some(end), &days).is_ok(),
            "{start}..{end}"
        );
    }
    let lenient = Config {
        mode: Mode::Range(RangeRules {
            allow_unavailable: true,
            ..rules
        }),
        ..config
    };
    let mut c = calendar(lenient, Value::Range(None), m(2026, 10));
    assert!(
        c.set_range(Some(d(2026, 10, 19)), Some(d(2026, 10, 22)), &days)
            .is_ok()
    );
    let mut single = calendar(sunday(), single(), m(2026, 10));
    assert_eq!(
        single.set_range(Some(d(2026, 10, 1)), None, &days),
        Err(Refused::ValueForAnotherMode)
    );
}

// The window and the scans stay within 0001-01-01 and 9999-12-31.

#[test]
fn the_visible_months_fit_before_10000_with_no_month_twice() {
    for count in 1..=3u8 {
        let config = Config {
            months: months(count),
            ..Config::default()
        };
        let mut c = calendar(config, single(), m(9999, 12));
        let shown: Vec<Month> = c.months().collect();
        let expected: Vec<Month> = (0..count)
            .map(|i| m(9999, 13 - u32::from(count) + u32::from(i)))
            .collect();
        assert_eq!(shown, expected, "{count} months");
        assert_eq!(
            c.visible().1,
            Date::MAX,
            "the last visible day is the last month's last"
        );
        assert!(!c.can_step(true));
        assert_eq!(c.set_month(m(9999, 12)).month, None);
        let _ = c.set_month(m(2026, 1));
        let _ = c.reveal(Date::MAX);
        assert_eq!(c.months().last(), Some(m(9999, 12)));
        let paged = Config {
            months: months(count),
            page_by: PageBy::Page,
            ..Config::default()
        };
        let mut c = calendar(paged, single(), m(9990, 1));
        let _ = c.reveal(Date::MAX);
        assert_eq!(
            c.months().last(),
            Some(m(9999, 12)),
            "paged, {count} months"
        );
        let mut first = calendar(config, single(), m(1, 3));
        let _ = first.reveal(Date::MIN);
        assert_eq!(first.month(), m(1, 1));
        assert!(!first.can_step(false));
    }
}

#[test]
fn every_page_at_either_end_of_the_dates_shows_each_day_once() {
    for start in 0..7 {
        let week_start = Weekday::from_index(start).unwrap();
        for count in 1..=3u8 {
            for fixed_weeks in [false, true] {
                for first in [m(1, 1), m(9999, 12)] {
                    let config = Config {
                        months: months(count),
                        week_start,
                        fixed_weeks,
                        ..Config::default()
                    };
                    let c = calendar(config, single(), first);
                    let mut all = shown(&c, &Days::NONE);
                    let total = all.len();
                    all.sort();
                    all.dedup();
                    let what = format!("{week_start:?}, {count} months, {first:?}");
                    assert_eq!(all.len(), total, "{what}: a day shows twice");
                    let (start, end) = c.visible();
                    let inside: Vec<Date> = all
                        .iter()
                        .copied()
                        .filter(|&x| start <= x && x <= end)
                        .collect();
                    assert_eq!(inside.first(), Some(&start), "{what}");
                    assert_eq!(inside.last(), Some(&end), "{what}");
                    assert_eq!(
                        inside.len() as i64,
                        start.days_until(end) + 1,
                        "{what}: every visible day shows"
                    );
                }
            }
        }
    }
}

#[test]
fn keys_and_presses_at_the_last_date_stay_on_it() {
    let days = Days::NONE;
    let mut c = calendar(Config::default(), single(), m(9999, 12));
    c.focus_landed(Date::MAX);
    for name in [
        KeyName::Right,
        KeyName::Down,
        KeyName::End,
        KeyName::PageDown,
    ] {
        let out = key(&mut c, name, &days);
        assert!(out.handled, "{name:?}");
        assert_eq!(
            (out.focus, out.month, c.focused()),
            (None, None, Some(Date::MAX)),
            "{name:?}"
        );
    }
    let mut c = calendar(Config::default(), single(), m(1, 1));
    c.focus_landed(Date::MIN);
    for name in [KeyName::Left, KeyName::Up, KeyName::Home, KeyName::PageUp] {
        let out = key(&mut c, name, &days);
        assert_eq!(
            (out.focus, c.focused()),
            (None, Some(Date::MIN)),
            "{name:?}"
        );
    }
}

#[test]
fn a_range_ending_on_the_last_date_scans_no_further() {
    let weekend = |date: Date| date == d(9999, 12, 25);
    let days = Days {
        today: None,
        unavailable: &weekend,
    };
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(9999, 12),
    );
    let _ = c.press(d(9999, 12, 26), &days);
    let _ = c.hover(Some(Date::MAX));
    let grids = c.grids(&days);
    let last = grids[0].weeks.iter().flatten().flatten().last().unwrap();
    assert_eq!(
        (last.date, last.range_end, last.preview),
        (Date::MAX, true, true)
    );
    assert!(
        day(&c, d(9999, 12, 24), &days).disabled,
        "past the unavailable day before it"
    );
    let out = c.press(Date::MAX, &days);
    assert!(out.picked);
    assert_eq!(c.value(), &Value::Range(Some((d(9999, 12, 26), Date::MAX))));
    let mut lenient = calendar(
        range(RangeRules {
            allow_unavailable: true,
            ..RangeRules::default()
        }),
        Value::Range(None),
        m(9999, 12),
    );
    assert!(
        lenient
            .set_value(Value::Range(Some((d(9999, 12, 20), Date::MAX))), &days)
            .is_ok()
    );
    assert!(
        c.set_range(Some(d(9999, 12, 1)), Some(Date::MAX), &days)
            .is_err()
    );
    assert!(
        c.set_range(Some(d(9999, 12, 26)), Some(Date::MAX), &days)
            .is_ok()
    );
}

#[test]
fn a_range_start_far_from_the_page_reads_the_days_between_them() {
    let unavailable = |date: Date| date == d(2026, 12, 25);
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let mut c = calendar(
        range(RangeRules::default()),
        Value::Range(None),
        m(2026, 10),
    );
    let _ = c.press(d(2026, 10, 16), &days);
    let _ = c.set_month(m(2027, 1));
    let january = shown(&c, &days)
        .into_iter()
        .filter(|date| date.of_month() == m(2027, 1))
        .map(|date| day(&c, date, &days).disabled)
        .collect::<Vec<_>>();
    assert!(january.iter().all(|&disabled| disabled), "past 2026-12-25");
    let _ = c.set_month(m(2026, 11));
    assert!(!day(&c, d(2026, 11, 30), &days).disabled);
    assert!(
        c.grids(&days)[0]
            .weeks
            .iter()
            .flatten()
            .flatten()
            .filter(|v| !v.outside)
            .all(|v| !v.disabled)
    );
}

#[test]
fn a_range_never_ends_on_a_day_that_cant_be_picked_even_when_unavailable_days_are_allowed() {
    let rules = RangeRules {
        allow_unavailable: true,
        ..RangeRules::default()
    };
    let config = Config {
        min: Some(d(2026, 10, 9)),
        ..range(rules)
    };
    let mut c = calendar(config, Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 10), &today());
    // The start turns unavailable while it waits: no end can make a range with it.
    let start_gone = |date: Date| date == d(2026, 10, 10);
    let days = Days {
        today: None,
        unavailable: &start_gone,
    };
    let out = c.press(d(2026, 10, 12), &days);
    assert_eq!((out.value, out.picked), (None, false));
    assert_eq!(c.anchor(), Some(d(2026, 10, 10)));
    assert!(day(&c, d(2026, 10, 12), &days).disabled);
    assert_eq!(
        c.set_range(Some(d(2026, 10, 10)), Some(d(2026, 10, 12)), &days),
        Err(Refused::Blocked(d(2026, 10, 10)))
    );

    // An unavailable end and an end before min preview nothing and end nothing; an unavailable
    // day inside the range is allowed.
    let twelfth = |date: Date| date == d(2026, 10, 12);
    let days = Days {
        today: None,
        unavailable: &twelfth,
    };
    let mut c = calendar(config, Value::Range(None), m(2026, 10));
    let _ = c.press(d(2026, 10, 11), &days);
    for end in [d(2026, 10, 12), d(2026, 10, 8)] {
        c.hover(Some(end));
        let view = day(&c, end, &days);
        assert!(!view.selected && !view.preview, "{end}");
        assert_eq!(c.press(end, &days).value, None, "{end}");
        assert_eq!(c.anchor(), Some(d(2026, 10, 11)), "{end}");
    }
    c.hover(Some(d(2026, 10, 13)));
    assert!(day(&c, d(2026, 10, 12), &days).selected);
    let out = c.press(d(2026, 10, 13), &days);
    assert_eq!(
        out.value,
        Some(Value::Range(Some((d(2026, 10, 11), d(2026, 10, 13)))))
    );
}

#[test]
fn the_first_month_is_the_earliest_selected_dates_however_the_app_orders_them() {
    let value = Value::Multiple(vec![d(2026, 11, 12), d(2026, 10, 10), d(2026, 10, 10)]);
    assert_eq!(
        Calendar::initial_month(&value, d(2026, 12, 1), None, None),
        m(2026, 10)
    );
}
