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
//!   changes nothing it returned. vercel keeps a crop within a pixel of the ratio.
//! - A crop that breaks the limits changes about its middle. At a new ratio it shrinks to the
//!   ratio inside itself. vercel's `setCrop` keeps its top left corner, and its new ratio keeps
//!   its zoom, so it can grow.
//! - A crop whose rect isn't finite gives the crop a photo starts with, at its turn. vercel's
//!   `setCrop` throws.
//! - [`Cropping::new`] drops a fraction of a pixel from the photo's size, and gives `None` for a
//!   side under a pixel or that isn't finite.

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
    /// The least size, in pixels. A side under 1, or that isn't a number, counts as 1. Default: 1
    /// by 1.
    pub min: Size,
    /// How far a crop magnifies at most, as [`Cropping::zoom`] counts it. With no aspect it limits
    /// each side, so a crop is at least the photo's width and height divided by it. A value under
    /// 1, or that isn't a number, counts as 1. Default: 10.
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
    /// pixel is dropped. `None` when a side isn't finite or is under a pixel.
    pub fn new(photo: Size, limits: CropLimits) -> Option<Cropping> {
        let side = |v: f64| (v.is_finite() && v >= 1.0).then(|| v.floor());
        Some(Cropping {
            photo: Size::new(side(photo.w)?, side(photo.h)?),
            aspect: limits.aspect.filter(|a| a.is_finite() && *a > 0.0),
            min: Size::new(limits.min.w.max(1.0), limits.min.h.max(1.0)),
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
    pub fn zoom(&self, crop: Crop) -> f64 {
        let crop = self.limited(crop);
        let shown = self.shown(crop.turn);
        (shown.w / crop.rect.w).min(shown.h / crop.rect.h)
    }

    /// `crop` at `zoom` about its middle, its shape kept. The zoom stays between 1 and the most
    /// the least size allows. A zoom that isn't a number keeps the crop.
    pub fn zoomed(&self, crop: Crop, zoom: f64) -> Crop {
        let crop = self.limited(crop);
        if zoom.is_nan() {
            return crop;
        }
        let shown = self.shown(crop.turn);
        let r = crop.rect;
        let ratio = self.aspect.unwrap_or(r.w / r.h);
        let full = largest(shown, Some(ratio));
        let least = self.least(shown);
        let least_w = least.w.max(least.h * ratio).min(full.w);
        let zoom = zoom.min(full.w / least_w).max(1.0);
        let size = Size::new(full.w / zoom, full.h / zoom);
        Crop {
            rect: centered(shown, r, size),
            ..crop
        }
    }

    /// `crop` after the photo turns a quarter clockwise, or back. The crop turns with the photo,
    /// and a flip on one side becomes a flip on the other. At a fixed ratio it keeps its zoom and
    /// its middle instead of its shape.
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
        let Some(aspect) = self.aspect else {
            return self.limited(turned);
        };
        let shown = self.shown(turned.turn);
        let full = largest(shown, Some(aspect));
        let zoom = self.zoom(crop).min(full.w / self.least(shown).w);
        let size = Size::new(full.w / zoom, full.h / zoom);
        Crop {
            rect: centered(shown, rect, size),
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
                rect: Rect::new(shown.w - r.x - r.w, r.y, r.w, r.h),
                flip_x: !crop.flip_x,
                ..crop
            },
            Orientation::Vertical => Crop {
                rect: Rect::new(r.x, shown.h - r.y - r.h, r.w, r.h),
                flip_y: !crop.flip_y,
                ..crop
            },
        }
    }

    /// `crop` within the limits, for a crop from a resize, from the app's storage, or from before a
    /// new ratio. A crop in whole pixels, inside the photo, at least the least size within half a
    /// pixel and at the ratio within the rounding to whole pixels stays as it is. Any other changes
    /// about its middle: it shrinks to the ratio inside itself, grows to the least size or shrinks
    /// to the photo, and moves inside the photo, in whole pixels. One whose rect isn't finite is
    /// the crop the photo starts with, at its turn and flips. So `limited` of its own result
    /// changes nothing.
    pub fn limited(&self, crop: Crop) -> Crop {
        let shown = self.shown(crop.turn);
        let r = crop.rect;
        if !r.is_finite() {
            return Crop {
                rect: self.first(crop.turn),
                ..crop
            };
        }
        if self.keeps(shown, r) {
            return crop;
        }
        let least = self.least(shown);
        let most = largest(shown, self.aspect);
        let size = match self.aspect {
            None => Size::new(r.w.max(least.w).min(most.w), r.h.max(least.h).min(most.h)),
            Some(aspect) => {
                let w = match on_ratio(r.w, r.h, aspect) {
                    true => r.w,
                    false => r.w.min(r.h * aspect),
                };
                let w = w.max(least.w).min(most.w);
                Size::new(w, w / aspect)
            }
        };
        Crop {
            rect: centered(shown, r, size),
            ..crop
        }
    }

    /// Where the photo and `crop` show in a viewport `viewport` points in size, with the photo as
    /// large as fits it. `None` when the viewport has no room, as when a side isn't finite and
    /// above 0.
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

    /// The least crop on a photo that shows `shown`, at the ratio, and never larger than the
    /// largest. With no aspect, each side is at least its least size and the photo's side over the
    /// most zoom, as vercel's `smallest`.
    fn least(&self, shown: Size) -> Size {
        let most = largest(shown, self.aspect);
        match self.aspect {
            None => Size::new(
                self.min.w.max(shown.w / self.max_zoom).min(most.w),
                self.min.h.max(shown.h / self.max_zoom).min(most.h),
            ),
            Some(aspect) => {
                let w = (self.min.w)
                    .max(self.min.h * aspect)
                    .max(most.w / self.max_zoom)
                    .min(most.w);
                Size::new(w, w / aspect)
            }
        }
    }

    /// Whether `limited` keeps `r` on a photo that shows `shown`.
    fn keeps(&self, shown: Size, r: Rect) -> bool {
        let least = self.least(shown);
        let whole = [r.x, r.y, r.w, r.h]
            .iter()
            .all(|&v| snap_half_up(v, 1.0) == v);
        let inside = r.x >= 0.0 && r.y >= 0.0 && r.right() <= shown.w && r.bottom() <= shown.h;
        let large = r.w >= least.w - 0.5 && r.h >= least.h - 0.5;
        let shaped = self.aspect.is_none_or(|a| on_ratio(r.w, r.h, a));
        whole && inside && large && shaped
    }

    /// The crop a photo starts with at `turn`, as vercel's `initialCrop` in a box.
    fn first(&self, turn: Turn) -> Rect {
        let shown = self.shown(turn);
        let full = largest(shown, self.aspect);
        let least = self.least(shown);
        let inset = (least.w / full.w).max(least.h / full.h).clamp(0.8, 1.0);
        let middle = Rect::new(0.0, 0.0, shown.w, shown.h);
        centered(shown, middle, Size::new(full.w * inset, full.h * inset))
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

/// The largest crop at `ratio` on a photo that shows `shown`, which zoom 1 crops.
fn largest(shown: Size, ratio: Option<f64>) -> Size {
    match ratio {
        None => shown,
        Some(ratio) => {
            let w = shown.w.min(shown.h * ratio);
            Size::new(w, w / ratio)
        }
    }
}

/// A crop of `size` about the middle of `around`, in whole pixels and inside the photo. The size
/// rounds first, so the place keeps it inside.
fn centered(shown: Size, around: Rect, size: Size) -> Rect {
    let w = snap_half_up(size.w, 1.0).max(1.0).min(shown.w);
    let h = snap_half_up(size.h, 1.0).max(1.0).min(shown.h);
    let middle = around.center();
    let x = snap_half_up(middle.x - size.w / 2.0, 1.0);
    let y = snap_half_up(middle.y - size.h / 2.0, 1.0);
    Rect::new(
        x.max(0.0).min(shown.w - w),
        y.max(0.0).min(shown.h - h),
        w,
        h,
    )
}

/// Whether `w` by `h` is a size at `aspect` rounded to whole pixels: each side within half a
/// pixel of a size at the ratio.
fn on_ratio(w: f64, h: f64, aspect: f64) -> bool {
    (w - h * aspect).abs() <= (1.0 + aspect) / 2.0 + 1e-9 * (1.0 + w.abs())
}
