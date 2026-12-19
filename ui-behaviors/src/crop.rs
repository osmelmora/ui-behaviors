//! Crop math for an image cropper: where a crop sits on a photo as the photo turns, flips and
//! zooms, and where both show on screen. A port of vercel's `image-cropper-geometry.ts`
//! (`packages/core/src/components/image-cropper/`) in its box mode.
//!
//! A [`Crop`] is a region of the photo in the photo's own pixels, counted from the top left corner
//! of the photo as it shows after its [`Turn`] and flips. [`Cropping`] holds the photo's size and
//! the [`CropLimits`]. Each of its functions takes a crop and returns one in whole pixels that is
//! inside the photo, at the aspect ratio and at least the least size, so an app holds a crop that
//! breaks the limits only when it builds one itself, and [`Cropping::limited`] repairs that one.
//! It is a value with no keys, focus or drawing of its own.
//!
//! To cut the pixels, turn the photo clockwise by [`Crop::turn`], mirror it left to right for
//! [`Crop::flip_x`] and top to bottom for [`Crop::flip_y`], then take [`Crop::rect`]. The image
//! crate the app already uses does each step.
//!
//! # An image cropper
//!
//! vercel's ImageCropper is a widget. Here an app makes one from a [`Resize`](crate::Resize) that
//! holds the crop as its one box, in points:
//!
//! - [`Cropping::view`] says where the photo and the crop show in a viewport. The app draws the
//!   photo at [`CropView::photo`], turned and flipped, and lays the resize's area over the
//!   viewport.
//! - The box's rect is [`CropView::crop`] and its limits are [`CropView::limits`]. The resize's
//!   [`Options::step`](crate::resize::Options::step) is [`CropView::step`], so an arrow moves the
//!   crop one point on screen, rounded to whole pixels, and ten with Shift.
//! - When the resize commits a rect, the app takes
//!   `cropping.limited(Crop { rect: view.to_pixels(rect), ..crop })`.
//! - `+` and `-` zoom by 1.25 and 0.8 with [`Cropping::zoomed`], about the crop's middle, and `R`
//!   turns the photo a quarter clockwise with [`Cropping::turned`], and back with Shift. The app
//!   hears them on the resize's area, which the handles leave them to.
//! - The box is named "Crop", and a reader hears each change in pixels, such as "Crop resized to
//!   300 by 200.", with the resize's message reading the crop the app took.
//!
//! The gallery's image cropper story is a whole one. For a photo that moves under a fixed frame,
//! as for an avatar, the README points to Rune's `ZoomPan`.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::Rect;
//! use ui_behaviors::crop::{CropLimits, Cropping, Turn};
//! use ui_behaviors::resize::Size;
//!
//! let square = CropLimits { aspect: Some(1.0), ..CropLimits::default() };
//! let cropping = Cropping::new(Size::new(400.0, 300.0), square).unwrap();
//!
//! // Four fifths of the largest square, in the middle.
//! let crop = cropping.start();
//! assert_eq!(crop.rect, Rect::new(80.0, 30.0, 240.0, 240.0));
//! assert_eq!(cropping.zoom(crop), 1.25);
//!
//! let crop = cropping.zoomed(crop, 2.0);
//! assert_eq!(crop.rect, Rect::new(125.0, 75.0, 150.0, 150.0));
//!
//! // The photo shows 300 wide and 400 high once turned, and the crop turns with it.
//! let crop = cropping.turned(crop, true);
//! assert_eq!(crop.turn, Turn::Quarter);
//! assert_eq!(crop.rect, Rect::new(75.0, 125.0, 150.0, 150.0));
//!
//! // Drawn at half its size in a viewport of 200 by 200 points.
//! let view = cropping.view(crop, Size::new(200.0, 200.0)).unwrap();
//! assert_eq!(view.scale, 0.5);
//! assert_eq!(view.photo, Rect::new(25.0, 0.0, 150.0, 200.0));
//! assert_eq!(view.crop, Rect::new(62.5, 62.5, 75.0, 75.0));
//! // An arrow moves the crop 1 point, which is 2 pixels.
//! assert_eq!(view.step, 1.0);
//! assert_eq!(view.to_pixels(view.crop), crop.rect);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! The cropper:
//!
//! - It has no frame mode, where the photo moves under a fixed frame. Rune's `ZoomPan` does that.
//! - The crop's handles are the resize's: a "Move" button and eight "Resize" buttons, each a Tab
//!   stop, and a reader hears each change. vercel's crop is one `slider` named "Crop", with the
//!   crop's size and place as its value text, and its handles take no focus.
//! - A drop lands on the step's grid in points before it turns into pixels. The grid's lines fall
//!   on whole pixels from the photo's top left corner, so a drop on a photo drawn at two thirds of
//!   its size or larger moves no edge it doesn't drag. Drawn smaller, an edge it doesn't drag can
//!   move to the nearest step, which is under one point. vercel's drop moves only the dragged
//!   edges.
//! - The photo sits up to half a step off the viewport's middle, so that the grid's lines fall on
//!   its pixels. vercel puts it in the middle.
//! - Cutting the pixels is the app's. vercel's `cropImage` draws the crop on a canvas.
//!
//! The math:
//!
//! - A free crop zooms only as far as keeps it at least the least size, which a free crop has on
//!   each side: a pixel, and the photo's side divided by [`CropLimits::max_zoom`]. vercel's zoom can
//!   take it below the size its drag keeps it at.
//! - A turn keeps the least size, which grows a free crop whose least width and height differ and
//!   that turns under it. vercel's turn can leave the crop under its least size.
//! - A least size larger than the photo counts as the largest crop. vercel's drag keeps it, so the
//!   crop leaves the photo.
//! - [`Cropping::limited`] keeps a crop that is a size at the ratio rounded to whole pixels, so it
//!   changes nothing it returned, and takes a value within floating-point error of a whole pixel
//!   as that pixel. vercel keeps a crop within a pixel of the ratio.
//! - The least size, and the one the most zoom implies, round up to whole pixels, so a crop never
//!   zooms past [`CropLimits::max_zoom`]. vercel's zoom can, once its crop rounds.
//! - At a fixed ratio, a turn keeps the zoom as near as whole pixels allow, so four turns can give
//!   back a crop a pixel larger or smaller. vercel's do too.
//! - A crop that breaks the limits changes about its middle. At a new ratio it shrinks to the
//!   ratio inside itself. vercel's `setCrop` keeps its top left corner, and its new ratio keeps
//!   its zoom, so it can grow.
//! - A crop whose rect isn't finite gives the crop a photo starts with, at its turn. vercel's
//!   `setCrop` throws.
//! - [`Cropping::new`] drops a fraction of a pixel from the photo's size, and gives `None` for a
//!   side under a pixel, that isn't finite or that is over [`MOST_SIDE`], 2^52 pixels. Under it
//!   the math is exact in whole pixels. vercel takes any size.
//! - [`Cropping::view`] gives `None` for a viewport so small that a pixel's step can't be counted,
//!   such as a subnormal number of points.

