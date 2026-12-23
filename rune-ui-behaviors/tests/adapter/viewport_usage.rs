//! `Viewport` driven through Rune, and this crate's five pointer widgets on its plane, panned and
//! at 200%. A pane point is written as `at(&rt, x, y)`, and the canvas shows the point
//! (100, 50) at its top left corner, so a canvas point is at `((x - 100) * 2, (y - 50) * 2)`.

use crate::common;

use common::drive::{FRAME, center, focus, focused, key, plain, rect, states};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{
    Cx, Direction, DragAutoScroll, El, Env, Key, KeyEvent, MagnifyEvent, Mods, PointerButton,
    Runtime, ScrollSpec, TouchPhase, Tx, WheelEvent, col, el,
};
use rune_ui_behaviors::{
    Area, AreaState, Lasso, LassoState, Move, Resize, ResizeState, Spans, Viewport, lens,
};
use ui_behaviors::area::Reason as AreaReason;
use ui_behaviors::moving::{Options as MoveOptions, Piece};
use ui_behaviors::number::Grid;
use ui_behaviors::resize::{Handle, Options as ResizeOptions, Resizable};
use ui_behaviors::spans::{Action as SpanAction, Axis, Options as SpanOptions, Ranged, Span};
use ui_behaviors::viewport::{Limits, Padding};
use ui_behaviors::{
    Area as AreaModel, Item, Lasso as LassoModel, LayoutDirection, Move as MoveModel, Point, Rect,
    Resize as ResizeModel, Spans as SpansModel, Viewport as Model,
};

const PANE: [f32; 2] = [400.0, 300.0];
const CANVAS: [f32; 2] = [2000.0, 1500.0];
const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};
const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};
const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

#[derive(Clone, Copy)]
struct Card {
    name: &'static str,
    rect: Rect,
}

