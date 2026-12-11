use std::fmt::Write;

use ui_behaviors::date::{
    self, Date, FieldOrder, Matcher, Month, Weekday, days_in_month, format_numeric, is_leap_year,
    parse_numeric,
};

fn date(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

fn month(year: i32, month: u32) -> Month {
    Month::new(year, month).unwrap()
}

const WEEK: [Weekday; 7] = [
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
];

/// The walk's own calendar, which shares no code with `ui_behaviors::date`.
fn naive_month_length(year: i32, month: u32) -> u32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][month as usize - 1]
}

#[test]
fn every_day_from_min_to_max_round_trips_against_a_naive_walk() {
    let (mut year, mut month, mut day) = (1, 1, 1);
    // 0001-01-01 is a Monday in the proleptic Gregorian calendar.
    let mut weekday = 1;
    let mut previous: Option<Date> = None;
    let mut text = String::new();
    let mut count: i64 = 0;
    loop {
        let date = Date::new(year, month, day).expect("a real date");
        assert_eq!(
            (
                i32::from(date.year()),
                u32::from(date.month()),
                u32::from(date.day())
            ),
            (year, month, day)
        );
        assert_eq!(date.weekday().index(), weekday, "{date}");
        assert_eq!(Date::MIN.days_until(date), count, "{date}");
        assert_eq!(date.of_month(), Month::new(year, month).unwrap());
        text.clear();
        write!(text, "{date}").unwrap();
        assert_eq!(Date::parse_iso(&text), Some(date), "{text}");
        if let Some(previous) = previous {
            assert!(previous < date, "{previous} < {date}");
            assert_eq!(previous.add_days(1), date);
            assert_eq!(date.add_days(-1), previous);
        }
        if day == 1 {
            assert_eq!(Date::new(year, month, 0), None);
            let length = naive_month_length(year, month);
            assert_eq!(Date::new(year, month, length + 1), None, "{year}-{month}");
            assert_eq!(u32::from(date.of_month().len()), length, "{year}-{month}");
        }

        previous = Some(date);
        count += 1;
        weekday = (weekday + 1) % 7;
        day += 1;
        if day > naive_month_length(year, month) {
            day = 1;
            month += 1;
            if month > 12 {
                month = 1;
                year += 1;
                if year > 9999 {
                    break;
                }
            }
        }
    }
    let last = previous.unwrap();
    assert_eq!(last, Date::MAX);
    assert_eq!(count, 3_652_059);
    assert_eq!(Date::MAX.add_days(1), Date::MAX);
    assert_eq!(Date::MIN.add_days(-1), Date::MIN);
}

#[test]
fn day_numbers_count_from_1970_with_both_ends_pinned() {
    let epoch = date(1970, 1, 1);
    assert_eq!(epoch.days_until(Date::MIN), -719_162);
    assert_eq!(epoch.days_until(Date::MAX), 2_932_896);
    assert_eq!(Date::MIN.days_until(Date::MAX), 3_652_058);
    assert_eq!(date(2026, 1, 1).days_until(date(2026, 12, 31)), 364);
    assert_eq!(date(2026, 12, 31).days_until(date(2026, 1, 1)), -364);
    assert_eq!(date(2024, 2, 28).days_until(date(2024, 3, 1)), 2);
}

#[test]
fn known_dates_fall_on_their_weekdays() {
    for (date, weekday) in [
        (Date::MIN, Weekday::Monday),
        (Date::MAX, Weekday::Friday),
        (date(1582, 10, 15), Weekday::Friday),
        (date(1970, 1, 1), Weekday::Thursday),
        (date(2000, 1, 1), Weekday::Saturday),
        (date(2024, 2, 29), Weekday::Thursday),
        (date(2026, 12, 10), Weekday::Thursday),
    ] {
        assert_eq!(date.weekday(), weekday, "{date}");
    }
}

#[test]
fn weekdays_count_from_sunday() {
    for (index, weekday) in WEEK.into_iter().enumerate() {
        assert_eq!(weekday.index(), index);
        assert_eq!(Weekday::from_index(index), Some(weekday));
    }
    assert_eq!(Weekday::from_index(7), None);
    assert_eq!(Weekday::from_index(usize::MAX), None);
}

