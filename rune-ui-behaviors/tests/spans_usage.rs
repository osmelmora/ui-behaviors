mod common;

use common::drive::{FRAME, SHIFT, center, focus, focused, key, node, plain, rect, states};
use rune::{Cx, El, Env, Key, Mods, Runtime, TouchPhase, Tx, col, el, row};
use rune_ui_behaviors::{Spans, lens};
use serde_json::Value;
use ui_behaviors::spans::{Action, Axis, Edge, Options, Patch, Ranged, Reason, Span, Target};
use ui_behaviors::{Item, LayoutDirection, Spans as Model};

#[derive(Clone, Debug)]
struct Booking {
    id: String,
    title: &'static str,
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
        self.title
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
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    HoverBounds,
    HoverHeard,
}

struct App {
    setup: Setup,
    bookings: Vec<Booking>,
    spans: Model<String, &'static str>,
    refuse: bool,
    made: usize,
    heard: Vec<(String, Action, Reason)>,
    look: Look,
    hovered: Vec<(&'static str, bool)>,
}

fn look(s: &App, part: &'static str) -> El {
    match s.look {
        Look::Plain => el(),
        Look::HoverBounds => el().hover_tracks_bounds(),
        Look::HoverHeard => el().on_hover_change(move |s: &mut App, inside, _: &mut Tx| {
            s.hovered.push((part, inside));
        }),
    }
}

fn booking(id: &str, title: &'static str, track: &'static str, start: f64, end: f64) -> Booking {
    Booking {
        id: id.to_owned(),
        title,
        track,
        start,
        end,
        locked: false,
    }
}

fn at(h: f64, m: f64) -> f64 {
    h * 60.0 + m
}

fn hour(minutes: f64) -> String {
    let m = minutes as i64;
    format!("{}:{:02}", m / 60, m % 60)
}

fn title(s: &App, key: &str) -> &'static str {
    (s.bookings.iter().find(|b| b.id == key)).map_or("New", |b| b.title)
}

