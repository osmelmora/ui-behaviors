//! Calendar: a grid of days per visible month, with one Tab stop and real roving focus, month
//! pages, min and max, unavailable days, and single, multiple or range selection.
//!
//! A port of vercel-labs/ui's Calendar (`packages/core/src/components/calendar/`), which follows
//! the WAI-ARIA APG date picker dialog's grid. It builds on [`crate::date`]: a [`Calendar`]
//! holds its [`Config`], its [`Value`], the first month it shows, the day that holds the Tab
//! stop, and a range's start while its end is being picked. The app passes [`Days`] with every
//! call: today's date and which dates are unavailable, so neither is stored.
//!
//! What it keeps from the source:
//!
//! - The Tab stop is the day focused last while it shows, else the first selected date that
//!   shows and can be picked, else today when it shows and can be picked, else the first date
//!   from the first visible day, kept within min and max, that can be picked. When none can, it
//!   is that first date, which still takes focus ([`Calendar::tab_stop`]).
//! - Left and Right move a day, swapped right to left. Up and Down move a week. Home and End go
//!   to the ends of the week. Page Up and Page Down move a month, keeping the day or taking the
//!   month's last, and with Shift a year. Every move stays within min and max, and the months
//!   turn just far enough to show the new day, or by whole pages with [`PageBy::Page`]. A key
//!   with Alt, the primary or the secondary modifier passes on.
//! - Enter and Space pick the focused day, without Alt, the primary or the secondary modifier.
//!   Escape drops a range's start before anything else, and passes on when there is none.
//! - Unavailable days take focus and can't be picked. Days before min or after max take no
//!   focus and can't be picked. A press on another month's day picks it, turns the months to it
//!   and focuses it, unless it is past min or max.
//! - Single mode picks one date, and with `deselectable` a second pick of it clears it.
//!   Multiple mode toggles a date and keeps the dates sorted. Range mode starts a range on the
//!   first pick and ends it on the second, on either side of the start. A range's length counts
//!   both ends, and [`RangeRules`] bound it and keep unavailable days out unless they allow
//!   them. An end they refuse keeps the start. While a start waits, hovering or moving focus
//!   onto a day previews the range to it, and the days that can't end it read as disabled.
//! - Several months can show at once. Days of the months around them show only at the outer
//!   edges, the first month's leading days and the last month's trailing ones, so a date shows
//!   once.
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Values are [`Date`] and [`Month`], not ISO strings, and a [`Value`] has one variant per
//!   mode, so a value of the wrong shape is a [`ConfigError`] or a [`Refused`], not a value read
//!   as nothing selected.
//! - The first weekday is the app's, in [`Config::week_start`], Monday by default. vercel reads
//!   it from the page's locale.
//! - Words are the app's: month and weekday names, a day's full date and the heading. The
//!   adapter has English defaults, as vercel's button labels are English.
//! - The visible months always fit between January of year 1 and December of 9999: a first
//!   month too late for them all to fit moves back until they do, so no month repeats. The last
//!   visible day is the last month's last day. vercel adds the month count to the first month,
//!   which saturates at 9999-12 and repeats it.
//! - A grid cell before 0001-01-01 or after 9999-12-31 is empty ([`crate::date::month_weeks`]).
//! - Every scan over dates stops at its own end, [`Date::MAX`] included: the first day that can
//!   be picked, a range's unavailable days, and the days that can end a range being picked.
//! - When no visible day takes focus, as when every visible month is past min or max, the
//!   calendar has no Tab stop. vercel names a stop that isn't on the page.
//! - One transition sets a range from its parts, [`Calendar::set_range`]: a lone start becomes
//!   the range's start, a lone end clears the value, and both ends set it, checked by the range
//!   rules. It is the one vercel's date picker runs as it commits a typed range.
//! - No change is cancelable, and nothing reports the reason for a change. The adapter calls
//!   the app back after a change a user made.
//! - Left out: the month and year selects, `onFocusedChange` and `onAnchorChange`, a calendar
//!   inside a form, and the controlled month.
//!
//! [`Calendar::grids`] costs O(d) in the days shown plus O(r) in the days between a range's
//! start and the farthest visible day, which the range rules read once. A key or a press costs
//! O(r) in the range it checks, and O(1) otherwise.

use std::num::NonZeroU8;

