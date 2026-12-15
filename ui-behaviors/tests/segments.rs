use ui_behaviors::date::{Date, FieldOrder, Matcher};
use ui_behaviors::segments::{
    Clock, Layout, LayoutError, Outcome, Part, Precision, Problem, Segments, Unit, Value,
};
use ui_behaviors::time::{DateTime, Time};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods};

use LayoutDirection::{LeftToRight, RightToLeft};
use Unit::{Day, DayPeriod, Hour, Minute, Month, Second, Year};

const ALL: [Unit; 7] = [Year, Month, Day, Hour, Minute, Second, DayPeriod];

fn date(text: &str) -> Date {
    Date::parse_iso(text).unwrap()
}

fn time(text: &str) -> Time {
    Time::parse_iso(text).unwrap()
}

fn date_time(text: &str) -> DateTime {
    DateTime::parse_iso(text).unwrap()
}

fn mdy() -> Layout<Date> {
    Layout::date(FieldOrder::Mdy, "/")
}

fn dmy() -> Layout<Date> {
    Layout::date(FieldOrder::Dmy, ".")
}

fn twelve(am: &str, pm: &str) -> Clock {
    Clock::Twelve {
        am: am.into(),
        pm: pm.into(),
    }
}

fn english() -> Layout<Time> {
    Layout::time(twelve("AM", "PM"), Precision::Minute)
}

fn clock24() -> Layout<Time> {
    Layout::time(Clock::TwentyFour, Precision::Minute)
}

fn korean() -> Layout<Time> {
    let parts = vec![
        Part::Unit(DayPeriod),
        Part::Literal(" ".into()),
        Part::Unit(Hour),
        Part::Literal(":".into()),
        Part::Unit(Minute),
    ];
    Layout::custom(parts, twelve("오전", "오후")).unwrap()
}

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    KeyPress {
        key,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    }
}

/// The host's side: it sends input to the segment with focus, and carries out each outcome as a
/// renderer does, with the blur and the focus after the input that moved them.
struct Host<V: Value> {
    model: Segments<V>,
    focus: Option<Unit>,
    /// Every value reported, oldest first.
    heard: Vec<Option<String>>,
    today: Option<Date>,
    dir: LayoutDirection,
}

impl<V: Value> Host<V> {
    fn new(layout: Layout<V>, value: Option<V>) -> Self {
        Host {
            model: Segments::new(layout, value),
            focus: None,
            heard: Vec::new(),
            today: None,
            dir: LeftToRight,
        }
    }

    fn at(layout: Layout<V>, value: Option<V>, unit: Unit) -> Self {
        let mut host = Host::new(layout, value);
        host.focus(Some(unit));
        host
    }

    fn focus(&mut self, to: Option<Unit>) {
        let from = std::mem::replace(&mut self.focus, to);
        if let Some(from) = from.filter(|&from| Some(from) != to) {
            let out = self.model.blurred(from);
            assert_eq!((out.focus, out.handled), (None, false));
            self.heard.extend(
                out.changed
                    .map(|value| value.map(|value| value.to_string())),
            );
        }
        if let Some(to) = to {
            self.model.focused(to);
        }
    }

    fn carry_out(&mut self, out: Outcome<V>) -> bool {
        self.heard.extend(
            out.changed
                .map(|value| value.map(|value| value.to_string())),
        );
        if let Some(to) = out.focus {
            self.focus(Some(to));
        }
        out.handled
    }

    /// One character at a time, as a keyboard types.
    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.commit(&c.to_string());
        }
    }

    /// All at once, as an input method commits.
    fn commit(&mut self, text: &str) {
        let out = self.model.typed(self.focus.unwrap(), text);
        assert!(!self.carry_out(out));
    }

    fn key(&mut self, key: KeyName<'_>) -> bool {
        let unit = self.focus.unwrap();
        let out = self.model.on_key(unit, &press(key), self.dir, self.today);
        self.carry_out(out)
    }

    /// The field as it's drawn, with `_` in an empty segment.
    fn shown(&self) -> String {
        self.model
            .layout()
            .parts()
            .iter()
            .map(|part| match part {
                Part::Literal(text) => text.clone(),
                Part::Unit(unit) => match self.model.segment(*unit).unwrap().text {
                    text if text.is_empty() => "_".into(),
                    text => text,
                },
            })
            .collect()
    }

    fn text(&self, unit: Unit) -> String {
        self.model.segment(unit).unwrap().text
    }

    fn number(&self, unit: Unit) -> Option<u16> {
        self.model.segment(unit).unwrap().number
    }

    fn value(&self) -> Option<String> {
        self.model.value().map(|value| value.to_string())
    }

    /// Takes the values heard since the last call.
    fn heard(&mut self) -> Vec<Option<String>> {
        std::mem::take(&mut self.heard)
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.into())
}

// ---- layouts ----

#[test]
fn layouts_put_the_segments_in_the_apps_order() {
    let drawn = Host::new(mdy(), Some(date("2026-11-02"))).shown();
    assert_eq!(drawn, "11/02/2026");
    let drawn = Host::new(dmy(), Some(date("2026-11-02"))).shown();
    assert_eq!(drawn, "02.11.2026");
    let iso = Layout::date(FieldOrder::Ymd, "-");
    assert_eq!(
        Host::new(iso, Some(date("0026-11-02"))).shown(),
        "0026-11-02"
    );

    let quarter_past = Some(time("14:15:09"));
    assert_eq!(Host::new(english(), quarter_past).shown(), "02:15 PM");
    assert_eq!(Host::new(clock24(), quarter_past).shown(), "14:15");
    assert_eq!(Host::new(korean(), quarter_past).shown(), "오후 02:15");
    let seconds = Layout::time(Clock::TwentyFour, Precision::Second);
    assert_eq!(Host::new(seconds, quarter_past).shown(), "14:15:09");
    let hour = Layout::time(twelve("AM", "PM"), Precision::Hour);
    assert_eq!(Host::new(hour, quarter_past).shown(), "02 PM");

    let both = Layout::date_time(mdy(), ", ", english());
    let host = Host::new(both, Some(date_time("2026-11-02T00:05")));
    assert_eq!(host.shown(), "11/02/2026, 12:05 AM");
}

fn custom<V: Value>(units: &[Unit], clock: Clock) -> Result<Layout<V>, LayoutError> {
    Layout::custom(units.iter().map(|&unit| Part::Unit(unit)).collect(), clock)
}

