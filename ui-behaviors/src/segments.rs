//! Date and time fields typed in segments: a spin button for each of the year, month, day, hour,
//! minute, second and AM/PM, with the text between them. Digits fill a segment and focus moves on
//! when no other digit could follow. Arrows step a segment, and a whole date or time can be
//! pasted. One [`Segments`] serves a [`Date`], a [`Time`] and a [`DateTime`].
//!
//! The value is `None` until every segment is filled. A value before the minimum, after the
//! maximum or on an unavailable date stays as it was entered, and [`Segments::problem`] says what
//! is wrong with it. While a segment could take another digit the value waits, so typing 2026
//! changes it once. The digits settle when focus leaves, on Enter, or on any other change.
//!
//! The host draws the [`Layout`]'s parts in order and one text field for each [`Segment`]. It
//! tells the model which segment has focus, passes on the text each field takes and the keys it
//! hears, carries out the [`Outcome`] and writes every [`Segment::text`] back.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::date::{Date, FieldOrder};
//! use ui_behaviors::segments::{Layout, Segments, Unit};
//! use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods};
//!
//! let mut due = Segments::new(Layout::date(FieldOrder::Mdy, "/"), None);
//! due.focused(Unit::Month);
//! // 1 could become 10, 11 or 12, so the month waits for the next digit.
//! assert_eq!(due.typed(Unit::Month, "1").focus, None);
//! assert_eq!(due.typed(Unit::Month, "1").focus, Some(Unit::Day));
//! assert_eq!(due.typed(Unit::Day, "4").focus, Some(Unit::Year));
//! let typed = due.typed(Unit::Year, "2026");
//! assert_eq!(typed.changed, Some(Date::new(2026, 11, 4)));
//!
//! let up = KeyPress { key: KeyName::Up, mods: Mods::NONE, repeat: false, now: 0.0 };
//! let stepped = due.on_key(Unit::Day, &up, LayoutDirection::LeftToRight, None);
//! assert_eq!(stepped.changed, Some(Date::new(2026, 11, 5)));
//! assert_eq!(due.segment(Unit::Day).unwrap().text, "05");
//! ```
//!
//! # Limits
//!
//! - A pasted time reads in ISO 8601 only, such as `14:30`. `2:45 PM` can be typed but not pasted,
//!   as in vercel.
//! - A typed year is the year as written: 26 is the year 26, as in vercel.
//! - With a minimum after the maximum, such as 22:00 to 06:00, every value has a problem.
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Values. vercel's are ISO strings that hold the units the field shows. Here a value is a
//!   [`Date`], a [`Time`] or a [`DateTime`], and a unit the layout leaves out is 0.
//! - Locale. vercel reads the order, the separators, the clock and the names of AM and PM from
//!   `Intl`. Here the app gives them in a [`Layout`], and names the segments itself.
//! - Bounds. vercel's date and time field takes a date alone as a bound, for the whole day. Here a
//!   bound has the value's own type, so the app writes the start or the end of the day.
//! - Today. vercel reads the system's clock. Here the app passes today's date, and without it an
//!   empty date segment starts at its first or last number, as a time segment does.
//! - Normalizing. vercel reads an input method's text and a pasted numeric date through Unicode
//!   NFKC. Here only full-width forms become ASCII, as in [`crate::otp`], in all typed and pasted
//!   text, so a full-width `１４：３０` pastes too.
//! - Pasting. A numeric date reads as [`crate::date::parse_numeric`] says, without month names.
//!   vercel also reads ISO text with nothing on one side of its `T`. Text with a `:` is never a
//!   numeric date here, where vercel reads `12:30` as December 30.
//! - AM and PM. Text is compared with the names whole before it is read letter by letter, so an
//!   input method can commit `오후`. vercel reads the last letter alone, which starts neither name
//!   there. In a date without a time a letter does nothing, where vercel's settles the digits
//!   being typed on a 12-hour clock.
//! - Separators. One typed after a digit moved focus on is ignored, as in vercel, but not once the
//!   new segment was stepped, set or emptied, where vercel ignores it still. One typed after AM or PM
//!   moved focus on is ignored too, where vercel's skips the hour of `오후 2:45`.
//! - Replaced text. Text that replaces a segment's starts it over. vercel adds its digits to the
//!   ones being typed, since a browser replaces the selected segment on every digit.
//! - Focus. Text for a segment without focus fills that segment alone and settles at once, as an
//!   assistive technology's does. vercel moves focus on from any segment.
//! - Assistive technology. It can step a segment and set its number, which a browser's text input
//!   passes on to nobody.
//! - The day's range. While a year is being typed, February has 29 days. vercel's range follows
//!   the digits so far, though it keeps the 29th as this does.
//! - A new layout. A partly filled field empties. vercel keeps its numbers, and reads an hour
//!   from the other clock as it was typed.
//! - Callbacks. A change has no reason and can't be cancelled, and the app's own writes report
//!   nothing.
//! - Left out: forms (`name`, `required`, validation messages, reset and a restored page).

use std::fmt::{self, Debug, Display};
use std::marker::PhantomData;

use crate::date::{self, Date, Field, FieldOrder, Matcher};
use crate::otp::narrow;
use crate::time::{DateTime, DayPeriod, Time};
use crate::{KeyName, KeyPress, LayoutDirection};

