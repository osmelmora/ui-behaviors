use crate::common;

use common::drive::{FRAME, center, focus, focused, key, node, plain, rect, states, typed};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{
    Cursor, Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, ScrollSpec, TouchPhase, Tx,
    col, el, text,
};
use rune_ui_behaviors::{Resize, ResizeState, lens};
use ui_behaviors::resize::{Handle, Limits, Options, Reason, Resizable, Size};
use ui_behaviors::{Item, Point, Rect, Resize as Model};

const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

#[derive(Clone, Copy)]
struct Frame {
    name: &'static str,
    rect: Rect,
    locked: bool,
    limits: Limits,
}

impl Item for Frame {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

impl Resizable for Frame {
    fn rect(&self) -> Rect {
        self.rect
    }
    fn limits(&self) -> Limits {
        self.limits
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Frame,
    Video,
    Desktop,
    Refuses,
    Scrolls,
    Thin,
    Moves,
}

struct App {
    boxes: Vec<Frame>,
    resize: ResizeState<&'static str>,
    setup: Setup,
    heard: Vec<(&'static str, Rect, Reason)>,
    keys_past_the_area: usize,
    keyboard_focus_only: bool,
}

const ZOOM: f64 = 0.75;
const RATIO_HANDLES: &[Handle] = &[
    Handle::NorthWest,
    Handle::NorthEast,
    Handle::East,
    Handle::SouthEast,
    Handle::SouthWest,
    Handle::West,
];

fn area(setup: Setup) -> Resize<App, Vec<Frame>> {
    let area = Resize::new("area", lens!(App => boxes, resize))
        .handle(|s, _| match s.keyboard_focus_only {
            true => el().keyboard_focus_only(),
            false => el(),
        })
        .movable()
        .item(|_, view| {
            let look = match view.dragging {
                Some(_) => "resizing",
                None => "still",
            };
            el().child(text(look).key(format!("look/{}", view.key)))
        })
        .on_resize(|s: &mut App, key, rect, reason, _: &mut Tx| {
            s.heard.push((key, rect, reason));
            if s.setup == Setup::Refuses {
                return false;
            }
            s.boxes.iter_mut().find(|b| b.name == key).unwrap().rect = rect;
            true
        });
    match setup {
        Setup::Video => area.handles(RATIO_HANDLES),
        Setup::Desktop => {
            area.handles(&[Handle::SouthEast])
                .scale(|_| ZOOM)
                .message(|_, commit, label| {
                    format!("{label} is {} by {}.", commit.rect.w, commit.rect.h)
                })
        }
        Setup::Thin => area.handles(&[Handle::East]),
        Setup::Moves => area.move_handle(),
        Setup::Frame | Setup::Refuses | Setup::Scrolls => area,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut area = area(s.setup).view(s, cx, "Area").size(360.0, 220.0);
    if s.setup == Setup::Desktop {
        area = area.scale(ZOOM as f32).origin(0.0, 0.0);
    }
    if s.setup == Setup::Scrolls {
        area = col()
            .key("scroll")
            .size(360.0, 200.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(area)
            .child(el().key("footer").size(360.0, 480.0));
    }
    col()
        .size(640.0, 400.0)
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.keys_past_the_area += 1;
            false
        })
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(area)
}

fn frame(name: &'static str, rect: Rect, limits: Limits) -> Frame {
    Frame {
        name,
        rect,
        locked: false,
        limits,
    }
}

fn run(setup: Setup) -> Runtime<App> {
    let stage = Some(Rect::new(0.0, 0.0, 272.0, 176.0));
    let (boxes, options) = match setup {
        Setup::Frame | Setup::Refuses | Setup::Scrolls | Setup::Thin | Setup::Moves => {
            let limits = Limits {
                bounds: stage,
                min: Size::new(60.0, 40.0),
                ..Limits::default()
            };
            let mut boxes = vec![frame("Frame", Rect::new(68.0, 40.0, 136.0, 96.0), limits)];
            boxes[0].locked = setup == Setup::Scrolls;
            if setup == Setup::Thin {
                boxes[0].rect.h = 8.0;
                boxes[0].limits.min.h = 1.0;
            }
            (
                boxes,
                Options {
                    step: 4.0,
                    large_step: None,
                },
            )
        }
        Setup::Video => {
            let limits = Limits {
                bounds: stage,
                min: Size::new(96.0, 54.0),
                max: Some(Size::new(256.0, 144.0)),
                aspect: Some(16.0 / 9.0),
            };
            let boxes = vec![frame("Video", Rect::new(56.0, 43.0, 160.0, 90.0), limits)];
            (
                boxes,
                Options {
                    step: 1.0,
                    large_step: Some(16.0),
                },
            )
        }
        Setup::Desktop => {
            let limits = Limits {
                bounds: Some(Rect::new(0.0, 0.0, 360.0, 220.0)),
                min: Size::new(100.0, 60.0),
                ..Limits::default()
            };
            let mut notes = frame("Notes", Rect::new(200.0, 100.0, 140.0, 100.0), limits);
            notes.locked = true;
            let mail = frame("Mail", Rect::new(20.0, 20.0, 160.0, 100.0), limits);
            (vec![mail, notes], Options::default())
        }
    };
    let app = App {
        boxes,
        resize: ResizeState::new(Model::new(options)),
        setup,
        heard: Vec::new(),
        keys_past_the_area: 0,
        keyboard_focus_only: false,
    };
    let mut rt = Runtime::new(app, view, (640.0, 400.0), Env::default());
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

fn said_assertively(rt: &Runtime<App>) -> bool {
    fn find(v: &Value) -> Option<bool> {
        if v["role"] == "status" && v.get("key").is_none() {
            return Some(states(v).contains(&"live-assertive"));
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&rt.accessibility_json()).unwrap_or_default()
}

fn held(rt: &Runtime<App>, name: &str) -> Rect {
    rt.state.boxes.iter().find(|b| b.name == name).unwrap().rect
}

fn drag(rt: &mut Runtime<App>, key: &str, by: (f32, f32)) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(rt);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        rt.pointer_move(x + by.0 * t, y + by.1 * t);
        tick(rt);
    }
    (x + by.0, y + by.1)
}

fn release(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    tick(rt);
}

fn drop(rt: &mut Runtime<App>, key: &str, by: (f32, f32)) {
    let to = drag(rt, key, by);
    release(rt, to);
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn drawn(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    let [x, y, w, h] = rect(rt, key);
    let [ax, ay, _, _] = rect(rt, "area");
    [x - ax, y - ay, w, h]
}

#[test]
fn a_corner_drag_resizes_the_frame_and_escape_puts_it_back() {
    let mut rt = run(Setup::Frame);
    let corner = "area/row/Frame/se";
    let to = drag(&mut rt, corner, (40.0, 20.0));
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 176.0, 116.0]);
    assert_eq!(node(&rt, "look/Frame")["name"], "resizing");
    plain(&mut rt, Key::Escape);
    release(&mut rt, to);
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 136.0, 96.0]);
    assert!(rt.state.heard.is_empty());
    assert_eq!(rt.state.keys_past_the_area, 0, "the drag took the Escape");
    drop(&mut rt, corner, (40.0, 20.0));
    assert_eq!(
        rt.state.heard,
        [("Frame", Rect::new(68.0, 40.0, 176.0, 116.0), Reason::Drag)]
    );
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 176.0, 116.0]);
    assert_eq!(said(&rt), "Frame resized to 176 by 116.");
    assert!(said_assertively(&rt));
    assert_eq!(focused(&rt), corner, "the press focused the handle");
    assert_eq!(node(&rt, "look/Frame")["name"], "still");
}

