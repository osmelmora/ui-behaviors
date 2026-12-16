//! Pickers/DatePicker: a text field, or two for a range, beside a trigger that opens a calendar
//! in a popover, with Clear, a hint and presets.

use rune::{Cx, El, Transition, Tx, col, row, text};
use rune_ui_behaviors::testing::{DatePickerPattern, Pattern};
use rune_ui_behaviors::{DatePicker, DatePickerState, Layer, PresetView, Window, lens, window};
use ui_behaviors::calendar::{Calendar, Config, Mode, RangeRules, Value};
use ui_behaviors::date::{Date, FieldOrder};
use ui_behaviors::{DatePicker as Model, LayoutDirection, Overlays};

use super::calendar::{MONTHS, TODAY, WEEKDAYS, date, day_look};
use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// The one date that can't be picked: booked out.
const BOOKED: (i32, u32, u32) = (2026, 10, 24);

const WINDOW: Window<DatePickerStory> = window!(DatePickerStory => overlays);

#[derive(Clone, Copy)]
struct Setup {
    range: bool,
    day_first: bool,
    /// The single date picked at the start.
    picked: Option<(i32, u32, u32)>,
}

const SINGLE: Setup = Setup {
    range: false,
    day_first: false,
    picked: None,
};

pub struct DatePickerStory {
    overlays: Overlays,
    picker: DatePickerState,
    setup: Setup,
    changes: usize,
    slot: Slot,
}

staged!(DatePickerStory);

fn with(setup: Setup) -> DatePickerStory {
    let mode = if setup.range {
        Mode::Range(RangeRules::default())
    } else {
        Mode::Single {
            deselectable: false,
        }
    };
    let config = Config {
        mode,
        ..Config::default()
    };
    let value = match setup.picked {
        Some(picked) => Value::Single(Some(date(picked))),
        None => Value::empty(mode),
    };
    let calendar = Calendar::new(config, value, date(TODAY).of_month()).expect("a calendar");
    DatePickerStory {
        overlays: Overlays::new(),
        picker: DatePickerState::new(Model::new(calendar).expect("a single or range calendar")),
        setup,
        changes: 0,
        slot: Slot::default(),
    }
}

fn presets(s: &DatePickerStory) -> Vec<(String, Value)> {
    let day = |d| date((2026, 10, d));
    if s.setup.range {
        vec![
            ("This week".into(), Value::Range(Some((day(12), day(18))))),
            ("Next week".into(), Value::Range(Some((day(19), day(25))))),
        ]
    } else {
        vec![
            ("Today".into(), Value::Single(Some(day(16)))),
            ("Tomorrow".into(), Value::Single(Some(day(17)))),
        ]
    }
}

/// A preset's look: pressed while the value is its own, faint while it can't be picked.
fn preset(p: Pal, view: &PresetView<'_>) -> El {
    let ink = if view.disabled { p.faint } else { p.text };
    row()
        .h(look::CONTROL)
        .px(12.0)
        .center()
        .radius(look::RADIUS)
        .fill(if view.pressed {
            p.accent_soft
        } else {
            p.surface
        })
        .outline(1.0, 0.0, if view.pressed { p.accent } else { p.line })
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 2.0, p.accent)
        .child(text(view.label.to_owned()).font(look::BODY).color(ink))
}

/// The trigger: a square button whose size never changes, whatever its name says.
fn trigger(p: Pal, open: bool) -> El {
    row()
        .size(look::CONTROL, look::CONTROL)
        .center()
        .radius(look::RADIUS)
        .fill(if open { p.accent_soft } else { p.surface })
        .outline(1.0, 0.0, if open { p.accent } else { p.line })
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 2.0, p.accent)
        .child(text("▾").font(look::BODY).color(p.text))
}

fn picker(s: &DatePickerStory, p: Pal) -> DatePicker<DatePickerStory> {
    let picker = DatePicker::new("date", WINDOW, lens!(DatePickerStory => picker))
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
        .blank(|_| row().size(36.0, 32.0))
        .today(|_| Some(date(TODAY)))
        .unavailable(|_, d| d == date(BOOKED))
        .text_style(look::BODY)
        .field(move |_, input| look::field(p, input).w(120.0))
        .trigger(move |_, t| trigger(p, t.open))
        .clear(move |_| look::button(p, "Clear"))
        .presets(presets)
        .preset(move |_, view| preset(p, view))
        .surface(move |_| look::surface(p).padding(12.0).gap(8.0))
        .popup(move |_, popup| {
            let calendar = popup.calendar;
            col()
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(calendar.previous)
                        .child(calendar.heading.font(look::STRONG).color(p.text).w(180.0))
                        .child(calendar.next),
                )
                .child(row().children(calendar.grids))
                .child(row().gap(6.0).children(popup.presets))
        })
        .transition(Transition::none())
        .on_change(|s: &mut DatePickerStory, _: &Value, _: &mut Tx| s.changes += 1);
    if s.setup.day_first {
        picker.numeric(FieldOrder::Dmy, '.')
    } else {
        picker
    }
}

