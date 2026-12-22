use crate::common;

use std::cell::Cell;

use common::drive::{FRAME, center, focus, focused, key, node, plain, rect, states};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, TouchPhase, Tx, col, el};
use rune_ui_behaviors::{Move, lens};
use ui_behaviors::moving::{Bounds, Options, Piece, Reason};
use ui_behaviors::{Item, Move as Model, Point};

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

const ALT_SHIFT: Mods = Mods { shift: true, ..ALT };

struct Sticker {
    name: &'static str,
    at: Point,
    pinned: bool,
}

impl Item for Sticker {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.pinned
    }
}

impl Piece for Sticker {
    fn position(&self) -> Point {
        self.at
    }
    fn bounds(&self) -> Option<Bounds> {
        Some(Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 216.0,
            max_y: 120.0,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Takes,
    Refuses,
    Groups,
    Zoomed,
    OwnWords,
    Scrolls,
}

struct App {
    stickers: Vec<Sticker>,
    moving: Model<&'static str>,
    setup: Setup,
    heard: Vec<(Vec<(&'static str, Point)>, Reason)>,
    selection: Vec<&'static str>,
    group_reads: Cell<usize>,
    keys_past_the_board: usize,
}

const ZOOM: f32 = 0.5;

fn board(setup: Setup) -> Move<App, Vec<Sticker>> {
    let board = Move::new("stickers", lens!(App => stickers, moving))
        .item(|_, _| el().size(40.0, 40.0))
        .on_move(|s: &mut App, moved, reason, _: &mut Tx| {
            s.heard.push((moved.clone(), reason));
            if s.setup == Setup::Refuses {
                return false;
            }
            for (key, to) in moved {
                s.stickers.iter_mut().find(|t| t.name == key).unwrap().at = to;
            }
            true
        });
    match setup {
        Setup::Groups => board.group(|s: &App, key| {
            s.group_reads.set(s.group_reads.get() + 1);
            match s.selection.contains(key) {
                true => s.selection.clone(),
                false => vec![*key],
            }
        }),
        Setup::Zoomed => board.scale(|_| f64::from(ZOOM)),
        Setup::OwnWords => board.message(|_, message, label| {
            format!("{label} is at {}, {}.", message.at.x, message.at.y)
        }),
        Setup::Takes | Setup::Refuses | Setup::Scrolls => board,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut board = board(s.setup).view(s, cx, "Stickers").size(280.0, 180.0);
    if s.setup == Setup::Zoomed {
        board = board.scale(ZOOM).origin(0.0, 0.0);
    }
    if s.setup == Setup::Scrolls {
        board = col()
            .key("scroll")
            .size(280.0, 140.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(board)
            .child(el().key("footer").size(280.0, 480.0));
    }
    col()
        .size(300.0, 300.0)
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.keys_past_the_board += 1;
            false
        })
        .child(board)
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run(setup: Setup) -> Runtime<App> {
    let sticker = |name, x, y| Sticker {
        name,
        at: Point::new(x, y),
        pinned: false,
    };
    let app = App {
        stickers: vec![
            sticker("Cactus", 24.0, 28.0),
            sticker("Lemon", 108.0, 96.0),
            sticker("Rocket", 192.0, 20.0),
        ],
        moving: Model::new(Options {
            step: 4.0,
            large_step: None,
        }),
        setup,
        heard: Vec::new(),
        selection: vec!["Cactus", "Lemon"],
        group_reads: Cell::new(0),
        keys_past_the_board: 0,
    };
    let mut rt = Runtime::new(app, view, (300.0, 300.0), Env::default());
    tick(&mut rt);
    rt
}

fn tick(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

fn said(rt: &Runtime<App>) -> String {
    fn find(v: &Value) -> Option<String> {
        if v["role"] == "status" && v.get("key").is_none() {
            return v["name"]
                .as_str()
                .map(|s| s.trim_end_matches('\u{200B}').to_owned());
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&rt.accessibility_json()).unwrap_or_default()
}

fn at(rt: &Runtime<App>, name: &str) -> Point {
    rt.state
        .stickers
        .iter()
        .find(|t| t.name == name)
        .unwrap()
        .at
}

fn press(rt: &mut Runtime<App>, key: &str) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(rt);
    (x, y)
}

fn move_to(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    tick(rt);
}

fn release(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_up(x, y);
    tick(rt);
}

fn drag(rt: &mut Runtime<App>, key: &str, by: (f32, f32)) -> (f32, f32) {
    let (x, y) = press(rt, key);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        move_to(rt, x + by.0 * t, y + by.1 * t);
    }
    (x + by.0, y + by.1)
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn a_drag_draws_the_item_at_the_pointer_and_its_release_moves_it_once() {
    let mut rt = run(Setup::Takes);
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (40.0, -20.0));
    assert_eq!(rect(&rt, "stickers/row/Lemon"), [148.0, 76.0, 40.0, 40.0]);
    assert_eq!(at(&rt, "Lemon"), Point::new(108.0, 96.0), "the app's place");
    assert!(
        rt.state.heard.is_empty(),
        "nothing moves before the release"
    );
    release(&mut rt, x, y);
    assert_eq!(
        rt.state.heard,
        [(vec![("Lemon", Point::new(148.0, 76.0))], Reason::Drag)]
    );
    assert_eq!(rect(&rt, "stickers/row/Lemon"), [148.0, 76.0, 40.0, 40.0]);
    assert_eq!(said(&rt), "Lemon moved to 148, 76.");
    assert_eq!(focused(&rt), "stickers/row/Lemon", "the press focused it");
}

#[test]
fn alt_with_an_arrow_nudges_the_focused_item_a_step_and_says_where() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Down, ALT);
    assert_eq!(at(&rt, "Lemon"), Point::new(108.0, 100.0));
    assert_eq!(rt.state.heard[0].1, Reason::Key);
    assert_eq!(said(&rt), "Lemon moved to 108, 100.");
    assert_eq!(rect(&rt, "stickers/row/Lemon"), [108.0, 100.0, 40.0, 40.0]);
    key(&mut rt, Key::Left, ALT_SHIFT);
    assert_eq!(at(&rt, "Lemon"), Point::new(68.0, 100.0), "ten steps");
    assert_eq!(focused(&rt), "stickers/row/Lemon(ring)");
    assert_eq!(rt.state.keys_past_the_board, 0);
}

#[test]
fn a_nudge_at_a_bound_is_the_moves_and_moves_nothing() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "stickers/row/Rocket");
    key(&mut rt, Key::Right, ALT_SHIFT);
    assert_eq!(
        at(&rt, "Rocket"),
        Point::new(216.0, 20.0),
        "held at the bound"
    );
    key(&mut rt, Key::Right, ALT);
    assert_eq!(rt.state.heard.len(), 1, "the second nudge commits nothing");
    assert_eq!(rt.state.keys_past_the_board, 0, "both were the move's");
}

#[test]
fn a_move_the_app_refuses_stays_put_and_says_nothing() {
    let mut rt = run(Setup::Refuses);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Down, ALT);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(at(&rt, "Lemon"), Point::new(108.0, 96.0));
    assert_eq!(said(&rt), "");
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (40.0, 0.0));
    release(&mut rt, x, y);
    assert_eq!(rt.state.heard.len(), 2);
    assert_eq!(rect(&rt, "stickers/row/Lemon"), [108.0, 96.0, 40.0, 40.0]);
    assert_eq!(said(&rt), "");
}

