//! vercel's `canvas-blocks.test.ts` on `createConnect`, by its test names, and what its docs say
//! of a drag, the keyboard and the words, through the public API, with the press that starts and
//! ends a line this port adds.

use ui_behaviors::connect::{By, Connect, Message, Outcome, Role};
use ui_behaviors::{KeyName, KeyPress, Mods, Point, Rect};

/// A 10 by 10 port whose center is at `x`, `y`.
fn port(x: f64, y: f64) -> Rect {
    Rect::new(x - 5.0, y - 5.0, 10.0, 10.0)
}

/// vercel's ports, by their centers.
const PORTS: [(&str, f64, f64); 3] = [
    ("a.out", 100.0, 50.0),
    ("b.in", 300.0, 50.0),
    ("c.in", 100.0, 200.0),
];

fn placed(key: &str) -> (&'static str, Rect) {
    let &(key, x, y) = PORTS.iter().find(|p| p.0 == key).expect("a port");
    (key, port(x, y))
}

/// The ports vercel's `canConnect` lets a line from `from` end on: every input.
fn inputs(from: &str) -> Vec<(&'static str, Rect)> {
    (PORTS.iter())
        .filter(|p| p.0 != from && p.0.ends_with(".in"))
        .map(|p| placed(p.0))
        .collect()
}

fn key(key: KeyName<'_>) -> KeyPress<'_> {
    with(key, Mods::default())
}

fn with(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn started() -> Connect<&'static str> {
    let mut connect = Connect::new();
    let out = connect.start(placed("a.out"), inputs("a.out"));
    assert_eq!(
        out,
        Outcome::Started {
            from: "a.out",
            by: By::Press
        }
    );
    connect
}

#[test]
fn the_keyboard_starts_from_a_port_arrows_go_to_the_nearest_target_that_way_enter_connects() {
    let mut connect = started();
    let draft = connect.draft().expect("a draft");
    assert_eq!(
        (draft.from(), draft.to(), draft.by()),
        (&"a.out", None, By::Press)
    );
    assert_eq!(draft.at(), Point::new(100.0, 50.0));

    let down = connect.on_key(&key(KeyName::Down));
    assert_eq!(
        down,
        Outcome::Target {
            from: "a.out",
            to: "c.in",
            by: By::Press
        }
    );
    let draft = connect.draft().expect("a draft");
    assert_eq!(
        (draft.to(), draft.at()),
        (Some(&"c.in"), Point::new(100.0, 200.0))
    );

    // Nothing lies left of c.in, so it stays.
    assert_eq!(connect.on_key(&key(KeyName::Left)), Outcome::Held);
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"c.in"));

    let right = connect.on_key(&key(KeyName::Right));
    assert_eq!(
        right,
        Outcome::Target {
            from: "a.out",
            to: "b.in",
            by: By::Press
        }
    );
    // Enter is the source's press.
    let enter = connect.press(&"a.out");
    assert_eq!(
        enter,
        Outcome::Connect {
            from: "a.out",
            to: "b.in",
            by: By::Press
        }
    );
    assert!(connect.draft().is_none());
}

#[test]
fn escape_lets_go_without_connecting_and_role_marks_each_port() {
    let mut connect = started();
    assert_eq!(connect.role(&"a.out"), Some(Role::Source));
    assert_eq!(connect.role(&"b.in"), Some(Role::Candidate));
    assert_eq!(connect.role(&"c.in"), Some(Role::Candidate));
    assert_eq!(connect.role(&"d.out"), None);
    let _ = connect.on_key(&key(KeyName::Right));
    assert_eq!(connect.role(&"b.in"), Some(Role::Target));
    assert_eq!(connect.role(&"c.in"), Some(Role::Candidate));

    let escape = connect.on_key(&key(KeyName::Escape));
    assert_eq!(
        escape,
        Outcome::LetGo {
            from: "a.out",
            by: By::Press
        }
    );
    assert!(connect.draft().is_none());
    assert_eq!(connect.role(&"a.out"), None);
    assert_eq!(connect.on_key(&key(KeyName::Escape)), Outcome::Ignored);
}