#[test]
fn new_refuses_dates_that_do_not_exist() {
    for (year, month, day) in [
        (0, 1, 1),
        (-1, 1, 1),
        (10_000, 1, 1),
        (i32::MIN, 1, 1),
        (i32::MAX, 12, 31),
        (2026, 0, 1),
        (2026, 13, 1),
        (2026, u32::MAX, 1),
        (2026, 1, 0),
        (2026, 1, 32),
        (2026, 1, u32::MAX),
        (2026, 2, 29),
        (1900, 2, 29),
        (2100, 2, 29),
        (2026, 4, 31),
    ] {
        assert_eq!(Date::new(year, month, day), None, "{year}-{month}-{day}");
    }
    for (year, month, day) in [(2000, 2, 29), (2024, 2, 29), (1, 1, 1), (9999, 12, 31)] {
        assert!(
            Date::new(year, month, day).is_some(),
            "{year}-{month}-{day}"
        );
    }
    for (year, month) in [(0, 1), (10_000, 1), (2026, 0), (2026, 13)] {
        assert_eq!(Month::new(year, month), None, "{year}-{month}");
    }
}

#[test]
fn leap_years_follow_the_gregorian_rule() {
    for (year, leap) in [
        (2024, true),
        (2026, false),
        (1900, false),
        (2000, true),
        (2100, false),
        (1600, true),
        (4, true),
        (1, false),
        (0, true),
        (-4, true),
        (-100, false),
        (i32::MIN, true),
        (i32::MAX, false),
    ] {
        assert_eq!(is_leap_year(year), leap, "{year}");
    }
}

#[test]
fn days_in_month_is_zero_for_a_month_that_does_not_exist() {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for (month, length) in (1..=12).zip(lengths) {
        assert_eq!(days_in_month(2026, month), length, "{month}");
    }
    assert_eq!(days_in_month(2024, 2), 29);
    for month in [0, 13, u32::MAX] {
        assert_eq!(days_in_month(2026, month), 0, "{month}");
    }
}

#[test]
fn parse_iso_reads_exactly_yyyy_mm_dd() {
    for (text, expected) in [
        ("2026-10-16", date(2026, 10, 16)),
        ("0001-01-01", Date::MIN),
        ("9999-12-31", Date::MAX),
        ("2024-02-29", date(2024, 2, 29)),
        ("0026-03-05", date(26, 3, 5)),
    ] {
        assert_eq!(Date::parse_iso(text), Some(expected), "{text}");
    }
    for text in [
        "2026-02-30",
        "+2026-01-01",
        "26-1-1",
        "-2026-01-01",
        "0000-01-01",
        "10000-01-01",
        "1900-02-29",
        "2026-13-01",
        "2026-00-10",
        "2026-01-00",
        "2026-01-32",
        "2026-1-01",
        "2026-01-1",
        " 2026-01-01",
        "2026-01-01 ",
        "2026/01/01",
        "2026\u{2013}01\u{2013}01",
        "2026-01-01T00:00",
        "20260101",
        "\u{FF12}\u{FF10}\u{FF12}\u{FF16}-01-01",
        "\u{662}\u{660}\u{662}\u{666}-01-01",
        "",
    ] {
        assert_eq!(Date::parse_iso(text), None, "{text:?}");
    }
}

#[test]
fn display_writes_iso_with_zero_padding() {
    for (date, text) in [
        (Date::MIN, "0001-01-01"),
        (Date::MAX, "9999-12-31"),
        (date(26, 3, 5), "0026-03-05"),
        (date(2026, 10, 16), "2026-10-16"),
    ] {
        assert_eq!(date.to_string(), text);
        assert_eq!(Date::parse_iso(text), Some(date));
    }
}

#[test]
fn add_months_keeps_the_day_or_takes_the_months_last() {
    for (from, months, to) in [
        (date(2026, 1, 31), 1, date(2026, 2, 28)),
        (date(2024, 1, 31), 1, date(2024, 2, 29)),
        (date(2026, 3, 31), -1, date(2026, 2, 28)),
        (date(2026, 8, 31), 1, date(2026, 9, 30)),
        (date(2026, 10, 31), 1, date(2026, 11, 30)),
        (date(2026, 12, 31), 2, date(2027, 2, 28)),
        (date(2026, 1, 31), -2, date(2025, 11, 30)),
        (date(2026, 1, 31), 12, date(2027, 1, 31)),
        (date(2026, 1, 31), 0, date(2026, 1, 31)),
        (date(2024, 2, 29), 12, date(2025, 2, 28)),
        (date(2024, 2, 29), 48, date(2028, 2, 29)),
        (date(2024, 2, 29), 1, date(2024, 3, 29)),
    ] {
        assert_eq!(from.add_months(months), to, "{from} + {months} months");
    }
}

