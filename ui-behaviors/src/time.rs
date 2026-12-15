//! Times of day without a date or a time zone, for time fields: [`Time`] and [`DayPeriod`], and
//! [`DateTime`], which pairs a [`Date`] with a [`Time`].
//!
//! A time runs from [`Time::MIN`], 00:00:00, to [`Time::MAX`], 23:59:59, in whole seconds. There
//! is no 24:00 and no leap second. The app supplies what depends on a language or a region: the
//! names of AM and PM, and whether the clock has 12 or 24 hours.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::time::{DateTime, DayPeriod, Time};
//!
//! let lunch = Time::parse_iso("12:30").unwrap();
//! assert_eq!(lunch.hour12(), (12, DayPeriod::Pm));
//! assert_eq!(lunch.to_string(), "12:30:00");
//!
//! let quarter_to_three = Time::from_hour12(2, DayPeriod::Pm, 45, 0).unwrap();
//! assert_eq!(quarter_to_three.hour(), 14);
//! assert!(lunch < quarter_to_three);
//!
//! let meeting = DateTime::parse_iso("2026-11-02T14:45").unwrap();
//! assert_eq!(meeting.time, quarter_to_three);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Values. vercel's times are strings, `HH:mm` or `HH:mm:ss`, whose length says which units a
//!   field shows. Here a [`Time`] always has its seconds, and `Display` always writes them.
//! - ISO text. vercel reads `2026-11-02T` as a date alone, `T14:30` as a time alone, and passes
//!   over anything after a second `T`. Here each of them reads as nothing.

use std::fmt;

use crate::date::Date;

/// A time of day from [`Time::MIN`] to [`Time::MAX`], in whole seconds, with no date and no time
/// zone. Times order from midnight on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u8,
    minute: u8,
    second: u8,
}

/// The half of the day an hour on a 12-hour clock is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DayPeriod {
    /// From midnight, 12:00 AM, to 11:59 AM.
    Am,
    /// From noon, 12:00 PM, to 11:59 PM.
    Pm,
}

/// A date and a time of day, with no time zone. Both halves are always real, so an app builds one
/// from its fields. They order by date, then time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    /// The date.
    pub date: Date,
    /// The time of that day.
    pub time: Time,
}

impl Time {
    /// Midnight, 00:00:00, the first time of a day.
    pub const MIN: Time = Time {
        hour: 0,
        minute: 0,
        second: 0,
    };

    /// 23:59:59, the last time of a day.
    pub const MAX: Time = Time {
        hour: 23,
        minute: 59,
        second: 59,
    };

    /// The time of an hour from 0 to 23, and a minute and a second from 0 to 59, or `None` for any
    /// other.
    pub fn new(hour: u32, minute: u32, second: u32) -> Option<Time> {
        let real = hour < 24 && minute < 60 && second < 60;
        real.then_some(Time {
            hour: hour as u8,
            minute: minute as u8,
            second: second as u8,
        })
    }

    /// The time of an hour from 1 to 12 on a 12-hour clock, or `None` for any other hour, and for
    /// a minute or a second past 59. 12 AM is midnight, and 12 PM is noon.
    pub fn from_hour12(hour: u32, period: DayPeriod, minute: u32, second: u32) -> Option<Time> {
        if !(1..=12).contains(&hour) {
            return None;
        }
        let noon = match period {
            DayPeriod::Am => 0,
            DayPeriod::Pm => 12,
        };
        Time::new(hour % 12 + noon, minute, second)
    }

    /// The time an ISO 8601 string writes, `HH:MM` or `HH:MM:SS` in ASCII digits, such as
    /// `"09:30"`. A fraction of a second, as in `"09:30:15.250"`, is dropped. `None` for any other
    /// text, and for a time that doesn't exist, such as `"24:00"`. `Display` writes `HH:MM:SS`.
    pub fn parse_iso(text: &str) -> Option<Time> {
        let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        let clock = match text.split_once('.') {
            Some((clock, fraction)) => {
                let after_seconds = clock.len() == 8 && !fraction.is_empty() && digits(fraction);
                after_seconds.then_some(clock)?
            }
            None => text,
        };
        let mut units = clock.split(':').map(|unit| match unit.len() {
            2 if digits(unit) => unit.parse().ok(),
            _ => None,
        });
        let (hour, minute) = (units.next()??, units.next()??);
        let second = units.next().unwrap_or(Some(0))?;
        match units.next() {
            Some(_) => None,
            None => Time::new(hour, minute, second),
        }
    }

    /// The hour, from 0 to 23.
    pub fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    pub fn minute(self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 59.
    pub fn second(self) -> u8 {
        self.second
    }

    /// The hour on a 12-hour clock, from 1 to 12, and its half of the day. Midnight is 12 AM, and
    /// noon is 12 PM.
    pub fn hour12(self) -> (u8, DayPeriod) {
        let hour = match self.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let period = match self.hour < 12 {
            true => DayPeriod::Am,
            false => DayPeriod::Pm,
        };
        (hour, period)
    }
}

impl fmt::Display for Time {
    /// The ISO 8601 form, `HH:MM:SS`, such as `09:30:00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

impl DateTime {
    /// The date and time an ISO 8601 string writes, with a `T` between a date
    /// [`Date::parse_iso`] reads and a time [`Time::parse_iso`] reads, such as
    /// `"2026-11-02T14:30"`. `None` for any other text, such as one with a time zone.
    pub fn parse_iso(text: &str) -> Option<DateTime> {
        let (date, time) = text.split_once('T')?;
        Some(DateTime {
            date: Date::parse_iso(date)?,
            time: Time::parse_iso(time)?,
        })
    }
}

impl fmt::Display for DateTime {
    /// The ISO 8601 form, `YYYY-MM-DDTHH:MM:SS`, such as `2026-11-02T14:30:00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}T{}", self.date, self.time)
    }
}
