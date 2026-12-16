//! Time axis: where spans of time fall on a ruler, the ruler's ticks at round times, and times as
//! text. It is for a waterfall of requests or trace spans.
//!
//! A port of the time math of `waterfall-time.ts` in vercel-labs/ui. Every time is a number of
//! milliseconds on one clock of the app's, such as the time since a page started to load. It is a
//! value with no keys, focus or drawing of its own.
//!
//! Count from the start of what you show, and not from 1970. An `f64` that large holds no time
//! shorter than about a quarter of a microsecond, so such a span would have no length.
//!
//! # A waterfall
//!
//! vercel's Waterfall is a widget. Here an app makes one from a [`Tree`](crate::Tree) of its spans:
//!
//! - [`TimeRange::place`] says where a row's bar starts and how long it is.
//! - [`TimeRange::ticks`] gives the axis above the rows. Hide it from assistive technology, since
//!   each row says its own times.
//! - [`Outline::label`](crate::Outline::label) puts the times in the row's label after its name, as
//!   in `app.js, starts at 192 ms, lasts 410 ms`. A screen reader reads them with the row, and
//!   typing still finds the row by its name. Draw the name alone.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::time_axis::{TimeRange, duration_text};
//!
//! // When each request starts and how long it lasts.
//! let requests = [("index.html", 0.0, 180.0), ("app.js", 200.0, 500.0), ("user", 700.0, 100.0)];
//! let range = TimeRange::covering(requests.iter().map(|&(_, start, lasts)| (start, lasts)));
//! let range = range.unwrap();
//!
//! let (_, start, lasts) = requests[1];
//! assert_eq!(range.place(start, lasts), (0.25, 0.625));
//! let label = format!(
//!     "app.js, starts at {}, lasts {}",
//!     duration_text(start),
//!     duration_text(lasts),
//! );
//! assert_eq!(label, "app.js, starts at 200 ms, lasts 500 ms");
//!
//! let ticks: Vec<String> = range.ticks(4).into_iter().map(|tick| tick.text).collect();
//! assert_eq!(ticks, ["0 ms", "200 ms", "400 ms", "600 ms"]);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! The waterfall:
//!
//! - A `Tree` row is one stop, and its label says what the cells say. vercel's rows are those of a
//!   `treegrid`, whose Left and Right also walk a row's cells.
//! - A `Tree` takes neither Page Up nor Page Down, where vercel moves by a page of rows.
//!
//! The time math:
//!
//! - Ticks on an axis in minutes fall on round minutes. vercel's are round in milliseconds, so five
//!   minutes there read `0.8 min`, `1.7 min` and `2.5 min`, and here `1 min`, `2 min` and `3 min`.
//! - No two ticks read the same. vercel writes six decimals at most, so on a 50 microsecond axis
//!   ten minutes in, three of its ticks read `10 min`.
//! - A tick at the very start of the range always shows. vercel loses it when a division rounds
//!   up, as `0.07 / 0.01` does.
//! - [`TimeRange::ticks`] gives no ticks when asked for none, where vercel gives one.
//! - Places run from 0 to 1 and aren't rounded. vercel's are percentages with four decimals.
//! - [`TimeRange::covering`] gives `None` without spans, where vercel gives a range from 0 to 0. It
//!   leaves out a span whose start or duration isn't finite, which spoils vercel's whole range.
//! - Text is English. vercel writes a time in the page's language or a format of the app's. For
//!   another language, an app writes its own text from [`Tick::at`].
//! - Text has no minus sign on a zero, where vercel writes `-0 ms`.
//! - vercel's mark, such as a line where the page is ready, says whether its time is outside the
//!   range. Here the app compares it with [`TimeRange::start`] and [`TimeRange::end`].

use crate::number::{self, Separators};

/// A stretch of time from a start to an end that is never before it, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeRange {
    start: f64,
    end: f64,
}

/// One tick of an axis, from [`TimeRange::ticks`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Tick {
    /// The time it marks, in milliseconds.
    pub at: f64,
    /// Where it sits on the axis, as [`TimeRange::fraction`] says.
    pub fraction: f64,
    /// The time in English, such as `1.5 sec`. Every tick of an axis has the same unit.
    pub text: String,
}

impl TimeRange {
    /// The range from `start` to `end`. `None` when `end` is before `start`, and when either one or
    /// the time between them isn't finite.
    pub fn new(start: f64, end: f64) -> Option<TimeRange> {
        let length = end - start;
        (length.is_finite() && length >= 0.0).then_some(TimeRange { start, end })
    }

    /// The range from the earliest start to the latest end of spans, each a start and a duration.
    /// `None` without spans.
    ///
    /// A negative duration counts as 0. A span whose start or duration isn't finite is left out.
    pub fn covering(spans: impl IntoIterator<Item = (f64, f64)>) -> Option<TimeRange> {
        let (start, end) = spans
            .into_iter()
            .filter(|(start, duration)| start.is_finite() && duration.is_finite())
            .fold(
                (f64::INFINITY, f64::NEG_INFINITY),
                |(first, last), (start, duration)| {
                    (first.min(start), last.max(start + duration.max(0.0)))
                },
            );
        TimeRange::new(start, end)
    }

    /// When the range starts.
    pub fn start(&self) -> f64 {
        self.start
    }

    /// When the range ends.
    pub fn end(&self) -> f64 {
        self.end
    }

