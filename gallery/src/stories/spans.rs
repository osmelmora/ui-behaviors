use rune::{Cx, El, LiveRegion, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedSpan, ExpectedSpanTrack, Pattern, SpansPattern};
use rune_ui_behaviors::{SpanTrackView, SpanView, Spans, lens};
use ui_behaviors::spans::{Action, Axis, Options, Ranged, Span};
use ui_behaviors::{Item, LayoutDirection, Spans as Model};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const SCOPE: &str = "cal";
const HEADER: f32 = 48.0;

#[derive(Clone, Debug)]
pub struct Booking {
    id: String,
    title: String,
    track: &'static str,
    start: f64,
    end: f64,
    locked: bool,
}

impl Item for Booking {
    type Key = String;
    fn key(&self) -> String {
        self.id.clone()
    }
    fn label(&self) -> &str {
        &self.title
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

impl Ranged for Booking {
    type Track = &'static str;
    fn span(&self) -> Span<&'static str> {
        Span::new(self.track, self.start, self.end)
    }
}

struct Seed {
    id: &'static str,
    title: &'static str,
    track: &'static str,
    from: (u8, u8),
    to: (u8, u8),
    locked: bool,
}

const fn seed(
    id: &'static str,
    title: &'static str,
    track: &'static str,
    from: (u8, u8),
    to: (u8, u8),
) -> Seed {
    Seed {
        id,
        title,
        track,
        from,
        to,
        locked: false,
    }
}

struct Calendar {
    tracks: &'static [&'static str],
    seeds: &'static [Seed],
    axis: Axis,
    from: f64,
    to: f64,
    min_size: Option<f64>,
    max_size: Option<f64>,
    overlap: bool,
    size: Option<f64>,
    track_size: (f32, f32),
}

const DAY: Calendar = Calendar {
    tracks: &["Atlas", "Birch", "Cedar"],
    seeds: &[
        seed("standup", "Standup", "Atlas", (10, 0), (11, 30)),
        seed("review", "Review", "Birch", (13, 0), (15, 0)),
        Seed {
            locked: true,
            ..seed("lunch", "Lunch", "Birch", (12, 0), (13, 0))
        },
    ],
    axis: Axis::X,
    from: 9.0 * 60.0,
    to: 17.0 * 60.0,
    min_size: None,
    max_size: Some(240.0),
    overlap: false,
    size: None,
    track_size: (480.0, 40.0),
};

const WEEK: Calendar = Calendar {
    tracks: &["Mon", "Tue", "Wed", "Thu", "Fri"],
    seeds: &[
        seed("gym", "Gym", "Mon", (11, 0), (12, 0)),
        seed("call", "Call", "Tue", (9, 0), (10, 30)),
        Seed {
            locked: true,
            ..seed("lunch", "Lunch", "Tue", (10, 0), (11, 0))
        },
        seed("review", "Review", "Wed", (9, 30), (11, 0)),
        seed("demo", "Demo", "Thu", (9, 0), (10, 0)),
    ],
    axis: Axis::Y,
    from: 8.0 * 60.0,
    to: 14.0 * 60.0,
    min_size: Some(60.0),
    max_size: Some(180.0),
    overlap: true,
    size: Some(60.0),
    track_size: (100.0, 360.0),
};

pub struct SpansStory {
    calendar: &'static Calendar,
    bookings: Vec<Booking>,
    spans: Model<String, &'static str>,
    refuse: bool,
    made: usize,
    slot: Slot,
}

staged!(SpansStory);

fn minutes((h, m): (u8, u8)) -> f64 {
    f64::from(h) * 60.0 + f64::from(m)
}

fn options(c: &Calendar) -> Options {
    Options {
        min: c.from,
        max: c.to,
        step: 30.0,
        min_size: c.min_size,
        max_size: c.max_size,
        axis: c.axis,
        overlap: c.overlap,
        size: c.size,
    }
}

fn build(calendar: &'static Calendar) -> SpansStory {
    let bookings = (calendar.seeds.iter())
        .map(|s| Booking {
            id: s.id.into(),
            title: s.title.into(),
            track: s.track,
            start: minutes(s.from),
            end: minutes(s.to),
            locked: s.locked,
        })
        .collect();
    SpansStory {
        calendar,
        bookings,
        spans: Model::new(options(calendar)),
        refuse: false,
        made: 0,
        slot: Slot::default(),
    }
}

