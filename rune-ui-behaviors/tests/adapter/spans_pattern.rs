use rune::{Cx, Direction, El, Env, KeyEvent, Runtime, Tx, col, el, row};
use rune_ui_behaviors::testing::{
    ExpectedSpan, ExpectedSpanTrack, Pattern, SpansPattern, check_pattern,
};
use rune_ui_behaviors::{Spans, lens};
use ui_behaviors::spans::{Action, Axis, Options, Ranged, Span};
use ui_behaviors::{Item, LayoutDirection, Spans as Model};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Debug)]
struct Booking {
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

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Rooms,
    Week,
    Fine,
}

struct App {
    setup: Setup,
    dir: LayoutDirection,
    bookings: Vec<Booking>,
    spans: Model<String, &'static str>,
    refuse: bool,
    made: usize,
}

fn tracks(setup: Setup) -> [&'static str; 3] {
    match setup {
        Setup::Rooms => ["Atlas", "Birch", "Cedar"],
        Setup::Week => ["Mon", "Tue", "Wed"],
        Setup::Fine => ["Ash", "Elm", "Oak"],
    }
}

fn spans(setup: Setup) -> Spans<App, Vec<Booking>> {
    let spans = Spans::new("cal", lens!(App => bookings, spans), move |_| {
        tracks(setup).to_vec()
    })
    .create(|s: &App, _| Some(format!("new-{}", s.made + 1)))
    .label(|s: &App, key, span| {
        let found = s.bookings.iter().find(|b| &b.id == key);
        let title = found.map_or("New", |b| b.title.as_str());
        format!("{title}, {}, {} to {}", span.track, span.start, span.end)
    })
    .on_change(|s: &mut App, change, _: &mut Tx| {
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
                let b = s.bookings.iter_mut().find(|b| b.id == change.key).unwrap();
                (b.track, b.start, b.end) = (span.track, span.start, span.end);
            }
        }
        true
    });
    match setup {
        Setup::Rooms | Setup::Fine => spans,
        Setup::Week => spans.stacked(),
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let tracks = spans(s.setup).view(s, cx, s.dir).into_iter();
    let board = match s.setup {
        Setup::Rooms => col().children(tracks.map(|(_, t)| t.size(480.0, 40.0))),
        Setup::Fine => col().children(tracks.map(|(_, t)| t.size(640.0, 40.0))),
        Setup::Week => row().children(tracks.map(|(_, t)| t.size(100.0, 360.0))),
    };
    let held: Vec<String> = (s.bookings.iter())
        .map(|b| format!("{} {} {} to {}", b.id, b.track, b.start, b.end))
        .collect();
    let root = col()
        .size(640.0, 520.0)
        .child(stop("before"))
        .child(board)
        .child(stop("after"))
        .child(el().key("spans").role("status").label(held.join("; ")))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse changes")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        );
    match s.dir {
        LayoutDirection::LeftToRight => root,
        LayoutDirection::RightToLeft => root.dir(Direction::Rtl),
    }
}

fn booking(id: &str, title: &str, track: &'static str, start: f64, end: f64) -> Booking {
    Booking {
        id: id.into(),
        title: title.into(),
        track,
        start,
        end,
        locked: false,
    }
}

fn bookings(setup: Setup) -> Vec<Booking> {
    let mut locked = match setup {
        Setup::Rooms => booking("lunch", "Lunch", "Birch", 720.0, 780.0),
        Setup::Week => booking("lunch", "Lunch", "Tue", 600.0, 660.0),
        Setup::Fine => booking("lunch", "Lunch", "Elm", 6.1, 6.9),
    };
    locked.locked = true;
    match setup {
        Setup::Rooms => vec![
            booking("standup", "Standup", "Atlas", 600.0, 690.0),
            booking("review", "Review", "Birch", 780.0, 900.0),
            locked,
        ],
        Setup::Week => vec![
            booking("gym", "Gym", "Mon", 660.0, 720.0),
            booking("call", "Call", "Tue", 540.0, 630.0),
            locked,
        ],
        Setup::Fine => vec![
            booking("sow", "Sow", "Ash", 2.1, 3.3),
            booking("prune", "Prune", "Elm", 4.1, 5.3),
            locked,
        ],
    }
}