#[test]
fn eight_named_buttons_sit_on_the_frames_edges_and_corners_in_tab_order() {
    let mut rt = run(Setup::Frame);
    let names = [
        ("nw", "Resize top left", (0.0, 0.0)),
        ("n", "Resize top", (0.5, 0.0)),
        ("ne", "Resize top right", (1.0, 0.0)),
        ("e", "Resize right", (1.0, 0.5)),
        ("se", "Resize bottom right", (1.0, 1.0)),
        ("s", "Resize bottom", (0.5, 1.0)),
        ("sw", "Resize bottom left", (0.0, 1.0)),
        ("w", "Resize left", (0.0, 0.5)),
    ];
    let frame = node(&rt, "area/row/Frame");
    assert_eq!(
        (frame["role"].as_str(), frame["name"].as_str()),
        (Some("group"), Some("Frame"))
    );
    let [fx, fy, fw, fh] = rect(&rt, "area/row/Frame");
    focus(&mut rt, "before");
    for (code, name, (u, v)) in names {
        let key = format!("area/row/Frame/{code}");
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), format!("{key}(ring)"));
        let handle = node(&rt, &key);
        assert_eq!(handle["role"], "button");
        assert_eq!(handle["name"], name);
        assert_eq!(actions(&handle), ["focus"], "no click of its own");
        assert_eq!(center(&rt, &key), (fx + fw * u, fy + fh * v), "{name}");
    }
    assert!(!rt.accessibility_action("area/row/Frame/se", Action::Click, None));
}