use crate::date::{self, Date, Month, Weekday};
use crate::{KeyName, KeyPress, LayoutDirection};

/// How many dates a calendar selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One date at most.
    Single {
        /// Picking the selected date again clears it.
        deselectable: bool,
    },
    /// Any number of dates.
    Multiple,
    /// A range from a start to an end, both included.
    Range(RangeRules),
}

/// The rules a range keeps to. A range's length counts both ends: a day to itself is 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangeRules {
    /// The fewest days a range may hold.
    pub min_days: Option<u32>,
    /// The most days a range may hold.
    pub max_days: Option<u32>,
    /// A range may hold unavailable days between its ends. Its ends are never unavailable.
    pub allow_unavailable: bool,
}

/// What a calendar selects, one variant per [`Mode`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// The date selected in single mode, if any.
    Single(Option<Date>),
    /// The dates selected in multiple mode, sorted, each once.
    Multiple(Vec<Date>),
    /// The range selected in range mode, start first, if any.
    Range(Option<(Date, Date)>),
}

impl Value {
    /// Nothing selected, in `mode`'s shape.
    pub fn empty(mode: Mode) -> Value {
        match mode {
            Mode::Single { .. } => Value::Single(None),
            Mode::Multiple => Value::Multiple(Vec::new()),
            Mode::Range(_) => Value::Range(None),
        }
    }

    /// The dates the value selects, sorted: a range gives its two ends, or one when they are
    /// the same day.
    pub fn dates(&self) -> Vec<Date> {
        match self {
            Value::Single(date) => date.iter().copied().collect(),
            Value::Multiple(dates) => dates.clone(),
            Value::Range(None) => Vec::new(),
            Value::Range(Some((start, end))) if start == end => vec![*start],
            Value::Range(Some((start, end))) => vec![*start, *end],
        }
    }

    fn fits(&self, mode: Mode) -> bool {
        matches!(
            (self, mode),
            (Value::Single(_), Mode::Single { .. })
                | (Value::Multiple(_), Mode::Multiple)
                | (Value::Range(_), Mode::Range(_))
        )
    }

    /// Sorted and without repeats, a range start first.
    fn normalized(self) -> Value {
        match self {
            Value::Multiple(mut dates) => {
                dates.sort();
                dates.dedup();
                Value::Multiple(dates)
            }
            Value::Range(Some((a, b))) if b < a => Value::Range(Some((b, a))),
            other => other,
        }
    }
}

/// How far Previous and Next turn the months.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageBy {
    /// One month. A key that leaves the visible months turns them just far enough.
    #[default]
    Month,
    /// As many months as show. A key that leaves them turns them by whole pages.
    Page,
}

/// A calendar's settings. Build it from [`Config::default`]: single mode, one month, weeks from
/// Monday, as many weeks as each month needs, outside days shown, no min or max.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// How many dates it selects.
    pub mode: Mode,
    /// How many months show at once.
    pub months: NonZeroU8,
    /// How far Previous and Next turn the months.
    pub page_by: PageBy,
    /// The day each week starts on, as in the app's locale. CLDR's world default is Monday.
    pub week_start: Weekday,
    /// Six weeks in every month, so the calendar keeps its height.
    pub fixed_weeks: bool,
    /// Show the days of the months around the visible ones at their outer edges.
    pub show_outside_days: bool,
    /// The first date that takes focus and can be picked.
    pub min: Option<Date>,
    /// The last date that takes focus and can be picked.
    pub max: Option<Date>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Single {
                deselectable: false,
            },
            months: NonZeroU8::MIN,
            page_by: PageBy::Month,
            week_start: Weekday::Monday,
            fixed_weeks: false,
            show_outside_days: true,
            min: None,
            max: None,
        }
    }
}

/// What the app knows about the days now, passed with each call: today's date in the user's
/// time zone, and which dates can't be picked. An unavailable date still takes focus.
#[derive(Clone, Copy)]
pub struct Days<'a> {
    /// Today, which reads as the current date and takes the Tab stop when nothing selected
    /// shows. `None` marks no day.
    pub today: Option<Date>,
    /// Whether a date is unavailable. [`crate::date::matches`] reads a list of
    /// [`Matcher`](crate::date::Matcher)s.
    pub unavailable: &'a dyn Fn(Date) -> bool,
}

fn never(_: Date) -> bool {
    false
}