/// What a segment holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    /// The year, from 1 to 9999.
    Year,
    /// The month, from 1 to 12.
    Month,
    /// The day, from 1 to the month's last.
    Day,
    /// The hour, from 0 to 23, or from 1 to 12 on a 12-hour clock.
    Hour,
    /// The minute, from 0 to 59.
    Minute,
    /// The second, from 0 to 59.
    Second,
    /// The half of the day on a 12-hour clock: 0 for AM and 1 for PM.
    DayPeriod,
}

const UNITS: [Unit; 7] = [
    Unit::Year,
    Unit::Month,
    Unit::Day,
    Unit::Hour,
    Unit::Minute,
    Unit::Second,
    Unit::DayPeriod,
];

impl Unit {
    /// How many digits fill the segment.
    fn digits(self) -> usize {
        match self {
            Unit::Year => 4,
            _ => 2,
        }
    }

    /// How far Page Up and Page Down step, as vercel's `pageSteps`.
    fn page(self) -> i32 {
        match self {
            Unit::Year => 5,
            Unit::Month | Unit::Hour => 3,
            Unit::Day => 7,
            Unit::Minute | Unit::Second => 15,
            Unit::DayPeriod => 1,
        }
    }
}

/// One piece of a field, in the order it's drawn.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The segment for a unit.
    Unit(Unit),
    /// Text between segments, such as `/`. The host hides it from assistive technology.
    Literal(String),
}

/// The smallest unit a time shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    /// The hour alone.
    Hour,
    /// The hour and the minute.
    Minute,
    /// The hour, the minute and the second.
    Second,
}

/// The clock a time's hour is on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Clock {
    /// Hours from 0 to 23, with no AM/PM segment.
    TwentyFour,
    /// Hours from 1 to 12, with an AM/PM segment.
    Twelve {
        /// What the segment shows for AM, in the app's language.
        am: String,
        /// What the segment shows for PM, in the app's language.
        pm: String,
    },
}

mod sealed {
    use crate::date::Date;
    use crate::time::{DateTime, Time};

    /// A value as the date and the time its segments show.
    pub trait Sealed: Sized {
        const DATE: bool;
        const TIME: bool;
        fn split(self) -> (Option<Date>, Option<Time>);
        /// The value of the halves it needs, or `None` without one of them. A date without a time
        /// is midnight.
        fn join(date: Option<Date>, time: Option<Time>) -> Option<Self>;
    }

    impl Sealed for Date {
        const DATE: bool = true;
        const TIME: bool = false;
        fn split(self) -> (Option<Date>, Option<Time>) {
            (Some(self), None)
        }
        fn join(date: Option<Date>, _: Option<Time>) -> Option<Self> {
            date
        }
    }

    impl Sealed for Time {
        const DATE: bool = false;
        const TIME: bool = true;
        fn split(self) -> (Option<Date>, Option<Time>) {
            (None, Some(self))
        }
        fn join(_: Option<Date>, time: Option<Time>) -> Option<Self> {
            time
        }
    }

    impl Sealed for DateTime {
        const DATE: bool = true;
        const TIME: bool = true;
        fn split(self) -> (Option<Date>, Option<Time>) {
            (Some(self.date), Some(self.time))
        }
        fn join(date: Option<Date>, time: Option<Time>) -> Option<Self> {
            Some(DateTime {
                date: date?,
                time: time.unwrap_or(Time::MIN),
            })
        }
    }
}

/// What a field of segments holds: a [`Date`], a [`Time`] or a [`DateTime`]. No other type can
/// be one.
pub trait Value: Copy + Ord + Debug + Display + sealed::Sealed + 'static {}

impl Value for Date {}
impl Value for Time {}
impl Value for DateTime {}

/// Why [`Layout::custom`] refused its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayoutError {
    /// The value needs this unit, and no part shows it. A 12-hour clock needs
    /// [`Unit::DayPeriod`], and a second needs its minute.
    Missing(Unit),
    /// The value or the clock has no such unit.
    Extra(Unit),
    /// Two parts show this unit.
    Repeated(Unit),
}

impl Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::Missing(unit) => write!(f, "the layout needs a {unit:?} segment"),
            LayoutError::Extra(unit) => write!(f, "the layout can't have a {unit:?} segment"),
            LayoutError::Repeated(unit) => write!(f, "the layout has two {unit:?} segments"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Which segments a field of `V` has, in which order, the text between them, and its clock. It
/// always has every segment a `V` needs, once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout<V> {
    parts: Vec<Part>,
    clock: Clock,
    value: PhantomData<V>,
}

impl Layout<Date> {
    /// A date in `order` with `separator` between its segments, such as `/`.
    pub fn date(order: FieldOrder, separator: &str) -> Self {
        Layout {
            parts: separated(&date_units(order), separator),
            clock: Clock::TwentyFour,
            value: PhantomData,
        }
    }
}

