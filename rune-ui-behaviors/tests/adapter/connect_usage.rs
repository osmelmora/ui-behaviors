use crate::common;

use common::drive::{FRAME, center, click, focus, focused, key, plain, rect};
use rune::{Cx, El, Env, Key, Mods, Runtime, Tx, col, el};
use rune_ui_behaviors::{Connect, Move, lens};
use serde_json::Value;
use ui_behaviors::connect::{By, Message, Role};
use ui_behaviors::moving::Piece;
use ui_behaviors::{Item, Move as MoveModel, Point};

struct Port {
    key: &'static str,
    name: &'static str,
    /// The center, in the board's points.
    at: (f32, f32),
}

impl Item for Port {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.name
    }
}

struct Node {
    name: &'static str,
    at: Point,
}

impl Item for Node {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

impl Piece for Node {
    fn position(&self) -> Point {
        self.at
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setup {
    Board,
    Refuses,
    OwnWords,
    Scaled,
    InMoveItems,
}

struct App {
    ports: Vec<Port>,
    connect: ui_behaviors::Connect<&'static str>,
    nodes: Vec<Node>,
    moving: MoveModel<&'static str>,
    setup: Setup,
    edges: Vec<(&'static str, &'static str)>,
    asked: usize,
}

const SIZE: f32 = 12.0;
const SCALE: f32 = 2.0;

fn wire(setup: Setup) -> Connect<App, Vec<Port>> {
    let wire = Connect::new("board", lens!(App => ports, connect))
        .can_connect(|_: &App, from, to| from.ends_with(".out") && to.ends_with(".in"))
        .on_connect(|s: &mut App, from, to, _: &mut Tx| {
            s.asked += 1;
            if s.setup == Setup::Refuses {
                return false;
            }
            s.edges.push((from, to));
            true
        });
    match setup {
        Setup::OwnWords => wire.message(|_: &App, message| match message {
            Message::Connect { from, to } => format!("{from} into {to}."),
            _ => String::new(),
        }),
        _ => wire,
    }
}

fn port_el(port: &Port) -> El {
    let (x, y) = (port.at.0 - SIZE / 2.0, port.at.1 - SIZE / 2.0);
    el().absolute(x, y).size(SIZE, SIZE)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let wire = wire(s.setup);
    let mut board = match s.setup {
        Setup::InMoveItems => {
            let ports = wire.clone();
            let nodes =
                Move::new("nodes", lens!(App => nodes, moving)).item(move |s: &App, item| {
                    let port = s.ports.iter().find(|p| p.key.starts_with(*item.key));
                    let look = el().absolute(14.0, 14.0).size(SIZE, SIZE);
                    let port = port.map(|p| ports.port(s, &p.key, look));
                    el().size(40.0, 40.0).children(port)
                });
            el().child(nodes.view(s, cx, "Nodes").size(400.0, 260.0))
        }
        _ => el().children(
            s.ports
                .iter()
                .map(|port| wire.port(s, &port.key, port_el(port))),
        ),
    };
    board = board.size(400.0, 260.0);
    if s.setup == Setup::Scaled {
        board = board.scale(SCALE).origin(0.0, 0.0);
    }
    col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(wire.board(board))
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run(setup: Setup) -> Runtime<App> {
    let port = |key, name, at| Port { key, name, at };
    let app = App {
        ports: vec![
            port("a.out", "Prompt", (100.0, 50.0)),
            port("b.in", "Answer", (300.0, 50.0)),
            port("c.in", "Summary", (100.0, 200.0)),
            port("d.out", "Context", (300.0, 200.0)),
        ],
        connect: ui_behaviors::Connect::new(),
        nodes: vec![
            Node {
                name: "a",
                at: Point::new(80.0, 30.0),
            },
            Node {
                name: "b",
                at: Point::new(280.0, 30.0),
            },
        ],
        moving: MoveModel::default(),
        setup,
        edges: Vec::new(),
        asked: 0,
    };
    let size = match setup {
        Setup::Scaled => (900.0, 600.0),
        _ => (480.0, 320.0),
    };
    let mut rt = Runtime::new(app, view, size, Env::default());
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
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

fn row(key: &str) -> String {
    format!("board/row/{key}")
}

fn line(rt: &Runtime<App>) -> Option<(&'static str, Option<&'static str>, By)> {
    let draft = rt.state.connect.draft()?;
    Some((*draft.from(), draft.to().copied(), draft.by()))
}

fn enter(rt: &mut Runtime<App>) {
    plain(rt, Key::Enter);
}

/// A mouse press on `from`'s center, a move to `to`, in window points, in two steps, and a
/// release there.
fn drag(rt: &mut Runtime<App>, from: &str, to: (f32, f32)) {
    let (x, y) = center(rt, &row(from));
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move((x + to.0) / 2.0, (y + to.1) / 2.0);
    rt.frame(FRAME);
    rt.pointer_move(to.0, to.1);
    rt.frame(FRAME);
}

#[test]
fn enter_starts_the_arrows_choose_and_enter_connects_in_vercel_s_words() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
    assert_eq!(
        said(&rt),
        "Connecting from Prompt. Arrows choose a port, Enter connects, Escape cancels."
    );
    plain(&mut rt, Key::Down);
    assert_eq!(said(&rt), "To Summary.");
    assert_eq!(rt.state.connect.role(&"c.in"), Some(Role::Target));
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "To Answer.");
    assert_eq!(focused(&rt), "board/row/a.out(ring)");
    enter(&mut rt);
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
    assert_eq!(said(&rt), "Connected Prompt to Answer.");
    assert_eq!(line(&rt), None);
    assert_eq!(focused(&rt), "board/row/a.out(ring)");
}

#[test]
fn escape_lets_go_says_canceled_and_keeps_focus_on_the_port() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/a.out");
    key(&mut rt, Key::Text(" ".into()), Mods::default());
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Escape);
    assert_eq!(said(&rt), "Canceled.");
    assert_eq!(line(&rt), None);
    assert_eq!(rt.state.asked, 0);
    assert_eq!(focused(&rt), "board/row/a.out(ring)");
}

#[test]
fn a_press_then_a_press_on_a_port_that_can_take_the_line_connects() {
    let mut rt = run(Setup::Board);
    click(&mut rt, &row("a.out"));
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
    assert!(said(&rt).starts_with("Connecting from Prompt."));
    click(&mut rt, &row("b.in"));
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
    assert_eq!(said(&rt), "Connected Prompt to Answer.");
    assert_eq!(line(&rt), None);
}

#[test]
fn tab_keeps_the_line_and_enter_on_a_second_port_connects() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "board/row/b.in(ring)");
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
    enter(&mut rt);
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
}

