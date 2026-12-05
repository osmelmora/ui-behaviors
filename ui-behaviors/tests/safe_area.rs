use ui_behaviors::safe_area::{
    EDGE_PAD, PROGRESS_SLACK, Point, Rect, SafeArea, Verdict, in_triangle,
};

const fn pt(x: f64, y: f64) -> Point {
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
fn a_triangle_holds_the_same_points_at_any_finite_scale() {
    let halvings = |n: u32| (0..n).fold(1.0, |s, _| s / 2.0);
    let doublings = |n: u32| (0..n).fold(1.0, |s, _| s * 2.0);
    let scales = [
        1.0,
        1e-200,
        1e200,
        halvings(1000),
        doublings(1000),
        f64::MIN_POSITIVE,
        f64::MIN_POSITIVE / 4.0,
    ];
    for s in scales {
        let (a, b, c) = (pt(0.0, 0.0), pt(s, 0.0), pt(0.0, s));
        let cases = [
            ("outside the long side", pt(0.75 * s, 0.75 * s), false),
            ("inside", pt(0.25 * s, 0.25 * s), true),
            ("on the long side", pt(0.5 * s, 0.5 * s), true),
            ("a corner", b, true),
        ];
        for (what, p, inside) in cases {
            assert_eq!(in_triangle(a, b, c, p), inside, "{what} at {s:e}");
            assert_eq!(
                in_triangle(c, b, a, p),
                inside,
                "{what} at {s:e}, wound the other way"
            );
        }
    }
}

#[test]
fn a_triangle_with_no_area_holds_only_its_side_at_any_finite_scale() {
    for s in [1e-200, 1e200] {
        let (apex, top, bottom) = (
            pt(100.0 * s, 0.0),
            pt(100.0 * s, -50.0 * s),
            pt(100.0 * s, 50.0 * s),
        );
        let cases = [
            ("the apex", apex, true),
            ("on the side", pt(100.0 * s, 30.0 * s), true),
            ("beside the side", pt(99.0 * s, 0.0), false),
            ("on its line, past its end", pt(100.0 * s, 51.0 * s), false),
        ];
        for (what, p, inside) in cases {
            assert_eq!(in_triangle(apex, top, bottom, p), inside, "{what} at {s:e}");
        }
        let (start, end) = (pt(0.0, 0.0), pt(2.0 * s, 2.0 * s));
        let middle = pt(s, s);
        assert!(
            in_triangle(start, middle, end, pt(0.5 * s, 0.5 * s)),
            "a diagonal at {s:e}"
        );
        assert!(
            !in_triangle(start, middle, end, pt(0.5 * s, 0.75 * s)),
            "beside a diagonal at {s:e}"
        );
        assert!(
            in_triangle(middle, middle, middle, middle),
            "a single point at {s:e}"
        );
    }
}

#[test]
fn a_point_exactly_on_a_slanted_edge_is_inside() {
    let (apex, top, bottom) = (pt(0.0, -48.0), pt(4.0, -60.0), pt(4.0, 60.0));
    for p in [pt(1.0, -51.0), pt(3.0, -57.0)] {
        assert!(in_triangle(apex, top, bottom, p), "{p:?}");
    }
}

#[test]
fn a_triangle_as_wide_as_f64_allows_still_holds_the_right_points() {
    let max = f64::MAX;
    let (a, b, c) = (pt(-max, 0.0), pt(max, 0.0), pt(0.0, max));
    let cases = [
        ("inside", pt(max / 2.0, max / 4.0), true),
        ("on the side bc", pt(max / 2.0, max / 2.0), true),
        ("outside the side bc", pt(max / 2.0, max * 0.75), false),
        ("corner a", a, true),
    ];
    for (what, p, inside) in cases {
        assert_eq!(in_triangle(a, b, c, p), inside, "{what}");
    }
}

const FRACTION_BITS: u32 = f64::MANTISSA_DIGITS - 1;
const EXPONENT_BIAS: i32 = f64::MAX_EXP - 1;
const MIN_NORMAL_EXPONENT: i32 = f64::MIN_EXP - 1;
const SUBNORMAL_EXPONENT: i32 = f64::MIN_EXP - f64::MANTISSA_DIGITS as i32;
const LARGEST_EXPONENT: i32 = f64::MAX_EXP - f64::MANTISSA_DIGITS as i32;

fn two_to(n: i32) -> f64 {
    match n {
        SUBNORMAL_EXPONENT..MIN_NORMAL_EXPONENT => f64::from_bits(1 << (n - SUBNORMAL_EXPONENT)),
        _ => f64::from_bits(((n + EXPONENT_BIAS) as u64) << FRACTION_BITS),
    }
}

const TINY: f64 = f64::from_bits(1);

fn assert_in_triangle_for_every_winding_and_start(cases: &[(&str, [Point; 3], Point, bool)]) {
    for (what, [a, b, c], p, inside) in cases {
        for corners in [
            [a, b, c],
            [b, c, a],
            [c, a, b],
            [c, b, a],
            [b, a, c],
            [a, c, b],
        ] {
            let [a, b, c] = corners.map(|corner| *corner);
            assert_eq!(
                in_triangle(a, b, c, *p),
                *inside,
                "{what}: {a:?} {b:?} {c:?}"
            );
        }
    }
}

#[test]
fn a_triangle_long_on_one_axis_and_short_on_the_other_keeps_its_short_side() {
    let max = f64::MAX;
    let mut cases = Vec::new();
    for short in [f64::MIN_POSITIVE, f64::MIN_POSITIVE / 4.0, TINY, 1.0] {
        let wide = [pt(0.0, 0.0), pt(max, 0.0), pt(0.0, short)];
        let tall = [pt(0.0, 0.0), pt(short, 0.0), pt(0.0, max)];
        cases.extend([
            ("past the long side, wide", wide, pt(max, short), false),
            ("past the long side, tall", tall, pt(short, max), false),
            ("a corner, wide", wide, pt(0.0, short), true),
            ("a corner, tall", tall, pt(short, 0.0), true),
            ("on the short side, wide", wide, pt(0.0, short / 2.0), true),
            ("on the axis, wide", wide, pt(max / 2.0, 0.0), true),
            (
                "on the long side, wide",
                wide,
                pt(max / 2.0, short / 2.0),
                true,
            ),
            (
                "past the long side midway, wide",
                wide,
                pt(max / 2.0, short),
                false,
            ),
            (
                "past the long side midway, tall",
                tall,
                pt(short, max / 2.0),
                false,
            ),
            ("below the axis, wide", wide, pt(max / 2.0, -TINY), false),
            ("left of the axis, tall", tall, pt(-TINY, max / 2.0), false),
        ]);
    }
    let (mid, low) = (
        pt(max / 2.0, f64::MIN_POSITIVE / 2.0),
        pt(max, f64::MIN_POSITIVE),
    );
    cases.extend([
        (
            "past the long side, wide as f64 allows",
            [pt(-max, 0.0), pt(max, 0.0), pt(-max, TINY)],
            pt(max, TINY),
            false,
        ),
        (
            "on the long side, wide as f64 allows",
            [pt(-max, 0.0), pt(max, 0.0), pt(-max, 2.0 * TINY)],
            pt(0.0, TINY),
            true,
        ),
        (
            "beside a line with no area at mixed scales",
            [pt(0.0, 0.0), mid, low],
            pt(0.0, f64::MIN_POSITIVE),
            false,
        ),
        (
            "on a line with no area at mixed scales",
            [pt(0.0, 0.0), mid, low],
            mid,
            true,
        ),
    ]);
    assert_in_triangle_for_every_winding_and_start(&cases);
}

#[test]
fn a_cross_product_below_f64_still_puts_a_point_on_the_correct_side_of_an_edge() {
    let corners = [pt(0.0, 0.0), pt(2.0 * TINY, 2.0), pt(f64::MAX, 0.0)];
    let above = 1.0 + f64::EPSILON;
    assert_in_triangle_for_every_winding_and_start(&[
        ("on the edge", corners, pt(TINY, 1.0), true),
        ("just past the edge", corners, pt(TINY, above), false),
        (
            "just inside the edge",
            corners,
            pt(TINY, 1.0 - f64::EPSILON / 2.0),
            true,
        ),
    ]);
}

#[test]
fn a_point_exactly_on_a_slanted_edge_longer_than_f64_resolves_is_inside() {
    let far = two_to(49);
    let corners = [pt(-2.0, -38.0), pt(far, 19.0 * far), pt(far, -38.0)];
    assert_in_triangle_for_every_winding_and_start(&[
        ("on the edge", corners, pt(1.0, 19.0), true),
        ("just past the edge", corners, pt(1.0, 19.0 + 1e-6), false),
        ("just inside the edge", corners, pt(1.0, 19.0 - 1e-6), true),
    ]);
}

#[test]
fn a_triangle_holds_the_same_points_at_every_power_of_two() {
    for n in -1074..=1023 {
        let s = two_to(n);
        let (a, b, c) = (pt(0.0, 0.0), pt(s, 0.0), pt(0.0, s));
        let cases = [
            ("outside the long side", pt(s, s), false),
            (
                "outside the long side, a little",
                pt(0.75 * s, 0.75 * s),
                false,
            ),
            ("inside", pt(0.25 * s, 0.25 * s), true),
            ("on the long side", pt(0.5 * s, 0.5 * s), true),
            ("a corner", b, true),
            ("past a corner", pt(-s, 0.0), false),
        ];
        for (what, p, inside) in cases {
            assert_eq!(in_triangle(a, b, c, p), inside, "{what} at 2^{n}");
            assert_eq!(
                in_triangle(c, b, a, p),
                inside,
                "{what} at 2^{n}, wound the other way"
            );
        }
    }
}

#[test]
fn a_triangle_holds_the_same_points_at_any_power_of_two_on_each_axis() {
    for nx in (-1074..=1023).step_by(23) {
        for ny in (-1074..=1023).step_by(29) {
            let (sx, sy) = (two_to(nx), two_to(ny));
            let (a, b, c) = (pt(0.0, 0.0), pt(sx, 0.0), pt(0.0, sy));
            let cases = [
                ("outside the long side", pt(sx, sy), false),
                ("past the long side", pt(0.75 * sx, 0.75 * sy), false),
                ("on the long side", pt(sx / 2.0, sy / 2.0), true),
                ("inside", pt(0.25 * sx, 0.25 * sy), true),
                ("a corner", c, true),
            ];
            for (what, p, inside) in cases {
                assert_eq!(in_triangle(a, b, c, p), inside, "{what} at 2^{nx}, 2^{ny}");
                assert_eq!(
                    in_triangle(c, b, a, p),
                    inside,
                    "{what} at 2^{nx}, 2^{ny}, wound the other way"
                );
            }
        }
    }
}

fn orientation(p: (i64, i64), a: (i64, i64), b: (i64, i64)) -> i128 {
    let d = |q: (i64, i64)| (i128::from(q.0 - p.0), i128::from(q.1 - p.1));
    let ((ux, uy), (vx, vy)) = (d(a), d(b));
    (ux * vy - uy * vx).signum()
}

fn in_integer_triangle(a: (i64, i64), b: (i64, i64), c: (i64, i64), p: (i64, i64)) -> bool {
    let within = |of: fn((i64, i64)) -> i64| {
        let values = [of(a), of(b), of(c)];
        (*values.iter().min().unwrap()..=*values.iter().max().unwrap()).contains(&of(p))
    };
    let sides = [
        orientation(p, a, b),
        orientation(p, b, c),
        orientation(p, c, a),
    ];
    within(|q| q.0) && within(|q| q.1) && !(sides.contains(&-1) && sides.contains(&1))
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn signed(&mut self, bits: u32) -> i64 {
        (self.next() >> (64 - bits)) as i64 - (1 << (bits - 1))
    }

    fn point(&mut self, bits: u32) -> (i64, i64) {
        (self.signed(bits), self.signed(bits))
    }

    fn exponent(&mut self) -> i32 {
        let count = (LARGEST_EXPONENT - SUBNORMAL_EXPONENT + 1) as u64;
        SUBNORMAL_EXPONENT + (self.next() % count) as i32
    }
}

#[test]
fn a_triangle_scaled_by_any_power_of_two_on_each_axis_holds_what_it_holds_in_integers() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    let (mut inside_count, mut outside_count) = (0, 0);
    let small_corners_that_land_on_edges = (3, 1);
    let corners_that_use_every_mantissa_bit = (52, 4);
    for round in 0..6000 {
        let (bits, step) = if round % 2 == 0 {
            small_corners_that_land_on_edges
        } else {
            corners_that_use_every_mantissa_bit
        };
        let (a, c, d) = (random.point(bits), random.point(bits), random.point(bits));
        let along = |t: i64| (a.0 + d.0 / step * t, a.1 + d.1 / step * t);
        let (b, on_ab) = (along(4), along(1 + (random.next() % 3) as i64));
        let off = (random.signed(2), random.signed(2));
        let points = [
            random.point(bits),
            on_ab,
            (on_ab.0 + off.0, on_ab.1 + off.1),
            a,
            ((a.0 + c.0) / 2, (a.1 + c.1) / 2),
        ];
        let (nx, ny) = (random.exponent(), random.exponent());
        let at = |q: (i64, i64)| pt(q.0 as f64 * two_to(nx), q.1 as f64 * two_to(ny));
        for p in points {
            let inside = in_integer_triangle(a, b, c, p);
            assert_eq!(
                in_triangle(at(a), at(b), at(c), at(p)),
                inside,
                "{a:?} {b:?} {c:?} {p:?} at 2^{nx}, 2^{ny}"
            );
            match inside {
                true => inside_count += 1,
                false => outside_count += 1,
            }
        }
    }
    assert!(
        inside_count > 6000 && outside_count > 6000,
        "{inside_count} inside, {outside_count} outside"
    );
}