fn spans(setup: Setup) -> Spans<App, Vec<Booking>> {
    let tracks = move |_: &App| match setup {
        Setup::Rooms => vec!["Atlas", "Birch"],
        Setup::Week => vec!["Mon", "Tue", "Wed"],
    };
    let spans = Spans::new("rooms", lens!(App => bookings, spans), tracks)
        .track(|s, _| look(s, "track"))
        .span(|s, _| look(s, "span"))
        .edge(|s, _| look(s, "edge"))
        .create(|s: &App, _| Some(format!("booking-{}", s.made + 1)))
        .on_change(|s: &mut App, change, _: &mut Tx| {
            s.heard
                .push((change.key.clone(), change.action, change.reason));
            if s.refuse {
                return false;
            }
            let span = change.span;
            match change.action {
                Action::Draw => {
                    s.made += 1;
                    s.bookings.push(booking(
                        &change.key,
                        "New",
                        span.track,
                        span.start,
                        span.end,
                    ));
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
        Setup::Rooms => spans.label(|s, key, span| {
            let (from, to) = (hour(span.start), hour(span.end));
            format!("{}, {}, {from} to {to}", title(s, key), span.track)
        }),
        Setup::Week => spans.stacked().label(|s, key, span| {
            let (from, to) = (hour(span.start), hour(span.end));
            format!("{}, {} {from} to {to}", title(s, key), span.track)
        }),
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let tracks = spans(s.setup).view(s, cx, LayoutDirection::LeftToRight);
    let board = match s.setup {
        Setup::Rooms => col().children(tracks.into_iter().map(|(_, t)| t.size(480.0, 40.0))),
        Setup::Week => row().children(tracks.into_iter().map(|(_, t)| t.size(100.0, 360.0))),
    };
    col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(board)
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run(setup: Setup) -> Runtime<App> {
    let (bookings, options) = match setup {
        Setup::Rooms => (
            vec![
                booking("standup", "Standup", "Atlas", at(9.0, 30.0), at(11.0, 0.0)),
                booking("review", "Review", "Birch", at(13.0, 0.0), at(15.0, 0.0)),
            ],
            Options {
                min: at(9.0, 0.0),
                max: at(17.0, 0.0),
                step: 30.0,
                axis: Axis::X,
                overlap: false,
                ..Options::default()
            },
        ),
        Setup::Week => (
            vec![
                booking("gym", "Gym", "Mon", at(9.0, 0.0), at(10.0, 0.0)),
                booking("call", "Call", "Mon", at(9.0, 30.0), at(11.0, 0.0)),
                booking("lunch", "Lunch", "Tue", at(12.0, 0.0), at(13.0, 0.0)),
            ],
            Options {
                min: at(8.0, 0.0),
                max: at(14.0, 0.0),
                step: 30.0,
                min_size: Some(60.0),
                max_size: Some(180.0),
                size: Some(60.0),
                ..Options::default()
            },
        ),
    };
    let app = App {
        setup,
        bookings,
        spans: Model::new(options),
        refuse: false,
        made: 0,
        heard: Vec::new(),
        look: Look::Plain,
        hovered: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (640.0, 480.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn said(rt: &Runtime<App>) -> (String, bool) {
    fn find(v: &Value) -> Option<(String, bool)> {
        if v["role"] == "status" && v.get("key").is_none() {
            let words = v["name"].as_str()?.trim_end_matches('\u{200B}').to_owned();
            return Some((words, states(v).contains(&"live-polite")));
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&rt.accessibility_json()).unwrap_or_default()
}

fn politely(words: &str) -> (String, bool) {
    (words.to_owned(), true)
}

fn held(rt: &Runtime<App>, id: &str) -> (&'static str, String, String) {
    let b = rt.state.bookings.iter().find(|b| b.id == id).unwrap();
    (b.track, hour(b.start), hour(b.end))
}

fn hours(track: &'static str, from: &str, to: &str) -> (&'static str, String, String) {
    (track, from.to_owned(), to.to_owned())
}

fn track_rect(rt: &Runtime<App>, track: &str) -> [f32; 4] {
    rect(rt, &format!("rooms/track/{track}"))
}

fn drag(rt: &mut Runtime<App>, from: (f32, f32), by: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    rt.frame(FRAME);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        rt.pointer_move(from.0 + by.0 * t, from.1 + by.1 * t);
        rt.frame(FRAME);
    }
    rt.pointer_up(from.0 + by.0, from.1 + by.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn names(v: &Value) -> Vec<(String, String)> {
    let children = v["children"].as_array().into_iter().flatten();
    let pair = |c: &Value| {
        let role = c["role"].as_str().unwrap_or_default().to_owned();
        (role, c["name"].as_str().unwrap_or_default().to_owned())
    };
    children.map(pair).collect()
}

fn group(rt: &Runtime<App>, name: &str) -> Value {
    fn find(v: &Value, name: &str) -> Option<Value> {
        if v["role"] == "group" && v["name"] == name {
            return Some(v.clone());
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, name))
    }
    find(&rt.accessibility_json(), name).unwrap_or_else(|| panic!("no group {name}"))
}

#[test]
fn each_room_is_a_named_group_holding_its_bookings_as_named_focusable_groups() {
    let rt = run(Setup::Rooms);
    let standup = (
        "group".to_owned(),
        "Standup, Atlas, 9:30 to 11:00".to_owned(),
    );
    assert_eq!(names(&group(&rt, "Atlas")), [standup]);
    let review = (
        "group".to_owned(),
        "Review, Birch, 13:00 to 15:00".to_owned(),
    );
    assert_eq!(names(&group(&rt, "Birch")), [review]);
    let span = node(&rt, "rooms/row/standup");
    assert!(
        span["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "focus")
    );
    let [x, _, w, _] = rect(&rt, "rooms/row/standup");
    let atlas = track_rect(&rt, "Atlas");
    assert_eq!((x - atlas[0], w), (30.0, 90.0));
}

#[test]
fn a_drag_moves_standup_by_half_hours_and_says_where_it_went_politely() {
    let mut rt = run(Setup::Rooms);
    let [x, y, w, h] = rect(&rt, "rooms/row/standup");
    drag(&mut rt, (x + 0.3 * w, y + h / 2.0), (480.0 / 8.0, 0.0));
    assert_eq!(held(&rt, "standup"), hours("Atlas", "10:30", "12:00"));
    assert_eq!(said(&rt), politely("Standup, Atlas, 10:30 to 12:00."));
    assert_eq!(
        rt.state.heard,
        [("standup".to_owned(), Action::Move, Reason::Drag)]
    );
    assert_eq!(focused(&rt), "rooms/row/standup");
}

#[test]
fn a_drag_on_an_empty_room_books_a_new_span_and_keeps_focus() {
    let mut rt = run(Setup::Rooms);
    focus(&mut rt, "before");
    let [x, y, w, h] = track_rect(&rt, "Birch");
    drag(&mut rt, (x + 0.05 * w, y + h / 2.0), (480.0 / 8.0, 0.0));
    assert_eq!(held(&rt, "booking-1"), hours("Birch", "9:00", "10:30"));
    assert_eq!(said(&rt), politely("Added New, Birch, 9:00 to 10:30."));
    assert_eq!(focused(&rt), "before");
}

#[test]
fn a_drag_to_another_room_moves_the_booking_there() {
    let mut rt = run(Setup::Rooms);
    let (x, y) = center(&rt, "rooms/row/standup");
    let below = track_rect(&rt, "Birch")[1] + 20.0;
    drag(&mut rt, (x, y), (0.0, below - y));
    assert_eq!(held(&rt, "standup"), hours("Birch", "9:30", "11:00"));
    assert_eq!(said(&rt), politely("Standup, Birch, 9:30 to 11:00."));
}

#[test]
fn arrows_move_and_resize_and_cross_rooms_keeping_focus() {
    let mut rt = run(Setup::Rooms);
    focus(&mut rt, "rooms/row/standup");
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "10:00", "11:30"));
    assert_eq!(said(&rt), politely("Standup, Atlas, 10:00 to 11:30."));
    key(&mut rt, Key::Right, SHIFT);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "10:00", "12:00"));
    plain(&mut rt, Key::Down);
    assert_eq!(held(&rt, "standup"), hours("Birch", "10:00", "12:00"));
    assert_eq!(focused(&rt), "rooms/row/standup(ring)");
    let reasons: Vec<Reason> = rt.state.heard.iter().map(|h| h.2).collect();
    assert_eq!(reasons, [Reason::MoveKey; 3]);
}

#[test]
fn a_locked_booking_reads_disabled_and_takes_no_keys() {
    let mut rt = run(Setup::Rooms);
    rt.state.bookings[0].locked = true;
    rt.frame(FRAME);
    focus(&mut rt, "rooms/row/standup");
    plain(&mut rt, Key::Right);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    key(&mut rt, Key::Left, alt);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "9:30", "11:00"));
    assert!(states(&node(&rt, "rooms/row/standup")).contains(&"disabled"));
    assert!(rt.state.heard.is_empty());
}

#[test]
fn delete_removes_a_booking_and_focus_goes_to_the_next_tab_stop() {
    let mut rt = run(Setup::Rooms);
    focus(&mut rt, "rooms/row/standup");
    plain(&mut rt, Key::Delete);
    assert!(rt.state.bookings.iter().all(|b| b.id != "standup"));
    assert_eq!(
        said(&rt),
        politely("Deleted Standup, Atlas, 9:30 to 11:00.")
    );
    assert_eq!(focused(&rt), "rooms/row/review(ring)");
}

#[test]
fn escape_puts_a_drag_back_and_says_so() {
    let mut rt = run(Setup::Rooms);
    let (x, y) = center(&rt, "rooms/row/standup");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 60.0, y);
    rt.frame(FRAME);
    assert_eq!(
        rect(&rt, "rooms/row/standup")[0],
        track_rect(&rt, "Atlas")[0] + 90.0
    );
    plain(&mut rt, Key::Escape);
    rt.pointer_up(x + 60.0, y);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "9:30", "11:00"));
    assert_eq!(
        said(&rt),
        politely("Put back Standup, Atlas, 9:30 to 11:00.")
    );
    assert!(rt.state.heard.is_empty());
}

#[test]
fn a_refused_change_says_nothing_and_leaves_the_booking() {
    let mut rt = run(Setup::Rooms);
    rt.state.refuse = true;
    focus(&mut rt, "rooms/row/standup");
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "9:30", "11:00"));
    assert_eq!(said(&rt).0, "");
    assert_eq!(rt.state.heard.len(), 1);
}