#[test]
fn a_port_no_target_can_take_doesn_t_start() {
    let mut connect = Connect::new();
    assert_eq!(connect.start(placed("a.out"), []), Outcome::Ignored);
    // The source is never its own target.
    assert_eq!(
        connect.start(placed("a.out"), [placed("a.out")]),
        Outcome::Ignored
    );
    let nowhere = Rect::new(f64::NAN, 0.0, 10.0, 10.0);
    assert_eq!(
        connect.start(placed("a.out"), [("b.in", nowhere)]),
        Outcome::Ignored
    );
    assert!(connect.draft().is_none());
}

#[test]
fn a_port_with_no_place_starts_nothing() {
    let mut connect = Connect::new();
    let nowhere = ("a.out", Rect::new(0.0, f64::INFINITY, 10.0, 10.0));
    assert_eq!(connect.start(nowhere, inputs("a.out")), Outcome::Ignored);
    let at = Point::new(f64::NAN, 0.0);
    let drag = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    assert_eq!(drag, Outcome::Ignored);
    assert!(connect.draft().is_none());
}

#[test]
fn a_drag_snaps_to_the_nearest_port_within_the_radius_and_a_release_there_connects() {
    let mut connect = Connect::new();
    let at = Point::new(100.0, 50.0);
    let out = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    assert_eq!(
        out,
        Outcome::Started {
            from: "a.out",
            by: By::Drag
        }
    );
    assert_eq!(
        connect.draft().map(|d| (d.by(), d.to(), d.at())),
        Some((By::Drag, None, at))
    );

    // 30 points short of b.in: too far.
    let far = Point::new(270.0, 50.0);
    assert_eq!(connect.drag_to(far), Outcome::Held);
    assert_eq!(connect.draft().map(|d| (d.to(), d.at())), Some((None, far)));

    // 28 points from b.in: it snaps, and the loose end goes to its center.
    let near = Point::new(300.0, 78.0);
    let snapped = connect.drag_to(near);
    assert_eq!(
        snapped,
        Outcome::Target {
            from: "a.out",
            to: "b.in",
            by: By::Drag
        }
    );
    let line = (Point::new(100.0, 50.0), Point::new(300.0, 50.0));
    assert_eq!(
        connect.draft().map(|d| (d.to(), d.line())),
        Some((Some(&"b.in"), line))
    );
    assert_eq!(connect.role(&"b.in"), Some(Role::Target));

    // Still on b.in: no new target.
    assert_eq!(connect.drag_to(Point::new(305.0, 50.0)), Outcome::Held);
    // Keys and presses are a press's line's.
    assert_eq!(connect.on_key(&key(KeyName::Down)), Outcome::Ignored);
    assert_eq!(connect.on_key(&key(KeyName::Escape)), Outcome::Ignored);
    assert_eq!(connect.press(&"c.in"), Outcome::Ignored);

    let release = connect.release();
    assert_eq!(
        release,
        Outcome::Connect {
            from: "a.out",
            to: "b.in",
            by: By::Drag
        }
    );
    assert!(connect.draft().is_none());
    assert_eq!(connect.release(), Outcome::Ignored);
}

#[test]
fn two_ports_within_the_radius_snap_to_the_nearer_and_the_first_of_equals() {
    let ports = [("left", port(0.0, 0.0)), ("right", port(20.0, 0.0))];
    let mut connect = Connect::new();
    let from = ("source", port(10.0, 100.0));
    let _ = connect.start_drag(from, ports, Point::new(10.0, 100.0), 28.0);
    let _ = connect.drag_to(Point::new(14.0, 0.0));
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"right"));
    let _ = connect.drag_to(Point::new(6.0, 0.0));
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"left"));
    let _ = connect.drag_to(Point::new(10.0, 0.0));
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"left"));
}

