use rune::{
    Cx, Direction, Drag, DragAutoScroll, El, Env, Phase, Runtime, ScrollSpec, Tx, col, el, row,
};
use rune_ui_behaviors::testing::{
    EdgeScrollPattern, ExpectedOrientation, Pattern, PatternError, PatternReport, check_pattern,
};

use crate::edge_scroll_usage::{self as usage, Edges, Scroller, Widget};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Along {
    Down,
    Right,
    Left,
}

/// What the app does wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    NeverScrolls,
    ScrollsInTheMiddle,
    ScrollsInTheMiddleOnceItScrolled,
    ScrollsOnlyTowardTheEnd,
    StopsShort,
    GrowsTheContent,
    ScrollsFromThePress,
    LagsByTheScroll,
    NeverComesBack,
    DropsElsewhere,
    DropsOnEscape,
    ScrollsAfterTheDrop,
    ScrollsAfterEscape,
}

struct Held {
    /// The pointer along the board at the press and now, in the board's points.
    press: f32,
    now: f32,
    /// How far it went in the window.
    travel: f32,
    moved: bool,
    went_far: bool,
}

/// A board longer than its scroll area, with one card the pointer drags along it.
struct App {
    along: Along,
    board: f32,
    area: f32,
    card: f32,
    held: Option<Held>,
    fault: Option<Fault>,
}

const CARD: f32 = 40.0;

impl App {
    fn has(&self, fault: Fault) -> bool {
        self.fault == Some(fault)
    }

    fn toward_the_end(&self, travel: f32) -> f32 {
        match self.along {
            Along::Left => -travel,
            _ => travel,
        }
    }

    fn drawn_at(&self) -> f32 {
        let moved = self.held.as_ref().filter(|h| h.moved);
        let by = moved.map_or(0.0, |h| match self.has(Fault::LagsByTheScroll) {
            true => h.travel,
            false => h.now - h.press,
        });
        self.card + by
    }

    fn edges(&self) -> DragAutoScroll {
        let edges = DragAutoScroll::default();
        let Some(held) = &self.held else {
            return edges;
        };
        let on = match self.fault {
            Some(Fault::NeverScrolls) => false,
            Some(Fault::ScrollsFromThePress) => true,
            Some(Fault::ScrollsOnlyTowardTheEnd) => {
                held.moved && self.toward_the_end(held.travel) > 0.0
            }
            Some(Fault::StopsShort) => held.moved && held.now < 500.0,
            _ => held.moved,
        };
        let everywhere = self.has(Fault::ScrollsInTheMiddle)
            || self.has(Fault::ScrollsInTheMiddleOnceItScrolled) && held.went_far;
        match everywhere {
            true => (edges.edge_zone(1000.0).max_zone_fraction(0.5)).min_speed(300.0),
            false => edges,
        }
        .on_pointer_drag(on)
    }