#[test]
fn a_click_on_an_empty_day_books_an_hour_and_overlapping_events_share_their_day() {
    let mut rt = run(Setup::Week);
    let gym = rect(&rt, "rooms/row/gym");
    let call = rect(&rt, "rooms/row/call");
    let mon = track_rect(&rt, "Mon");
    assert_eq!((gym[0] - mon[0], gym[2]), (0.0, 50.0));
    assert_eq!((call[0] - mon[0], call[2]), (50.0, 50.0));
    let [x, y, w, _] = track_rect(&rt, "Wed");
    rt.pointer_move(x + w / 2.0, y + 15.0);
    rt.pointer_down(x + w / 2.0, y + 15.0);
    rt.pointer_up(x + w / 2.0, y + 15.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "booking-1"), hours("Wed", "8:00", "9:00"));
    assert_eq!(said(&rt), politely("Added New, Wed 8:00 to 9:00."));
}

#[test]
fn an_edge_resizes_up_to_the_longest_and_its_press_focuses_the_span_without_the_ring() {
    let mut rt = run(Setup::Week);
    focus(&mut rt, "before");
    let (x, y) = center(&rt, "rooms/row-end/call");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "rooms/row/call");
    rt.pointer_move(x, y + 60.0);
    rt.frame(FRAME);
    rt.pointer_move(x, y + 120.0);
    rt.frame(FRAME);
    rt.pointer_up(x, y + 120.0);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "call"), hours("Mon", "9:30", "12:30"));
    assert_eq!(said(&rt), politely("Call, Mon 9:30 to 12:30."));
    let [_, start, _, thick] = rect(&rt, "rooms/row-start/call");
    let [_, top, ..] = rect(&rt, "rooms/row/call");
    assert_eq!((start, thick), (top, 6.0));
}

