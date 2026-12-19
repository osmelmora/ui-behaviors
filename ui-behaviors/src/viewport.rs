//! The part of a canvas that a pane shows, for a canvas larger than the screen: a node editor, a
//! whiteboard or a map. It pans and zooms, as vercel's `createViewport`
//! (`packages/core/src/foundation/canvas/viewport.ts`), and turns a point in the pane into a
//! point on the canvas and back. Items keep plain positions however far the user has scrolled.
//!
//! Two spaces meet here, both with y growing downward:
//!
//! - **Pane points** count from the pane's top left corner, at the size the screen shows. A
//!   pointer, a wheel and a [`Padding`] are in pane points. So is the `pane` that a method takes:
//!   `Rect::new(0.0, 0.0, w, h)` for a pane `w` wide and `h` high, or the part of it that nothing
//!   covers.
//! - **Canvas points** are the items' own. The host draws the canvas's origin at
//!   [`Viewport::to_pane`] of `(0, 0)`, scaled by [`Viewport::zoom`] about its top left corner.
//!
//! The app stores the viewport and reads it to draw. Each method that changes it returns whether
//! anything changed, except [`Viewport::on_key`], which returns whether the key was its own. The
//! keys follow vercel: `+` and `=` zoom in, `-` and `_` zoom out, and `0` goes back to 100%, all
//! about the pane's center.
//!
//! A rect, a point or a number that isn't finite changes nothing. For [`Viewport::fit`] and
//! [`Viewport::reveal`], neither does a rect with a negative size, nor a pane without room, such
//! as one that isn't laid out yet.
//!
//! A viewport is `Send` and `Sync`, and every call is O(1).
//!
//! # Example
//!
//! ```
//! use ui_behaviors::viewport::{Padding, Viewport};
//! use ui_behaviors::{Point, Rect};
//!
//! let pane = Rect::new(0.0, 0.0, 400.0, 300.0);
//! let mut view = Viewport::default();
//!
//! // Zooming keeps the canvas point under the pointer in place.
//! let pointer = Point::new(100.0, 50.0);
//! assert!(view.zoom_to(2.0, pointer));
//! assert_eq!(view.to_canvas(pointer), Point::new(100.0, 50.0));
//! assert_eq!(view.visible(pane), Rect::new(50.0, 25.0, 200.0, 150.0));
//!
//! // Keyboard focus went to a card off to the right, so the canvas pans just enough to show it.
//! let card = Rect::new(400.0, 50.0, 60.0, 40.0);
//! assert!(view.reveal(card, pane, Padding::REVEAL));
//! assert_eq!(view.to_pane(Point::new(card.right(), card.y)), Point::new(376.0, 50.0));
//! // It's in view now, so nothing moves.
//! assert!(!view.reveal(card, pane, Padding::REVEAL));
//! ```
//!
//! # Differences from vercel
//!
//! - The position is the canvas point at the pane's top left corner ([`Viewport::origin`]).
//!   Vercel keeps the canvas's offset in screen pixels, which is [`Viewport::to_pane`] of
//!   `(0, 0)` here.
//! - A point is in pane points. Vercel takes and returns client pixels, and reads the pane's box
//!   from the page. Here the host passes the pane with each call.
//! - The host handles the wheel, the pinch and the drag, and calls [`Viewport::pan_by`] and
//!   [`Viewport::zoom_to`]. It announces the new zoom when a key changed it, which vercel's
//!   `keydown` does itself.
//! - A change carries no reason, and the app can't refuse one.
//! - A pane without room changes nothing. Vercel fits the content at the least zoom there.
//! - The limits are fixed when the viewport is made, and one that isn't finite and above 0 counts
//!   as its default. Vercel reads `minZoom` and `maxZoom` at each change and uses them as given.
//! - Left out: `bindFindable`, which follows the browser's find in page, and `style`, which is
//!   CSS.

use crate::geometry::{Point, Rect};
use crate::{KeyName, KeyPress};