#[test]
fn add_years_turns_february_29_into_february_28_in_a_common_year() {
    for (from, years, to) in [
        (date(2024, 2, 29), 1, date(2025, 2, 28)),
        (date(2024, 2, 29), 4, date(2028, 2, 29)),
        (date(2024, 2, 29), -4, date(2020, 2, 29)),
        (date(2024, 2, 29), 100, date(2124, 2, 29)),
        (date(2000, 2, 29), 100, date(2100, 2, 28)),
        (date(2026, 10, 16), -2025, date(1, 10, 16)),
    ] {
        assert_eq!(from.add_years(years), to, "{from} + {years} years");
    }
}

#[test]
fn arithmetic_saturates_at_both_ends_for_any_count() {
    let starts = [
        Date::MIN,
        date(1, 2, 15),
        date(2026, 10, 16),
        date(9999, 11, 15),
        Date::MAX,
    ];
    for start in starts {
        for n in [i64::MAX, i64::MAX - 1, 1 << 40, 3_652_059] {
            assert_eq!(start.add_days(n), Date::MAX, "{start} + {n} days");
        }
        for n in [i64::MIN, i64::MIN + 1, -(1 << 40), -3_652_059] {
            assert_eq!(start.add_days(n), Date::MIN, "{start} + {n} days");
        }
        for n in [i64::MAX, i64::MAX / 12 + 1, 120_000] {
            assert_eq!(start.add_months(n), Date::MAX, "{start} + {n} months");
            assert_eq!(start.add_years(n), Date::MAX, "{start} + {n} years");
        }
        for n in [i64::MIN, i64::MIN / 12 - 1, -120_000] {
            assert_eq!(start.add_months(n), Date::MIN, "{start} + {n} months");
            assert_eq!(start.add_years(n), Date::MIN, "{start} + {n} years");
        }
        assert_eq!(start.of_month().add_months(i64::MAX), month(9999, 12));
        assert_eq!(start.of_month().add_months(i64::MIN), month(1, 1));
    }
    // A month past an end gives the end date itself, not that month on the same day.
    assert_eq!(date(1, 2, 15).add_months(-2), Date::MIN);
    assert_eq!(date(1, 2, 15).add_months(-1), date(1, 1, 15));
    assert_eq!(date(9999, 11, 15).add_months(2), Date::MAX);
    assert_eq!(date(9999, 11, 15).add_months(1), date(9999, 12, 15));
    assert_eq!(date(1, 6, 15).add_years(-1), Date::MIN);
    assert_eq!(date(9999, 3, 15).add_years(1), Date::MAX);
    assert_eq!(Date::MAX.add_days(-1), date(9999, 12, 30));
    assert_eq!(Date::MIN.add_days(1), date(1, 1, 2));
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn within(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() % (high - low + 1) as u64) as i64
    }

    fn date(&mut self) -> Date {
        Date::MIN.add_days(self.within(0, 3_652_058))
    }
}

#[test]
fn month_arithmetic_matches_a_naive_count_of_months() {
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    for _ in 0..100_000 {
        let from = random.date();
        let months = random.within(-130_000, 130_000);
        let index = i64::from(from.year()) * 12 + i64::from(from.month()) - 1 + months;
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
        let expected = if year < 1 {
            Date::MIN
        } else if year > 9999 {
            Date::MAX
        } else {
            let length = naive_month_length(year as i32, month);
            date(year as i32, month, u32::from(from.day()).min(length))
        };
        assert_eq!(from.add_months(months), expected, "{from} + {months}");
        if months % 12 == 0 {
            assert_eq!(from.add_years(months / 12), expected, "{from} + {months}");
        }
        let target = from.of_month().add_months(months);
        assert_eq!(target, expected.of_month(), "{from} + {months}");
        if (1..=9999).contains(&year) {
            assert_eq!(from.of_month().months_until(target), months);
        }
    }
}