#[test]
fn a_custom_layout_shows_each_segment_the_value_needs_once() {
    use LayoutError::{Extra, Missing, Repeated};
    let half = || twelve("AM", "PM");

    assert!(custom::<Date>(&[Year, Day, Month], Clock::TwentyFour).is_ok());
    // A date has no clock, so either does.
    assert!(custom::<Date>(&[Year, Day, Month], half()).is_ok());
    assert!(custom::<Time>(&[Hour], Clock::TwentyFour).is_ok());
    assert!(custom::<Time>(&[DayPeriod, Hour, Minute, Second], half()).is_ok());
    assert!(custom::<DateTime>(&[Hour, Minute, Day, Month, Year], Clock::TwentyFour).is_ok());

    let refused = |units: &[Unit], clock| custom::<Date>(units, clock).unwrap_err();
    assert_eq!(refused(&[], Clock::TwentyFour), Missing(Year));
    assert_eq!(refused(&[Year, Day], Clock::TwentyFour), Missing(Month));
    assert_eq!(
        refused(&[Year, Month, Day, Day], Clock::TwentyFour),
        Repeated(Day)
    );
    assert_eq!(
        refused(&[Year, Month, Day, Hour], Clock::TwentyFour),
        Extra(Hour)
    );
    assert_eq!(
        refused(&[Year, Month, Day, DayPeriod], half()),
        Extra(DayPeriod)
    );

    let refused = |units: &[Unit], clock| custom::<Time>(units, clock).unwrap_err();
    assert_eq!(refused(&[Minute], Clock::TwentyFour), Missing(Hour));
    assert_eq!(refused(&[Hour, Second], Clock::TwentyFour), Missing(Minute));
    assert_eq!(refused(&[Hour, Minute], half()), Missing(DayPeriod));
    assert_eq!(
        refused(&[Hour, Minute, DayPeriod], Clock::TwentyFour),
        Extra(DayPeriod)
    );
    assert_eq!(refused(&[Hour, Day], Clock::TwentyFour), Extra(Day));

    let refused = |units: &[Unit], clock| custom::<DateTime>(units, clock).unwrap_err();
    assert_eq!(
        refused(&[Year, Month, Day], Clock::TwentyFour),
        Missing(Hour)
    );
    assert_eq!(refused(&[Hour, Minute], Clock::TwentyFour), Missing(Year));
}

#[test]
fn each_segment_says_its_number_and_its_range() {
    let both = Layout::date_time(mdy(), ", ", english());
    let host = Host::new(both, Some(date_time("2026-11-02T14:05")));
    let said = |unit| {
        let segment = host.model.segment(unit).unwrap();
        (segment.number, segment.min, segment.max)
    };
    assert_eq!(said(Year), (Some(2026), 1, 9999));
    assert_eq!(said(Month), (Some(11), 1, 12));
    assert_eq!(said(Day), (Some(2), 1, 30));
    assert_eq!(said(Hour), (Some(2), 1, 12));
    assert_eq!(said(Minute), (Some(5), 0, 59));
    assert_eq!(said(DayPeriod), (Some(1), 0, 1));
    assert!(host.model.segment(Second).is_none());

    let empty = Host::new(mdy(), None);
    let day = empty.model.segment(Day).unwrap();
    assert_eq!((day.text.as_str(), day.number, day.max), ("", None, 31));
    let clock = Host::new(clock24(), None);
    let hour = clock.model.segment(Hour).unwrap();
    assert_eq!((hour.min, hour.max), (0, 23));
}

// ---- typing ----

#[test]
fn typing_a_date_fills_each_segment_moves_on_and_reports_once() {
    let mut host = Host::at(mdy(), None, Month);
    host.type_text("1");
    assert_eq!(host.focus, Some(Month));
    host.type_text("1");
    assert_eq!(host.focus, Some(Day));
    host.type_text("4");
    assert_eq!(host.focus, Some(Year));
    assert!(host.model.is_partial());
    host.type_text("202");
    assert_eq!((host.heard(), host.value()), (vec![], None));
    host.type_text("6");
    assert_eq!(host.heard(), vec![some("2026-11-04")]);
    assert_eq!(
        (host.shown().as_str(), host.focus),
        ("11/04/2026", Some(Year))
    );
    assert!(!host.model.is_partial());
}

#[test]
fn a_segment_moves_on_when_no_other_digit_could_follow() {
    fn moves<V: Value>(layout: Layout<V>, value: V, unit: Unit, digits: &str) -> bool {
        // A value is there already, and digits start its segment over.
        let mut host = Host::at(layout, Some(value), unit);
        host.type_text(digits);
        host.focus != Some(unit)
    }
    let day = date("2026-11-02");
    for (digits, done) in [
        ("1", false),
        ("2", true),
        ("9", true),
        ("0", false),
        ("12", true),
    ] {
        assert_eq!(moves(mdy(), day, Month, digits), done, "month {digits}");
    }
    for (digits, done) in [("3", false), ("4", true), ("02", true)] {
        assert_eq!(moves(mdy(), day, Day, digits), done, "day {digits}");
    }
    // No day of February starts with a 3.
    assert!(moves(mdy(), date("2026-02-02"), Day, "3"));
    let noon = time("12:00");
    for (digits, done) in [("2", false), ("3", true), ("0", false)] {
        assert_eq!(moves(clock24(), noon, Hour, digits), done, "0-23 {digits}");
    }
    for (digits, done) in [("1", false), ("2", true)] {
        assert_eq!(moves(english(), noon, Hour, digits), done, "1-12 {digits}");
    }
    for (digits, done) in [("5", false), ("6", true)] {
        assert_eq!(
            moves(english(), noon, Minute, digits),
            done,
            "minute {digits}"
        );
    }
    let ymd = || Layout::date(FieldOrder::Ymd, "-");
    for (digits, done) in [("9", false), ("999", false), ("0026", true)] {
        assert_eq!(moves(ymd(), day, Year, digits), done, "year {digits}");
    }
}

#[test]
fn a_digit_that_cant_follow_starts_the_segment_over() {
    let mut host = Host::at(mdy(), None, Month);
    host.type_text("15");
    assert_eq!((host.number(Month), host.focus), (Some(5), Some(Day)));

    let mut host = Host::at(english(), None, Hour);
    host.type_text("14");
    assert_eq!((host.number(Hour), host.focus), (Some(4), Some(Minute)));
}

#[test]
fn a_zero_waits_for_the_digit_after_it() {
    let mut host = Host::at(mdy(), None, Day);
    host.type_text("0");
    assert_eq!((host.text(Day).as_str(), host.number(Day)), ("0", None));
    assert_eq!(host.focus, Some(Day));
    host.type_text("7");
    assert_eq!((host.text(Day).as_str(), host.number(Day)), ("07", Some(7)));

    let mut host = Host::at(clock24(), None, Hour);
    host.type_text("0");
    assert_eq!((host.number(Hour), host.focus), (Some(0), Some(Hour)));

    // There is no month 00, so the segment is empty again.
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    host.type_text("00");
    assert_eq!(
        (host.shown().as_str(), host.focus),
        ("_/02/2026", Some(Day))
    );
    assert_eq!(host.heard(), vec![None]);
}