#[test]
fn a_triangle_holds_no_point_when_a_coordinate_is_not_finite() {
    let inside = pt(60.0, 0.0);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for p in [pt(bad, 0.0), pt(60.0, bad)] {
            assert!(!in_triangle(A, B, C, p), "{p:?}");
        }
        assert!(
            !in_triangle(pt(bad, 0.0), B, C, inside),
            "corner a at {bad}"
        );
        assert!(
            !in_triangle(A, pt(100.0, bad), C, inside),
            "corner b at {bad}"
        );
        assert!(
            !in_triangle(A, B, pt(bad, bad), inside),
            "corner c at {bad}"
        );
    }
}

#[test]
fn a_crossing_far_out_still_ends_once_the_pointer_leaves_the_triangle() {
    let s = 1e200;
    let submenu = Rect::from_xywh([s, 0.0, s, s]);
    let apex = pt(0.0, 0.5 * s);

    let mut area = SafeArea::start(apex);
    assert_eq!(
        area.track(pt(0.75 * s, 0.95 * s), submenu, 0.0, REST),
        Verdict::Left
    );
    assert_eq!(area.rests_at(), None);

    let mut area = SafeArea::start(apex);
    assert_eq!(
        area.track(pt(0.75 * s, 0.5 * s), submenu, 0.0, REST),
        Verdict::Holds
    );
}

