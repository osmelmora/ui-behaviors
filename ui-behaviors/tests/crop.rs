use ui_behaviors::crop::{Crop, CropLimits, Cropping, Turn};
use ui_behaviors::resize::{Handle, Limits, Options, Resizable, Size};
use ui_behaviors::{Item, KeyName, KeyPress, Mods, Orientation, Rect, Resize};

const FREE: CropLimits = CropLimits {
    aspect: None,
    min: Size::new(1.0, 1.0),
    max_zoom: 10.0,
};

fn ratio(aspect: f64) -> CropLimits {
    CropLimits {
        aspect: Some(aspect),
        ..FREE
    }
}

fn cropping(w: f64, h: f64, limits: CropLimits) -> Cropping {
    Cropping::new(Size::new(w, h), limits).unwrap_or_else(|| panic!("{w} by {h}"))
}

fn upright(x: f64, y: f64, w: f64, h: f64) -> Crop {
    Crop {
        rect: Rect::new(x, y, w, h),
        turn: Turn::None,
        flip_x: false,
        flip_y: false,
    }
}

#[test]
fn a_photo_counts_whole_pixels_and_needs_one_on_each_side() {
    assert_eq!(
        cropping(400.7, 300.0, FREE).photo(),
        Size::new(400.0, 300.0)
    );
    assert_eq!(cropping(1.0, 1.0, FREE).photo(), Size::new(1.0, 1.0));
    for (w, h) in [
        (0.5, 300.0),
        (400.0, 0.0),
        (-3.0, 300.0),
        (f64::NAN, 300.0),
        (400.0, f64::INFINITY),
    ] {
        assert_eq!(Cropping::new(Size::new(w, h), FREE), None, "{w} by {h}");
    }
}

#[test]
fn limits_that_make_no_sense_count_as_the_defaults_or_the_least() {
    // A zoom of at most 1 keeps a free crop at the whole photo.
    for max_zoom in [0.5, 0.0, f64::NAN] {
        let c = cropping(400.0, 300.0, CropLimits { max_zoom, ..FREE });
        assert_eq!(
            c.start().rect,
            Rect::new(0.0, 0.0, 400.0, 300.0),
            "{max_zoom}"
        );
    }
    // An aspect that isn't finite and above 0 is none: the free crop starts at 320 by 240.
    for aspect in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let c = cropping(400.0, 300.0, ratio(aspect));
        assert_eq!(
            c.start().rect,
            Rect::new(40.0, 30.0, 320.0, 240.0),
            "{aspect}"
        );
    }
    // A least size under a pixel is a pixel.
    let tiny = CropLimits {
        min: Size::new(-5.0, f64::NAN),
        max_zoom: f64::INFINITY,
        ..FREE
    };
    let c = cropping(400.0, 300.0, tiny);
    let limited = c.limited(upright(10.0, 10.0, 0.2, 0.2));
    assert_eq!(limited.rect, Rect::new(10.0, 10.0, 1.0, 1.0));
}

#[test]
fn a_photo_starts_with_four_fifths_of_the_largest_crop_in_the_middle() {
    assert_eq!(
        cropping(400.0, 300.0, FREE).start(),
        upright(40.0, 30.0, 320.0, 240.0)
    );
    assert_eq!(
        cropping(400.0, 300.0, ratio(1.0)).start().rect,
        Rect::new(80.0, 30.0, 240.0, 240.0)
    );
    // More where the least size asks for more: 380 wide, so 285 high, and 7.5 rounds up.
    let wide = CropLimits {
        min: Size::new(380.0, 1.0),
        ..FREE
    };
    assert_eq!(
        cropping(400.0, 300.0, wide).start().rect,
        Rect::new(10.0, 8.0, 380.0, 285.0)
    );
    // A least size larger than the photo is the largest square.
    let huge = CropLimits {
        min: Size::new(500.0, 500.0),
        ..ratio(1.0)
    };
    assert_eq!(
        cropping(400.0, 300.0, huge).start().rect,
        Rect::new(50.0, 0.0, 300.0, 300.0)
    );
    // 3225.6 by 1814.4 at 403.2, 604.8, in whole pixels, and kept as it is.
    let c = cropping(4032.0, 3024.0, ratio(16.0 / 9.0));
    let start = c.start();
    assert_eq!(start.rect, Rect::new(403.0, 605.0, 3226.0, 1814.0));
    assert_eq!(c.limited(start), start);
}