#[test]
fn whole_day_arithmetic_is_consistent_with_days_until() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..100_000 {
        let (a, b) = (random.date(), random.date());
        let days = a.days_until(b);
        assert_eq!(a.add_days(days), b, "{a} + {days}");
        assert_eq!(b.days_until(a), -days);
        assert_eq!(a.cmp(&b), days.cmp(&0).reverse(), "{a} vs {b}");
    }
}

#[test]
fn week_bounds_at_both_ends_for_every_start() {
    // 0001-01-01 is a Monday, so its week ends six days after the start.
    for (first, end) in [
        (Weekday::Sunday, date(1, 1, 6)),
        (Weekday::Monday, date(1, 1, 7)),
        (Weekday::Tuesday, date(1, 1, 1)),
        (Weekday::Wednesday, date(1, 1, 2)),
        (Weekday::Thursday, date(1, 1, 3)),
        (Weekday::Friday, date(1, 1, 4)),
        (Weekday::Saturday, date(1, 1, 5)),
    ] {
        assert_eq!(Date::MIN.start_of_week(first), Date::MIN, "{first:?}");
        assert_eq!(Date::MIN.end_of_week(first), end, "{first:?}");
    }
    // 9999-12-31 is a Friday.
    for (first, start) in [
        (Weekday::Sunday, date(9999, 12, 26)),
        (Weekday::Monday, date(9999, 12, 27)),
        (Weekday::Tuesday, date(9999, 12, 28)),
        (Weekday::Wednesday, date(9999, 12, 29)),
        (Weekday::Thursday, date(9999, 12, 30)),
        (Weekday::Friday, date(9999, 12, 31)),
        (Weekday::Saturday, date(9999, 12, 25)),
    ] {
        assert_eq!(Date::MAX.start_of_week(first), start, "{first:?}");
        assert_eq!(Date::MAX.end_of_week(first), Date::MAX, "{first:?}");
    }
}

#[test]
fn a_week_holds_its_date_and_runs_seven_days_from_its_start() {
    let mut random = Xorshift(0xd1b5_4a32_d192_ed03);
    let mut dates: Vec<Date> = (0..365).map(|n| date(2026, 1, 1).add_days(n)).collect();
    dates.extend((0..20_000).map(|_| random.date()));
    dates.extend((0..14).map(|n| Date::MIN.add_days(n)));
    dates.extend((0..14).map(|n| Date::MAX.add_days(-n)));
    for d in dates {
        for first in WEEK {
            let (start, end) = (d.start_of_week(first), d.end_of_week(first));
            assert!(start <= d && d <= end, "{d} from {first:?}");
            let offset = (d.weekday().index() + 7 - first.index()) as i64 % 7;
            if start != Date::MIN || d.days_until(Date::MIN) == -offset {
                assert_eq!(start.days_until(d), offset, "{d} from {first:?}");
                assert_eq!(start.weekday(), first, "{d} from {first:?}");
            }
            if end != Date::MAX || d.days_until(Date::MAX) == 6 - offset {
                assert_eq!(d.days_until(end), 6 - offset, "{d} from {first:?}");
                assert_eq!(
                    end.weekday().index(),
                    (first.index() + 6) % 7,
                    "{d} from {first:?}"
                );
            }
        }
    }
}

#[test]
fn clamp_to_moves_a_date_onto_its_bounds() {
    let (low, high) = (date(2026, 10, 10), date(2026, 10, 20));
    for (d, min, max, clamped) in [
        (date(2026, 10, 15), None, None, date(2026, 10, 15)),
        (date(2026, 10, 1), Some(low), Some(high), low),
        (date(2026, 10, 25), Some(low), Some(high), high),
        (
            date(2026, 10, 15),
            Some(low),
            Some(high),
            date(2026, 10, 15),
        ),
        (low, Some(low), Some(high), low),
        (high, Some(low), Some(high), high),
        (date(2026, 10, 1), Some(low), None, low),
        (date(2026, 10, 25), None, Some(high), high),
        (date(2026, 10, 25), Some(low), None, date(2026, 10, 25)),
        (date(2026, 10, 1), None, Some(high), date(2026, 10, 1)),
    ] {
        assert_eq!(d.clamp_to(min, max), clamped, "{d} in {min:?}..={max:?}");
    }
}