#[test]
fn arrows_on_a_handle_move_its_edges_and_an_edge_passes_the_arrows_across_it_on() {
    let mut rt = run(Setup::Frame);
    focus(&mut rt, "area/row/Frame/se");
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 40.0, 140.0, 96.0));
    assert_eq!(rt.state.heard[0].2, Reason::Key);
    assert_eq!(said(&rt), "Frame resized to 140 by 96.");
    key(&mut rt, Key::Down, SHIFT);
    assert_eq!(
        held(&rt, "Frame"),
        Rect::new(68.0, 40.0, 140.0, 136.0),
        "ten steps"
    );
    assert_eq!(rt.state.keys_past_the_area, 0);
    focus(&mut rt, "area/row/Frame/n");
    plain(&mut rt, Key::Left);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    key(&mut rt, Key::Up, alt);
    assert_eq!(
        rt.state.keys_past_the_area, 2,
        "Left and Alt with Up reach the app"
    );
    assert_eq!(rt.state.heard.len(), 2);
    plain(&mut rt, Key::Up);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 36.0, 140.0, 140.0));
    assert_eq!(focused(&rt), "area/row/Frame/n(ring)");
}

#[test]
fn home_end_and_the_page_keys_size_the_frame_from_an_edge_and_a_corner_leaves_them_to_the_app() {
    let mut rt = run(Setup::Frame);
    focus(&mut rt, "area/row/Frame/e");
    plain(&mut rt, Key::End);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 40.0, 204.0, 96.0));
    assert_eq!(said(&rt), "Frame resized to 204 by 96.");
    assert_eq!(rt.state.heard[0].2, Reason::Key);
    plain(&mut rt, Key::PageDown);
    assert_eq!(
        held(&rt, "Frame"),
        Rect::new(68.0, 40.0, 164.0, 96.0),
        "ten steps of 4"
    );
    plain(&mut rt, Key::Home);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 40.0, 60.0, 96.0));
    focus(&mut rt, "area/row/Frame/n");
    plain(&mut rt, Key::PageUp);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 0.0, 60.0, 136.0));
    assert_eq!(rt.state.keys_past_the_area, 0);
    focus(&mut rt, "area/row/Frame/se");
    plain(&mut rt, Key::Home);
    assert_eq!(
        rt.state.keys_past_the_area, 1,
        "a corner leaves Home to the app"
    );
    rt.update(|s, _| s.boxes[0].limits.bounds = None);
    tick(&mut rt);
    focus(&mut rt, "area/row/Frame/e");
    plain(&mut rt, Key::End);
    assert_eq!(
        rt.state.keys_past_the_area, 2,
        "with no bounds and no greatest size, End reaches the app"
    );
    assert_eq!(rt.state.heard.len(), 4);
    plain(&mut rt, Key::PageUp);
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 0.0, 100.0, 136.0));
}