/// How far a viewport zooms. A value that isn't finite and above 0 counts as its default, and a
/// `max` below `min` wins over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// The least zoom. Default: 0.1.
    pub min: f64,
    /// The greatest zoom. Default: 4.
    pub max: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { min: 0.1, max: 4.0 }
    }
}

impl Limits {
    fn usable(self) -> Self {
        let or = |limit: f64, default: f64| {
            if limit.is_finite() && limit > 0.0 {
                limit
            } else {
                default
            }
        };
        let Limits { min, max } = Limits::default();
        Limits {
            min: or(self.min, min),
            max: or(self.max, max),
        }
    }

    fn clamp(self, zoom: f64) -> f64 {
        zoom.max(self.min).min(self.max)
    }
}

/// Room to keep clear inside each edge of a pane, in pane points, around what
/// [`Viewport::fit`] and [`Viewport::reveal`] show. Give one side more, such as the `bottom`,
/// for a toolbar that covers it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    /// Inside the top edge.
    pub top: f64,
    /// Inside the right edge.
    pub right: f64,
    /// Inside the bottom edge.
    pub bottom: f64,
    /// Inside the left edge.
    pub left: f64,
}

impl Padding {
    /// What vercel's `fit` keeps clear by default: 32 points on every side.
    pub const FIT: Padding = Padding::all(32.0);
    /// What vercel's `reveal` keeps clear by default: 24 points on every side.
    pub const REVEAL: Padding = Padding::all(24.0);

    /// The same room on every side.
    pub const fn all(points: f64) -> Self {
        Padding {
            top: points,
            right: points,
            bottom: points,
            left: points,
        }
    }

    /// What `pane` leaves between its edges, where a side may come out negative. `None` when the
    /// pane has no room of its own or a number isn't finite.
    fn inside(self, pane: Rect) -> Option<Rect> {
        let room = Rect::new(
            pane.x + self.left,
            pane.y + self.top,
            pane.w - self.left - self.right,
            pane.h - self.top - self.bottom,
        );
        (pane.w > 0.0 && pane.h > 0.0 && pane.is_finite() && room.is_finite()).then_some(room)
    }
}

/// What part of a canvas a pane shows: the canvas point at its top left corner, and the zoom. The
/// app stores it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    origin: Point,
    zoom: f64,
    limits: Limits,
}

impl Default for Viewport {
    /// The canvas's origin at the pane's top left corner, at 100%, zooming from 10% to 400%.
    fn default() -> Self {
        Viewport::new(Limits::default())
    }
}

impl Viewport {
    /// The canvas's origin at the pane's top left corner, at 100% or the nearest zoom `limits`
    /// allow.
    pub fn new(limits: Limits) -> Self {
        let limits = limits.usable();
        Viewport {
            origin: Point::default(),
            zoom: limits.clamp(1.0),
            limits,
        }
    }

    /// The canvas point at the pane's top left corner.
    pub fn origin(&self) -> Point {
        self.origin
    }

    /// How large the canvas is drawn: 1 is 100%, and 2 is twice that.
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// How far the viewport zooms.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Goes to a place and a zoom the app kept, with the zoom kept within the limits.
    pub fn set(&mut self, origin: Point, zoom: f64) -> bool {
        if !origin.is_finite() || !zoom.is_finite() {
            return false;
        }
        let next = Viewport {
            origin,
            zoom: self.limits.clamp(zoom),
            limits: self.limits,
        };
        let changed = next != *self;
        *self = next;
        changed
    }

    /// The canvas point drawn at `pane`.
    pub fn to_canvas(&self, pane: Point) -> Point {
        Point::new(
            self.origin.x + pane.x / self.zoom,
            self.origin.y + pane.y / self.zoom,
        )
    }

    /// Where the pane draws `canvas`.
    pub fn to_pane(&self, canvas: Point) -> Point {
        Point::new(
            (canvas.x - self.origin.x) * self.zoom,
            (canvas.y - self.origin.y) * self.zoom,
        )
    }

