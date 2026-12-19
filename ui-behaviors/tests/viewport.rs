//! vercel's `viewport-pan.test.ts` and the `createViewport` tests of `canvas-blocks.test.ts`, by
//! their names, through the viewport's public API. Their pointer and wheel tests belong to a
//! host. Vercel's `{ x, y }` is the canvas's offset in the pane, which `offset` reads here.

use ui_behaviors::viewport::{Limits, Padding};
use ui_behaviors::{KeyName, KeyPress, Mods, Point, Rect, Viewport};

/// vercel's surface: 400 by 300.
const PANE: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);
const NONE: Padding = Padding::all(0.0);

/// A viewport with the canvas's origin drawn at `x`, `y` in the pane, as vercel's `setViewport`.
fn at(x: f64, y: f64, zoom: f64) -> Viewport {
    let mut view = Viewport::default();
    view.set(Point::new(-x / zoom, -y / zoom), zoom);
    assert_eq!((offset(&view), view.zoom()), ((x, y), zoom));
    view
}

/// Where the pane draws the canvas's origin, as vercel's `x` and `y`.
fn offset(view: &Viewport) -> (f64, f64) {
    let at = view.to_pane(Point::default());
    (at.x, at.y)
}

fn press(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn key(view: &mut Viewport, text: &str) -> bool {
    view.on_key(&press(KeyName::Text(text), Mods::NONE), PANE)
}

fn assert_near(observed: Point, expected: Point, what: &str) {
    assert!(
        observed.distance(expected) < 1e-6,
        "{what}: {observed:?} vs {expected:?}"
    );
}

#[test]
fn converts_screen_points_to_canvas_points_and_back() {
    let view = at(50.0, 20.0, 2.0);
    assert_eq!(
        view.to_canvas(Point::new(150.0, 120.0)),
        Point::new(50.0, 50.0)
    );
    assert_eq!(
        view.to_pane(Point::new(50.0, 50.0)),
        Point::new(150.0, 120.0)
    );
    // Left -25, top -10, right 175, bottom 140.
    assert_eq!(view.visible(PANE), Rect::new(-25.0, -10.0, 200.0, 150.0));
    // The part of the pane right of a sidebar 100 points wide.
    let beside = Rect::new(100.0, 0.0, 300.0, 300.0);
    assert_eq!(view.visible(beside), Rect::new(25.0, -10.0, 150.0, 150.0));
}

#[test]
fn zooms_around_a_point_keeping_the_canvas_under_it_still_within_bounds() {
    let pointer = Point::new(100.0, 100.0);
    let mut view = at(-30.0, 10.0, 1.0);
    let before = view.to_canvas(pointer);
    assert!(view.zoom_to(2.0, pointer));
    assert_eq!(view.zoom(), 2.0);
    assert_eq!(view.to_canvas(pointer), before);
    assert!(view.zoom_to(100.0, pointer));
    assert_eq!(view.zoom(), 4.0);
    assert!(view.zoom_to(-1.0, pointer));
    assert_eq!(view.zoom(), 0.1);
}

#[test]
fn zooming_past_a_limit_moves_nothing() {
    let mut view = at(17.3, 9.1, 4.0);
    let before = view;
    assert!(!view.zoom_to(5.0, Point::new(123.4, 56.7)));
    assert!(!view.zoom_to(4.0, Point::new(123.4, 56.7)));
    assert_eq!(view, before);
}

#[test]
fn a_pan_moves_the_canvas_by_pane_points_at_any_zoom() {
    let mut view = at(0.0, 0.0, 2.0);
    assert!(view.pan_by(30.0, -10.0));
    assert_eq!((offset(&view), view.zoom()), ((30.0, -10.0), 2.0));
    assert_eq!(view.origin(), Point::new(-15.0, 5.0));
    assert!(!view.pan_by(0.0, 0.0));
}

#[test]
fn fit_centers_a_box_in_the_room_a_padding_per_side_leaves() {
    let mut view = Viewport::default();
    // The sides left out count as none.
    let padding = Padding {
        bottom: 100.0,
        ..Padding::default()
    };
    assert!(view.fit(Rect::new(0.0, 0.0, 200.0, 100.0), PANE, padding, 4.0));
    assert_eq!((offset(&view), view.zoom()), ((0.0, 0.0), 2.0));
}

#[test]
fn fit_with_one_padding_number_keeps_that_much_clear_on_every_side() {
    let mut view = Viewport::default();
    let content = Rect::new(0.0, 0.0, 300.0, 200.0);
    assert!(view.fit(content, PANE, Padding::all(50.0), 1.0));
    assert_eq!((offset(&view), view.zoom()), ((50.0, 50.0), 1.0));
}

#[test]
fn fits_a_box_by_its_tighter_side_and_no_further_in_than_the_maximum() {
    let mut view = Viewport::default();
    assert!(view.fit(Rect::new(0.0, 0.0, 800.0, 600.0), PANE, NONE, 1.0));
    assert_eq!((offset(&view), view.zoom()), ((0.0, 0.0), 0.5));
    // 400 over 100 would fit at 4, and 300 over 200 only at 1.5.
    assert!(view.fit(Rect::new(1000.0, 500.0, 100.0, 200.0), PANE, NONE, 4.0));
    assert_eq!(view.zoom(), 1.5);
    assert_near(
        view.to_pane(Point::new(1050.0, 600.0)),
        Point::new(200.0, 150.0),
        "the content's center",
    );
    assert!(view.fit(Rect::new(1000.0, 500.0, 100.0, 200.0), PANE, NONE, 1.0));
    assert_eq!(view.zoom(), 1.0);
}

#[test]
fn fit_shows_the_center_of_content_too_large_or_too_small_to_fit() {
    let mut view = Viewport::default();
    let vast = Rect::new(0.0, 0.0, 100_000.0, 100_000.0);
    assert!(view.fit(vast, PANE, Padding::FIT, 1.0));
    assert_eq!(view.zoom(), 0.1);
    let middle = Point::new(200.0, 150.0);
    assert_near(view.to_canvas(middle), vast.center(), "vast");
    // A point counts as 1 by 1, and the greatest zoom stops it.
    assert!(view.fit(Rect::new(70.0, 80.0, 0.0, 0.0), PANE, Padding::FIT, 10.0));
    assert_eq!(view.zoom(), 4.0);
    assert_near(view.to_canvas(middle), Point::new(70.5, 80.5), "a point");
}

#[test]
fn reveal_keeps_a_box_clear_of_a_padded_side() {
    let mut view = Viewport::default();
    let padding = Padding {
        bottom: 60.0,
        ..Padding::default()
    };
    assert!(view.reveal(Rect::new(0.0, 260.0, 40.0, 30.0), PANE, padding));
    assert_eq!((offset(&view), view.zoom()), ((0.0, -50.0), 1.0));
}

#[test]
fn reveals_a_box_with_the_least_pan() {
    let cases = [
        (
            "off the right",
            Rect::new(450.0, 10.0, 50.0, 30.0),
            (-100.0, 0.0),
        ),
        (
            "off the left",
            Rect::new(-80.0, 10.0, 50.0, 30.0),
            (80.0, 0.0),
        ),
        ("above", Rect::new(10.0, -25.0, 50.0, 30.0), (0.0, 25.0)),
        ("below", Rect::new(10.0, 290.0, 50.0, 30.0), (0.0, -20.0)),
        (
            "off a corner",
            Rect::new(-5.0, 290.0, 50.0, 30.0),
            (5.0, -20.0),
        ),
        (
            "wider than the pane",
            Rect::new(500.0, 0.0, 600.0, 30.0),
            (-600.0, 0.0),
        ),
    ];
    for (what, item, moved) in cases {
        let mut view = Viewport::default();
        assert!(view.reveal(item, PANE, NONE), "{what}");
        assert_eq!((offset(&view), view.zoom()), (moved, 1.0), "{what}");
        assert!(!view.reveal(item, PANE, NONE), "{what}: in view now");
    }
}

#[test]
fn reveal_keeps_its_padding_in_pane_points_at_any_zoom() {
    for zoom in [0.5, 2.0, 4.0] {
        let mut view = at(0.0, 0.0, zoom);
        let item = Rect::new(3000.0, -3000.0, 10.0, 10.0);
        assert!(view.reveal(item, PANE, Padding::REVEAL), "zoom {zoom}");
        let corner = view.to_pane(Point::new(item.right(), item.y));
        assert_near(corner, Point::new(376.0, 24.0), &format!("zoom {zoom}"));
        assert_eq!(view.zoom(), zoom);
    }
}

#[test]
fn plus_minus_and_0_zoom_from_the_keyboard() {
    let mut view = Viewport::default();
    let middle = Point::new(200.0, 150.0);
    let before = view.to_canvas(middle);
    for (text, zoom) in [
        ("+", 1.25),
        ("=", 1.5625),
        ("0", 1.0),
        ("-", 0.8),
        ("_", 0.64),
    ] {
        assert!(key(&mut view, text), "{text}");
        assert!(
            (view.zoom() - zoom).abs() < 1e-12,
            "{text}: {}",
            view.zoom()
        );
        assert_near(view.to_canvas(middle), before, text);
    }
    let left = view;
    assert!(!key(&mut view, "a"));
    assert!(!key(&mut view, "1"));
    assert!(!view.on_key(&press(KeyName::Left, Mods::NONE), PANE));
    assert_eq!(view, left);
}

#[test]
fn a_zoom_key_at_a_limit_is_still_the_viewports() {
    let mut view = at(5.0, 5.0, 4.0);
    let before = view;
    assert!(key(&mut view, "+"));
    assert_eq!(view, before);
}

#[test]
fn a_zoom_key_with_a_modifier_other_than_shift_goes_on_to_the_host() {
    let mut view = Viewport::default();
    let before = view;
    let held = [
        (
            "Alt",
            Mods {
                alt: true,
                ..Mods::NONE
            },
        ),
        (
            "the primary",
            Mods {
                primary: true,
                ..Mods::NONE
            },
        ),
        (
            "the secondary",
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ),
    ];
    for (what, mods) in held {
        assert!(
            !view.on_key(&press(KeyName::Text("+"), mods), PANE),
            "{what}"
        );
        assert_eq!(view, before, "{what}");
    }
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(view.on_key(&press(KeyName::Text("+"), shift), PANE));
    assert_eq!(view.zoom(), 1.25);
}

#[test]
fn the_app_goes_back_to_a_place_it_kept() {
    let mut view = Viewport::default();
    assert!(view.set(Point::new(-40.0, 12.5), 1.5));
    assert_eq!((view.origin(), view.zoom()), (Point::new(-40.0, 12.5), 1.5));
    assert!(!view.set(Point::new(-40.0, 12.5), 1.5));
    assert!(view.set(Point::new(-40.0, 12.5), 9.0));
    assert_eq!(view.zoom(), 4.0);
}

#[test]
fn the_app_sets_how_far_it_zooms() {
    let mut view = Viewport::new(Limits { min: 2.0, max: 8.0 });
    assert_eq!(view.zoom(), 2.0, "100% is out of reach, so the nearest");
    assert!(view.zoom_to(20.0, Point::default()));
    assert_eq!(view.zoom(), 8.0);
    for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        let view = Viewport::new(Limits { min: bad, max: bad });
        assert_eq!(view.limits(), Limits { min: 0.1, max: 4.0 }, "{bad}");
    }
    assert_eq!(Viewport::new(Limits { min: 3.0, max: 2.0 }).zoom(), 2.0);
}