impl Layout<Time> {
    /// A time down to `precision`, with `:` between its numbers, and AM or PM last after a space.
    pub fn time(clock: Clock, precision: Precision) -> Self {
        let units: &[Unit] = match precision {
            Precision::Hour => &[Unit::Hour],
            Precision::Minute => &[Unit::Hour, Unit::Minute],
            Precision::Second => &[Unit::Hour, Unit::Minute, Unit::Second],
        };
        let mut parts = separated(units, ":");
        if let Clock::Twelve { .. } = clock {
            parts.extend([Part::Literal(" ".into()), Part::Unit(Unit::DayPeriod)]);
        }
        Layout {
            parts,
            clock,
            value: PhantomData,
        }
    }
}

impl Layout<DateTime> {
    /// `date`, then `between`, such as `, `, then `time`.
    pub fn date_time(date: Layout<Date>, between: &str, time: Layout<Time>) -> Self {
        let mut parts = date.parts;
        parts.push(Part::Literal(between.into()));
        parts.extend(time.parts);
        Layout {
            parts,
            clock: time.clock,
            value: PhantomData,
        }
    }
}

impl<V: Value> Layout<V> {
    /// Any other order, such as Korean's AM or PM before the hour. A date has no clock, and takes
    /// either.
    ///
    /// A numeric date pastes in the order of the date's segments when that is a [`FieldOrder`].
    /// In any other order only ISO 8601 pastes.
    ///
    /// ```
    /// use ui_behaviors::segments::{Clock, Layout, LayoutError, Part, Unit};
    /// use ui_behaviors::time::Time;
    ///
    /// let korean = Clock::Twelve { am: "오전".into(), pm: "오후".into() };
    /// let mut parts = vec![
    ///     Part::Unit(Unit::DayPeriod),
    ///     Part::Literal(" ".into()),
    ///     Part::Unit(Unit::Hour),
    ///     Part::Literal(":".into()),
    ///     Part::Unit(Unit::Minute),
    /// ];
    /// assert!(Layout::<Time>::custom(parts.clone(), korean.clone()).is_ok());
    /// parts.remove(0);
    /// assert_eq!(
    ///     Layout::<Time>::custom(parts, korean),
    ///     Err(LayoutError::Missing(Unit::DayPeriod)),
    /// );
    /// ```
    pub fn custom(parts: Vec<Part>, clock: Clock) -> Result<Self, LayoutError> {
        let layout = Layout {
            parts,
            clock: if V::TIME { clock } else { Clock::TwentyFour },
            value: PhantomData,
        };
        for unit in UNITS {
            let allowed = match unit {
                Unit::Year | Unit::Month | Unit::Day => V::DATE,
                Unit::Hour | Unit::Minute | Unit::Second => V::TIME,
                Unit::DayPeriod => matches!(layout.clock, Clock::Twelve { .. }),
            };
            let needed = match unit {
                Unit::Minute => allowed && layout.has(Unit::Second),
                Unit::Second => false,
                _ => allowed,
            };
            match layout.units().filter(|&shown| shown == unit).count() {
                0 if needed => return Err(LayoutError::Missing(unit)),
                0 => {}
                _ if !allowed => return Err(LayoutError::Extra(unit)),
                1 => {}
                _ => return Err(LayoutError::Repeated(unit)),
            }
        }
        Ok(layout)
    }

