use rune::{
    ClipboardContent, Color, Cx, El, Env, Key, KeyEvent, Runtime, TextEdit, TextStyle, Tx, col, el,
    row, text as label, text_input,
};
use rune_ui_behaviors::testing::{
    ExpectedSegment, ExpectedSegmentKind, Pattern, PatternError, SegmentsInputPattern,
    check_pattern,
};
use rune_ui_behaviors::{Layer, SegmentsInput, SegmentsInputState, Window, lens, window};
use ui_behaviors::date::{Date, FieldOrder};
use ui_behaviors::segments::{
    Clock, Layout, Outcome, Part, Precision, Segment, Segments, Unit, Value,
};
use ui_behaviors::time::{DateTime, Time};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Overlays};

/// One way the field in [`by_hand`] goes wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NegativeControl {
    /// The text between segments is read.
    LiteralRead,
    /// An empty segment still has a number.
    NumberKept,
    /// Left and Right go the same way right to left.
    ArrowsNotSwapped,
    /// Up stays at the largest number.
    UpClamps,
    /// Focus stays once no other digit could follow.
    NoMove,
    /// A separator always goes to the next segment.
    SeparatorSkips,
    /// The whole segment is selected, so Rune hears no edit when the same digit is typed.
    WholeSelected,
    /// Backspace in an empty segment goes nowhere.
    BackspaceStays,
    /// A read-only segment still steps.
    ReadOnlySteps,
    /// A day says it goes to 31 in every month.
    DayTakes31,
}

/// Which field a test checks.
#[derive(Clone, Copy, PartialEq)]
enum Built {
    /// By the adapter.
    Adapter,
    /// By [`by_hand`], right without a control.
    ByHand(Option<NegativeControl>),
}

struct App<V: Value> {
    overlays: Overlays,
    input: SegmentsInputState<V>,
    model: Segments<V>,
    editors: [TextEdit; 7],
    built: Built,
    rtl: bool,
}

impl<V: Value> App<V> {
    fn model(&self) -> &Segments<V> {
        match self.built {
            Built::Adapter => self.input.model(),
            Built::ByHand(_) => &self.model,
        }
    }

    fn breaks(&self, control: NegativeControl) -> bool {
        self.built == Built::ByHand(Some(control))
    }

    fn write(&mut self) {
        for unit in UNITS {
            let shown = self.model.segment(unit).map_or(String::new(), |s| s.text);
            if self.editors[unit as usize].text != shown {
                self.editors[unit as usize].replace_text(shown);
            }
        }
    }

    fn carry(&mut self, out: Outcome<V>, tx: &mut Tx) -> bool {
        self.write();
        if let Some(unit) = out.focus {
            tx.focus(key_of(unit), true);
        }
        out.handled
    }
}

const UNITS: [Unit; 7] = [
    Unit::Year,
    Unit::Month,
    Unit::Day,
    Unit::Hour,
    Unit::Minute,
    Unit::Second,
    Unit::DayPeriod,
];

fn key_of(unit: Unit) -> String {
    let name = match unit {
        Unit::DayPeriod => "day-period".to_owned(),
        unit => format!("{unit:?}").to_lowercase(),
    };
    format!("input/{name}")
}

fn window<V: Value>() -> Window<App<V>> {
    window!(App<V> => overlays)
}

fn adapter<V: Value>() -> SegmentsInput<App<V>, V> {
    SegmentsInput::new("input", lens!(App<V> => input))
        .label("When")
        .segment(|_, _, field| field.size(40.0, 24.0))
}

/// The same field built from Rune's own elements over the same core, for a control to break:
/// the adapter sets its own handlers last, so nothing an app does breaks it this way.
fn by_hand<V: Value>(s: &App<V>) -> El {
    let parts: Vec<El> = s
        .model
        .layout()
        .parts()
        .iter()
        .map(|part| match part {
            Part::Unit(unit) => segment_by_hand(s, s.model.segment(*unit).expect("a segment")),
            Part::Literal(literal) => match s.breaks(NegativeControl::LiteralRead) {
                true => label(literal.as_str()).key("literal"),
                false => label(literal.as_str()).a11y_hidden(),
            },
        })
        .collect();
    let dir = match s.rtl {
        true => rune::Direction::Rtl,
        false => rune::Direction::Ltr,
    };
    row()
        .key("input")
        .role("group")
        .label("When")
        .dir(dir)
        .children(parts)
}

