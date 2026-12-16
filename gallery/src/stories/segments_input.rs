use rune::{Align, Cx, Direction, El, Tx, row, text};
use rune_ui_behaviors::testing::{
    ExpectedSegment, ExpectedSegmentKind, Pattern, SegmentsInputPattern,
};
use rune_ui_behaviors::{Layer, SegmentView, SegmentsInput, SegmentsInputState, lens};
use rune_ui_behaviors::{Window, window};
use ui_behaviors::date::{Date, FieldOrder};
use ui_behaviors::segments::{Clock, Layout, Part, Precision, Segments, Unit, Value};
use ui_behaviors::time::{DateTime, Time};
use ui_behaviors::{LayoutDirection, Overlays};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// One input, and what a reader of its page expects of it: each segment's unit, smallest and
/// largest number, and text at the start.
#[derive(Clone, Copy)]
pub struct Config<V: Value> {
    name: &'static str,
    layout: fn() -> Layout<V>,
    value: fn() -> Option<V>,
    bounds: fn() -> (Option<V>, Option<V>),
    /// What is wrong, in the app's words, for a value past the bounds.
    problem: &'static str,
    segments: &'static [(Unit, u16, u16, &'static str)],
    names: [&'static str; 2],
    separator: char,
    rtl: bool,
    disabled: bool,
    read_only: bool,
}

const DUE: Config<Date> = Config {
    name: "Due date",
    layout: || Layout::date(FieldOrder::Mdy, "/"),
    value: || None,
    bounds: || (None, None),
    problem: "",
    segments: &[
        (Unit::Month, 1, 12, ""),
        (Unit::Day, 1, 31, ""),
        (Unit::Year, 1, 9999, ""),
    ],
    names: ["", ""],
    separator: '/',
    rtl: false,
    disabled: false,
    read_only: false,
};

const DAY_FIRST: Config<Date> = Config {
    name: "Arrival",
    layout: || Layout::date(FieldOrder::Dmy, "."),
    value: || Date::new(2027, 1, 15),
    bounds: || (Date::new(2026, 12, 1), Date::new(2026, 12, 31)),
    problem: "Choose a day in December 2026.",
    segments: &[
        (Unit::Day, 1, 31, "15"),
        (Unit::Month, 1, 12, "01"),
        (Unit::Year, 1, 9999, "2027"),
    ],
    separator: '.',
    ..DUE
};

const RIGHT_TO_LEFT: Config<Date> = Config {
    value: || Date::new(2026, 12, 25),
    segments: &[
        (Unit::Month, 1, 12, "12"),
        (Unit::Day, 1, 31, "25"),
        (Unit::Year, 1, 9999, "2026"),
    ],
    rtl: true,
    ..DUE
};

const STARTS: Config<DateTime> = Config {
    name: "Starts",
    layout: || {
        Layout::date_time(
            Layout::date(FieldOrder::Ymd, "-"),
            "  ",
            Layout::time(Clock::TwentyFour, Precision::Second),
        )
    },
    value: || DateTime::parse_iso("2026-12-25T14:30:00"),
    bounds: || (None, None),
    problem: "",
    segments: &[
        (Unit::Year, 1, 9999, "2026"),
        (Unit::Month, 1, 12, "12"),
        (Unit::Day, 1, 31, "25"),
        (Unit::Hour, 0, 23, "14"),
        (Unit::Minute, 0, 59, "30"),
        (Unit::Second, 0, 59, "00"),
    ],
    names: ["", ""],
    separator: ':',
    rtl: false,
    disabled: false,
    read_only: false,
};

const TWELVE_HOUR: Config<Time> = Config {
    name: "Alarm",
    layout: || Layout::time(twelve("AM", "PM"), Precision::Minute),
    value: || None,
    bounds: || (None, None),
    problem: "",
    segments: &[
        (Unit::Hour, 1, 12, ""),
        (Unit::Minute, 0, 59, ""),
        (Unit::DayPeriod, 0, 1, ""),
    ],
    names: ["AM", "PM"],
    separator: ':',
    rtl: false,
    disabled: false,
    read_only: false,
};

const TWENTY_FOUR_HOUR: Config<Time> = Config {
    layout: || Layout::time(Clock::TwentyFour, Precision::Minute),
    value: || Time::new(9, 30, 0),
    segments: &[(Unit::Hour, 0, 23, "09"), (Unit::Minute, 0, 59, "30")],
    ..TWELVE_HOUR
};