impl Item for Card {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

impl Piece for Card {
    fn position(&self) -> Point {
        Point::new(self.rect.x, self.rect.y)
    }
}

impl Resizable for Card {
    fn rect(&self) -> Rect {
        self.rect
    }
}

#[derive(Clone, Copy)]
struct Booking {
    name: &'static str,
    track: &'static str,
    start: f64,
    end: f64,
}

impl Item for Booking {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

impl Ranged for Booking {
    type Track = &'static str;
    fn span(&self) -> Span<&'static str> {
        Span::new(self.track, self.start, self.end)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Plane {
    Cards,
    Move,
    Resize,
    Lasso,
    Area,
    Spans,
}

struct App {
    plane: Plane,
    view: Model,
    padding: Option<Padding>,
    own_words: bool,
    in_a_page: bool,
    right_to_left: bool,
    cards: Vec<Card>,
    presses: Vec<&'static str>,
    keys_past: Vec<Key>,
    moving: MoveModel<&'static str>,
    resize: ResizeState<&'static str>,
    lasso: LassoState<&'static str>,
    selected: Vec<&'static str>,
    value: Point,
    area: AreaState,
    area_reasons: Vec<AreaReason>,
    bookings: Vec<Booking>,
    spans: SpansModel<&'static str, &'static str>,
    span_changes: Vec<(SpanAction, &'static str, f64, f64)>,
}

fn viewport(s: &App) -> Viewport<App> {
    let viewport = Viewport::new("canvas", lens!(App => view));
    let viewport = match s.padding {
        Some(padding) => viewport.padding(padding),
        None => viewport,
    };
    match s.own_words {
        true => viewport.message(|_, zoom| format!("{zoom} times")),
        false => viewport,
    }
}

fn card(s: &App, card: &Card) -> El {
    let Rect { x, y, w, h } = card.rect;
    let name = card.name;
    let el = el()
        .role("button")
        .label(name)
        .focusable(true)
        .absolute(x as f32, y as f32)
        .size(w as f32, h as f32);
    let el = match name {
        "Plain" => el.focusable(false),
        "Middle" => el.on_middle_press(move |s: &mut App| s.presses.push(name)),
        _ => el.on_press(move |s: &mut App| s.presses.push(name)),
    };
    let el = match name {
        "Wide" => {
            let inner = el_button("inner", 560.0, 20.0);
            el.child(viewport(s).item("inner", inner))
        }
        "List" => {
            let row = el_button("row", 0.0, 400.0).key("row");
            let rows = col().size(60.0, 420.0).child(row);
            el.focusable(false)
                .child(rows)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .on_wheel(|_: &mut App, ev: WheelEvent, tx: &mut Tx| {
                    if !(ev.mods.cmd || ev.mods.ctrl) {
                        tx.forward_wheel_to("List");
                    }
                    false
                })
        }
        _ => el,
    };
    viewport(s).item(name, el)
}

fn el_button(label: &'static str, x: f32, y: f32) -> El {
    el().role("button")
        .label(label)
        .focusable(true)
        .absolute(x, y)
        .size(30.0, 20.0)
}

fn plane(s: &App, cx: &mut Cx<App>) -> El {
    let [w, h] = CANVAS;
    match s.plane {
        Plane::Cards => el().children(s.cards.iter().map(|c| card(s, c))),
        Plane::Move => {
            let viewport = viewport(s);
            Move::new("board", lens!(App => cards, moving))
                .scale(|s: &App| s.view.zoom())
                .item(move |_, item| {
                    let look = el().size(40.0, 40.0);
                    viewport.item(&format!("board/row/{}", item.key), look)
                })
                .on_move(|s: &mut App, moved, _, _: &mut Tx| {
                    for (key, to) in moved {
                        let card = s.cards.iter_mut().find(|c| c.name == key).unwrap();
                        (card.rect.x, card.rect.y) = (to.x, to.y);
                    }
                    true
                })
                .view(s, cx, "Board")
        }
        Plane::Resize => {
            let viewport = viewport(s);
            Resize::new("boxes", lens!(App => cards, resize))
                .handles(&[Handle::SouthEast])
                .scale(|s: &App| s.view.zoom())
                .item(move |_, view| viewport.item(&format!("boxes/row/{}", view.key), el()))
                .on_resize(|s: &mut App, key, rect, _, _: &mut Tx| {
                    s.cards.iter_mut().find(|c| c.name == key).unwrap().rect = rect;
                    true
                })
                .view(s, cx, "Boxes")
        }
        Plane::Lasso => Lasso::new("shapes", lens!(App => cards, lasso))
            .item(|s: &App, item| {
                let Rect { x, y, w, h } = (s.cards.iter().find(|c| c.name == *item.key))
                    .map_or(Rect::default(), |c| c.rect);
                el().absolute(x as f32, y as f32).size(w as f32, h as f32)
            })
            .on_select(|s: &mut App, keys, _: &mut Tx| {
                s.selected = keys;
                true
            })
            .view(s, cx, "Shapes"),
        Plane::Area => {
            let surface = el().absolute(120.0, 80.0).size(100.0, 50.0);
            let pad = Area::new("pad", lens!(App => area), |s: &App| s.value)
                .on_change(|s: &mut App, change, _: &mut Tx| {
                    s.value = change.value;
                    s.area_reasons.push(change.reason);
                    true
                })
                .view(s, cx, "Mix", LayoutDirection::LeftToRight, surface);
            el().child(viewport(s).item("pad", pad))
        }
        Plane::Spans => {
            let viewport = viewport(s);
            let tracks = Spans::new("rooms", lens!(App => bookings, spans), |_: &App| {
                vec!["Atlas", "Birch"]
            })
            .create(|_, _| Some("New"))
            .span(move |_, span| viewport.item(&format!("rooms/row/{}", span.key), el()))
            .on_change(|s: &mut App, change, _: &mut Tx| {
                let to = change.span;
                s.span_changes
                    .push((change.action, to.track, to.start, to.end));
                if let Some(b) = s.bookings.iter_mut().find(|b| b.name == change.key) {
                    (b.track, b.start, b.end) = (to.track, to.start, to.end);
                }
                true
            })
            .view(s, cx, LayoutDirection::LeftToRight);
            let tracks = tracks.into_iter().map(|(_, t)| t.size(480.0, 40.0));
            el().child(col().absolute(100.0, 50.0).children(tracks))
        }
    }
    .size(w, h)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let plane = plane(s, cx);
    let pane = viewport(s)
        .view(s, cx, "Canvas", plane)
        .size(PANE[0], PANE[1])
        .chain_on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.keys_past.push(ev.key.clone());
            false
        });
    let button = |name: &'static str, press: fn(&mut App, &mut Tx)| {
        el().key(name)
            .role("button")
            .label(name)
            .size(40.0, 20.0)
            .on_press(press)
    };
    let above = if s.in_a_page { 400.0 } else { 0.0 };
    let page = col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(el().size(10.0, above))
        .child(pane)
        .child(el().key("after").focusable(true).size(10.0, 10.0))
        .child(button("in", |s, tx| viewport(s).zoom_by(1.25, tx)))
        .child(button("in twice", |s, tx| {
            viewport(s).zoom_by(1.25, tx);
            viewport(s).zoom_by(1.25, tx);
        }))
        .child(button("fit", |s, tx| {
            viewport(s).fit(Rect::new(1000.0, 800.0, 200.0, 100.0), tx);
        }));
    if !s.in_a_page {
        return page;
    }
    let scrolls = col()
        .key("page")
        .size(640.0, 200.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_drag_auto_scroll(
            DragAutoScroll::default().on_pointer_drag(s.moving.draft().is_some()),
        )
        .child(page)
        .child(el().size(10.0, 2000.0));
    match s.right_to_left {
        true => col().dir(Direction::Rtl).child(scrolls),
        false => col().child(scrolls),
    }
}

const CARDS: [Card; 4] = [
    Card {
        name: "Near",
        rect: Rect {
            x: 120.0,
            y: 80.0,
            w: 40.0,
            h: 40.0,
        },
    },
    Card {
        name: "Edge",
        rect: Rect {
            x: 280.0,
            y: 80.0,
            w: 40.0,
            h: 40.0,
        },
    },
    Card {
        name: "Far",
        rect: Rect {
            x: 900.0,
            y: 700.0,
            w: 60.0,
            h: 40.0,
        },
    },
    Card {
        name: "Plain",
        rect: Rect {
            x: 200.0,
            y: 140.0,
            w: 40.0,
            h: 40.0,
        },
    },
];

fn app(plane: Plane) -> App {
    let mut view = Model::default();
    view.set(Point::new(100.0, 50.0), 2.0);
    let hundred = Grid::new(0.0, 100.0, 1.0).unwrap();
    App {
        plane,
        view,
        padding: None,
        own_words: false,
        in_a_page: false,
        right_to_left: false,
        cards: CARDS.to_vec(),
        presses: Vec::new(),
        keys_past: Vec::new(),
        moving: MoveModel::new(MoveOptions {
            step: 5.0,
            large_step: None,
        }),
        resize: ResizeState::new(ResizeModel::new(ResizeOptions {
            step: 5.0,
            large_step: None,
        })),
        lasso: LassoState::new(LassoModel::new()),
        selected: Vec::new(),
        value: Point::new(50.0, 50.0),
        area: AreaState::new(AreaModel::new(hundred.clone(), hundred)),
        area_reasons: Vec::new(),
        bookings: vec![Booking {
            name: "Standup",
            track: "Atlas",
            start: 30.0,
            end: 120.0,
        }],
        spans: SpansModel::new(SpanOptions {
            min: 0.0,
            max: 480.0,
            step: 30.0,
            axis: Axis::X,
            ..SpanOptions::default()
        }),
        span_changes: Vec::new(),
    }
}

fn run_app(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (640.0, 480.0), Env::default());
    tick(&mut rt);
    rt
}

fn run(plane: Plane) -> Runtime<App> {
    run_app(app(plane))
}

fn tick(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

fn at(rt: &Runtime<App>, x: f32, y: f32) -> (f32, f32) {
    let [left, top, _, _] = rect(rt, "canvas");
    (left + x, top + y)
}

/// Where `key` is drawn, from the pane's top left.
fn in_pane(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    let ([left, top, _, _], [x, y, w, h]) = (rect(rt, "canvas"), rect(rt, key));
    [x - left, y - top, w, h]
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

#[track_caller]
fn assert_in_pane(rt: &Runtime<App>, key: &str, expected: [f32; 4]) {
    let drawn = in_pane(rt, key);
    assert!(close(drawn, expected), "{key}: {drawn:?}, not {expected:?}");
}

fn drag_with(rt: &mut Runtime<App>, button: PointerButton, from: (f32, f32), by: (f32, f32)) {
    press_with(rt, button, from, by);
    rt.button_up(from.0 + by.0, from.1 + by.1, button);
    tick(rt);
}

fn press_with(rt: &mut Runtime<App>, button: PointerButton, from: (f32, f32), by: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.frame(FRAME);
    rt.button_down(from.0, from.1, button);
    rt.frame(FRAME);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        rt.pointer_move(from.0 + by.0 * t, from.1 + by.1 * t);
        rt.frame(FRAME);
    }
}

fn drag(rt: &mut Runtime<App>, from: (f32, f32), by: (f32, f32)) {
    drag_with(rt, PointerButton::Primary, from, by);
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    drag(rt, (x, y), (0.0, 0.0));
}

fn wheel(rt: &mut Runtime<App>, to: (f32, f32), delta: (f32, f32), mods: Mods) {
    rt.pointer_move(to.0, to.1);
    let ev = WheelEvent::new(delta.0, delta.1).mods(mods);
    rt.wheel_event(ev.at(to.0, to.1));
    tick(rt);
}

/// What the window's announcer holds, and whether it reads politely.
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

fn silent(rt: &Runtime<App>) -> bool {
    said(rt).0.is_empty()
}

fn origin(rt: &Runtime<App>) -> (f64, f64) {
    let Point { x, y } = rt.state.view.origin();
    (x, y)
}

#[test]
fn a_drag_moves_an_item_with_the_pointer_and_drops_it_under_it() {
    let mut rt = run(Plane::Move);
    let from = center(&rt, "board/row/Near");
    assert_in_pane(&rt, "board/row/Near", [40.0, 60.0, 80.0, 80.0]);
    press_with(&mut rt, PointerButton::Primary, from, (60.0, 30.0));
    assert_in_pane(&rt, "board/row/Near", [100.0, 90.0, 80.0, 80.0]);
    rt.pointer_up(from.0 + 60.0, from.1 + 30.0);
    tick(&mut rt);
    assert_in_pane(&rt, "board/row/Near", [100.0, 90.0, 80.0, 80.0]);
    assert_eq!(rt.state.cards[0].rect, Rect::new(150.0, 95.0, 40.0, 40.0));
    assert_eq!(origin(&rt), (100.0, 50.0), "the item took the drag");
}

#[test]
fn a_nudge_moves_an_item_a_step_of_the_canvas_and_focus_brings_a_far_one_into_view() {
    let mut rt = run(Plane::Move);
    focus(&mut rt, "board/row/Near");
    key(&mut rt, Key::Right, ALT);
    assert_in_pane(&rt, "board/row/Near", [50.0, 60.0, 80.0, 80.0]);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "board/row/Edge(ring)");
    assert_in_pane(&rt, "board/row/Edge", [296.0, 60.0, 80.0, 80.0]);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "board/row/Far(ring)");
    assert_in_pane(&rt, "board/row/Far", [296.0, 196.0, 80.0, 80.0]);
}