#[test]
fn a_port_the_rule_refused_takes_no_line_though_nearer() {
    // The rule refused `near`, so the host leaves it out of what can take the line.
    let mut connect = Connect::new();
    let from = ("source", port(0.0, 0.0));
    let _ = connect.start_drag(
        from,
        [("far", port(100.0, 20.0))],
        Point::new(0.0, 0.0),
        28.0,
    );
    assert_eq!(
        connect.drag_to(Point::new(100.0, 0.0)),
        Outcome::Target {
            from: "source",
            to: "far",
            by: By::Drag
        }
    );
    assert_eq!(connect.role(&"near"), None);
    let mut connect = Connect::new();
    let _ = connect.start(("source", port(0.0, 0.0)), [("far", port(0.0, 100.0))]);
    let down = connect.on_key(&key(KeyName::Down));
    assert_eq!(
        down,
        Outcome::Target {
            from: "source",
            to: "far",
            by: By::Press
        }
    );
}

#[test]
fn a_drag_released_on_no_port_or_cancelled_lets_go() {
    let mut connect = Connect::new();
    let at = Point::new(100.0, 50.0);
    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    let _ = connect.drag_to(Point::new(300.0, 50.0));
    // Off b.in again: the line lets go of it.
    assert_eq!(connect.drag_to(Point::new(200.0, 120.0)), Outcome::Held);
    assert_eq!(connect.draft().and_then(|d| d.to()), None);
    assert_eq!(
        connect.release(),
        Outcome::LetGo {
            from: "a.out",
            by: By::Drag
        }
    );

    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    let _ = connect.drag_to(Point::new(300.0, 50.0));
    assert_eq!(
        connect.let_go(),
        Outcome::LetGo {
            from: "a.out",
            by: By::Drag
        }
    );
    assert!(connect.draft().is_none());
    assert_eq!(connect.let_go(), Outcome::Ignored);
}

#[test]
fn a_radius_that_isn_t_positive_snaps_to_nothing() {
    for radius in [0.0, -5.0, f64::NAN] {
        let mut connect = Connect::new();
        let on_b = Point::new(300.0, 50.0);
        let _ = connect.start_drag(placed("a.out"), inputs("a.out"), on_b, radius);
        assert_eq!(
            connect.draft().map(|d| (d.to(), d.at())),
            Some((None, on_b))
        );
        assert_eq!(connect.drag_to(on_b), Outcome::Held);
        assert_eq!(
            connect.release(),
            Outcome::LetGo {
                from: "a.out",
                by: By::Drag
            }
        );
    }
}

#[test]
fn a_drag_that_starts_on_a_port_points_at_it_and_a_point_not_finite_moves_nothing() {
    let mut connect = Connect::new();
    let on_b = Point::new(300.0, 50.0);
    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), on_b, 28.0);
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"b.in"));
    assert_eq!(connect.drag_to(Point::new(f64::NAN, 0.0)), Outcome::Held);
    assert_eq!(connect.draft().map(|d| d.at()), Some(on_b));
}

#[test]
fn an_arrow_with_nothing_that_way_holds_and_other_keys_are_ignored() {
    let mut connect = started();
    assert_eq!(connect.on_key(&key(KeyName::Up)), Outcome::Held);
    assert_eq!(connect.on_key(&key(KeyName::Left)), Outcome::Held);
    assert_eq!(connect.draft().and_then(|d| d.to()), None);
    for other in [
        KeyName::Enter,
        KeyName::Space,
        KeyName::Tab,
        KeyName::Home,
        KeyName::Text("c"),
    ] {
        assert_eq!(connect.on_key(&key(other)), Outcome::Ignored, "{other:?}");
    }
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let primary = Mods {
        primary: true,
        ..Mods::default()
    };
    assert_eq!(connect.on_key(&with(KeyName::Down, alt)), Outcome::Ignored);
    assert_eq!(
        connect.on_key(&with(KeyName::Escape, primary)),
        Outcome::Ignored
    );
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    assert_eq!(
        connect.on_key(&with(KeyName::Down, shift)),
        Outcome::Target {
            from: "a.out",
            to: "c.in",
            by: By::Press
        }
    );
    assert!(connect.draft().is_some());
}

