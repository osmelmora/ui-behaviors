//! Calendar dates without a time or a time zone, for calendars and date pickers: [`Date`] and
//! [`Month`] values, whole-day arithmetic, the weeks a month shows ([`month_weeks`]), the
//! [`Matcher`]s that name unavailable dates, and dates typed in numbers ([`parse_numeric`] and
//! [`format_numeric`]).
//!
//! A date runs from [`Date::MIN`], 0001-01-01, to [`Date::MAX`], 9999-12-31, in the proleptic
//! Gregorian calendar, the years an ISO 8601 string `YYYY-MM-DD` can hold. Arithmetic counts
//! days from 1970-01-01 with Howard Hinnant's `days_from_civil` and `civil_from_days`. Any `i64`
//! count of days, months or years saturates at both ends, and nothing overflows on the way.
//!
//! Rust's standard library has no locale data, so the app supplies everything that depends on a
//! language or a region: month and weekday names, a full date's label, a locale's own digits,
//! today's date in the user's time zone, and the day a week starts on. Without a locale, start
//! weeks on [`Weekday::Monday`], as CLDR's world default does.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::date::{self, Date, Weekday};
//!
//! let today = Date::parse_iso("2026-10-16").unwrap();
//! let weeks = date::month_weeks(today.of_month(), Weekday::Monday, true);
//! assert_eq!(weeks.len(), 6);
//! // October 2026 starts on a Thursday, so a Monday week shows three days of September.
//! assert_eq!(weeks[0][0], Date::new(2026, 9, 28));
//! assert_eq!(weeks[0][3], Date::new(2026, 10, 1));
//!
//! // Page Down on January 31 lands on the last day of February.
//! let end_of_january = Date::new(2026, 1, 31).unwrap();
//! assert_eq!(end_of_january.add_months(1).to_string(), "2026-02-28");
//! ```
//!
//! # Numeric dates
//!
//! [`parse_numeric`] reads a date someone typed in numbers, in a [`FieldOrder`], as vercel's
//! `parseDate` reads one (`foundation/date/parse.ts`) without its locale data. Given the text,
//! the order and a reference date, usually today:
//!
//! 1. The text loses the marks that set text direction (U+200E, U+200F and U+061C) wherever they
//!    are, and the white space at both ends. Full-width digits (U+FF10 to U+FF19), which East
//!    Asian input methods commit, read as ASCII digits.
//! 2. Text that is exactly `YYYY-MM-DD` and a real date reads as ISO 8601, whatever the order:
//!    `2026-10-16`.
//! 3. A letter, or a digit of any other script, makes the text unreadable: `Oct 16` and
//!    `١٦/١٠/٢٠٢٦` read as nothing. Every other character separates numbers, one or several,
//!    mixed or not, before, between and after them: `16.10.2026`, `16/10/2026`, `16 10 2026`,
//!    `16 - 10 / 2026` and `16.10.` are all numbers with separators.
//! 4. Three numbers are the three fields in the order. A field may have any count of digits:
//!    `016` is 16.
//! 5. Two numbers are the day and the month in the order, and the year is the reference date's:
//!    `16.10` in [`FieldOrder::Dmy`], `10/16` in [`FieldOrder::Mdy`] and [`FieldOrder::Ymd`].
//! 6. One number of eight digits, with no separator, is the three fields in the order, with two
//!    digits for the day and the month and four for the year: `16102026`. One of six digits is
//!    the same with a two-digit year: `161026`. One of any other length is unreadable.
//! 7. No number, or four or more, is unreadable.
//! 8. A year of three digits or more is the year as written: `0026` and `026` are year 26. A
//!    year of one or two digits lands in the hundred years that end 20 years after the reference
//!    year: with a reference in 2026, `26` is 2026, `46` is 2046, `47` is 1947, `70` is 1970 and
//!    `7` is 2007.
//! 9. The result is a real date from [`Date::MIN`] to [`Date::MAX`], or nothing: `02/30/2026`
//!    and a two-digit year that lands after 9999 read as nothing.
//!
//! [`format_numeric`] writes a date in the order with a separator, the day and the month in two
//! digits and the year in four, so every date reads back: `16.10.2026`, `10/16/2026`.
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Values. vercel's dates are ISO strings, and a function given a string that isn't a real
//!   date throws. Here a [`Date`] is always a real date, [`Date::parse_iso`] reads the string and
//!   [`Date`]'s `Display` writes it. A [`Month`] stands for vercel's `YYYY-MM` strings.
//! - Month grids. [`month_weeks`] places each day from its unclamped day number and gives `None`
//!   for a cell before [`Date::MIN`] or after [`Date::MAX`]. vercel clamps those cells, so its
//!   December 9999 repeats 9999-12-31. Its January of year 1 starts the grid on the clamped
//!   0001-01-01, a Monday, in the first column whatever day the week starts on, so for any start
//!   but Monday its days sit under the wrong weekdays. Here every date sits under its own
//!   weekday and appears once.
//! - Week bounds. [`Date::start_of_week`] and [`Date::end_of_week`] count from the date's own
//!   weekday, and only the result saturates. So 0001-01-01, a Monday, with weeks from Sunday
//!   ends its week on 0001-01-06. vercel adds six days to the clamped start of the week and gives
//!   0001-01-07, a day of the next week.
//! - First weekday. The app passes it. vercel reads it from `Intl.Locale`, a tag's `-u-fw-`
//!   extension or a table of CLDR regions.
//! - Matchers. [`Matcher`] holds the data forms. vercel's function matcher is the closure a
//!   calendar takes beside the list.
//! - Typed dates. vercel's `parseDate` reads the locale's order, separator and words from
//!   `Intl`. [`parse_numeric`] takes the order from the app and reads numbers only. It leaves
//!   out month names, weekday names and the words a locale writes between numbers (`2026年10月
//!   16日`), a locale's own digits (Arabic-Indic, Devanagari and the like), years of another
//!   calendar (Buddhist, Republic of China, Japanese eras), a short date's own order typed with
//!   its separator (Zulu), and Kyrgyz's year, day, month order with dashes, which vercel reads
//!   before ISO 8601. vercel also refuses a combining mark, which the standard library has no
//!   table for, so here one separates numbers. vercel writes a year below 1000 in fewer digits,
//!   which then reads as a two-digit year. [`format_numeric`] writes four, so the date reads
//!   back.
//! - Left out, as the app's: month and weekday names, formatted dates and ranges, the numeric
//!   pattern's placeholder, today's date, and reading a JavaScript `Date` or a
//!   `Temporal.PlainDate`.

