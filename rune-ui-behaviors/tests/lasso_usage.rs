mod common;

use common::drive::{FRAME, find, focus, focused, node, rect, states};
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, ScrollSpec, TouchPhase, Tx, col, el,
    text,
};
use rune_ui_behaviors::{Lasso, LassoState, lens};
use serde_json::Value;
use ui_behaviors::{Item, Lasso as Model, Point, Rect};

const SHAPES: [(&str, f32, f32); 4] = [
    ("Circle", 24.0, 24.0),
    ("Square", 134.0, 36.0),
    ("Dot", 70.0, 130.0),
    ("Tile", 206.0, 116.0),
];

struct Shape {
    name: &'static str,
    at: (f32, f32),
}

impl Item for Shape {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Takes,
    Refuses,
    Locked,
    OwnWords,
    Silent,
    Zoomed,
    Scrolls,
}

struct App {
    shapes: Vec<Shape>,
    lasso: LassoState<&'static str>,
    selected: Vec<&'static str>,
    setup: Setup,
    asked: Vec<Vec<&'static str>>,
}

const ZOOM: f32 = 0.5;

fn surface(setup: Setup) -> Lasso<App, Vec<Shape>> {
    let lasso = Lasso::new("shapes", lens!(App => shapes, lasso))
        .item(|s: &App, item| {
            let shape = s.shapes.iter().find(|t| t.name == *item.key).unwrap();
            let look = el()
                .role("checkbox")
                .label(item.label.to_string())
                .checked(s.selected.contains(item.key))
                .absolute(shape.at.0, shape.at.1)
                .size(56.0, 56.0)
                .center()
                .child(text(item.label.to_string()));
            match item.touched {
                true => look.description("touched"),
                false => look,
            }
        })
        .selected(|s: &App| s.selected.clone())
        .on_select(|s: &mut App, keys, _: &mut Tx| {
            s.asked.push(keys.clone());
            if s.setup == Setup::Refuses {
                return false;
            }
            s.selected = keys;
            true
        });
    match setup {
        Setup::Locked => lasso.selectable(|_, key| *key != "Square"),
        Setup::OwnWords => lasso.message(|_, count| format!("{count} shapes chosen")),
        Setup::Silent => lasso.message(|_, _| String::new()),
        Setup::Takes | Setup::Refuses | Setup::Zoomed | Setup::Scrolls => lasso,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut shapes = surface(s.setup).view(s, cx, "Shapes").size(320.0, 208.0);
    if s.setup == Setup::Zoomed {
        shapes = shapes.scale(ZOOM).origin(0.0, 0.0);
    }
    let shapes = match s.setup {
        Setup::Scrolls => col()
            .key("scroll")
            .size(340.0, 160.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(shapes)
            .child(el().size(320.0, 400.0)),
        _ => col().child(shapes),
    };
    col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(shapes)
}

fn run_with(setup: Setup, selected: &[&'static str]) -> Runtime<App> {
    let app = App {
        shapes: (SHAPES.iter())
            .map(|&(name, x, y)| Shape { name, at: (x, y) })
            .collect(),
        lasso: LassoState::new(Model::new()),
        selected: selected.to_vec(),
        setup,
        asked: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (360.0, 280.0), Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn run(setup: Setup) -> Runtime<App> {
    run_with(setup, &[])
}

fn in_window(rt: &Runtime<App>, (x, y): (f32, f32), scale: f32) -> (f32, f32) {
    let [ox, oy, _, _] = rect(rt, "shapes");
    (ox + x * scale, oy + y * scale)
}

fn press(rt: &mut Runtime<App>, at: (f32, f32)) {
    rt.pointer_move(at.0, at.1);
    rt.pointer_down(at.0, at.1);
    rt.frame(FRAME);
}

fn move_to(rt: &mut Runtime<App>, from: (f32, f32), to: (f32, f32)) {
    for step in 1..=8 {
        let t = step as f32 / 8.0;
        rt.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        rt.frame(FRAME);
    }
}

fn release(rt: &mut Runtime<App>, at: (f32, f32)) {
    rt.pointer_up(at.0, at.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn lasso(rt: &mut Runtime<App>, from: (f32, f32), to: (f32, f32)) {
    let (from, to) = (in_window(rt, from, 1.0), in_window(rt, to, 1.0));
    press(rt, from);
    move_to(rt, from, to);
    release(rt, to);
}

fn said(rt: &Runtime<App>) -> Vec<(String, Vec<String>)> {
    fn statuses(v: &Value, out: &mut Vec<(String, Vec<String>)>) {
        let name = v["name"].as_str().unwrap_or_default();
        let name = name.trim_end_matches('\u{200B}');
        if v["role"] == "status" && v.get("key").is_none() && !name.is_empty() {
            let st = states(v).into_iter().map(str::to_owned).collect();
            out.push((name.to_owned(), st));
        }
        for child in v["children"].as_array().into_iter().flatten() {
            statuses(child, out);
        }
    }
    let mut out = Vec::new();
    statuses(&rt.accessibility_json(), &mut out);
    out
}

fn politely(words: &str) -> Vec<(String, Vec<String>)> {
    vec![(words.to_owned(), vec!["live-polite".to_owned()])]
}

fn checked(rt: &Runtime<App>) -> Vec<&'static str> {
    (SHAPES.iter())
        .map(|&(name, ..)| name)
        .filter(|name| states(&node(rt, &format!("shapes/row/{name}"))).contains(&"checked"))
        .collect()
}

fn touched(rt: &Runtime<App>) -> Vec<&'static str> {
    (SHAPES.iter())
        .map(|&(name, ..)| name)
        .filter(|name| node(rt, &format!("shapes/row/{name}"))["description"] == "touched")
        .collect()
}

fn drawn(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    (rt.elements().into_iter())
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .map(|e| e.rect)
}

#[test]
fn a_rectangle_selects_the_shapes_it_touches_and_a_reader_hears_how_many() {
    let mut rt = run(Setup::Takes);
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
    assert_eq!(rt.state.selected, ["Circle", "Square"]);
    assert_eq!(checked(&rt), ["Circle", "Square"]);
    assert_eq!(said(&rt), politely("2 items selected."));
}

#[test]
fn escape_lets_go_of_the_rectangle_and_the_selection_stays() {
    let mut rt = run_with(Setup::Takes, &["Circle", "Square"]);
    let from = in_window(&rt, (300.0, 200.0), 1.0);
    let to = in_window(&rt, (40.0, 100.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Dot", "Tile"]);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    assert_eq!(touched(&rt), Vec::<&str>::new());
    release(&mut rt, to);
    assert!(rt.state.asked.is_empty());
    assert_eq!(checked(&rt), ["Circle", "Square"]);
    assert_eq!(said(&rt), []);
}

#[test]
fn the_rectangle_spans_the_press_and_the_pointer_out_of_the_accessibility_tree() {
    let mut rt = run(Setup::Takes);
    let [ox, oy, _, _] = rect(&rt, "shapes");
    let from = in_window(&rt, (200.0, 70.0), 1.0);
    let to = in_window(&rt, (8.0, 8.0), 1.0);
    press(&mut rt, from);
    assert_eq!(
        drawn(&rt, "shapes/lasso"),
        None,
        "a press draws nothing yet"
    );
    move_to(&mut rt, from, to);
    assert_eq!(
        drawn(&rt, "shapes/lasso"),
        Some([ox + 8.0, oy + 8.0, 192.0, 62.0])
    );
    let tree = rt.accessibility_json();
    assert!(find(&tree, "shapes/lasso").is_none());
    let surface = find(&tree, "shapes").unwrap();
    assert_eq!(surface["role"], "group");
    assert_eq!(surface["name"], "Shapes");
    let read: Vec<&str> = (surface["children"].as_array().into_iter().flatten())
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert_eq!(read, ["Circle", "Square", "Dot", "Tile"]);
    assert_eq!(touched(&rt), ["Circle", "Square"]);
    release(&mut rt, to);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
}

#[test]
fn a_drag_that_starts_on_a_shape_or_its_text_draws_and_selects_nothing() {
    let mut rt = run(Setup::Takes);
    let [x, y, w, h] = rect(&rt, "shapes/row/Square");
    for from in [(x + w / 2.0, y + h - 2.0), (x + w / 2.0, y + h / 2.0)] {
        let to = (from.0 + 120.0, from.1 + 90.0);
        press(&mut rt, from);
        move_to(&mut rt, from, to);
        assert_eq!(drawn(&rt, "shapes/lasso"), None);
        release(&mut rt, to);
    }
    assert!(rt.state.asked.is_empty());
    assert_eq!(said(&rt), []);
}

#[test]
fn a_press_that_moves_less_than_three_points_selects_nothing() {
    let mut rt = run_with(Setup::Takes, &["Tile"]);
    let from = in_window(&rt, (10.0, 10.0), 1.0);
    press(&mut rt, from);
    rt.pointer_move(from.0 + 2.0, from.1);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    release(&mut rt, (from.0 + 2.0, from.1));
    assert!(rt.state.asked.is_empty());
    assert_eq!(checked(&rt), ["Tile"]);
}

#[test]
fn shift_at_the_press_adds_what_was_selected_first() {
    let mut rt = run_with(Setup::Takes, &["Tile"]);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rt.physical_input(PhysicalInput::Modifiers(shift));
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 70.0), 1.0);
    press(&mut rt, from);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Circle", "Tile"]);
    release(&mut rt, to);
    assert_eq!(rt.state.asked, [vec!["Tile", "Circle"]]);
    assert_eq!(said(&rt), politely("2 items selected."));
}

#[test]
fn without_shift_a_rectangle_replaces_the_selection() {
    let mut rt = run_with(Setup::Takes, &["Tile"]);
    lasso(&mut rt, (8.0, 8.0), (100.0, 70.0));
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
    assert_eq!(checked(&rt), ["Circle"]);
    assert_eq!(said(&rt), politely("1 item selected."));
}

#[test]
fn a_rectangle_over_empty_space_clears_the_selection() {
    let mut rt = run_with(Setup::Takes, &["Tile"]);
    lasso(&mut rt, (280.0, 8.0), (310.0, 30.0));
    assert_eq!(rt.state.asked, [Vec::<&str>::new()]);
    assert_eq!(checked(&rt), Vec::<&str>::new());
    assert_eq!(said(&rt), politely("0 items selected."));
}

#[test]
fn a_shape_selectable_refuses_stays_out() {
    let mut rt = run(Setup::Locked);
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
    assert_eq!(said(&rt), politely("1 item selected."));
}

#[test]
fn a_selection_the_app_refuses_says_nothing() {
    let mut rt = run_with(Setup::Refuses, &["Tile"]);
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
    assert_eq!(checked(&rt), ["Tile"]);
    assert_eq!(said(&rt), []);
}

#[test]
fn the_app_s_words_replace_vercel_s_and_empty_words_say_nothing() {
    let mut rt = run(Setup::OwnWords);
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(said(&rt), politely("2 shapes chosen"));
    let mut rt = run(Setup::Silent);
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(rt.state.selected, ["Circle", "Square"]);
    assert_eq!(said(&rt), []);
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_select_what_the_move_touched() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (200.0, 70.0), 1.0);
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    rt.pointer_move(to.0, to.1);
    rt.pointer_up(to.0, to.1);
    rt.frame(FRAME);
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
}

#[test]
fn a_window_blur_lets_go_of_the_rectangle() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (200.0, 70.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    rt.window_focus(false);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    rt.window_focus(true);
    release(&mut rt, to);
    assert!(rt.state.asked.is_empty());
}

#[test]
fn a_press_on_the_surface_takes_focus_from_where_it_was() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "before");
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(focused(&rt), "");
}

#[test]
fn a_surface_drawn_at_half_its_size_selects_in_its_own_points() {
    let mut rt = run(Setup::Zoomed);
    let from = in_window(&rt, (8.0, 8.0), ZOOM);
    let to = in_window(&rt, (200.0, 70.0), ZOOM);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    let [ox, oy, _, _] = rect(&rt, "shapes");
    let expected = [ox + 8.0 * ZOOM, oy + 8.0 * ZOOM, 192.0 * ZOOM, 62.0 * ZOOM];
    assert_eq!(drawn(&rt, "shapes/lasso"), Some(expected));
    release(&mut rt, to);
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
}

#[test]
fn a_scroll_during_the_drag_keeps_the_press_corner_on_the_point_pressed() {
    let mut rt = run(Setup::Scrolls);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 100.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Circle"]);
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 60.0));
    rt.frame(FRAME);
    rt.pointer_move(to.0, to.1);
    rt.frame(FRAME);
    let [ox, oy, _, _] = rect(&rt, "shapes");
    assert_eq!(
        drawn(&rt, "shapes/lasso"),
        Some([ox + 8.0, oy + 8.0, 92.0, 152.0]),
        "the pointer is at (100, 160) in the surface's points once it scrolls up 60"
    );
    assert_eq!(touched(&rt), ["Circle", "Dot"]);
    release(&mut rt, to);
    assert_eq!(rt.state.asked, [vec!["Circle", "Dot"]]);
}