#[test]
fn keys_with_no_line_are_ignored() {
    let mut connect: Connect<&str> = Connect::new();
    for k in [KeyName::Down, KeyName::Escape, KeyName::Enter] {
        assert_eq!(connect.on_key(&key(k)), Outcome::Ignored);
    }
    assert_eq!(connect.press(&"a.out"), Outcome::Ignored);
    assert_eq!(connect.retain(|_| true), Outcome::Ignored);
}

#[test]
fn a_second_press_on_a_port_that_can_take_the_line_connects_there() {
    let mut connect = started();
    let _ = connect.on_key(&key(KeyName::Down));
    let press = connect.press(&"b.in");
    assert_eq!(
        press,
        Outcome::Connect {
            from: "a.out",
            to: "b.in",
            by: By::Press
        }
    );
    assert!(connect.draft().is_none());
}

#[test]
fn a_press_on_the_source_with_no_target_holds_and_on_another_port_lets_go() {
    let mut connect = started();
    assert_eq!(connect.press(&"a.out"), Outcome::Held);
    assert!(connect.draft().is_some());
    let elsewhere = connect.press(&"d.out");
    assert_eq!(
        elsewhere,
        Outcome::LetGo {
            from: "a.out",
            by: By::Press
        }
    );
    assert!(connect.draft().is_none());
}

#[test]
fn a_new_start_replaces_the_open_line() {
    let mut connect = started();
    let _ = connect.on_key(&key(KeyName::Down));
    let again = connect.start(placed("b.in"), [placed("a.out")]);
    assert_eq!(
        again,
        Outcome::Started {
            from: "b.in",
            by: By::Press
        }
    );
    assert_eq!(
        connect.draft().map(|d| (d.from(), d.to())),
        Some((&"b.in", None))
    );
    let at = Point::new(0.0, 0.0);
    let drag = connect.start_drag(placed("c.in"), [placed("a.out")], at, 28.0);
    assert_eq!(
        drag,
        Outcome::Started {
            from: "c.in",
            by: By::Drag
        }
    );
    assert_eq!(connect.press(&"a.out"), Outcome::Ignored);
}

#[test]
fn a_port_removed_during_a_line_leaves_it() {
    let mut connect = started();
    let _ = connect.on_key(&key(KeyName::Down));
    // c.in, the target, goes: the line points at none and its end comes back to the source.
    assert_eq!(connect.retain(|k| *k != "c.in"), Outcome::Held);
    let draft = connect.draft().expect("a draft");
    assert_eq!((draft.to(), draft.at()), (None, Point::new(100.0, 50.0)));
    assert_eq!(connect.role(&"c.in"), None);
    // An arrow never lands on it again.
    assert_eq!(connect.on_key(&key(KeyName::Down)), Outcome::Held);
    let right = connect.on_key(&key(KeyName::Right));
    assert_eq!(
        right,
        Outcome::Target {
            from: "a.out",
            to: "b.in",
            by: By::Press
        }
    );
    // A port that isn't the target goes and the target stays.
    let mut connect = started();
    let _ = connect.on_key(&key(KeyName::Right));
    assert_eq!(connect.retain(|k| *k != "c.in"), Outcome::Held);
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"b.in"));
    // The last port that can take it goes.
    let gone = connect.retain(|k| *k == "a.out");
    assert_eq!(
        gone,
        Outcome::LetGo {
            from: "a.out",
            by: By::Press
        }
    );
    assert!(connect.draft().is_none());
    // The source goes.
    let mut connect = started();
    let gone = connect.retain(|k| *k != "a.out");
    assert_eq!(
        gone,
        Outcome::LetGo {
            from: "a.out",
            by: By::Press
        }
    );
}

