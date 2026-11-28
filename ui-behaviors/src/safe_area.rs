//! Points and rects are the host's window points, the same space for both. Time is seconds on
//! the host's clock.

/// A point in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// The horizontal position, growing to the right.
    pub x: f32,
    /// The vertical position, growing downward.
    pub y: f32,
}

/// A laid-out rect in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub w: f32,
    /// The height.
    pub h: f32,
}

impl Rect {
    /// From `[x, y, w, h]`, as hosts report layout.
    pub const fn from_xywh([x, y, w, h]: [f32; 4]) -> Self {
        Rect { x, y, w, h }
    }

    /// Edges count as inside.
    pub fn contains(self, p: Point) -> bool {
        (self.x..=self.x + self.w).contains(&p.x) && (self.y..=self.y + self.h).contains(&p.y)
    }
}

/// The triangle's pad above and below the submenu's near edge.
pub const EDGE_PAD: f32 = 8.0;
/// The slack for "still closing in": a point may sit this much farther from the near
/// edge than the last one.
pub const PROGRESS_SLACK: f32 = 1.0;

/// One crossing toward an open submenu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeArea {
    apex: Point,
    last: Point,
    rests_at: Option<f64>,
}

/// What a pointer position means for the crossing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Verdict {
    /// Inside the triangle and closing in: rows under the pointer change nothing.
    Holds,
    /// In the submenu: the crossing is over, and nothing takes over.
    Arrived,
    /// Outside the triangle, moving away, or rested out: the row under the pointer takes over.
    Left,
}

impl SafeArea {
    /// The pointer left the open submenu's trigger row at `apex`.
    pub fn start(apex: Point) -> Self {
        SafeArea {
            apex,
            last: apex,
            rests_at: None,
        }
    }

    /// The pointer moved to `p` at `now`, with the submenu laid out at `submenu`.
    ///
    /// The triangle runs from the apex to the submenu's near edge: its left edge when the
    /// submenu starts at or right of the apex, else its right edge. A move holds when it is
    /// inside the triangle and no more than [`PROGRESS_SLACK`] farther from that edge than the
    /// last move. A move that holds re-arms the rest timer to `now + rest`. A move into the
    /// submenu is [`Verdict::Arrived`]. Any other move, and any move once the timer ran out, is
    /// [`Verdict::Left`]. After either the area is spent and the caller drops it.
    pub fn track(&mut self, p: Point, submenu: Rect, now: f64, rest: f64) -> Verdict {
        if submenu.contains(p) {
            self.rests_at = None;
            return Verdict::Arrived;
        }
        let rested = self.expired(now);
        let near = if submenu.x >= self.apex.x {
            submenu.x
        } else {
            submenu.x + submenu.w
        };
        let inside = in_triangle(
            self.apex,
            Point {
                x: near,
                y: submenu.y - EDGE_PAD,
            },
            Point {
                x: near,
                y: submenu.y + submenu.h + EDGE_PAD,
            },
            p,
        );
        let closing_in = (near - p.x).abs() <= (near - self.last.x).abs() + PROGRESS_SLACK;
        self.last = p;
        if rested || !inside || !closing_in {
            self.rests_at = None;
            return Verdict::Left;
        }
        self.rests_at = Some(now + rest);
        Verdict::Holds
    }

    /// When the area gives up if the pointer stays put. `None` before the first move that held.
    pub fn rests_at(self) -> Option<f64> {
        self.rests_at
    }

    /// Whether the pointer has rested out the timer at `now`.
    pub fn expired(self, now: f64) -> bool {
        self.rests_at.is_some_and(|due| now >= due)
    }
}

/// Whether `p` is inside the triangle `a b c`, edges and corners included. A triangle with no
/// area holds only the points of its longest side.
pub fn in_triangle(a: Point, b: Point, c: Point, p: Point) -> bool {
    let side =
        |from: Point, to: Point| (p.x - to.x) * (from.y - to.y) - (from.x - to.x) * (p.y - to.y);
    let sides = [side(a, b), side(b, c), side(c, a)];
    let mixed = sides.iter().any(|s| *s < 0.0) && sides.iter().any(|s| *s > 0.0);
    let span = |of: fn(Point) -> f32| {
        let (low, high) = [a, b, c]
            .into_iter()
            .map(of)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
        (low..=high).contains(&of(p))
    };
    !mixed && span(|point| point.x) && span(|point| point.y)
}