#[test]
fn a_crossing_whose_distances_pass_f64_max_still_ends_once_the_pointer_backs_off() {
    let max = f64::MAX;
    let cases = [
        (Rect::new(1e308, 0.0, 1.0, 100.0), -9e307, -1e308),
        (
            Rect::new(0.9 * max, 0.0, 1.0, 100.0),
            -0.5 * max,
            -0.6 * max,
        ),
    ];
    for (submenu, toward, back) in cases {
        let mut area = SafeArea::start(pt(-max, 50.0));
        assert_eq!(
            area.track(pt(toward, 50.0), submenu, 0.0, REST),
            Verdict::Holds,
            "{submenu:?}"
        );
        assert_eq!(
            area.track(pt(back, 50.0), submenu, 0.01, REST),
            Verdict::Left,
            "{submenu:?}"
        );
        assert_eq!(area.rests_at(), None, "{submenu:?}");
    }
}

#[test]
fn backing_off_by_the_slack_holds_and_by_more_is_left_at_any_scale() {
    use Verdict::{Holds, Left};
    let max = f64::MAX;
    let cases = [
        (Rect::new(1e18, 0.0, 1.0, 100.0), -20.0, 0.0, -10.0, Left),
        (
            Rect::new(1e18, 0.0, 1.0, 100.0),
            -20.0,
            65.0,
            65.0 - PROGRESS_SLACK,
            Holds,
        ),
        (
            Rect::new(1e308, 0.0, 1.0, 100.0),
            -max,
            -8e307,
            -8e307 - two_to(971),
            Left,
        ),
    ];
    for (submenu, apex, toward, back, verdict) in cases {
        let mirrored = Rect::new(-submenu.right(), submenu.y, submenu.w, submenu.h);
        for (submenu, side) in [(submenu, 1.0), (mirrored, -1.0)] {
            let mut area = SafeArea::start(pt(side * apex, 50.0));
            let case = format!("{submenu:?}, {toward} to {back}");
            assert_eq!(
                area.track(pt(side * toward, 50.0), submenu, 0.0, REST),
                Holds,
                "{case}"
            );
            assert_eq!(
                area.track(pt(side * back, 50.0), submenu, 0.01, REST),
                verdict,
                "{case}"
            );
            let rests_at = (verdict == Holds).then_some(0.01 + REST);
            assert_eq!(area.rests_at(), rests_at, "{case}");
        }
    }
}

