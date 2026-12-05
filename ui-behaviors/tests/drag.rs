use ui_behaviors::Point;
use ui_behaviors::drag::{
    Began, CancelledDrag, DragEnd, DragId, DragMove, DragOutcome, DragSession,
};

type Session = DragSession<&'static str, u32>;

const PRESS: Point = Point::new(10.0, 10.0);

fn slop(slop: f64) -> Session {
    DragSession::with_slop(slop).unwrap()
}

fn begin(session: &mut Session, data: &'static str, restore: u32) -> DragId {
    session.begin(PRESS, data, restore).unwrap().id
}

#[test]
fn a_new_session_is_idle_with_no_slop() {
    let session = Session::new();
    assert_eq!(session, Session::default());
    assert_eq!(session.slop(), 0.0);
    assert!(session.is_idle() && !session.is_pending() && !session.is_active());
    assert_eq!(
        (session.id(), session.origin(), session.data()),
        (None, None, None)
    );
}

#[test]
fn a_slop_must_be_finite_and_not_below_zero() {
    for refused in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Session::with_slop(refused).is_none(), "{refused}");
    }
    assert_eq!(slop(0.0), Session::new());
    assert_eq!(slop(4.0).slop(), 4.0);
    assert!(
        slop(-0.0).slop().is_sign_positive(),
        "a negative zero is no slop"
    );
}

#[test]
fn with_no_slop_a_press_is_active_at_once() {
    let mut session = Session::new();
    let Began {
        id,
        active,
        interrupted,
    } = session.begin(PRESS, "thumb", 7).unwrap();
    assert!(active && interrupted.is_none());
    assert!(session.is_active());
    assert_eq!(session.id(), Some(id));
    assert_eq!(session.origin(), Some(PRESS));
    assert_eq!(
        (session.data(), session.active_data()),
        (Some(&"thumb"), Some(&"thumb"))
    );
    let at = Point::new(11.0, 10.0);
    assert_eq!(
        session.update(id, at),
        DragMove::Moved {
            origin: PRESS,
            at,
            data: &mut "thumb"
        }
    );
}

#[test]
fn a_press_that_isnt_finite_is_refused_and_changes_nothing() {
    let mut session = Session::new();
    let id = begin(&mut session, "open", 1);
    let before = session.clone();
    assert!(session.begin(Point::new(f64::NAN, 0.0), "x", 2).is_none());
    assert!(
        session
            .begin(Point::new(0.0, f64::INFINITY), "x", 2)
            .is_none()
    );
    assert_eq!(session, before);
    assert_eq!(session.id(), Some(id));
}

#[test]
fn a_pending_press_activates_once_the_pointer_travels_the_slop() {
    let mut session = slop(5.0);
    let began = session.begin(PRESS, "row", 3).unwrap();
    assert!(!began.active);
    assert!(session.is_pending());
    assert_eq!(
        (session.data(), session.active_data()),
        (Some(&"row"), None)
    );

    let id = began.id;
    assert_eq!(
        session.update(id, Point::new(13.0, 13.0)),
        DragMove::Pending,
        "4.24 away"
    );
    assert!(session.is_pending());
    let at = Point::new(13.0, 14.0);
    assert_eq!(
        session.update(id, at),
        DragMove::Activated {
            origin: PRESS,
            at,
            data: &mut "row"
        },
        "exactly the slop away"
    );
    assert!(session.is_active());
    assert_eq!(
        session.update(id, PRESS),
        DragMove::Moved {
            origin: PRESS,
            at: PRESS,
            data: &mut "row"
        },
        "an active drag stays active back at the press"
    );
}

#[test]
fn a_move_with_another_token_or_a_point_that_isnt_finite_is_ignored() {
    let mut session = slop(1.0);
    let stale = begin(&mut session, "old", 1);
    let id = begin(&mut session, "new", 2);
    let before = session.clone();
    assert_eq!(
        session.update(stale, Point::new(100.0, 0.0)),
        DragMove::Ignored
    );
    assert_eq!(
        session.update(id, Point::new(f64::NAN, 0.0)),
        DragMove::Ignored
    );
    assert_eq!(session, before, "still pending");
}

#[test]
fn a_token_from_another_session_moves_and_ends_nothing() {
    let (mut a, mut b) = (Session::new(), Session::new());
    let from_a = begin(&mut a, "a", 1);
    let own = begin(&mut b, "b", 2);
    let before = b.clone();
    let at = Point::new(20.0, 10.0);

    assert_eq!(b.update(from_a, at), DragMove::Ignored);
    assert_eq!(b.end(from_a, DragEnd::Commit), None);
    assert_eq!(b.end(from_a, DragEnd::Cancel), None);
    assert_eq!(b, before, "b's own gesture stays open where it was");

    assert_eq!(
        b.update(own, at),
        DragMove::Moved {
            origin: PRESS,
            at,
            data: &mut "b"
        }
    );
    assert_eq!(
        b.end(own, DragEnd::Commit),
        Some(DragOutcome::Committed {
            data: "b",
            restore: 2
        })
    );
}