#[test]
fn nudges_past_the_pane_s_edge_pan_nothing() {
    let mut rt = run(Plane::Move);
    focus(&mut rt, "board/row/Edge");
    let before = origin(&rt);
    for _ in 0..5 {
        key(&mut rt, Key::Right, ALT);
    }
    assert_eq!(origin(&rt), before);
    assert_in_pane(&rt, "board/row/Edge", [346.0, 60.0, 80.0, 80.0]);
}

/// Where the pointer holds a move's item, its middle, or a resize's box, its corner, from the
/// pane's top left.
fn held(rt: &Runtime<App>) -> [f32; 2] {
    match rt.state.plane {
        Plane::Resize => {
            let [x, y, w, h] = in_pane(rt, "boxes/row/Near");
            [x + w, y + h]
        }
        _ => {
            let [x, y, w, h] = in_pane(rt, "board/row/Near");
            [x + w / 2.0, y + h / 2.0]
        }
    }
}

/// How far what is held is from the pointer, which is at `at` in the window.
fn off(rt: &Runtime<App>, at: (f32, f32)) -> [f32; 2] {
    let ([x, y], [left, top, _, _]) = (held(rt), rect(rt, "canvas"));
    [x + left - at.0, y + top - at.1]
}

#[track_caller]
fn assert_off(rt: &Runtime<App>, at: (f32, f32), expected: [f32; 2]) {
    let off = off(rt, at);
    let near = off.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.1);
    assert!(near, "{off:?} from the pointer, not {expected:?}");
}

/// Drags what is held 40 points to the right, and gives where the pointer is.
fn pick_up(rt: &mut Runtime<App>) -> (f32, f32) {
    let [x, y] = held(rt);
    let from = at(rt, x, y);
    press_with(rt, PointerButton::Primary, from, (40.0, 0.0));
    (from.0 + 40.0, from.1)
}