#[test]
fn clamp_to_with_reversed_bounds_gives_min_before_min_and_max_from_there() {
    let (min, max) = (Some(date(2026, 10, 20)), Some(date(2026, 10, 10)));
    for (d, clamped) in [
        (date(2026, 10, 1), date(2026, 10, 20)),
        (date(2026, 10, 10), date(2026, 10, 20)),
        (date(2026, 10, 15), date(2026, 10, 20)),
        (date(2026, 10, 20), date(2026, 10, 10)),
        (date(2026, 10, 25), date(2026, 10, 10)),
    ] {
        assert_eq!(d.clamp_to(min, max), clamped, "{d}");
    }
}

#[test]
fn months_know_their_days_and_order() {
    for (m, first, last, length) in [
        (month(2026, 2), date(2026, 2, 1), date(2026, 2, 28), 28),
        (month(2024, 2), date(2024, 2, 1), date(2024, 2, 29), 29),
        (month(2026, 4), date(2026, 4, 1), date(2026, 4, 30), 30),
        (month(9999, 12), date(9999, 12, 1), Date::MAX, 31),
        (month(1, 1), Date::MIN, date(1, 1, 31), 31),
    ] {
        assert_eq!(
            (m.first(), m.last(), m.len()),
            (first, last, length),
            "{m:?}"
        );
        assert_eq!(first.of_month(), m);
        assert_eq!(last.of_month(), m);
        assert_eq!((m.year(), m.month()), (first.year(), first.month()));
    }
    assert!(month(2026, 1) < month(2026, 2));
    assert!(month(2026, 12) < month(2027, 1));
    assert_eq!(month(2026, 10).add_months(3), month(2027, 1));
    assert_eq!(month(2026, 1).add_months(-1), month(2025, 12));
    assert_eq!(month(2026, 10).months_until(month(2025, 10)), -12);
    assert_eq!(month(1, 1).months_until(month(9999, 12)), 119_987);
    assert_eq!(month(1, 1).add_months(-1), month(1, 1));
    assert_eq!(month(9999, 12).add_months(1), month(9999, 12));
}

/// Where each of the month's days sits in its grid, as (week, column).
fn positions(weeks: &[[Option<Date>; 7]], m: Month) -> Vec<(usize, usize)> {
    (1..=m.len())
        .map(|day| {
            let d = date(m.year().into(), m.month().into(), day.into());
            let at = weeks.iter().flatten().position(|&cell| cell == Some(d));
            let at = at.unwrap_or_else(|| panic!("{d} is in its month's grid"));
            (at / 7, at % 7)
        })
        .collect()
}

#[test]
fn grids_at_the_ends_put_every_day_in_its_own_column_for_every_start() {
    // 0001-01-01 is a Monday and 9999-12-01 a Wednesday.
    for (m, weekday_of_first) in [(month(1, 1), 1), (month(9999, 12), 3)] {
        for first in WEEK {
            let offset = (weekday_of_first + 7 - first.index()) % 7;
            for fixed in [true, false] {
                let weeks = date::month_weeks(m, first, fixed);
                for (day, at) in positions(&weeks, m).into_iter().enumerate() {
                    let cell = offset + day;
                    assert_eq!(at, (cell / 7, cell % 7), "{m:?} day {} {first:?}", day + 1);
                }
                let cells: Vec<Option<Date>> = weeks.iter().flatten().copied().collect();
                let days: Vec<Date> = cells.iter().flatten().copied().collect();
                if m == month(1, 1) {
                    assert!(cells[..offset].iter().all(Option::is_none), "{first:?}");
                    assert!(cells[offset..].iter().all(Option::is_some), "{first:?}");
                    assert_eq!(days[0], Date::MIN);
                } else {
                    let end = offset + 31;
                    assert!(cells[..end].iter().all(Option::is_some), "{first:?}");
                    assert!(cells[end..].iter().all(Option::is_none), "{first:?}");
                    assert_eq!(days[days.len() - 1], Date::MAX);
                }
            }
        }
    }
    let mut first_week = [None; 7];
    for (column, cell) in first_week.iter_mut().enumerate().skip(1) {
        *cell = Some(date(1, 1, column as u32));
    }
    assert_eq!(
        date::month_weeks(month(1, 1), Weekday::Sunday, true)[0],
        first_week
    );
    let december = date::month_weeks(month(9999, 12), Weekday::Sunday, false);
    assert_eq!(december.len(), 5);
    assert_eq!(december[4][5], Some(Date::MAX));
    assert_eq!(december[4][6], None);
    let december = date::month_weeks(month(9999, 12), Weekday::Sunday, true);
    assert_eq!(december[5], [None; 7]);
}