impl Days<'static> {
    /// No today and no unavailable date.
    pub const NONE: Days<'static> = Days {
        today: None,
        unavailable: &never,
    };
}

impl std::fmt::Debug for Days<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Days")
            .field("today", &self.today)
            .finish_non_exhaustive()
    }
}

/// A configuration [`Calendar::new`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The value's variant isn't the mode's.
    ValueForAnotherMode,
    /// `min` is after `max`.
    ReversedBounds,
    /// The range rules' `min_days` is above their `max_days`.
    ReversedRangeRules,
}

/// Why the app's change was refused. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    /// The calendar is disabled.
    Disabled,
    /// The calendar is read-only.
    ReadOnly,
    /// The value's variant isn't the mode's, or the calendar isn't in range mode.
    ValueForAnotherMode,
    /// This date is before min, after max or unavailable.
    Blocked(Date),
    /// The range's end is before its start.
    Reversed,
    /// The range breaks the range rules: too short, too long, or holding an unavailable day.
    RangeRules,
}

/// What an input did. Carry out `focus`, then report `month` and `value` to the app.
#[must_use = "focus the day, report the month and the value, and return `handled` to the renderer"]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Move real focus to this day, which shows once the months have turned.
    pub focus: Option<Date>,
    /// The first visible month changed to this one.
    pub month: Option<Month>,
    /// The value changed to this one.
    pub value: Option<Value>,
    /// A range's start was set or dropped.
    pub anchor_changed: bool,
    /// A pick completed a value: a date in single mode, a range's end. A date picker closes.
    pub picked: bool,
    /// The input was the calendar's: consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
}

/// One visible month's grid, for the host to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GridView {
    /// The month.
    pub month: Month,
    /// The columns' weekdays, from [`Config::week_start`].
    pub weekdays: [Weekday; 7],
    /// Its weeks, each seven cells. `None` shows nothing: an outside day this grid hides, or a
    /// cell before 0001-01-01 or after 9999-12-31.
    pub weeks: Vec<[Option<DayView>; 7]>,
}

/// One day as it shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DayView {
    /// The date.
    pub date: Date,
    /// A day of a month around the visible ones. It takes no focus, and reads no selected
    /// state.
    pub outside: bool,
    /// Selected, or in the range being picked.
    pub selected: bool,
    /// Today.
    pub today: bool,
    /// Reads as disabled: the calendar is disabled, or the day is past min or max, unavailable,
    /// or can't end the range being picked.
    pub disabled: bool,
    /// The app made it unavailable.
    pub unavailable: bool,
    /// Before min or after max.
    pub out_of_bounds: bool,
    /// It takes focus.
    pub focusable: bool,
    /// It holds the calendar's Tab stop.
    pub tab_stop: bool,
    /// The first day of the range shown.
    pub range_start: bool,
    /// The last day of the range shown.
    pub range_end: bool,
    /// In the range shown, its ends included.
    pub in_range: bool,
    /// In the range being picked, which isn't the value yet.
    pub preview: bool,
}

/// A calendar's state. See the [module](self) docs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    config: Config,
    value: Value,
    month: Month,
    focused: Option<Date>,
    anchor: Option<Date>,
    hover: Option<Date>,
    disabled: bool,
    read_only: bool,
}

/// What a view reads once for all the days it shows.
struct Shown {
    stop: Option<Date>,
    range: Option<(Date, Date)>,
    /// While a range's start waits: the days around it with no unavailable day between them
    /// and it, as far as the visible days reach.
    reach: Option<(Date, Date)>,
}

impl Calendar {
    /// A calendar on `config` holding `value`, showing `month` first, or the latest month from
    /// which all [`Config::months`] fit before 10000.
    pub fn new(config: Config, value: Value, month: Month) -> Result<Calendar, ConfigError> {
        if !value.fits(config.mode) {
            return Err(ConfigError::ValueForAnotherMode);
        }
        if let (Some(min), Some(max)) = (config.min, config.max)
            && min > max
        {
            return Err(ConfigError::ReversedBounds);
        }
        if let Mode::Range(RangeRules {
            min_days: Some(least),
            max_days: Some(most),
            ..
        }) = config.mode
            && least > most
        {
            return Err(ConfigError::ReversedRangeRules);
        }
        Ok(Calendar {
            month: fit(month, config.months),
            config,
            value: value.normalized(),
            focused: None,
            anchor: None,
            hover: None,
            disabled: false,
            read_only: false,
        })
    }