const KOREAN: Config<Time> = Config {
    layout: || {
        let parts = vec![
            Part::Unit(Unit::DayPeriod),
            Part::Literal(" ".into()),
            Part::Unit(Unit::Hour),
            Part::Literal(":".into()),
            Part::Unit(Unit::Minute),
        ];
        Layout::custom(parts, twelve("오전", "오후")).expect("a 12-hour time")
    },
    value: || Time::new(14, 30, 0),
    segments: &[
        (Unit::DayPeriod, 0, 1, "오후"),
        (Unit::Hour, 1, 12, "02"),
        (Unit::Minute, 0, 59, "30"),
    ],
    names: ["오전", "오후"],
    ..TWELVE_HOUR
};

const DISABLED: Config<Time> = Config {
    disabled: true,
    ..TWENTY_FOUR_HOUR
};

const READ_ONLY: Config<Time> = Config {
    read_only: true,
    ..TWENTY_FOUR_HOUR
};

fn twelve(am: &str, pm: &str) -> Clock {
    Clock::Twelve {
        am: am.into(),
        pm: pm.into(),
    }
}

pub struct SegmentsInputStory<V: Value> {
    overlays: Overlays,
    config: Config<V>,
    input: SegmentsInputState<V>,
    changes: usize,
    slot: Slot,
}

staged!(SegmentsInputStory<Date>);
staged!(SegmentsInputStory<DateTime>);
staged!(SegmentsInputStory<Time>);

fn with<V: Value>(config: Config<V>) -> SegmentsInputStory<V> {
    let mut model = Segments::new((config.layout)(), (config.value)());
    let (min, max) = (config.bounds)();
    model.set_bounds(min, max);
    model.set_read_only(config.read_only);
    // Nothing is typed yet, so there is nothing to report.
    let _ = model.set_disabled(config.disabled);
    SegmentsInputStory {
        overlays: Overlays::new(),
        config,
        input: SegmentsInputState::new(model),
        changes: 0,
        slot: Slot::default(),
    }
}

/// One segment: its text on the box's ground, with a filled ground of its own while typing goes
/// there.
fn segment<V: Value>(p: Pal) -> impl Fn(&SegmentsInputStory<V>, &SegmentView, El) -> El {
    move |_, view, field| {
        let width = match view.unit {
            Unit::Year => 34.0,
            Unit::DayPeriod => 30.0,
            _ => 20.0,
        };
        let (ink, ground) = match (view.focused, view.disabled) {
            (true, _) => (p.on_accent, p.accent),
            (false, true) => (p.faint, p.sunken),
            (false, false) => (p.text, p.sunken),
        };
        field
            .size(width, 22.0)
            .px(2.0)
            .align_y(Align::Center)
            .radius(4.0)
            .fill(ground)
            .color(ink)
            .no_focus_ring()
    }
}

fn input<V: Value>(p: Pal, c: &Config<V>) -> SegmentsInput<SegmentsInputStory<V>, V> {
    SegmentsInput::new("input", lens!(SegmentsInputStory<V> => input))
        .label(c.name)
        .text_style(look::BODY)
        .placeholder_color(p.muted)
        .today(|_| Date::new(2026, 10, 16))
        .segment(segment(p))
        .literal(move |_, literal| text(literal).font(look::BODY).color(p.muted))
        .root(move |s: &SegmentsInputStory<V>, segments| {
            let wrong = s.input.model().problem().is_some();
            let problem = if wrong { s.config.problem } else { "" };
            segments
                .h(look::CONTROL)
                .px(8.0)
                .gap(2.0)
                .center_y()
                .radius(look::RADIUS)
                .fill(p.sunken)
                .outline(1.0, 0.0, if wrong { p.text } else { p.line })
                .focus_within_ring(2.0, 0.0, p.accent)
                .description(problem)
        })
        .on_change(|s: &mut SegmentsInputStory<V>, _, _: &mut Tx| s.changes += 1)
}

fn window<V: Value>() -> Window<SegmentsInputStory<V>> {
    window!(SegmentsInputStory<V> => overlays)
}