#[test]
fn a_disabled_box_with_no_bounds_and_no_greatest_size_keeps_end_and_the_size_keys() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| {
        s.boxes[0].locked = true;
        s.boxes[0].limits.bounds = None;
    });
    tick(&mut rt);
    focus(&mut rt, "area/row/Frame/e");
    for k in [Key::Home, Key::PageUp, Key::PageDown, Key::End] {
        plain(&mut rt, k);
    }
    assert_eq!(held(&rt, "Frame"), Rect::new(68.0, 40.0, 136.0, 96.0));
    assert_eq!(rt.state.keys_past_the_area, 0, "the handle takes them all");
    assert!(rt.state.heard.is_empty());
}

#[test]
fn a_move_handle_comes_first_fills_the_frame_and_its_arrows_and_drag_move_it() {
    let mut rt = run(Setup::Moves);
    let mover = "area/row/Frame/move";
    let handle = node(&rt, mover);
    assert_eq!(
        (handle["role"].as_str(), handle["name"].as_str()),
        (Some("button"), Some("Move"))
    );
    assert_eq!(
        rect(&rt, mover),
        rect(&rt, "area/row/Frame"),
        "it fills the box"
    );
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "area/row/Frame/move(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "area/row/Frame/nw(ring)");
    focus(&mut rt, mover);
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "Frame"), Rect::new(72.0, 40.0, 136.0, 96.0));
    assert_eq!(rt.state.heard[0].2, Reason::Key);
    assert_eq!(said(&rt), "Frame moved to 72, 40.");
    key(&mut rt, Key::Up, SHIFT);
    for _ in 0..2 {
        key(&mut rt, Key::Right, SHIFT);
    }
    assert_eq!(
        held(&rt, "Frame"),
        Rect::new(136.0, 0.0, 136.0, 96.0),
        "it stops at the bounds' top and right"
    );
    let past = rt.state.keys_past_the_area;
    plain(&mut rt, Key::Home);
    typed(&mut rt, "+");
    assert_eq!(
        rt.state.keys_past_the_area - past,
        2,
        "Home and + reach the app"
    );
    assert_eq!(rt.state.heard.len(), 4);
    let (x, y) = center(&rt, mover);
    rt.pointer_move(x, y);
    tick(&mut rt);
    assert_eq!(rt.cursor(), Cursor::Move);
    drop(&mut rt, mover, (-41.0, 21.0));
    assert_eq!(held(&rt, "Frame"), Rect::new(96.0, 20.0, 136.0, 96.0));
    assert_eq!(rt.state.heard[4].2, Reason::Drag);
    assert_eq!(said(&rt), "Frame moved to 96, 20.");
    assert_eq!(focused(&rt), mover, "the press focused it");
    drop(&mut rt, "area/row/Frame/se", (8.0, 4.0));
    assert_eq!(
        held(&rt, "Frame"),
        Rect::new(96.0, 20.0, 144.0, 100.0),
        "a corner over the Move handle takes its press"
    );
}

#[test]
fn a_drop_lands_on_the_steps_grid_and_the_frame_moves_whole() {
    let mut rt = run(Setup::Frame);
    drop(&mut rt, "area/row/Frame/nw", (-41.0, -21.0));
    assert_eq!(held(&rt, "Frame"), Rect::new(28.0, 20.0, 176.0, 116.0));
    focus(&mut rt, "area/row/Frame/se");
    let [x, y, _, _] = rect(&rt, "area/row/Frame");
    rt.pointer_move(x + 40.0, y + 40.0);
    rt.pointer_down(x + 40.0, y + 40.0);
    tick(&mut rt);
    rt.pointer_move(x + 50.0, y + 45.0);
    tick(&mut rt);
    assert_eq!(drawn(&rt, "area/row/Frame"), [38.0, 25.0, 176.0, 116.0]);
    release(&mut rt, (x + 50.0, y + 45.0));
    assert_eq!(held(&rt, "Frame"), Rect::new(40.0, 24.0, 176.0, 116.0));
    assert_eq!(said(&rt), "Frame moved to 40, 24.");
    assert_eq!(focused(&rt), "", "a press on the box takes focus away");
}

