//! A [`Grid`] holds the values a numeric control steps through, and [`parse`] and [`format()`]
//! read and write those values as text with a locale's separators.
//!
//! Every `f64` here stands for its shortest decimal form, the digits it was written with. So
//! `0.1` is one tenth, and not the binary fraction nearest it. A grid counts its values in
//! whole steps from `min` on those digits, and derives each value from its count. Three steps
//! of `0.1` from `0` give `0.3`, never `0.30000000000000004`, and a value on the grid stays on
//! it after any number of steps.
//!
//! Rust's standard library has no locale data, so the app passes the two characters its locale
//! writes numbers with ([`Separators`]). [`format()`] writes a fixed number of decimals with them,
//! and [`parse`] reads that text back.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::number::{self, Grid, Separators};
//!
//! let grid = Grid::new(0.0, 5000.0, 0.5).unwrap();
//! let german = Separators::new(',', Some('.')).unwrap();
//!
//! let typed = number::parse("1.234,7", german).unwrap();
//! let value = grid.snap(typed);
//! assert_eq!(number::format(value, grid.decimals(), german), "1.234,5");
//!
//! let value = grid.step_by(value, 1);
//! assert_eq!(value, 1235.0);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Text. vercel reads and writes through `Intl.NumberFormat`, with currency, percent and unit
//!   text, compact forms, a locale's own digits and its plural words. Here text has a sign,
//!   digits and the app's two separators, and digit groups have three digits. [`parse`] still
//!   reads the full-width digits and signs East Asian input methods commit. It reads no accounting
//!   parentheses and no trailing minus sign.
//! - Reading. [`parse`] skips U+0085 as a space, where vercel refuses the text. [`parse`] refuses
//!   a group separator after the decimal point, where vercel reads `1.2’3` in `de-CH` as `1.23`.
//!   [`parse`] reads a decimal as small as `1e-103` exactly, where vercel rounds it to 100
//!   decimals and gets `0`.
//! - Writing. [`format()`] groups every whole part longer than three digits, where some locales
//!   group only from five digits, so Spanish `1234,50` is `1.234,50` here. It writes the ASCII
//!   `-`, where locales such as Swedish write `−`. It rounds the shortest decimal form, where
//!   `Intl` rounds the binary value, so `1e15 + 0.25` to two decimals is `1,000,000,000,000,000.30`
//!   here and `1,000,000,000,000,000.20` in vercel.
//! - Zeros. [`format()`] keeps trailing zeros, and writes no minus sign on a zero.
//! - Exactness. vercel counts steps to 15 significant digits and rounds each result to the
//!   decimals of `min` or the step, whichever has more. A grid here counts whole steps as integers
//!   on exact decimals. A value computed with float noise, such as `0.1 + 0.2`, is off the grid for
//!   [`Grid::step_by`], where vercel takes it as `0.3`. [`Grid::snap`] puts it on the grid.
//! - Bounds. vercel takes infinite bounds and starts the grid at 0 without a `min`. [`Grid::new`]
//!   needs finite bounds and at most `i32::MAX` steps.
//! - Keys. [`step_from_key`] returns `None` for a key with the primary or secondary modifier,
//!   which vercel leaves to its caller. It has no input-method check, since a [`KeyPress`]
//!   carries no composition state, and [`Arrows`] has no form for Left and Right alone.
//! - Left out, since no widget here uses them: snap points and easing (`scrubTo`), log and custom
//!   scales, `wrap`, `clamp` and `roundTo`, number ranges as text, and a number's formatted parts.

use std::cmp::Ordering;

use crate::{KeyName, KeyPress, LayoutDirection, Orientation};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tick(pub(crate) u32);

#[derive(Clone, Copy, Debug)]
struct Decimal {
    mantissa: i128,
    exponent: i32,
}

impl Decimal {
    fn of(x: f64) -> Option<Self> {
        let text = x.is_finite().then(|| format!("{x:e}"))?;
        let (digits, exponent) = text.split_once('e')?;
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        Some(Decimal {
            mantissa: format!("{whole}{fraction}").parse().ok()?,
            exponent: exponent.parse::<i32>().ok()? - fraction.len() as i32,
        })
    }