#[test]
fn a_submenu_whose_padded_corners_overflow_is_left() {
    let max = f64::MAX;
    let fits = Rect::new(100.0, 0.75 * max, 80.0, 0.2 * max);
    let mut area = SafeArea::start(APEX);
    assert_eq!(
        area.track(pt(50.0, 0.4 * max), fits, 0.0, REST),
        Verdict::Holds
    );

    let overflows = Rect::new(100.0, 0.75 * max, 80.0, 0.75 * max);
    let mut area = SafeArea::start(APEX);
    assert_eq!(
        area.track(pt(50.0, 0.4 * max), overflows, 0.0, REST),
        Verdict::Left
    );
    assert_eq!(area.rests_at(), None);
}

#[test]
fn a_move_into_a_submenu_whose_padded_corners_overflow_arrives() {
    let max = f64::MAX;
    let overflows = Rect::new(100.0, 0.75 * max, 80.0, 0.75 * max);
    let mut area = SafeArea::start(APEX);
    assert_eq!(
        area.track(pt(140.0, 0.8 * max), overflows, 0.0, REST),
        Verdict::Arrived
    );
    assert_eq!(area.rests_at(), None);
}

#[test]
fn a_move_or_a_submenu_that_is_not_finite_is_left() {
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    for v in bad {
        let mut area = SafeArea::start(APEX);
        assert_eq!(area.track(pt(30.0, 50.0), RIGHT, 0.0, REST), Verdict::Holds);
        assert_eq!(
            area.track(pt(v, 50.0), RIGHT, 0.01, REST),
            Verdict::Left,
            "{v}"
        );
        assert_eq!(area.rests_at(), None);

        let mut area = SafeArea::start(APEX);
        let submenu = Rect::new(100.0, 20.0, v, 60.0);
        assert_eq!(
            area.track(pt(30.0, 50.0), submenu, 0.0, REST),
            Verdict::Left,
            "{v}"
        );
        assert_eq!(area.rests_at(), None);
    }
}

