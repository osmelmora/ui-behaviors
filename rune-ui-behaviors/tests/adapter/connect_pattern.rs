use rune::{Cx, Drag, El, Env, Key, KeyEvent, Runtime, Tx, col, el, row};
use rune_ui_behaviors::testing::{
    ConnectPattern, ExpectedConnectWords, ExpectedConnection, Pattern, PatternError, check_pattern,
};
use rune_ui_behaviors::{Connect, lens};
use ui_behaviors::Item;
use ui_behaviors::connect::Message;

/// One way to break the board, each of which the check must catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NegativeControl {
    PortIsALink,
    PortMisnamed,
    AloneStarts,
    StartWordsWrong,
    TargetWordsWrong,
    ConnectWordsWrong,
    CancelWordsWrong,
    ConnectsTwice,
    RefusedConnects,
    EscapeMovesFocus,
    ArrowsTaken,
    SpaceTaken,
    PressReplaced,
    DragReplaced,
    OutsideOnTheBoard,
}

use NegativeControl::*;

struct Port {
    key: &'static str,
    name: &'static str,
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

struct App {
    ports: Vec<Port>,
    connect: ui_behaviors::Connect<&'static str>,
    connections: usize,
    broken: Option<NegativeControl>,
}

fn rule(s: &App, from: &&'static str, to: &&'static str) -> bool {
    match s.broken {
        Some(AloneStarts) if *from == "c.in" && *to == "a.out" => return true,
        Some(RefusedConnects) if *from == "a.out" && *to == "d.out" => return true,
        _ => {}
    }
    from.ends_with(".out") && to.ends_with(".in")
}

fn words(s: &App, message: &Message<&'static str>) -> String {
    let name = |key: &&str| {
        s.ports
            .iter()
            .find(|p| p.key == *key)
            .map_or("", |p| p.name)
    };
    match (message, s.broken) {
        (Message::Start { .. }, Some(StartWordsWrong)) => "Connecting.".into(),
        (Message::Target { to, .. }, Some(TargetWordsWrong)) => {
            format!("Pointing at {}.", name(to))
        }
        (Message::Connect { .. }, Some(ConnectWordsWrong)) => "Done.".into(),
        (Message::Cancel { .. }, Some(CancelWordsWrong)) => "Cancelled.".into(),
        (Message::Start { from }, _) => format!(
            "Connecting from {}. Arrows choose a port, Enter connects, Escape cancels.",
            name(from)
        ),
        (Message::Target { to, .. }, _) => format!("To {}.", name(to)),
        (Message::Connect { from, to }, _) => {
            format!("Connected {} to {}.", name(from), name(to))
        }
        _ => "Canceled.".into(),
    }
}

fn wire() -> Connect<App, Vec<Port>> {
    Connect::new("board", lens!(App => ports, connect))
        .can_connect(rule)
        .message(words)
        .on_connect(|s: &mut App, _, _, _: &mut Tx| {
            s.connections += match s.broken {
                Some(ConnectsTwice) => 2,
                _ => 1,
            };
            true
        })
}

/// The app's own key handler on a port, which hears each key before the board does.
fn app_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match (s.broken, &ev.key) {
        (Some(EscapeMovesFocus), Key::Escape) => {
            tx.focus("outside", true);
            false
        }
        (Some(ArrowsTaken), Key::Right | Key::Left | Key::Up | Key::Down) => true,
        (Some(SpaceTaken), Key::Text(text)) => text == " ",
        _ => false,
    }
}

fn port(s: &App, wire: &Connect<App, Vec<Port>>, port: &Port) -> El {
    let look = el()
        .absolute(port.at.0 - 6.0, port.at.1 - 6.0)
        .size(12.0, 12.0)
        .on_key(app_key);
    let el = wire.port(s, &port.key, look);
    match (s.broken, port.key) {
        (Some(PortIsALink), "b.in") => el.role("link"),
        (Some(PortMisnamed), "a.out") => el.label("Output"),
        (Some(PressReplaced), _) => el.on_press(|_: &mut App| {}),
        (Some(DragReplaced), _) => el.on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {}),
        _ => el,
    }
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let wire = wire();
    let outside = el()
        .key("outside")
        .role("button")
        .label("Outside")
        .focusable(true)
        .size(40.0, 20.0);
    let mut board = el()
        .size(400.0, 260.0)
        .role("group")
        .label("Flow")
        .children(s.ports.iter().map(|p| port(s, &wire, p)));
    let on_board = s.broken == Some(OutsideOnTheBoard);
    if on_board {
        board = board.child(outside.clone().absolute(180.0, 120.0));
    }
    let count = s.connections.to_string();
    let mut page = col()
        .child(wire.board(board))
        .child(row().child(el().key("connections").role("status").label(count.clone())));
    if !on_board {
        page = page.child(outside);
    }
    page
}