#[test]
fn what_is_being_typed_shows_unpadded_until_it_settles() {
    let mut host = Host::at(clock24(), Some(time("09:30")), Minute);
    host.type_text("4");
    assert_eq!(host.shown(), "09:4");
    assert_eq!((host.heard(), host.value()), (vec![], some("09:30:00")));
    host.focus(None);
    assert_eq!(host.shown(), "09:04");
    assert_eq!(host.heard(), vec![some("09:04:00")]);
}

#[test]
fn a_separator_moves_on_from_a_segment_with_something_in_it() {
    for separator in [
        " ", "/", ".", ",", ":", "-", "–", "\u{a0}", "／", "：", "\u{3000}",
    ] {
        let mut host = Host::at(mdy(), None, Month);
        host.type_text(separator);
        assert_eq!(host.focus, Some(Month), "{separator:?} on an empty segment");
        host.type_text("1");
        host.type_text(separator);
        assert_eq!(host.focus, Some(Day), "{separator:?}");
        assert_eq!(host.text(Month), "01");
    }
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    host.type_text("_x");
    assert_eq!(host.focus, Some(Month));
    // On the last segment there is nowhere to go, and the digits settle.
    host.focus(Some(Year));
    host.type_text("27/");
    assert_eq!((host.focus, host.value()), (Some(Year), some("0027-11-02")));
}

#[test]
fn a_separator_after_a_digit_that_moved_on_doesnt_skip_a_segment() {
    let filled = || Some(date("2026-11-02"));
    let mut host = Host::at(mdy(), filled(), Month);
    host.type_text("12/25/2027");
    assert_eq!(host.shown(), "12/25/2027");

    // Only the first one stays.
    let mut host = Host::at(mdy(), filled(), Month);
    host.type_text("12//");
    assert_eq!(host.focus, Some(Year));

    // Focus that came another way doesn't swallow one.
    let mut host = Host::at(mdy(), filled(), Month);
    host.type_text("12");
    host.focus(Some(Month));
    host.focus(Some(Day));
    host.type_text("/");
    assert_eq!(host.focus, Some(Year));
}

#[test]
fn a_change_to_the_segment_moved_to_ends_the_wait_for_a_separator() {
    for key in [KeyName::Up, KeyName::PageDown, KeyName::Home, KeyName::End] {
        let mut host = Host::at(mdy(), Some(date("2026-11-25")), Month);
        host.type_text("12");
        host.key(key);
        host.type_text("/");
        assert_eq!(host.focus, Some(Year), "{key:?}");
    }
    // An input to another segment doesn't.
    let mut host = Host::at(mdy(), Some(date("2026-11-25")), Month);
    host.type_text("12");
    assert_eq!(host.model.typed(Year, "x"), Outcome::default());
    assert!(host.model.set_number(Year, 2027.0).changed.is_some());
    host.type_text("/");
    assert_eq!(host.focus, Some(Day));
}

#[test]
fn text_committed_whole_fills_the_segments_like_the_same_text_typed() {
    for text in [
        "12/25/2027",
        "12252027",
        "１２２５２０２７",
        "１２／２５／２０２７",
    ] {
        let mut host = Host::at(mdy(), None, Month);
        host.commit(text);
        assert_eq!(host.heard(), vec![some("2027-12-25")], "{text}");
        assert_eq!(host.focus, Some(Year), "{text}");
    }
    let mut host = Host::at(mdy(), Some(date("2027-11-04")), Year);
    host.commit("２０２６");
    assert_eq!(host.heard(), vec![some("2026-11-04")]);
}

#[test]
fn a_time_takes_hours_minutes_and_a_letter_for_am_or_pm() {
    for text in ["2:45p", "245p", "02:45 PM", "2 45 P"] {
        let mut host = Host::at(english(), Some(time("09:30")), Hour);
        host.type_text(text);
        assert_eq!(host.value(), some("14:45:00"), "{text}");
        assert_eq!(host.shown(), "02:45 PM", "{text}");
    }
    let mut host = Host::at(clock24(), None, Hour);
    host.type_text("930");
    assert_eq!(host.heard(), vec![some("09:30:00")]);
}

#[test]
fn a_letter_sets_am_or_pm_from_any_segment() {
    let mut host = Host::at(english(), Some(time("09:30")), Hour);
    host.type_text("p");
    assert_eq!((host.value(), host.focus), (some("21:30:00"), Some(Hour)));
    host.type_text("A");
    assert_eq!(host.value(), some("09:30:00"));
    // It settles the digits being typed.
    host.type_text("1p");
    assert_eq!(host.value(), some("13:30:00"));
    host.type_text("x1");
    assert_eq!(host.text(Hour), "1");

    // From its own segment it moves on.
    let mut host = Host::at(korean(), None, DayPeriod);
    host.type_text("7");
    assert_eq!(
        (host.text(DayPeriod).as_str(), host.focus),
        ("", Some(DayPeriod))
    );
    host.type_text("p");
    assert_eq!(
        (host.text(DayPeriod).as_str(), host.focus),
        ("오후", Some(Hour))
    );

    // Without an AM/PM segment, letters do nothing.
    let mut host = Host::at(clock24(), Some(time("09:30")), Hour);
    host.type_text("1p2");
    assert_eq!(host.value(), some("12:30:00"));
    let mut host = Host::at(mdy(), None, Month);
    host.type_text("1a");
    assert_eq!((host.text(Month).as_str(), host.focus), ("1", Some(Month)));
}

#[test]
fn am_and_pm_go_by_the_apps_names_then_by_english() {
    let read = |am: &str, pm: &str, text: &str| {
        let layout = Layout::time(twelve(am, pm), Precision::Minute);
        let mut host = Host::at(layout, Some(time("09:30")), Hour);
        host.commit(text);
        host.number(DayPeriod).unwrap()
    };
    // Vietnamese: SA in the morning, CH after it.
    assert_eq!(read("SA", "CH", "c"), 1);
    assert_eq!(read("SA", "CH", "p"), 1);
    // Malay and Lithuanian, whose names both start with P.
    assert_eq!(read("PG", "PTG", "p"), 1);
    assert_eq!(read("priešpiet", "popiet", "p"), 1);
    // A name committed whole tells two with one first letter apart.
    assert_eq!(read("오전", "오후", "오후"), 1);
    assert_eq!(read("오전", "오후", "오"), 0, "neither, so it stays AM");
    assert_eq!(read("PG", "PTG", "ptg"), 1);

    let mut host = Host::at(
        Layout::time(twelve("PG", "PTG"), Precision::Minute),
        Some(time("21:30")),
        DayPeriod,
    );
    host.type_text("a");
    assert_eq!(host.value(), some("09:30:00"));
}