    fn in_units_of(self, power: i32) -> Option<i128> {
        if self.mantissa == 0 {
            return Some(0);
        }
        let shift = u32::try_from(self.exponent - power).ok()?;
        self.mantissa.checked_mul(10i128.checked_pow(shift)?)
    }

    /// The exponent one place below this decimal's, where half of it is a whole number.
    fn exponent_for_halves(self) -> i32 {
        self.exponent - 1
    }

    fn places(self) -> usize {
        if self.mantissa == 0 {
            0
        } else {
            self.exponent.saturating_neg().max(0) as usize
        }
    }
}

/// How many decimal places `value` is written with: 2 for `0.25`, 7 for `1e-7` and 0 for
/// `100`. It is 0 for a value that isn't finite.
pub fn decimals_of(value: f64) -> usize {
    Decimal::of(value).map_or(0, Decimal::places)
}

/// A grid the bounds and the step can't make. [`Grid::new`] returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GridError {
    /// A bound, the step or the span between the bounds isn't finite.
    NonFinite,
    /// `max` is below `min`.
    ReversedRange,
    /// The step isn't above zero.
    NonPositiveStep,
    /// More than `i32::MAX` steps fit between `min` and `max`.
    TooManySteps,
    /// The bounds and the step differ too much in scale to count the steps exactly.
    UnresolvableStep,
    /// The step isn't above the gap between neighbouring `f64`s at the grid's largest value, so
    /// two neighbouring values could be the same `f64`.
    StepBelowPrecision,
}

impl std::fmt::Display for GridError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GridError::NonFinite => "a bound, the step or the span is not finite",
            GridError::ReversedRange => "max is below min",
            GridError::NonPositiveStep => "the step must be above zero",
            GridError::TooManySteps => "more than i32::MAX steps fit between min and max",
            GridError::UnresolvableStep => {
                "the bounds and the step differ too much in scale to count steps exactly"
            }
            GridError::StepBelowPrecision => {
                "the step is too fine for f64 to tell neighbouring values apart"
            }
        })
    }
}

impl std::error::Error for GridError {}

/// The values `min + k × step` for whole `k` from 0 to the most steps that fit at or below
/// `max`. `max` is on the grid only when a step lands on it: `1..10` by `2` ends at 9.
///
/// A value is on the grid when it equals one of these values as an `f64`. Each value is the
/// `f64` nearest its exact decimal, however many steps led to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    min: f64,
    max: f64,
    step: f64,
    base: i128,
    unit: i128,
    unit_zeros: u32,
    exponent: i32,
    last: Tick,
    decimals: usize,
}

impl Grid {
    /// The grid from `min` by `step` up to `max`, or the [`GridError`] that refuses it.
    pub fn new(min: f64, max: f64, step: f64) -> Result<Self, GridError> {
        let [Some(low), Some(high), Some(by)] = [min, max, step].map(Decimal::of) else {
            return Err(GridError::NonFinite);
        };
        if !(max - min).is_finite() {
            return Err(GridError::NonFinite);
        }
        if step <= 0.0 {
            return Err(GridError::NonPositiveStep);
        }
        if max < min {
            return Err(GridError::ReversedRange);
        }
        let exponent = [low, high, by]
            .into_iter()
            .filter(|d| d.mantissa != 0)
            .map(Decimal::exponent_for_halves)
            .min()
            .expect("the step is not zero");
        let (Some(base), Some(top), Some(unit)) = (
            low.in_units_of(exponent),
            high.in_units_of(exponent),
            by.in_units_of(exponent),
        ) else {
            return Err(GridError::UnresolvableStep);
        };
        let span = top
            .checked_sub(base)
            .filter(|span| span.checked_add(unit).is_some())
            .ok_or(GridError::UnresolvableStep)?;
        let count = span / unit;
        let last = u32::try_from(count)
            .ok()
            .filter(|&n| i32::try_from(n).is_ok())
            .ok_or(GridError::TooManySteps)?;
        let grid = Grid {
            min,
            max,
            step,
            base,
            unit,
            unit_zeros: (by.exponent - exponent) as u32,
            exponent,
            last: Tick(last),
            decimals: low.places().max(by.places()),
        };
        let largest = min.abs().max(grid.end().abs());
        // `f64::MAX` has no `f64` above it, and isn't a power of two, so the gap below it is as
        // wide.
        let spacing = if largest < f64::MAX {
            largest.next_up() - largest
        } else {
            largest - largest.next_down()
        };
        if last > 0 && step <= spacing {
            return Err(GridError::StepBelowPrecision);
        }
        Ok(grid)
    }