    /// The month a calendar opens on: the earliest selected date's, else `today`'s, kept within
    /// `min` and `max`.
    pub fn initial_month(
        value: &Value,
        today: Date,
        min: Option<Date>,
        max: Option<Date>,
    ) -> Month {
        match value.dates().into_iter().min() {
            Some(first) => first.of_month(),
            None => today.clamp_to(min, max).of_month(),
        }
    }

    /// The settings.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The value.
    pub fn value(&self) -> &Value {
        &self.value
    }

    /// The first visible month.
    pub fn month(&self) -> Month {
        self.month
    }

    /// The visible months, in order.
    pub fn months(&self) -> impl Iterator<Item = Month> + use<> {
        let first = self.month;
        (0..i64::from(self.config.months.get())).map(move |i| first.add_months(i))
    }

    /// The first and the last visible day: the first month's first day and the last month's
    /// last day.
    pub fn visible(&self) -> (Date, Date) {
        (self.month.first(), self.last_month().last())
    }

    /// A range's start while its end is being picked.
    pub fn anchor(&self) -> Option<Date> {
        self.anchor
    }

    /// The day a range being picked would end on, from the pointer or a key.
    pub fn hover_date(&self) -> Option<Date> {
        self.hover
    }

    /// The day focused last.
    pub fn focused(&self) -> Option<Date> {
        self.focused
    }

    /// The calendar is disabled: no day takes focus and nothing is picked.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The calendar is read-only: days take focus and nothing is picked.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// The day that holds the Tab stop, as the module docs say, or `None` when no visible day
    /// takes focus.
    pub fn tab_stop(&self, days: &Days<'_>) -> Option<Date> {
        if self.disabled {
            return None;
        }
        if let Some(focused) = self.focused
            && self.focusable(focused)
        {
            return Some(focused);
        }
        let (start, end) = self.visible();
        let pickable = |d: Date| start <= d && d <= end && !self.blocked(d, days);
        if let Some(selected) = self.value.dates().into_iter().find(|&d| pickable(d)) {
            return Some(selected);
        }
        if let Some(today) = days.today.filter(|&d| pickable(d)) {
            return Some(today);
        }
        let first = start.clamp_to(self.config.min, self.config.max);
        if !self.focusable(first) {
            return None;
        }
        let last = self.config.max.map_or(end, |max| end.min(max));
        Some(scan(first, last, |d| !(days.unavailable)(d)).unwrap_or(first))
    }

    /// Each visible month's grid, with every day it shows.
    pub fn grids(&self, days: &Days<'_>) -> Vec<GridView> {
        let shown = self.shown(days);
        let weekdays = std::array::from_fn(|i| {
            let index = (self.config.week_start.index() + i) % 7;
            Weekday::from_index(index).unwrap_or(Weekday::Sunday)
        });
        let count = self.config.months.get() as usize;
        self.months()
            .enumerate()
            .map(|(i, month)| GridView {
                month,
                weekdays,
                weeks: date::month_weeks(month, self.config.week_start, self.config.fixed_weeks)
                    .into_iter()
                    .map(|week| {
                        week.map(|cell| {
                            let d = cell?;
                            let leading = d < month.first();
                            let hidden = d.of_month() != month
                                && (!self.config.show_outside_days
                                    || if leading { i != 0 } else { i + 1 != count });
                            (!hidden).then(|| self.day_in(d, &shown, days))
                        })
                    })
                    .collect(),
            })
            .collect()
    }

    /// One day as it shows now. [`Calendar::grids`] gives every day it shows at once.
    pub fn day(&self, d: Date, days: &Days<'_>) -> DayView {
        let mut shown = self.shown(days);
        if let (Some(anchor), Some(_)) = (self.anchor, shown.reach) {
            shown.reach = Some(self.reach(anchor, d.min(anchor), d.max(anchor), days));
        }
        self.day_in(d, &shown, days)
    }

    /// Whether Previous (`forward` false) or Next can turn the months: the calendar is enabled,
    /// and the months that way hold a date within min and max and before 10000.
    pub fn can_step(&self, forward: bool) -> bool {
        if self.disabled {
            return false;
        }
        if forward {
            let last = self.last_month();
            last < Date::MAX.of_month() && self.config.max.is_none_or(|max| max.of_month() > last)
        } else {
            self.month > Date::MIN.of_month()
                && self
                    .config
                    .min
                    .is_none_or(|min| min.of_month() < self.month)
        }
    }