#[test]
fn a_group_moves_together_and_says_how_many_items_moved() {
    let mut rt = run(Setup::Groups);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Up, ALT);
    assert_eq!(at(&rt, "Cactus"), Point::new(24.0, 24.0));
    assert_eq!(at(&rt, "Lemon"), Point::new(108.0, 92.0));
    assert_eq!(at(&rt, "Rocket"), Point::new(192.0, 20.0));
    assert_eq!(said(&rt), "2 items moved to 24, 24.");
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (20.0, 0.0));
    assert_eq!(
        rect(&rt, "stickers/row/Cactus")[0],
        44.0,
        "drawn with the drag"
    );
    assert_eq!(rect(&rt, "stickers/row/Rocket")[0], 192.0);
    release(&mut rt, x, y);
    assert_eq!(at(&rt, "Cactus"), Point::new(44.0, 24.0));
    assert_eq!(at(&rt, "Lemon"), Point::new(128.0, 92.0));
}

#[test]
fn a_disabled_item_stays_behind_in_a_group_and_takes_no_nudge_or_drag() {
    let mut rt = run(Setup::Groups);
    rt.update(|s, _| s.stickers[0].pinned = true);
    tick(&mut rt);
    let pinned = node(&rt, "stickers/row/Cactus");
    assert!(states(&pinned).contains(&"disabled"), "{pinned}");
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Up, ALT);
    assert_eq!(rt.state.heard[0].0, [("Lemon", Point::new(108.0, 92.0))]);
    focus(&mut rt, "stickers/row/Cactus");
    assert_eq!(
        focused(&rt),
        "stickers/row/Cactus(ring)",
        "it stays a Tab stop"
    );
    key(&mut rt, Key::Up, ALT);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(
        rt.state.keys_past_the_board, 1,
        "the key goes on to the app"
    );
    let (x, y) = drag(&mut rt, "stickers/row/Cactus", (40.0, 0.0));
    assert_eq!(rect(&rt, "stickers/row/Cactus")[0], 24.0);
    release(&mut rt, x, y);
    assert_eq!(rt.state.heard.len(), 1);
}

