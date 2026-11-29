//! Points and rects in one 2D space, in `f64`. The x axis grows to the right and the y axis
//! grows downward. A host that lays out in `f32` converts at its boundary with
//! [`Point::from_f32`] and [`Rect::from_xywh_f32`].

/// A point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// The horizontal position, growing to the right.
    pub x: f64,
    /// The vertical position, growing downward.
    pub y: f64,
}

impl Point {
    /// The point at `x`, `y`.
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// From a host's `[x, y]` in `f32`.
    pub fn from_f32([x, y]: [f32; 2]) -> Self {
        Point::new(f64::from(x), f64::from(y))
    }

    /// Whether both coordinates are finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// The squared distance to `other`, for comparing distances without a square root.
    pub fn distance_squared(self, other: Point) -> f64 {
        let (dx, dy) = (self.x - other.x, self.y - other.y);
        dx * dx + dy * dy
    }

    /// The distance to `other`.
    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// A rect by its top left corner and its size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub w: f64,
    /// The height.
    pub h: f64,
}

impl Rect {
    /// The rect with its top left corner at `x`, `y`, `w` wide and `h` high.
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Rect { x, y, w, h }
    }

    /// From `[x, y, w, h]`, as hosts report layout.
    pub const fn from_xywh([x, y, w, h]: [f64; 4]) -> Self {
        Rect::new(x, y, w, h)
    }

    /// From a host's `[x, y, w, h]` in `f32`.
    pub fn from_xywh_f32([x, y, w, h]: [f32; 4]) -> Self {
        Rect::new(f64::from(x), f64::from(y), f64::from(w), f64::from(h))
    }

    /// Whether the corner and the size are all finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.w.is_finite() && self.h.is_finite()
    }

    pub(crate) fn is_finite_with_nonnegative_size(self) -> bool {
        self.is_finite() && self.w >= 0.0 && self.h >= 0.0
    }

    /// The right edge.
    pub fn right(self) -> f64 {
        self.x + self.w
    }

    /// The bottom edge.
    pub fn bottom(self) -> f64 {
        self.y + self.h
    }

    /// The point halfway across and halfway down.
    pub fn center(self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Whether `p` is inside. Edges count as inside. A rect that isn't finite, or has a
    /// negative width or height, contains nothing, and no rect contains a point that isn't
    /// finite.
    pub fn contains(self, p: Point) -> bool {
        self.is_finite_with_nonnegative_size()
            && p.is_finite()
            && p.x >= self.x
            && p.x <= self.right()
            && p.y >= self.y
            && p.y <= self.bottom()
    }

    /// Whether the two rects overlap. Touching edges count as overlap. A rect that isn't
    /// finite, or has a negative width or height, overlaps nothing.
    pub fn intersects(self, other: Rect) -> bool {
        self.is_finite_with_nonnegative_size()
            && other.is_finite_with_nonnegative_size()
            && self.x <= other.right()
            && other.x <= self.right()
            && self.y <= other.bottom()
            && other.y <= self.bottom()
    }
}