#[test]
fn a_press_released_within_the_threshold_changes_nothing() {
    let mut rt = run(Setup::Frame);
    drop(&mut rt, "area/row/Frame/se", (2.0, 0.0));
    assert!(rt.state.heard.is_empty());
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 136.0, 96.0]);
}

#[test]
fn a_window_blur_puts_a_dragged_box_back() {
    let mut rt = run(Setup::Frame);
    let to = drag(&mut rt, "area/row/Frame/e", (40.0, 0.0));
    assert_eq!(drawn(&rt, "area/row/Frame")[2], 176.0);
    rt.window_focus(false);
    tick(&mut rt);
    rt.window_focus(true);
    release(&mut rt, to);
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 136.0, 96.0]);
    assert!(rt.state.heard.is_empty());
}

#[test]
fn the_video_keeps_16_by_9_within_its_limits_and_shift_moves_16_points() {
    let mut rt = run(Setup::Video);
    drop(&mut rt, "area/row/Video", (-56.0, -27.0));
    assert_eq!(held(&rt, "Video"), Rect::new(0.0, 16.0, 160.0, 90.0));
    drop(&mut rt, "area/row/Video/se", (64.0, 0.0));
    assert_eq!(held(&rt, "Video"), Rect::new(0.0, 16.0, 224.0, 126.0));
    drop(&mut rt, "area/row/Video/e", (200.0, 0.0));
    assert_eq!(held(&rt, "Video"), Rect::new(0.0, 7.0, 256.0, 144.0));
    focus(&mut rt, "area/row/Video/se");
    key(&mut rt, Key::Left, SHIFT);
    assert_eq!(held(&rt, "Video"), Rect::new(0.0, 7.0, 240.0, 135.0));
    rt.update(|s, _| s.boxes[0].limits.aspect = None);
    focus(&mut rt, "area/row/Video/se");
    key(&mut rt, Key::Up, SHIFT);
    assert_eq!(held(&rt, "Video"), Rect::new(0.0, 7.0, 240.0, 119.0));
    assert_eq!(said(&rt), "Video resized to 240 by 119.");
    let names: Vec<String> = ["nw", "ne", "e", "se", "sw", "w"]
        .iter()
        .map(|code| node(&rt, &format!("area/row/Video/{code}"))["name"].to_string())
        .collect();
    assert_eq!(
        names,
        [
            "\"Resize top left\"",
            "\"Resize top right\"",
            "\"Resize right\"",
            "\"Resize bottom right\"",
            "\"Resize bottom left\"",
            "\"Resize left\""
        ]
    );
}

#[test]
fn shift_held_during_a_corner_drag_keeps_the_ratio_the_box_had_at_the_press() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| s.boxes[0].rect = Rect::new(20.0, 20.0, 160.0, 100.0));
    tick(&mut rt);
    rt.physical_input(PhysicalInput::Modifiers(SHIFT));
    let to = drag(&mut rt, "area/row/Frame/se", (40.0, 0.0));
    assert_eq!(drawn(&rt, "area/row/Frame"), [20.0, 20.0, 200.0, 125.0]);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    release(&mut rt, to);
    assert_eq!(
        held(&rt, "Frame"),
        Rect::new(20.0, 20.0, 200.0, 124.0),
        "rounded to 4"
    );
}