fn init() -> SpansStory {
    build(&DAY)
}

fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{}:{:02}", m / 60, m % 60)
}

fn named(title: &str, track: &str, start: f64, end: f64) -> String {
    format!("{title}, {track}, {} to {}", clock(start), clock(end))
}

fn title<'s>(s: &'s SpansStory, key: &str) -> &'s str {
    (s.bookings.iter().find(|b| b.id == key)).map_or("New", |b| b.title.as_str())
}

fn block(p: Pal, s: &SpansStory, view: &SpanView<'_, String, &'static str>) -> El {
    let (fill, ink) = match (view.disabled, view.action) {
        (true, _) => (p.sunken, p.faint),
        (false, Some(_)) => (p.accent_soft, p.text),
        (false, None) => (p.surface, p.text),
    };
    let edge = match view.action {
        Some(_) => p.accent,
        None => p.line,
    };
    let times = format!("{} to {}", clock(view.span.start), clock(view.span.end));
    col()
        .px(6.0)
        .py(2.0)
        .radius(4.0)
        .fill(fill)
        .outline(1.0, 0.0, edge)
        .focus_ring(2.0, 1.0, p.accent)
        .child(
            text(title(s, view.key).to_owned())
                .font(look::SMALL_STRONG)
                .color(ink)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            text(times)
                .font(look::SMALL)
                .color(p.muted)
                .truncate()
                .a11y_hidden(),
        )
}

fn lane(p: Pal, _: &SpansStory, _: &SpanTrackView<'_, &'static str>) -> El {
    el().radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line)
}

fn spans(p: Pal, c: &'static Calendar) -> Spans<SpansStory, Vec<Booking>> {
    let spans = Spans::new(SCOPE, lens!(SpansStory => bookings, spans), move |_| {
        c.tracks.to_vec()
    })
    .span(move |s, view| block(p, s, view))
    .track(move |s, view| lane(p, s, view))
    .create(|s: &SpansStory, _| Some(format!("new-{}", s.made + 1)))
    .label(|s: &SpansStory, key, span| named(title(s, key), span.track, span.start, span.end))
    .on_change(|s: &mut SpansStory, change, _: &mut Tx| {
        if s.refuse {
            return false;
        }
        let span = change.span;
        match change.action {
            Action::Draw => {
                s.made += 1;
                s.bookings.push(Booking {
                    id: change.key,
                    title: "New".into(),
                    track: span.track,
                    start: span.start,
                    end: span.end,
                    locked: false,
                });
            }
            Action::Delete => s.bookings.retain(|b| b.id != change.key),
            Action::Move | Action::Resize => {
                if let Some(b) = s.bookings.iter_mut().find(|b| b.id == change.key) {
                    (b.track, b.start, b.end) = (span.track, span.start, span.end);
                }
            }
        }
        true
    });
    match c.axis {
        Axis::X => spans,
        Axis::Y => spans.stacked(),
    }
}

fn held(s: &SpansStory) -> String {
    let held: Vec<String> = (s.bookings.iter())
        .map(|b| format!("{} {} {} to {}", b.id, b.track, b.start, b.end))
        .collect();
    held.join("; ")
}

fn header(p: Pal, track: &str) -> El {
    text(track.to_owned())
        .font(look::SMALL_STRONG)
        .color(p.muted)
        .a11y_hidden()
}