#[test]
fn zoom_shrinks_the_crop_about_its_middle_between_1_and_the_most() {
    let c = cropping(
        400.0,
        300.0,
        CropLimits {
            max_zoom: 3.0,
            ..ratio(1.0)
        },
    );
    let start = c.start();
    assert_eq!(c.zoom(start), 1.25);
    let two = c.zoomed(start, 2.0);
    assert_eq!(two, upright(125.0, 75.0, 150.0, 150.0));
    assert_eq!(c.zoom(two), 2.0);
    let most = c.zoomed(two, 8.0);
    assert_eq!(most.rect, Rect::new(150.0, 100.0, 100.0, 100.0));
    assert_eq!(c.zoom(most), 3.0);
    let out = c.zoomed(most, 2.5);
    assert_eq!(out.rect, Rect::new(140.0, 90.0, 120.0, 120.0));
    assert_eq!(c.zoom(out), 2.5);
    let least = c.zoomed(out, 0.5);
    assert_eq!(least.rect, Rect::new(50.0, 0.0, 300.0, 300.0));
    assert_eq!(c.zoom(least), 1.0);
    assert_eq!(c.zoomed(two, f64::NAN), two);
    assert_eq!(c.zoomed(two, f64::INFINITY), most);
    assert_eq!(c.zoomed(two, f64::NEG_INFINITY), least);
}

#[test]
fn a_free_crop_zooms_only_as_far_as_its_least_width_and_height() {
    // At most twice: at least 200 wide and 150 high. A square reaches 200 at a zoom of 1.5.
    let c = cropping(
        400.0,
        300.0,
        CropLimits {
            max_zoom: 2.0,
            ..FREE
        },
    );
    let square = upright(50.0, 0.0, 300.0, 300.0);
    assert_eq!(c.limited(square), square);
    let zoomed = c.zoomed(square, 2.0);
    assert_eq!(zoomed.rect, Rect::new(100.0, 50.0, 200.0, 200.0));
    assert_eq!(c.zoom(zoomed), 1.5);
    // A crop of the photo's shape reaches the most zoom.
    let start = c.start();
    assert_eq!(
        c.zoomed(start, 9.0).rect,
        Rect::new(100.0, 75.0, 200.0, 150.0)
    );
}

#[test]
fn a_quarter_turn_turns_the_crop_with_the_photo_and_swaps_the_flips() {
    let c = cropping(400.0, 300.0, FREE);
    let crop = Crop {
        flip_x: true,
        ..upright(0.0, 0.0, 100.0, 50.0)
    };
    let turned = c.turned(crop, true);
    assert_eq!(
        turned,
        Crop {
            rect: Rect::new(250.0, 0.0, 50.0, 100.0),
            turn: Turn::Quarter,
            flip_x: false,
            flip_y: true,
        }
    );
    assert_eq!(c.turned(turned, false), crop);
    let back = c.turned(crop, false);
    assert_eq!(back.turn, Turn::ThreeQuarters);
    assert_eq!(back.rect, Rect::new(0.0, 300.0, 50.0, 100.0));
    let turns: Vec<Turn> = (0..4)
        .scan(crop, |at, _| {
            *at = c.turned(*at, true);
            Some(at.turn)
        })
        .collect();
    assert_eq!(
        turns,
        [Turn::Quarter, Turn::Half, Turn::ThreeQuarters, Turn::None]
    );
}

#[test]
fn a_turn_keeps_the_least_size_where_the_least_width_and_height_differ() {
    // At least 120 wide and 30 high. Turned, the crop is 50 wide, so it grows about its middle,
    // at 175, 160.
    let c = cropping(
        400.0,
        300.0,
        CropLimits {
            min: Size::new(120.0, 30.0),
            ..FREE
        },
    );
    let crop = upright(100.0, 100.0, 120.0, 50.0);
    let turned = c.turned(crop, true);
    assert_eq!(turned.rect, Rect::new(115.0, 100.0, 120.0, 120.0));
}

#[test]
fn at_a_fixed_ratio_a_turn_keeps_the_zoom_and_four_turns_give_back_the_crop() {
    let c = cropping(400.0, 300.0, ratio(4.0 / 3.0));
    let crop = c.zoomed(c.start(), 2.0);
    assert_eq!(crop.rect, Rect::new(100.0, 75.0, 200.0, 150.0));
    let once = c.turned(crop, true);
    // 150 by 112.5 about the turned crop's middle, at 150, 200: so 75 and 143.75.
    assert_eq!(once.rect, Rect::new(75.0, 144.0, 150.0, 113.0));
    assert_eq!(c.zoom(once), 2.0);
    let mut at = once;
    for _ in 0..3 {
        at = c.turned(at, true);
    }
    assert_eq!(at, crop);
    // The least size caps the zoom of the turned photo: 100 wide is a zoom of 3 there.
    let least = cropping(
        400.0,
        300.0,
        CropLimits {
            min: Size::new(100.0, 1.0),
            ..ratio(4.0 / 3.0)
        },
    );
    let four = least.zoomed(least.start(), 4.0);
    assert_eq!((four.rect.w, four.rect.h), (100.0, 75.0));
    let turned = least.turned(four, true);
    assert_eq!((turned.rect.w, turned.rect.h), (100.0, 75.0));
    assert_eq!(least.zoom(turned), 3.0);
}