#[test]
fn what_is_not_finite_changes_nothing() {
    let start = at(12.0, 34.0, 2.0);
    let item = Rect::new(900.0, 900.0, 10.0, 10.0);
    let origin = Point::default();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let rect = Rect::new(0.0, bad, 10.0, 10.0);
        let wide = Rect::new(0.0, 0.0, bad, 10.0);
        let padding = Padding {
            left: bad,
            ..Padding::default()
        };
        type Change<'a> = (&'a str, Box<dyn Fn(&mut Viewport) -> bool + 'a>);
        let changes: [Change<'_>; 13] = [
            (
                "set, the place",
                Box::new(|v| v.set(Point::new(bad, 0.0), 1.0)),
            ),
            ("set, the zoom", Box::new(|v| v.set(origin, bad))),
            ("pan_by, x", Box::new(|v| v.pan_by(bad, 1.0))),
            ("pan_by, y", Box::new(|v| v.pan_by(1.0, bad))),
            ("zoom_to, the zoom", Box::new(|v| v.zoom_to(bad, origin))),
            (
                "zoom_to, the point",
                Box::new(|v| v.zoom_to(1.0, Point::new(bad, 0.0))),
            ),
            (
                "fit, the content",
                Box::new(|v| v.fit(rect, PANE, NONE, 1.0)),
            ),
            ("fit, the pane", Box::new(|v| v.fit(item, wide, NONE, 1.0))),
            (
                "fit, the padding",
                Box::new(|v| v.fit(item, PANE, padding, 1.0)),
            ),
            (
                "fit, the maximum",
                Box::new(|v| v.fit(item, PANE, NONE, bad)),
            ),
            ("reveal, the item", Box::new(|v| v.reveal(wide, PANE, NONE))),
            ("reveal, the pane", Box::new(|v| v.reveal(item, rect, NONE))),
            (
                "reveal, the padding",
                Box::new(|v| v.reveal(item, PANE, padding)),
            ),
        ];
        for (what, change) in changes {
            let mut view = start;
            assert!(!change(&mut view), "{what}: {bad}");
            assert_eq!(view, start, "{what}: {bad}");
        }
        let mut view = start;
        assert!(view.on_key(&press(KeyName::Text("+"), Mods::NONE), rect));
        assert_eq!(view, start, "a zoom key: {bad}");
    }
    // Finite numbers whose sum isn't.
    let mut far = Viewport::default();
    assert!(far.set(Point::new(f64::MAX, 0.0), 0.1));
    let before = far;
    assert!(!far.pan_by(-f64::MAX, 0.0));
    assert_eq!(far, before);
}