use crate::Orientation;
use crate::geometry::Rect;
use crate::moving::snap_half_up;
use crate::resize::{Limits, Size};

/// How far the photo turns clockwise, in quarter turns, as vercel's `ImageRotation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Turn {
    /// Upright, as the file holds it (vercel's `0`).
    #[default]
    None,
    /// A quarter turn clockwise (vercel's `90`).
    Quarter,
    /// Half a turn (vercel's `180`).
    Half,
    /// Three quarters of a turn clockwise, which is a quarter turn back (vercel's `270`).
    ThreeQuarters,
}

impl Turn {
    const ORDER: [Turn; 4] = [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarters];

    fn next(self, clockwise: bool) -> Turn {
        let at = Turn::ORDER.iter().position(|&t| t == self).unwrap_or(0);
        Turn::ORDER[(at + if clockwise { 1 } else { 3 }) % 4]
    }

    fn sideways(self) -> bool {
        matches!(self, Turn::Quarter | Turn::ThreeQuarters)
    }
}

/// A region of a photo in the photo's own pixels, counted from the top left corner of the photo
/// as it shows after its turn and flips, as vercel's `ImageCrop`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// Where the region is and how big it is.
    pub rect: Rect,
    /// How far the photo turns before the region is taken.
    pub turn: Turn,
    /// The turned photo is mirrored left to right.
    pub flip_x: bool,
    /// The turned photo is mirrored top to bottom.
    pub flip_y: bool,
}