#[test]
fn update_and_remove_change_a_booking_from_code() {
    let mut rt = run(Setup::Rooms);
    rt.update(|s: &mut App, tx| {
        let later = Patch {
            start: Some(at(10.0, 0.0)),
            end: Some(at(11.0, 30.0)),
            ..Patch::default()
        };
        assert!(spans(Setup::Rooms).update(s, &"standup".to_owned(), later, tx));
    });
    rt.frame(FRAME);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "10:00", "11:30"));
    assert_eq!(said(&rt), politely("Standup, Atlas, 10:00 to 11:30."));
    rt.update(|s: &mut App, tx| {
        assert!(spans(Setup::Rooms).remove(s, &"review".to_owned(), tx));
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.bookings.len(), 1);
    assert_eq!(
        said(&rt),
        politely("Deleted Review, Birch, 13:00 to 15:00.")
    );
    let reasons: Vec<Reason> = rt.state.heard.iter().map(|h| h.2).collect();
    assert_eq!(reasons, [Reason::Imperative; 2]);
}

#[test]
fn a_drawn_span_shows_after_the_day_s_bookings_while_the_pointer_drags() {
    let mut rt = run(Setup::Week);
    let [x, y, w, _] = track_rect(&rt, "Tue");
    rt.pointer_move(x + w / 2.0, y + 10.0);
    rt.pointer_down(x + w / 2.0, y + 10.0);
    rt.frame(FRAME);
    rt.pointer_move(x + w / 2.0, y + 100.0);
    rt.frame(FRAME);
    let drawn = rect(&rt, "rooms/row/booking-1");
    assert_eq!([drawn[1] - y, drawn[3]], [0.0, 120.0]);
    let tue: Vec<String> = names(&group(&rt, "Tue")).into_iter().map(|n| n.1).collect();
    assert_eq!(tue, ["Lunch, Tue 12:00 to 13:00", "New, Tue 8:00 to 10:00"]);
    rt.pointer_up(x + w / 2.0, y + 100.0);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "booking-1"), hours("Tue", "8:00", "10:00"));
}

fn press_standup_and_drag(rt: &mut Runtime<App>) -> (f32, f32) {
    let (x, y) = center(rt, "rooms/row/standup");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 60.0, y);
    rt.frame(FRAME);
    (x, y)
}

fn pressed_at(rt: &mut Runtime<App>, x: f32, y: f32) -> Option<Target<String, &'static str>> {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    let pressed = rt.state.spans.pressed().cloned();
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    pressed
}

fn on_edge(key: &str, edge: Edge) -> Option<Target<String, &'static str>> {
    Some(Target::Edge(key.to_owned(), edge))
}

fn touch_and_lift(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.touch(1, TouchPhase::Started, x, y, 0.1);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, x, y, 0.12);
    rt.frame(FRAME);
}

fn standup_at_its_start(rt: &Runtime<App>) -> bool {
    rect(rt, "rooms/row/standup")[0] == track_rect(rt, "Atlas")[0] + 30.0
}