#[test]
fn a_zoomed_drag_follows_the_pointer_the_locked_window_takes_none_and_code_resizes_mail() {
    let mut rt = run(Setup::Desktop);
    let to = drag(&mut rt, "area/row/Mail/se", (30.0, 15.0));
    let [_, _, w, h] = rect(&rt, "area/row/Mail");
    assert_eq!((w, h), (150.0, 90.0), "200 by 120, drawn at three quarters");
    assert_eq!(node(&rt, "look/Mail")["name"], "resizing");
    release(&mut rt, to);
    assert_eq!(held(&rt, "Mail"), Rect::new(20.0, 20.0, 200.0, 120.0));
    assert_eq!(said(&rt), "Mail is 200 by 120.");
    let notes = node(&rt, "area/row/Notes");
    assert!(states(&notes).contains(&"disabled"), "{notes}");
    let corner = node(&rt, "area/row/Notes/se");
    assert!(states(&corner).contains(&"disabled"), "{corner}");
    drop(&mut rt, "area/row/Notes/se", (30.0, 15.0));
    drop(&mut rt, "area/row/Notes", (30.0, 15.0));
    assert_eq!(held(&rt, "Notes"), Rect::new(200.0, 100.0, 140.0, 100.0));
    focus(&mut rt, "area/row/Notes/se");
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(rt.state.keys_past_the_area, 0, "the arrow is the resize's");
    rt.update(|s, _| {
        let grow = s.resize.model().resize_by(
            &s.boxes,
            &"Mail",
            Handle::SouthEast,
            Point::new(40.0, 40.0),
        );
        s.boxes[0].rect = grow.unwrap().rect;
    });
    assert_eq!(held(&rt, "Mail"), Rect::new(20.0, 20.0, 240.0, 160.0));
}

#[test]
fn a_change_the_app_refuses_stays_put_and_says_nothing() {
    let mut rt = run(Setup::Refuses);
    focus(&mut rt, "area/row/Frame/se");
    plain(&mut rt, Key::Right);
    drop(&mut rt, "area/row/Frame/se", (40.0, 20.0));
    assert_eq!(rt.state.heard.len(), 2);
    assert_eq!(drawn(&rt, "area/row/Frame"), [68.0, 40.0, 136.0, 96.0]);
    assert_eq!(said(&rt), "");
}

#[test]
fn each_handle_shows_its_resize_cursor_and_the_box_the_move_cursor() {
    let mut rt = run(Setup::Frame);
    for (key, cursor) in [
        ("area/row/Frame/n", Cursor::ResizeNs),
        ("area/row/Frame/e", Cursor::ResizeEw),
        ("area/row/Frame/ne", Cursor::ResizeNesw),
        ("area/row/Frame/se", Cursor::ResizeNwse),
    ] {
        let (x, y) = center(&rt, key);
        rt.pointer_move(x, y);
        tick(&mut rt);
        assert_eq!(rt.cursor(), cursor, "{key}");
    }
    let [x, y, _, _] = rect(&rt, "area/row/Frame");
    rt.pointer_move(x + 40.0, y + 40.0);
    tick(&mut rt);
    assert_eq!(rt.cursor(), Cursor::Move);
}

#[test]
fn a_window_locked_during_its_drag_keeps_it_and_then_reads_disabled() {
    let mut rt = run(Setup::Desktop);
    let to = drag(&mut rt, "area/row/Mail/se", (30.0, 15.0));
    let drawn = rect(&rt, "area/row/Mail");
    rt.update(|s, _| s.boxes[0].locked = true);
    tick(&mut rt);
    assert_eq!(rect(&rt, "area/row/Mail"), drawn);
    release(&mut rt, to);
    assert_eq!(held(&rt, "Mail"), Rect::new(20.0, 20.0, 200.0, 120.0));
    for key in ["area/row/Mail", "area/row/Mail/se"] {
        assert!(states(&node(&rt, key)).contains(&"disabled"), "{key}");
    }
}

#[test]
fn escape_while_a_locked_windows_corner_is_pressed_reaches_the_app() {
    let mut rt = run(Setup::Desktop);
    let (x, y) = center(&rt, "area/row/Notes/se");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(&mut rt);
    assert_eq!(focused(&rt), "area/row/Notes/se", "the press focused it");
    plain(&mut rt, Key::Escape);
    assert_eq!(rt.state.keys_past_the_area, 1);
    release(&mut rt, (x, y));
    assert!(rt.state.heard.is_empty());
}