    /// The segments and the text between them, in the order they're drawn.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    fn units(&self) -> impl Iterator<Item = Unit> + '_ {
        self.parts.iter().filter_map(|part| match part {
            Part::Unit(unit) => Some(*unit),
            Part::Literal(_) => None,
        })
    }

    fn has(&self, unit: Unit) -> bool {
        self.units().any(|shown| shown == unit)
    }

    /// The segment `offset` after `unit`, or before it for a negative one.
    fn beside(&self, unit: Unit, offset: isize) -> Option<Unit> {
        let at = self.units().position(|shown| shown == unit)?;
        self.units().nth(at.checked_add_signed(offset)?)
    }

    /// The order of the date's segments, when it is one a numeric date can be read in.
    fn field_order(&self) -> Option<FieldOrder> {
        [FieldOrder::Dmy, FieldOrder::Mdy, FieldOrder::Ymd]
            .into_iter()
            .find(|&order| {
                let dated = self
                    .units()
                    .filter(|unit| matches!(unit, Unit::Year | Unit::Month | Unit::Day));
                dated.eq(date_units(order))
            })
    }

    /// What `number` shows as: a name for AM and PM, else padded with zeros.
    fn text(&self, unit: Unit, number: u16) -> String {
        match (unit, &self.clock) {
            (Unit::DayPeriod, Clock::Twelve { am, .. }) if number == 0 => am.clone(),
            (Unit::DayPeriod, Clock::Twelve { pm, .. }) => pm.clone(),
            _ => format!("{number:0width$}", width = unit.digits()),
        }
    }

    /// vercel's `typePeriod`: AM, 0, or PM, 1, when `text` starts its name, in the app's language
    /// or in English. Where it starts both of the app's names, like the P of Malay's PG and PTG,
    /// English decides.
    fn period(&self, text: &str) -> Option<u16> {
        let Clock::Twelve { am, pm } = &self.clock else {
            return None;
        };
        if !text.starts_with(char::is_alphabetic) {
            return None;
        }
        let text = text.to_lowercase();
        let starts = |name: &str| name.to_lowercase().starts_with(&text);
        let own = !(starts(am) && starts(pm));
        if (own && starts(am)) || starts("am") {
            Some(0)
        } else if (own && starts(pm)) || starts("pm") {
            Some(1)
        } else {
            None
        }
    }

    /// The number each segment shows for `value`.
    fn numbers(&self, value: V) -> Numbers {
        let (date, time) = value.split();
        let mut numbers = Numbers::default();
        for unit in self.units() {
            let twelve = matches!(self.clock, Clock::Twelve { .. });
            numbers[unit as usize] = match unit {
                Unit::Year => date.map(Date::year),
                Unit::Month => date.map(|date| date.month().into()),
                Unit::Day => date.map(|date| date.day().into()),
                Unit::Hour if twelve => time.map(|time| time.hour12().0.into()),
                Unit::Hour => time.map(|time| time.hour().into()),
                Unit::Minute => time.map(|time| time.minute().into()),
                Unit::Second => time.map(|time| time.second().into()),
                Unit::DayPeriod => time.map(|time| match time.hour12().1 {
                    DayPeriod::Am => 0,
                    DayPeriod::Pm => 1,
                }),
            };
        }
        numbers
    }

    /// The value `numbers` make, or `None` while a segment is empty.
    fn value(&self, numbers: &Numbers) -> Option<V> {
        if self.units().any(|unit| numbers[unit as usize].is_none()) {
            return None;
        }
        let number = |unit: Unit| u32::from(numbers[unit as usize].unwrap_or(0));
        let date = Date::new(
            number(Unit::Year) as i32,
            number(Unit::Month),
            number(Unit::Day),
        );
        let (hour, minute, second) = (
            number(Unit::Hour),
            number(Unit::Minute),
            number(Unit::Second),
        );
        let time = match (&self.clock, number(Unit::DayPeriod)) {
            (Clock::TwentyFour, _) => Time::new(hour, minute, second),
            (Clock::Twelve { .. }, 0) => Time::from_hour12(hour, DayPeriod::Am, minute, second),
            (Clock::Twelve { .. }, _) => Time::from_hour12(hour, DayPeriod::Pm, minute, second),
        };
        V::join(date, time)
    }
}

fn date_units(order: FieldOrder) -> [Unit; 3] {
    order.fields().map(|field| match field {
        Field::Year => Unit::Year,
        Field::Month => Unit::Month,
        Field::Day => Unit::Day,
    })
}

fn separated(units: &[Unit], separator: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    for &unit in units {
        if !parts.is_empty() {
            parts.push(Part::Literal(separator.into()));
        }
        parts.push(Part::Unit(unit));
    }
    parts
}

/// The number each segment holds, by [`Unit`]. `None` for an empty one, and for one the layout
/// doesn't show.
type Numbers = [Option<u16>; UNITS.len()];

/// What is wrong with a whole value. The value stays as it is, and the host marks every segment
/// invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Problem {
    /// It is before the minimum.
    BeforeMin,
    /// It is after the maximum.
    AfterMax,
    /// Its date is one the app made unavailable.
    Unavailable,
}

/// One segment as it stands, for the host to draw and to describe to assistive technology.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Segment {
    /// What it holds.
    pub unit: Unit,
    /// What its field shows: the number padded with zeros, the name of AM or PM, or the digits
    /// typed so far. Empty while the segment holds nothing.
    pub text: String,
    /// The number it holds: 0 for AM and 1 for PM. `None` while it is empty, and while only a 0 is
    /// typed in a segment that starts at 1.
    pub number: Option<u16>,
    /// The smallest number it takes.
    pub min: u16,
    /// The largest number it takes. A day's follows the month and the year.
    pub max: u16,
    /// It has focus, as the host says or as an [`Outcome::focus`] asked.
    pub focused: bool,
}

/// What an input did. Write every segment's text back, move focus, then tell the app.
#[must_use = "write the segments back, move focus, tell the app and return `handled`"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome<V> {
    /// The user changed the value to this: `Some(None)` when a segment emptied.
    pub changed: Option<Option<V>>,
    /// Move focus to this segment. The model already counts it as focused.
    pub focus: Option<Unit>,
    /// The key was the field's, so the host stops it there. `false` lets the renderer pass it on,
    /// and always is for an input that isn't a key.
    pub handled: bool,
}

impl<V> Default for Outcome<V> {
    /// Nothing happened.
    fn default() -> Self {
        Outcome {
            changed: None,
            focus: None,
            handled: false,
        }
    }
}

/// The segment with focus.
#[derive(Clone, Copy, Debug)]
struct Focus {
    unit: Unit,
    /// Text that finished the segment before moved focus here, so the separator typed next, as in
    /// 12/25, stays here.
    arrived: bool,
}

/// Digits in a segment that could take another. They hold the value back.
#[derive(Clone, Debug)]
struct Typing {
    unit: Unit,
    digits: String,
}

/// A date, a time or both, typed in segments. The app stores it, and reads [`Segments::value`],
/// [`Segments::segment`] and [`Segments::problem`].
#[derive(Clone, Debug)]
pub struct Segments<V: Value> {
    layout: Layout<V>,
    numbers: Numbers,
    typing: Option<Typing>,
    focus: Option<Focus>,
    value: Option<V>,
    min: Option<V>,
    max: Option<V>,
    unavailable: Vec<Matcher>,
    disabled: bool,
    read_only: bool,
}