#[test]
fn grid_shapes_for_every_week_start_in_2026_and_in_years_1_and_9999() {
    let months = (1..=12).flat_map(|m| [month(1, m), month(2026, m), month(9999, m)]);
    for m in months {
        for first in WEEK {
            let offset = (m.first().weekday().index() + 7 - first.index()) % 7;
            for fixed in [true, false] {
                let weeks = date::month_weeks(m, first, fixed);
                let needed = (offset + usize::from(m.len())).div_ceil(7);
                assert_eq!(
                    weeks.len(),
                    if fixed { 6 } else { needed },
                    "{m:?} {first:?}"
                );
                let mut previous: Option<Date> = None;
                for (w, week) in weeks.iter().enumerate() {
                    for (column, cell) in week.iter().enumerate() {
                        let Some(d) = *cell else {
                            let at_an_end = (m == month(1, 1) && previous.is_none())
                                || (m == month(9999, 12) && previous == Some(Date::MAX));
                            assert!(at_an_end, "{m:?} {first:?} week {w} column {column}");
                            continue;
                        };
                        let weekday = (first.index() + column) % 7;
                        assert_eq!(d.weekday().index(), weekday, "{d} in {m:?} from {first:?}");
                        if let Some(previous) = previous {
                            assert_eq!(previous.add_days(1), d, "{m:?} {first:?}");
                        }
                        previous = Some(d);
                    }
                }
                let at = positions(&weeks, m);
                assert_eq!(at[0], (0, offset), "{m:?} {first:?}");
                if !fixed {
                    assert_eq!(at[at.len() - 1].0, weeks.len() - 1, "{m:?} {first:?}");
                }
            }
        }
    }
    // February 2026 starts on a Sunday and fills four weeks exactly.
    assert_eq!(
        date::month_weeks(month(2026, 2), Weekday::Sunday, false).len(),
        4
    );
    // February 2024 starts on a Thursday. With weeks from Thursday, its leap day needs a fifth week.
    let leap_february = date::month_weeks(month(2024, 2), Weekday::Thursday, false);
    assert_eq!(leap_february.len(), 5);
    assert_eq!(leap_february[4][0], Some(date(2024, 2, 29)));
}

#[test]
fn matchers_name_dates_as_vercels_do() {
    let d = date(2026, 10, 16);
    let weekends = [true, false, false, false, false, false, true];
    for (matcher, named) in [
        (Matcher::On(d), true),
        (Matcher::On(date(2026, 10, 17)), false),
        (
            Matcher::Between(date(2026, 10, 1), date(2026, 10, 31)),
            true,
        ),
        (Matcher::Between(d, d), true),
        (Matcher::Between(d, date(2026, 10, 31)), true),
        (Matcher::Between(date(2026, 10, 1), d), true),
        (
            Matcher::Between(date(2026, 10, 17), date(2026, 10, 31)),
            false,
        ),
        (
            Matcher::Between(date(2026, 10, 31), date(2026, 10, 1)),
            false,
        ),
        (Matcher::Weekdays(weekends), false),
        (
            Matcher::Weekdays([false, false, false, false, false, true, false]),
            true,
        ),
        (Matcher::Before(d), false),
        (Matcher::Before(date(2026, 10, 17)), true),
        (Matcher::After(d), false),
        (Matcher::After(date(2026, 10, 15)), true),
    ] {
        assert_eq!(date::matches(&[matcher], d), named, "{matcher:?}");
    }
    assert!(date::matches(
        &[Matcher::Weekdays(weekends)],
        date(2026, 10, 17)
    ));
    assert!(!date::matches(&[], d));
    let list = [
        Matcher::Before(Date::MIN),
        Matcher::On(date(2026, 1, 1)),
        Matcher::On(d),
    ];
    assert!(date::matches(&list, d));
    assert!(!date::matches(&list[..2], d));
}