#[test]
fn a_touch_on_a_span_or_a_track_cancels_a_mouse_drag_and_says_so() {
    for on in ["a span", "a track"] {
        let mut rt = run(Setup::Rooms);
        press_standup_and_drag(&mut rt);
        let (x, y) = match on {
            "a span" => center(&rt, "rooms/row/review"),
            _ => (250.0, 30.0),
        };
        touch_and_lift(&mut rt, (x, y));
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        assert_eq!(rt.state.spans.drag_id(), None, "{on}");
        assert_eq!(held(&rt, "standup"), hours("Atlas", "9:30", "11:00"));
        assert!(standup_at_its_start(&rt), "{on}");
        let put_back = politely("Put back Standup, Atlas, 9:30 to 11:00.");
        assert_eq!(said(&rt), put_back, "{on}");
        focus(&mut rt, "rooms/row/standup");
        plain(&mut rt, Key::Right);
        let later = hours("Atlas", "10:00", "11:30");
        assert_eq!(held(&rt, "standup"), later, "{on}");
    }
}

#[test]
fn a_touch_on_a_focusable_element_leaves_a_mouse_drag_drawn_and_open_until_it_ends() {
    for ends in ["Escape on a span", "a press on a track", "cancel from code"] {
        let mut rt = run(Setup::Rooms);
        let (x, y) = press_standup_and_drag(&mut rt);
        let after = center(&rt, "after");
        touch_and_lift(&mut rt, after);
        assert!(!rt.pressing());
        assert!(rt.state.spans.drag_id().is_some(), "{ends}");
        let drawn = rect(&rt, "rooms/row/standup");
        let birch = track_rect(&rt, "Birch");
        assert_eq!(drawn, [birch[0], birch[1], 90.0, 40.0], "{ends}");
        rt.pointer_move(x, y);
        for _ in 0..8 {
            rt.frame(FRAME);
            assert_eq!(rect(&rt, "rooms/row/standup"), drawn, "{ends}");
        }
        focus(&mut rt, "rooms/row/standup");
        plain(&mut rt, Key::Right);
        assert!(rt.state.heard.is_empty(), "{ends}");
        assert_eq!(said(&rt).0, "", "{ends}");
        match ends {
            "Escape on a span" => plain(&mut rt, Key::Escape),
            "a press on a track" => {
                pressed_at(&mut rt, 400.0, 30.0);
            }
            _ => rt.update(|s: &mut App, tx| spans(Setup::Rooms).cancel(s, tx)),
        }
        rt.frame(FRAME);
        assert_eq!(rt.state.spans.drag_id(), None, "{ends}");
        assert!(standup_at_its_start(&rt), "{ends}");
        let put_back = politely("Put back Standup, Atlas, 9:30 to 11:00.");
        assert_eq!(said(&rt), put_back, "{ends}");
        focus(&mut rt, "rooms/row/standup");
        plain(&mut rt, Key::Right);
        let later = hours("Atlas", "10:00", "11:30");
        assert_eq!(held(&rt, "standup"), later, "{ends}");
    }
}

#[test]
fn a_touch_off_the_board_drags_a_mouse_s_span_and_its_lift_commits() {
    let mut rt = run(Setup::Rooms);
    press_standup_and_drag(&mut rt);
    touch_and_lift(&mut rt, (600.0, 300.0));
    assert_eq!(rt.state.spans.drag_id(), None);
    assert_eq!(held(&rt, "standup"), hours("Birch", "15:30", "17:00"));
    assert_eq!(said(&rt), politely("Standup, Birch, 15:30 to 17:00."));
}

fn with_look(setup: Setup, look: Look) -> Runtime<App> {
    let mut rt = run(setup);
    rt.update(|s: &mut App, tx| {
        s.look = look;
        tx.instant();
    });
    rt.frame(FRAME);
    rt
}

fn shown(rt: &Runtime<App>) -> Option<Span<&'static str>> {
    rt.state.spans.draft(&rt.state.bookings)?.span
}

#[test]
fn a_held_drag_past_the_bounds_a_look_hovers_by_stays_drawn_and_takes_no_key() {
    let mut rt = with_look(Setup::Rooms, Look::HoverBounds);
    rt.state.spans.set_options(Options {
        step: 180.0,
        ..rt.state.spans.options()
    });
    rt.pointer_move(106.0, 30.0);
    rt.pointer_down(106.0, 30.0);
    rt.frame(FRAME);
    rt.pointer_move(112.0, 30.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(rt.pressing());
    let moved = Span::new("Atlas", at(9.0, 0.0), at(10.0, 30.0));
    assert_eq!(shown(&rt), Some(moved));
    assert_eq!(
        rect(&rt, "rooms/row/standup")[0],
        track_rect(&rt, "Atlas")[0]
    );
    plain(&mut rt, Key::Right);
    assert!(rt.state.heard.is_empty());
    rt.pointer_up(112.0, 30.0);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "9:00", "10:30"));
    let dropped = ("standup".to_owned(), Action::Move, Reason::Drag);
    assert_eq!(rt.state.heard, [dropped]);
}