use std::fmt::{self, Write};

/// A calendar date from [`Date::MIN`] to [`Date::MAX`], with no time and no time zone. Dates
/// order by year, then month, then day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// A month of a year, from January of year 1 to December of 9999. Months order by year, then
/// month.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: u16,
    month: u8,
}

/// A day of the week. [`Weekday::index`] counts from 0 for Sunday to 6 for Saturday, as
/// JavaScript's `Date#getDay` and vercel do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weekday {
    /// Index 0.
    Sunday,
    /// Index 1.
    Monday,
    /// Index 2.
    Tuesday,
    /// Index 3.
    Wednesday,
    /// Index 4.
    Thursday,
    /// Index 5.
    Friday,
    /// Index 6.
    Saturday,
}

const WEEKDAYS: [Weekday; 7] = [
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
];

impl Weekday {
    /// The day's index, from 0 for Sunday to 6 for Saturday.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The day at `index`, from 0 for Sunday to 6 for Saturday, or `None` past 6.
    pub fn from_index(index: usize) -> Option<Weekday> {
        WEEKDAYS.get(index).copied()
    }

    /// How many days this day comes after `first` in a week that starts on `first`, from 0 to 6.
    fn days_after(self, first: Weekday) -> i64 {
        ((self.index() + 7 - first.index()) % 7) as i64
    }
}

const MIN_DAYS: i64 = Date::MIN.days();
const MAX_DAYS: i64 = Date::MAX.days();
const MIN_YEAR: i64 = Date::MIN.year as i64;
const MAX_YEAR: i64 = Date::MAX.year as i64;

impl Date {
    /// January 1 of year 1, the first date.
    pub const MIN: Date = Date {
        year: 1,
        month: 1,
        day: 1,
    };

    /// December 31 of 9999, the last date.
    pub const MAX: Date = Date {
        year: 9999,
        month: 12,
        day: 31,
    };