fn runtime(broken: Option<NegativeControl>) -> Runtime<App> {
    let port = |key, name, at| Port { key, name, at };
    let app = App {
        ports: vec![
            port("a.out", "Prompt", (100.0, 50.0)),
            port("b.in", "Answer", (300.0, 50.0)),
            port("c.in", "Summary", (100.0, 200.0)),
            port("d.out", "Context", (300.0, 200.0)),
        ],
        connect: ui_behaviors::Connect::new(),
        connections: 0,
        broken,
    };
    let mut rt = Runtime::new(app, view, (480.0, 360.0), Env::default());
    rt.frame(1.0 / 60.0);
    rt
}

fn pattern() -> ConnectPattern {
    ConnectPattern {
        board_key: "board".into(),
        ports: ["Prompt", "Answer", "Summary", "Context"]
            .map(String::from)
            .to_vec(),
        works: ExpectedConnection {
            from: "Prompt".into(),
            to: "Answer".into(),
            arrows: vec![Key::Right],
        },
        refused: "Context".into(),
        alone: "Summary".into(),
        words: ExpectedConnectWords {
            start: "Connecting from Prompt. Arrows choose a port, Enter connects, Escape cancels."
                .into(),
            target: "To Answer.".into(),
            connect: "Connected Prompt to Answer.".into(),
            cancel: "Canceled.".into(),
        },
        connections_key: "connections".into(),
        outside_key: "outside".into(),
    }
}

fn check(rt: &mut Runtime<App>, p: ConnectPattern) -> Result<usize, PatternError> {
    check_pattern(rt, Pattern::Connect(Box::new(p))).map(|report| report.assertions)
}

fn failed_step(rt: &mut Runtime<App>, p: ConnectPattern) -> String {
    match check(rt, p) {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("the broken board passed: {other:?}"),
    }
}

#[test]
fn a_board_of_ports_passes() {
    let assertions = check(&mut runtime(None), pattern()).expect("the board passes");
    assert!(assertions > 100, "{assertions}");
}

#[test]
fn each_broken_board_fails_the_check_where_it_breaks() {
    let heard = "what a reader hears";
    let start = "Enter on Prompt";
    let controls = [
        (
            PortIsALink,
            "start: one button named Answer on the board".to_owned(),
        ),
        (
            PortMisnamed,
            "start: one button named Prompt on the board".to_owned(),
        ),
        (
            AloneStarts,
            "Enter on Summary, which nothing takes a line from: nothing said".into(),
        ),
        (StartWordsWrong, format!("{start}: {heard}")),
        (TargetWordsWrong, format!("Right toward Answer: {heard}")),
        (
            ConnectWordsWrong,
            format!("Enter on Prompt connects to Answer: {heard}"),
        ),
        (CancelWordsWrong, format!("Escape lets go: {heard}")),
        (
            ConnectsTwice,
            "Enter on Prompt connects to Answer: connections made".into(),
        ),
        (
            RefusedConnects,
            "Enter on Context, which the line can't end on: connections made".into(),
        ),
        (
            EscapeMovesFocus,
            "Escape lets go: focus and its ring".into(),
        ),
        (ArrowsTaken, format!("Right toward Answer: {heard}")),
        (SpaceTaken, format!("Space on Prompt: {heard}")),
        (PressReplaced, format!("{start}: {heard}")),
        (
            DragReplaced,
            format!("a drag from Prompt to Answer, released: {heard}"),
        ),
        (
            OutsideOnTheBoard,
            format!("focus leaves the board: {heard}"),
        ),
    ];
    let failed = controls.map(|(broken, at)| {
        let step = failed_step(&mut runtime(Some(broken)), pattern());
        (broken, step, at)
    });
    let elsewhere: Vec<_> = failed.iter().filter(|(_, step, at)| step != at).collect();
    assert!(elsewhere.is_empty(), "{elsewhere:#?}");
}

#[test]
fn a_description_that_proves_too_little_fails_the_check() {
    let described = |change: fn(&mut ConnectPattern)| {
        let mut p = pattern();
        change(&mut p);
        failed_step(&mut runtime(None), p)
    };
    assert_eq!(
        described(|p| p.ports[1] = "Prompt".into()),
        "fixture: unique port names"
    );
    assert_eq!(
        described(|p| p.alone = "Nobody".into()),
        "fixture: Nobody is a port"
    );
    assert_eq!(
        described(|p| p.works.arrows.clear()),
        "fixture: an arrow to the target"
    );
    assert_eq!(
        described(|p| p.refused = "Answer".into()),
        "fixture: three ports in the connections"
    );
}