#[test]
fn a_flip_mirrors_the_crop_across_the_photo() {
    let c = cropping(400.0, 300.0, FREE);
    let crop = upright(10.0, 20.0, 100.0, 50.0);
    let across = c.flipped(crop, Orientation::Horizontal);
    assert_eq!(
        across,
        Crop {
            flip_x: true,
            ..upright(290.0, 20.0, 100.0, 50.0)
        }
    );
    let both = c.flipped(across, Orientation::Vertical);
    assert_eq!(
        both,
        Crop {
            flip_x: true,
            flip_y: true,
            ..upright(290.0, 230.0, 100.0, 50.0)
        }
    );
    // Mirrored on the turned photo, which shows 300 wide.
    let turned = c.turned(crop, true);
    assert_eq!(
        c.flipped(turned, Orientation::Horizontal).rect,
        Rect::new(20.0, 10.0, 50.0, 100.0)
    );
}

#[test]
fn limited_keeps_a_crop_inside_the_photo_at_the_ratio_and_the_least_size() {
    let square = cropping(
        800.0,
        600.0,
        CropLimits {
            min: Size::new(100.0, 100.0),
            ..ratio(1.0)
        },
    );
    // 20 high gives 20 wide, which grows to 100 about its middle, at 900, -40, and moves inside.
    let limited = square.limited(upright(700.0, -50.0, 400.0, 20.0));
    assert_eq!(limited.rect, Rect::new(700.0, 0.0, 100.0, 100.0));
    // The square inside 400 by 200, about its middle.
    let limited = square.limited(upright(0.0, 0.0, 400.0, 200.0));
    assert_eq!(limited.rect, Rect::new(100.0, 0.0, 200.0, 200.0));
    let fine = upright(100.0, 100.0, 200.0, 200.0);
    assert_eq!(square.limited(fine), fine);
    // 337 by 168.5, so 169 high, moved up inside the photo.
    let wide = cropping(800.0, 600.0, ratio(2.0));
    let limited = wide.limited(upright(0.0, 600.0, 337.0, 200.0));
    assert_eq!(limited.rect, Rect::new(0.0, 431.0, 337.0, 169.0));
    let free = cropping(800.0, 600.0, FREE);
    let limited = free.limited(upright(1000.0, 0.0, 200.5, 100.0));
    assert_eq!(limited.rect, Rect::new(599.0, 0.0, 201.0, 100.0));
    // A least size rounds up to whole pixels: 100.4 is 101, so 100 grows about its middle.
    let least = cropping(
        800.0,
        600.0,
        CropLimits {
            min: Size::new(100.4, 50.0),
            ..FREE
        },
    );
    let wide_enough = upright(10.0, 10.0, 101.0, 60.0);
    assert_eq!(least.limited(wide_enough), wide_enough);
    let under = upright(10.0, 10.0, 100.0, 60.0);
    assert_eq!(
        least.limited(under).rect,
        Rect::new(10.0, 10.0, 101.0, 60.0)
    );
    let under = upright(10.0, 10.0, 99.0, 60.0);
    assert_eq!(least.limited(under).rect, Rect::new(9.0, 10.0, 101.0, 60.0));
}

#[test]
fn a_crop_at_the_ratio_rounded_to_whole_pixels_stays_and_one_further_off_changes() {
    let c = cropping(4032.0, 3024.0, ratio(16.0 / 9.0));
    // 1600 by 900 is at the ratio, and a pixel either way is too: 1599.5 by 899.72 rounds to
    // 1599 by 900. 1600 by 901 is not, as no size at the ratio rounds to it.
    for kept in [(1600.0, 900.0), (1601.0, 900.0), (1599.0, 900.0)] {
        let crop = upright(0.0, 0.0, kept.0, kept.1);
        assert_eq!(c.limited(crop), crop, "{kept:?}");
    }
    assert_ne!(c.limited(upright(0.0, 0.0, 1600.0, 901.0)).rect.h, 901.0);
    let limited = c.limited(upright(0.0, 0.0, 1602.0, 900.0));
    assert_eq!(limited.rect, Rect::new(1.0, 0.0, 1600.0, 900.0));
}

#[test]
fn a_new_ratio_fits_the_crop_inside_itself_about_its_middle() {
    let start = cropping(400.0, 300.0, FREE).start();
    let square = cropping(400.0, 300.0, ratio(1.0));
    assert_eq!(
        square.limited(start).rect,
        Rect::new(80.0, 30.0, 240.0, 240.0)
    );
}

#[test]
fn a_crop_that_isnt_finite_is_the_crop_the_photo_starts_with_at_its_turn() {
    let c = cropping(400.0, 300.0, FREE);
    let broken = Crop {
        turn: Turn::Quarter,
        flip_y: true,
        ..upright(f64::NAN, 0.0, 10.0, 10.0)
    };
    let limited = c.limited(broken);
    assert_eq!(
        limited,
        Crop {
            rect: Rect::new(30.0, 40.0, 240.0, 320.0),
            ..broken
        }
    );
    let endless = upright(0.0, 0.0, f64::INFINITY, 10.0);
    assert_eq!(c.limited(endless), c.start());
    assert_eq!(c.zoom(endless), 1.25);
}

