use ui_behaviors::date::Date;
use ui_behaviors::time::{DateTime, DayPeriod, Time};

fn time(hour: u32, minute: u32, second: u32) -> Time {
    Time::new(hour, minute, second).unwrap()
}

fn iso(text: &str) -> Option<(u8, u8, u8)> {
    Time::parse_iso(text).map(|t| (t.hour(), t.minute(), t.second()))
}

#[test]
fn every_minute_of_the_day_round_trips_in_order() {
    let mut previous: Option<Time> = None;
    for minute_of_day in 0..24 * 60 {
        let (hour, minute) = (minute_of_day / 60, minute_of_day % 60);
        let second = minute_of_day % 59;
        let t = time(hour, minute, second);
        assert_eq!(
            (u32::from(t.hour()), u32::from(t.minute())),
            (hour, minute),
            "{t}"
        );
        assert_eq!(t.to_string(), format!("{hour:02}:{minute:02}:{second:02}"));
        assert_eq!(Time::parse_iso(&t.to_string()), Some(t));
        assert_eq!(
            Time::parse_iso(&format!("{hour:02}:{minute:02}")),
            Time::new(hour, minute, 0)
        );
        let (hour12, period) = t.hour12();
        assert_eq!(
            Time::from_hour12(hour12.into(), period, minute, second),
            Some(t)
        );
        assert!(previous.is_none_or(|previous| previous < t), "{t}");
        previous = Some(t);
    }
}

#[test]
fn a_12_hour_clock_starts_each_half_of_the_day_at_12() {
    use DayPeriod::{Am, Pm};
    for (hour, hour12) in [
        (0, (12, Am)),
        (1, (1, Am)),
        (11, (11, Am)),
        (12, (12, Pm)),
        (13, (1, Pm)),
        (23, (11, Pm)),
    ] {
        assert_eq!(time(hour, 30, 0).hour12(), hour12, "{hour}");
        assert_eq!(
            Time::from_hour12(hour12.0.into(), hour12.1, 30, 0),
            Time::new(hour, 30, 0)
        );
    }
    assert_eq!(Time::from_hour12(0, Am, 0, 0), None);
    assert_eq!(Time::from_hour12(13, Pm, 0, 0), None);
    assert_eq!(Time::from_hour12(12, Pm, 60, 0), None);
}

#[test]
fn a_time_past_the_end_of_its_unit_is_refused() {
    assert_eq!(Time::new(24, 0, 0), None);
    assert_eq!(Time::new(0, 60, 0), None);
    assert_eq!(Time::new(0, 0, 60), None);
    assert_eq!(Time::new(256, 0, 0), None);
    assert_eq!(Time::new(0, 0, 0), Some(Time::MIN));
    assert_eq!(Time::new(23, 59, 59), Some(Time::MAX));
}

#[test]
fn iso_text_is_two_digits_to_a_unit_with_optional_seconds() {
    assert_eq!(iso("09:30"), Some((9, 30, 0)));
    assert_eq!(iso("14:30:15"), Some((14, 30, 15)));
    // vercel reads a fraction of a second and drops it, as a JavaScript date writes one.
    assert_eq!(iso("14:30:15.250"), Some((14, 30, 15)));
    for text in [
        "",
        "09",
        "9:30",
        "09:3",
        "24:00",
        "09:60",
        "09:30:60",
        "09:30:",
        "09:30:15:00",
        "09:30:15.",
        "09:30.5",
        "09:30:15.2x",
        "+9:30",
        " 09:30",
        "09:30Z",
        "09-30",
        "2:45 PM",
        "０９:３０",
    ] {
        assert_eq!(iso(text), None, "{text:?}");
    }
}

#[test]
fn a_date_and_time_read_and_write_with_a_t_between_them() {
    let meeting = DateTime {
        date: Date::new(2026, 11, 2).unwrap(),
        time: time(14, 30, 0),
    };
    assert_eq!(DateTime::parse_iso("2026-11-02T14:30"), Some(meeting));
    assert_eq!(meeting.to_string(), "2026-11-02T14:30:00");
    assert_eq!(DateTime::parse_iso(&meeting.to_string()), Some(meeting));
    for text in [
        "2026-11-02",
        "2026-11-02T",
        "T14:30",
        "14:30",
        "2026-11-02 14:30",
        "2026-11-02t14:30",
        "2026-02-30T14:30",
        "2026-11-02T24:00",
        "2026-11-02T14:30Z",
        "2026-11-02T14:30T14:30",
    ] {
        assert_eq!(DateTime::parse_iso(text), None, "{text:?}");
    }
}

#[test]
fn dates_and_times_order_by_date_first() {
    let at = |text| DateTime::parse_iso(text).unwrap();
    assert!(at("2026-11-02T23:59") < at("2026-11-03T00:00"));
    assert!(at("2026-11-02T09:59:59") < at("2026-11-02T10:00"));
}