impl<V: Value> Segments<V> {
    /// A field of `layout` starting at `value`, cut to the units the layout shows. Without
    /// bounds, enabled, editable and unfocused.
    pub fn new(layout: Layout<V>, value: Option<V>) -> Self {
        let mut segments = Segments {
            layout,
            numbers: Numbers::default(),
            typing: None,
            focus: None,
            value: None,
            min: None,
            max: None,
            unavailable: Vec::new(),
            disabled: false,
            read_only: false,
        };
        segments.set_value(value);
        segments
    }

    /// The value, or `None` while a segment is empty. While a segment could take another digit,
    /// it is the value from before that digit's segment was typed in.
    pub fn value(&self) -> Option<V> {
        self.value
    }

    /// The segments' order, the text between them and the clock.
    pub fn layout(&self) -> &Layout<V> {
        &self.layout
    }

    /// The segment for `unit` as it stands, or `None` when the layout has none.
    pub fn segment(&self, unit: Unit) -> Option<Segment> {
        if !self.layout.has(unit) {
            return None;
        }
        let (min, max) = self.range(unit);
        let number = self.numbers[unit as usize];
        let text = match &self.typing {
            Some(typing) if typing.unit == unit => typing.digits.clone(),
            _ => number.map_or(String::new(), |number| self.layout.text(unit, number)),
        };
        Some(Segment {
            unit,
            text,
            number,
            min,
            max,
            focused: self.has_focus(unit),
        })
    }

    /// What is wrong with the value, if anything. `None` without a value.
    pub fn problem(&self) -> Option<Problem> {
        let value = self.value?;
        let (date, _) = value.split();
        if self.min.is_some_and(|min| value < min) {
            Some(Problem::BeforeMin)
        } else if self.max.is_some_and(|max| value > max) {
            Some(Problem::AfterMax)
        } else if date.is_some_and(|date| date::matches(&self.unavailable, date)) {
            Some(Problem::Unavailable)
        } else {
            None
        }
    }

    /// Whether some segments are filled and there is no value yet.
    pub fn is_partial(&self) -> bool {
        self.value.is_none() && self.numbers.iter().any(Option::is_some)
    }

    /// Whether the field is disabled: it takes no focus and no input.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Whether the field is read-only: its segments take focus, and the value doesn't change.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// The app sets the value, cut to the units the layout shows, or empties every segment with
    /// `None`. Digits still being typed go. Nothing is reported.
    pub fn set_value(&mut self, value: Option<V>) {
        self.numbers = value.map_or(Numbers::default(), |value| self.layout.numbers(value));
        self.typing = None;
        self.refresh();
    }

    /// Shows the value in another layout, cut to the units it shows. A field without a value
    /// empties, and digits still being typed go. Nothing is reported.
    pub fn set_layout(&mut self, layout: Layout<V>) {
        self.layout = layout;
        self.set_value(self.value);
    }

    /// The first and the last value without a [`Segments::problem`]. Neither moves the value or
    /// limits what can be entered.
    pub fn set_bounds(&mut self, min: Option<V>, max: Option<V>) {
        self.min = min;
        self.max = max;
    }

    /// Makes the field read-only, or editable again. Digits still being typed stay until focus
    /// leaves.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// Disables or enables the field. Disabling it settles the digits being typed first.
    pub fn set_disabled(&mut self, disabled: bool) -> Outcome<V> {
        self.disabled = disabled;
        match disabled {
            true => self.outcome(Self::settle),
            false => Outcome::default(),
        }
    }

    /// `text` was typed at the end of `unit`'s field: one character, or several from an input
    /// method or dictation. Full-width forms read as ASCII.
    ///
    /// - A digit joins the ones being typed. One that would make a number past the segment's
    ///   largest starts the segment over. When no other digit could follow, focus moves on, and
    ///   the rest of the text goes to the next segment.
    /// - White space, `/`, `.`, `,`, `:`, `-` or `–` settles the segment and moves on. An empty
    ///   segment ignores it, and so does one the text before it just moved to, so `12/25` fills
    ///   two segments. Once that segment was stepped, set or emptied, it moves on again.
    /// - On a 12-hour clock a name of AM or PM sets it, from any segment, and so does the start of
    ///   one, by the app's names or the English ones. From its own segment it moves on.
    ///
    /// Anything else does nothing. A segment without focus takes the text alone: focus doesn't
    /// move, and its digits settle at once.
    pub fn typed(&mut self, unit: Unit, text: &str) -> Outcome<V> {
        let text: String = text.chars().map(narrow).collect();
        self.edit(unit, |segments| segments.insert(unit, &text))
    }