    /// The date of a year from 1 to 9999, a month from 1 to 12 and a day of that month, or
    /// `None` when there is no such date, such as February 30.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let real = (MIN_YEAR..=MAX_YEAR).contains(&i64::from(year))
            && day >= 1
            && day <= u32::from(days_in_month(year, month));
        real.then_some(Date {
            year: year as u16,
            month: month as u8,
            day: day as u8,
        })
    }

    /// The date an ISO 8601 string writes, exactly `YYYY-MM-DD` in ASCII digits, such as
    /// `"2026-10-16"`. `None` for any other text, and for a date that doesn't exist, such as
    /// `"2026-02-30"`. `Display` writes this form.
    pub fn parse_iso(text: &str) -> Option<Date> {
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes.iter().enumerate().all(|(i, &b)| match i {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            });
        if !shaped {
            return None;
        }
        let field = |range: std::ops::Range<usize>| {
            bytes[range]
                .iter()
                .fold(0, |n, &b| n * 10 + u32::from(b - b'0'))
        };
        Date::new(field(0..4) as i32, field(5..7), field(8..10))
    }

    /// The year, from 1 to 9999.
    pub fn year(self) -> u16 {
        self.year
    }

    /// The month, from 1 for January to 12 for December.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }

    /// The month this date is in.
    pub fn of_month(self) -> Month {
        Month {
            year: self.year,
            month: self.month,
        }
    }

    /// The day of the week this date falls on.
    pub fn weekday(self) -> Weekday {
        // Day 0, January 1 1970, was a Thursday.
        WEEKDAYS[(self.days() + 4).rem_euclid(7) as usize]
    }

    /// The date `n` days later, or earlier for a negative `n`, kept between [`Date::MIN`] and
    /// [`Date::MAX`].
    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days().saturating_add(n).clamp(MIN_DAYS, MAX_DAYS))
    }

    /// The date `n` months later, or earlier for a negative `n`, on the same day, or on the
    /// month's last day when it is shorter: January 31 plus a month is February 28 or 29.
    ///
    /// A month before year 1 gives [`Date::MIN`], and one after 9999 gives [`Date::MAX`], whatever
    /// the day.
    pub fn add_months(self, n: i64) -> Date {
        let Some(month) = Month::at_index(self.of_month().index().saturating_add(n)) else {
            return if n < 0 { Date::MIN } else { Date::MAX };
        };
        Date {
            day: self.day.min(month.len()),
            ..month.first()
        }
    }

    /// The date `n` years later, or earlier for a negative `n`, as `n × 12` months: February 29
    /// becomes February 28 in a common year.
    pub fn add_years(self, n: i64) -> Date {
        self.add_months(n.saturating_mul(12))
    }

    /// The days from this date to `to`, positive when `to` is later.
    pub fn days_until(self, to: Date) -> i64 {
        to.days() - self.days()
    }

    /// The first day of the week this date is in, for weeks that start on `first`, or
    /// [`Date::MIN`] when that day would come before it.
    pub fn start_of_week(self, first: Weekday) -> Date {
        self.add_days(-self.weekday().days_after(first))
    }

    /// The last day of the week this date is in, for weeks that start on `first`, or
    /// [`Date::MAX`] when that day would come after it.
    pub fn end_of_week(self, first: Weekday) -> Date {
        self.add_days(6 - self.weekday().days_after(first))
    }

    /// This date moved onto `min` when it is before it, or onto `max` when it is after it. Either
    /// bound may be `None`. When `min` is after `max`, as in vercel, a date before `min` gives
    /// `min` and any other date gives `max`.
    pub fn clamp_to(self, min: Option<Date>, max: Option<Date>) -> Date {
        match (min, max) {
            (Some(min), _) if self < min => min,
            (_, Some(max)) if self > max => max,
            _ => self,
        }
    }

    /// Days from 1970-01-01: Hinnant's `days_from_civil`.
    const fn days(self) -> i64 {
        let (month, day) = (self.month as i64, self.day as i64);
        let year = self.year as i64 - (month <= 2) as i64;
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The date `days` days from 1970-01-01, which must be between [`Date::MIN`]'s and
    /// [`Date::MAX`]'s: Hinnant's `civil_from_days`.
    fn from_days(days: i64) -> Date {
        debug_assert!((MIN_DAYS..=MAX_DAYS).contains(&days));
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Date {
            year: year as u16,
            month: month as u8,
            day: day as u8,
        }
    }
}

impl fmt::Display for Date {
    /// The ISO 8601 form, `YYYY-MM-DD`, such as `2026-10-16`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Month {
    /// The month of a year from 1 to 9999 and a month from 1 to 12, or `None` for any other.
    pub fn new(year: i32, month: u32) -> Option<Month> {
        Date::new(year, month, 1).map(Date::of_month)
    }

    /// The year, from 1 to 9999.
    pub fn year(self) -> u16 {
        self.year
    }