    /// The lowest value, where the grid starts.
    pub fn min(&self) -> f64 {
        self.min
    }

    /// The `max` the grid was made with, which [`Grid::end`] reaches only when a step lands on
    /// it.
    pub fn max(&self) -> f64 {
        self.max
    }

    /// The distance between two adjacent values.
    pub fn step(&self) -> f64 {
        self.step
    }

    /// The highest value on the grid, at or below [`Grid::max`].
    pub fn end(&self) -> f64 {
        self.value(self.last)
    }

    /// How many steps the grid has. Values run from `min` to `min + steps × step`.
    pub fn steps(&self) -> u32 {
        self.last.0
    }

    /// The decimal places `min` and `step` are written with, which every value on the grid
    /// needs: 1 for a step of `0.1`. [`format()`] with this many decimals writes every value on
    /// the grid without rounding.
    pub fn decimals(&self) -> usize {
        self.decimals
    }

    /// The value on the grid nearest `value`, the greater of two equally near. A value below
    /// `min` gives `min`, and one above [`Grid::end`] gives the end. NaN gives NaN.
    pub fn snap(&self, value: f64) -> f64 {
        if value.is_nan() {
            return value;
        }
        self.value(self.nearest(value))
    }

    /// The value `steps` steps from `value`, up for a positive count and down for a negative
    /// one, kept between `min` and [`Grid::end`].
    ///
    /// A value off the grid takes its first step to the grid value beside it, as HTML's
    /// `stepUp()` and `stepDown()` do. With a step of 1, 1.5 steps up to 2 and down to 1, and
    /// zero steps round it up to 2. A value beyond an end counts its steps from where it is,
    /// so with `min` 0 one step up from -3 gives 0 and five give 2. An infinity gives the end it
    /// points to, and NaN gives NaN.
    pub fn step_by(&self, value: f64, steps: i64) -> f64 {
        if value.is_nan() {
            return value;
        }
        let k = self.count(value);
        let from = match self.value_at(k).and_then(|at| value.partial_cmp(&at)) {
            Some(Ordering::Greater) if steps <= 0 => k.saturating_add(1),
            Some(Ordering::Less) if steps > 0 => k.saturating_sub(1),
            _ => k,
        };
        let to = from
            .saturating_add(i128::from(steps))
            .clamp(0, i128::from(self.last.0));
        self.value(Tick(to as u32))
    }

    pub(crate) fn value(&self, tick: Tick) -> f64 {
        self.value_at(i128::from(tick.0))
            .expect("a decimal within the finite bounds")
    }

    pub(crate) fn nearest(&self, value: f64) -> Tick {
        Tick(self.count(value).clamp(0, i128::from(self.last.0)) as u32)
    }

    fn count(&self, value: f64) -> i128 {
        let Some(Decimal { mantissa, exponent }) = Decimal::of(value) else {
            return if value > 0.0 { i128::MAX } else { i128::MIN };
        };
        // ⌊(value − min + step / 2) / step⌋ in units. The powers of ten the value shares with
        // the unit are divided out first, so a value far past an end fits an `i128`.
        let shift = exponent - self.exponent;
        let (whole, zeros) = match u32::try_from(shift) {
            Ok(up) => {
                let zeros = up.min(self.unit_zeros);
                let whole = mantissa.saturating_mul(10i128.saturating_pow(up - zeros));
                (whole, zeros)
            }
            Err(_) => {
                let whole = match 10i128.checked_pow(shift.unsigned_abs()) {
                    Some(divisor) => mantissa.div_euclid(divisor),
                    None => mantissa.signum().min(0),
                };
                (whole, 0)
            }
        };
        let scale = 10i128.pow(zeros);
        let by_digits = whole
            .saturating_add((self.unit / 2 - self.base).div_euclid(scale))
            .div_euclid(self.unit / scale);
        // A tick's `f64` can have shortest digits nearer the next tick, so a value equal to a
        // tick's `f64` reads as that tick.
        [
            by_digits,
            by_digits.saturating_sub(1),
            by_digits.saturating_add(1),
        ]
        .into_iter()
        .find(|&k| (0..=i128::from(self.last.0)).contains(&k) && self.value_at(k) == Some(value))
        .unwrap_or(by_digits)
    }