    /// `text` replaced the whole text of `unit`'s field, as when an assistive technology sets it
    /// or a soft keyboard deletes from it. Its digits start the segment over, and its letters
    /// count when it has no digits. With neither, the segment empties. As in [`Segments::typed`],
    /// digits left over when the focused segment is done run on into the next ones, so dictating
    /// a whole date over the month fills every segment.
    pub fn replaced(&mut self, unit: Unit, text: &str) -> Outcome<V> {
        if self.segment(unit).is_some_and(|shown| shown.text == text) {
            return Outcome::default();
        }
        let text: String = text.chars().map(narrow).collect();
        let keep = |kind: fn(char) -> bool| text.chars().filter(|&c| kind(c)).collect::<String>();
        let digits = keep(|c| c.is_ascii_digit());
        let letters = keep(char::is_alphabetic);
        self.edit(unit, |segments| {
            if unit != Unit::DayPeriod && !digits.is_empty() {
                segments.typing = None;
                segments.insert(unit, &digits);
            } else if !letters.is_empty() {
                segments.insert(unit, &letters);
            } else {
                segments.put(unit, None);
            }
        })
    }

    /// `text` was pasted into any segment. ISO 8601 reads first: a date, a time, or both, of which
    /// the field takes what it holds. A date alone in a field with a time is midnight. Then a
    /// numeric date reads in the layout's order, as [`date::parse_numeric`] says, with the year of
    /// `today`, or else of the value, as its reference. Without either, only a date with its whole
    /// year reads. Text with a `:` is never a numeric date, so a time can't change the date.
    ///
    /// Text that reads as nothing changes nothing.
    pub fn pasted(&mut self, text: &str, today: Option<Date>) -> Outcome<V> {
        if self.disabled || self.read_only {
            return Outcome::default();
        }
        match self.read(text, today) {
            Some(value) => self.outcome(|segments| segments.set_value(Some(value))),
            None => Outcome::default(),
        }
    }

    /// A key on `unit`'s field, which runs before its editor does.
    ///
    /// Left and Right move focus to the segment beside it, swapped right to left, and stop at the
    /// ends. Up and Down step by one, as [`Segments::stepped`] does. Page Up and Page Down step
    /// the year by 5, the month and the hour by 3, the day by 7, and the minute and the second by
    /// 15. Home and End go to the segment's first and last number. Backspace drops the last digit
    /// being typed, then empties the segment, then moves back, and Delete empties it. While
    /// read-only only Left and Right do anything, but the others are still the field's.
    ///
    /// Enter settles the digits being typed and isn't the field's, so a form's default button
    /// hears it after the value. No other key is the field's, nor any with the primary modifier,
    /// Alt or the secondary one. Text and Space reach the editor, which brings them to
    /// [`Segments::typed`].
    pub fn on_key(
        &mut self,
        unit: Unit,
        key: &KeyPress<'_>,
        dir: LayoutDirection,
        today: Option<Date>,
    ) -> Outcome<V> {
        let mods = key.mods;
        if self.disabled || mods.primary || mods.alt || mods.secondary || !self.layout.has(unit) {
            return Outcome::default();
        }
        let right = match dir {
            LayoutDirection::LeftToRight => 1,
            LayoutDirection::RightToLeft => -1,
        };
        let (min, max) = self.range(unit);
        let out = match key.key {
            KeyName::Enter => return self.outcome(Self::settle),
            KeyName::Left => self.outcome(|segments| {
                segments.go(unit, -right);
            }),
            KeyName::Right => self.outcome(|segments| {
                segments.go(unit, right);
            }),
            KeyName::Up => self.stepped(unit, 1, today),
            KeyName::Down => self.stepped(unit, -1, today),
            KeyName::PageUp => self.stepped(unit, unit.page(), today),
            KeyName::PageDown => self.stepped(unit, -unit.page(), today),
            KeyName::Home => self.edit(unit, |segments| segments.put(unit, Some(min))),
            KeyName::End => self.edit(unit, |segments| segments.put(unit, Some(max))),
            KeyName::Backspace => self.edit(unit, |segments| segments.backspace(unit)),
            KeyName::Delete => self.edit(unit, |segments| segments.put(unit, None)),
            _ => return Outcome::default(),
        };
        Outcome {
            handled: true,
            ..out
        }
    }

    /// `unit` steps by `steps`, up when positive, as an assistive technology asks. It wraps at
    /// its ends and no other segment changes, except a day past the end of its new month. An empty
    /// year, month or day starts at `today`'s, without stepping. Any other empty segment, or one
    /// without `today`, starts at its first number going up and its last going down.
    pub fn stepped(&mut self, unit: Unit, steps: i32, today: Option<Date>) -> Outcome<V> {
        if steps == 0 {
            return Outcome::default();
        }
        self.edit(unit, |segments| {
            let (min, max) = segments.range(unit);
            let number = match (segments.numbers[unit as usize], unit, today) {
                (Some(number), ..) => {
                    let (first, count) = (i64::from(min), i64::from(max - min) + 1);
                    let from_first = i64::from(number) - first + i64::from(steps);
                    (first + from_first.rem_euclid(count)) as u16
                }
                (None, Unit::Year, Some(today)) => today.year(),
                (None, Unit::Month, Some(today)) => today.month().into(),
                (None, Unit::Day, Some(today)) => max.min(today.day().into()),
                (None, ..) if steps > 0 => min,
                (None, ..) => max,
            };
            segments.put(unit, Some(number));
        })
    }