    /// The month of the year, from 1 for January to 12 for December.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The month's first day.
    pub fn first(self) -> Date {
        Date {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }

    /// The month's last day.
    pub fn last(self) -> Date {
        Date {
            day: self.len(),
            ..self.first()
        }
    }

    /// How many days the month has, from 28 to 31.
    #[allow(clippy::len_without_is_empty)] // A month is never empty.
    pub fn len(self) -> u8 {
        days_in_month(i32::from(self.year), u32::from(self.month))
    }

    /// The month `n` months later, or earlier for a negative `n`, kept between January of year 1
    /// and December of 9999.
    pub fn add_months(self, n: i64) -> Month {
        Month::at_index(self.index().saturating_add(n)).unwrap_or(if n < 0 {
            Date::MIN.of_month()
        } else {
            Date::MAX.of_month()
        })
    }

    /// The months from this month to `to`, positive when `to` is later.
    pub fn months_until(self, to: Month) -> i64 {
        to.index() - self.index()
    }

    /// Months since January of year 0.
    fn index(self) -> i64 {
        i64::from(self.year) * 12 + i64::from(self.month) - 1
    }

    fn at_index(index: i64) -> Option<Month> {
        let year = index.div_euclid(12);
        (MIN_YEAR..=MAX_YEAR).contains(&year).then(|| Month {
            year: year as u16,
            month: (index.rem_euclid(12) + 1) as u8,
        })
    }
}

/// Whether `year` has a February 29 in the proleptic Gregorian calendar: a multiple of 4 that
/// isn't a multiple of 100, or a multiple of 400.
pub fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// How many days `month`, from 1 to 12, has in `year`, or 0 for a month that doesn't exist.
pub fn days_in_month(year: i32, month: u32) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

/// The weeks a calendar shows for `m`, each seven days from a `first` weekday. Days of the
/// months around it fill the first and last weeks. With `fixed`, there are always six weeks, so
/// a calendar keeps its height from month to month. Without it, there are as many as the month
/// needs, four to six.
///
/// A cell before [`Date::MIN`] or after [`Date::MAX`] is `None`, so every date sits under its
/// own weekday and appears once.
pub fn month_weeks(m: Month, first: Weekday, fixed: bool) -> Vec<[Option<Date>; 7]> {
    let start = m.first().days() - m.first().weekday().days_after(first);
    let end = m.last().days();
    let count = if fixed { 6 } else { (end - start) / 7 + 1 };
    (0..count)
        .map(|week| {
            std::array::from_fn(|column| {
                let days = start + week * 7 + column as i64;
                (MIN_DAYS..=MAX_DAYS)
                    .contains(&days)
                    .then(|| Date::from_days(days))
            })
        })
        .collect()
}

/// Dates a calendar won't let anyone pick, as data. A calendar takes a list of them, any of
/// which names a date, and a closure for the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Matcher {
    /// This date.
    On(Date),
    /// The dates from the first to the second, both included. None when the first is after the
    /// second.
    Between(Date, Date),
    /// The dates on the weekdays marked `true`, by [`Weekday::index`]: `[true, false, false,
    /// false, false, false, true]` for weekends.
    Weekdays([bool; 7]),
    /// The dates before this one, not included.
    Before(Date),
    /// The dates after this one, not included.
    After(Date),
}

impl Matcher {
    fn matches(self, d: Date) -> bool {
        match self {
            Matcher::On(date) => d == date,
            Matcher::Between(from, to) => from <= d && d <= to,
            Matcher::Weekdays(days) => days[d.weekday().index()],
            Matcher::Before(date) => d < date,
            Matcher::After(date) => d > date,
        }
    }
}

/// Whether any matcher in `list` names `d`. `false` for an empty list.
pub fn matches(list: &[Matcher], d: Date) -> bool {
    list.iter().any(|matcher| matcher.matches(d))
}

/// The order a date written in numbers puts its day, month and year in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldOrder {
    /// Day, month, year, as in `16.10.2026`: most of the world's order.
    Dmy,
    /// Month, day, year, as in `10/16/2026`: the United States' order.
    Mdy,
    /// Year, month, day, as in `2026/10/16`: ISO 8601's order, and East Asia's.
    Ymd,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Year,
    Month,
    Day,
}

impl FieldOrder {
    pub(crate) fn fields(self) -> [Field; 3] {
        match self {
            FieldOrder::Dmy => [Field::Day, Field::Month, Field::Year],
            FieldOrder::Mdy => [Field::Month, Field::Day, Field::Year],
            FieldOrder::Ymd => [Field::Year, Field::Month, Field::Day],
        }
    }
}

