use ui_behaviors::safe_area::{
    EDGE_PAD, PROGRESS_SLACK, Point, Rect, SafeArea, Verdict, in_triangle,
};

const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

const A: Point = pt(0.0, 0.0);
const B: Point = pt(100.0, -50.0);
const C: Point = pt(100.0, 50.0);

#[test]
fn a_triangle_holds_its_inside_its_edges_and_its_corners() {
    let cases = [
        ("the middle", pt(60.0, 0.0), true),
        ("near the apex", pt(1.0, 0.0), true),
        ("corner a", A, true),
        ("corner b", B, true),
        ("corner c", C, true),
        ("on edge ab", pt(50.0, -25.0), true),
        ("on edge bc", pt(100.0, 10.0), true),
        ("on edge ca", pt(50.0, 25.0), true),
        ("just above edge ab", pt(50.0, -25.5), false),
        ("just past edge bc", pt(100.5, 10.0), false),
        ("just below edge ca", pt(50.0, 25.5), false),
        ("behind the apex", pt(-0.5, 0.0), false),
        ("beyond corner b along edge bc", pt(100.0, -50.5), false),
        ("far away", pt(-300.0, 400.0), false),
    ];
    for (what, p, inside) in cases {
        assert_eq!(in_triangle(A, B, C, p), inside, "{what}");
        assert_eq!(
            in_triangle(C, B, A, p),
            inside,
            "{what}, wound the other way"
        );
    }
}

#[test]
fn a_triangle_with_no_area_holds_only_the_points_of_its_side() {
    let (top, bottom) = (pt(100.0, -50.0), pt(100.0, 50.0));
    let apex_on_the_edge = pt(100.0, 0.0);
    let cases = [
        ("the apex", apex_on_the_edge, true),
        ("on the side", pt(100.0, 30.0), true),
        ("an end of the side", bottom, true),
        ("beside the side", pt(99.0, 0.0), false),
        ("on its line, past its end", pt(100.0, 51.0), false),
    ];
    for (what, p, inside) in cases {
        assert_eq!(
            in_triangle(apex_on_the_edge, top, bottom, p),
            inside,
            "{what}"
        );
    }
}

#[test]
fn a_rect_contains_its_edges() {
    let rect = Rect::from_xywh([10.0, 20.0, 30.0, 40.0]);
    let cases = [
        (pt(10.0, 20.0), true),
        (pt(40.0, 60.0), true),
        (pt(25.0, 40.0), true),
        (pt(9.9, 40.0), false),
        (pt(40.1, 40.0), false),
        (pt(25.0, 19.9), false),
        (pt(25.0, 60.1), false),
    ];
    for (p, inside) in cases {
        assert_eq!(rect.contains(p), inside, "{p:?}");
    }
}

const REST: f64 = 0.3;
const RIGHT: Rect = Rect::from_xywh([100.0, 20.0, 80.0, 60.0]);
const LEFT: Rect = Rect::from_xywh([-180.0, 20.0, 80.0, 60.0]);
const APEX: Point = pt(0.0, 50.0);

fn on_the_submenus_side(submenu: Rect, toward_it: f32, y: f32) -> Point {
    if submenu == RIGHT {
        pt(toward_it, y)
    } else {
        pt(-toward_it, y)
    }
}

struct Crossing<'a> {
    what: &'a str,
    path: &'a [(f32, f32)],
    verdicts: &'a [Verdict],
}

const fn crossing<'a>(
    what: &'a str,
    path: &'a [(f32, f32)],
    verdicts: &'a [Verdict],
) -> Crossing<'a> {
    Crossing {
        what,
        path,
        verdicts,
    }
}

fn verdicts(submenu: Rect, path: &[(f32, f32)]) -> Vec<Verdict> {
    let mut area = SafeArea::start(APEX);
    path.iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let at = on_the_submenus_side(submenu, *x, *y);
            area.track(at, submenu, i as f64 * 0.01, REST)
        })
        .collect()
}

fn assert_on_either_side(cases: &[Crossing]) {
    for submenu in [RIGHT, LEFT] {
        for case in cases {
            assert_eq!(
                verdicts(submenu, case.path),
                case.verdicts,
                "{}, {submenu:?}",
                case.what
            );
        }
    }
}