    fn value_at(&self, count: i128) -> Option<f64> {
        // `count × unit + base`, written as the digits above and below the unit's zeros, so a
        // tick far past an end needs no integer wider than an `i128`.
        let scale = 10i128.pow(self.unit_zeros);
        let high = count
            .checked_mul(self.unit / scale)?
            .checked_add(self.base.div_euclid(scale))?;
        let low = self.base.rem_euclid(scale);
        let (sign, high, low) = match (high < 0, low) {
            (false, _) => ("", high, low),
            (true, 0) => ("-", high, low),
            (true, _) => ("-", high + 1, scale - low),
        };
        let (digits, zeros) = (high.unsigned_abs(), self.unit_zeros as usize);
        format!("{sign}{digits}{low:0zeros$}e{}", self.exponent)
            .parse()
            .ok()
    }
}

/// The two characters a locale writes numbers with: `.` and `,` in English, `,` and `.` in
/// German. The app passes them, since Rust's standard library has no locale data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Separators {
    decimal: char,
    group: Option<char>,
}

impl Separators {
    /// `decimal` between the whole part and the fraction, and `group` between groups of three
    /// digits in the whole part, or `None` for no groups.
    ///
    /// `None` when [`parse`] couldn't read back what [`format()`] writes with them. That is when
    /// either one is an ASCII digit, `+` or `-`, or a character [`parse`] reads as an ASCII one: a
    /// full-width digit, sign, comma or period, the minus sign `−`, the figure dash `‒`, the en
    /// dash `–`, the small plus sign `﹢` or the small hyphen-minus `﹣`. It is also when
    /// `decimal` is a character [`parse`] skips, or one [`parse`] would take for a group
    /// separator.
    pub fn new(decimal: char, group: Option<char>) -> Option<Self> {
        let plain = |c: char| fold(c) == c && !c.is_ascii_digit() && c != '-' && c != '+';
        let separators = Separators { decimal, group };
        let readable = plain(decimal)
            && group.is_none_or(plain)
            && !is_skipped(decimal)
            && !separators.is_group(decimal);
        readable.then_some(separators)
    }

    /// The character between the whole part and the fraction.
    pub fn decimal(self) -> char {
        self.decimal
    }

    /// The character between groups of three digits, or `None` for no groups.
    pub fn group(self) -> Option<char> {
        self.group
    }

    fn is_group(self, c: char) -> bool {
        let apostrophe = |c: char| c == '\'' || c == CURLY_APOSTROPHE;
        self.group
            .is_some_and(|group| c == group || (apostrophe(group) && apostrophe(c)))
    }

    fn is_decimal(self, c: char) -> bool {
        c == self.decimal || (c == '.' && !self.is_group('.'))
    }
}

const CURLY_APOSTROPHE: char = '\u{2019}';
const FULL_WIDTH_ZERO: char = '\u{FF10}';
const FULL_WIDTH_NINE: char = '\u{FF19}';
const FULL_WIDTH_PLUS_SIGN: char = '\u{FF0B}';
const FULL_WIDTH_COMMA: char = '\u{FF0C}';
const FULL_WIDTH_HYPHEN_MINUS: char = '\u{FF0D}';
const FULL_WIDTH_FULL_STOP: char = '\u{FF0E}';
const FULL_WIDTH_OFFSET: u32 = FULL_WIDTH_ZERO as u32 - '0' as u32;
const MINUS_SIGN: char = '\u{2212}';
const FIGURE_DASH: char = '\u{2012}';
const EN_DASH: char = '\u{2013}';
const SMALL_PLUS_SIGN: char = '\u{FE62}';
const SMALL_HYPHEN_MINUS: char = '\u{FE63}';
const ZERO_WIDTH_NO_BREAK_SPACE: char = '\u{FEFF}';
const LEFT_TO_RIGHT_MARK: char = '\u{200E}';
const RIGHT_TO_LEFT_MARK: char = '\u{200F}';
const ARABIC_LETTER_MARK: char = '\u{061C}';
const LEFT_TO_RIGHT_EMBEDDING: char = '\u{202A}';
const RIGHT_TO_LEFT_OVERRIDE: char = '\u{202E}';
const LEFT_TO_RIGHT_ISOLATE: char = '\u{2066}';
const POP_DIRECTIONAL_ISOLATE: char = '\u{2069}';