#[test]
fn a_wheel_during_a_move_or_a_resize_leaves_it_behind_until_the_pointer_s_next_move() {
    for plane in [Plane::Move, Plane::Resize] {
        let mut rt = run(plane);
        let pointer = pick_up(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
        wheel(&mut rt, pointer, (-30.0, 0.0), Mods::default());
        assert_off(&rt, pointer, [-30.0, 0.0]);
        let pointer = (pointer.0 + 10.0, pointer.1);
        rt.pointer_move(pointer.0, pointer.1);
        tick(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
        rt.pointer_up(pointer.0, pointer.1);
        tick(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
    }
}

#[test]
fn an_item_released_right_after_a_wheel_lands_where_the_wheel_left_it() {
    let mut rt = run(Plane::Move);
    let pointer = pick_up(&mut rt);
    wheel(&mut rt, pointer, (-30.0, 0.0), Mods::default());
    rt.pointer_up(pointer.0, pointer.1);
    tick(&mut rt);
    assert_off(&rt, pointer, [-30.0, 0.0]);
    assert_eq!(rt.state.cards[0].rect.x, 140.0);
}

/// Lets a drop land where the pointer leaves it, to a thousandth.
fn land_anywhere(rt: &mut Runtime<App>) {
    rt.update(|s, _| {
        let (step, large_step) = (0.001, None);
        s.moving.set_options(MoveOptions { step, large_step });
        s.resize.set_options(ResizeOptions { step, large_step });
    });
    tick(rt);
}

#[test]
fn a_zoom_during_a_move_or_a_resize_leaves_it_under_the_pointer_where_a_release_drops_it() {
    for plane in [Plane::Move, Plane::Resize] {
        let mut rt = run(plane);
        land_anywhere(&mut rt);
        let mut pointer = pick_up(&mut rt);
        for turn in [20.0, -50.0] {
            wheel(&mut rt, pointer, (0.0, turn), CMD);
            assert_off(&rt, pointer, [0.0, 0.0]);
            pointer = (pointer.0 + 7.0, pointer.1 + 5.0);
            rt.pointer_move(pointer.0, pointer.1);
            tick(&mut rt);
            assert_off(&rt, pointer, [0.0, 0.0]);
        }
        rt.pointer_up(pointer.0, pointer.1);
        tick(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
    }
}

#[test]
fn a_zoom_between_the_press_and_the_pickup_leaves_the_item_under_the_pointer() {
    for plane in [Plane::Move, Plane::Resize] {
        let mut rt = run(plane);
        land_anywhere(&mut rt);
        let [x, y] = held(&rt);
        let from = at(&rt, x, y);
        press_with(&mut rt, PointerButton::Primary, from, (0.0, 0.0));
        wheel(&mut rt, from, (0.0, 50.0), CMD);
        rt.pointer_move(from.0 + 2.0, from.1);
        tick(&mut rt);
        assert_off(&rt, from, [0.0, 0.0]);
        let pointer = (from.0 + 4.0, from.1);
        rt.pointer_move(pointer.0, pointer.1);
        tick(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
        rt.pointer_up(pointer.0, pointer.1);
        tick(&mut rt);
        assert_off(&rt, pointer, [0.0, 0.0]);
    }
}

#[test]
fn a_zoom_and_a_move_in_one_frame_leave_the_item_under_the_pointer() {
    for plane in [Plane::Move, Plane::Resize] {
        let mut rt = run(plane);
        let (x, y) = pick_up(&mut rt);
        rt.wheel_event(WheelEvent::new(0.0, 20.0).mods(CMD).at(x, y));
        rt.pointer_move(x + 1.0, y);
        tick(&mut rt);
        // The zoom is about where the pointer was before its last point, drawn at the zoom after.
        let [off_x, off_y] = off(&rt, (x + 1.0, y));
        assert!(off_x.abs() < 1.0 && off_y.abs() < 0.1, "{off_x} {off_y}");
        rt.pointer_move(x + 2.0, y);
        tick(&mut rt);
        assert_off(&rt, (x + 2.0, y), [0.0, 0.0]);
    }
}

#[test]
fn an_item_held_at_the_pane_s_edge_stays_under_the_pointer_over_a_canvas_that_waits() {
    let mut rt = run(Plane::Move);
    let from = center(&rt, "board/row/Near");
    press_with(&mut rt, PointerButton::Primary, from, (310.0, 0.0));
    for _ in 0..60 {
        rt.frame(FRAME);
    }
    assert_in_pane(&rt, "board/row/Near", [350.0, 60.0, 80.0, 80.0]);
    assert_eq!(origin(&rt), (100.0, 50.0));
    rt.pointer_up(from.0 + 310.0, from.1);
    tick(&mut rt);
    assert_in_pane(&rt, "board/row/Near", [350.0, 60.0, 80.0, 80.0]);
}

#[test]
fn an_item_held_at_the_edge_of_a_page_that_scrolls_stays_under_the_pointer_and_lands_there() {
    let mut app = app(Plane::Move);
    app.in_a_page = true;
    let mut rt = run_app(app);
    rt.update(|_, tx| tx.scroll_to_instant("page", 0.0, 400.0));
    tick(&mut rt);
    let top = rect(&rt, "canvas")[1];
    let from = center(&rt, "board/row/Near");
    let pointer = (from.0, 190.0);
    let by = (0.0, pointer.1 - from.1);
    press_with(&mut rt, PointerButton::Primary, from, by);
    for _ in 0..5 {
        rt.frame(FRAME);
        assert_off(&rt, pointer, [0.0, 0.0]);
    }
    let scrolled = top - rect(&rt, "canvas")[1];
    assert!(scrolled > 20.0, "the page scrolled {scrolled}");
    assert_eq!(origin(&rt), (100.0, 50.0), "the canvas stayed");
    rt.pointer_up(pointer.0, pointer.1);
    tick(&mut rt);
    let [x, y] = off(&rt, pointer);
    let half_a_step = 2.5 * 2.0;
    assert!(x.abs() < 0.1 && y.abs() <= half_a_step, "{x} {y}");
}

#[test]
fn a_drag_on_a_corner_resizes_a_box_with_the_pointer() {
    let mut rt = run(Plane::Resize);
    let from = center(&rt, "boxes/row/Near/se");
    press_with(&mut rt, PointerButton::Primary, from, (40.0, 20.0));
    assert_in_pane(&rt, "boxes/row/Near", [40.0, 60.0, 120.0, 100.0]);
    rt.pointer_up(from.0 + 40.0, from.1 + 20.0);
    tick(&mut rt);
    assert_eq!(rt.state.cards[0].rect, Rect::new(120.0, 80.0, 60.0, 50.0));
    assert_eq!(origin(&rt), (100.0, 50.0), "the corner took the drag");
}

#[test]
fn focus_on_a_far_box_s_handle_brings_the_whole_box_and_the_handle_into_view() {
    let mut rt = run(Plane::Resize);
    focus(&mut rt, "boxes/row/Far/se");
    assert_eq!(focused(&rt), "boxes/row/Far/se(ring)");
    let [x, y, w, h] = in_pane(&rt, "boxes/row/Far");
    assert!(x >= 0.0 && y >= 0.0 && x + w <= PANE[0] && y + h <= PANE[1]);
    let [x, y, w, h] = in_pane(&rt, "boxes/row/Far/se");
    assert!(
        x + w <= PANE[0] - 23.9 && y + h <= PANE[1] - 23.9,
        "{x} {y}"
    );
}

#[test]
fn a_primary_drag_on_a_lasso_s_surface_selects_and_a_middle_one_pans() {
    let mut rt = run(Plane::Lasso);
    let from = at(&rt, 10.0, 10.0);
    press_with(&mut rt, PointerButton::Primary, from, (140.0, 140.0));
    assert_in_pane(&rt, "shapes/lasso", [10.0, 10.0, 140.0, 140.0]);
    rt.pointer_up(from.0 + 140.0, from.1 + 140.0);
    tick(&mut rt);
    assert_eq!(rt.state.selected, ["Near"]);
    assert_eq!(origin(&rt), (100.0, 50.0));
    drag_with(&mut rt, PointerButton::Middle, from, (140.0, 140.0));
    assert_eq!(origin(&rt), (30.0, -20.0));
    assert_eq!(rt.state.selected, ["Near"]);
}

#[test]
fn a_press_and_a_drag_on_an_area_pick_the_value_under_the_pointer() {
    let mut rt = run(Plane::Area);
    let from = at(&rt, 90.0, 80.0);
    press_with(&mut rt, PointerButton::Primary, from, (0.0, 0.0));
    assert_eq!(rt.state.value, Point::new(25.0, 80.0));
    rt.pointer_move(from.0 + 100.0, from.1 + 60.0);
    tick(&mut rt);
    assert_eq!(rt.state.value, Point::new(75.0, 20.0));
    rt.pointer_up(from.0 + 100.0, from.1 + 60.0);
    tick(&mut rt);
    assert_eq!(
        rt.state.area_reasons,
        [AreaReason::TrackPress, AreaReason::Drag]
    );
    assert_eq!(origin(&rt), (100.0, 50.0), "the surface took the drag");
}

#[test]
fn focus_on_an_area_out_of_sight_brings_the_whole_surface_into_view() {
    let mut rt = run(Plane::Area);
    drag_with(
        &mut rt,
        PointerButton::Middle,
        (200.0, 200.0),
        (-300.0, -200.0),
    );
    assert_eq!(origin(&rt), (250.0, 150.0));
    focus(&mut rt, "pad/thumb");
    assert_in_pane(&rt, "pad", [24.0, 24.0, 200.0, 100.0]);
}

#[test]
fn a_drag_moves_a_span_along_its_track_and_to_another() {
    let mut rt = run(Plane::Spans);
    assert_in_pane(&rt, "rooms/row/Standup", [60.0, 0.0, 180.0, 80.0]);
    let from = at(&rt, 150.0, 40.0);
    press_with(&mut rt, PointerButton::Primary, from, (120.0, 80.0));
    assert_in_pane(&rt, "rooms/row/Standup", [180.0, 80.0, 180.0, 80.0]);
    rt.pointer_up(from.0 + 120.0, from.1 + 80.0);
    tick(&mut rt);
    assert_eq!(
        rt.state.span_changes,
        [(SpanAction::Move, "Birch", 90.0, 180.0)]
    );
    assert_eq!(origin(&rt), (100.0, 50.0), "the span took the drag");
}

#[test]
fn a_drag_draws_a_span_on_a_track_and_another_resizes_one_by_its_edge() {
    let mut rt = run(Plane::Spans);
    let from = at(&rt, 248.0, 40.0);
    drag(&mut rt, from, (104.0, 0.0));
    let edge = at(&rt, 238.0, 40.0);
    drag(&mut rt, edge, (-60.0, 0.0));
    assert_eq!(
        rt.state.span_changes,
        [
            (SpanAction::Draw, "Atlas", 120.0, 180.0),
            (SpanAction::Resize, "Atlas", 30.0, 90.0)
        ]
    );
}

#[test]
fn focus_on_a_span_out_of_sight_brings_it_into_view() {
    let mut app = app(Plane::Spans);
    (app.bookings[0].start, app.bookings[0].end) = (390.0, 480.0);
    let mut rt = run_app(app);
    focus(&mut rt, "rooms/row/Standup");
    assert_eq!(focused(&rt), "rooms/row/Standup(ring)");
    let [x, _, w, _] = in_pane(&rt, "rooms/row/Standup");
    assert_eq!((x, w), (196.0, 180.0));
}

#[test]
fn a_drag_on_the_pane_or_a_card_with_no_press_pans_with_the_pointer_and_presses_nothing() {
    let mut rt = run(Plane::Cards);
    let from = at(&rt, 10.0, 90.0);
    let (x, y) = center(&rt, "Near");
    let onto_a_card = (x - from.0, y - from.1);
    drag(&mut rt, from, onto_a_card);
    assert_eq!(
        origin(&rt),
        (
            100.0 - f64::from(onto_a_card.0) / 2.0,
            50.0 - f64::from(onto_a_card.1) / 2.0
        )
    );
    let before = origin(&rt);
    let on_plain = center(&rt, "Plain");
    drag(&mut rt, on_plain, (-20.0, -10.0));
    assert_eq!(origin(&rt), (before.0 + 10.0, before.1 + 5.0));
    assert!(rt.state.presses.is_empty(), "{:?}", rt.state.presses);
    click(&mut rt, "Near");
    assert_eq!(rt.state.presses, ["Near"]);
    assert_eq!(origin(&rt), (before.0 + 10.0, before.1 + 5.0));
    assert!(silent(&rt));
}

#[test]
fn the_middle_button_pans_over_a_card_and_presses_nothing() {
    let mut rt = run(Plane::Cards);
    let from = center(&rt, "Near");
    drag_with(&mut rt, PointerButton::Middle, from, (30.0, -10.0));
    assert_eq!(origin(&rt), (85.0, 55.0));
    drag_with(&mut rt, PointerButton::Middle, from, (0.0, 0.0));
    assert_eq!(origin(&rt), (85.0, 55.0));
    assert!(rt.state.presses.is_empty(), "{:?}", rt.state.presses);
}

#[test]
fn a_middle_drag_on_a_card_with_a_middle_press_is_the_card_s() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, _| s.cards[0].name = "Middle");
    tick(&mut rt);
    let from = center(&rt, "Middle");
    drag_with(&mut rt, PointerButton::Middle, from, (10.0, 0.0));
    assert_eq!(rt.state.presses, ["Middle"]);
    assert_eq!(origin(&rt), (100.0, 50.0));
}

#[test]
fn a_wheel_during_a_pan_adds_to_it_and_escape_keeps_where_it_got() {
    let mut rt = run(Plane::Cards);
    let from = at(&rt, 10.0, 200.0);
    press_with(&mut rt, PointerButton::Primary, from, (40.0, 0.0));
    wheel(
        &mut rt,
        (from.0 + 40.0, from.1),
        (0.0, -20.0),
        Mods::default(),
    );
    rt.pointer_move(from.0 + 60.0, from.1);
    tick(&mut rt);
    assert_eq!(origin(&rt), (70.0, 60.0));
    plain(&mut rt, Key::Escape);
    assert_eq!(origin(&rt), (70.0, 60.0));
    rt.pointer_move(from.0 + 90.0, from.1);
    rt.pointer_up(from.0 + 90.0, from.1);
    tick(&mut rt);
    assert_eq!(origin(&rt), (70.0, 60.0), "Escape ended the drag");
}

#[test]
fn a_wheel_pans_and_with_command_or_control_zooms_at_the_pointer() {
    for mods in [CMD, CTRL] {
        let mut rt = run(Plane::Cards);
        let over = at(&rt, 40.0, 60.0);
        wheel(&mut rt, over, (10.0, -20.0), Mods::default());
        assert_eq!(origin(&rt), (95.0, 60.0));
        assert_in_pane(&rt, "Near", [50.0, 40.0, 80.0, 80.0]);
        let corner = at(&rt, 50.0, 40.0);
        wheel(&mut rt, corner, (0.0, 20.0), mods);
        let zoom = 2.0 * 0.2_f64.exp();
        assert!((rt.state.view.zoom() - zoom).abs() < 1e-9);
        let side = 40.0 * zoom as f32;
        assert_in_pane(&rt, "Near", [50.0, 40.0, side, side]);
        wheel(&mut rt, corner, (0.0, -400.0), mods);
        let most = 2.0 * 0.2_f64.exp() * (-0.5_f64).exp();
        assert!((rt.state.view.zoom() - most).abs() < 1e-9);
        assert!(silent(&rt), "a wheel says nothing");
    }
}

#[test]
fn a_pinch_zooms_at_its_center_and_says_nothing() {
    let mut rt = run(Plane::Cards);
    let (x, y) = at(&rt, 40.0, 60.0);
    rt.magnify_event(MagnifyEvent::new(0.5).at(x, y));
    tick(&mut rt);
    assert_in_pane(&rt, "Near", [40.0, 60.0, 120.0, 120.0]);
    rt.magnify_event(MagnifyEvent::new(-3.0).at(x, y));
    tick(&mut rt);
    assert_eq!(rt.state.view.zoom(), Limits::default().min);
    assert!(silent(&rt));
}

#[test]
fn a_pinch_keeps_its_point_in_a_right_to_left_page_that_is_scrolled() {
    let mut app = app(Plane::Cards);
    (app.in_a_page, app.right_to_left) = (true, true);
    let mut rt = run_app(app);
    rt.update(|_, tx| tx.scroll_to_instant("page", 0.0, 440.0));
    tick(&mut rt);
    let [left, top, _, _] = rect(&rt, "canvas");
    assert!(top < 0.0, "the page scrolled: {top}");
    let (x, y) = (left + 150.0, top + 120.0);
    let under = |rt: &Runtime<App>| rt.state.view.to_canvas(Point::new(150.0, 120.0));
    let (before, [card_x, card_y, _, _]) = (under(&rt), rect(&rt, "Near"));
    for _ in 0..10 {
        rt.magnify_event(MagnifyEvent::new(0.02).at(x, y));
        rt.frame(FRAME);
    }
    let after = under(&rt);
    assert!(after.distance(before) < 1e-3, "{before:?} to {after:?}");
    let grown = rt.state.view.zoom() as f32 / 2.0;
    assert!(grown > 1.2);
    let [now_x, now_y, _, _] = rect(&rt, "Near");
    assert!((now_x - (x + (card_x - x) * grown)).abs() < 0.05, "{now_x}");
    assert!((now_y - (y + (card_y - y) * grown)).abs() < 0.05, "{now_y}");
}

#[test]
fn one_finger_pans_at_once_and_two_pan_and_zoom_with_their_middle() {
    let mut rt = run(Plane::Cards);
    let (x, y) = at(&rt, 160.0, 200.0);
    rt.touch(1, TouchPhase::Started, x, y, 0.01);
    tick(&mut rt);
    rt.touch(1, TouchPhase::Moved, x + 6.0, y, 0.03);
    tick(&mut rt);
    assert_eq!(origin(&rt), (97.0, 50.0), "with no slop first");
    rt.touch(2, TouchPhase::Started, x + 106.0, y, 0.05);
    tick(&mut rt);
    assert_eq!(origin(&rt), (97.0, 50.0));
    for i in 1..=10 {
        let dy = 4.0 * i as f32;
        let t = 0.05 + 0.02 * f64::from(i);
        rt.touch(1, TouchPhase::Moved, x + 6.0, y - dy, t);
        rt.touch(2, TouchPhase::Moved, x + 106.0, y - dy, t);
        tick(&mut rt);
    }
    assert!((rt.state.view.zoom() - 2.0).abs() < 1e-6);
    // Two fingers move 8 points before they pan.
    let (ox, oy) = origin(&rt);
    assert!((ox - 97.0).abs() < 0.01 && (oy - 66.0).abs() < 0.01, "{oy}");
    assert!(rt.state.presses.is_empty());
}

#[test]
fn plus_minus_and_0_zoom_about_the_center_and_say_the_new_zoom_politely() {
    let mut rt = run(Plane::Cards);
    focus(&mut rt, "canvas");
    assert_eq!(focused(&rt), "canvas(ring)");
    for (typed, zoom, words) in [
        ("+", 2.5, "Zoom 250%"),
        ("=", 3.125, "Zoom 313%"),
        ("-", 2.5, "Zoom 250%"),
        ("0", 1.0, "Zoom 100%"),
    ] {
        plain(&mut rt, Key::Text(typed.into()));
        // The canvas point at the pane's center, (200, 125), stays there.
        let side = 40.0 * zoom;
        assert_in_pane(&rt, "Plain", [200.0, 150.0 + 15.0 * zoom, side, side]);
        assert_eq!(said(&rt), politely(words), "{typed}");
    }
    assert!(rt.state.keys_past.is_empty(), "{:?}", rt.state.keys_past);
}

#[test]
fn a_zoom_key_at_the_limit_is_the_pane_s_and_says_nothing_and_other_keys_are_the_app_s() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, _| {
        s.view.set(Point::new(100.0, 50.0), 4.0);
    });
    focus(&mut rt, "canvas");
    plain(&mut rt, Key::Text("+".into()));
    assert!(silent(&rt));
    assert!(rt.state.keys_past.is_empty());
    let others = [
        Key::Enter,
        Key::Text(" ".into()),
        Key::Text("a".into()),
        Key::Left,
        Key::Escape,
    ];
    for other in others.clone() {
        plain(&mut rt, other);
    }
    key(&mut rt, Key::Command('0'), CMD);
    let mut past = others.to_vec();
    past.push(Key::Command('0'));
    assert_eq!(rt.state.keys_past, past);
    assert_eq!(rt.state.view.zoom(), 4.0);
}

#[test]
fn a_zoom_key_on_a_focused_card_zooms_the_canvas() {
    let mut rt = run(Plane::Cards);
    focus(&mut rt, "Near");
    plain(&mut rt, Key::Text("-".into()));
    assert_eq!(said(&rt), politely("Zoom 160%"));
}

#[test]
fn the_app_s_words_replace_the_default_ones() {
    let mut app = app(Plane::Cards);
    app.own_words = true;
    let mut rt = run_app(app);
    focus(&mut rt, "canvas");
    plain(&mut rt, Key::Text("+".into()));
    assert_eq!(said(&rt), politely("2.5 times"));
}

#[test]
fn the_app_s_buttons_zoom_about_the_center_and_fit_a_part_of_the_canvas() {
    let mut rt = run(Plane::Cards);
    click(&mut rt, "in");
    assert_eq!(said(&rt), politely("Zoom 250%"));
    assert_in_pane(&rt, "Plain", [200.0, 187.5, 100.0, 100.0]);
    click(&mut rt, "in twice");
    assert_eq!(rt.state.view.zoom(), 2.0 * 1.25 * 1.25 * 1.25);
    click(&mut rt, "fit");
    assert_eq!(rt.state.view.zoom(), 1.0, "no larger than 100%");
    let middle = rt.state.view.to_pane(Point::new(1100.0, 850.0));
    assert_eq!(middle, Point::new(200.0, 150.0));
}

#[test]
fn a_fit_before_the_first_layout_changes_nothing() {
    let mut rt = Runtime::new(app(Plane::Cards), view, (640.0, 480.0), Env::default());
    rt.update(|s, tx| viewport(s).fit(Rect::new(0.0, 0.0, 10.0, 10.0), tx));
    assert_eq!(origin(&rt), (100.0, 50.0));
}

#[test]
fn tab_onto_a_card_out_of_sight_brings_it_into_view_in_the_same_frame() {
    let mut rt = run(Plane::Cards);
    focus(&mut rt, "Near");
    assert_eq!(origin(&rt), (100.0, 50.0), "in view already");
    rt.update(|_, tx| tx.focus("Far", true));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "Far(ring)");
    assert_in_pane(&rt, "Far", [256.0, 196.0, 120.0, 80.0]);
    assert!(silent(&rt));
    rt.accessibility_action("Near", Action::Focus, None);
    tick(&mut rt);
    assert_in_pane(&rt, "Near", [24.0, 24.0, 80.0, 80.0]);
}