#[test]
fn a_pane_without_room_or_a_rect_of_negative_size_changes_nothing() {
    let start = at(12.0, 34.0, 2.0);
    let item = Rect::new(900.0, 900.0, 10.0, 10.0);
    let negative = Rect::new(900.0, 900.0, -10.0, 10.0);
    let cases = [
        ("a pane not laid out", item, Rect::default()),
        (
            "a pane without height",
            item,
            Rect::new(0.0, 0.0, 400.0, 0.0),
        ),
        ("a negative width", negative, PANE),
    ];
    for (what, item, pane) in cases {
        let mut view = start;
        assert!(!view.fit(item, pane, Padding::FIT, 1.0), "fit: {what}");
        assert!(!view.reveal(item, pane, Padding::REVEAL), "reveal: {what}");
        assert_eq!(view, start, "{what}");
    }
}

#[test]
fn a_padding_larger_than_the_pane_still_shows_the_middle() {
    let item = Rect::new(900.0, 900.0, 10.0, 10.0);
    let mut view = Viewport::default();
    assert!(view.reveal(item, PANE, Padding::all(500.0)));
    assert_near(
        view.to_pane(item.center()),
        Point::new(200.0, 150.0),
        "the item's middle",
    );
}

/// xorshift64*, for inputs that repeat from run to run.
struct Xorshift(u64);

