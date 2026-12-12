use std::num::NonZeroU8;

use rune::{Color, Cx, Direction, El, Key, KeyEvent, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{CalendarPattern, ExpectedCalendarMode, Pattern};
use rune_ui_behaviors::{Calendar, CalendarState, lens};
use ui_behaviors::calendar::{Config, Mode, PageBy, RangeRules, Value};
use ui_behaviors::date::{Date, Weekday};
use ui_behaviors::{Calendar as Model, LayoutDirection};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub(super) const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

pub(super) const MONTHS: [&str; 12] = [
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

/// The stage's today, fixed so every replay reads the same.
pub(super) const TODAY: (i32, u32, u32) = (2026, 10, 16);

#[derive(Clone, Copy)]
struct Setup {
    range: bool,
    months: u8,
    dir: LayoutDirection,
    min: Option<(i32, u32, u32)>,
    max: Option<(i32, u32, u32)>,
    weekends_unavailable: bool,
}

const SINGLE: Setup = Setup {
    range: false,
    months: 1,
    dir: LayoutDirection::LeftToRight,
    min: None,
    max: None,
    weekends_unavailable: false,
};

pub struct CalendarStory {
    setup: Setup,
    calendar: CalendarState,
    changes: usize,
    app_keys: usize,
    slot: Slot,
}

staged!(CalendarStory);

pub(super) fn date((y, m, d): (i32, u32, u32)) -> Date {
    Date::new(y, m, d).expect("a date")
}

fn weekend(y: i32, m: u32, d: u32) -> bool {
    matches!(
        date((y, m, d)).weekday(),
        Weekday::Saturday | Weekday::Sunday
    )
}

fn none(_: i32, _: u32, _: u32) -> bool {
    false
}

fn with(setup: Setup) -> CalendarStory {
    let mode = if setup.range {
        Mode::Range(RangeRules::default())
    } else {
        Mode::Single {
            deselectable: false,
        }
    };
    let config = Config {
        mode,
        months: NonZeroU8::new(setup.months).expect("a month"),
        page_by: PageBy::Month,
        week_start: Weekday::Monday,
        fixed_weeks: false,
        show_outside_days: true,
        min: setup.min.map(date),
        max: setup.max.map(date),
    };
    let model = Model::new(config, Value::empty(mode), date(TODAY).of_month()).expect("a calendar");
    CalendarStory {
        setup,
        calendar: CalendarState::new(model),
        changes: 0,
        app_keys: 0,
        slot: Slot::default(),
    }
}

pub(super) fn day_look<S>(p: Pal) -> impl Fn(&S, &ui_behaviors::calendar::DayView) -> El {
    move |_, day| {
        let ends = day.selected && !day.in_range || day.range_start || day.range_end;
        let (fill, ink) = if ends && !day.outside {
            (p.accent, p.on_accent)
        } else if (day.in_range || day.preview) && !day.outside {
            (p.accent_soft, p.text)
        } else if day.outside || day.disabled {
            (Color::TRANSPARENT, p.faint)
        } else {
            (Color::TRANSPARENT, p.text)
        };
        let look = row()
            .size(36.0, 32.0)
            .center()
            .radius(look::RADIUS)
            .fill(fill)
            .hover(p.hover)
            .focus_ring(2.0, 2.0, p.accent)
            .child(
                text(day.date.day().to_string())
                    .font(if day.today { look::STRONG } else { look::BODY })
                    .color(ink),
            );
        if day.today {
            look.outline(1.0, 0.0, p.line)
        } else {
            look
        }
    }
}

fn calendar(p: Pal) -> Calendar<CalendarStory> {
    Calendar::new("calendar", lens!(CalendarStory => calendar))
        .day(day_look(p))
        .weekday(move |_, w| {
            row().size(36.0, 20.0).center().child(
                text(WEEKDAYS[w.index()][..2].to_owned())
                    .font(look::SMALL)
                    .color(p.muted),
            )
        })
        .button(move |_, b| {
            let rtl = b.dir == LayoutDirection::RightToLeft;
            look::button(p, if b.forward != rtl { "›" } else { "‹" }).w(32.0)
        })
        .blank(|_| el().size(36.0, 32.0))
        .today(|_| Some(date(TODAY)))
        .unavailable(|s: &CalendarStory, d| {
            s.setup.weekends_unavailable
                && matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
        })
        .on_change(|s: &mut CalendarStory, _: &Value, _: &mut Tx| s.changes += 1)
}

fn view(s: &CalendarStory, cx: &mut Cx<CalendarStory>) -> El {
    let p = look::pal(cx);
    let parts = calendar(p).view(s, cx, s.setup.dir);
    let picked: Vec<String> = s
        .calendar
        .model()
        .value()
        .dates()
        .iter()
        .map(Date::to_string)
        .collect();
    let dir = match s.setup.dir {
        LayoutDirection::RightToLeft => Direction::Rtl,
        LayoutDirection::LeftToRight => Direction::Ltr,
    };
    look::page(
        p,
        "Calendar",
        "Arrows move a day or a week, Home and End to the week's ends, Page Up and Page Down a month and with Shift a year, turning the months as focus leaves them. Enter or Space picks. A range starts on one pick and ends on the next; Escape drops its start. Unavailable days take focus and can't be picked.",
    )
    .dir(dir)
    .child(row().child(look::stop::<CalendarStory>(p, "before", "Before")))
    .child(
        col()
            .key("calendar")
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(parts.previous)
                    .child(parts.heading.font(look::STRONG).color(p.text).w(220.0))
                    .child(parts.next),
            )
            .child(row().gap(24.0).children(parts.grids)),
    )
    .child(row().child(look::stop::<CalendarStory>(p, "after", "After")))
    .child(
        look::readouts()
            .child(look::readout(p, "changes", "Changes", s.changes))
            .child(look::readout(p, "app-keys", "Keys that reached the app", s.app_keys))
            .child(look::caption(p, &format!("Picked {}", picked.join(" to ")))),
    )
    .on_key(|s: &mut CalendarStory, ev: &KeyEvent, _: &mut Tx| {
        if ev.key == Key::Tab {
            return false;
        }
        s.app_keys += 1;
        false
    })
}

fn month_words(y: i32, m: u32) -> String {
    format!("{} {y}", MONTHS[m as usize - 1])
}

fn pattern(s: &CalendarStory) -> Pattern {
    let c = s.setup;
    Pattern::Calendar(Box::new(CalendarPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        previous_name: "Previous month".into(),
        next_name: "Next month".into(),
        mode: if c.range {
            ExpectedCalendarMode::Range {
                min_days: None,
                max_days: None,
                allow_unavailable: false,
            }
        } else {
            ExpectedCalendarMode::Single {
                deselectable: false,
            }
        },
        months: c.months,
        page_by_page: false,
        week_start: 1,
        fixed_weeks: false,
        show_outside_days: true,
        first_month: (TODAY.0, TODAY.1),
        today: Some(TODAY),
        value: Vec::new(),
        min: c.min,
        max: c.max,
        unavailable: if c.weekends_unavailable {
            weekend
        } else {
            none
        },
        rtl: c.dir == LayoutDirection::RightToLeft,
        read_only: false,
        disabled: false,
        day_name: |y, m, d| {
            let weekday = WEEKDAYS[date((y, m, d)).weekday().index()];
            format!("{weekday}, {} {d}, {y}", MONTHS[m as usize - 1])
        },
        grid_name: month_words,
        heading: |(fy, fm), (ly, lm)| {
            if (fy, fm) == (ly, lm) {
                month_words(fy, fm)
            } else if fy == ly {
                format!("{} – {}", MONTHS[fm as usize - 1], month_words(ly, lm))
            } else {
                format!("{} – {}", month_words(fy, fm), month_words(ly, lm))
            }
        },
        weekday_names: WEEKDAYS.map(str::to_owned),
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
    }))
}