#[test]
fn a_name_of_am_or_pm_counts_inside_a_longer_commit() {
    let after_noon = twelve("오전", "오후");
    let last = || Layout::time(after_noon.clone(), Precision::Minute);
    // Over an empty field and over a filled one, whose hour a separator would move on from.
    for start in [None, Some(time("09:30"))] {
        for (layout, first, text) in [
            (last(), Hour, "2:45 오후"),
            (last(), Hour, "2:45오후"),
            (korean(), DayPeriod, "오후 2:45"),
            (korean(), DayPeriod, "오후2:45"),
            (korean(), DayPeriod, "pm 2:45"),
        ] {
            let mut host = Host::at(layout, start, first);
            host.commit(text);
            assert_eq!(host.value(), some("14:45:00"), "{text} over {start:?}");
        }
    }
    let spanish = Layout::time(twelve("a. m.", "p. m."), Precision::Minute);
    for text in ["p. m.", "2:45 p. m."] {
        let mut host = Host::at(spanish.clone(), Some(time("02:45")), Hour);
        host.commit(text);
        assert_eq!(host.value(), some("14:45:00"), "{text}");
    }
    // Letters that start no name go one at a time: the last that names a half wins.
    for (text, value) in [("ap", "21:30:00"), ("pa", "09:30:00"), ("xyz", "09:30:00")] {
        let mut host = Host::at(english(), Some(time("09:30")), Hour);
        host.commit(text);
        assert_eq!(host.value(), some(value), "{text}");
        assert_eq!(host.focus, Some(Hour), "{text}");
    }
}

#[test]
fn february_29_survives_typing_a_leap_year() {
    for (layout, first, digits, value) in [
        (mdy(), Month, "02292028", "2028-02-29"),
        (dmy(), Day, "29022028", "2028-02-29"),
        (mdy(), Month, "02292027", "2027-02-28"),
        (dmy(), Day, "31042027", "2027-04-30"),
    ] {
        let mut host = Host::at(layout, None, first);
        host.type_text(digits);
        assert_eq!(host.heard(), vec![some(value)], "{digits}");
    }

    let mut host = Host::at(mdy(), Some(date("2028-02-29")), Year);
    host.type_text("203");
    let day = host.model.segment(Day).unwrap();
    assert_eq!((day.number, day.max), (Some(29), 29));
    host.type_text("2");
    assert_eq!(host.heard(), vec![some("2032-02-29")]);

    // Leaving settles the year, and 203 isn't a leap year.
    host.type_text("203");
    host.focus(Some(Day));
    assert_eq!(host.heard(), vec![some("0203-02-28")]);
}

#[test]
fn a_new_month_cuts_the_day_to_its_last() {
    for (value, cut) in [("2026-01-31", "2026-02-28"), ("2028-01-31", "2028-02-29")] {
        let mut host = Host::at(mdy(), Some(date(value)), Month);
        host.key(KeyName::Up);
        assert_eq!(host.value(), some(cut));
        // It stays cut, as in vercel.
        host.key(KeyName::Up);
        assert_eq!(
            host.value(),
            some(&format!("{}-03-{}", &cut[..4], &cut[8..]))
        );
    }
}

// ---- keys ----

#[test]
fn up_and_down_wrap_in_their_segment_and_leave_the_others() {
    let layout = || {
        let seconds = Layout::time(Clock::TwentyFour, Precision::Second);
        Layout::date_time(mdy(), " ", seconds)
    };
    for (unit, up) in [
        (Year, "0001-12-31T23:59:59"),
        (Month, "9999-01-31T23:59:59"),
        (Day, "9999-12-01T23:59:59"),
        (Hour, "9999-12-31T00:59:59"),
        (Minute, "9999-12-31T23:00:59"),
        (Second, "9999-12-31T23:59:00"),
    ] {
        let last = "9999-12-31T23:59:59";
        let mut host = Host::at(layout(), Some(date_time(last)), unit);
        assert!(host.key(KeyName::Up));
        assert!(host.key(KeyName::Down));
        assert_eq!(host.heard(), vec![some(up), some(last)], "{unit:?}");
        assert_eq!(host.focus, Some(unit));
    }
    let mut host = Host::at(english(), Some(time("12:30")), Hour);
    host.key(KeyName::Up);
    assert_eq!(host.shown(), "01:30 PM");
    host.focus(Some(DayPeriod));
    host.key(KeyName::Down);
    assert_eq!(host.shown(), "01:30 AM");
    host.key(KeyName::Down);
    assert_eq!(host.shown(), "01:30 PM");
}

#[test]
fn page_keys_take_bigger_steps() {
    let seconds = Layout::time(twelve("AM", "PM"), Precision::Second);
    let layout = Layout::date_time(mdy(), " ", seconds);
    let start = date_time("2026-06-15T06:20:30");
    for (unit, up, down) in [
        (Year, 2031, 2021),
        (Month, 9, 3),
        (Day, 22, 8),
        (Hour, 9, 3),
        (Minute, 35, 5),
        (Second, 45, 15),
        (DayPeriod, 1, 1),
    ] {
        let mut host = Host::at(layout.clone(), Some(start), unit);
        assert!(host.key(KeyName::PageUp));
        assert_eq!(host.number(unit), Some(up), "{unit:?}");
        host.model.set_value(Some(start));
        assert!(host.key(KeyName::PageDown));
        assert_eq!(host.number(unit), Some(down), "{unit:?}");
    }
    // They wrap too.
    let mut host = Host::at(mdy(), Some(date("2026-11-03")), Day);
    host.key(KeyName::PageDown);
    assert_eq!(host.value(), some("2026-11-26"));
}

#[test]
fn home_and_end_go_to_the_segments_first_and_last_number() {
    let mut host = Host::at(mdy(), Some(date("2026-02-10")), Day);
    assert!(host.key(KeyName::End));
    assert!(host.key(KeyName::Home));
    assert_eq!(host.heard(), vec![some("2026-02-28"), some("2026-02-01")]);
    let mut host = Host::at(clock24(), None, Hour);
    host.key(KeyName::End);
    assert_eq!(host.number(Hour), Some(23));
    host.key(KeyName::Home);
    assert_eq!(host.number(Hour), Some(0));
}

#[test]
fn an_empty_date_segment_starts_at_today_whichever_way_it_steps() {
    for key in [
        KeyName::Up,
        KeyName::Down,
        KeyName::PageUp,
        KeyName::PageDown,
    ] {
        let mut host = Host::at(mdy(), None, Year);
        host.today = Some(date("2026-10-31"));
        for unit in [Year, Month, Day] {
            host.focus(Some(unit));
            host.key(key);
        }
        assert_eq!(host.value(), some("2026-10-31"), "{key:?}");
    }
    // No further than the month that's there.
    let mut host = Host::at(mdy(), None, Month);
    host.today = Some(date("2026-10-31"));
    host.type_text("4");
    host.key(KeyName::Up);
    assert_eq!(host.number(Day), Some(30));
}