#[test]
fn a_touch_pan_from_a_disabled_item_scrolls_the_page() {
    // Rune boosts successive flings. Compare each start on a page at rest.
    fn swipe(on_item: bool) -> f32 {
        let rt = &mut run(Setup::Scrolls);
        rt.update(|s, _| s.stickers[1].pinned = true);
        tick(rt);
        let (lemon_x, y) = center(rt, "stickers/row/Lemon");
        let x = if on_item { lemon_x } else { 200.0 };
        let start = rect(rt, "footer")[1];
        rt.touch(1, TouchPhase::Started, x, y, 0.01);
        tick(rt);
        for i in 1..=4 {
            let t = 0.01 + 0.02 * f64::from(i);
            rt.touch(1, TouchPhase::Moved, x, y - 12.0 * i as f32, t);
            tick(rt);
        }
        rt.touch(1, TouchPhase::Ended, x, y - 48.0, 0.11);
        tick(rt);
        assert!(rt.state.heard.is_empty());
        start - rect(rt, "footer")[1]
    }
    let from_the_item = swipe(true);
    let from_the_board = swipe(false);
    assert!(from_the_board > 20.0, "the board scrolls {from_the_board}");
    assert_eq!(from_the_item, from_the_board);
}

#[test]
fn escape_while_a_disabled_item_is_pressed_reaches_the_app() {
    let mut rt = run(Setup::Takes);
    rt.update(|s, _| s.stickers[1].pinned = true);
    tick(&mut rt);
    press(&mut rt, "stickers/row/Lemon");
    assert_eq!(focused(&rt), "stickers/row/Lemon", "the press focused it");
    plain(&mut rt, Key::Escape);
    assert_eq!(rt.state.keys_past_the_board, 1);
}

#[test]
fn a_second_press_on_any_item_cancels_an_open_drag() {
    for pinned in [true, false] {
        let mut rt = run(Setup::Groups);
        rt.update(|s, _| s.stickers[2].pinned = pinned);
        tick(&mut rt);
        drag(&mut rt, "stickers/row/Lemon", (20.0, -8.0));
        assert_eq!(rect(&rt, "stickers/row/Cactus")[..2], [44.0, 20.0]);
        let (x, y) = center(&rt, "stickers/row/Rocket");
        rt.pointer_down(x, y);
        tick(&mut rt);
        assert!(rt.state.moving.draft().is_none(), "pinned: {pinned}");
        assert_eq!(rect(&rt, "stickers/row/Cactus")[..2], [24.0, 28.0]);
        if pinned {
            plain(&mut rt, Key::Escape);
            assert_eq!(rt.state.keys_past_the_board, 1, "Escape reaches the app");
        }
        release(&mut rt, x, y);
        assert!(rt.state.heard.is_empty(), "pinned: {pinned}");
    }
}

#[test]
fn a_touch_on_a_disabled_item_cancels_an_open_mouse_drag() {
    let mut rt = run(Setup::Groups);
    rt.update(|s, _| s.stickers[2].pinned = true);
    tick(&mut rt);
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (20.0, -8.0));
    let rocket = center(&rt, "stickers/row/Rocket");
    rt.touch(1, TouchPhase::Started, rocket.0, rocket.1, 0.06);
    tick(&mut rt);
    assert!(rt.state.moving.draft().is_none());
    assert_eq!(rect(&rt, "stickers/row/Cactus")[..2], [24.0, 28.0]);
    rt.touch(1, TouchPhase::Ended, rocket.0, rocket.1, 0.08);
    tick(&mut rt);
    release(&mut rt, x, y);
    assert!(rt.state.heard.is_empty(), "Rune gave the touch the pointer");
}