#[test]
fn the_app_s_padding_keeps_a_focused_card_clear_of_what_covers_an_edge() {
    let mut app = app(Plane::Cards);
    app.padding = Some(Padding {
        bottom: 60.0,
        ..Padding::all(10.0)
    });
    let mut rt = run_app(app);
    focus(&mut rt, "Far");
    assert_in_pane(&rt, "Far", [270.0, 160.0, 120.0, 80.0]);
}

#[test]
fn a_press_that_focuses_a_half_hidden_card_leaves_the_canvas_under_the_pointer() {
    let mut rt = run(Plane::Cards);
    let half = at(&rt, 380.0, 80.0);
    drag(&mut rt, half, (0.0, 0.0));
    assert_eq!(focused(&rt), "Edge");
    assert_eq!(rt.state.presses, ["Edge"]);
    assert_eq!(origin(&rt), (100.0, 50.0));
}

#[test]
fn a_card_added_out_of_sight_and_focused_in_one_commit_comes_into_view() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, tx| {
        s.cards.insert(
            0,
            Card {
                name: "New",
                rect: Rect::new(1500.0, 1200.0, 50.0, 30.0),
            },
        );
        tx.focus("New", true);
    });
    tick(&mut rt);
    assert_eq!(focused(&rt), "New(ring)");
    assert_in_pane(&rt, "New", [276.0, 216.0, 100.0, 60.0]);
}