    /// Previous (`forward` false) or Next: turns the months by one, or by a page with
    /// [`PageBy::Page`], when [`Calendar::can_step`].
    pub fn step(&mut self, forward: bool) -> Outcome {
        if !self.can_step(forward) {
            return Outcome::default();
        }
        let by = match self.config.page_by {
            PageBy::Month => 1,
            PageBy::Page => i64::from(self.config.months.get()),
        };
        let month = self.month.add_months(if forward { by } else { -by });
        Outcome {
            month: self.turn(month),
            handled: true,
            ..Outcome::default()
        }
    }

    /// The app shows `month` first, or the latest month from which every visible month fits
    /// before 10000.
    pub fn set_month(&mut self, month: Month) -> Outcome {
        Outcome {
            month: self.turn(month),
            handled: true,
            ..Outcome::default()
        }
    }

    /// Turns the months, if they must, to show `d`: just far enough, or by whole pages with
    /// [`PageBy::Page`].
    pub fn reveal(&mut self, d: Date) -> Outcome {
        Outcome {
            month: self.turn(self.month_to_show(d)),
            handled: true,
            ..Outcome::default()
        }
    }

    /// Focuses `d`, kept within min and max, turning the months to it, as a script's `focus`
    /// does. Nothing on a disabled calendar.
    pub fn focus(&mut self, d: Date) -> Outcome {
        if self.disabled {
            return Outcome::default();
        }
        let to = d.clamp_to(self.config.min, self.config.max);
        self.focused = Some(to);
        Outcome {
            focus: Some(to),
            ..self.reveal(to)
        }
    }

    /// Focus landed on `d`, which takes focus, from the pointer, Tab or assistive technology.
    /// It holds the Tab stop from now on.
    pub fn focus_landed(&mut self, d: Date) {
        if self.focusable(d) {
            self.focused = Some(d);
        }
    }

    /// Forgets the day focused last, so the Tab stop goes back to the first selected date shown
    /// that can be picked, else today, else the first day shown that can be picked, as a date
    /// picker's popup opens.
    pub fn reset_focus(&mut self) {
        self.focused = None;
    }

    /// The pointer rests on `d`, or left the days with `None`: while a range's start waits, the
    /// range previews to it. Returns whether the preview changed.
    pub fn hover(&mut self, d: Option<Date>) -> bool {
        if self.anchor.is_none() || self.hover == d {
            return false;
        }
        self.hover = d;
        true
    }

    /// A key on the day `on`, which has focus.
    pub fn on_key(
        &mut self,
        on: Date,
        key: &KeyPress<'_>,
        dir: LayoutDirection,
        days: &Days<'_>,
    ) -> Outcome {
        if self.disabled {
            return Outcome::default();
        }
        let mods = key.mods;
        let modified = mods.alt || mods.primary || mods.secondary;
        match key.key {
            KeyName::Enter | KeyName::Space if !modified => Outcome {
                handled: true,
                ..self.pick(on, days)
            },
            KeyName::Escape if self.anchor.is_some() => {
                self.anchor = None;
                self.hover = None;
                Outcome {
                    anchor_changed: true,
                    handled: true,
                    ..Outcome::default()
                }
            }
            _ if modified => Outcome::default(),
            name => match self.moved(on, name, mods.shift, dir) {
                Some(to) => self.move_focus(on, to.clamp_to(self.config.min, self.config.max)),
                None => Outcome::default(),
            },
        }
    }

    /// A press on the day `d`, by the pointer or assistive technology's Click: it picks the day,
    /// and focuses it unless it is past min or max, turning the months to another month's day.
    pub fn press(&mut self, d: Date, days: &Days<'_>) -> Outcome {
        if self.disabled {
            return Outcome::default();
        }
        let mut out = self.pick(d, days);
        if !self.out_of_bounds(d) {
            out.month = self.reveal(d).month.or(out.month);
            self.focused = Some(d);
            out.focus = Some(d);
        }
        out.handled = true;
        out
    }