#[test]
fn a_drag_s_end_goes_back_to_the_pointer_when_its_target_goes() {
    let mut connect = Connect::new();
    let at = Point::new(300.0, 60.0);
    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    assert_eq!(
        connect.draft().map(|d| (d.to(), d.at())),
        Some((Some(&"b.in"), Point::new(300.0, 50.0)))
    );
    assert_eq!(connect.retain(|k| *k != "b.in"), Outcome::Held);
    assert_eq!(connect.draft().map(|d| (d.to(), d.at())), Some((None, at)));
    assert_eq!(
        connect.release(),
        Outcome::LetGo {
            from: "a.out",
            by: By::Drag
        }
    );
}

#[test]
fn a_drag_whose_target_goes_snaps_again_to_a_port_near_its_pointer() {
    let mut connect = Connect::new();
    let near = [("b.in", port(300.0, 50.0)), ("e.in", port(300.0, 75.0))];
    let at = Point::new(300.0, 60.0);
    let _ = connect.start_drag(placed("a.out"), near, at, 28.0);
    assert_eq!(connect.draft().and_then(|d| d.to()), Some(&"b.in"));
    assert_eq!(connect.retain(|k| *k != "b.in"), Outcome::Held);
    assert_eq!(
        connect.draft().map(|d| (d.to(), d.at())),
        Some((Some(&"e.in"), Point::new(300.0, 75.0)))
    );
}

#[test]
fn an_ignored_drag_start_leaves_the_open_line_as_it_was() {
    let mut connect = Connect::new();
    let at = Point::new(300.0, 60.0);
    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    let before = connect
        .draft()
        .map(|d| (*d.from(), d.to().copied(), d.at()));
    let far = Point::new(900.0, 900.0);
    assert_eq!(
        connect.start_drag(("z.out", port(900.0, 900.0)), [], far, 28.0),
        Outcome::Ignored
    );
    assert_eq!(
        connect.start_drag(
            placed("c.in"),
            inputs("c.in"),
            Point::new(f64::NAN, 0.0),
            28.0
        ),
        Outcome::Ignored
    );
    let after = connect
        .draft()
        .map(|d| (*d.from(), d.to().copied(), d.at()));
    assert_eq!(after, before);
    assert_eq!(
        before,
        Some(("a.out", Some("b.in"), Point::new(300.0, 50.0)))
    );
}

#[test]
fn a_reader_hears_each_step_of_a_line_a_press_started_and_a_connection() {
    let said = |out: Outcome<&'static str>| out.said();
    let mut connect = Connect::new();
    let start = connect.start(placed("a.out"), inputs("a.out"));
    assert_eq!(said(start), Some(Message::Start { from: "a.out" }));
    let down = connect.on_key(&key(KeyName::Down));
    assert_eq!(
        said(down),
        Some(Message::Target {
            from: "a.out",
            to: "c.in"
        })
    );
    assert_eq!(said(connect.on_key(&key(KeyName::Left))), None);
    let done = connect.press(&"a.out");
    assert_eq!(
        said(done),
        Some(Message::Connect {
            from: "a.out",
            to: "c.in"
        })
    );
    let _ = connect.start(placed("a.out"), inputs("a.out"));
    let gone = connect.on_key(&key(KeyName::Escape));
    assert_eq!(said(gone), Some(Message::Cancel { from: "a.out" }));
}

#[test]
fn a_drag_says_only_the_connection() {
    let said = |out: Outcome<&'static str>| out.said();
    let mut connect = Connect::new();
    let at = Point::new(100.0, 50.0);
    assert_eq!(
        said(connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0)),
        None
    );
    assert_eq!(said(connect.drag_to(Point::new(300.0, 50.0))), None);
    let done = connect.release();
    assert_eq!(
        said(done),
        Some(Message::Connect {
            from: "a.out",
            to: "b.in"
        })
    );
    let _ = connect.start_drag(placed("a.out"), inputs("a.out"), at, 28.0);
    assert_eq!(said(connect.release()), None);
    assert_eq!(said(Outcome::Held), None);
    assert_eq!(said(Outcome::Ignored), None);
}