    fn drag(&mut self, d: &mut Drag, tx: &mut Tx) {
        let (now, travel) = match self.along {
            Along::Down => (d.y, d.dy),
            _ => (d.x, d.dx),
        };
        match d.phase {
            Phase::Down => {
                let on_card = (self.card..self.card + CARD).contains(&now);
                self.held = on_card.then_some(Held {
                    press: now,
                    now,
                    travel: 0.0,
                    moved: false,
                    went_far: false,
                });
            }
            Phase::Move => {
                let back = self.has(Fault::NeverComesBack);
                let Some(held) = &mut self.held else {
                    return;
                };
                held.now = if back { now.max(held.now) } else { now };
                held.travel = travel;
                held.moved |= travel.abs() >= 3.0;
                held.went_far |= travel.abs() > 60.0;
            }
            Phase::Up => {
                let drop = self.drawn_at();
                if self.held.take().is_none() {
                    return;
                }
                if !d.cancelled() || self.has(Fault::DropsOnEscape) {
                    self.card = drop;
                }
                if !d.cancelled() && self.has(Fault::DropsElsewhere) {
                    self.card -= 100.0;
                }
                let glides = match d.cancelled() {
                    true => self.has(Fault::ScrollsAfterEscape),
                    false => self.has(Fault::ScrollsAfterTheDrop),
                };
                if glides {
                    tx.scroll_to("area", 0.0, 0.0);
                }
            }
        }
    }
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let place = |at: f32, name: &'static str| {
        let el = el().key(name).unmirrored();
        match s.along {
            Along::Down => el.absolute(50.0, at).size(CARD, CARD),
            _ => el.absolute(at, 50.0).size(CARD, CARD),
        }
    };
    let board = el()
        .key("board")
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| s.drag(d, tx))
        .child(place(s.drawn_at(), "card"))
        .child(place(s.board - CARD, "far"));
    let grown = (s.held.as_ref())
        .filter(|_| s.has(Fault::GrowsTheContent))
        .map(|h| place(h.now + 40.0, "copy"));
    let area = match s.along {
        Along::Down => col()
            .size(200.0, s.area)
            .scroll(ScrollSpec::default())
            .child(board.size(200.0, s.board)),
        Along::Right => row()
            .size(s.area, 200.0)
            .scroll_x()
            .child(board.size(s.board, 200.0)),
        Along::Left => row()
            .size(s.area, 200.0)
            .dir(Direction::Rtl)
            .scroll_x()
            .child(board.size(s.board, 200.0)),
    };
    col().size(400.0, 400.0).padding(50.0).child(
        area.key("area")
            .children(grown)
            .scroll_drag_auto_scroll(s.edges()),
    )
}

fn board(along: Along, fault: Option<Fault>) -> App {
    let card = match along {
        Along::Left => 800.0 - 50.0 - CARD,
        _ => 50.0,
    };
    App {
        along,
        board: 800.0,
        area: 200.0,
        card,
        held: None,
        fault,
    }
}

fn run(app: App) -> Runtime<App> {
    Runtime::new(app, view, (400.0, 400.0), Env::default())
}

fn card(along: Along) -> EdgeScrollPattern {
    EdgeScrollPattern {
        area_key: "area".into(),
        press_key: "card".into(),
        follows_key: "card".into(),
        item_key: Some("card".into()),
        orientation: match along {
            Along::Down => ExpectedOrientation::Vertical,
            _ => ExpectedOrientation::Horizontal,
        },
        rtl: along == Along::Left,
    }
}

fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: EdgeScrollPattern,
) -> Result<PatternReport, PatternError> {
    check_pattern(rt, Pattern::EdgeScroll(p))
}

fn assert_stops_at(result: Result<PatternReport, PatternError>, at: &str) {
    let step = match &result {
        Err(PatternError::Assertion { step, .. } | PatternError::DidNotSettle { step }) => step,
        other => panic!("{at}: {other:?}"),
    };
    assert!(step.contains(at), "{at}: {result:?}");
}

#[test]
fn a_board_passes_down_a_column_and_along_a_row_either_way() {
    for along in [Along::Down, Along::Right, Along::Left] {
        let report = check(&mut run(board(along, None)), card(along));
        let report = report.unwrap_or_else(|e| panic!("{along:?}: {e:?}"));
        assert!(report.assertions > 60, "{report:?}");
    }
}

#[test]
fn a_card_pressed_where_the_drag_would_rest_is_still_picked_up() {
    for along in [Along::Down, Along::Right, Along::Left] {
        for center in [107.0, 110.0, 112.0, 114.0, 117.0] {
            let at = center - CARD / 2.0;
            let app = App {
                card: match along {
                    Along::Left => 800.0 - at - CARD,
                    _ => at,
                },
                ..board(along, None)
            };
            let report = check(&mut run(app), card(along));
            assert!(report.is_ok(), "{along:?}, {center}: {report:?}");
        }
    }
}