fn view(s: &SpansStory, cx: &mut Cx<SpansStory>) -> El {
    let p = look::pal(cx);
    let c = s.calendar;
    let tracks = spans(p, c).view(s, cx, LayoutDirection::LeftToRight);
    let (w, h) = c.track_size;
    let board = match c.axis {
        Axis::X => col()
            .gap(6.0)
            .children(tracks.into_iter().map(|(track, t)| {
                row()
                    .gap(8.0)
                    .center_y()
                    .child(header(p, track).w(HEADER))
                    .child(t.size(w, h))
            })),
        Axis::Y => row().gap(6.0).children(
            tracks
                .into_iter()
                .map(|(track, t)| col().gap(4.0).child(header(p, track)).child(t.size(w, h))),
        ),
    };
    let refuse_words = match s.refuse {
        true => "Take changes",
        false => "Refuse changes",
    };
    let refuse = look::button(p, refuse_words)
        .key("refuse")
        .role("button")
        .label(refuse_words)
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut SpansStory| s.refuse = !s.refuse);
    let size = match c.size {
        Some(size) => format!(" A click on an empty stretch books {size} minutes."),
        None => String::new(),
    };
    let lanes = match c.axis {
        Axis::Y => " Events that overlap share their day.",
        Axis::X => " Bookings in one room can't overlap.",
    };
    let note = format!(
        "Drag on an empty stretch to book it, drag a booking to move it, and drag its ends to \
         resize it.{size}{lanes} Focus a booking and press an arrow along the times to move it \
         half an hour, with Shift to change its end, and an arrow across to move it to the next \
         track. Delete or Backspace deletes it. Escape during a drag puts it back. Lunch is \
         locked."
    );
    let held = held(s);
    look::page(p, "Spans", &note)
        .child(row().child(look::stop::<SpansStory>(p, "before", "Before")))
        .child(board.key(SCOPE))
        .child(row().child(look::stop::<SpansStory>(p, "after", "After")))
        .child(row().gap(8.0).child(refuse))
        .child(
            look::readouts().child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(text("Bookings").font(look::SMALL).color(p.muted))
                    .child(
                        el().key("bookings")
                            .role("status")
                            .live_region(LiveRegion::Off)
                            .label(held.clone())
                            .child(
                                text(held)
                                    .font(look::SMALL_STRONG)
                                    .color(p.text)
                                    .a11y_hidden(),
                            ),
                    ),
            ),
        )
}

fn pattern(s: &SpansStory) -> Pattern {
    let c = s.calendar;
    let o = options(c);
    Pattern::Spans(Box::new(SpansPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        tracks: (c.tracks.iter())
            .map(|name| ExpectedSpanTrack {
                name: (*name).into(),
            })
            .collect(),
        spans: (s.bookings.iter())
            .map(|b| ExpectedSpan {
                id: b.id.clone(),
                title: b.title.clone(),
                track: c
                    .tracks
                    .iter()
                    .position(|t| *t == b.track)
                    .unwrap_or_default(),
                start: b.start,
                end: b.end,
                enabled: !b.locked,
            })
            .collect(),
        span_keys: format!("{SCOPE}/row/"),
        start_keys: format!("{SCOPE}/row-start/"),
        end_keys: format!("{SCOPE}/row-end/"),
        min: o.min,
        max: o.max,
        step: o.step,
        min_size: o.min_size,
        max_size: o.max_size,
        axis: o.axis,
        direction: LayoutDirection::LeftToRight,
        overlap: o.overlap,
        size: o.size,
        stacked: c.axis == Axis::Y,
        name: named,
        drawn_id: "new-".into(),
        drawn_title: "New".into(),
        spans_key: "bookings".into(),
        refuse_key: "refuse".into(),
    }))
}

const DAY_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Standup"),
    Step::key(Press::Right, "Right moves it half an hour later"),
    Step::key(Press::Down, "Down moves it to Birch"),
    Step::key(Press::Up, "Up moves it back to Atlas"),
    Step::key(
        Press::Right,
        "Shift with Right makes it half an hour longer",
    )
    .shift(),
    Step::key(Press::Left, "Left moves it half an hour earlier"),
    Step::key(Press::Right, "Alt with Right moves nothing").alt(),
    Step::key(Press::Tab, "Tab onto Review"),
];

const WEEK_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Gym"),
    Step::key(Press::Down, "Down moves it half an hour later"),
    Step::key(Press::Down, "Shift with Down makes it half an hour longer").shift(),
    Step::key(Press::Right, "Right moves it to Tuesday"),
    Step::key(Press::Left, "Left moves it back to Monday"),
    Step::key(Press::Up, "Shift with Up makes it an hour again").shift(),
    Step::key(Press::Up, "Shift with Up stops at an hour").shift(),
];

pub static DEF: Def<SpansStory> = Def {
    path: "Direct manipulation/Spans",
    init,
    view,
    poll: None,
    size: (760.0, 700.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "Day",
            apply: |_| {},
            start: "before",
            script: DAY_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Week",
            apply: |s| *s = build(&WEEK),
            start: "before",
            script: WEEK_KEYS,
            pattern: Some(pattern),
        },
    ],
};