#[test]
fn a_crossing_holds_inside_the_padded_triangle_to_the_near_edge_on_either_side() {
    use Verdict::{Arrived, Holds, Left};
    const TOP: f32 = RIGHT.y - EDGE_PAD;
    const BOTTOM: f32 = RIGHT.y + RIGHT.h + EDGE_PAD;
    assert_on_either_side(&[
        crossing("resting on the apex", &[(0.0, 50.0)], &[Holds]),
        crossing(
            "straight across",
            &[(30.0, 50.0), (70.0, 50.0)],
            &[Holds, Holds],
        ),
        crossing("just short of the near edge", &[(99.0, 50.0)], &[Holds]),
        crossing("the padded top corner", &[(100.0, TOP)], &[Holds]),
        crossing("the padded bottom corner", &[(100.0, BOTTOM)], &[Holds]),
        crossing("above the pad at the edge", &[(100.0, TOP - 1.0)], &[Left]),
        crossing(
            "below the pad at the edge",
            &[(100.0, BOTTOM + 1.0)],
            &[Left],
        ),
        crossing("straight down from the apex", &[(0.0, 60.0)], &[Left]),
        crossing("onto the near edge", &[(100.0, 50.0)], &[Arrived]),
        crossing("into the submenu", &[(101.0, 50.0)], &[Arrived]),
        crossing(
            "into the submenu from outside the triangle",
            &[(0.0, 60.0), (150.0, 79.0)],
            &[Left, Arrived],
        ),
    ]);
}

#[test]
fn a_crossing_ends_once_the_pointer_backs_off_by_more_than_the_slack() {
    use Verdict::{Holds, Left};
    assert_on_either_side(&[
        crossing(
            "backing off by the slack",
            &[(50.0, 50.0), (50.0 - PROGRESS_SLACK, 50.0)],
            &[Holds, Holds],
        ),
        crossing(
            "backing off by more",
            &[(50.0, 50.0), (48.5, 50.0)],
            &[Holds, Left],
        ),
        crossing(
            "sideways at the same distance",
            &[(50.0, 50.0), (50.0, 60.0)],
            &[Holds, Holds],
        ),
        crossing(
            "creeping back a slack at a time",
            &[(50.0, 50.0), (49.0, 50.0), (48.0, 50.0)],
            &[Holds, Holds, Holds],
        ),
    ]);
}

#[test]
fn the_near_edge_is_the_submenus_left_unless_the_submenu_starts_left_of_the_apex() {
    let overlapping = Rect::from_xywh([-10.0, 20.0, 80.0, 60.0]);
    let mut area = SafeArea::start(APEX);
    assert_eq!(
        area.track(pt(69.0, 15.0), overlapping, 0.0, REST),
        Verdict::Holds,
        "toward its right edge at x = 70"
    );
    assert_eq!(
        area.track(pt(71.0, 15.0), overlapping, 0.0, REST),
        Verdict::Left
    );

    let flush = Rect::from_xywh([0.0, 20.0, 80.0, 60.0]);
    let mut area = SafeArea::start(APEX);
    assert_eq!(
        area.track(pt(-1.0, 50.0), flush, 0.0, REST),
        Verdict::Left,
        "its left edge is the apex's x, so the triangle has no area"
    );
}

#[test]
fn a_move_that_holds_rearms_the_rest_timer_and_a_rested_area_is_left() {
    let mut area = SafeArea::start(APEX);
    assert_eq!(area.rests_at(), None);
    assert!(!area.expired(1000.0), "nothing to rest out before a move");

    assert_eq!(area.track(pt(30.0, 50.0), RIGHT, 1.0, REST), Verdict::Holds);
    assert_eq!(area.rests_at(), Some(1.3));
    assert_eq!(area.track(pt(40.0, 50.0), RIGHT, 1.2, REST), Verdict::Holds);
    assert_eq!(area.rests_at(), Some(1.5));

    assert!(!area.expired(1.499));
    assert!(area.expired(1.5));

    assert_eq!(
        area.track(pt(50.0, 50.0), RIGHT, 1.5, REST),
        Verdict::Left,
        "a move that would hold comes too late"
    );
    assert_eq!(area.rests_at(), None);
}

#[test]
fn a_move_that_left_or_arrived_leaves_no_timer_behind() {
    let mut area = SafeArea::start(APEX);
    assert_eq!(area.track(pt(30.0, 50.0), RIGHT, 1.0, REST), Verdict::Holds);
    assert_eq!(area.track(pt(30.0, 150.0), RIGHT, 1.1, REST), Verdict::Left);
    assert_eq!(area.rests_at(), None);
    assert!(!area.expired(100.0));

    let mut area = SafeArea::start(APEX);
    assert_eq!(area.track(pt(30.0, 50.0), RIGHT, 1.0, REST), Verdict::Holds);
    assert_eq!(
        area.track(pt(120.0, 50.0), RIGHT, 1.1, REST),
        Verdict::Arrived
    );
    assert_eq!(area.rests_at(), None);
}