/// What every crop keeps to, as vercel's image cropper options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropLimits {
    /// Width over height, such as `16.0 / 9.0`. A value that isn't finite and above 0 counts as
    /// none. Default: none, so a crop has any shape.
    pub aspect: Option<f64>,
    /// The least size, in pixels, rounded up to whole pixels. A side under 1, or that isn't a
    /// number, counts as 1. Default: 1 by 1.
    pub min: Size,
    /// How far a crop magnifies at most, as [`Cropping::zoom`] counts it, in whole pixels: a
    /// photo 12 pixels wide at 10 zooms at most 6, to a crop 2 pixels wide. With no aspect it
    /// limits each side, so a crop is at least the photo's width and height divided by it,
    /// rounded up. A value under 1, or that isn't a number, counts as 1. Default: 10.
    pub max_zoom: f64,
}

impl Default for CropLimits {
    fn default() -> Self {
        CropLimits {
            aspect: None,
            min: Size::new(1.0, 1.0),
            max_zoom: 10.0,
        }
    }
}

/// A photo's size and its crops' limits, which every crop of it keeps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cropping {
    photo: Size,
    aspect: Option<f64>,
    min: Size,
    max_zoom: f64,
}

/// Where a photo and its crop show in a viewport, in points from the viewport's top left corner,
/// from [`Cropping::view`]. The photo is as large as fits the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct CropView {
    /// How many points one pixel of the photo takes.
    pub scale: f64,
    /// Where the photo shows, turned and flipped, up to half a [`step`](Self::step) off the
    /// viewport's middle so that its corner sits on the step's grid.
    pub photo: Rect,
    /// Where the crop shows: the resize's box.
    pub crop: Rect,
    /// How far an arrow moves the crop, in points: one point rounded to whole pixels, and at least
    /// one pixel. Pass it as the resize's [`Options::step`](crate::resize::Options::step), so that
    /// a key and a drop land on whole pixels.
    pub step: f64,
    least: Size,
    aspect: Option<f64>,
}

impl Cropping {
    /// The crops of a photo `photo` pixels in size, upright, within `limits`. A fraction of a
    /// pixel is dropped. `None` when a side isn't finite, is under a pixel or is over
    /// [`MOST_SIDE`].
    pub fn new(photo: Size, limits: CropLimits) -> Option<Cropping> {
        let side =
            |v: f64| (v.is_finite() && v >= 1.0 && v.floor() <= MOST_SIDE).then(|| v.floor());
        Some(Cropping {
            photo: Size::new(side(photo.w)?, side(photo.h)?),
            aspect: limits.aspect.filter(|a| a.is_finite() && *a > 0.0),
            min: Size::new(up(limits.min.w.max(1.0)), up(limits.min.h.max(1.0))),
            max_zoom: limits.max_zoom.max(1.0),
        })
    }

    /// The photo's size in whole pixels, upright.
    pub fn photo(&self) -> Size {
        self.photo
    }

    /// The crop a photo starts with, upright and in the middle: four fifths of the largest crop
    /// at the ratio, so its edges show, or more where the least size asks for more.
    pub fn start(&self) -> Crop {
        Crop {
            rect: self.first(Turn::None),
            turn: Turn::None,
            flip_x: false,
            flip_y: false,
        }
    }

    /// How far `crop` magnifies the photo: 1 when it is as large as the photo allows at its shape.
    /// Never more than [`CropLimits::max_zoom`].
    pub fn zoom(&self, crop: Crop) -> f64 {
        let crop = self.limited(crop);
        zoom_of(self.shown(crop.turn), crop.rect)
    }