#[test]
fn a_card_moved_and_focused_in_one_commit_comes_into_view_where_it_went() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, tx| {
        s.cards[0].rect = Rect::new(1500.0, 1200.0, 50.0, 30.0);
        tx.focus("Near", true);
    });
    tick(&mut rt);
    assert_in_pane(&rt, "Near", [276.0, 216.0, 100.0, 60.0]);
}

#[test]
fn a_wheel_in_the_frame_after_a_focus_pans_from_where_the_reveal_left_the_canvas() {
    let mut rt = run(Plane::Cards);
    rt.update(|_, tx| tx.focus("Far", true));
    rt.frame(FRAME);
    let left = origin(&rt);
    let over = at(&rt, 20.0, 20.0);
    wheel(&mut rt, over, (80.0, 0.0), Mods::default());
    assert_eq!(origin(&rt), (left.0 - 40.0, left.1));
}

#[test]
fn a_card_that_lost_focus_before_its_first_frame_leaves_the_canvas_where_it_is() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, tx| {
        s.cards.push(Card {
            name: "New",
            rect: Rect::new(1500.0, 1200.0, 50.0, 30.0),
        });
        tx.focus("New", true);
    });
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "New(ring)");
    rt.accessibility_action("Near", Action::Focus, None);
    tick(&mut rt);
    assert_eq!(focused(&rt), "Near(ring)");
    assert_eq!(origin(&rt), (100.0, 50.0));
}