#[test]
fn a_submenu_with_a_negative_extent_is_left() {
    let cases = [
        (Rect::new(100.0, 20.0, 0.0, 60.0), Verdict::Holds),
        (Rect::new(100.0, 20.0, 80.0, 0.0), Verdict::Holds),
        (Rect::new(100.0, 20.0, -1.0, 60.0), Verdict::Left),
        (Rect::new(100.0, 20.0, 80.0, -1.0), Verdict::Left),
        (Rect::new(100.0, 20.0, -1e-20, 60.0), Verdict::Left),
        (Rect::new(100.0, 20.0, 80.0, -1e-20), Verdict::Left),
    ];
    for (submenu, verdict) in cases {
        let mut area = SafeArea::start(APEX);
        assert_eq!(area.track(pt(30.0, 45.0), RIGHT, 0.0, REST), Verdict::Holds);
        assert_eq!(
            area.track(pt(50.0, 35.0), submenu, 0.01, REST),
            verdict,
            "{submenu:?}"
        );
        let rests_at = (verdict == Verdict::Holds).then_some(0.01 + REST);
        assert_eq!(area.rests_at(), rests_at, "{submenu:?}");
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

fn on_the_submenus_side(submenu: Rect, toward_it: f64, y: f64) -> Point {
    if submenu == RIGHT {
        pt(toward_it, y)
    } else {
        pt(-toward_it, y)
    }
}

struct Crossing<'a> {
    what: &'a str,
    path: &'a [(f64, f64)],
    verdicts: &'a [Verdict],
}

const fn crossing<'a>(
    what: &'a str,
    path: &'a [(f64, f64)],
    verdicts: &'a [Verdict],
) -> Crossing<'a> {
    Crossing {
        what,
        path,
        verdicts,
    }
}