    /// `crop` at `zoom` about its middle, its shape kept. The zoom stays between 1 and the most
    /// the least size allows. The crop's own zoom, and a zoom that isn't a number, keep the crop.
    pub fn zoomed(&self, crop: Crop, zoom: f64) -> Crop {
        let crop = self.limited(crop);
        if zoom.is_nan() {
            return crop;
        }
        let shown = self.shown(crop.turn);
        let r = crop.rect;
        let least = self.least(shown);
        let now = zoom_of(shown, r);
        let deepest = now * (r.w / least.w).min(r.h / least.h);
        let by = now / zoom.min(deepest).max(1.0);
        let size = self.sized(shown, rounded(Size::new(r.w * by, r.h * by)), false);
        Crop {
            rect: centered(shown, r, size),
            ..crop
        }
    }

    /// `crop` after the photo turns a quarter clockwise, or back. The crop turns with the photo,
    /// and a flip on one side becomes a flip on the other. At a fixed ratio it keeps its zoom and
    /// its middle instead of its shape, as near as whole pixels allow, so four turns can give back
    /// a crop a pixel off the one they started from.
    pub fn turned(&self, crop: Crop, clockwise: bool) -> Crop {
        let crop = self.limited(crop);
        let shown = self.shown(crop.turn);
        let r = crop.rect;
        let rect = match clockwise {
            true => Rect::new(shown.h - r.y - r.h, r.x, r.h, r.w),
            false => Rect::new(r.y, shown.w - r.x - r.w, r.h, r.w),
        };
        let turned = Crop {
            rect,
            turn: crop.turn.next(clockwise),
            flip_x: crop.flip_y,
            flip_y: crop.flip_x,
        };
        if self.aspect.is_none() {
            return self.limited(turned);
        }
        let shown = self.shown(turned.turn);
        let most = self.most(shown);
        let zoom = zoom_of(self.shown(crop.turn), r);
        let size = rounded(Size::new(most.w / zoom, most.h / zoom));
        Crop {
            rect: centered(shown, rect, self.sized(shown, size, false)),
            ..turned
        }
    }

    /// `crop` after the photo mirrors left to right for [`Orientation::Horizontal`], or top to
    /// bottom for [`Orientation::Vertical`]. The crop mirrors with it.
    pub fn flipped(&self, crop: Crop, axis: Orientation) -> Crop {
        let crop = self.limited(crop);
        let shown = self.shown(crop.turn);
        let r = crop.rect;
        match axis {
            Orientation::Horizontal => Crop {
                rect: Rect::new(shown.w - r.w - r.x, r.y, r.w, r.h),
                flip_x: !crop.flip_x,
                ..crop
            },
            Orientation::Vertical => Crop {
                rect: Rect::new(r.x, shown.h - r.h - r.y, r.w, r.h),
                flip_y: !crop.flip_y,
                ..crop
            },
        }
    }

    /// `crop` within the limits, for a crop from a resize, from the app's storage, or from before a
    /// new ratio. A value within floating-point error of a whole pixel counts as that pixel, as
    /// for a rect taken to points and back. A crop in whole pixels, inside the photo, at least
    /// the least size and at the ratio as whole pixels can be stays as it is. Any other changes
    /// about its middle: it shrinks to the ratio inside itself, grows to the least size or shrinks
    /// to the photo, and moves inside the photo, in whole pixels. One whose rect isn't finite is
    /// the crop the photo starts with, at its turn and flips. So `limited` of its own result
    /// changes nothing.
    pub fn limited(&self, crop: Crop) -> Crop {
        let shown = self.shown(crop.turn);
        if !crop.rect.is_finite() {
            return Crop {
                rect: self.first(crop.turn),
                ..crop
            };
        }
        let r = crop.rect;
        let r = Rect::new(settled(r.x), settled(r.y), settled(r.w), settled(r.h));
        if self.keeps(shown, r) {
            return Crop { rect: r, ..crop };
        }
        let size = self.sized(shown, rounded(Size::new(r.w, r.h)), true);
        Crop {
            rect: centered(shown, r, size),
            ..crop
        }
    }