fn view<V: Value>(s: &SegmentsInputStory<V>, cx: &mut Cx<SegmentsInputStory<V>>) -> El {
    let p = look::pal(cx);
    let c = &s.config;
    let model = s.input.model();
    let dir = match c.rtl {
        true => Direction::Rtl,
        false => Direction::Ltr,
    };
    let layer = Layer::new(window(), s).rtl(c.rtl);
    let problem = match model.problem() {
        Some(_) => c.problem,
        None => "",
    };
    let value = model.value().map_or(String::new(), |v| v.to_string());
    let page = look::page(p, "Date and time input", "Digits fill a segment, and focus moves on when no other digit could follow. A separator moves on too. Up and Down step and wrap, Home and End go to the ends, Left and Right move between the segments, and Backspace empties one and then goes back. A paste of a whole date or time fills every segment.")
        .dir(dir)
        .child(row().child(look::stop::<SegmentsInputStory<V>>(p, "before", "Before")))
        .child(look::label(p, c.name))
        .child(row().child(input(p, c).view(s, cx, &layer)))
        .child(look::caption(p, problem))
        .child(row().child(look::stop::<SegmentsInputStory<V>>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::readout(p, "value", "Value", value))
                .child(look::readout(p, "changes", "Changes", s.changes)),
        );
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()))
}

fn poll<V: Value>(s: &mut SegmentsInputStory<V>, now: f64, tx: &mut Tx) -> bool {
    window().poll(s, now, tx)
}

fn pattern<V: Value>(s: &SegmentsInputStory<V>) -> Pattern {
    let c = &s.config;
    let segment = |&(unit, min, max, text): &(Unit, u16, u16, &str)| {
        let (name, kind) = match unit {
            Unit::Year => ("year", ExpectedSegmentKind::Number),
            Unit::Month => ("month", ExpectedSegmentKind::Number),
            Unit::Day => ("day", ExpectedSegmentKind::Day),
            Unit::Hour => ("hour", ExpectedSegmentKind::Number),
            Unit::Minute => ("minute", ExpectedSegmentKind::Number),
            Unit::Second => ("second", ExpectedSegmentKind::Number),
            Unit::DayPeriod => {
                let [am, pm] = c.names.map(str::to_owned);
                ("AM/PM", ExpectedSegmentKind::DayPeriod { am, pm })
            }
        };
        let part = if name == "AM/PM" { "day-period" } else { name };
        ExpectedSegment {
            key: format!("input/{part}"),
            name: name.into(),
            kind,
            min,
            max,
            text: text.into(),
        }
    };
    Pattern::SegmentsInput(Box::new(SegmentsInputPattern {
        group_key: "input".into(),
        name: c.name.into(),
        segments: c.segments.iter().map(segment).collect(),
        empty: "Empty".into(),
        separator: c.separator,
        before_key: "before".into(),
        after_key: "after".into(),
        direction: match c.rtl {
            true => LayoutDirection::RightToLeft,
            false => LayoutDirection::LeftToRight,
        },
        disabled: c.disabled,
        read_only: c.read_only,
        value_key: "value".into(),
    }))
}

const MONTH_FIRST_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the month"),
    Step::key(Press::Text("1"), "Type 1, which 0, 1 or 2 could follow"),
    Step::key(Press::Text("2"), "2 fills the month and moves on"),
    Step::key(Press::Text("/"), "A separator typed now skips nothing"),
    Step::key(Press::Text("4"), "4 fills the day and moves on"),
    Step::key(Press::Text("2"), "Type the year"),
    Step::key(Press::Text("0"), "0"),
    Step::key(Press::Text("2"), "2"),
    Step::key(Press::Text("6"), "6 completes the date"),
    Step::key(Press::Left, "Left goes back to the day"),
    Step::key(Press::Up, "Up steps it"),
    Step::key(
        Press::Backspace,
        "Backspace empties it, and the date with it",
    ),
    Step::key(Press::Backspace, "Backspace again goes back"),
    Step::key(Press::Tab, "Tab goes on"),
    Step::key(Press::Up, "Up starts the day at today's"),
    Step::key(Press::Tab, "Tab to the year"),
    Step::key(Press::Tab, "Tab leaves"),
];

const DAY_FIRST_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the day, in a date past the last one"),
    Step::key(Press::Right, "Right to the month"),
    Step::key(Press::Down, "Down wraps to December"),
    Step::key(Press::Right, "Right to the year"),
    Step::key(Press::Down, "Down brings the date back in range"),
    Step::key(Press::Tab, "Tab leaves"),
];