#[test]
fn an_item_disabled_during_a_drag_drops_with_the_group_read_at_the_pickup() {
    for pinned in ["Cactus", "Lemon"] {
        let mut rt = run(Setup::Groups);
        let (x, y) = drag(&mut rt, "stickers/row/Lemon", (20.0, -8.0));
        rt.update(|s, _| {
            let sticker = s.stickers.iter_mut().find(|t| t.name == pinned);
            sticker.unwrap().pinned = true;
        });
        tick(&mut rt);
        assert_eq!(
            rect(&rt, "stickers/row/Lemon")[..2],
            [128.0, 88.0],
            "{pinned}"
        );
        release(&mut rt, x, y);
        let dropped = vec![
            ("Cactus", Point::new(44.0, 20.0)),
            ("Lemon", Point::new(128.0, 88.0)),
        ];
        assert_eq!(rt.state.heard, [(dropped, Reason::Drag)], "{pinned}");
    }
}

#[test]
fn a_drag_reads_the_group_once_as_it_passes_the_threshold() {
    let mut rt = run(Setup::Groups);
    rt.update(|s, _| s.selection.clear());
    let (x, y) = press(&mut rt, "stickers/row/Lemon");
    rt.update(|s, _| s.selection = vec!["Lemon", "Rocket"]);
    move_to(&mut rt, x + 2.0, y);
    assert_eq!(rt.state.group_reads.get(), 0, "within the threshold");
    for dx in [10.0, 20.0, 30.0] {
        move_to(&mut rt, x + dx, y);
    }
    assert_eq!(rt.state.group_reads.get(), 1);
    release(&mut rt, x + 30.0, y);
    assert_eq!(at(&rt, "Rocket"), Point::new(216.0, 20.0));
}

#[test]
fn a_drag_on_a_board_drawn_at_half_size_follows_the_pointer() {
    let mut rt = run(Setup::Zoomed);
    let before = rect(&rt, "stickers/row/Lemon");
    assert_eq!(before, [54.0, 48.0, 20.0, 20.0], "drawn at half size");
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (20.0, 10.0));
    assert_eq!(rect(&rt, "stickers/row/Lemon"), [74.0, 58.0, 20.0, 20.0]);
    release(&mut rt, x, y);
    assert_eq!(at(&rt, "Lemon"), Point::new(148.0, 116.0));
}

#[test]
fn a_press_released_within_the_threshold_moves_nothing() {
    let mut rt = run(Setup::Takes);
    let (x, y) = press(&mut rt, "stickers/row/Lemon");
    move_to(&mut rt, x + 2.0, y);
    assert_eq!(rect(&rt, "stickers/row/Lemon")[0], 108.0);
    release(&mut rt, x + 2.0, y);
    assert!(rt.state.heard.is_empty());
    assert_eq!(said(&rt), "");
}

#[test]
fn escape_puts_a_dragged_item_back_and_its_release_moves_nothing() {
    let mut rt = run(Setup::Takes);
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (40.0, 0.0));
    plain(&mut rt, Key::Escape);
    assert_eq!(rect(&rt, "stickers/row/Lemon")[0], 108.0);
    release(&mut rt, x, y);
    assert!(rt.state.heard.is_empty());
    assert_eq!(rt.state.keys_past_the_board, 0, "the drag took the Escape");
}

#[test]
fn keys_other_than_alt_with_an_arrow_reach_the_app() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "stickers/row/Lemon");
    plain(&mut rt, Key::Down);
    key(&mut rt, Key::Home, ALT);
    assert_eq!(rt.state.keys_past_the_board, 2);
    assert!(rt.state.heard.is_empty());
}

#[test]
fn an_item_is_a_named_group_tab_stop_that_takes_no_click() {
    let mut rt = run(Setup::Takes);
    let lemon = node(&rt, "stickers/row/Lemon");
    assert_eq!(lemon["role"], "group");
    assert_eq!(lemon["name"], "Lemon");
    assert!(!actions(&lemon).contains(&"click"), "{lemon}");
    assert!(!rt.accessibility_action("stickers/row/Lemon", Action::Click, None));
    let board = node(&rt, "stickers");
    assert_eq!(
        (&board["role"], &board["name"]),
        (&"group".into(), &"Stickers".into())
    );
    focus(&mut rt, "stickers/row/Cactus");
    for next in ["stickers/row/Lemon", "stickers/row/Rocket", "after"] {
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), format!("{next}(ring)"));
    }
}

#[test]
fn the_apps_words_replace_vercels() {
    let mut rt = run(Setup::OwnWords);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Down, ALT);
    assert_eq!(said(&rt), "Lemon is at 108, 100.");
}

#[test]
fn a_position_of_minus_zero_reads_as_0() {
    let mut rt = run(Setup::Takes);
    rt.update(|s, _| s.stickers[1].at = Point::new(-0.0, 40.0));
    tick(&mut rt);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Down, ALT);
    assert_eq!(said(&rt), "Lemon moved to 0, 44.");
}