#[test]
fn a_view_draws_the_photo_as_large_as_fits_and_the_crop_on_it() {
    let c = cropping(400.0, 200.0, FREE);
    let view = c
        .view(upright(100.0, 0.0, 200.0, 200.0), Size::new(400.0, 400.0))
        .unwrap();
    assert_eq!(view.scale, 1.0);
    assert_eq!(view.photo, Rect::new(0.0, 100.0, 400.0, 200.0));
    assert_eq!(view.crop, Rect::new(100.0, 100.0, 200.0, 200.0));
    assert_eq!(view.step, 1.0);
    // Turned, the photo shows 200 wide and 400 high.
    let turned = c.turned(upright(100.0, 0.0, 200.0, 200.0), true);
    let view = c.view(turned, Size::new(400.0, 400.0)).unwrap();
    assert_eq!(view.photo, Rect::new(100.0, 0.0, 200.0, 400.0));
    assert_eq!(view.crop, Rect::new(100.0, 100.0, 200.0, 200.0));
    for viewport in [
        (0.0, 100.0),
        (f64::NAN, 100.0),
        (100.0, f64::INFINITY),
        (-5.0, 5.0),
    ] {
        let viewport = Size::new(viewport.0, viewport.1);
        assert_eq!(c.view(c.start(), viewport), None, "{viewport:?}");
    }
}

#[test]
fn a_step_is_a_point_on_screen_rounded_to_whole_pixels_and_the_photo_sits_on_its_grid() {
    // A tenth: a point is 10 pixels.
    let large = cropping(4000.0, 3000.0, FREE);
    let tenth = large.view(large.start(), Size::new(400.0, 400.0)).unwrap();
    assert_eq!((tenth.scale, tenth.step), (0.1, 1.0));
    assert_eq!(tenth.photo, Rect::new(0.0, 50.0, 400.0, 300.0));
    // Twice: a pixel is 2 points, and the step one pixel.
    let small = cropping(100.0, 50.0, FREE);
    let twice = small.view(small.start(), Size::new(200.0, 200.0)).unwrap();
    assert_eq!((twice.scale, twice.step), (2.0, 2.0));
    assert_eq!(twice.photo, Rect::new(0.0, 50.0, 200.0, 100.0));
    // 0.3: a point is 3.33 pixels, so the step is 3 pixels, 0.9 points.
    let big = cropping(1000.0, 1000.0, FREE);
    let third = big.view(big.start(), Size::new(300.0, 300.0)).unwrap();
    assert!((third.step - 0.9).abs() < 1e-12, "{}", third.step);
    // 99 points to spare, so 49.5 on the left, which the grid takes to 50.
    let odd = cropping(101.0, 100.0, FREE);
    let off = odd.view(odd.start(), Size::new(200.0, 100.0)).unwrap();
    assert_eq!(off.photo, Rect::new(50.0, 0.0, 101.0, 100.0));
}

#[test]
fn a_views_limits_and_pixels_are_the_crops_in_points() {
    let c = cropping(
        400.0,
        300.0,
        CropLimits {
            max_zoom: 3.0,
            ..ratio(1.0)
        },
    );
    let crop = c.start();
    let view = c.view(crop, Size::new(200.0, 150.0)).unwrap();
    assert_eq!(view.scale, 0.5);
    assert_eq!(view.crop, Rect::new(40.0, 15.0, 120.0, 120.0));
    assert_eq!(
        view.limits(),
        Limits {
            bounds: Some(Rect::new(0.0, 0.0, 200.0, 150.0)),
            // The least square is 100 pixels: the largest, 300, zoomed 3 times.
            min: Size::new(50.0, 50.0),
            max: None,
            aspect: Some(1.0),
        }
    );
    assert_eq!(view.to_pixels(view.crop), crop.rect);
    assert_eq!(
        view.to_pixels(Rect::new(41.0, 15.0, 121.0, 120.0)),
        Rect::new(82.0, 30.0, 242.0, 240.0)
    );
}

#[derive(Clone, Copy)]
struct Frame {
    rect: Rect,
    limits: Limits,
}

impl Item for Frame {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        "Crop"
    }
    fn label(&self) -> &str {
        "Crop"
    }
}

impl Resizable for Frame {
    fn rect(&self) -> Rect {
        self.rect
    }
    fn limits(&self) -> Limits {
        self.limits
    }
}