fn options(setup: Setup) -> Options {
    match setup {
        Setup::Rooms => Options {
            min: 540.0,
            max: 1020.0,
            step: 30.0,
            max_size: Some(240.0),
            axis: Axis::X,
            overlap: false,
            ..Options::default()
        },
        Setup::Week => Options {
            min: 480.0,
            max: 840.0,
            step: 30.0,
            min_size: Some(60.0),
            max_size: Some(180.0),
            size: Some(60.0),
            ..Options::default()
        },
        Setup::Fine => Options {
            min: 0.1,
            max: 8.1,
            step: 0.2,
            axis: Axis::X,
            overlap: false,
            ..Options::default()
        },
    }
}

fn run(setup: Setup, dir: LayoutDirection) -> Runtime<App> {
    let app = App {
        setup,
        dir,
        bookings: bookings(setup),
        spans: Model::new(options(setup)),
        refuse: false,
        made: 0,
    };
    let mut rt = Runtime::new(app, view, (640.0, 520.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn pattern(setup: Setup, dir: LayoutDirection) -> SpansPattern {
    let names = tracks(setup);
    let o = options(setup);
    SpansPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        tracks: (names.iter())
            .map(|name| ExpectedSpanTrack {
                name: (*name).into(),
            })
            .collect(),
        spans: (bookings(setup).into_iter())
            .map(|b| ExpectedSpan {
                id: b.id,
                title: b.title,
                track: names.iter().position(|n| *n == b.track).unwrap(),
                start: b.start,
                end: b.end,
                enabled: !b.locked,
            })
            .collect(),
        span_keys: "cal/row/".into(),
        start_keys: "cal/row-start/".into(),
        end_keys: "cal/row-end/".into(),
        min: o.min,
        max: o.max,
        step: o.step,
        min_size: o.min_size,
        max_size: o.max_size,
        axis: o.axis,
        direction: dir,
        overlap: o.overlap,
        size: o.size,
        stacked: setup == Setup::Week,
        name: |title, track, start, end| format!("{title}, {track}, {start} to {end}"),
        drawn_id: "new-".into(),
        drawn_title: "New".into(),
        spans_key: "spans".into(),
        refuse_key: "refuse".into(),
    }
}

fn passes(setup: Setup, dir: LayoutDirection) {
    let mut rt = run(setup, dir);
    let p = pattern(setup, dir);
    let report = check_pattern(&mut rt, Pattern::Spans(Box::new(p))).unwrap();
    assert!(report.assertions > 1000, "{report:?}");
}

#[test]
fn rooms_across_with_no_overlap_left_to_right_pass() {
    passes(Setup::Rooms, LayoutDirection::LeftToRight);
}

#[test]
fn rooms_across_with_no_overlap_right_to_left_pass() {
    passes(Setup::Rooms, LayoutDirection::RightToLeft);
}

#[test]
fn a_week_down_in_lanes_with_a_click_size_left_to_right_passes() {
    passes(Setup::Week, LayoutDirection::LeftToRight);
}

#[test]
fn a_week_down_in_lanes_with_a_click_size_right_to_left_passes() {
    passes(Setup::Week, LayoutDirection::RightToLeft);
}

#[test]
fn a_fifth_of_a_step_off_zero_snaps_with_javascript_arithmetic_left_to_right() {
    passes(Setup::Fine, LayoutDirection::LeftToRight);
}

#[test]
fn a_fifth_of_a_step_off_zero_snaps_with_javascript_arithmetic_right_to_left() {
    passes(Setup::Fine, LayoutDirection::RightToLeft);
}