fn verdicts(submenu: Rect, path: &[(f64, f64)]) -> Vec<Verdict> {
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
    const TOP: f64 = RIGHT.y - EDGE_PAD;
    const BOTTOM: f64 = RIGHT.y + RIGHT.h + EDGE_PAD;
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

const BELOW: Rect = Rect {
    x: 40.0,
    y: 30.0,
    w: 120.0,
    h: 100.0,
};

const ON_THE_ITEMS_BOTTOM_EDGE: Point = pt(50.0, 20.0);

#[test]
fn a_vertical_crossing_heads_down_to_the_menus_top_edge() {
    use ui_behaviors::Orientation::Vertical;
    let apex = ON_THE_ITEMS_BOTTOM_EDGE;
    let start = || SafeArea::start_along(apex, Vertical);
    let halfway_down = (apex.y + BELOW.y) / 2.0;
    let padded_left = BELOW.x - EDGE_PAD;
    let padded_right = BELOW.x + BELOW.w + EDGE_PAD;
    let (left_side, right_side) = ((apex.x + padded_left) / 2.0, (apex.x + padded_right) / 2.0);
    let cases = [
        ("straight down", pt(apex.x, halfway_down), Verdict::Holds),
        (
            "down and right, inside",
            pt(right_side - 1.0, halfway_down),
            Verdict::Holds,
        ),
        (
            "down and right, past the side",
            pt(right_side + 1.0, halfway_down),
            Verdict::Left,
        ),
        (
            "down and left, inside",
            pt(left_side + 1.0, halfway_down),
            Verdict::Holds,
        ),
        (
            "sideways along the bar",
            pt(150.0, apex.y + 1.0),
            Verdict::Left,
        ),
        (
            "into the menu",
            pt(apex.x + 10.0, BELOW.y + 10.0),
            Verdict::Arrived,
        ),
        (
            "up, away from the menu",
            pt(apex.x, apex.y - 10.0),
            Verdict::Left,
        ),
    ];
    for (what, p, verdict) in cases {
        assert_eq!(start().track(p, BELOW, 1.0, REST), verdict, "{what}");
    }
}

#[test]
fn a_vertical_crossing_that_backs_off_up_is_left() {
    let mut area = SafeArea::start_along(
        ON_THE_ITEMS_BOTTOM_EDGE,
        ui_behaviors::Orientation::Vertical,
    );
    assert_eq!(area.track(pt(52.0, 26.0), BELOW, 1.0, REST), Verdict::Holds);
    assert_eq!(area.rests_at(), Some(1.0 + REST));
    let within_the_slack = 26.0 - PROGRESS_SLACK;
    assert_eq!(
        area.track(pt(52.0, within_the_slack), BELOW, 1.1, REST),
        Verdict::Holds
    );
    assert_eq!(
        area.track(
            pt(52.0, within_the_slack - PROGRESS_SLACK - 0.5),
            BELOW,
            1.2,
            REST
        ),
        Verdict::Left,
        "half a point more than the slack farther from the top edge than the last move"
    );
}

#[test]
fn a_horizontal_crossing_along_the_x_axis_is_the_submenu_crossing() {
    let start = pt(10.0, 50.0);
    let menu = Rect {
        x: 100.0,
        y: 0.0,
        w: 50.0,
        h: 100.0,
    };
    for p in [pt(30.0, 50.0), pt(30.0, 150.0), pt(120.0, 50.0)] {
        assert_eq!(
            SafeArea::start_along(start, ui_behaviors::Orientation::Horizontal)
                .track(p, menu, 1.0, REST),
            SafeArea::start(start).track(p, menu, 1.0, REST),
            "{p:?}"
        );
    }
}
