use crate::common;

use common::drive::FRAME;
use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Runtime, Tx, col, el};
use rune_ui_behaviors::testing::{Pattern, PatternError, ViewportPattern, check_pattern};
use rune_ui_behaviors::{Viewport, lens};
use ui_behaviors::Point;
use ui_behaviors::Viewport as Model;

/// What the fixture gets wrong.
#[derive(Clone, Copy, PartialEq)]
enum Wrong {
    Nothing,
    Role,
    Name,
    NoTabStop,
    /// The pane takes focus, and Tab passes it.
    TabPasses,
    Words,
    /// A reader hears the zoom at once, over what it is saying.
    Loud,
    /// A key says the zoom and draws the canvas as it was.
    OnlySays,
    /// Zooms about the pane's top left corner.
    Corner,
    /// A key answers and zooms nothing.
    Deaf,
    /// The far card isn't a [`Viewport::item`].
    Unwrapped,
    /// The far card takes no focus.
    NoFocus,
    /// The far card starts in view.
    InView,
    /// A clip between the plane and the far card hides it.
    Clipped,
    /// Focus that brings the card into view says the zoom.
    Chatty,
}

struct App {
    view: Model,
    wrong: Wrong,
}

fn viewport(wrong: Wrong) -> Viewport<App> {
    let viewport = Viewport::new("board", lens!(App => view));
    match wrong {
        Wrong::Words => viewport.message(|_, zoom| format!("{}%", zoom * 100.0)),
        _ => viewport,
    }
}

fn zoom_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Text(typed) = &ev.key else {
        return false;
    };
    let zoom = match typed.as_str() {
        "+" => 1.25,
        "-" => 0.8,
        _ => 1.0,
    };
    let words = format!("Zoom {}%", zoom * 100.0);
    let (at, how) = match s.wrong {
        Wrong::Loud => (Some(Point::new(200.0, 150.0)), LiveRegion::Assertive),
        Wrong::Corner => (Some(Point::default()), LiveRegion::Polite),
        Wrong::OnlySays => (None, LiveRegion::Polite),
        _ => return true,
    };
    if let Some(at) = at {
        s.view.zoom_to(zoom, at);
    }
    tx.announce(words, how);
    true
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let card = |x: f64, y: f64| {
        el().role("button")
            .label("Card")
            .absolute(x as f32, y as f32)
            .size(80.0, 50.0)
    };
    let wrong = s.wrong;
    let viewport = viewport(wrong);
    let far = match wrong {
        Wrong::InView => card(100.0, 100.0),
        _ => card(900.0, 700.0),
    };
    let far = far.focusable(wrong != Wrong::NoFocus);
    let far = match wrong {
        Wrong::Unwrapped => far.key("far"),
        _ => viewport.item("far", far),
    };
    let far = match wrong {
        Wrong::Chatty => far.chain_on_focus_within_change(|_: &mut App, focused, tx: &mut Tx| {
            if focused {
                tx.announce("Zoom 100%.", LiveRegion::Polite);
            }
        }),
        _ => far,
    };
    let far = match wrong {
        Wrong::Clipped => el().size(12.0, 12.0).clip_soft(0.0).child(far),
        _ => far,
    };
    let near = viewport.item("near", card(20.0, 20.0).focusable(true));
    let plane = el().size(1200.0, 900.0).child(near).child(far);
    let pane = viewport.view(s, cx, "Board", plane).size(400.0, 300.0);
    let pane = match wrong {
        Wrong::Role => pane.role("region"),
        Wrong::Name => pane.label("Canvas"),
        Wrong::NoTabStop => pane.focusable(false),
        Wrong::TabPasses => pane.tab_index(-1),
        Wrong::Loud | Wrong::OnlySays | Wrong::Corner | Wrong::Deaf => pane.on_key(zoom_key),
        _ => pane,
    };
    let before = el().key("before").focusable(true).size(10.0, 10.0);
    col().child(before).child(pane)
}

fn check(wrong: Wrong) -> Result<usize, PatternError> {
    let app = App {
        view: Model::default(),
        wrong,
    };
    let mut rt = Runtime::new(app, view, (600.0, 400.0), Env::default());
    rt.frame(FRAME);
    let pattern = ViewportPattern {
        before_key: "before".into(),
        pane_key: "board".into(),
        name: "Board".into(),
        item_key: "far".into(),
        zoom_words: ["Zoom 125%", "Zoom 100%", "Zoom 80%"].map(Into::into),
    };
    check_pattern(&mut rt, Pattern::Viewport(Box::new(pattern))).map(|report| report.assertions)
}

#[track_caller]
fn fails_at(wrong: Wrong, expected: &str) {
    match check(wrong) {
        Err(PatternError::Assertion { step, .. }) => {
            assert!(step.contains(expected), "failed at {step:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_board_with_a_card_out_of_sight_passes() {
    let passed = check(Wrong::Nothing).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(passed > 40, "{passed}");
}

#[test]
fn a_pane_with_another_role_name_or_no_tab_stop_fails() {
    fails_at(Wrong::Role, "Tab onto the pane: the pane's role and name");
    fails_at(Wrong::Name, "Tab onto the pane: the pane's role and name");
    fails_at(Wrong::NoTabStop, "Tab onto the pane: focus and its ring");
    fails_at(Wrong::TabPasses, "Tab onto the pane: focus and its ring");
}

#[test]
fn a_zoom_said_in_other_words_or_assertively_or_not_at_all_fails() {
    fails_at(Wrong::Words, "+ to 125%: what a reader hears");
    fails_at(Wrong::Loud, "+ to 125%: said politely");
    fails_at(Wrong::Deaf, "+ to 125%: what a reader hears");
}

#[test]
fn a_zoom_that_draws_nothing_or_moves_the_center_fails() {
    fails_at(Wrong::OnlySays, "is the item at 1.25 about the center");
    fails_at(Wrong::Corner, "is the item at 1.25 about the center");
}

#[test]
fn focus_that_leaves_the_card_out_of_sight_or_never_reaches_it_fails() {
    fails_at(Wrong::Unwrapped, "is whole inside the pane");
    fails_at(Wrong::Clipped, "no clip hides any of");
    fails_at(Wrong::NoFocus, "out of sight: focus and its ring");
    fails_at(Wrong::Chatty, "a reader hears no zoom");
    fails_at(Wrong::InView, "fixture: the item starts out of sight");
}
