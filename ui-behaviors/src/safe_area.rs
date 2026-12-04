//! Points and rects are the host's window points, the same space for both. Time is seconds on
//! the host's clock.

use core::cmp::Ordering;

use crate::Orientation;
pub use crate::geometry::{Point, Rect};

/// The triangle's pad above and below the submenu's near edge.
pub const EDGE_PAD: f64 = 8.0;
/// The slack for "still closing in": a point may sit this much farther from the near
/// edge than the last one.
pub const PROGRESS_SLACK: f64 = 1.0;

/// One crossing toward an open submenu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeArea {
    apex: Point,
    last: Point,
    rests_at: Option<f64>,
    along: Orientation,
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
    /// The pointer left the open submenu's trigger row at `apex`, for a submenu beside the row.
    pub fn start(apex: Point) -> Self {
        SafeArea::start_along(apex, Orientation::Horizontal)
    }

    /// The pointer left an open menu's trigger at `apex`, heading `along` an axis to the menu:
    /// [`Orientation::Horizontal`] to a menu beside the trigger, as [`SafeArea::start`] does,
    /// and [`Orientation::Vertical`] to a menu below or above it, such as a horizontal
    /// menubar's. A vertical crossing is [`SafeArea::track`] with x and y swapped: its triangle
    /// runs from the apex to the menu's near top or bottom edge, padded [`EDGE_PAD`] past the
    /// menu's left and right, and closing in is measured down or up.
    pub fn start_along(apex: Point, along: Orientation) -> Self {
        let apex = transposed(apex, along);
        SafeArea {
            apex,
            last: apex,
            rests_at: None,
            along,
        }
    }

    /// The pointer moved to `p` at `now`, with the submenu laid out at `submenu`.
    ///
    /// The triangle runs from the apex to the submenu's near edge: its left edge when the
    /// submenu starts at or right of the apex, else its right edge. A move holds when it is
    /// inside the triangle and no more than [`PROGRESS_SLACK`] farther from that edge than the
    /// last move. A move that holds re-arms the rest timer to `now + rest`. A move into the
    /// submenu is [`Verdict::Arrived`], even once the timer ran out. A move outside it is
    /// [`Verdict::Left`] when it doesn't hold, when the timer ran out, or when the triangle's
    /// padded corners overflow. Every move is Left when the point or the submenu isn't finite,
    /// or when the submenu has a negative extent. After Arrived or Left the area is spent and
    /// the caller drops it.
    pub fn track(&mut self, p: Point, submenu: Rect, now: f64, rest: f64) -> Verdict {
        let (p, submenu) = (
            transposed(p, self.along),
            transposed_rect(submenu, self.along),
        );
        if !p.is_finite() || !submenu.is_finite_with_nonnegative_size() {
            self.rests_at = None;
            return Verdict::Left;
        }
        if submenu.contains(p) {
            self.rests_at = None;
            return Verdict::Arrived;
        }
        let rested = self.expired(now);
        let near = if submenu.x >= self.apex.x {
            submenu.x
        } else {
            submenu.right()
        };
        let inside = in_triangle(
            self.apex,
            Point::new(near, submenu.y - EDGE_PAD),
            Point::new(near, submenu.bottom() + EDGE_PAD),
            p,
        );
        let closing_in = closing_in(near, p.x, self.last.x);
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

fn transposed(p: Point, along: Orientation) -> Point {
    match along {
        Orientation::Horizontal => p,
        Orientation::Vertical => Point::new(p.y, p.x),
    }
}

fn transposed_rect(r: Rect, along: Orientation) -> Rect {
    match along {
        Orientation::Horizontal => r,
        Orientation::Vertical => Rect::new(r.y, r.x, r.h, r.w),
    }
}

fn closing_in(near: f64, p: f64, last: f64) -> bool {
    let mut excess = ExactSum::zero();
    excess.add_distance(near, p);
    excess.sub_distance(near, last);
    excess.sub(PROGRESS_SLACK);
    excess.sign() != Ordering::Greater
}

/// Whether `p` is inside the triangle `a b c`, edges and corners included. A triangle with no
/// area holds only the points of its longest side. No triangle holds anything when a point
/// isn't finite. The answer is exact for every finite point, at any scale.
pub fn in_triangle(a: Point, b: Point, c: Point, p: Point) -> bool {
    if ![a, b, c, p].iter().all(|point| point.is_finite()) {
        return false;
    }
    let span = |of: fn(Point) -> f64| {
        let (low, high) = [a, b, c]
            .into_iter()
            .map(of)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
        (low..=high).contains(&of(p))
    };
    if !(span(|point| point.x) && span(|point| point.y)) {
        return false;
    }
    let sides = [
        exact_orientation(p, a, b),
        exact_orientation(p, b, c),
        exact_orientation(p, c, a),
    ];
    !(sides.contains(&Ordering::Less) && sides.contains(&Ordering::Greater))
}

fn exact_orientation(p: Point, a: Point, b: Point) -> Ordering {
    let mut twice_area = ExactSum::zero();
    twice_area.add_cross(a, b);
    twice_area.add_cross(b, p);
    twice_area.add_cross(p, a);
    twice_area.sign()
}

const FRACTION_BITS: u32 = f64::MANTISSA_DIGITS - 1;
const EXPONENT_MASK: u64 = (1 << (u64::BITS - 1 - FRACTION_BITS)) - 1;
const EXPONENT_BIAS: i32 = f64::MAX_EXP - 1;
const SUBNORMAL_EXPONENT: i32 = f64::MIN_EXP - f64::MANTISSA_DIGITS as i32;
const LARGEST_EXPONENT: i32 = f64::MAX_EXP - f64::MANTISSA_DIGITS as i32;

const LOWEST: i32 = 2 * SUBNORMAL_EXPONENT;
const HIGHEST: i32 = 2 * LARGEST_EXPONENT;
const LIMBS: usize = (HIGHEST - LOWEST) as usize / 64 + 3;
const _: () = {
    let most_products: u32 = 6;
    let largest_sum_bits =
        (HIGHEST - LOWEST) as u32 + 2 * f64::MANTISSA_DIGITS + most_products.ilog2() + 1;
    assert!(largest_sum_bits <= LIMBS as u32 * 64);
};

struct ExactSum {
    uncarried_limbs_low_first: [i128; LIMBS],
}

impl ExactSum {
    fn zero() -> Self {
        ExactSum {
            uncarried_limbs_low_first: [0; LIMBS],
        }
    }

    fn add(&mut self, v: f64) {
        self.add_product(v, 1.0);
    }

    fn sub(&mut self, v: f64) {
        self.add(-v);
    }

    fn add_distance(&mut self, a: f64, b: f64) {
        self.add(a.max(b));
        self.sub(a.min(b));
    }

    fn sub_distance(&mut self, a: f64, b: f64) {
        self.sub(a.max(b));
        self.add(a.min(b));
    }

    fn add_cross(&mut self, u: Point, v: Point) {
        self.add_product(u.x, v.y);
        self.sub_product(u.y, v.x);
    }

    fn add_product(&mut self, x: f64, y: f64) {
        let ((mx, ex), (my, ey)) = (mantissa_and_exponent(x), mantissa_and_exponent(y));
        let negative = x.is_sign_negative() ^ y.is_sign_negative();
        let product = u128::from(mx) * u128::from(my);
        let at = (ex + ey - LOWEST) as usize;
        let (limb, shift) = (at / 64, at % 64);
        let low = u128::from(product as u64) << shift;
        let high = (product >> 64) << shift;
        for (limb, part) in [(limb, low), (limb + 1, high)] {
            for (limb, half) in [(limb, part as u64), (limb + 1, (part >> 64) as u64)] {
                let half = i128::from(half);
                self.uncarried_limbs_low_first[limb] += if negative { -half } else { half };
            }
        }
    }

    fn sub_product(&mut self, x: f64, y: f64) {
        self.add_product(-x, y);
    }

    fn sign(&self) -> Ordering {
        let (mut carry, mut nonzero) = (0_i128, false);
        for limb in self.uncarried_limbs_low_first {
            let v = limb + carry;
            carry = v >> 64;
            nonzero |= v as u64 != 0;
        }
        match carry.cmp(&0) {
            Ordering::Equal if nonzero => Ordering::Greater,
            sign => sign,
        }
    }
}

fn mantissa_and_exponent(v: f64) -> (u64, i32) {
    let bits = v.to_bits();
    let biased = (bits >> FRACTION_BITS) & EXPONENT_MASK;
    let fraction = bits & ((1 << FRACTION_BITS) - 1);
    match biased {
        0 => (fraction, SUBNORMAL_EXPONENT),
        _ => (
            fraction | 1 << FRACTION_BITS,
            biased as i32 - EXPONENT_BIAS - FRACTION_BITS as i32,
        ),
    }
}