#[test]
fn a_position_under_a_millionth_reads_with_an_exponent_as_javascript_writes_it() {
    let mut rt = run(Setup::Takes);
    rt.update(|s, _| {
        s.stickers[1].at = Point::new(0.0, 0.0);
        s.moving.set_options(Options {
            step: 1e-7,
            large_step: None,
        });
    });
    tick(&mut rt);
    focus(&mut rt, "stickers/row/Lemon");
    key(&mut rt, Key::Right, ALT);
    assert_eq!(at(&rt, "Lemon"), Point::new(1e-7, 0.0));
    assert_eq!(said(&rt), "Lemon moved to 1e-7, 0.");
}

thread_local! {
    static HASHED: Cell<usize> = const { Cell::new(0) };
    static CLONED: Cell<usize> = const { Cell::new(0) };
}

#[derive(Debug, PartialEq, Eq)]
struct CountedKey(usize);

impl Clone for CountedKey {
    fn clone(&self) -> Self {
        CLONED.with(|n| n.set(n.get() + 1));
        CountedKey(self.0)
    }
}

impl std::hash::Hash for CountedKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        HASHED.with(|n| n.set(n.get() + 1));
        self.0.hash(state);
    }
}

impl std::fmt::Display for CountedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Dot(CountedKey);

impl Item for Dot {
    type Key = CountedKey;
    fn key(&self) -> CountedKey {
        self.0.clone()
    }
    fn label(&self) -> &str {
        "Dot"
    }
}

impl Piece for Dot {
    fn position(&self) -> Point {
        Point::new((self.0.0 % 20) as f64 * 12.0, (self.0.0 / 20) as f64 * 12.0)
    }
}

struct Many {
    dots: Vec<Dot>,
    moving: Model<CountedKey>,
}

fn many(s: &Many, cx: &mut Cx<Many>) -> El {
    Move::new("many", lens!(Many => dots, moving))
        .group(|s: &Many, _| s.dots.iter().map(Item::key).collect())
        .item(|_, _| el().size(10.0, 10.0))
        .view(s, cx, "Many")
        .size(300.0, 300.0)
}

fn picked_up(n: usize) -> (Runtime<Many>, (f32, f32)) {
    let app = Many {
        dots: (0..n).map(|i| Dot(CountedKey(i))).collect(),
        moving: Model::default(),
    };
    let mut rt = Runtime::new(app, many, (300.0, 300.0), Env::default());
    rt.frame(FRAME);
    let (x, y) = center(&rt, "many/row/0");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 5.0, y);
    rt.frame(FRAME);
    (rt, (x, y))
}

fn hashes_in_a_grouped_drag_frame(n: usize) -> usize {
    let (mut rt, (x, y)) = picked_up(n);
    HASHED.with(|n| n.set(0));
    rt.pointer_move(x + 9.0, y);
    rt.frame(FRAME);
    HASHED.with(Cell::get)
}

fn clones_in_a_frame_of_pointer_moves(n: usize, moves: usize) -> usize {
    let (mut rt, (x, y)) = picked_up(n);
    CLONED.with(|n| n.set(0));
    for dx in 0..moves {
        rt.pointer_move(x + (10 + dx) as f32, y);
    }
    rt.frame(FRAME);
    CLONED.with(Cell::get)
}

#[test]
fn a_drag_frame_grows_linearly_with_the_group() {
    let small = hashes_in_a_grouped_drag_frame(200);
    let large = hashes_in_a_grouped_drag_frame(400);
    assert!(small > 0);
    assert!(large < 3 * small, "{small} hashes, then {large}");
}

#[test]
fn a_drags_later_pointer_moves_cost_the_same_whatever_the_group() {
    let later_moves =
        |n| clones_in_a_frame_of_pointer_moves(n, 16) - clones_in_a_frame_of_pointer_moves(n, 1);
    assert_eq!(later_moves(200), later_moves(400));
}

#[test]
fn escape_puts_back_an_item_disabled_during_its_drag() {
    let mut rt = run(Setup::Groups);
    let (x, y) = drag(&mut rt, "stickers/row/Lemon", (30.0, -8.0));
    rt.update(|s, _| s.stickers[1].pinned = true);
    tick(&mut rt);
    plain(&mut rt, Key::Escape);
    release(&mut rt, x, y);
    assert!(rt.state.heard.is_empty());
    assert!(states(&node(&rt, "stickers/row/Lemon")).contains(&"disabled"));
}