fn fold(c: char) -> char {
    match c {
        FULL_WIDTH_ZERO..=FULL_WIDTH_NINE
        | FULL_WIDTH_PLUS_SIGN
        | FULL_WIDTH_COMMA
        | FULL_WIDTH_HYPHEN_MINUS
        | FULL_WIDTH_FULL_STOP => char::from_u32(c as u32 - FULL_WIDTH_OFFSET).unwrap_or(c),
        MINUS_SIGN | FIGURE_DASH | EN_DASH | SMALL_HYPHEN_MINUS => '-',
        SMALL_PLUS_SIGN => '+',
        _ => c,
    }
}

fn is_skipped(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            ZERO_WIDTH_NO_BREAK_SPACE
                | LEFT_TO_RIGHT_MARK
                | RIGHT_TO_LEFT_MARK
                | ARABIC_LETTER_MARK
                | LEFT_TO_RIGHT_EMBEDDING..=RIGHT_TO_LEFT_OVERRIDE
                | LEFT_TO_RIGHT_ISOLATE..=POP_DIRECTIONAL_ISOLATE
        )
}

struct Reading {
    negative: bool,
    number: String,
    has_digit: bool,
}

fn read(text: &str, separators: Separators) -> Option<Reading> {
    let mut reading = Reading {
        negative: false,
        number: String::new(),
        has_digit: false,
    };
    let (mut started, mut point) = (false, false);
    for c in text.chars().map(fold).filter(|&c| !is_skipped(c)) {
        let first = !started;
        started = true;
        if first && (c == '-' || c == '+') {
            reading.negative = c == '-';
        } else if separators.is_group(c) {
            if point {
                return None;
            }
        } else if separators.is_decimal(c) {
            if point {
                return None;
            }
            point = true;
            reading.number.push('.');
        } else if c.is_ascii_digit() {
            reading.has_digit = true;
            reading.number.push(c);
        } else {
            return None;
        }
    }
    Some(reading)
}

/// The number `text` writes with `separators`: `"1,234.5"` in English and `"1.234,5"` in
/// German are both 1234.5. `None` for text that isn't a number, or one too large for an `f64`.
///
/// The text holds an optional `-` or `+`, then digits with at most one decimal point. Group
/// separators may stand anywhere before the decimal point and none after it. `.` is a decimal
/// point too wherever it doesn't separate groups. [`parse`] skips spaces, the zero-width
/// no-break space, the left-to-right, right-to-left and Arabic letter marks, and the
/// bidirectional embeddings, overrides and isolates (U+202A to U+202E, U+2066 to U+2069). It reads
/// full-width digits, signs, commas and periods, the minus sign `−`, the figure and en dashes,
/// and the small plus sign and hyphen-minus as their ASCII forms. A zero has no minus sign.
pub fn parse(text: &str, separators: Separators) -> Option<f64> {
    let reading = read(text, separators).filter(|r| r.has_digit)?;
    let magnitude: f64 = reading.number.parse().ok()?;
    let value = if reading.negative && magnitude != 0.0 {
        -magnitude
    } else {
        magnitude
    };
    value.is_finite().then_some(value)
}

/// Whether `text` could still become a number that [`parse`] reads, as someone types it:
/// `""`, `"-"` and `"1."` all could. A minus sign makes it `false` unless `allow_negative`.
///
/// It checks the characters and their order, not the range, so digits too many for an `f64`
/// still give `true`.
pub fn is_partial(text: &str, separators: Separators, allow_negative: bool) -> bool {
    read(text, separators).is_some_and(|r| allow_negative || !r.negative)
}