    /// The app sets the value, as a user could pick it: refused on a disabled or read-only
    /// calendar, for a value of another mode, a date before min, after max or unavailable, and a
    /// range the rules refuse. A range's ends are put in order, and multiple dates sorted. A
    /// range's start still waiting stays.
    pub fn set_value(&mut self, value: Value, days: &Days<'_>) -> Result<Outcome, Refused> {
        self.writable()?;
        if !value.fits(self.config.mode) {
            return Err(Refused::ValueForAnotherMode);
        }
        let value = value.normalized();
        if let Some(blocked) = value.dates().into_iter().find(|&d| self.blocked(d, days)) {
            return Err(Refused::Blocked(blocked));
        }
        if let Value::Range(Some((start, end))) = value
            && !self.allowed_range(start, end, days)
        {
            return Err(Refused::RangeRules);
        }
        Ok(self.change(value))
    }

    /// The app sets a range from its parts, as a date picker's two fields commit them:
    ///
    /// - Both ends set the range, refused when the end is before the start or the rules refuse
    ///   it. A range's start still waiting is dropped.
    /// - A lone start clears the value and becomes the range's start, so the next pick ends the
    ///   range, on either side of it.
    /// - A lone end clears the value and drops a start still waiting: the end waits in its field.
    /// - Neither clears the value and drops a start still waiting.
    ///
    /// Each end given is refused before min, after max or when unavailable. Refused on a
    /// disabled or read-only calendar and outside range mode. It turns no month:
    /// [`Calendar::reveal`] does.
    pub fn set_range(
        &mut self,
        start: Option<Date>,
        end: Option<Date>,
        days: &Days<'_>,
    ) -> Result<Outcome, Refused> {
        self.writable()?;
        if !matches!(self.config.mode, Mode::Range(_)) {
            return Err(Refused::ValueForAnotherMode);
        }
        if let Some(blocked) = [start, end]
            .into_iter()
            .flatten()
            .find(|&d| self.blocked(d, days))
        {
            return Err(Refused::Blocked(blocked));
        }
        let (value, anchor) = match (start, end) {
            (Some(start), Some(end)) if end < start => return Err(Refused::Reversed),
            (Some(start), Some(end)) if !self.allowed_range(start, end, days) => {
                return Err(Refused::RangeRules);
            }
            (Some(start), Some(end)) => (Value::Range(Some((start, end))), None),
            (start, _) => (Value::Range(None), start),
        };
        let mut out = self.change(value);
        out.anchor_changed = self.anchor != anchor;
        self.anchor = anchor;
        self.hover = anchor;
        Ok(out)
    }