fn segment_by_hand<V: Value>(s: &App<V>, segment: Segment) -> El {
    use NegativeControl as Control;
    let unit = segment.unit;
    let at = unit as usize;
    let number = match segment.number {
        None if s.breaks(Control::NumberKept) => f64::from(segment.min),
        number => number.map_or(f64::NAN, f64::from),
    };
    let max = match unit {
        Unit::Day if s.breaks(Control::DayTakes31) => 31,
        _ => segment.max,
    };
    let name = key_of(unit);
    let field = text_input(&s.editors[at], TextStyle::new(14.0, 400.0))
        .single_line()
        .placeholder("––", Color::BLACK)
        .size(40.0, 24.0)
        .key(name.clone())
        .role("spinbutton")
        .label(words(unit))
        .range_value(number, segment.min.into(), max.into())
        .read_only(s.model.read_only() || s.breaks(Control::ReadOnlySteps))
        .on_edit(move |s: &mut App<V>| &mut s.editors[at])
        .on_input_change(move |s: &mut App<V>, tx: &mut Tx| {
            let shown = s.model.segment(unit).map_or(String::new(), |s| s.text);
            let edited = s.editors[at].text.clone();
            let typed = edited.strip_prefix(&shown).unwrap_or(&edited);
            let separator = typed.starts_with(['/', ':']);
            let mut out = s.model.typed(unit, typed);
            if s.breaks(Control::SeparatorSkips) && separator && out.focus.is_none() {
                out = s
                    .model
                    .on_key(unit, &press(KeyName::Right), LEFT_TO_RIGHT, None);
            }
            if s.breaks(Control::NoMove) && !separator && out.focus.is_some() {
                out.focus = None;
                s.model.focused(unit);
            }
            s.carry(out, tx);
            if s.breaks(Control::WholeSelected) {
                select_all(&mut s.editors[at]);
            }
        })
        .on_input_selection(move |s: &mut App<V>, _: &mut Tx| {
            let end = s.editors[at].text.len();
            match s.breaks(Control::WholeSelected) {
                true => select_all(&mut s.editors[at]),
                false => s.editors[at].set_caret(end),
            }
        })
        .on_input_paste(
            move |s: &mut App<V>, content: &ClipboardContent, tx: &mut Tx| {
                let out = s.model.pasted(content.text(), None);
                s.carry(out, tx);
                true
            },
        )
        .on_input_key(move |s: &mut App<V>, ev: &KeyEvent, tx: &mut Tx| {
            let key = match &ev.key {
                Key::Up => KeyName::Up,
                Key::Down => KeyName::Down,
                Key::Left => KeyName::Left,
                Key::Right => KeyName::Right,
                Key::Home => KeyName::Home,
                Key::End => KeyName::End,
                Key::Backspace => KeyName::Backspace,
                Key::Delete => KeyName::Delete,
                _ => return false,
            };
            let segment = s.model.segment(unit).expect("a segment");
            let stays = match key {
                KeyName::Up => s.breaks(Control::UpClamps) && segment.number == Some(segment.max),
                KeyName::Backspace => s.breaks(Control::BackspaceStays) && segment.text.is_empty(),
                _ => false,
            };
            if stays {
                return true;
            }
            let dir = match s.rtl && !s.breaks(Control::ArrowsNotSwapped) {
                true => LayoutDirection::RightToLeft,
                false => LEFT_TO_RIGHT,
            };
            let out = s.model.on_key(unit, &press(key), dir, None);
            s.carry(out, tx)
        })
        .on_focus_change(move |s: &mut App<V>, focused, tx: &mut Tx| {
            if focused {
                s.model.focused(unit);
                if s.breaks(Control::WholeSelected) {
                    select_all(&mut s.editors[at]);
                }
                return;
            }
            let out = s.model.blurred(unit);
            s.carry(out, tx);
        });
    match segment.text.is_empty() {
        true => field.description("Empty"),
        false => field,
    }
}