/// `value` with `decimals` digits after the decimal separator and its whole part in groups of
/// three, such as `"1,234.50"`. It rounds the shortest decimal form of `value` half away from
/// zero, and a zero has no minus sign. A value that isn't finite gives an empty string.
///
/// It writes every one of the `decimals` digits. A count too large for a `String`'s capacity
/// panics, and a count the allocator can't serve aborts the process, as any allocation does.
pub fn format(value: f64, decimals: usize, separators: Separators) -> String {
    let Some(Decimal { mantissa, exponent }) = Decimal::of(value) else {
        return String::new();
    };
    let digits = mantissa.unsigned_abs().to_string();
    let shift = i128::from(exponent) + decimals as i128;
    let scaled = match usize::try_from(shift) {
        Ok(zeros) => digits + &"0".repeat(zeros),
        Err(_) => round_off(&digits, shift.unsigned_abs() as usize),
    };
    let scaled = format!("{scaled:0>width$}", width = decimals + 1);
    let (whole, fraction) = scaled.split_at(scaled.len() - decimals);
    let mut text = String::new();
    if mantissa < 0 && scaled.bytes().any(|b| b != b'0') {
        text.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if let Some(group) = separators.group
            && i > 0
            && (whole.len() - i) % 3 == 0
        {
            text.push(group);
        }
        text.push(digit);
    }
    if decimals > 0 {
        text.push(separators.decimal);
        text.push_str(fraction);
    }
    text
}

fn round_off(digits: &str, drop: usize) -> String {
    let Some(keep) = digits.len().checked_sub(drop) else {
        return "0".into();
    };
    let (kept, dropped) = digits.split_at(keep);
    let mut kept = kept.as_bytes().to_vec();
    if dropped.as_bytes()[0] >= b'5' {
        match kept.iter().rposition(|&d| d != b'9') {
            Some(i) => {
                kept[i] += 1;
                kept[i + 1..].fill(b'0');
            }
            None => {
                kept.fill(b'0');
                kept.insert(0, b'1');
            }
        }
    }
    String::from_utf8(kept).expect("ASCII digits")
}

/// Which arrow keys step a number, and which way Left and Right go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrows {
    /// Up and Down only. Left and Right stay with a text caret, as in a spin button.
    UpDown,
    /// All four, as on a slider. Up and Right step up, and Down and Left step down. A horizontal
    /// control in a window laid out right to left swaps Left and Right.
    All {
        /// Which way the control lies.
        orientation: Orientation,
        /// Which way the window is laid out.
        dir: LayoutDirection,
    },
}

/// How far a [`Move`] steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// The step, for a plain arrow.
    Step,
    /// The large step, for Shift with an arrow, Page Up and Page Down.
    Large,
    /// The small step, for Alt with an arrow.
    Small,
}

/// What a key asks of a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// A step of this size toward the highest value.
    Up(Size),
    /// A step of this size toward the lowest value.
    Down(Size),
    /// The lowest value, for Home.
    Min,
    /// The highest value, for End.
    Max,
}

/// The move `key` asks of a numeric control, as the WAI-ARIA slider and spin button patterns
/// map keys, or `None` for a key the control leaves alone.
///
/// Up steps up and Down steps down, and so do Right and Left when `arrows` takes them. Shift
/// with an arrow takes the large step, and Alt the small one. Page Up and Page Down take the
/// large step, and Home and End go to the lowest and highest values. A key with the primary or
/// secondary modifier is the app's, so it gives `None`.
pub fn step_from_key(key: &KeyPress<'_>, arrows: Arrows) -> Option<Move> {
    if key.mods.primary || key.mods.secondary {
        return None;
    }
    let up = match key.key {
        KeyName::Home => return Some(Move::Min),
        KeyName::End => return Some(Move::Max),
        KeyName::PageUp => return Some(Move::Up(Size::Large)),
        KeyName::PageDown => return Some(Move::Down(Size::Large)),
        KeyName::Up => true,
        KeyName::Down => false,
        KeyName::Right | KeyName::Left => match arrows {
            Arrows::UpDown => return None,
            Arrows::All { orientation, dir } => {
                let reversed =
                    orientation == Orientation::Horizontal && dir == LayoutDirection::RightToLeft;
                (key.key == KeyName::Right) != reversed
            }
        },
        _ => return None,
    };
    let size = if key.mods.shift {
        Size::Large
    } else if key.mods.alt {
        Size::Small
    } else {
        Size::Step
    };
    Some(if up { Move::Up(size) } else { Move::Down(size) })
}
