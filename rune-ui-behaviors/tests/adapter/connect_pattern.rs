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
    SavesWrongPort,
    WrongMiddleWords,
}

/// A board that passes, laid out or worded otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Plain,
    /// Prompt and Answer alone, the line one way.
    TwoPorts,
    /// Drawn at half size, with Answer 3 window points from Prompt.
    Small,
    /// Words that say nothing when the arrows point the line.
    SilentTargets,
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
    /// The last connection made, by its ports' names.
    last: String,
    broken: Option<NegativeControl>,
    variant: Variant,
}

fn rule(s: &App, from: &&'static str, to: &&'static str) -> bool {
    match s.broken {
        Some(AloneStarts) if *from == "c.in" && *to == "a.out" => return true,
        Some(RefusedConnects) if *from == "a.out" && *to == "d.out" => return true,
        _ => {}
    }
    from.ends_with(".out") && to.ends_with(".in")
}

fn name(s: &App, key: &str) -> &'static str {
    s.ports.iter().find(|p| p.key == key).map_or("", |p| p.name)
}

fn words(s: &App, message: &Message<&'static str>) -> String {
    let name = |key: &&str| name(s, key);
    if s.variant == Variant::SilentTargets && matches!(message, Message::Target { .. }) {
        return String::new();
    }
    match (message, s.broken) {
        (Message::Target { to, .. }, Some(WrongMiddleWords)) if *to == "c.in" => {
            "To the wrong port.".into()
        }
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
        .on_connect(|s: &mut App, from, to, _: &mut Tx| {
            s.connections += match s.broken {
                Some(ConnectsTwice) => 2,
                _ => 1,
            };
            let to = match s.broken {
                Some(SavesWrongPort) => "c.in",
                _ => to,
            };
            s.last = format!("{} to {}", name(s, from), name(s, to));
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
    // Ports that don't overlap on the small board.
    let size = if s.variant == Variant::Small {
        4.0
    } else {
        12.0
    };
    let look = el()
        .absolute(port.at.0 - size / 2.0, port.at.1 - size / 2.0)
        .size(size, size)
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
        .scale(if s.variant == Variant::Small {
            0.5
        } else {
            1.0
        })
        .origin(0.0, 0.0)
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
        .child(row().child(el().key("connections").role("status").label(count.clone())))
        .child(el().key("last").role("status").label(s.last.clone()));
    if !on_board {
        page = page.child(outside);
    }
    page
}

fn runtime(broken: Option<NegativeControl>) -> Runtime<App> {
    runtime_as(broken, Variant::Plain)
}

fn runtime_as(broken: Option<NegativeControl>, variant: Variant) -> Runtime<App> {
    let port = |key, name, at| Port { key, name, at };
    let mut ports = vec![
        port("a.out", "Prompt", (100.0, 50.0)),
        port("b.in", "Answer", (300.0, 50.0)),
        port("c.in", "Summary", (100.0, 200.0)),
        // Off the arrows' way from Prompt to Answer, so a rule that lets the line end on it
        // breaks the board only where the line is pressed onto it.
        port("d.out", "Context", (40.0, 240.0)),
    ];
    match variant {
        Variant::TwoPorts => ports.truncate(2),
        Variant::Small => ports[1].at = (106.0, 50.0),
        _ => {}
    }
    let app = App {
        ports,
        connect: ui_behaviors::Connect::new(),
        connections: 0,
        last: String::new(),
        broken,
        variant,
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
            arrows: vec![
                (Key::Down, "To Summary.".into()),
                (Key::Right, "To Answer.".into()),
            ],
            shown: "Prompt to Answer".into(),
        },
        refused: "Context".into(),
        alone: "Summary".into(),
        words: ExpectedConnectWords {
            start: "Connecting from Prompt. Arrows choose a port, Enter connects, Escape cancels."
                .into(),
            connect: "Connected Prompt to Answer.".into(),
            cancel: "Canceled.".into(),
        },
        connections_key: "connections".into(),
        last_connection_key: "last".into(),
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
        (TargetWordsWrong, format!("Down toward Answer: {heard}")),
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
        (ArrowsTaken, format!("Down toward Answer: {heard}")),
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
        (
            SavesWrongPort,
            "Enter on Prompt connects to Answer: the last connection".into(),
        ),
        (WrongMiddleWords, format!("Down toward Answer: {heard}")),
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
        "fixture: the connection's ends, and not the refused port"
    );
    // Empty words mean silence, which this board doesn't keep.
    assert_eq!(
        described(|p| p.works.arrows[0].1 = String::new()),
        "Down toward Answer: nothing said"
    );
}

#[test]
fn a_board_of_two_ports_whose_source_is_the_refused_end_passes() {
    let mut p = pattern();
    p.ports.truncate(2);
    p.works.arrows = vec![(Key::Right, "To Answer.".into())];
    p.refused = "Prompt".into();
    p.alone = "Answer".into();
    let mut rt = runtime_as(None, Variant::TwoPorts);
    check(&mut rt, p).expect("the board passes");
}

#[test]
fn a_board_drawn_small_with_ports_closer_than_the_click_slop_passes() {
    let mut rt = runtime_as(None, Variant::Small);
    let [a, b] =
        ["board/row/a.out", "board/row/b.in"].map(|key| crate::common::drive::center(&rt, key));
    assert!((b.0 - a.0).abs() <= 4.0, "{a:?} {b:?}");
    let mut p = pattern();
    p.works.arrows = vec![(Key::Right, "To Answer.".into())];
    check(&mut rt, p).expect("the board passes");
}

#[test]
fn a_board_whose_words_say_nothing_for_the_arrows_passes_a_description_that_says_so() {
    let mut p = pattern();
    for arrow in &mut p.works.arrows {
        arrow.1 = String::new();
    }
    let mut rt = runtime_as(None, Variant::SilentTargets);
    check(&mut rt, p.clone()).expect("the board passes");
    let mut rt = runtime_as(None, Variant::Plain);
    assert_eq!(failed_step(&mut rt, p), "Down toward Answer: nothing said");
}