#[test]
fn an_end_reports_how_far_the_gesture_got_and_goes_idle() {
    let mut session = slop(2.0);
    let id = begin(&mut session, "click", 1);
    assert_eq!(
        session.end(id, DragEnd::Commit),
        Some(DragOutcome::ReleasedBeforeSlop {
            data: "click",
            restore: 1
        })
    );
    assert!(session.is_idle());
    assert_eq!(session.end(id, DragEnd::Commit), None, "already ended");

    let id = begin(&mut session, "drag", 2);
    let _ = session.update(id, Point::new(20.0, 10.0));
    assert_eq!(
        session.end(id, DragEnd::Commit),
        Some(DragOutcome::Committed {
            data: "drag",
            restore: 2
        })
    );

    let id = begin(&mut session, "pending", 3);
    assert_eq!(
        session.end(id, DragEnd::Cancel),
        Some(DragOutcome::Cancelled {
            data: "pending",
            restore: 3,
            was_active: false
        })
    );

    let id = begin(&mut session, "active", 4);
    let _ = session.update(id, Point::new(20.0, 10.0));
    assert_eq!(
        session.end(id, DragEnd::Cancel),
        Some(DragOutcome::Cancelled {
            data: "active",
            restore: 4,
            was_active: true
        })
    );
    assert!(session.is_idle());
}

#[test]
fn a_press_while_a_gesture_is_open_cancels_it_and_mints_a_new_token() {
    let mut session = Session::new();
    let lost = begin(&mut session, "lost", 1);
    let began = session.begin(PRESS, "next", 2).unwrap();
    assert_ne!(began.id, lost);
    assert_eq!(
        began.interrupted,
        Some(CancelledDrag {
            data: "lost",
            restore: 1,
            was_active: true
        })
    );
    assert_eq!(session.end(lost, DragEnd::Commit), None);
    assert_eq!(session.data(), Some(&"next"));
}

#[test]
fn data_changed_during_a_drag_comes_back_at_its_end() {
    let mut session = Session::new();
    let id = begin(&mut session, "low", 9);
    *session.data_mut().unwrap() = "high";
    let DragMove::Moved { data, .. } = session.update(id, Point::new(12.0, 10.0)) else {
        panic!("an active drag moves");
    };
    assert_eq!(*data, "high");
    *data = "picked";
    assert_eq!(
        session.end(id, DragEnd::Commit),
        Some(DragOutcome::Committed {
            data: "picked",
            restore: 9
        })
    );
    assert_eq!(Session::new().data_mut(), None);
}

#[test]
fn cancel_and_abort_close_an_open_gesture_without_its_token() {
    let mut session = slop(3.0);
    assert_eq!(session.cancel_active(), None);
    assert!(!session.abort());

    let id = begin(&mut session, "pending", 5);
    assert_eq!(
        session.cancel_active(),
        Some(CancelledDrag {
            data: "pending",
            restore: 5,
            was_active: false
        })
    );
    assert_eq!(session.end(id, DragEnd::Cancel), None);

    let id = begin(&mut session, "dropped", 6);
    assert!(session.abort());
    assert!(session.is_idle());
    assert_eq!(session.update(id, PRESS), DragMove::Ignored);
    assert_eq!(session.end(id, DragEnd::Cancel), None);
}

#[test]
fn a_drag_near_an_edge_scrolls_faster_the_closer_it_is() {
    use ui_behaviors::drag::{EDGE, EDGE_SPEED, edge_velocity};
    let at = |at: f64| edge_velocity(at, 0.0, 300.0, EDGE, EDGE_SPEED);
    assert_eq!(at(0.0), -18.0, "at the start edge, full speed toward it");
    assert_eq!(at(24.0), -9.0, "halfway into the 48-point band");
    assert_eq!(at(48.0), 0.0, "the band's inner side");
    assert_eq!(at(150.0), 0.0);
    assert_eq!(at(276.0), 9.0);
    assert_eq!(at(300.0), 18.0);
    assert_eq!(at(400.0), 18.0, "past the edge, still full speed");
    assert_eq!(at(-50.0), -18.0);
}

#[test]
fn a_short_area_scrolls_within_a_third_of_its_span() {
    use ui_behaviors::drag::edge_velocity;
    assert_eq!(edge_velocity(15.0, 0.0, 90.0, 48.0, 18.0), -9.0);
    assert_eq!(edge_velocity(45.0, 0.0, 90.0, 48.0, 18.0), 0.0);
    assert_eq!(
        edge_velocity(10.0, 0.0, 0.0, 48.0, 18.0),
        0.0,
        "an empty span"
    );
    assert_eq!(edge_velocity(f64::NAN, 0.0, 90.0, 48.0, 18.0), 0.0);
}

#[test]
fn an_edge_band_or_point_that_isnt_finite_scrolls_nothing() {
    use ui_behaviors::drag::edge_velocity;
    assert_eq!(edge_velocity(1.0, 0.0, 100.0, f64::INFINITY, 18.0), 0.0);
    assert_eq!(edge_velocity(1.0, 0.0, 100.0, 48.0, f64::INFINITY), 0.0);
    assert_eq!(
        edge_velocity(f64::NEG_INFINITY, 0.0, 100.0, 48.0, 18.0),
        0.0
    );
}