#[test]
fn a_list_on_the_canvas_that_forwards_its_wheel_scrolls_and_with_command_the_canvas_zooms() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, _| {
        s.cards.push(Card {
            name: "List",
            rect: Rect::new(120.0, 130.0, 60.0, 60.0),
        });
    });
    tick(&mut rt);
    let row = |rt: &Runtime<App>| rect(rt, "row")[1] - rect(rt, "List")[1];
    let (view, top, over) = (rt.state.view, row(&rt), center(&rt, "List"));
    rt.pointer_move(over.0, over.1);
    rt.wheel_event(WheelEvent::new(0.0, -40.0).precise(true).at(over.0, over.1));
    tick(&mut rt);
    let scrolled = row(&rt);
    assert!(scrolled < top - 1.0, "{scrolled} from {top}");
    assert_eq!(rt.state.view, view);
    wheel(&mut rt, over, (0.0, 20.0), CMD);
    assert!((rt.state.view.zoom() - 2.0 * 0.2_f64.exp()).abs() < 1e-9);
    let drawn = row(&rt) / rt.state.view.zoom() as f32;
    assert!(
        (drawn - scrolled / 2.0).abs() < 0.02,
        "the list kept its place"
    );
}

#[test]
fn focus_on_a_control_in_a_card_larger_than_the_pane_shows_the_control() {
    let mut rt = run(Plane::Cards);
    rt.update(|s, _| {
        s.cards.push(Card {
            name: "Wide",
            rect: Rect::new(600.0, 400.0, 600.0, 60.0),
        });
    });
    tick(&mut rt);
    focus(&mut rt, "inner");
    assert_eq!(focused(&rt), "inner(ring)");
    let [x, _, w, _] = in_pane(&rt, "inner");
    assert_eq!(x + w, PANE[0] - 24.0);
    focus(&mut rt, "before");
    focus(&mut rt, "Wide");
    let [x, _, w, _] = in_pane(&rt, "Wide");
    assert_eq!(x + w / 2.0, PANE[0] / 2.0, "its middle shows");
}