#[test]
fn every_drag_widget_passes_in_a_scroll_area_and_where_it_may_as_one() {
    let more = [
        (Widget::Reorder, Scroller::Across),
        (Widget::Move, Scroller::AroundZoomed),
        (Widget::Resize, Scroller::AroundZoomed),
    ];
    for (widget, scroller) in usage::CASES.into_iter().chain(more) {
        let area_key = match scroller {
            Scroller::Around | Scroller::Across | Scroller::AroundZoomed => "area",
            Scroller::Itself => "w",
            Scroller::EachList => continue, // a transfer's list takes no key
        };
        let (press, follows, item) = match widget {
            Widget::Reorder | Widget::TreeReorder | Widget::Transfer => {
                ("w/handle/1", "w/preview", Some("w/row/1"))
            }
            Widget::Area => ("w", "w/thumb", None),
            Widget::Lasso => ("w", "w/lasso", None),
            Widget::Move | Widget::Spans => ("w/row/1", "w/row/1", Some("w/row/1")),
            Widget::Resize => ("w/row/1/s", "w/row/1", Some("w/row/1")),
        };
        let p = EdgeScrollPattern {
            area_key: area_key.into(),
            press_key: press.into(),
            follows_key: follows.into(),
            item_key: item.map(Into::into),
            orientation: match scroller {
                Scroller::Across => ExpectedOrientation::Horizontal,
                _ => ExpectedOrientation::Vertical,
            },
            rtl: scroller == Scroller::Across,
        };
        let mut rt = usage::run(widget, scroller, Edges::WhileDragging);
        if let Err(e) = check(&mut rt, p) {
            panic!("{widget:?}, {scroller:?}: {e:?}");
        }
    }
}

#[test]
fn the_checker_fails_a_board_with_one_thing_wrong() {
    let faults = [
        (Fault::NeverScrolls, "hold near the end: a still pointer"),
        (
            Fault::ScrollsInTheMiddle,
            "drag to the middle: the content holds still",
        ),
        (
            Fault::ScrollsInTheMiddleOnceItScrolled,
            "back to the middle: the content holds still",
        ),
        (Fault::ScrollsOnlyTowardTheEnd, "hold near the start"),
        (
            Fault::StopsShort,
            "hold near the end again: the content scrolls to its end",
        ),
        (Fault::GrowsTheContent, "hold near the end again"),
        (Fault::ScrollsFromThePress, "that shakes a point"),
        (Fault::LagsByTheScroll, "hold near the end: card stays"),
        (Fault::NeverComesBack, "back to the middle: card stays"),
        (Fault::DropsElsewhere, "release in the middle: card, from"),
        (
            Fault::DropsOnEscape,
            "Escape near the start: card is back where it was",
        ),
        (
            Fault::ScrollsAfterTheDrop,
            "release in the middle: the content holds still",
        ),
        (
            Fault::ScrollsAfterEscape,
            "Escape near the start: the content holds still",
        ),
    ];
    for (fault, at) in faults {
        let mut rt = run(board(Along::Down, Some(fault)));
        assert_stops_at(check(&mut rt, card(Along::Down)), at);
    }
}

#[test]
fn the_checker_fails_a_fixture_it_cant_drag_in() {
    let mut rt = run(App {
        board: 280.0,
        ..board(Along::Down, None)
    });
    let at = "fixture: the content overflows the area";
    assert_stops_at(check(&mut rt, card(Along::Down)), at);

    let mut rt = run(App {
        area: 90.0,
        ..board(Along::Down, None)
    });
    let at = "fixture: the area is at least 100 points long";
    assert_stops_at(check(&mut rt, card(Along::Down)), at);

    let mut rt = run(board(Along::Down, None));
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("area", 0.0, 60.0));
    let at = "fixture: the area starts at its start";
    assert_stops_at(check(&mut rt, card(Along::Down)), at);

    let mut rt = run(board(Along::Down, None));
    let out_of_view = EdgeScrollPattern {
        press_key: "far".into(),
        ..card(Along::Down)
    };
    assert_stops_at(check(&mut rt, out_of_view), "press: far is in view");

    let mut rt = run(board(Along::Down, None));
    let draws_nothing = EdgeScrollPattern {
        follows_key: "copy".into(),
        ..card(Along::Down)
    };
    let at = "drag to the middle: copy is drawn";
    assert_stops_at(check(&mut rt, draws_nothing), at);
}