/// Presses `key` on `handle` of a resize that holds `crop` as the module's docs say, and returns
/// the crop the app then holds.
fn press(
    c: &Cropping,
    crop: Crop,
    viewport: Size,
    handle: Handle,
    key: KeyName<'static>,
    shift: bool,
) -> Crop {
    let view = c.view(crop, viewport).unwrap();
    let frames = vec![Frame {
        rect: view.crop,
        limits: view.limits(),
    }];
    let resize = Resize::new(Options {
        step: view.step,
        large_step: None,
    });
    let press = KeyPress {
        key,
        mods: Mods {
            shift,
            ..Mods::NONE
        },
        repeat: false,
        now: 0.0,
    };
    let out = resize.on_key(&frames, &"Crop", handle, &press);
    match out.commit {
        Some(commit) => c.limited(Crop {
            rect: view.to_pixels(commit.rect),
            ..crop
        }),
        None => crop,
    }
}

#[test]
fn a_resize_on_a_view_moves_the_crop_by_whole_pixels_both_ways() {
    // A tenth: an arrow moves 10 pixels, and ten with Shift, to the photo's edge.
    let c = cropping(4000.0, 3000.0, FREE);
    let viewport = Size::new(400.0, 400.0);
    let start = c.start();
    let right = press(&c, start, viewport, Handle::Move, KeyName::Right, false);
    assert_eq!(right.rect, Rect::new(410.0, 300.0, 3200.0, 2400.0));
    let mut at = right;
    for _ in 0..5 {
        at = press(&c, at, viewport, Handle::Move, KeyName::Right, true);
    }
    assert_eq!(at.rect, Rect::new(800.0, 300.0, 3200.0, 2400.0));
    let left = press(&c, at, viewport, Handle::Move, KeyName::Left, false);
    assert_eq!(left.rect.x, 790.0);
    let wider = press(&c, left, viewport, Handle::West, KeyName::Left, false);
    assert_eq!(wider.rect, Rect::new(780.0, 300.0, 3210.0, 2400.0));
    // Twice: an arrow moves a pixel, 2 points, either way.
    let small = cropping(100.0, 50.0, FREE);
    let viewport = Size::new(200.0, 200.0);
    let crop = upright(10.0, 10.0, 40.0, 20.0);
    let left = press(&small, crop, viewport, Handle::Move, KeyName::Left, false);
    assert_eq!(left.rect, Rect::new(9.0, 10.0, 40.0, 20.0));
    let back = press(&small, left, viewport, Handle::Move, KeyName::Right, false);
    assert_eq!(back, crop);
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

    fn whole(&mut self, low: f64, high: f64) -> f64 {
        self.within(low, high).floor()
    }

    fn coin(&mut self) -> bool {
        self.within(0.0, 1.0) < 0.5
    }

    fn turn(&mut self) -> Turn {
        [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarters][self.whole(0.0, 4.0) as usize]
    }
}

/// Whether `crop` keeps the rules, as the docs give them: whole pixels inside the photo as it
/// shows, at least a pixel on each side, a zoom of at most the most zoom, each side at least the
/// least size rounded up unless the crop is as large as the photo allows, and a size at the ratio
/// rounded to whole pixels.
fn kept(photo: Size, limits: CropLimits, crop: Crop) -> Result<(), String> {
    let shown = match crop.turn {
        Turn::Quarter | Turn::ThreeQuarters => Size::new(photo.h, photo.w),
        Turn::None | Turn::Half => photo,
    };
    let r = crop.rect;
    let whole = [r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0);
    let inside = r.x >= 0.0
        && r.y >= 0.0
        && r.w >= 1.0
        && r.h >= 1.0
        && r.x + r.w <= shown.w
        && r.y + r.h <= shown.h;
    let zoom = (shown.w / r.w).min(shown.h / r.h);
    let shallow = zoom <= limits.max_zoom.max(1.0) * (1.0 + 1e-12);
    let (min_w, min_h) = (limits.min.w.max(1.0).ceil(), limits.min.h.max(1.0).ceil());
    let large = match limits.aspect {
        None => {
            r.w >= min_w.max((shown.w / limits.max_zoom).ceil()).min(shown.w)
                && r.h >= min_h.max((shown.h / limits.max_zoom).ceil()).min(shown.h)
        }
        Some(_) => (r.w >= min_w && r.h >= min_h) || r.w == shown.w || r.h == shown.h,
    };
    let shaped = limits.aspect.is_none_or(|a| {
        // Some width that rounds half up to r.w has a height at the ratio that rounds to r.h.
        let low = |v: f64| if v <= 1.0 { 0.0 } else { v - 0.5 };
        low(r.w).max(low(r.h) * a) < (r.w + 0.5).min((r.h + 0.5) * a)
    });
    match (whole, inside, shallow, large, shaped) {
        (true, true, true, true, true) => Ok(()),
        _ => Err(format!(
            "{crop:?} on {photo:?} {limits:?}: whole {whole}, inside {inside}, zoom {zoom} \
             {shallow}, least {large}, at the ratio {shaped}"
        )),
    }
}