#[test]
fn a_move_and_a_window_leave_in_one_frame_keep_a_held_drag_that_takes_no_key() {
    let mut rt = with_look(Setup::Rooms, Look::HoverBounds);
    let (x, y) = center(&rt, "rooms/row/standup");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 30.0, y);
    rt.pointer_leave();
    rt.frame(FRAME);
    assert!(rt.pressing());
    let moved = Span::new("Atlas", at(10.0, 0.0), at(11.0, 30.0));
    assert_eq!(shown(&rt), Some(moved));
    plain(&mut rt, Key::Left);
    assert!(rt.state.heard.is_empty());
    rt.pointer_up(x + 30.0, y);
    rt.frame(FRAME);
    assert_eq!(held(&rt, "standup"), hours("Atlas", "10:00", "11:30"));
}

#[test]
fn the_kit_s_own_hover_handlers_on_a_track_a_span_and_an_edge_hear_the_pointer() {
    let mut rt = with_look(Setup::Rooms, Look::HoverHeard);
    for (x, y) in [(400.0, 30.0), (75.0, 30.0), (33.0, 30.0), (630.0, 470.0)] {
        rt.pointer_move(x, y);
        rt.frame(FRAME);
    }
    for part in ["track", "span", "edge"] {
        let heard: Vec<bool> = (rt.state.hovered.iter())
            .filter(|(p, _)| *p == part)
            .map(|(_, inside)| *inside)
            .collect();
        assert_eq!(heard.first(), Some(&true), "{part}: {heard:?}");
        assert_eq!(heard.last(), Some(&false), "{part}: {heard:?}");
    }
}

#[test]
fn a_span_keyed_like_another_span_s_edge_keeps_its_own_element() {
    let mut rt = run(Setup::Rooms);
    rt.update(|s: &mut App, tx| {
        s.bookings[0].id = "meeting".to_owned();
        s.bookings[1].id = "meeting/start".to_owned();
        tx.instant();
    });
    rt.frame(FRAME);
    let alive = rt.elements().into_iter().filter(|e| !e.exiting);
    let keyed = alive.filter(|e| e.key.as_deref() == Some("rooms/row/meeting/start"));
    assert_eq!(keyed.count(), 1);
    let [x, _, w, _] = rect(&rt, "rooms/row/meeting");
    let [edge, _, thick, _] = rect(&rt, "rooms/row-start/meeting");
    assert_eq!((edge, thick), (x, 6.0));
    assert_eq!(rect(&rt, "rooms/row-end/meeting")[0], x + w - 6.0);
    focus(&mut rt, "rooms/row/meeting/start");
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "meeting/start"), hours("Birch", "13:30", "15:30"));
}

#[test]
fn a_press_just_inside_either_side_of_touching_spans_resizes_that_side() {
    let mut rt = run(Setup::Rooms);
    rt.update(|s: &mut App, tx| {
        s.bookings[1] = booking("next", "Next", "Atlas", at(11.0, 0.0), at(12.0, 0.0));
        tx.instant();
    });
    rt.frame(FRAME);
    let [line, y, ..] = rect(&rt, "rooms/row-start/next");
    assert_eq!(rect(&rt, "rooms/row-end/standup")[0], line - 6.0);
    let y = y + 20.0;
    assert_eq!(
        pressed_at(&mut rt, line - 1.0, y),
        on_edge("standup", Edge::End)
    );
    assert_eq!(
        pressed_at(&mut rt, line + 1.0, y),
        on_edge("next", Edge::Start)
    );

    let mut rt = run(Setup::Week);
    rt.update(|s: &mut App, tx| {
        (s.bookings[1].start, s.bookings[1].end) = (at(10.0, 0.0), at(11.0, 0.0));
        tx.instant();
    });
    rt.frame(FRAME);
    let [x, line, ..] = rect(&rt, "rooms/row-start/call");
    assert_eq!(rect(&rt, "rooms/row-end/gym")[1], line - 6.0);
    let x = x + 20.0;
    assert_eq!(
        pressed_at(&mut rt, x, line - 1.0),
        on_edge("gym", Edge::End)
    );
    assert_eq!(
        pressed_at(&mut rt, x, line + 1.0),
        on_edge("call", Edge::Start)
    );
}

