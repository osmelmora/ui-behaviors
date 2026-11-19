//! vercel's safe area (`foundation/popups/safe-area.ts`) as plain geometry and time. While a
//! submenu is open and the pointer heads from its trigger row toward it, the rows it crosses on
//! the way take neither the highlight nor the submenu. The area is the triangle from where the
//! pointer left the trigger row to the submenu's near edge, padded 8 points above and below.
//! The pointer has to keep closing in on that edge, and the area expires once the pointer has
//! rested 300 ms.
//!
//! Points and rects are the host's window points, the same space for both. Time is seconds on
//! the host's clock.

/// A point in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// A laid-out rect in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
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

/// vercel's triangle pad above and below the submenu's near edge.
pub const EDGE_PAD: f32 = 8.0;
/// vercel's slack for "still closing in": a point may sit this much farther from the near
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
pub enum Verdict {
    /// Inside the triangle and closing in: rows under the pointer change nothing.
    Holds,
    /// Outside it, moving away, or rested out: the row under the pointer takes over.
    Gone,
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
    /// last move. A move that holds re-arms the rest timer to `now + rest`. Any other move, and
    /// any move once the timer ran out, is [`Verdict::Gone`]: the area is spent and the caller
    /// drops it.
    pub fn track(&mut self, p: Point, submenu: Rect, now: f64, rest: f64) -> Verdict {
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
            return Verdict::Gone;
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