#[test]
fn every_crop_a_cropping_gives_keeps_the_limits_and_limited_keeps_it() {
    let mut rng = Xorshift(0x9e37_79b9_7f4a_7c15);
    for case in 0..400 {
        let photo = Size::new(rng.whole(20.0, 5000.0), rng.whole(20.0, 5000.0));
        let limits = CropLimits {
            aspect: rng.coin().then(|| rng.within(0.2, 5.0)),
            min: Size::new(rng.within(1.0, 300.0), rng.within(1.0, 300.0)),
            max_zoom: match rng.coin() {
                true => rng.within(1.0, 20.0),
                false => f64::INFINITY,
            },
        };
        let c = Cropping::new(photo, limits).unwrap();
        let given = Crop {
            rect: Rect::new(
                rng.within(-500.0, 5500.0),
                rng.within(-500.0, 5500.0),
                rng.within(-50.0, 6000.0),
                rng.within(-50.0, 6000.0),
            ),
            turn: rng.turn(),
            flip_x: rng.coin(),
            flip_y: rng.coin(),
        };
        let limited = c.limited(given);
        let results = [
            ("start", c.start()),
            ("limited", limited),
            ("zoomed", c.zoomed(given, rng.within(0.0, 30.0))),
            ("turned", c.turned(given, rng.coin())),
            ("flipped across", c.flipped(given, Orientation::Horizontal)),
            ("flipped down", c.flipped(given, Orientation::Vertical)),
        ];
        for (what, crop) in results {
            kept(photo, limits, crop).unwrap_or_else(|e| panic!("case {case}, {what}: {e}"));
            assert_eq!(c.limited(crop), crop, "case {case}, {what}");
        }
        assert_eq!(limited.turn, given.turn, "case {case}");
        assert_eq!(
            (limited.flip_x, limited.flip_y),
            (given.flip_x, given.flip_y),
            "case {case}"
        );
        let zoom = c.zoom(given);
        assert!(zoom >= 1.0 && zoom.is_finite(), "case {case}: {zoom}");
        // Two flips give back the crop.
        for axis in [Orientation::Horizontal, Orientation::Vertical] {
            assert_eq!(
                c.flipped(c.flipped(limited, axis), axis),
                limited,
                "case {case}"
            );
        }
    }
}

#[test]
fn four_turns_give_back_a_free_crop_whose_least_size_fits_it_both_ways() {
    let mut rng = Xorshift(0x2545_f491_4f6c_dd1d);
    for case in 0..200 {
        let photo = Size::new(rng.whole(20.0, 3000.0), rng.whole(20.0, 3000.0));
        let least = rng.within(1.0, 15.0);
        let limits = CropLimits {
            min: Size::new(least, least),
            max_zoom: f64::INFINITY,
            ..FREE
        };
        let c = Cropping::new(photo, limits).unwrap();
        let crop = c.limited(Crop {
            rect: Rect::new(
                rng.within(0.0, photo.w),
                rng.within(0.0, photo.h),
                rng.within(16.0, photo.w),
                rng.within(16.0, photo.h),
            ),
            turn: rng.turn(),
            flip_x: rng.coin(),
            flip_y: rng.coin(),
        });
        for clockwise in [true, false] {
            let mut at = crop;
            for _ in 0..4 {
                at = c.turned(at, clockwise);
            }
            assert_eq!(at, crop, "case {case}");
            assert_eq!(c.turned(c.turned(crop, clockwise), !clockwise), crop);
        }
        // Half a turn is both flips.
        let half = c.turned(c.turned(crop, true), true);
        let flipped = c.flipped(
            c.flipped(crop, Orientation::Horizontal),
            Orientation::Vertical,
        );
        assert_eq!(half.rect, flipped.rect, "case {case}");
    }
}

#[test]
fn limited_gives_a_crop_with_no_pixels_on_a_side_one_pixel() {
    for (w, h, aspect, empty, expected) in [
        (
            1.0,
            1.0,
            2.0,
            upright(0.0, 0.0, 1.0, 0.0),
            Rect::new(0.0, 0.0, 1.0, 1.0),
        ),
        (
            1.0,
            17.0,
            2.0,
            upright(0.0, 6.0, 1.0, 0.0),
            Rect::new(0.0, 6.0, 1.0, 1.0),
        ),
        (
            17.0,
            1.0,
            0.5,
            upright(6.0, 0.0, 0.0, 1.0),
            Rect::new(6.0, 0.0, 1.0, 1.0),
        ),
    ] {
        let c = cropping(w, h, ratio(aspect));
        assert_eq!(c.limited(empty).rect, expected, "{w} by {h} at {aspect}");
    }
    let free = cropping(10.0, 10.0, FREE);
    assert_eq!(
        free.limited(upright(4.0, 4.0, 0.0, 3.0)).rect,
        Rect::new(4.0, 4.0, 1.0, 3.0)
    );
}