#[test]
fn a_touch_draws_at_once() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (200.0, 70.0), 1.0);
    rt.touch(1, TouchPhase::Started, from.0, from.1, 0.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Moved, to.0, to.1, 0.02);
    rt.frame(FRAME);
    assert!(drawn(&rt, "shapes/lasso").is_some());
    rt.touch(1, TouchPhase::Ended, to.0, to.1, 0.04);
    rt.frame(FRAME);
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
}

#[test]
fn a_touch_on_the_surface_ends_the_mouse_s_rectangle_where_the_mouse_left_it() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 70.0), 1.0);
    let touch = in_window(&rt, (290.0, 190.0), 1.0);
    let touch_to = in_window(&rt, (200.0, 100.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Circle"]);
    rt.touch(1, TouchPhase::Started, touch.0, touch.1, 0.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
    assert_eq!(said(&rt), politely("1 item selected."));
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    rt.touch(1, TouchPhase::Moved, touch_to.0, touch_to.1, 0.02);
    rt.frame(FRAME);
    assert_eq!(touched(&rt), ["Tile"]);
    rt.touch(1, TouchPhase::Ended, touch_to.0, touch_to.1, 0.04);
    rt.frame(FRAME);
    release(&mut rt, to);
    assert_eq!(rt.state.asked, [vec!["Circle"], vec!["Tile"]]);

    press(&mut rt, from);
    rt.pointer_move(from.0 + 2.0, from.1);
    rt.frame(FRAME);
    rt.touch(2, TouchPhase::Started, touch.0, touch.1, 1.0);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    rt.touch(2, TouchPhase::Ended, touch.0, touch.1, 1.02);
    rt.frame(FRAME);
    release(&mut rt, from);
    assert_eq!(
        rt.state.asked,
        [vec!["Circle"], vec!["Tile"]],
        "a mouse press under 3 points selects nothing"
    );
}

#[test]
fn a_touch_on_a_shape_under_the_rectangle_draws_nothing() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 75.0), 1.0);
    let on_circle = in_window(&rt, (52.0, 52.0), 1.0);
    let touch_to = in_window(&rt, (200.0, 70.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Circle"]);
    rt.touch(1, TouchPhase::Started, on_circle.0, on_circle.1, 0.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Moved, touch_to.0, touch_to.1, 0.02);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    assert_eq!(touched(&rt), Vec::<&str>::new());
    rt.touch(1, TouchPhase::Ended, touch_to.0, touch_to.1, 0.04);
    rt.frame(FRAME);
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
}

#[test]
fn a_second_press_lets_go_of_a_rectangle_whose_release_was_lost() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 75.0), 1.0);
    let on_circle = in_window(&rt, (52.0, 52.0), 1.0);
    let away = in_window(&rt, (200.0, 70.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    rt.pointer_down(on_circle.0, on_circle.1);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    move_to(&mut rt, on_circle, away);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    release(&mut rt, away);
    assert!(rt.state.asked.is_empty());
}

#[test]
fn a_second_mouse_press_with_no_release_where_the_mouse_moved_in_its_frame_selects_what_it_showed()
{
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 70.0), 1.0);
    let second = in_window(&rt, (200.0, 105.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    assert_eq!(touched(&rt), ["Circle"]);
    rt.pointer_move(second.0, second.1);
    rt.pointer_down(second.0, second.1);
    rt.frame(FRAME);
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
    assert_eq!(said(&rt), politely("1 item selected."));
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    release(&mut rt, second);
    assert_eq!(rt.state.asked, [vec!["Circle"]]);
}

#[test]
fn a_second_mouse_press_on_the_surface_in_a_later_frame_than_the_move_selects_nothing() {
    let mut rt = run(Setup::Takes);
    let from = in_window(&rt, (8.0, 8.0), 1.0);
    let to = in_window(&rt, (100.0, 70.0), 1.0);
    let second = in_window(&rt, (200.0, 105.0), 1.0);
    press(&mut rt, from);
    move_to(&mut rt, from, to);
    rt.pointer_move(second.0, second.1);
    rt.frame(FRAME);
    assert_eq!(touched(&rt), ["Circle", "Square"]);
    rt.pointer_down(second.0, second.1);
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    release(&mut rt, second);
    assert!(rt.state.asked.is_empty());
    assert!(said(&rt).is_empty());
}

#[test]
fn a_state_made_from_a_model_with_a_press_open_cancels_that_press() {
    let mut model = Model::new();
    let circle = ("Circle", Rect::from_xywh_f32([24.0, 24.0, 56.0, 56.0]));
    let id = model.press(Point::new(8.0, 8.0), false, [], [circle], |_| true);
    model.drag_to(id.unwrap(), Point::new(100.0, 70.0));
    assert!(model.draft().is_some());
    let state = LassoState::new(model);
    assert_eq!(state.model().drag_id(), None);
    assert!(state.model().draft().is_none());
    let app = App {
        shapes: (SHAPES.iter())
            .map(|&(name, x, y)| Shape { name, at: (x, y) })
            .collect(),
        lasso: state,
        selected: Vec::new(),
        setup: Setup::Takes,
        asked: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (360.0, 280.0), Env::default());
    rt.frame(FRAME);
    assert_eq!(drawn(&rt, "shapes/lasso"), None);
    assert_eq!(touched(&rt), Vec::<&str>::new());
    lasso(&mut rt, (8.0, 8.0), (200.0, 70.0));
    assert_eq!(rt.state.asked, [vec!["Circle", "Square"]]);
}