fn read(text: &str, order: FieldOrder, reference: Date) -> Option<String> {
    parse_numeric(text, order, reference).map(|d| d.to_string())
}

const IN_2026: (i32, u32, u32) = (2026, 1, 1);

fn ref_date((y, m, d): (i32, u32, u32)) -> Date {
    date(y, m, d)
}

#[test]
fn numeric_dates_read_each_order_with_any_separator() {
    let today = ref_date(IN_2026);
    for (text, order) in [
        ("16.10.2026", FieldOrder::Dmy),
        ("16/10/2026", FieldOrder::Dmy),
        ("16 10 2026", FieldOrder::Dmy),
        ("16-10-2026", FieldOrder::Dmy),
        ("16 - 10 / 2026", FieldOrder::Dmy),
        (" 16.10.2026. ", FieldOrder::Dmy),
        ("(16)·10·2026", FieldOrder::Dmy),
        ("10/16/2026", FieldOrder::Mdy),
        ("10.16.2026", FieldOrder::Mdy),
        ("2026/10/16", FieldOrder::Ymd),
        ("2026.10.16", FieldOrder::Ymd),
        ("016.010.02026", FieldOrder::Dmy),
    ] {
        assert_eq!(
            read(text, order, today).as_deref(),
            Some("2026-10-16"),
            "{text:?} {order:?}"
        );
    }
}

#[test]
fn numeric_dates_read_iso_in_every_order_first() {
    let today = ref_date(IN_2026);
    for order in [FieldOrder::Dmy, FieldOrder::Mdy, FieldOrder::Ymd] {
        assert_eq!(
            read("2026-05-01", order, today).as_deref(),
            Some("2026-05-01"),
            "{order:?}"
        );
        assert_eq!(
            read(" 2026-05-01 ", order, today).as_deref(),
            Some("2026-05-01"),
            "{order:?}"
        );
    }
    // ISO-shaped text that isn't a real date reads in the order like any other numbers.
    assert_eq!(read("2026-02-30", FieldOrder::Ymd, today), None);
    assert_eq!(read("2026-02-30", FieldOrder::Dmy, today), None);
}

#[test]
fn numeric_dates_read_digits_alone_as_a_number_pad_types_them() {
    let today = ref_date(IN_2026);
    assert_eq!(
        read("16102026", FieldOrder::Dmy, today).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("10162026", FieldOrder::Mdy, today).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("20261016", FieldOrder::Ymd, today).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("161026", FieldOrder::Dmy, today).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("261016", FieldOrder::Ymd, today).as_deref(),
        Some("2026-10-16")
    );
    for text in ["1", "16102", "1610202", "161020261", "1610202612"] {
        assert_eq!(read(text, FieldOrder::Dmy, today), None, "{text:?}");
    }
    assert_eq!(
        read("2026", FieldOrder::Ymd, today),
        None,
        "four digits are no date"
    );
}

#[test]
fn numeric_dates_without_a_year_take_the_reference_year() {
    assert_eq!(
        read("10/16", FieldOrder::Mdy, ref_date(IN_2026)).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("16.10.", FieldOrder::Dmy, ref_date((2027, 5, 1))).as_deref(),
        Some("2027-10-16")
    );
    assert_eq!(
        read("10/16", FieldOrder::Ymd, ref_date(IN_2026)).as_deref(),
        Some("2026-10-16"),
        "year first means month then day without it"
    );
    assert_eq!(
        read("29.02", FieldOrder::Dmy, ref_date(IN_2026)),
        None,
        "2026 has no February 29"
    );
    assert_eq!(
        read("29.02", FieldOrder::Dmy, ref_date((2028, 6, 1))).as_deref(),
        Some("2028-02-29")
    );
}