#[test]
fn any_other_empty_segment_starts_at_its_first_number_up_and_its_last_down() {
    fn starts<V: Value>(layout: &Layout<V>, today: Option<Date>, unit: Unit) -> (u16, u16) {
        let start = |key| {
            let mut host = Host::at(layout.clone(), None, unit);
            host.today = today;
            host.key(key);
            host.number(unit).unwrap()
        };
        (start(KeyName::Up), start(KeyName::Down))
    }
    let today = Some(date("2026-10-31"));
    assert_eq!(starts(&clock24(), today, Hour), (0, 23));
    assert_eq!(starts(&english(), today, Hour), (1, 12));
    assert_eq!(starts(&english(), today, Minute), (0, 59));
    assert_eq!(starts(&english(), today, DayPeriod), (0, 1));
    assert_eq!(starts(&mdy(), None, Year), (1, 9999));
    assert_eq!(starts(&mdy(), None, Month), (1, 12));
    assert_eq!(starts(&mdy(), None, Day), (1, 31));
}

#[test]
fn left_and_right_move_between_segments_and_stop_at_the_ends() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    let mut walk = |key| {
        assert!(host.key(key));
        host.focus.unwrap()
    };
    assert_eq!(walk(KeyName::Left), Month);
    assert_eq!(walk(KeyName::Right), Day);
    assert_eq!(walk(KeyName::Right), Year);
    assert_eq!(walk(KeyName::Right), Year);
    assert_eq!(walk(KeyName::Left), Day);

    host.dir = RightToLeft;
    assert!(host.key(KeyName::Left));
    assert_eq!(host.focus, Some(Year));
    assert!(host.key(KeyName::Right));
    assert_eq!(host.focus, Some(Day));
    assert_eq!(host.heard(), vec![]);
}

#[test]
fn moving_away_settles_the_digits_being_typed() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    host.type_text("1");
    let out = host
        .model
        .on_key(Month, &press(KeyName::Right), LeftToRight, None);
    assert_eq!(out.changed, Some(Some(date("2026-01-02"))));
    assert_eq!(out.focus, Some(Day));
}

#[test]
fn backspace_drops_a_digit_then_empties_then_moves_back() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Year);
    host.type_text("203");
    host.key(KeyName::Backspace);
    assert_eq!(
        (host.text(Year).as_str(), host.number(Year)),
        ("20", Some(20))
    );
    host.type_text("31");
    assert_eq!(host.heard(), vec![some("2031-11-02")]);

    assert!(host.key(KeyName::Backspace));
    assert_eq!((host.text(Year).as_str(), host.focus), ("", Some(Year)));
    assert_eq!(host.heard(), vec![None]);
    assert!(host.model.is_partial());
    assert!(host.key(KeyName::Backspace));
    assert_eq!((host.focus, host.heard()), (Some(Day), vec![]));

    // A single digit typed is the whole segment.
    host.type_text("3");
    host.key(KeyName::Backspace);
    assert_eq!((host.text(Day).as_str(), host.focus), ("", Some(Day)));

    host.focus(Some(Month));
    host.key(KeyName::Backspace);
    assert!(host.key(KeyName::Backspace));
    assert_eq!(host.focus, Some(Month), "there is nothing before it");
    assert!(!host.model.is_partial());
}

#[test]
fn delete_empties_a_segment_and_stays() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Day);
    assert!(host.key(KeyName::Delete));
    assert!(host.key(KeyName::Delete));
    assert_eq!(
        (host.shown().as_str(), host.focus),
        ("11/_/2026", Some(Day))
    );
    assert_eq!(host.heard(), vec![None]);
}

#[test]
fn enter_settles_what_was_typed_and_goes_on_to_the_app() {
    let mut host = Host::at(clock24(), Some(time("09:30")), Minute);
    host.type_text("4");
    assert!(!host.key(KeyName::Enter));
    assert_eq!(host.heard(), vec![some("09:04:00")]);
    assert!(!host.key(KeyName::Enter));
    assert_eq!(host.heard(), vec![]);
}

#[test]
fn other_keys_and_shortcuts_are_not_the_fields() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    for key in [
        KeyName::Escape,
        KeyName::Tab,
        KeyName::Space,
        KeyName::Text("4"),
        KeyName::Shortcut('a'),
        KeyName::F4,
    ] {
        assert!(!host.key(key), "{key:?}");
    }
    let with = |mods| KeyPress {
        mods,
        ..press(KeyName::Up)
    };
    for mods in [
        Mods {
            primary: true,
            ..Mods::NONE
        },
        Mods {
            alt: true,
            ..Mods::NONE
        },
        Mods {
            secondary: true,
            ..Mods::NONE
        },
    ] {
        let out = host.model.on_key(Month, &with(mods), LeftToRight, None);
        assert_eq!(out, Outcome::default(), "{mods:?}");
    }
    let shift = with(Mods {
        shift: true,
        ..Mods::NONE
    });
    let out = host.model.on_key(Month, &shift, LeftToRight, None);
    assert_eq!(out.changed, Some(Some(date("2026-12-02"))));
    assert!(out.handled);
}

// ---- focus ----

#[test]
fn only_the_focused_segment_moves_focus() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Year);
    let out = host.model.typed(Month, "12");
    assert_eq!(out.focus, None);
    assert_eq!(out.changed, Some(Some(date("2026-12-02"))));
    // It settles at once, since no blur will come, and spills into no other segment.
    let out = host.model.typed(Month, "1");
    assert_eq!(out.changed, Some(Some(date("2026-01-02"))));
    let out = host.model.typed(Month, "425");
    assert_eq!(out.changed, Some(Some(date("2026-04-02"))));
    let out = host.model.typed(Month, "/");
    assert_eq!(out, Outcome::default());
    assert!(host.model.segment(Year).unwrap().focused);
    assert!(!host.model.segment(Month).unwrap().focused);
}

#[test]
fn typing_goes_on_where_focus_was_sent_before_the_host_moves_it() {
    let mut model = Segments::new(mdy(), None);
    model.focused(Month);
    assert_eq!(model.typed(Month, "4").focus, Some(Day));
    assert!(model.segment(Day).unwrap().focused);
    // The next digit of the same frame, and only then the renderer's blur and focus.
    assert_eq!(model.typed(Day, "2"), Outcome::default());
    assert_eq!(model.blurred(Month), Outcome::default());
    model.focused(Day);
    assert_eq!(model.segment(Day).unwrap().text, "2");
    assert_eq!(model.typed(Day, "5").focus, Some(Year));
    assert_eq!(model.segment(Day).unwrap().text, "25");
    assert_eq!(model.blurred(Year).focus, None);
    assert!(!model.segment(Year).unwrap().focused);
}