fn view(s: &DatePickerStory, cx: &mut Cx<DatePickerStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let parts = picker(s, p).view(s, cx, &mut layer);
    let picked: Vec<String> = s
        .picker
        .model()
        .calendar()
        .value()
        .dates()
        .iter()
        .map(Date::to_string)
        .collect();
    let page = look::page(
        p,
        "Date picker",
        "Type a date and press Enter or move on to commit it, or open the calendar with the trigger or Alt+Down. A pick closes it and focus goes back to the trigger. Clear empties the value and goes back to the field. October 24 is booked out.",
    )
    .child(row().child(look::stop::<DatePickerStory>(p, "before", "Before")))
    .child(
        col()
            .key("date-picker")
            .gap(6.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(parts.input)
                    .children(parts.end_input)
                    .child(parts.trigger)
                    .child(parts.clear),
            )
            .child(parts.hint.font(look::SMALL).color(p.muted)),
    )
    .child(row().child(look::stop::<DatePickerStory>(p, "after", "After")))
    .child(
        look::readouts()
            .child(look::readout(p, "changes", "Changes", s.changes))
            .child(look::caption(p, &format!("Picked {}", picked.join(" to ")))),
    );
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut DatePickerStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn iso(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn day_first(y: i32, m: u32, d: u32) -> String {
    format!("{d:02}.{m:02}.{y:04}")
}

fn pattern(s: &DatePickerStory) -> Pattern {
    let setup = s.setup;
    let (field_names, end_input_key, dialog_name) = if setup.range {
        (
            vec!["Start date".to_owned(), "End date".to_owned()],
            Some("date/end-input".to_owned()),
            "Choose dates",
        )
    } else {
        (vec!["Date".to_owned()], None, "Choose date")
    };
    let (format, hint): (fn(i32, u32, u32) -> String, _) = if setup.day_first {
        (day_first, "DD.MM.YYYY")
    } else {
        (iso, "YYYY-MM-DD")
    };
    Pattern::DatePicker(Box::new(DatePickerPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        input_key: "date/input".into(),
        end_input_key,
        trigger_key: "date".into(),
        clear_key: "date/clear".into(),
        field_names,
        dialog_name: dialog_name.into(),
        hint: hint.into(),
        today: TODAY,
        value: setup.picked.into_iter().collect(),
        refused: BOOKED,
        unreadable: "not a date".into(),
        format,
        day_name: |y, m, d| {
            let weekday = WEEKDAYS[date((y, m, d)).weekday().index()];
            format!("{weekday}, {} {d}, {y}", MONTHS[m as usize - 1])
        },
        changes_key: "changes".into(),
    }))
}

const SINGLE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the date field"),
    Step::key(Press::Text("2026-10-20"), "Typing changes the text only"),
    Step::key(Press::Enter, "Enter commits October 20"),
    Step::key(Press::Tab, "Tab to the trigger, named by the date"),
    Step::key(Press::Enter, "Enter opens the calendar on October 20"),
    Step::key(Press::Right, "Right goes a day on"),
    Step::key(
        Press::Enter,
        "Enter picks October 21 and closes, back on the trigger",
    ),
    Step::key(Press::Tab, "Tab to Clear"),
    Step::key(Press::Space, "Space clears, back in the field"),
    Step::key(Press::Down, "Alt+Down opens the calendar on today").alt(),
    Step::key(Press::Escape, "Escape closes it"),
];

const RANGE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the start field"),
    Step::key(Press::Text("2026-10-12"), "Type the start"),
    Step::key(Press::Tab, "Tab commits it, on to the end field"),
    Step::key(Press::Text("2026-10-14"), "Type the end"),
    Step::key(Press::Enter, "Enter commits the range"),
    Step::key(Press::Tab, "Tab to the trigger"),
    Step::key(Press::Enter, "Enter opens on the range's start"),
    Step::key(Press::Down, "Down goes a week on"),
    Step::key(Press::Enter, "Enter starts a new range"),
    Step::key(Press::Right, "Right previews it"),
    Step::key(Press::Right, "Right again"),
    Step::key(Press::Enter, "Enter ends it and closes"),
];

const DAY_FIRST_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field, whose hint is DD.MM.YYYY"),
    Step::key(Press::Text("20.10.2026"), "Type a date day first"),
    Step::key(Press::Tab, "Tab commits it, on to the trigger"),
    Step::key(Press::Enter, "Enter opens on October 20"),
    Step::key(Press::PageDown, "Page Down turns to November"),
    Step::key(Press::Enter, "Enter picks November 20, read 20.11.2026"),
];

const BOOKED_OUT_SCRIPT: &[Step] = &[
    Step::key(
        Press::Tab,
        "Tab to the field, which holds October 24 and reads invalid",
    ),
    Step::key(Press::Tab, "Tab to the trigger"),
    Step::key(
        Press::Enter,
        "Enter opens the calendar on today, since October 24 can't be picked",
    ),
    Step::key(Press::Right, "Right goes a day on"),
    Step::key(
        Press::Enter,
        "Enter picks October 17, and the field reads valid",
    ),
];

pub static DEF: Def<DatePickerStory> = Def {
    path: "Pickers/DatePicker",
    init: || with(SINGLE),
    view,
    poll: Some(poll),
    size: (720.0, 560.0),
    widget: "date-picker",
    variants: &[
        Variant {
            name: "Single",
            apply: |_| {},
            start: "before",
            script: SINGLE_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Range",
            apply: |s| {
                *s = with(Setup {
                    range: true,
                    ..SINGLE
                })
            },
            start: "before",
            script: RANGE_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Day-first",
            apply: |s| {
                *s = with(Setup {
                    day_first: true,
                    ..SINGLE
                })
            },
            start: "before",
            script: DAY_FIRST_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Booked out",
            apply: |s| {
                *s = with(Setup {
                    picked: Some(BOOKED),
                    ..SINGLE
                })
            },
            start: "before",
            script: BOOKED_OUT_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