#[test]
fn the_most_zoom_holds_once_the_least_size_rounds_up_to_whole_pixels() {
    // 12 over 10 is 1.2 pixels, so the least crop is 2 by 2, a zoom of 6.
    let c = cropping(12.0, 12.0, FREE);
    let crop = c.zoomed(c.start(), 100.0);
    assert_eq!(crop.rect, Rect::new(5.0, 5.0, 2.0, 2.0));
    assert_eq!(c.zoom(crop), 6.0);
    // A least size of 1.2 rounds up too.
    let min = cropping(
        12.0,
        12.0,
        CropLimits {
            min: Size::new(3.2, 1.0),
            max_zoom: f64::INFINITY,
            ..FREE
        },
    );
    let crop = min.zoomed(min.start(), 100.0);
    assert_eq!((crop.rect.w, crop.rect.h), (4.0, 4.0));
}

#[test]
fn a_size_that_no_size_at_the_ratio_rounds_to_is_off_it() {
    let c = cropping(400.0, 300.0, ratio(1.0));
    let rect = c.limited(upright(12.0, 15.0, 101.0, 100.0)).rect;
    assert_eq!(rect, Rect::new(12.0, 15.0, 100.0, 100.0));
    // 1601 by 900 is 16:9 to whole pixels: 1600.6 by 900.3 rounds to it.
    let wide = cropping(4000.0, 3000.0, ratio(16.0 / 9.0));
    let crop = upright(500.0, 600.0, 1601.0, 900.0);
    assert_eq!(wide.limited(crop), crop);
}

#[test]
fn a_crop_taken_to_points_and_back_keeps_its_pixels() {
    let c = cropping(4000.0, 3000.0, ratio(16.0 / 9.0));
    let crop = upright(500.0, 600.0, 1601.0, 900.0);
    for viewport in [
        Size::new(400.0, 300.0),
        Size::new(333.0, 271.0),
        Size::new(1234.5, 99.9),
    ] {
        let view = c.view(crop, viewport).unwrap();
        let back = Crop {
            rect: view.to_pixels(view.crop),
            ..crop
        };
        assert_eq!(c.limited(back), crop, "{viewport:?}");
    }
}

#[test]
fn a_value_within_floating_point_error_of_a_whole_pixel_is_that_pixel() {
    let c = cropping(4000.0, 3000.0, ratio(16.0 / 9.0));
    // Its middle, at 1299.9999999996, is in the pixel before 1300 until it counts as 1300.
    let off = upright(499.999_999_999_5, 600.0, 1_600.000_000_000_2, 900.0);
    assert_eq!(c.limited(off), upright(500.0, 600.0, 1600.0, 900.0));
}

#[test]
fn moving_a_crop_at_a_ratio_keeps_its_size() {
    let c = cropping(4032.0, 3024.0, ratio(16.0 / 9.0));
    let start = c.start();
    assert_eq!(start.rect, Rect::new(403.0, 605.0, 3226.0, 1814.0));
    let right = press(
        &c,
        start,
        Size::new(400.0, 300.0),
        Handle::Move,
        KeyName::Right,
        true,
    );
    assert_eq!(right.rect, Rect::new(503.0, 605.0, 3226.0, 1814.0));
    let back = press(
        &c,
        right,
        Size::new(400.0, 300.0),
        Handle::Move,
        KeyName::Left,
        true,
    );
    assert_eq!(back, start);
}

#[test]
fn opposite_arrows_on_an_edge_give_back_the_crop_with_no_drift() {
    let limits = CropLimits {
        min: Size::new(1600.0, 900.0),
        ..ratio(16.0 / 9.0)
    };
    let c = cropping(4000.0, 3000.0, limits);
    let start = c.turned(c.start(), true);
    assert_eq!(start.rect, Rect::new(300.0, 1325.0, 2400.0, 1350.0));
    let viewport = Size::new(400.0, 300.0);
    for (shrink, grow) in [
        (KeyName::Left, KeyName::Right),
        (KeyName::Up, KeyName::Down),
    ] {
        let edge = match shrink {
            KeyName::Left => Handle::East,
            _ => Handle::South,
        };
        let mut crop = start;
        for _ in 0..32 {
            crop = press(&c, crop, viewport, edge, shrink, false);
            assert_ne!(crop, start, "{edge:?} moved");
            crop = press(&c, crop, viewport, edge, grow, false);
            assert_eq!(crop, start, "{edge:?}");
        }
    }
}

#[test]
fn a_crops_own_zoom_gives_back_the_crop() {
    let c = cropping(4032.0, 3024.0, ratio(16.0 / 9.0));
    let crop = c.start();
    assert_eq!(c.zoomed(crop, c.zoom(crop)), crop);
    let mut rng = Xorshift(0x5851_f42d_4c95_7f2d);
    for case in 0..300 {
        let photo = Size::new(rng.whole(20.0, 5000.0), rng.whole(20.0, 5000.0));
        let limits = CropLimits {
            aspect: rng.coin().then(|| rng.within(0.2, 5.0)),
            min: Size::new(rng.within(1.0, 300.0), rng.within(1.0, 300.0)),
            max_zoom: rng.within(1.0, 20.0),
        };
        let c = Cropping::new(photo, limits).unwrap();
        let crop = c.limited(Crop {
            rect: Rect::new(
                rng.within(-500.0, 5500.0),
                rng.within(-500.0, 5500.0),
                rng.within(1.0, 6000.0),
                rng.within(1.0, 6000.0),
            ),
            turn: rng.turn(),
            flip_x: false,
            flip_y: false,
        });
        assert_eq!(c.zoomed(crop, c.zoom(crop)), crop, "case {case}");
    }
}