/// The date `text` writes in numbers in `order`, or `None` when it isn't a real date. A missing
/// year is `reference`'s, and a two-digit year lands in the hundred years that end 20 years after
/// `reference`'s. The [module](self) docs give the whole grammar.
///
/// ```
/// use ui_behaviors::date::{Date, FieldOrder, parse_numeric};
///
/// let today = Date::new(2026, 1, 1).unwrap();
/// let read = |text| parse_numeric(text, FieldOrder::Dmy, today).map(|d| d.to_string());
/// assert_eq!(read("16.10.2026").as_deref(), Some("2026-10-16"));
/// assert_eq!(read("16/10/26").as_deref(), Some("2026-10-16"));
/// assert_eq!(read("16102026").as_deref(), Some("2026-10-16"));
/// assert_eq!(read("16.10.").as_deref(), Some("2026-10-16"));
/// assert_eq!(read("2026-10-16").as_deref(), Some("2026-10-16"));
/// assert_eq!(read("31.02.2026"), None);
/// ```
pub fn parse_numeric(text: &str, order: FieldOrder, reference: Date) -> Option<Date> {
    let text: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}'))
        .map(|c| match c {
            '\u{FF10}'..='\u{FF19}' => char::from(b'0' + (c as u32 - 0xFF10) as u8),
            c => c,
        })
        .collect();
    let text = text.trim();
    if let Some(date) = Date::parse_iso(text) {
        return Some(date);
    }
    if text
        .chars()
        .any(|c| c.is_alphanumeric() && !c.is_ascii_digit())
    {
        return None;
    }
    let runs: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .collect();
    let mut found: [Option<&str>; 3] = [None; 3];
    let mut set = |field: Field, run| found[field as usize] = Some(run);
    match runs[..] {
        [digits] => {
            let year_digits = match digits.len() {
                8 => 4,
                6 => 2,
                _ => return None,
            };
            let mut at = 0;
            for field in order.fields() {
                let len = if field == Field::Year { year_digits } else { 2 };
                set(field, &digits[at..at + len]);
                at += len;
            }
        }
        [_, _] => {
            let fields = order.fields().into_iter().filter(|&f| f != Field::Year);
            fields
                .zip(runs.iter())
                .for_each(|(field, run)| set(field, run));
        }
        [_, _, _] => order
            .fields()
            .into_iter()
            .zip(runs.iter())
            .for_each(|(field, run)| set(field, run)),
        _ => return None,
    }
    let [year, month, day] = found;
    let year = match year {
        Some(text) => full_year(text, reference.year),
        None => i64::from(reference.year),
    };
    Date::new(
        i32::try_from(year).ok()?,
        u32::try_from(number(month?)).ok()?,
        u32::try_from(number(day?)).ok()?,
    )
}

/// `d` written in numbers in `order`, with `sep` between the fields: the day and the month in two
/// digits and the year in four, so [`parse_numeric`] reads it back for any `sep` that is neither
/// a letter nor a digit.
///
/// ```
/// use ui_behaviors::date::{Date, FieldOrder, format_numeric};
///
/// let d = Date::new(2026, 10, 3).unwrap();
/// assert_eq!(format_numeric(d, FieldOrder::Dmy, '.'), "03.10.2026");
/// assert_eq!(format_numeric(d, FieldOrder::Mdy, '/'), "10/03/2026");
/// assert_eq!(format_numeric(Date::MIN, FieldOrder::Ymd, '/'), "0001/01/01");
/// ```
pub fn format_numeric(d: Date, order: FieldOrder, sep: char) -> String {
    let mut text = String::with_capacity(12);
    for (i, field) in order.fields().into_iter().enumerate() {
        if i > 0 {
            text.push(sep);
        }
        let _ = match field {
            Field::Year => write!(text, "{:04}", d.year),
            Field::Month => write!(text, "{:02}", d.month),
            Field::Day => write!(text, "{:02}", d.day),
        };
    }
    text
}

/// A run of ASCII digits as a number, saturating far past any field's range.
fn number(digits: &str) -> u64 {
    digits.bytes().fold(0, |n: u64, b| {
        n.saturating_mul(10).saturating_add(u64::from(b - b'0'))
    })
}

/// The year a run of digits writes. One or two digits land in the hundred years that end 20
/// years after `reference`, as vercel's `fullYear` does.
fn full_year(digits: &str, reference: u16) -> i64 {
    let year = i64::try_from(number(digits)).unwrap_or(i64::MAX);
    if digits.len() > 2 {
        return year;
    }
    let last = i64::from(reference) + 20;
    let century = last.div_euclid(100) * 100;
    if century + year > last {
        century - 100 + year
    } else {
        century + year
    }
}