fn select_all(editor: &mut TextEdit) {
    editor.set_selection(0, editor.text.len());
}

const LEFT_TO_RIGHT: LayoutDirection = LayoutDirection::LeftToRight;

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    KeyPress {
        key,
        mods: ui_behaviors::Mods::NONE,
        repeat: false,
        now: 0.0,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(40.0, 20.0)
}

fn view<V: Value>(s: &App<V>, cx: &mut Cx<App<V>>) -> El {
    let layer = Layer::new(window(), s).rtl(s.rtl);
    let input = match s.built {
        Built::Adapter => adapter().view(s, cx, &layer),
        Built::ByHand(_) => by_hand(s),
    };
    let value = s.model().value().map_or(String::new(), |v| v.to_string());
    let page = col()
        .size(400.0, 200.0)
        .child(stop("before"))
        .child(input)
        .child(stop("after"))
        .child(
            el().key("value")
                .role("status")
                .label(value)
                .size(80.0, 20.0),
        );
    layer.mount(page).unwrap_or_else(|_| el())
}

fn words(unit: Unit) -> &'static str {
    match unit {
        Unit::Year => "year",
        Unit::Month => "month",
        Unit::Day => "day",
        Unit::Hour => "hour",
        Unit::Minute => "minute",
        Unit::Second => "second",
        Unit::DayPeriod => "AM/PM",
    }
}

/// What a test describes to the checker, by its own words for a date and a time.
#[derive(Clone, Copy)]
struct Described {
    segments: &'static [(Unit, u16, u16, &'static str)],
    names: [&'static str; 2],
    separator: char,
    rtl: bool,
    disabled: bool,
    read_only: bool,
}

const MONTH_FIRST: Described = Described {
    segments: &[
        (Unit::Month, 1, 12, ""),
        (Unit::Day, 1, 31, ""),
        (Unit::Year, 1, 9999, ""),
    ],
    names: ["AM", "PM"],
    separator: '/',
    rtl: false,
    disabled: false,
    read_only: false,
};

fn pattern(d: &Described) -> Pattern {
    let segment = |&(unit, min, max, text): &(Unit, u16, u16, &str)| ExpectedSegment {
        key: key_of(unit),
        name: words(unit).into(),
        kind: match unit {
            Unit::Year => ExpectedSegmentKind::Year,
            Unit::Month => ExpectedSegmentKind::Month,
            Unit::Day => ExpectedSegmentKind::Day,
            Unit::DayPeriod => ExpectedSegmentKind::DayPeriod {
                am: d.names[0].into(),
                pm: d.names[1].into(),
            },
            _ => ExpectedSegmentKind::Number,
        },
        min,
        max,
        text: text.into(),
    };
    Pattern::SegmentsInput(Box::new(SegmentsInputPattern {
        group_key: "input".into(),
        name: "When".into(),
        segments: d.segments.iter().map(segment).collect(),
        empty: "Empty".into(),
        separator: d.separator,
        before_key: "before".into(),
        after_key: "after".into(),
        direction: match d.rtl {
            true => LayoutDirection::RightToLeft,
            false => LEFT_TO_RIGHT,
        },
        disabled: d.disabled,
        read_only: d.read_only,
        value_key: "value".into(),
    }))
}

fn run<V: Value>(
    d: &Described,
    layout: Layout<V>,
    value: Option<V>,
    built: Built,
) -> Runtime<App<V>> {
    let mut model = Segments::new(layout, value);
    let steps = built == Built::ByHand(Some(NegativeControl::ReadOnlySteps));
    model.set_read_only(d.read_only && !steps);
    let _ = model.set_disabled(d.disabled);
    let mut app = App {
        overlays: Overlays::new(),
        input: SegmentsInputState::new(model.clone()),
        model,
        editors: Default::default(),
        built,
        rtl: d.rtl,
    };
    app.write();
    let mut rt = Runtime::new(app, view, (400.0, 200.0), Env::default());
    rt.poll = Some(|s: &mut App<V>, now, tx| window().poll(s, now, tx));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn passes<V: Value>(d: &Described, layout: Layout<V>, value: Option<V>, built: Built) {
    let mut rt = run(d, layout, value, built);
    match check_pattern(&mut rt, pattern(d)) {
        Ok(report) => {
            let least = if d.disabled { 20 } else { 100 };
            assert!(report.assertions > least, "{}", report.assertions);
        }
        other => panic!("{other:?}"),
    }
}

fn fails_at(d: &Described, control: NegativeControl, step: &str) {
    let layout = Layout::date(FieldOrder::Mdy, "/");
    let value = Date::new(2026, 12, 25).filter(|_| !d.segments[0].3.is_empty());
    let mut rt = run(d, layout, value, Built::ByHand(Some(control)));
    match check_pattern(&mut rt, pattern(d)) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("{control:?} passed: {other:?}"),
    }
}