#[test]
fn four_turns_at_a_ratio_give_back_the_crop_within_a_pixel() {
    // The turned photo is narrower, so a turn rounds the crop to fewer pixels, and the way back
    // can't always find the pixel it lost.
    let c = cropping(4032.0, 3024.0, ratio(16.0 / 9.0));
    let start = c.start();
    let mut crop = start;
    for _ in 0..4 {
        crop = c.turned(crop, true);
    }
    let (a, b) = (crop.rect, start.rect);
    for (now, was) in [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)] {
        assert!((now - was).abs() <= 1.0, "{a:?} from {b:?}");
    }
    assert_eq!(
        (crop.turn, crop.flip_x, crop.flip_y),
        (Turn::None, false, false)
    );
}

#[test]
fn a_photo_as_wide_as_the_math_takes_mirrors_inside_itself() {
    let most = ui_behaviors::crop::MOST_SIDE;
    assert!(Cropping::new(Size::new(most * 2.0, 4.0), FREE).is_none());
    let limits = CropLimits {
        max_zoom: 1.0,
        ..FREE
    };
    let c = cropping(most, 4.0, limits);
    let crop = c.limited(upright(1.0, 0.0, most, 4.0));
    assert_eq!(crop.rect, Rect::new(0.0, 0.0, most, 4.0));
    let mirrored = c.flipped(crop, Orientation::Horizontal);
    assert_eq!(mirrored.rect, Rect::new(0.0, 0.0, most, 4.0));
}

#[test]
fn a_viewport_too_small_to_count_a_step_in_has_no_view() {
    let c = cropping(2.0, 2.0, FREE);
    assert_eq!(c.view(c.start(), Size::new(2e-310, 2e-310)), None);
}

#[test]
fn moving_a_turned_free_crop_by_steps_and_back_gives_it_back() {
    let c = cropping(800.0, 600.0, FREE);
    let start = c.turned(c.start(), true);
    let viewport = Size::new(400.0, 300.0);
    let mut crop = start;
    for _ in 0..20 {
        let right = press(&c, crop, viewport, Handle::Move, KeyName::Right, true);
        assert_eq!(right.rect.x, crop.rect.x + 30.0);
        let right = press(&c, right, viewport, Handle::Move, KeyName::Right, false);
        assert_eq!(right.rect.x, crop.rect.x + 33.0);
        let left = press(&c, right, viewport, Handle::Move, KeyName::Left, false);
        crop = press(&c, left, viewport, Handle::Move, KeyName::Left, true);
        assert_eq!(crop, start);
    }
}

#[test]
fn a_thin_photo_whose_least_size_is_larger_stays_whole_through_every_change() {
    for max_zoom in [0.0, 1.0] {
        let c = cropping(
            1.9,
            17.8,
            CropLimits {
                min: Size::new(20.0, 30.0),
                max_zoom,
                ..FREE
            },
        );
        let start = c.start();
        assert_eq!(c.photo(), Size::new(1.0, 17.0));
        assert_eq!(start.rect, Rect::new(0.0, 0.0, 1.0, 17.0));
        let mut crop = start;
        for i in 0..4 {
            crop = c.turned(crop, true);
            let expected = match i % 2 {
                0 => Rect::new(0.0, 0.0, 17.0, 1.0),
                _ => start.rect,
            };
            for axis in [Orientation::Horizontal, Orientation::Vertical] {
                let flipped = c.flipped(crop, axis);
                assert_eq!(flipped.rect, expected);
                assert_eq!(c.flipped(flipped, axis), crop);
            }
            assert_eq!(c.zoomed(crop, 100.0), crop);
            assert_eq!(c.zoom(crop), 1.0);
        }
        assert_eq!(crop, start);
    }
}

#[test]
fn a_turn_at_a_ratio_where_the_least_size_no_longer_fits_gives_the_largest_crop() {
    let c = cropping(
        800.0,
        301.0,
        CropLimits {
            min: Size::new(400.0, 200.0),
            ..ratio(2.0)
        },
    );
    let small = c.zoomed(c.start(), 10.0);
    assert_eq!((small.rect.w, small.rect.h), (400.0, 200.0));
    let turned = c.turned(small, true);
    assert_eq!((turned.rect.w, turned.rect.h), (301.0, 151.0));
    assert_eq!(c.zoom(turned), 1.0);
    assert_eq!(c.limited(turned), turned);
}