impl Xorshift {
    fn within(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        low + (high - low) * (bits as f64 / (1u64 << 53) as f64)
    }

    fn point(&mut self, reach: f64) -> Point {
        Point::new(self.within(-reach, reach), self.within(-reach, reach))
    }

    fn view(&mut self) -> Viewport {
        let mut view = Viewport::default();
        view.set(self.point(1e5), self.within(0.1, 4.0));
        view
    }
}

#[test]
fn a_point_goes_to_the_canvas_and_back_to_the_same_place() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2000 {
        let (view, p) = (random.view(), random.point(2000.0));
        assert_near(view.to_pane(view.to_canvas(p)), p, &format!("{view:?}"));
    }
}

#[test]
fn a_zoom_keeps_its_point_in_place_from_any_view() {
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    for _ in 0..2000 {
        let (before, keep) = (random.view(), random.point(2000.0));
        let mut view = before;
        // Past both limits too.
        let zoom = random.within(0.01, 8.0);
        assert!(view.zoom_to(zoom, keep));
        assert_eq!(view.zoom(), zoom.clamp(0.1, 4.0));
        assert_near(
            view.to_canvas(keep),
            before.to_canvas(keep),
            &format!("{before:?}"),
        );
    }
}

#[test]
fn a_revealed_box_that_fits_is_inside_the_padding_from_any_view() {
    let mut random = Xorshift(0xd1b5_4a32_d192_ed03);
    let room = Rect::new(24.0, 24.0, 352.0, 252.0);
    for _ in 0..2000 {
        let mut view = random.view();
        let at = random.point(1e5);
        let (w, h) = (
            random.within(0.0, room.w / view.zoom()),
            random.within(0.0, room.h / view.zoom()),
        );
        let item = Rect::new(at.x, at.y, w, h);
        view.reveal(item, PANE, Padding::REVEAL);
        let low = view.to_pane(at);
        let high = view.to_pane(Point::new(item.right(), item.bottom()));
        assert!(
            low.x > room.x - 1e-6
                && low.y > room.y - 1e-6
                && high.x < room.right() + 1e-6
                && high.y < room.bottom() + 1e-6,
            "{item:?} in {view:?}"
        );
    }
}