    /// An assistive technology set `unit` to `number`. It lands on the whole number nearest it
    /// that the segment takes. NaN does nothing.
    pub fn set_number(&mut self, unit: Unit, number: f64) -> Outcome<V> {
        if number.is_nan() {
            return Outcome::default();
        }
        self.edit(unit, |segments| {
            let (min, max) = segments.range(unit);
            let nearest = number.round().clamp(min.into(), max.into());
            segments.put(unit, Some(nearest as u16));
        })
    }

    /// `unit`'s field took focus. An [`Outcome::focus`] the host carried out changes nothing here.
    pub fn focused(&mut self, unit: Unit) {
        if self.layout.has(unit) && !self.has_focus(unit) {
            self.focus = Some(Focus {
                unit,
                arrived: false,
            });
        }
    }

    /// `unit`'s field lost focus, which settles the digits being typed in it. When focus already
    /// moved on to another segment, that one keeps it.
    pub fn blurred(&mut self, unit: Unit) -> Outcome<V> {
        self.outcome(|segments| {
            if segments.is_typing(unit) {
                segments.settle();
            }
            if segments.has_focus(unit) {
                segments.focus = None;
            }
        })
    }

    fn has_focus(&self, unit: Unit) -> bool {
        self.focus.is_some_and(|focus| focus.unit == unit)
    }

    fn is_typing(&self, unit: Unit) -> bool {
        self.typing
            .as_ref()
            .is_some_and(|typing| typing.unit == unit)
    }

    /// The numbers a segment takes. A day takes what its month has, 31 before the month is known,
    /// and February 29 before the year is. A year still being typed isn't known: 2, 20 and 202
    /// aren't leap years.
    fn range(&self, unit: Unit) -> (u16, u16) {
        const LEAP_YEAR: u16 = 2000;
        match unit {
            Unit::Year => (Date::MIN.year(), Date::MAX.year()),
            Unit::Month => (1, 12),
            Unit::Day => {
                let year =
                    self.numbers[Unit::Year as usize].filter(|_| !self.is_typing(Unit::Year));
                let last = self.numbers[Unit::Month as usize].map_or(31, |month| {
                    date::days_in_month(year.unwrap_or(LEAP_YEAR).into(), month.into())
                });
                (1, last.into())
            }
            Unit::Hour => match self.layout.clock {
                Clock::TwentyFour => (0, 23),
                Clock::Twelve { .. } => (1, 12),
            },
            Unit::Minute | Unit::Second => (0, 59),
            Unit::DayPeriod => (0, 1),
        }
    }

    /// Runs `act` and reports what it changed.
    fn outcome(&mut self, act: impl FnOnce(&mut Self)) -> Outcome<V> {
        let unit = |focus: Option<Focus>| focus.map(|focus| focus.unit);
        let (value, focus) = (self.value, unit(self.focus));
        act(self);
        Outcome {
            changed: (self.value != value).then_some(self.value),
            focus: unit(self.focus).filter(|&now| Some(now) != focus),
            handled: false,
        }
    }

    /// The user's change to `unit`, which a disabled or read-only field refuses. Digits being
    /// typed in another segment settle first.
    fn edit(&mut self, unit: Unit, act: impl FnOnce(&mut Self)) -> Outcome<V> {
        if self.disabled || self.read_only || !self.layout.has(unit) {
            return Outcome::default();
        }
        self.outcome(|segments| {
            if !segments.is_typing(unit) {
                segments.settle();
            }
            act(segments);
        })
    }

    /// Puts the numbers right after one changed, and the value with them unless digits are still
    /// being typed. A day past the end of its month becomes the month's last.
    fn refresh(&mut self) {
        let (_, last) = self.range(Unit::Day);
        let day = &mut self.numbers[Unit::Day as usize];
        *day = day.map(|day| day.min(last));
        if self.typing.is_none() {
            self.value = self.layout.value(&self.numbers);
        }
    }

    /// The digits being typed stand as they are.
    fn settle(&mut self) {
        if self.typing.take().is_some() {
            self.refresh();
        }
    }

    /// `unit` holds `number`, with no digits being typed.
    fn put(&mut self, unit: Unit, number: Option<u16>) {
        self.take_arrival(unit);
        self.typing = None;
        self.numbers[unit as usize] = number;
        self.refresh();
    }

    /// Moves focus from `unit` to the segment `offset` after it and returns that one. `None` at
    /// the end of the field, and when `unit` isn't focused, since only the focused segment moves
    /// focus.
    fn go(&mut self, unit: Unit, offset: isize) -> Option<Unit> {
        let to = self.layout.beside(unit, offset)?;
        if !self.has_focus(unit) {
            return None;
        }
        self.settle();
        self.focus = Some(Focus {
            unit: to,
            arrived: false,
        });
        Some(to)
    }

    /// Moves focus on from `unit`, which typed text just finished.
    fn advance(&mut self, unit: Unit) -> Option<Unit> {
        let next = self.go(unit, 1)?;
        self.focus = Some(Focus {
            unit: next,
            arrived: true,
        });
        Some(next)
    }

    /// Whether typed text moved focus to `unit` and nothing was typed or changed there since.
    /// Asking ends it.
    fn take_arrival(&mut self, unit: Unit) -> bool {
        match &mut self.focus {
            Some(focus) if focus.unit == unit => std::mem::take(&mut focus.arrived),
            _ => false,
        }
    }