    /// Where the photo and `crop` show in a viewport `viewport` points in size, with the photo as
    /// large as fits it. `None` when the viewport has no room, as when a side isn't finite and
    /// above 0, or is so small, such as a subnormal number, that a pixel's step in points can't be
    /// counted.
    pub fn view(&self, crop: Crop, viewport: Size) -> Option<CropView> {
        let room = |v: f64| v.is_finite() && v > 0.0;
        if !room(viewport.w) || !room(viewport.h) {
            return None;
        }
        let crop = self.limited(crop);
        let shown = self.shown(crop.turn);
        let scale = (viewport.w / shown.w).min(viewport.h / shown.h);
        let step = scale * (1.0 / scale).round().max(1.0);
        if !step.is_finite() || step <= 0.0 {
            return None;
        }
        let (w, h) = (shown.w * scale, shown.h * scale);
        let photo = Rect::new(
            snap_half_up((viewport.w - w) / 2.0, step),
            snap_half_up((viewport.h - h) / 2.0, step),
            w,
            h,
        );
        let r = crop.rect;
        let least = self.least(shown);
        Some(CropView {
            scale,
            photo,
            crop: Rect::new(
                photo.x + r.x * scale,
                photo.y + r.y * scale,
                r.w * scale,
                r.h * scale,
            ),
            step,
            least: Size::new(least.w * scale, least.h * scale),
            aspect: self.aspect,
        })
    }

    /// The photo's size as it shows at `turn`, which a quarter turn swaps.
    fn shown(&self, turn: Turn) -> Size {
        match turn.sideways() {
            true => Size::new(self.photo.h, self.photo.w),
            false => self.photo,
        }
    }

    /// The largest crop on a photo that shows `shown`, in whole pixels at the ratio, which zoom 1
    /// crops.
    fn most(&self, shown: Size) -> Size {
        let Some(aspect) = self.aspect else {
            return shown;
        };
        let tall = by_h(shown.h, aspect);
        if tall.w <= shown.w {
            return tall;
        }
        Size::new(shown.w, by_w(shown.w, aspect).h.min(shown.h))
    }

    /// The least crop on a photo that shows `shown`, in whole pixels, and never larger than the
    /// largest. With no aspect, each side is at least its least size and the photo's side over the
    /// most zoom, rounded up, as vercel's `smallest`. With one, it is the smallest size at the
    /// ratio at least the least size whose zoom is at most the most zoom.
    fn least(&self, shown: Size) -> Size {
        let (min, deepest) = (self.min, self.max_zoom);
        let most = self.most(shown);
        let Some(a) = self.aspect else {
            return Size::new(
                min.w.max((shown.w / deepest).ceil()).min(most.w),
                min.h.max((shown.h / deepest).ceil()).min(most.h),
            );
        };
        let wide = by_w(up(min.w.max(min.h * a)).max((shown.w / deepest).ceil()), a);
        let tall = by_h(up(min.h.max(min.w / a)).max((shown.h / deepest).ceil()), a);
        let least = if tall.w < wide.w { tall } else { wide };
        match least.w > most.w || least.h > most.h {
            true => most,
            false => least,
        }
    }

    /// A crop's size from `size` in whole pixels: off the ratio, it shrinks inside itself where
    /// `inside`, else it keeps its width. Then it grows to the least size or shrinks to the
    /// largest.
    fn sized(&self, shown: Size, size: Size, inside: bool) -> Size {
        let least = self.least(shown);
        let Some(a) = self.aspect else {
            return Size::new(
                size.w.max(least.w).min(shown.w),
                size.h.max(least.h).min(shown.h),
            );
        };
        let size = match on_ratio(size.w, size.h, a) {
            true => size,
            false if inside && size.w > size.h * a => by_h(size.h, a),
            false => by_w(size.w, a),
        };
        if size.w < least.w || size.h < least.h {
            least
        } else if size.w > shown.w || size.h > shown.h {
            self.most(shown)
        } else {
            size
        }
    }

    /// Whether `limited` keeps `r` on a photo that shows `shown`.
    fn keeps(&self, shown: Size, r: Rect) -> bool {
        let whole = [r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0);
        let inside = r.x >= 0.0 && r.y >= 0.0 && r.w <= shown.w - r.x && r.h <= shown.h - r.y;
        let least = self.least(shown);
        let large = r.w >= least.w && r.h >= least.h;
        let size = Size::new(r.w, r.h);
        let shaped =
            (self.aspect).is_none_or(|a| on_ratio(r.w, r.h, a) || size == self.most(shown));
        whole && inside && large && shaped
    }