#[test]
fn a_press_on_a_port_that_can_t_take_the_line_starts_from_it() {
    let mut rt = run(Setup::Board);
    click(&mut rt, &row("a.out"));
    click(&mut rt, &row("d.out"));
    assert_eq!(line(&rt), Some(("d.out", None, By::Press)));
    assert!(said(&rt).starts_with("Connecting from Context."));
    assert_eq!(rt.state.asked, 0);
}

#[test]
fn a_port_with_nothing_to_take_its_line_starts_nothing() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/b.in");
    enter(&mut rt);
    assert_eq!(line(&rt), None);
    assert_eq!(said(&rt), "");
    let (x, y) = center(&rt, &row("c.in"));
    drag(&mut rt, "b.in", (x, y));
    assert_eq!(line(&rt), None);
}

#[test]
fn focus_leaving_the_board_lets_go() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    focus(&mut rt, "after");
    assert_eq!(line(&rt), None);
    assert_eq!(said(&rt), "Canceled.");
}

#[test]
fn a_drag_snaps_within_28_points_and_its_release_connects_saying_only_that() {
    let mut rt = run(Setup::Board);
    let (bx, by) = center(&rt, &row("b.in"));
    drag(&mut rt, "a.out", (bx - 20.0, by + 20.0));
    assert_eq!(line(&rt), Some(("a.out", None, By::Drag)));
    drag_on(&mut rt, (bx - 10.0, by + 20.0));
    assert_eq!(line(&rt), Some(("a.out", Some("b.in"), By::Drag)));
    let draft = rt.state.connect.draft().expect("a line");
    assert_eq!(
        draft.line(),
        (Point::new(100.0, 50.0), Point::new(300.0, 50.0))
    );
    assert_eq!(said(&rt), "");
    up(&mut rt, (bx - 10.0, by + 20.0));
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
    assert_eq!(said(&rt), "Connected Prompt to Answer.");
    // The drag ran no press, so no line starts after it.
    assert_eq!(line(&rt), None);
}

#[test]
fn a_drag_released_on_no_port_lets_go_saying_nothing() {
    let mut rt = run(Setup::Board);
    let (bx, by) = center(&rt, &row("b.in"));
    drag(&mut rt, "a.out", (bx - 60.0, by + 40.0));
    let draft = rt.state.connect.draft().expect("a line");
    let [ox, oy, _, _] = rect(&rt, "board");
    near(draft.at(), (bx - 60.0 - ox, by + 40.0 - oy));
    up(&mut rt, (bx - 60.0, by + 40.0));
    assert_eq!(line(&rt), None);
    assert_eq!(rt.state.asked, 0);
    assert_eq!(said(&rt), "");
}