    /// vercel's `insert`: text typed into `unit` and on into the segments after it.
    fn insert(&mut self, unit: Unit, text: &str) {
        let focused = self.has_focus(unit);
        let mut at = Some(unit);
        let mut rest = text;
        while let (Some(unit), Some(first)) = (at, rest.chars().next()) {
            // A name of AM or PM goes in whole, since no letter of "오후" alone tells it from
            // "오전". It is all that's left, as "p. m." is, or the letters up to anything else.
            let letters = rest
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(rest.len());
            let end = [rest.len(), letters]
                .into_iter()
                .find(|&end| self.layout.period(&rest[..end]).is_some())
                .unwrap_or(first.len_utf8());
            let (piece, after) = rest.split_at(end);
            at = self.insert_piece(unit, piece);
            rest = after;
        }
        if !focused {
            self.settle();
        }
    }

    /// Takes a character or a whole name typed into `unit`. Returns the segment the text after it
    /// goes to, or `None` when `unit` is done and focus can't move on.
    fn insert_piece(&mut self, unit: Unit, piece: &str) -> Option<Unit> {
        let arrived = self.take_arrival(unit);
        let first = piece.chars().next()?;
        if first.is_ascii_digit() && unit != Unit::DayPeriod {
            if !self.digit(unit, first) {
                return Some(unit);
            }
            return self.advance(unit);
        }
        if first.is_whitespace() || matches!(first, '/' | '.' | ',' | ':' | '-' | '–') {
            let empty = !self.is_typing(unit) && self.numbers[unit as usize].is_none();
            if arrived || empty {
                return Some(unit);
            }
            self.settle();
            return self.go(unit, 1);
        }
        if let Some(period) = self.layout.period(piece) {
            self.put(Unit::DayPeriod, Some(period));
            if unit == Unit::DayPeriod {
                return self.advance(unit);
            }
        }
        Some(unit)
    }

    /// vercel's `typeDigit`: a digit joins the ones being typed in `unit`, or starts over when
    /// the number would be too large. Returns whether the segment is done, since no other digit
    /// could follow.
    fn digit(&mut self, unit: Unit, digit: char) -> bool {
        let (_, max) = self.range(unit);
        let mut digits = self
            .typing
            .take()
            .map_or(String::new(), |typing| typing.digits);
        digits.push(digit);
        if digits.len() > unit.digits() || number(&digits) > max {
            digits = digit.to_string();
        }
        let done = digits.len() == unit.digits() || number(&digits) * 10 > max;
        self.hold(unit, digits);
        if done {
            self.settle();
        }
        done
    }

    /// `unit` shows `digits`, which another could follow.
    fn hold(&mut self, unit: Unit, digits: String) {
        let (min, max) = self.range(unit);
        self.numbers[unit as usize] = Some(number(&digits)).filter(|n| (min..=max).contains(n));
        self.typing = Some(Typing { unit, digits });
        self.refresh();
    }

    /// vercel's `remove`, backward: drops the last digit being typed, then empties the segment,
    /// then moves back.
    fn backspace(&mut self, unit: Unit) {
        match self.typing.take() {
            Some(Typing { mut digits, .. }) if digits.len() > 1 => {
                digits.pop();
                self.hold(unit, digits);
            }
            None if self.numbers[unit as usize].is_none() => {
                self.go(unit, -1);
            }
            _ => self.put(unit, None),
        }
    }

    /// The value pasted text writes.
    fn read(&self, text: &str, today: Option<Date>) -> Option<V> {
        let text: String = text.chars().map(narrow).collect();
        let text = text.trim();
        let (date, time) = match DateTime::parse_iso(text) {
            Some(both) => (Some(both.date), Some(both.time)),
            None => (Date::parse_iso(text), Time::parse_iso(text)),
        };
        V::join(date, time).or_else(|| V::join(self.read_numeric(text, today), None))
    }

    fn read_numeric(&self, text: &str, today: Option<Date>) -> Option<Date> {
        // `12:30` is a time, not December 30.
        if text.contains(':') {
            return None;
        }
        let order = self.layout.field_order()?;
        let read = |reference| date::parse_numeric(text, order, reference);
        match today.or_else(|| self.value?.split().0) {
            Some(reference) => read(reference),
            // A date with its whole year reads the same from either end of the calendar. One that
            // takes its year, or its century, from the reference doesn't.
            None => read(Date::MIN).filter(|&date| read(Date::MAX) == Some(date)),
        }
    }
}

impl Segments<Date> {
    /// The dates a value has a [`Segments::problem`] on. They can still be entered.
    pub fn set_unavailable(&mut self, days: Vec<Matcher>) {
        self.unavailable = days;
    }
}

impl Segments<DateTime> {
    /// The dates a value has a [`Segments::problem`] on, at any time. They can still be entered.
    pub fn set_unavailable(&mut self, days: Vec<Matcher>) {
        self.unavailable = days;
    }
}

/// At most four ASCII digits as a number.
fn number(digits: &str) -> u16 {
    digits
        .bytes()
        .fold(0, |n, digit| n * 10 + u16::from(digit - b'0'))
}