const LENGTHS: [f64; 7] = [0.0, 1.0, 3.0, 6.0, 9.0, 12.0, 30.0];

fn alone(setup: Setup, length: f64, touching: bool) -> (Runtime<App>, &'static str) {
    let mut rt = run(setup);
    let (id, track) = match setup {
        Setup::Rooms => ("standup", "Atlas"),
        Setup::Week => ("gym", "Mon"),
    };
    rt.update(|s: &mut App, tx| {
        s.refuse = true;
        s.bookings.retain(|b| b.id == id);
        let end = s.bookings[0].start + length;
        s.bookings[0].end = end;
        if touching {
            s.bookings
                .push(booking("next", "Next", track, end, end + 60.0));
        }
        tx.instant();
    });
    rt.frame(FRAME);
    (rt, id)
}

fn along_and_across(rt: &Runtime<App>, setup: Setup, id: &str) -> (f32, f32) {
    let [x, y, w, h] = rect(rt, &format!("rooms/row/{id}"));
    match setup {
        Setup::Rooms => (x, y + h / 2.0),
        Setup::Week => (y, x + w / 2.0),
    }
}

fn target_runs_along(
    rt: &mut Runtime<App>,
    setup: Setup,
    id: &str,
    length: f32,
) -> Vec<Option<Target<String, &'static str>>> {
    let (line, across) = along_and_across(rt, setup, id);
    let mut runs: Vec<Option<Target<String, &'static str>>> = Vec::new();
    let mut offset = -7.75;
    while offset < length + 8.0 {
        let along = line + offset;
        let target = match setup {
            Setup::Rooms => pressed_at(rt, along, across),
            Setup::Week => pressed_at(rt, across, along),
        };
        if runs.last() != Some(&target) {
            runs.push(target);
        }
        offset += 0.5;
    }
    runs
}

fn on_span(key: &str) -> Option<Target<String, &'static str>> {
    Some(Target::Span(key.to_owned()))
}

#[test]
fn each_edge_lies_at_its_own_end_and_a_span_over_twelve_points_keeps_its_body() {
    let reach = [
        (0.0, 0.0, 6.0),
        (1.0, 0.5, 6.0),
        (3.0, 1.5, 6.0),
        (6.0, 0.0, 3.0),
        (9.0, 0.0, 4.5),
        (12.0, 0.0, 6.0),
        (30.0, 0.0, 6.0),
    ];
    for setup in [Setup::Rooms, Setup::Week] {
        for (length, from, to) in reach {
            let (mut rt, id) = alone(setup, length, false);
            let (line, _) = along_and_across(&rt, setup, id);
            let length = length as f32;
            let axis = usize::from(setup == Setup::Week);
            let start = rect(&rt, &format!("rooms/row-start/{id}"));
            let end = rect(&rt, &format!("rooms/row-end/{id}"));
            let stretch = |r: [f32; 4]| (r[axis] - line, r[axis] + r[axis + 2] - line);
            assert_eq!(stretch(start), (from, to), "{length}");
            assert_eq!(stretch(end), (length - to, length - from), "{length}");
            let track = Some(Target::Track(match setup {
                Setup::Rooms => "Atlas",
                Setup::Week => "Mon",
            }));
            let (start, end) = (on_edge(id, Edge::Start), on_edge(id, Edge::End));
            let expected = match length {
                l if l < 6.0 => vec![track.clone(), end, start, track],
                l if l <= 12.0 => vec![track.clone(), start, end, track],
                _ => vec![track.clone(), start, on_span(id), end, track],
            };
            assert_eq!(
                target_runs_along(&mut rt, setup, id, length),
                expected,
                "{length}"
            );
        }
    }
}

#[test]
fn the_later_of_touching_spans_covers_only_a_collapsed_span_s_start_edge() {
    for setup in [Setup::Rooms, Setup::Week] {
        for length in LENGTHS {
            let (mut rt, id) = alone(setup, length, true);
            let track = Some(Target::Track(match setup {
                Setup::Rooms => "Atlas",
                Setup::Week => "Mon",
            }));
            let (start, end) = (on_edge(id, Edge::Start), on_edge(id, Edge::End));
            let next = [on_edge("next", Edge::Start), on_span("next")];
            let ours = match length {
                // stack_spans gives a collapsed span that starts where a longer one starts
                // its own lane, so on the week the next span lies beside it.
                0.0 if setup == Setup::Week => vec![track.clone(), end, start, track],
                0.0 => vec![track, end],
                l if l < 6.0 => vec![track, end, start],
                l if l <= 12.0 => vec![track, start, end],
                _ => vec![track, start, on_span(id), end],
            };
            let expected: Vec<_> = match (setup, length) {
                (Setup::Week, 0.0) => ours,
                _ => ours.into_iter().chain(next).collect(),
            };
            let runs = target_runs_along(&mut rt, setup, id, length as f32);
            assert_eq!(runs, expected, "{length}");
        }
    }
}