    /// The part of the canvas that `pane` shows.
    pub fn visible(&self, pane: Rect) -> Rect {
        let Point { x, y } = self.to_canvas(Point::new(pane.x, pane.y));
        Rect::new(x, y, pane.w / self.zoom, pane.h / self.zoom)
    }

    /// Moves the canvas under the pane by `dx` and `dy` pane points. A positive `dx` moves it to
    /// the right, as a drag to the right does.
    pub fn pan_by(&mut self, dx: f64, dy: f64) -> bool {
        self.set(self.to_canvas(Point::new(-dx, -dy)), self.zoom)
    }

    /// Zooms to `zoom`, kept within the limits, and keeps the canvas point drawn at `keep` where
    /// it is: the pointer for a wheel or a pinch, or the pane's center for a button.
    pub fn zoom_to(&mut self, zoom: f64, keep: Point) -> bool {
        let next = self.limits.clamp(zoom);
        // At a limit, the sum below could still move the origin by a rounding step.
        if !zoom.is_finite() || next == self.zoom {
            return false;
        }
        let still = self.to_canvas(keep);
        let origin = Point::new(still.x - keep.x / next, still.y - keep.y / next);
        self.set(origin, next)
    }

    /// Shows `content` whole, centered in what `padding` leaves of `pane`, and zooms in no
    /// further than `max_zoom`. Content narrower or lower than 1 canvas point counts as 1. Where
    /// the least zoom still doesn't fit it, its center shows.
    pub fn fit(&mut self, content: Rect, pane: Rect, padding: Padding, max_zoom: f64) -> bool {
        let Some(room) = padding.inside(pane) else {
            return false;
        };
        if !content.is_finite_with_nonnegative_size() || !max_zoom.is_finite() {
            return false;
        }
        let (w, h) = (content.w.max(1.0), content.h.max(1.0));
        let zoom = self
            .limits
            .clamp((room.w / w).min(room.h / h).min(max_zoom));
        let (middle, center) = (
            Rect::new(content.x, content.y, w, h).center(),
            room.center(),
        );
        let origin = Point::new(middle.x - center.x / zoom, middle.y - center.y / zoom);
        self.set(origin, zoom)
    }

    /// Pans the least that shows `item`, a rect on the canvas, inside what `padding` leaves of
    /// `pane`. Along an axis where the item is larger than that, its middle shows. An item in
    /// view already moves nothing.
    pub fn reveal(&mut self, item: Rect, pane: Rect, padding: Padding) -> bool {
        let Some(room) = padding.inside(pane) else {
            return false;
        };
        if !item.is_finite_with_nonnegative_size() {
            return false;
        }
        let seen = self.visible(room);
        let origin = Point::new(
            self.origin.x + past(item.x, item.right(), seen.x, seen.right()),
            self.origin.y + past(item.y, item.bottom(), seen.y, seen.bottom()),
        );
        self.set(origin, self.zoom)
    }

    /// A key pressed on the pane. `+` and `=` zoom in by a quarter, `-` and `_` take that back,
    /// and `0` goes to 100%, about the center of `pane`. Returns whether the key was one of them,
    /// even when the zoom stays, as at a limit. A key with Alt, ⌘ or Control isn't.
    pub fn on_key(&mut self, key: &KeyPress<'_>, pane: Rect) -> bool {
        let KeyName::Text(text) = key.key else {
            return false;
        };
        let mods = key.mods;
        if mods.alt || mods.primary || mods.secondary {
            return false;
        }
        let zoom = match text {
            "+" | "=" => self.zoom * 1.25,
            "-" | "_" => self.zoom * 0.8,
            "0" => 1.0,
            _ => return false,
        };
        self.zoom_to(zoom, pane.center());
        true
    }
}

/// How far an axis's view moves so that `low..high` is within `from..to`.
fn past(low: f64, high: f64, from: f64, to: f64) -> f64 {
    if high - low > to - from {
        (low + high) / 2.0 - (from + to) / 2.0
    } else if low < from {
        low - from
    } else if high > to {
        high - to
    } else {
        0.0
    }
}