fn twelve(am: &str, pm: &str) -> Clock {
    Clock::Twelve {
        am: am.into(),
        pm: pm.into(),
    }
}

const CHRISTMAS: Described = Described {
    segments: &[
        (Unit::Month, 1, 12, "12"),
        (Unit::Day, 1, 31, "25"),
        (Unit::Year, 1, 9999, "2026"),
    ],
    ..MONTH_FIRST
};

fn christmas() -> Option<Date> {
    Date::new(2026, 12, 25)
}

#[test]
fn a_date_month_first_and_empty() {
    let layout = || Layout::date(FieldOrder::Mdy, "/");
    passes(&MONTH_FIRST, layout(), None, Built::Adapter);
    passes(&MONTH_FIRST, layout(), None, Built::ByHand(None));
}

#[test]
fn a_date_day_first_in_a_month_of_30_days() {
    let d = Described {
        segments: &[
            (Unit::Day, 1, 31, "30"),
            (Unit::Month, 1, 12, "04"),
            (Unit::Year, 1, 9999, "2026"),
        ],
        separator: '.',
        ..MONTH_FIRST
    };
    let layout = Layout::date(FieldOrder::Dmy, ".");
    passes(&d, layout, Date::new(2026, 4, 30), Built::Adapter);
}

#[test]
fn a_date_and_time_with_seconds() {
    let d = Described {
        segments: &[
            (Unit::Year, 1, 9999, "2026"),
            (Unit::Month, 1, 12, "12"),
            (Unit::Day, 1, 31, "25"),
            (Unit::Hour, 0, 23, "14"),
            (Unit::Minute, 0, 59, "30"),
            (Unit::Second, 0, 59, "05"),
        ],
        separator: ':',
        ..MONTH_FIRST
    };
    let layout = Layout::date_time(
        Layout::date(FieldOrder::Ymd, "-"),
        " ",
        Layout::time(Clock::TwentyFour, Precision::Second),
    );
    let value = DateTime::parse_iso("2026-12-25T14:30:05");
    assert!(value.is_some());
    passes(&d, layout, value, Built::Adapter);
}

#[test]
fn a_date_right_to_left() {
    let d = Described {
        rtl: true,
        ..CHRISTMAS
    };
    let layout = || Layout::date(FieldOrder::Mdy, "/");
    passes(&d, layout(), christmas(), Built::Adapter);
    passes(&d, layout(), christmas(), Built::ByHand(None));
}

#[test]
fn a_time_on_a_12_hour_clock() {
    let d = Described {
        segments: &[
            (Unit::Hour, 1, 12, ""),
            (Unit::Minute, 0, 59, ""),
            (Unit::DayPeriod, 0, 1, ""),
        ],
        separator: ':',
        ..MONTH_FIRST
    };
    let layout = Layout::time(twelve("AM", "PM"), Precision::Minute);
    passes(&d, layout, None, Built::Adapter);
}

#[test]
fn a_time_with_korean_am_and_pm_first() {
    let d = Described {
        segments: &[
            (Unit::DayPeriod, 0, 1, "오후"),
            (Unit::Hour, 1, 12, "02"),
            (Unit::Minute, 0, 59, "30"),
        ],
        names: ["오전", "오후"],
        separator: ':',
        ..MONTH_FIRST
    };
    let parts = vec![
        Part::Unit(Unit::DayPeriod),
        Part::Literal(" ".into()),
        Part::Unit(Unit::Hour),
        Part::Literal(":".into()),
        Part::Unit(Unit::Minute),
    ];
    let layout = Layout::custom(parts, twelve("오전", "오후")).expect("a layout");
    passes(&d, layout, Time::new(14, 30, 0), Built::Adapter);
}