    /// The crop a photo starts with at `turn`, as vercel's `initialCrop` in a box.
    fn first(&self, turn: Turn) -> Rect {
        let shown = self.shown(turn);
        let full = self.most(shown);
        let least = self.least(shown);
        let inset = (least.w / full.w).max(least.h / full.h).clamp(0.8, 1.0);
        let size = rounded(Size::new(full.w * inset, full.h * inset));
        let middle = Rect::new(0.0, 0.0, shown.w, shown.h);
        centered(shown, middle, self.sized(shown, size, false))
    }
}

impl CropView {
    /// The crop's limits in points, for the resize's box: inside the photo, at least the least
    /// size, and at the ratio.
    pub fn limits(&self) -> Limits {
        Limits {
            bounds: Some(self.photo),
            min: self.least,
            max: None,
            aspect: self.aspect,
        }
    }

    /// `rect` in points, as the resize commits it, in the photo's pixels as a [`Crop::rect`]
    /// counts them. Pass the crop it makes through [`Cropping::limited`].
    pub fn to_pixels(&self, rect: Rect) -> Rect {
        Rect::new(
            (rect.x - self.photo.x) / self.scale,
            (rect.y - self.photo.y) / self.scale,
            rect.w / self.scale,
            rect.h / self.scale,
        )
    }
}

/// The longest side of a photo, in pixels, that [`Cropping::new`] takes: 2^52, under which every
/// half pixel is a number an `f64` holds exactly, so the crop math is exact in whole pixels.
pub const MOST_SIDE: f64 = 4_503_599_627_370_496.0;

/// How far a crop `r` magnifies a photo that shows `shown`.
fn zoom_of(shown: Size, r: Rect) -> f64 {
    (shown.w / r.w).min(shown.h / r.h)
}

/// `v`, or the whole number it is within floating-point error of.
fn settled(v: f64) -> f64 {
    let whole = v.round();
    match (v - whole).abs() <= 1e-9 * whole.abs().max(1.0) {
        true => whole,
        false => v,
    }
}

/// The least whole number at least `v`, with `v` within floating-point error of one counting as
/// it.
fn up(v: f64) -> f64 {
    settled(v).ceil()
}

/// `size` rounded to whole pixels, half up, and at least a pixel on each side.
fn rounded(size: Size) -> Size {
    Size::new(
        snap_half_up(size.w, 1.0).max(1.0),
        snap_half_up(size.h, 1.0).max(1.0),
    )
}

/// The size at `aspect` `w` pixels wide, its height rounded half up and at least a pixel.
fn by_w(w: f64, aspect: f64) -> Size {
    Size::new(w, snap_half_up(w / aspect, 1.0).max(1.0))
}

/// The size at `aspect` `h` pixels high, its width rounded half up and at least a pixel.
fn by_h(h: f64, aspect: f64) -> Size {
    Size::new(snap_half_up(h * aspect, 1.0).max(1.0), h)
}

/// A crop of `size`, in whole pixels, about the middle of `around` and inside the photo. The
/// middle is taken to the pixel it falls in, and the crop has as many pixels before it as after
/// it, or one more after, so a size that changes and changes back gives back the place.
fn centered(shown: Size, around: Rect, size: Size) -> Rect {
    let middle = around.center();
    let x = settled(middle.x).floor() - (size.w / 2.0).floor();
    let y = settled(middle.y).floor() - (size.h / 2.0).floor();
    Rect::new(
        x.max(0.0).min(shown.w - size.w),
        y.max(0.0).min(shown.h - size.h),
        size.w,
        size.h,
    )
}

/// Whether `w` by `h` whole pixels is a size at `aspect` rounded to whole pixels: some width
/// that rounds half up to `w` has a height at the ratio that rounds half up to `h`. A side of one
/// pixel stands for any size up to one and a half, as a crop is at least a pixel.
fn on_ratio(w: f64, h: f64, aspect: f64) -> bool {
    let low = |v: f64| if v <= 1.0 { 0.0 } else { v - 0.5 };
    let (w_low, w_high) = (low(w), w + 0.5);
    let (h_low, h_high) = (low(h) * aspect, (h + 0.5) * aspect);
    w_low.max(h_low) < w_high.min(h_high)
}