    /// Where the time `at` falls between the range's start, 0, and its end, 1. A time before the
    /// range gives 0, and one after it gives 1. In a range with no length every time gives 0.
    ///
    /// Measure it from the edge the axis starts at: the left one, or the right one in a window laid
    /// out right to left.
    pub fn fraction(&self, at: f64) -> f64 {
        let length = self.end - self.start;
        if length > 0.0 && !at.is_nan() {
            ((at - self.start) / length).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Where the bar of a span starts on the axis, as [`TimeRange::fraction`] says, and how much of
    /// the axis it covers, from 0 to 1.
    ///
    /// The bar is cut at the range's ends, so a span outside the range has length 0. So does one
    /// with no duration or a negative one. To show such a span, draw its bar at least a point or
    /// two wide.
    pub fn place(&self, start: f64, duration: f64) -> (f64, f64) {
        let offset = self.fraction(start);
        let end = self.fraction(start + duration.max(0.0));
        (offset, end - offset)
    }

    /// Ticks at round times inside the range, at most `most` of them, in order.
    ///
    /// They are 1, 2 or 5 times a power of ten apart, in the one unit that they all read in. That
    /// is milliseconds, seconds or minutes, by the range's time furthest from 0. No two read the
    /// same.
    ///
    /// Draw a tick's text after it. Each tick has the space of a step after it before the next tick
    /// or the end of the axis. A range with room for a single round time gives that tick alone,
    /// with the space that is left. With `most` at 1 there can be no round time in the range, and
    /// so no tick. A range with no length has one tick, at its start. So does one whose steps would
    /// be too small for an `f64` to tell apart that far from 0.
    pub fn ticks(&self, most: usize) -> Vec<Tick> {
        if most == 0 {
            return Vec::new();
        }
        let furthest = self.start.abs().max(self.end.abs());
        let unit = Unit::of(furthest);
        let least = (self.end - self.start) / unit.milliseconds / (most as f64 + 1.0);
        // Steps closer than two `f64`s could round to one time, and the search for the first tick
        // below would never move.
        let distinct = 2.0 * f64::EPSILON * furthest / unit.milliseconds;
        // Zero for a range with no length, which has no step.
        if !least.is_normal() || least < distinct {
            return vec![Tick {
                at: self.start,
                fraction: 0.0,
                text: duration_text(self.start),
            }];
        }
        let power = least.log10().floor() as i32;
        let decimals = power.min(0).unsigned_abs();
        let (up, down) = (10f64.powi(power.max(0)), 10f64.powi(decimals as i32));
        let factor = [1.0, 2.0, 5.0]
            .into_iter()
            .find(|factor| factor * up / down >= least)
            .unwrap_or(10.0);
        // The one rounding is the division at the end, so the third step of 0.1 is 0.3, and never
        // 0.30000000000000004.
        let time = |step: f64, unit: f64| step * factor * up * unit / down;
        let at = |step: f64| time(step, unit.milliseconds);
        // A sum of times can miss a round one by its last digit: 0.1 + 0.2 starts just past 0.3.
        let noise = at(1.0) * 1e-9;
        let start = (self.start - noise).max(f64::MIN);
        let end = (self.end + noise).min(f64::MAX);
        let first = (self.start / at(1.0)).floor();
        (0u64..)
            .map(|i| first + i as f64)
            .skip_while(|&step| at(step) < start)
            .take(most)
            .enumerate()
            .take_while(|&(i, step)| at(if i == 0 { step } else { step + 1.0 }) <= end)
            .map(|(_, step)| Tick {
                at: at(step),
                fraction: self.fraction(at(step)),
                text: unit.text(time(step, 1.0), decimals as usize),
            })
            .collect()
    }
}

/// A time or a duration in English: milliseconds up to a second, as in `340 ms`, then seconds up to
/// a minute, as in `1.25 sec`, and minutes from there, as in `1.5 min`. A time that isn't finite
/// gives an empty string.
///
/// Milliseconds under 10 and minutes have one decimal at most, and seconds have two.
pub fn duration_text(milliseconds: f64) -> String {
    if !milliseconds.is_finite() {
        return String::new();
    }
    let unit = Unit::of(milliseconds);
    unit.text(milliseconds / unit.milliseconds, unit.decimals)
}

struct Unit {
    name: &'static str,
    milliseconds: f64,
    /// The most decimals a time on its own has in this unit.
    decimals: usize,
}

impl Unit {
    /// The unit a time of this many milliseconds reads in.
    fn of(milliseconds: f64) -> Unit {
        let (name, milliseconds, decimals) = match milliseconds.abs() {
            size if size < 10.0 => ("ms", 1.0, 1),
            size if size < 1000.0 => ("ms", 1.0, 0),
            size if size < 60_000.0 => ("sec", 1000.0, 2),
            _ => ("min", 60_000.0, 1),
        };
        Unit {
            name,
            milliseconds,
            decimals,
        }
    }

    /// `value` of this unit with at most `decimals` decimals.
    fn text(&self, value: f64, decimals: usize) -> String {
        let english = Separators::new('.', Some(',')).expect("separators `parse` reads back");
        let number = number::format(value, decimals, english);
        let short = match decimals {
            0 => &number,
            _ => number.trim_end_matches('0').trim_end_matches('.'),
        };
        format!("{short} {}", self.name)
    }
}
