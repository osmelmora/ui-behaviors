use ui_behaviors::{Point, Rect};

#[test]
fn a_point_converts_from_f32_and_measures_distance() {
    assert_eq!(Point::from_f32([1.5, -2.0]), Point::new(1.5, -2.0));
    let (from, to) = (Point::new(1.0, 2.0), Point::new(4.0, 6.0));
    assert_eq!(from.distance_squared(to), 25.0);
    assert_eq!(from.distance(to), 5.0);
    assert_eq!(to.distance(from), 5.0);
    assert_eq!(from.distance(from), 0.0);
}

#[test]
fn a_point_is_finite_only_when_both_coordinates_are() {
    assert!(Point::new(0.0, -1e300).is_finite());
    for p in [
        Point::new(f64::NAN, 0.0),
        Point::new(0.0, f64::INFINITY),
        Point::new(f64::NEG_INFINITY, 0.0),
    ] {
        assert!(!p.is_finite(), "{p:?}");
    }
}

#[test]
fn a_rect_has_edges_and_a_center() {
    let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
    assert_eq!(rect, Rect::from_xywh([10.0, 20.0, 30.0, 40.0]));
    assert_eq!(rect, Rect::from_xywh_f32([10.0, 20.0, 30.0, 40.0]));
    assert_eq!((rect.right(), rect.bottom()), (40.0, 60.0));
    assert_eq!(rect.center(), Point::new(25.0, 40.0));
    assert!(rect.is_finite());
    assert!(!Rect::new(0.0, 0.0, f64::NAN, 1.0).is_finite());
    assert!(!Rect::new(0.0, 0.0, 1.0, f64::INFINITY).is_finite());
}

#[test]
fn a_rect_contains_its_edges_and_nothing_when_its_extent_is_negative_or_nan() {
    let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
    let cases = [
        ("top left corner", Point::new(10.0, 20.0), true),
        ("bottom right corner", Point::new(40.0, 60.0), true),
        ("the center", rect.center(), true),
        ("left of the left edge", Point::new(9.9, 40.0), false),
        ("below the bottom edge", Point::new(25.0, 60.1), false),
        ("a NaN point", Point::new(f64::NAN, 40.0), false),
    ];
    for (what, p, inside) in cases {
        assert_eq!(rect.contains(p), inside, "{what}");
    }
    let origin = Point::new(0.0, 0.0);
    assert!(!Rect::new(10.0, 0.0, -20.0, 10.0).contains(origin));
    assert!(!Rect::new(0.0, 0.0, f64::NAN, 10.0).contains(origin));
    assert!(Rect::new(0.0, 0.0, 0.0, 0.0).contains(origin));
}

#[test]
fn a_rect_contains_nothing_when_an_extent_is_below_zero_by_less_than_a_rounding_step() {
    let cases = [
        (
            "a width an eighth of an epsilon below zero",
            Rect::new(1.0, 0.0, -f64::EPSILON / 8.0, 1.0),
            Point::new(1.0, 0.0),
        ),
        (
            "a width of -1e-20",
            Rect::new(2.0, 0.0, -1e-20, 1.0),
            Point::new(2.0, 0.0),
        ),
        (
            "a height of -1e-20",
            Rect::new(0.0, 2.0, 1.0, -1e-20),
            Point::new(0.0, 2.0),
        ),
    ];
    for (what, rect, corner) in cases {
        assert_eq!(
            (rect.right(), rect.bottom()),
            (rect.x + rect.w.max(0.0), rect.y + rect.h.max(0.0)),
            "{what}: the edge rounds back onto the corner"
        );
        assert!(!rect.contains(corner), "{what}");
    }
}

#[test]
fn a_rect_contains_nothing_when_it_or_the_point_is_not_finite() {
    let rects = [
        ("an infinite width", Rect::new(1.0, 0.0, f64::INFINITY, 1.0)),
        (
            "an infinite height",
            Rect::new(0.0, 1.0, 1.0, f64::INFINITY),
        ),
        ("a NaN height", Rect::new(1.0, 1.0, 1.0, f64::NAN)),
        (
            "an infinite corner",
            Rect::new(f64::NEG_INFINITY, 0.0, 1.0, 1.0),
        ),
    ];
    for (what, rect) in rects {
        for p in [Point::new(1.0, 1.0), Point::new(rect.x, rect.y)] {
            assert!(!rect.contains(p), "{what}, {p:?}");
        }
    }
    let rect = Rect::new(-10.0, -10.0, 20.0, 20.0);
    for p in [
        Point::new(f64::INFINITY, 0.0),
        Point::new(0.0, f64::NEG_INFINITY),
        Point::new(f64::NAN, f64::NAN),
    ] {
        assert!(!rect.contains(p), "{p:?}");
    }
}

#[test]
fn a_rect_contains_a_point_exactly_when_it_intersects_the_point_as_a_rect() {
    let rects = [
        Rect::new(10.0, 20.0, 30.0, 40.0),
        Rect::new(0.0, 0.0, 0.0, 0.0),
        Rect::new(1.0, 0.0, -f64::EPSILON / 8.0, 1.0),
        Rect::new(2.0, 0.0, -1e-20, 1.0),
        Rect::new(1.0, 0.0, f64::INFINITY, 1.0),
        Rect::new(f64::NAN, 0.0, 1.0, 1.0),
        Rect::new(-f64::MAX, -f64::MAX, f64::MAX, f64::MAX),
    ];
    let points = [
        Point::new(10.0, 20.0),
        Point::new(40.0, 60.0),
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(2.0, 0.0),
        Point::new(-1.0, -1.0),
        Point::new(f64::INFINITY, 0.0),
        Point::new(0.0, f64::NAN),
    ];
    for rect in rects {
        for p in points {
            assert_eq!(
                rect.contains(p),
                rect.intersects(Rect::new(p.x, p.y, 0.0, 0.0)),
                "{rect:?}, {p:?}"
            );
        }
    }
}

#[test]
fn rects_intersect_when_they_overlap_or_touch() {
    let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
    let cases = [
        ("overlapping", Rect::new(5.0, 5.0, 10.0, 10.0), true),
        ("inside", Rect::new(2.0, 2.0, 2.0, 2.0), true),
        (
            "touching the right edge",
            Rect::new(10.0, 0.0, 5.0, 5.0),
            true,
        ),
        ("touching a corner", Rect::new(10.0, 10.0, 5.0, 5.0), true),
        ("a point on the edge", Rect::new(10.0, 5.0, 0.0, 0.0), true),
        ("apart to the right", Rect::new(10.5, 0.0, 5.0, 5.0), false),
        ("apart below", Rect::new(0.0, 10.5, 5.0, 5.0), false),
        ("negative width", Rect::new(5.0, 5.0, -1.0, 1.0), false),
        ("negative height", Rect::new(5.0, 5.0, 1.0, -1.0), false),
        ("NaN corner", Rect::new(f64::NAN, 5.0, 1.0, 1.0), false),
        (
            "infinite width",
            Rect::new(5.0, 5.0, f64::INFINITY, 1.0),
            false,
        ),
    ];
    for (what, other, overlap) in cases {
        assert_eq!(rect.intersects(other), overlap, "{what}");
        assert_eq!(other.intersects(rect), overlap, "{what}, the other way");
    }
}