const ONE_DATE: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous month"),
    Step::key(Press::Tab, "Next month"),
    Step::key(Press::Tab, "Tab into the grid, on today"),
    Step::key(Press::Right, "Right goes a day on"),
    Step::key(Press::Down, "Down goes a week on"),
    Step::key(Press::PageDown, "Page Down turns to November"),
    Step::key(Press::Enter, "Enter picks the day"),
    Step::key(Press::Home, "Home goes to Monday"),
    Step::key(Press::Tab, "Tab leaves the grid"),
];

const RANGE: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous month"),
    Step::key(Press::Tab, "Next month"),
    Step::key(Press::Tab, "Tab into October, on today"),
    Step::key(Press::Enter, "Enter starts a range"),
    Step::key(Press::Down, "Down previews a week"),
    Step::key(Press::Down, "Down again"),
    Step::key(Press::Down, "Down into November"),
    Step::key(Press::Enter, "Enter ends the range"),
    Step::key(Press::Tab, "Tab leaves the grid"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous month"),
    Step::key(Press::Tab, "Next month"),
    Step::key(Press::Tab, "Tab into the grid, on today"),
    Step::key(Press::Left, "Left goes a day on, right to left"),
    Step::key(Press::Right, "Right goes back"),
    Step::key(Press::End, "End goes to Sunday, at the left"),
    Step::key(Press::Space, "Space picks the day"),
    Step::key(Press::Tab, "Tab leaves the grid"),
];

const BOOKINGS: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous month"),
    Step::key(Press::Tab, "Next month"),
    Step::key(Press::Tab, "Tab into the grid, on today"),
    Step::key(Press::Right, "Right to Saturday: unavailable, focus only"),
    Step::key(Press::Enter, "Enter picks nothing on it"),
    Step::key(Press::Right, "Sunday"),
    Step::key(Press::Right, "Monday"),
    Step::key(Press::Enter, "Enter books Monday"),
    Step::key(Press::PageDown, "Page Down to November 19"),
    Step::key(Press::PageDown, "Page Down stops at the last bookable day"),
    Step::key(Press::Tab, "Tab leaves the grid"),
];

pub static DEF: Def<CalendarStory> = Def {
    path: "Pickers/Calendar",
    init: || with(SINGLE),
    view,
    poll: None,
    size: (720.0, 560.0),
    widget: "calendar",
    variants: &[
        Variant {
            name: "Single",
            apply: |_| {},
            start: "before",
            script: ONE_DATE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Range across two months",
            apply: |s| {
                *s = with(Setup {
                    range: true,
                    months: 2,
                    ..SINGLE
                })
            },
            start: "before",
            script: RANGE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                *s = with(Setup {
                    dir: LayoutDirection::RightToLeft,
                    ..SINGLE
                })
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Bookings",
            apply: |s| {
                *s = with(Setup {
                    months: 2,
                    min: Some((2026, 10, 5)),
                    max: Some((2026, 11, 20)),
                    weekends_unavailable: true,
                    ..SINGLE
                })
            },
            start: "before",
            script: BOOKINGS,
            pattern: Some(pattern),
        },
    ],
};