#[test]
fn typing_in_another_segment_settles_the_one_before() {
    let mut model = Segments::new(clock24(), Some(time("09:30")));
    model.focused(Minute);
    assert_eq!(model.typed(Minute, "1").changed, None);
    let out = model.typed(Hour, "2");
    assert_eq!(out.changed, Some(Some(time("02:01"))), "and not 12:01");
}

// ---- whole-text replacement and assistive technology ----

#[test]
fn replaced_text_starts_the_segment_over() {
    let mut host = Host::at(clock24(), Some(time("09:30")), Minute);
    host.type_text("4");
    assert_eq!(host.model.replaced(Minute, "4"), Outcome::default());
    assert_eq!(host.model.replaced(Minute, "2"), Outcome::default());
    assert_eq!(host.text(Minute), "2");
    // A soft keyboard deleted the 0 of 30, and the 3 waits for its next digit.
    host.model.set_value(Some(time("09:30")));
    assert_eq!(host.model.replaced(Minute, "3"), Outcome::default());
    host.type_text("5");
    assert_eq!(host.heard(), vec![some("09:35:00")]);

    let out = host.model.replaced(Minute, "２０");
    assert_eq!(out.changed, Some(Some(time("09:20"))));
    assert_eq!(host.model.replaced(Minute, "x"), Outcome::default());
    assert_eq!(host.model.replaced(Minute, "").changed, Some(None));

    // Without focus, as an assistive technology may set it, it settles.
    let mut model = Segments::new(english(), Some(time("09:30")));
    assert_eq!(
        model.replaced(Minute, "4").changed,
        Some(Some(time("09:04")))
    );
    assert_eq!(
        model.replaced(DayPeriod, "PM").changed,
        Some(Some(time("21:04")))
    );
    assert_eq!(
        model.replaced(DayPeriod, "a.m.").changed,
        Some(Some(time("09:04")))
    );
    assert_eq!(model.replaced(DayPeriod, "").changed, Some(None));
    let mut model = Segments::new(korean(), Some(time("09:30")));
    assert_eq!(
        model.replaced(DayPeriod, "오후").changed,
        Some(Some(time("21:30")))
    );
}

#[test]
fn replaced_text_runs_on_into_the_next_segments() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    let out = host.model.replaced(Month, "12/25/2027");
    host.carry_out(out);
    assert_eq!(host.heard(), vec![some("2027-12-25")]);
    assert_eq!(host.focus, Some(Year));
}

#[test]
fn assistive_technology_steps_and_sets_a_segment_without_moving_focus() {
    let mut model = Segments::new(mdy(), Some(date("2026-11-02")));
    let out = model.stepped(Day, 3, None);
    assert_eq!(out.changed, Some(Some(date("2026-11-05"))));
    assert_eq!(out.focus, None);
    assert_eq!(model.stepped(Day, 0, None), Outcome::default());
    let out = model.stepped(Day, -65, None);
    assert_eq!(
        out.changed,
        Some(Some(date("2026-11-30"))),
        "two rounds and 5"
    );
    assert!(model.stepped(Year, i32::MIN, None).changed.is_some());

    let mut model = Segments::new(mdy(), Some(date("2026-11-02")));
    let mut set = |number| model.set_number(Month, number).changed;
    assert_eq!(set(3.0), Some(Some(date("2026-03-02"))));
    assert_eq!(set(3.4), None);
    assert_eq!(set(f64::NAN), None);
    assert_eq!(set(f64::INFINITY), Some(Some(date("2026-12-02"))));
    assert_eq!(set(-4.0), Some(Some(date("2026-01-02"))));
}

#[test]
fn a_unit_the_layout_leaves_out_takes_nothing() {
    let mut model = Segments::new(mdy(), Some(date("2026-11-02")));
    model.focused(Hour);
    assert_eq!(model.typed(Hour, "4"), Outcome::default());
    assert_eq!(model.replaced(Hour, "4"), Outcome::default());
    assert_eq!(model.stepped(Hour, 1, None), Outcome::default());
    assert_eq!(model.set_number(Hour, 4.0), Outcome::default());
    let up = model.on_key(Hour, &press(KeyName::Up), LeftToRight, None);
    assert_eq!(up, Outcome::default());
}

// ---- paste ----

fn pasted<V: Value>(layout: Layout<V>, text: &str, today: Option<&str>) -> Option<String> {
    let mut model = Segments::new(layout, None);
    let out = model.pasted(text, today.map(date));
    assert_eq!((out.focus, out.handled), (None, false));
    assert_eq!(out.changed.is_some(), model.value().is_some());
    out.changed.flatten().map(|value| value.to_string())
}

#[test]
fn a_pasted_date_reads_as_iso_then_in_the_layouts_order() {
    let today = Some("2026-06-01");
    for (text, read) in [
        ("2026-07-14", Some("2026-07-14")),
        (" 2026-07-14\n", Some("2026-07-14")),
        ("2026-07-14T09:30", Some("2026-07-14")),
        ("12/05/2026", Some("2026-12-05")),
        ("12.5.26", Some("2026-12-05")),
        ("12/05", Some("2026-12-05")),
        ("１２／０５／２０２６", Some("2026-12-05")),
        ("25/12/2026", None),
        ("2026-02-30", None),
        ("next week", None),
        ("", None),
    ] {
        assert_eq!(pasted(mdy(), text, today).as_deref(), read, "{text:?}");
    }
    assert_eq!(pasted(dmy(), "12/05/2026", today), some("2026-05-12"));
    // No numeric order reads a year, day, month layout, and ISO always does.
    let odd = custom::<Date>(&[Year, Day, Month], Clock::TwentyFour).unwrap();
    assert_eq!(pasted(odd.clone(), "2026/05/12", today), None);
    assert_eq!(pasted(odd, "2026-05-12", today), some("2026-05-12"));
}

#[test]
fn without_today_a_pasted_year_must_be_whole_or_lean_on_the_value() {
    assert_eq!(pasted(mdy(), "12/05/2026", None), some("2026-12-05"));
    assert_eq!(pasted(mdy(), "12052026", None), some("2026-12-05"));
    for text in ["12/05", "12/05/26", "12/05/04", "120526", "2/29"] {
        assert_eq!(pasted(mdy(), text, None), None, "{text}");
    }
    let mut model = Segments::new(mdy(), Some(date("1980-01-01")));
    let out = model.pasted("12/05", None);
    assert_eq!(out.changed, Some(Some(date("1980-12-05"))));
    let out = model.pasted("12/05/99", None);
    assert_eq!(out.changed, Some(Some(date("1999-12-05"))));
    let out = model.pasted("12/05/26", Some(date("2026-06-01")));
    assert_eq!(out.changed, Some(Some(date("2026-12-05"))));
}