    /// Disables or enables the calendar. A disabled one has no Tab stop, takes no focus, turns
    /// no month by Previous or Next, and picks nothing.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    /// Makes the calendar read-only, or editable again: its days take focus and nothing is
    /// picked.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    fn last_month(&self) -> Month {
        self.month
            .add_months(i64::from(self.config.months.get()) - 1)
    }

    fn shows(&self, d: Date) -> bool {
        let (start, end) = self.visible();
        start <= d && d <= end
    }

    fn out_of_bounds(&self, d: Date) -> bool {
        self.config.min.is_some_and(|min| d < min) || self.config.max.is_some_and(|max| d > max)
    }

    fn blocked(&self, d: Date, days: &Days<'_>) -> bool {
        self.out_of_bounds(d) || (days.unavailable)(d)
    }

    fn focusable(&self, d: Date) -> bool {
        !self.disabled && self.shows(d) && !self.out_of_bounds(d)
    }

    fn rules(&self) -> Option<RangeRules> {
        match self.config.mode {
            Mode::Range(rules) => Some(rules),
            _ => None,
        }
    }

    fn writable(&self) -> Result<(), Refused> {
        if self.disabled {
            Err(Refused::Disabled)
        } else if self.read_only {
            Err(Refused::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn turn(&mut self, month: Month) -> Option<Month> {
        let month = fit(month, self.config.months);
        (month != self.month).then(|| {
            self.month = month;
            month
        })
    }

    fn change(&mut self, value: Value) -> Outcome {
        let changed = value != self.value;
        self.value = value;
        Outcome {
            value: changed.then(|| self.value.clone()),
            handled: true,
            ..Outcome::default()
        }
    }

    fn month_to_show(&self, d: Date) -> Month {
        let target = d.of_month();
        if self.month <= target && target <= self.last_month() {
            return self.month;
        }
        let count = i64::from(self.config.months.get());
        match self.config.page_by {
            PageBy::Page => {
                let offset = self.month.months_until(target);
                self.month.add_months(offset.div_euclid(count) * count)
            }
            PageBy::Month if target < self.month => target,
            PageBy::Month => target.add_months(1 - count),
        }
    }

    /// Whether `start` to `end`, in order, keeps to the range rules.
    fn allowed_range(&self, start: Date, end: Date, days: &Days<'_>) -> bool {
        let Some(rules) = self.rules() else {
            return false;
        };
        let length = start.days_until(end) + 1;
        if rules
            .min_days
            .is_some_and(|least| length < i64::from(least))
            || rules.max_days.is_some_and(|most| length > i64::from(most))
        {
            return false;
        }
        rules.allow_unavailable || scan(start, end, |d| (days.unavailable)(d)).is_none()
    }

    /// The range from `anchor` to `d`, in order, when both ends can be picked and the rules
    /// allow it. The preview and a pick read it, so they agree.
    fn range_to(&self, anchor: Date, d: Date, days: &Days<'_>) -> Option<(Date, Date)> {
        if self.blocked(anchor, days) || self.blocked(d, days) {
            return None;
        }
        let range = (anchor.min(d), anchor.max(d));
        self.allowed_range(range.0, range.1, days).then_some(range)
    }

    fn pick(&mut self, d: Date, days: &Days<'_>) -> Outcome {
        if self.disabled || self.read_only || self.blocked(d, days) {
            return Outcome::default();
        }
        match (&self.value, self.config.mode) {
            (Value::Multiple(dates), _) => {
                let mut dates = dates.clone();
                match dates.binary_search(&d) {
                    Ok(at) => {
                        dates.remove(at);
                    }
                    Err(at) => dates.insert(at, d),
                }
                self.change(Value::Multiple(dates))
            }
            (Value::Range(_), _) => match self.anchor {
                None => {
                    self.anchor = Some(d);
                    self.hover = Some(d);
                    Outcome {
                        anchor_changed: true,
                        ..Outcome::default()
                    }
                }
                Some(anchor) => match self.range_to(anchor, d, days) {
                    Some(range) => {
                        self.anchor = None;
                        self.hover = None;
                        Outcome {
                            anchor_changed: true,
                            picked: true,
                            ..self.change(Value::Range(Some(range)))
                        }
                    }
                    None => {
                        self.hover = Some(d);
                        Outcome::default()
                    }
                },
            },
            (&Value::Single(selected), Mode::Single { deselectable }) => {
                if deselectable && selected == Some(d) {
                    self.change(Value::Single(None))
                } else {
                    Outcome {
                        picked: true,
                        ..self.change(Value::Single(Some(d)))
                    }
                }
            }
            (Value::Single(_), _) => Outcome::default(),
        }
    }

    fn moved(&self, on: Date, key: KeyName<'_>, shift: bool, dir: LayoutDirection) -> Option<Date> {
        let back = match dir {
            LayoutDirection::LeftToRight => -1,
            LayoutDirection::RightToLeft => 1,
        };
        let week_start = self.config.week_start;
        Some(match key {
            KeyName::Left => on.add_days(back),
            KeyName::Right => on.add_days(-back),
            KeyName::Up => on.add_days(-7),
            KeyName::Down => on.add_days(7),
            KeyName::Home => on.start_of_week(week_start),
            KeyName::End => on.end_of_week(week_start),
            KeyName::PageUp if shift => on.add_years(-1),
            KeyName::PageUp => on.add_months(-1),
            KeyName::PageDown if shift => on.add_years(1),
            KeyName::PageDown => on.add_months(1),
            _ => return None,
        })
    }

    fn move_focus(&mut self, from: Date, to: Date) -> Outcome {
        self.focused = Some(to);
        let mut out = self.reveal(to);
        if to != from {
            out.focus = Some(to);
            if self.anchor.is_some() {
                self.hover = Some(to);
            }
        }
        out
    }

    fn shown(&self, days: &Days<'_>) -> Shown {
        let range = match (self.config.mode, self.anchor) {
            (Mode::Range(_), Some(anchor)) => Some(
                self.hover
                    .and_then(|hover| self.range_to(anchor, hover, days))
                    .unwrap_or((anchor, anchor)),
            ),
            (Mode::Range(_), None) => match self.value {
                Value::Range(range) => range,
                _ => None,
            },
            _ => None,
        };
        let reach = match (self.rules(), self.anchor) {
            (Some(rules), Some(anchor)) if !rules.allow_unavailable => {
                let (low, high) = self.drawn();
                Some(self.reach(anchor, low.min(anchor), high.max(anchor), days))
            }
            _ => None,
        };
        Shown {
            stop: self.tab_stop(days),
            range,
            reach,
        }
    }

    /// The first and last days the grids draw, the outside days at their edges included.
    fn drawn(&self) -> (Date, Date) {
        let (start, end) = self.visible();
        let (week_start, fixed) = (self.config.week_start, self.config.fixed_weeks);
        let cells = |month| {
            date::month_weeks(month, week_start, fixed)
                .into_iter()
                .flatten()
        };
        let first = cells(self.month).flatten().next().unwrap_or(start);
        let last = cells(self.last_month()).flatten().last().unwrap_or(end);
        (first, last)
    }

    /// The days from `low` to `high` around `anchor` with no unavailable day between them and
    /// it, both included: empty, as `(anchor, anchor)` after it, when the anchor is unavailable.
    fn reach(&self, anchor: Date, low: Date, high: Date, days: &Days<'_>) -> (Date, Date) {
        let unavailable = |d: Date| (days.unavailable)(d);
        if unavailable(anchor) {
            return (anchor.add_days(1).max(anchor), anchor);
        }
        let before = scan_back(anchor, low, unavailable).map_or(low, |d| d.add_days(1));
        let after = scan(anchor, high, unavailable).map_or(high, |d| d.add_days(-1));
        (before, after)
    }

    fn day_in(&self, d: Date, shown: &Shown, days: &Days<'_>) -> DayView {
        let out_of_bounds = self.out_of_bounds(d);
        let unavailable = (days.unavailable)(d);
        let refused_end = match (self.rules(), self.anchor) {
            (Some(rules), Some(anchor)) if d != anchor => {
                let (start, end) = (anchor.min(d), anchor.max(d));
                let length = start.days_until(end) + 1;
                rules
                    .min_days
                    .is_some_and(|least| length < i64::from(least))
                    || rules.max_days.is_some_and(|most| length > i64::from(most))
                    || shown.reach.is_some_and(|(low, high)| d < low || high < d)
                    || self.blocked(anchor, days)
            }
            _ => false,
        };
        let selected = match (shown.range, &self.value) {
            (Some((start, end)), _) => start <= d && d <= end,
            (None, Value::Multiple(dates)) => dates.binary_search(&d).is_ok(),
            (None, Value::Single(selected)) => *selected == Some(d),
            (None, Value::Range(_)) => false,
        };
        let in_range = shown.range.is_some() && selected;
        DayView {
            date: d,
            outside: !self.shows(d),
            selected,
            today: days.today == Some(d),
            disabled: self.disabled || out_of_bounds || unavailable || refused_end,
            unavailable,
            out_of_bounds,
            focusable: self.focusable(d),
            tab_stop: shown.stop == Some(d),
            range_start: shown.range.is_some_and(|(start, _)| start == d),
            range_end: shown.range.is_some_and(|(_, end)| end == d),
            in_range,
            preview: in_range && self.anchor.is_some(),
        }
    }
}

/// `month`, or the latest month from which `count` months fit before 10000.
fn fit(month: Month, count: NonZeroU8) -> Month {
    let latest = Date::MAX.of_month().add_months(1 - i64::from(count.get()));
    month.min(latest)
}

/// The first day from `from` to `to`, both included, that `hit` takes, stopping at `to`.
fn scan(from: Date, to: Date, hit: impl Fn(Date) -> bool) -> Option<Date> {
    if to < from {
        return None;
    }
    let mut d = from;
    loop {
        if hit(d) {
            return Some(d);
        }
        if d == to {
            return None;
        }
        d = d.add_days(1);
    }
}

/// The last day from `to` down to `from`, both included, that `hit` takes, stopping at `from`:
/// the scan runs from `to` backward.
fn scan_back(to: Date, from: Date, hit: impl Fn(Date) -> bool) -> Option<Date> {
    if to < from {
        return None;
    }
    let mut d = to;
    loop {
        if hit(d) {
            return Some(d);
        }
        if d == from {
            return None;
        }
        d = d.add_days(-1);
    }
}