const RIGHT_TO_LEFT_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the month, on the right"),
    Step::key(Press::Left, "Left goes on to the day"),
    Step::key(Press::PageDown, "Page Down takes a week"),
    Step::key(Press::Right, "Right goes back to the month"),
    Step::key(Press::Home, "Home goes to January"),
    Step::key(Press::Tab, "Tab to the day"),
    Step::key(Press::Tab, "Tab to the year"),
    Step::key(Press::Tab, "Tab leaves"),
];

const DATE_TIME_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the year"),
    Step::key(Press::Up, "Up steps it"),
    Step::key(Press::Right, "Right to the month"),
    Step::key(Press::Text("2"), "2 is February, and moves on"),
    Step::key(Press::End, "End goes to its last day"),
    Step::key(Press::Right, "Right to the hour"),
    Step::key(Press::Text("9"), "9 fills the hour"),
    Step::key(Press::Text("4"), "Type 45 minutes"),
    Step::key(Press::Text("5"), "5 moves on"),
    Step::key(Press::PageUp, "Page Up adds 15 seconds"),
    Step::key(Press::Tab, "Tab leaves"),
];

const TWELVE_HOUR_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the hour"),
    Step::key(Press::Text("2"), "2 fills the hour and moves on"),
    Step::key(Press::Text("4"), "Type 45 minutes"),
    Step::key(Press::Text("5"), "5 moves on"),
    Step::key(Press::Text("p"), "P is PM"),
    Step::key(Press::Up, "Up turns it to AM"),
    Step::key(Press::Tab, "Tab leaves"),
];

const TWENTY_FOUR_HOUR_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the hour"),
    Step::key(Press::Text("1"), "Type 1, which another digit could follow"),
    Step::key(Press::Text(":"), "A separator settles it and moves on"),
    Step::key(Press::Down, "Down steps the minute"),
    Step::key(Press::Tab, "Tab leaves"),
];

const KOREAN_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to AM and PM, first in Korean"),
    Step::key(Press::Text("a"), "A is AM, and moves on"),
    Step::key(Press::Text("7"), "7 fills the hour"),
    Step::key(Press::Up, "Up steps the minute"),
    Step::key(Press::Tab, "Tab leaves"),
];

const DISABLED_SCRIPT: &[Step] = &[Step::key(Press::Tab, "Tab passes the input")];

const READ_ONLY_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the hour"),
    Step::key(Press::Up, "Up changes nothing"),
    Step::key(Press::Text("4"), "Typing changes nothing"),
    Step::key(Press::Right, "Right goes on"),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DATE: Def<SegmentsInputStory<Date>> = Def {
    path: "Inputs/Date input",
    init: || with(DUE),
    view,
    poll: Some(poll),
    size: (720.0, 420.0),
    widget: "input",
    variants: &[
        Variant {
            name: "Month first",
            apply: |_| {},
            start: "before",
            script: MONTH_FIRST_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Day first with bounds",
            apply: |s| *s = with(DAY_FIRST),
            start: "before",
            script: DAY_FIRST_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| *s = with(RIGHT_TO_LEFT),
            start: "before",
            script: RIGHT_TO_LEFT_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};

pub static DATE_TIME: Def<SegmentsInputStory<DateTime>> = Def {
    path: "Inputs/Date and time input",
    init: || with(STARTS),
    view,
    poll: Some(poll),
    size: (720.0, 420.0),
    widget: "input",
    variants: &[Variant {
        name: "With seconds",
        apply: |_| {},
        start: "before",
        script: DATE_TIME_SCRIPT,
        pattern: Some(pattern),
    }],
};

pub static TIME: Def<SegmentsInputStory<Time>> = Def {
    path: "Inputs/Time input",
    init: || with(TWELVE_HOUR),
    view,
    poll: Some(poll),
    size: (720.0, 420.0),
    widget: "input",
    variants: &[
        Variant {
            name: "12-hour",
            apply: |_| {},
            start: "before",
            script: TWELVE_HOUR_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "24-hour",
            apply: |s| *s = with(TWENTY_FOUR_HOUR),
            start: "before",
            script: TWENTY_FOUR_HOUR_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Korean",
            apply: |s| *s = with(KOREAN),
            start: "before",
            script: KOREAN_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Disabled",
            apply: |s| *s = with(DISABLED),
            start: "before",
            script: DISABLED_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Read-only",
            apply: |s| *s = with(READ_ONLY),
            start: "before",
            script: READ_ONLY_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