#[test]
fn a_pasted_time_reads_as_iso_only_and_is_cut_to_the_layout() {
    for (text, read) in [
        ("14:30", Some("14:30:00")),
        ("14:30:15", Some("14:30:00")),
        ("１４：３０", Some("14:30:00")),
        ("2026-07-14T09:30", Some("09:30:00")),
        ("2:45 PM", None),
        ("24:00", None),
        ("2026-07-14", None),
        ("12/05/2026", None),
    ] {
        let today = Some("2026-06-01");
        assert_eq!(pasted(english(), text, today).as_deref(), read, "{text:?}");
    }
}

#[test]
fn a_pasted_date_alone_is_midnight_in_a_field_with_a_time() {
    let both = || Layout::date_time(mdy(), ", ", clock24());
    for (text, read) in [
        ("2026-07-14T09:30", Some("2026-07-14T09:30:00")),
        ("2026-07-14", Some("2026-07-14T00:00:00")),
        ("07/14/2026", Some("2026-07-14T00:00:00")),
        ("09:30", None),
    ] {
        assert_eq!(pasted(both(), text, None).as_deref(), read, "{text:?}");
    }
}

#[test]
fn a_pasted_time_never_reads_as_a_date() {
    let today = Some(date("2028-07-14"));
    for text in [
        "12:30",
        "9:30",
        "１２：３０",
        "02:45:00",
        "02:45:00.250",
        "2:45 PM",
        "12:05:2026",
    ] {
        for today in [None, today] {
            let filled = date_time("2027-01-02T09:30");
            let both = Layout::date_time(mdy(), " ", clock24());
            let mut model = Segments::new(both, Some(filled));
            assert_eq!(model.pasted(text, today), Outcome::default(), "{text}");
            assert_eq!(model.value(), Some(filled));
            let mut model = Segments::new(mdy(), Some(filled.date));
            assert_eq!(model.pasted(text, today), Outcome::default(), "{text}");
            assert_eq!(model.value(), Some(filled.date));
        }
    }
}

#[test]
fn paste_replaces_what_is_being_typed_and_unreadable_text_changes_nothing() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    host.type_text("1");
    assert_eq!(host.model.pasted("soon", None), Outcome::default());
    assert_eq!(host.shown(), "1/02/2026");
    // The value it already has: nothing to report, and the typed digit goes.
    assert_eq!(host.model.pasted("2026-11-02", None), Outcome::default());
    assert_eq!(host.shown(), "11/02/2026");
}

// ---- value, bounds, disabled and read-only ----

#[test]
fn a_value_out_of_bounds_or_unavailable_is_kept_and_has_a_problem() {
    let mut host = Host::at(mdy(), Some(date("2026-11-04")), Day);
    let bounds = (Some(date("2026-11-05")), Some(date("2026-11-07")));
    host.model.set_bounds(bounds.0, bounds.1);
    host.model
        .set_unavailable(vec![Matcher::On(date("2026-11-06"))]);
    for problem in [
        Some(Problem::BeforeMin),
        None,
        Some(Problem::Unavailable),
        None,
        Some(Problem::AfterMax),
    ] {
        assert_eq!(host.model.problem(), problem, "{}", host.shown());
        host.key(KeyName::Up);
    }
    assert_eq!(host.value(), some("2026-11-09"));
    host.model.set_bounds(None, None);
    assert_eq!(host.model.problem(), None);
    host.key(KeyName::Delete);
    host.model.set_bounds(bounds.0, bounds.1);
    assert_eq!(host.model.problem(), None, "there is no value");

    let mut clock = Segments::new(clock24(), Some(time("18:00")));
    clock.set_bounds(None, Some(time("17:30")));
    assert_eq!(clock.problem(), Some(Problem::AfterMax));
    assert_eq!(clock.value(), Some(time("18:00")));

    let both = Layout::date_time(mdy(), " ", clock24());
    let mut both = Segments::new(both, Some(date_time("2026-11-06T09:30")));
    both.set_unavailable(vec![Matcher::On(date("2026-11-06"))]);
    assert_eq!(both.problem(), Some(Problem::Unavailable));
    both.set_bounds(None, Some(date_time("2026-11-06T09:29")));
    assert_eq!(both.problem(), Some(Problem::AfterMax));
}

#[test]
fn the_app_sets_the_value_cut_to_the_layout() {
    let mut host = Host::at(english(), Some(time("14:30:15")), Minute);
    assert_eq!(host.value(), some("14:30:00"));
    host.type_text("4");
    host.model.set_value(Some(time("09:10:59")));
    assert_eq!(
        (host.shown().as_str(), host.value()),
        ("09:10 AM", some("09:10:00"))
    );
    host.model.set_value(None);
    assert_eq!((host.shown().as_str(), host.value()), ("_:_ _", None));
    host.focus(None);
    assert_eq!(host.heard(), vec![]);
}

#[test]
fn a_new_layout_keeps_the_value_and_empties_a_part_of_one() {
    let mut host = Host::at(english(), Some(time("14:30")), Minute);
    host.type_text("4");
    host.model.set_layout(clock24());
    assert_eq!(
        (host.shown().as_str(), host.value()),
        ("14:30", some("14:30:00"))
    );
    host.model.set_layout(korean());
    assert_eq!(host.shown(), "오후 02:30");
    let hour = Layout::time(Clock::TwentyFour, Precision::Hour);
    host.model.set_layout(hour);
    assert_eq!(
        (host.shown().as_str(), host.value()),
        ("14", some("14:00:00"))
    );

    let mut host = Host::at(mdy(), None, Month);
    host.type_text("12");
    host.model.set_layout(dmy());
    assert_eq!(host.shown(), "_._._");
    assert!(!host.model.is_partial());
}

#[test]
fn a_read_only_field_takes_focus_and_moves_it_but_keeps_its_value() {
    let mut host = Host::at(mdy(), Some(date("2026-11-02")), Month);
    host.model.set_read_only(true);
    assert!(host.model.read_only());
    host.type_text("4/");
    for key in [
        KeyName::Up,
        KeyName::PageDown,
        KeyName::Home,
        KeyName::End,
        KeyName::Delete,
        KeyName::Backspace,
    ] {
        assert!(host.key(key), "{key:?} is still the field's");
    }
    assert_eq!(host.model.pasted("2027-01-01", None), Outcome::default());
    assert_eq!(host.model.replaced(Month, "4"), Outcome::default());
    assert_eq!(host.model.set_number(Month, 4.0), Outcome::default());
    assert_eq!(
        (host.shown().as_str(), host.heard()),
        ("11/02/2026", vec![])
    );
    assert_eq!(host.focus, Some(Month));
    assert!(host.key(KeyName::Right));
    assert_eq!(host.focus, Some(Day));

    host.model.set_read_only(false);
    host.key(KeyName::Up);
    assert_eq!(host.heard(), vec![some("2026-11-03")]);
}