#[test]
fn a_collapsed_span_resizes_from_either_edge() {
    let cases = [
        (Setup::Rooms, Edge::End, 60.0, ("Atlas", "9:30", "10:30")),
        (Setup::Rooms, Edge::Start, -30.0, ("Atlas", "9:00", "9:30")),
        (Setup::Week, Edge::End, 60.0, ("Mon", "9:00", "10:00")),
        (Setup::Week, Edge::Start, -60.0, ("Mon", "8:00", "9:00")),
    ];
    for (setup, edge, by, (track, from, to)) in cases {
        let (mut rt, id) = alone(setup, 0.0, false);
        rt.state.refuse = false;
        let name = match edge {
            Edge::Start => "row-start",
            Edge::End => "row-end",
        };
        let (x, y) = center(&rt, &format!("rooms/{name}/{id}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(FRAME);
        assert_eq!(rt.state.spans.pressed().cloned(), on_edge(id, edge));
        let (x, y) = match setup {
            Setup::Rooms => (x + by, y),
            Setup::Week => (x, y + by),
        };
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        assert_eq!(held(&rt, id), hours(track, from, to), "{edge:?}");
        assert_eq!(rt.state.heard.last().map(|h| h.1), Some(Action::Resize));
    }
}

#[test]
fn a_booking_the_app_removes_mid_drag_is_not_put_back_at_the_release() {
    let mut rt = run(Setup::Rooms);
    let (x, y) = press_standup_and_drag(&mut rt);
    rt.update(|s: &mut App, tx| {
        s.bookings.remove(0);
        tx.instant();
    });
    rt.frame(FRAME);
    rt.pointer_up(x + 60.0, y);
    rt.frame(FRAME);
    assert_eq!(said(&rt).0, "");
    assert!(rt.state.heard.is_empty());
    assert_eq!(rt.state.spans.drag_id(), None);
    assert_eq!(rt.state.bookings.len(), 1);
}

thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Eq)]
struct CountedTrack(usize);

impl std::hash::Hash for CountedTrack {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for CountedTrack {
    fn eq(&self, other: &Self) -> bool {
        COMPARED.set(COMPARED.get() + 1);
        self.0 == other.0
    }
}

impl std::fmt::Display for CountedTrack {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Wide {
    rows: Vec<Numbered>,
    spans: Model<usize, CountedTrack>,
    tracks: usize,
}

struct Numbered(usize, Span<CountedTrack>);

impl Item for Numbered {
    type Key = usize;
    fn key(&self) -> usize {
        self.0
    }
    fn label(&self) -> &str {
        "booking"
    }
}

impl Ranged for Numbered {
    type Track = CountedTrack;
    fn span(&self) -> Span<CountedTrack> {
        self.1.clone()
    }
}

fn wide(s: &Wide, cx: &mut Cx<Wide>) -> El {
    let spans = Spans::new("wide", lens!(Wide => rows, spans), |s: &Wide| {
        (0..s.tracks).map(CountedTrack).collect()
    })
    .label(|_, _, _| "booking".into());
    let tracks = spans.view(s, cx, LayoutDirection::LeftToRight);
    row().children(tracks.into_iter().map(|(_, t)| t.size(50.0, 100.0)))
}

#[test]
fn a_view_compares_tracks_a_number_of_times_linear_in_the_tracks() {
    for tracks in [10, 100, 400] {
        let wide_board = Wide {
            rows: vec![],
            spans: Model::new(Options::default()),
            tracks,
        };
        let size = ((tracks * 50) as f32, 100.0);
        let mut rt = Runtime::new(wide_board, wide, size, Env::default());
        for _ in 0..3 {
            rt.frame(FRAME);
        }
        COMPARED.set(0);
        rt.update(|_, tx| tx.instant());
        rt.frame(FRAME);
        assert!(
            COMPARED.get() <= 2 * tracks,
            "{tracks} tracks, {} compared",
            COMPARED.get()
        );
    }
}