#[test]
fn a_click_starts_a_line_and_never_connects_to_a_port_nearby() {
    let mut rt = run(Setup::Board);
    rt.update(|s, _| s.ports[1].at = (110.0, 50.0));
    rt.frame(FRAME);
    let (x, y) = center(&rt, &row("a.out"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 3.0, y);
    rt.frame(FRAME);
    rt.pointer_up(x + 3.0, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.edges, []);
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
}

#[test]
fn a_board_at_scale_2_snaps_within_28_points_of_the_screen() {
    let mut rt = run(Setup::Scaled);
    let (bx, by) = center(&rt, &row("b.in"));
    // 30 points of the screen from b.in, 15 of the board's: too far.
    drag(&mut rt, "a.out", (bx - 30.0, by));
    assert_eq!(line(&rt), Some(("a.out", None, By::Drag)));
    let [ox, oy, _, _] = rect(&rt, "board");
    let at = rt.state.connect.draft().expect("a line").at();
    near(at, ((bx - 30.0 - ox) / SCALE, (by - oy) / SCALE));
    // 26 points of the screen, 13 of the board's: it snaps.
    drag_on(&mut rt, (bx - 26.0, by));
    assert_eq!(line(&rt), Some(("a.out", Some("b.in"), By::Drag)));
    let draft = rt.state.connect.draft().expect("a line");
    assert_eq!(
        draft.line(),
        (Point::new(100.0, 50.0), Point::new(300.0, 50.0))
    );
    up(&mut rt, (bx - 26.0, by));
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
}

#[test]
fn a_refused_connection_says_nothing_and_ends_the_line() {
    let mut rt = run(Setup::Refuses);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    plain(&mut rt, Key::Right);
    enter(&mut rt);
    assert_eq!(rt.state.asked, 1);
    assert_eq!(rt.state.edges, []);
    assert_eq!(line(&rt), None);
    assert_eq!(said(&rt), "To Answer.");
}

#[test]
fn the_app_s_words_replace_vercel_s() {
    let mut rt = run(Setup::OwnWords);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    assert_eq!(said(&rt), "");
    plain(&mut rt, Key::Right);
    enter(&mut rt);
    assert_eq!(said(&rt), "a.out into b.in.");
}

#[test]
fn a_port_the_app_removes_while_a_line_is_open_leaves_it() {
    let mut rt = run(Setup::Board);
    focus(&mut rt, "board/row/a.out");
    enter(&mut rt);
    plain(&mut rt, Key::Down);
    assert_eq!(line(&rt), Some(("a.out", Some("c.in"), By::Press)));
    rt.update(|s, _| s.ports.retain(|p| p.key != "c.in"));
    rt.frame(FRAME);
    enter(&mut rt);
    assert_eq!(rt.state.edges, []);
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
    plain(&mut rt, Key::Down);
    assert_eq!(line(&rt), Some(("a.out", None, By::Press)));
    plain(&mut rt, Key::Right);
    enter(&mut rt);
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
}

#[test]
fn a_port_inside_a_move_item_drags_its_line_and_leaves_the_item() {
    let mut rt = run(Setup::InMoveItems);
    let (bx, by) = center(&rt, &row("b.in"));
    drag(&mut rt, "a.out", (bx, by + 10.0));
    assert_eq!(line(&rt), Some(("a.out", Some("b.in"), By::Drag)));
    assert!(rt.state.moving.draft().is_none());
    up(&mut rt, (bx, by + 10.0));
    assert_eq!(rt.state.edges, [("a.out", "b.in")]);
    assert_eq!(rt.state.nodes[0].at, Point::new(80.0, 30.0));
    // The item still drags from its own space.
    let [x, y, _, _] = rect(&rt, "nodes/row/a");
    rt.pointer_move(x + 4.0, y + 4.0);
    rt.pointer_down(x + 4.0, y + 4.0);
    rt.frame(FRAME);
    rt.pointer_move(x + 34.0, y + 4.0);
    rt.frame(FRAME);
    assert!(rt.state.moving.draft().is_some());
    assert_eq!(line(&rt), None);
}

fn drag_on(rt: &mut Runtime<App>, to: (f32, f32)) {
    rt.pointer_move(to.0, to.1);
    rt.frame(FRAME);
}

fn up(rt: &mut Runtime<App>, at: (f32, f32)) {
    rt.pointer_up(at.0, at.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn near(at: Point, (x, y): (f32, f32)) {
    let off = (at.x - f64::from(x)).hypot(at.y - f64::from(y));
    assert!(off < 0.01, "{at:?} is not at {x}, {y}");
}