#[test]
fn a_disabled_field_takes_nothing_and_settles_first() {
    let mut host = Host::at(clock24(), Some(time("09:30")), Minute);
    host.type_text("4");
    let out = host.model.set_disabled(true);
    assert_eq!(out.changed, Some(Some(time("09:04"))));
    assert!(host.model.disabled());
    assert_eq!(host.model.set_disabled(true), Outcome::default());
    host.type_text("5");
    for key in [
        KeyName::Up,
        KeyName::Left,
        KeyName::Backspace,
        KeyName::Enter,
    ] {
        assert!(!host.key(key), "{key:?}");
    }
    assert_eq!(host.model.pasted("10:00", None), Outcome::default());
    assert_eq!((host.value(), host.heard()), (some("09:04:00"), vec![]));

    assert_eq!(host.model.set_disabled(false), Outcome::default());
    host.key(KeyName::Up);
    assert_eq!(host.heard(), vec![some("09:05:00")]);
}

// ---- any sequence of inputs ----

/// A small repeatable generator, so a failing seed runs again.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// The value the segments spell, or `None` with one of them empty, read from what they say and
/// none of the library's calendar or clock.
fn spelled<V: Value>(model: &Segments<V>) -> Option<String> {
    let units = || ALL.into_iter().filter_map(|unit| model.segment(unit));
    if units().any(|segment| segment.number.is_none()) {
        return None;
    }
    let number = |unit| {
        let segment = model.segment(unit)?;
        segment.number
    };
    let date = number(Year).map(|year| {
        let (month, day) = (number(Month).unwrap(), number(Day).unwrap());
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let last = match month {
            2 => 28 + u16::from(leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        assert!((1..=last).contains(&day), "{year}-{month}-{day}");
        format!("{year:04}-{month:02}-{day:02}")
    });
    let time = number(Hour).map(|hour| {
        let hour = match number(DayPeriod) {
            Some(0) if hour == 12 => 0,
            Some(1) if hour < 12 => hour + 12,
            _ => hour,
        };
        let (minute, second) = (number(Minute).unwrap_or(0), number(Second).unwrap_or(0));
        format!("{hour:02}:{minute:02}:{second:02}")
    });
    let halves: Vec<String> = date.into_iter().chain(time).collect();
    Some(halves.join("T"))
}

fn any_inputs_make_a_real_value_or_none<V: Value>(layout: Layout<V>, paste: &[&str]) {
    const TYPED: [&str; 16] = [
        "0", "1", "2", "3", "5", "9", "29", "31", "2028", "2027", "/", "a", "p", "x", "12/25", "",
    ];
    const KEYS: [KeyName<'static>; 11] = [
        KeyName::Up,
        KeyName::Down,
        KeyName::PageUp,
        KeyName::PageDown,
        KeyName::Home,
        KeyName::End,
        KeyName::Left,
        KeyName::Right,
        KeyName::Backspace,
        KeyName::Delete,
        KeyName::Enter,
    ];
    let units: Vec<Unit> = {
        let model = Segments::new(layout.clone(), None);
        let shown = |unit: &Unit| model.segment(*unit).is_some();
        ALL.into_iter().filter(shown).collect()
    };
    let mut filled = 0;
    for seed in 1..=400_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut host = Host::at(layout.clone(), None, units[0]);
        host.today = [None, Some(date("2026-10-31"))][random.below(2)];
        let mut log = Vec::new();
        for _ in 0..60 {
            let unit = random.pick(&units);
            match random.below(12) {
                0..=4 => {
                    let text = random.pick(&TYPED);
                    log.push(format!("type {text}"));
                    host.commit(text);
                }
                5..=7 => {
                    let key = random.pick(&KEYS);
                    log.push(format!("{key:?}"));
                    host.key(key);
                }
                8 => {
                    log.push(format!("focus {unit:?}"));
                    host.focus(Some(unit));
                }
                9 => {
                    let text = random.pick(&TYPED);
                    log.push(format!("replace {unit:?} {text}"));
                    let out = host.model.replaced(unit, text);
                    host.carry_out(out);
                }
                10 => {
                    log.push(format!("set {unit:?}"));
                    let out = host.model.set_number(unit, random.below(70) as f64);
                    host.carry_out(out);
                }
                _ => {
                    let text = random.pick(paste);
                    log.push(format!("paste {text}"));
                    let out = host.model.pasted(text, host.today);
                    host.carry_out(out);
                }
            }
            // The model and the host agree on focus, and what was reported last is the value.
            for &unit in &units {
                let segment = host.model.segment(unit).unwrap();
                assert_eq!(segment.focused, host.focus == Some(unit), "{log:?}");
                let ranged = |n| (segment.min..=segment.max).contains(&n);
                assert!(segment.number.is_none_or(ranged), "{segment:?} {log:?}");
            }
            let reported = host.heard.last().cloned().flatten();
            assert_eq!(reported, host.value(), "{log:?}");
        }
        host.focus(None);
        assert_eq!(host.value(), spelled(&host.model), "{log:?}");
        filled += usize::from(host.value().is_some());
        for pair in host.heard.windows(2) {
            assert_ne!(pair[0], pair[1], "reported twice: {log:?}");
        }
    }
    // Both outcomes came up, so neither half of the rule was checked against nothing.
    assert!((40..360).contains(&filled), "{filled} of 400 ended filled");
}

#[test]
fn any_inputs_to_a_date_make_a_real_one_or_none() {
    let paste = ["2028-02-29", "2/29", "12/31/99", "soon"];
    any_inputs_make_a_real_value_or_none(mdy(), &paste);
    any_inputs_make_a_real_value_or_none(dmy(), &paste);
}

#[test]
fn any_inputs_to_a_time_make_a_real_one_or_none() {
    let paste = ["00:00", "12:00", "23:59:59", "soon"];
    any_inputs_make_a_real_value_or_none(korean(), &paste);
    let seconds = Layout::time(Clock::TwentyFour, Precision::Second);
    any_inputs_make_a_real_value_or_none(seconds, &paste);
}

#[test]
fn any_inputs_to_a_date_and_time_make_a_real_one_or_none() {
    let layout = Layout::date_time(mdy(), ", ", english());
    let paste = ["2028-02-29T12:30", "2028-02-29", "soon"];
    any_inputs_make_a_real_value_or_none(layout, &paste);
}