#[test]
fn a_touch_pan_from_a_locked_box_or_its_handle_scrolls_the_page() {
    // Rune boosts successive flings. Compare each start on a page at rest.
    fn swipe(at: impl FnOnce(&Runtime<App>) -> (f32, f32)) -> f32 {
        let rt = &mut run(Setup::Scrolls);
        let (x, y) = at(rt);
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
    let from_the_handle = swipe(|rt| center(rt, "area/row/Frame/s"));
    let from_the_box = swipe(|rt| {
        let [x, y, _, _] = rect(rt, "area/row/Frame");
        (x + 40.0, y + 40.0)
    });
    let from_the_area = swipe(|rt| (20.0, rect(rt, "area/row/Frame")[1] + 40.0));
    assert!(from_the_area > 20.0, "the area scrolls {from_the_area}");
    assert_eq!(from_the_handle, from_the_area);
    assert_eq!(from_the_box, from_the_area);
}

#[test]
fn an_arrow_on_a_corner_after_a_drop_to_no_width_lets_the_height_lead_as_vercel_does() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| {
        s.boxes[0].rect = Rect::new(20.0, 20.0, 20.0, 80.0);
        s.boxes[0].limits = Limits {
            aspect: Some(0.25),
            ..Limits::default()
        };
    });
    tick(&mut rt);
    drop(&mut rt, "area/row/Frame/e", (-19.0, 0.0));
    assert_eq!(held(&rt, "Frame"), Rect::new(20.0, 60.0, 0.0, 4.0));
    focus(&mut rt, "area/row/Frame/se");
    plain(&mut rt, Key::Down);
    assert_eq!(held(&rt, "Frame"), Rect::new(20.0, 60.0, 2.0, 8.0));
    assert_eq!(said(&rt), "Frame resized to 2 by 8.");
}

#[test]
fn the_drop_keeps_the_shift_of_the_last_move_when_shift_goes_up_in_the_frame_of_the_release() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| s.boxes[0].rect = Rect::new(20.0, 20.0, 160.0, 100.0));
    tick(&mut rt);
    let (x, y) = center(&rt, "area/row/Frame/se");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(&mut rt);
    rt.physical_input(PhysicalInput::Modifiers(SHIFT));
    rt.pointer_move(x + 40.0, y);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.pointer_up(x + 40.0, y);
    tick(&mut rt);
    assert_eq!(held(&rt, "Frame"), Rect::new(20.0, 20.0, 200.0, 124.0));
    assert_eq!(said(&rt), "Frame resized to 200 by 124.");
}

#[test]
fn shift_pressed_after_the_last_move_in_the_frame_of_the_release_keeps_no_ratio() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| s.boxes[0].rect = Rect::new(20.0, 20.0, 160.0, 100.0));
    tick(&mut rt);
    let (x, y) = center(&rt, "area/row/Frame/se");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(&mut rt);
    rt.pointer_move(x + 40.0, y);
    rt.physical_input(PhysicalInput::Modifiers(SHIFT));
    rt.pointer_up(x + 40.0, y);
    tick(&mut rt);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    assert_eq!(held(&rt, "Frame"), Rect::new(20.0, 20.0, 200.0, 100.0));
}

#[test]
fn a_handle_the_kit_focuses_by_keys_only_reads_shift_as_each_move_finds_it() {
    let shift = |held| match held {
        true => SHIFT,
        false => Mods::default(),
    };
    let mut dropped = Vec::new();
    for at_the_press in [false, true] {
        let mut rt = run(Setup::Frame);
        rt.update(|s, tx| {
            s.boxes[0].rect = Rect::new(20.0, 20.0, 160.0, 100.0);
            s.keyboard_focus_only = true;
            tx.focus("before", true);
        });
        rt.physical_input(PhysicalInput::Modifiers(shift(at_the_press)));
        tick(&mut rt);
        let (x, y) = center(&rt, "area/row/Frame/se");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        tick(&mut rt);
        assert_eq!(focused(&rt), "", "the press focuses nothing");
        rt.physical_input(PhysicalInput::Modifiers(shift(!at_the_press)));
        tick(&mut rt);
        rt.pointer_move(x + 40.0, y);
        tick(&mut rt);
        release(&mut rt, (x + 40.0, y));
        dropped.push((held(&rt, "Frame"), said(&rt)));
    }
    assert_eq!(
        dropped,
        [
            (
                Rect::new(20.0, 20.0, 200.0, 124.0),
                "Frame resized to 200 by 124.".to_owned()
            ),
            (
                Rect::new(20.0, 20.0, 200.0, 100.0),
                "Frame resized to 200 by 100.".to_owned()
            ),
        ]
    );
}