#[test]
fn a_read_only_date_takes_focus_and_the_arrows_only() {
    let d = Described {
        read_only: true,
        ..CHRISTMAS
    };
    let layout = || Layout::date(FieldOrder::Mdy, "/");
    passes(&d, layout(), christmas(), Built::Adapter);
    passes(&d, layout(), christmas(), Built::ByHand(None));
}

#[test]
fn a_disabled_date_takes_nothing_and_leaves_tab() {
    let d = Described {
        disabled: true,
        ..CHRISTMAS
    };
    let layout = Layout::date(FieldOrder::Mdy, "/");
    passes(&d, layout, christmas(), Built::Adapter);
}

#[test]
fn text_between_segments_that_is_read_fails() {
    let step = "start: the group holds its segments in order and no other node";
    fails_at(&MONTH_FIRST, NegativeControl::LiteralRead, step);
}

#[test]
fn a_number_kept_by_an_empty_segment_fails() {
    let step = "start: month's number, smallest and largest";
    fails_at(&MONTH_FIRST, NegativeControl::NumberKept, step);
    let step = "Backspace empties a segment: day's number, smallest and largest";
    fails_at(&CHRISTMAS, NegativeControl::NumberKept, step);
}

#[test]
fn arrows_not_swapped_right_to_left_fail() {
    let d = Described {
        rtl: true,
        ..CHRISTMAS
    };
    let step = "Right stays on the first segment: focus";
    fails_at(&d, NegativeControl::ArrowsNotSwapped, step);
}

#[test]
fn up_that_clamps_fails() {
    let step = "Up from the largest goes to the smallest in month";
    fails_at(&CHRISTMAS, NegativeControl::UpClamps, step);
}

#[test]
fn focus_that_stays_after_the_last_digit_fails() {
    let step = "1 typed twice in month is 11: focus";
    fails_at(&CHRISTMAS, NegativeControl::NoMove, step);
}

#[test]
fn a_separator_that_skips_a_segment_fails() {
    let step = "the separator after month stays in the segment it moved to: focus";
    fails_at(&CHRISTMAS, NegativeControl::SeparatorSkips, step);
}

#[test]
fn a_segment_selected_whole_loses_the_same_digit_and_fails() {
    let step = "1 typed twice in month is 11: month's role, name and text";
    fails_at(&CHRISTMAS, NegativeControl::WholeSelected, step);
}

#[test]
fn backspace_that_doesnt_go_back_fails() {
    let step = "Backspace in an empty segment goes back and empties nothing: focus";
    fails_at(&CHRISTMAS, NegativeControl::BackspaceStays, step);
}

#[test]
fn a_read_only_segment_that_steps_fails() {
    let d = Described {
        read_only: true,
        ..CHRISTMAS
    };
    let step = "Up in a read-only input: month's role, name and text";
    fails_at(&d, NegativeControl::ReadOnlySteps, step);
}

#[test]
fn a_day_that_goes_to_31_in_november_fails() {
    let step = "1 typed twice in month is 11: day's number, smallest and largest";
    fails_at(&CHRISTMAS, NegativeControl::DayTakes31, step);
}

#[test]
fn a_date_in_february_of_a_leap_year_and_of_another() {
    let february = |segments, value: Option<Date>| {
        let d = Described {
            segments,
            ..MONTH_FIRST
        };
        assert!(value.is_some());
        let layout = Layout::date(FieldOrder::Mdy, "/");
        passes(&d, layout, value, Built::Adapter);
    };
    february(
        &[
            (Unit::Month, 1, 12, "02"),
            (Unit::Day, 1, 31, "29"),
            (Unit::Year, 1, 9999, "2028"),
        ],
        Date::new(2028, 2, 29),
    );
    february(
        &[
            (Unit::Month, 1, 12, "02"),
            (Unit::Day, 1, 31, "28"),
            (Unit::Year, 1, 9999, "2026"),
        ],
        Date::new(2026, 2, 28),
    );
}