#[test]
fn two_digit_years_land_in_the_hundred_years_ending_twenty_after_the_reference() {
    let in_2026 = ref_date(IN_2026);
    for (text, expected) in [
        ("10/16/26", Some("2026-10-16")),
        ("3/4/70", Some("1970-03-04")),
        ("3/4/46", Some("2046-03-04")),
        ("3/4/47", Some("1947-03-04")),
        ("3/4/00", Some("2000-03-04")),
        ("3/4/7", Some("2007-03-04")),
        ("3/4/0", Some("2000-03-04")),
        ("3/4/007", Some("0007-03-04")),
        ("3/4/0046", Some("0046-03-04")),
    ] {
        assert_eq!(
            read(text, FieldOrder::Mdy, in_2026).as_deref(),
            expected,
            "{text:?}"
        );
    }
    let in_1990 = ref_date((1990, 7, 1));
    assert_eq!(
        read("1/1/10", FieldOrder::Mdy, in_1990).as_deref(),
        Some("2010-01-01")
    );
    assert_eq!(
        read("1/1/11", FieldOrder::Mdy, in_1990).as_deref(),
        Some("1911-01-01")
    );
    assert_eq!(
        read("1/1/05", FieldOrder::Mdy, ref_date((9990, 1, 1))),
        None,
        "10005 is past the last date"
    );
    assert_eq!(
        read("1/1/26", FieldOrder::Mdy, Date::MIN),
        None,
        "before year 1"
    );
    assert_eq!(
        read("1/1/05", FieldOrder::Mdy, Date::MIN).as_deref(),
        Some("0005-01-01")
    );
}

#[test]
fn numeric_dates_fold_full_width_digits_and_drop_direction_marks() {
    let today = ref_date(IN_2026);
    assert_eq!(
        read(
            "\u{FF12}\u{FF10}\u{FF12}\u{FF16}/\u{FF11}\u{FF10}/\u{FF11}\u{FF16}",
            FieldOrder::Ymd,
            today
        )
        .as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read(
            "\u{FF11}\u{FF10}/\u{FF11}\u{FF16}/\u{FF12}\u{FF10}\u{FF12}\u{FF16}",
            FieldOrder::Mdy,
            today
        )
        .as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("\u{200F}16\u{200F}/10/2026\u{200E}", FieldOrder::Dmy, today).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        read("2026\u{061C}-10-16", FieldOrder::Dmy, today).as_deref(),
        Some("2026-10-16"),
        "a mark inside ISO text is dropped before the ISO read"
    );
}

#[test]
fn numeric_dates_that_are_no_real_date_read_as_nothing() {
    let today = ref_date(IN_2026);
    for text in [
        "",
        "   ",
        "./-",
        "02/30/2026",
        "13/13/2026",
        "0/1/2026",
        "1/0/2026",
        "10/16/10000",
        "1/2/3/4",
        "tomorrow",
        "Oct 16 2026",
        "10/16/2026 a",
        "\u{662}\u{660}/\u{661}\u{666}/2026",
        "\u{967}\u{966}/16/2026",
        "\u{2160}/16/2026",
        "\u{B2}/16/2026",
        "99999999999999999999/1/2026",
        "1/1/99999999999999999999",
    ] {
        assert_eq!(read(text, FieldOrder::Mdy, today), None, "{text:?}");
    }
}

#[test]
fn numeric_format_pads_every_field_and_reads_back_for_every_date() {
    assert_eq!(
        format_numeric(Date::MIN, FieldOrder::Dmy, '.'),
        "01.01.0001"
    );
    assert_eq!(
        format_numeric(Date::MAX, FieldOrder::Mdy, '/'),
        "12/31/9999"
    );
    assert_eq!(
        format_numeric(date(2026, 3, 4), FieldOrder::Ymd, '-'),
        "2026-03-04"
    );
    assert_eq!(
        format_numeric(date(2026, 3, 4), FieldOrder::Dmy, ' '),
        "04 03 2026"
    );
    let reference = ref_date(IN_2026);
    let orders = [
        (FieldOrder::Dmy, '.'),
        (FieldOrder::Mdy, '/'),
        (FieldOrder::Ymd, '/'),
    ];
    let mut d = Date::MIN;
    loop {
        for (order, sep) in orders {
            let text = format_numeric(d, order, sep);
            assert_eq!(parse_numeric(&text, order, reference), Some(d), "{text}");
        }
        if d == Date::MAX {
            break;
        }
        d = d.add_days(1);
    }
    for sep in [' ', '-', '\u{2013}', ',', '\u{3001}'] {
        for d in [Date::MIN, date(26, 2, 3), date(2026, 10, 16), Date::MAX] {
            for (order, _) in orders {
                let text = format_numeric(d, order, sep);
                assert_eq!(parse_numeric(&text, order, Date::MAX), Some(d), "{text}");
            }
        }
    }
}