#[test]
fn an_edge_handle_on_a_box_shorter_than_the_grip_is_a_square_on_the_edges_middle() {
    let mut rt = run(Setup::Thin);
    let [x, y, w, h] = rect(&rt, "area/row/Frame");
    assert_eq!(h, 8.0);
    let middle = (x + w, y + h / 2.0);
    assert_eq!(
        rect(&rt, "area/row/Frame/e"),
        [x + w - 6.0, y - 2.0, 12.0, 12.0]
    );
    rt.pointer_move(middle.0, middle.1);
    tick(&mut rt);
    assert_eq!(rt.cursor(), Cursor::ResizeEw);
    rt.pointer_down(middle.0, middle.1);
    tick(&mut rt);
    rt.pointer_move(middle.0 + 20.0, middle.1);
    tick(&mut rt);
    release(&mut rt, (middle.0 + 20.0, middle.1));
    assert_eq!(
        rt.state.heard,
        [("Frame", Rect::new(68.0, 40.0, 156.0, 8.0), Reason::Drag)]
    );
}

#[test]
fn the_default_message_writes_numbers_as_javascript_does() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| {
        s.boxes[0].rect = Rect::new(68.0, 40.0, 1.0, 96.0);
        s.boxes[0].limits.min.w = 0.0;
        s.resize.set_options(Options {
            step: 0.1,
            large_step: None,
        });
    });
    tick(&mut rt);
    focus(&mut rt, "area/row/Frame/e");
    for _ in 0..10 {
        plain(&mut rt, Key::Left);
    }
    assert_eq!(held(&rt, "Frame").w, 1.3877787807814457e-16);
    assert_eq!(said(&rt), "Frame resized to 1.3877787807814457e-16 by 96.");
    rt.update(|s, _| {
        s.boxes[0].limits.bounds = None;
        s.resize.set_options(Options {
            step: 1.0,
            large_step: Some(1e21),
        });
    });
    tick(&mut rt);
    focus(&mut rt, "area/row/Frame/e");
    key(&mut rt, Key::Right, SHIFT);
    assert_eq!(said(&rt), "Frame resized to 1e+21 by 96.");
}

#[test]
fn a_box_under_its_least_width_with_less_room_than_that_takes_its_least_width() {
    let mut rt = run(Setup::Frame);
    rt.update(|s, _| s.boxes[0].rect = Rect::new(240.0, 40.0, 20.0, 96.0));
    tick(&mut rt);
    focus(&mut rt, "area/row/Frame/e");
    plain(&mut rt, Key::Right);
    assert_eq!(held(&rt, "Frame"), Rect::new(240.0, 40.0, 60.0, 96.0));
    assert_eq!(said(&rt), "Frame resized to 60 by 96.");
}

#[test]
fn escape_puts_back_a_box_disabled_during_its_drag() {
    let mut rt = run(Setup::Desktop);
    let to = drag(&mut rt, "area/row/Mail/se", (30.0, 15.0));
    rt.update(|s, _| s.boxes[0].locked = true);
    tick(&mut rt);
    plain(&mut rt, Key::Escape);
    release(&mut rt, to);
    assert!(rt.state.heard.is_empty());
    assert!(states(&node(&rt, "area/row/Mail/se")).contains(&"disabled"));
}