#[test]
fn tab_through_the_cards_shows_each_in_a_pane_taller_than_the_page_that_scrolls_around_it() {
    let mut app = app(Plane::Cards);
    app.in_a_page = true;
    let mut rt = run_app(app);
    rt.set_full_keyboard_access(true);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "canvas(ring)");
    let [_, page, _, height] = rect(&rt, "page");
    assert!(height < PANE[1]);
    for name in ["Near", "Edge", "Far"] {
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), format!("{name}(ring)"));
        let [x, y, w, h] = in_pane(&rt, name);
        assert!(x >= 24.0 && x + w <= PANE[0] - 24.0, "{name}: {x}");
        assert!(y >= 24.0 && y + h <= PANE[1] - 24.0, "{name}: {y}");
        let [_, y, _, h] = rect(&rt, name);
        assert!(y >= page && y + h <= page + height, "{name}: {y}");
    }
}

#[test]
fn tab_onto_a_row_scrolled_out_of_its_card_shows_the_card_and_scrolls_the_row_into_it() {
    let mut rt = run(Plane::Cards);
    rt.set_full_keyboard_access(true);
    rt.update(|s, _| {
        s.cards.push(Card {
            name: "List",
            rect: Rect::new(900.0, 200.0, 60.0, 60.0),
        });
    });
    tick(&mut rt);
    focus(&mut rt, "Far");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "row(ring)");
    let ([_, top, _, h], [_, y, _, row]) = (in_pane(&rt, "List"), in_pane(&rt, "row"));
    assert!(top >= 24.0 && top + h <= PANE[1] - 24.0, "{top}");
    assert!(y >= top && y + row <= top + h + 0.02, "{y} in {top} + {h}");
}
