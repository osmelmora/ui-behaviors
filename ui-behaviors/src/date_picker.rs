//! Date picker: one text field, or two for a range's ends, where a user types a date, and a
//! [`Calendar`] in a popup that a trigger opens.
//!
//! A port of vercel-labs/ui's DatePicker (`packages/core/src/components/date-picker/`). A
//! [`DatePicker`] owns its [`Calendar`] and the text typed in each field while it differs from
//! the value it was typed over. The popup's phase lives with the host's other popups
//! ([`crate::Overlays`]), so the picker owns no open state. The app's words read a field's text
//! and write a date into one: the host passes the reader to [`DatePicker::commit`] and formats
//! [`DatePicker::date_at`].
//!
//! What it keeps from the source:
//!
//! - Typing changes only the field's text ([`DatePicker::set_text`]). Enter or a blur commits it
//!   ([`DatePicker::commit`]): text that reads as a date that can be picked becomes the value,
//!   empty text clears it, and any other text stays as typed and reads invalid. A date before
//!   min, after max or unavailable is invalid too.
//! - A range takes each end from its own field and waits for both. A lone start becomes the
//!   calendar's range start, so the next pick in the calendar ends the range, and a lone end
//!   waits in its field. An end before the start, or a range the range rules refuse, is invalid.
//! - The value from anywhere else, a pick in the calendar, a preset or the app's own call,
//!   leaves the typed text behind: it shows only while the value and the range's start are the
//!   ones it was typed over, and once they change it is gone, even when they come back.
//! - A field shows its typed text, else the date it holds ([`DatePicker::date_at`]): the value,
//!   or in range mode a range's start waiting for its end and a lone end waiting in its field.
//! - Alt+Down in a field opens the popup, and Enter commits ([`DatePicker::input_key`]).
//! - Opening shows the selected date's month, else the month the picker first showed, and the
//!   calendar's Tab stop is where focus goes: the selected date, else today, else the first date
//!   that can be picked ([`DatePicker::open`]).
//! - A pick that completes a value closes the popup when `close_on_select` is on, the default
//!   ([`DatePicker::closes_after`]).
//! - Presets and Clear pick a whole value ([`DatePicker::pick`]): a preset reads pressed while
//!   the value is its own, and one that can't be picked is disabled. A preset closes the popup
//!   when `close_on_select` is on.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::calendar::{Config, Days, Mode, RangeRules, Value};
//! use ui_behaviors::date::{Date, Month};
//! use ui_behaviors::{Calendar, DatePicker};
//!
//! let range = Config { mode: Mode::Range(RangeRules::default()), ..Config::default() };
//! let month = Month::new(2026, 10).unwrap();
//! let calendar = Calendar::new(range, Value::Range(None), month).unwrap();
//! let mut picker = DatePicker::new(calendar).unwrap();
//! let read = |text: &str| Date::parse_iso(text.trim());
//!
//! picker.set_text(false, "2026-10-20");
//! let _ = picker.commit(false, &read, &Days::NONE);
//! // The start waits for its end, in the calendar too.
//! assert_eq!(picker.calendar().value(), &Value::Range(None));
//! assert_eq!(picker.date_at(false), Date::new(2026, 10, 20));
//!
//! picker.set_text(true, "2026-10-23");
//! let out = picker.commit(true, &read, &Days::NONE);
//! let range = (Date::new(2026, 10, 20).unwrap(), Date::new(2026, 10, 23).unwrap());
//! assert_eq!(out.value, Some(Value::Range(Some(range))));
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Typed text reads through the app's reader, and dates show through its formatter. vercel
//!   reads and writes them in the page's locale. The adapter defaults to ISO 8601, and
//!   [`crate::date::parse_numeric`] reads a numeric order.
//! - Opening with a range's start waiting and no value shows the start's month. vercel goes
//!   back to the month it first showed.
//! - The typed text is left behind when the range's start changes too, as when Escape in the
//!   calendar drops it, not only the value. vercel keeps it until the value changes.
//! - One transaction opens the popup ([`DatePicker::open`]): it commits the text still typed
//!   in a field, shows the month, forgets the day focused last and names the day focus goes to.
//!   vercel commits the field as focus leaves it for the popup, after the popup opened.
//! - A date typed in the other field that reads as a date that can't be picked counts as
//!   unreadable when one field commits. vercel can make it a range's start.
//! - No form: no names, no submitted values, no reset, no restore, no `required`.
//! - Left out: the sheet presentation, controlled values and cancelable changes, and the
//!   reasons a change reports.

use crate::calendar::{self, Calendar, Days, Mode, Refused, Value};
use crate::date::{Date, Month};
use crate::{KeyName, KeyPress};

/// A date picker's state: its [`Calendar`] and the text typed in its fields. See the
/// [module](self) docs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatePicker {
    calendar: Calendar,
    drafts: [Option<Draft>; 2],
    invalid: [bool; 2],
    /// The value and the range's start the drafts were typed over.
    over: (Value, Option<Date>),
    close_on_select: bool,
    first_month: Month,
}

/// What a field holds over the value it was typed over.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Draft {
    /// Text typed and not read yet, or read as no date that can be picked.
    Text(String),
    /// A range's end read from the field, waiting there for the other end.
    Date(Date),
}

/// A calendar [`DatePicker::new`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModeError {
    /// The calendar is in multiple mode. A date picker picks one date or a range.
    Multiple,
}

/// What a key in a field asks for, from [`DatePicker::input_key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKey {
    /// Enter: commit the field's text with [`DatePicker::commit`], and let the key go on.
    Commit,
    /// Alt+Down while the popup is closed: open it, and consume the key.
    Open,
    /// Not the picker's: let the key go on to the field.
    Pass,
}

/// What a change did. Focus `focus`, then report `value` and `month` to the app.
#[must_use = "focus the day, report the value and the month, and close the popup on `close`"]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The value changed to this one.
    pub value: Option<Value>,
    /// The calendar's first visible month changed to this one.
    pub month: Option<Month>,
    /// A range's start was set or dropped: the start field shows it.
    pub anchor_changed: bool,
    /// Move focus to this day of the calendar, which shows once the months have turned.
    pub focus: Option<Date>,
    /// Close the popup: a preset was picked with `close_on_select` on.
    pub close: bool,
}

impl Outcome {
    fn then(mut self, next: Outcome) -> Outcome {
        self.value = next.value.or(self.value);
        self.month = next.month.or(self.month);
        self.anchor_changed |= next.anchor_changed;
        self.focus = next.focus.or(self.focus);
        self.close |= next.close;
        self
    }
}

impl From<calendar::Outcome> for Outcome {
    fn from(out: calendar::Outcome) -> Outcome {
        Outcome {
            value: out.value,
            month: out.month,
            anchor_changed: out.anchor_changed,
            focus: out.focus,
            close: false,
        }
    }
}

/// How a field's text reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Date(Date),
    Empty,
    Unreadable,
}

impl Reading {
    fn date(self) -> Option<Date> {
        match self {
            Reading::Date(d) => Some(d),
            _ => None,
        }
    }
}

impl DatePicker {
    /// A date picker over `calendar`, which is in single or range mode, closing its popup on a
    /// pick. The calendar's first visible month is the one it goes back to on opening with
    /// nothing selected.
    pub fn new(calendar: Calendar) -> Result<DatePicker, ModeError> {
        if calendar.config().mode == Mode::Multiple {
            return Err(ModeError::Multiple);
        }
        Ok(DatePicker {
            over: (calendar.value().clone(), calendar.anchor()),
            first_month: calendar.month(),
            calendar,
            drafts: [None, None],
            invalid: [false, false],
            close_on_select: true,
        })
    }

    /// The calendar.
    pub fn calendar(&self) -> &Calendar {
        &self.calendar
    }

    /// The calendar, to change as a user would: a key or a press on a day, Previous or Next. A
    /// change of its value or its range's start leaves the typed text behind, for good: it is
    /// dropped by the next call that changes the picker, this one included, and doesn't come
    /// back when the value does. Take the calendar once per change: two changes in one borrow
    /// that end where they started keep the text.
    pub fn calendar_mut(&mut self) -> &mut Calendar {
        self.forget_stale();
        &mut self.calendar
    }

    /// A pick that completes a value closes the popup. Default: `true`.
    pub fn close_on_select(&self) -> bool {
        self.close_on_select
    }

    /// Whether a pick that completes a value, and a preset, close the popup.
    pub fn set_close_on_select(&mut self, close: bool) {
        self.close_on_select = close;
    }

    /// The picker takes a range, in two fields.
    pub fn is_range(&self) -> bool {
        matches!(self.calendar.config().mode, Mode::Range(_))
    }

    /// The text typed in the start field (`end` false) or the end field, shown in place of a
    /// date: text not committed yet, or committed and read as no date that can be picked.
    pub fn text(&self, end: bool) -> Option<&str> {
        match self.draft(end) {
            Some(Draft::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The date the start field (`end` false) or the end field shows when it shows no
    /// [`text`](Self::text). In single mode, the value in the start field. In range mode, a
    /// range's start waiting for its end in the start field, a lone end waiting in its own
    /// field, else the value's ends.
    pub fn date_at(&self, end: bool) -> Option<Date> {
        match self.draft(end) {
            Some(Draft::Date(d)) => return Some(*d),
            Some(Draft::Text(_)) => return None,
            None => {}
        }
        if !self.is_range() {
            return self
                .calendar
                .value()
                .dates()
                .first()
                .copied()
                .filter(|_| !end);
        }
        if let Some(anchor) = self.calendar.anchor() {
            return (!end).then_some(anchor);
        }
        match self.calendar.value() {
            Value::Range(Some((start, finish))) => Some(if end { *finish } else { *start }),
            _ => None,
        }
    }

    /// The start field's (`end` false) or the end field's text was committed and doesn't read
    /// as a date that can be picked.
    pub fn invalid(&self, end: bool) -> bool {
        self.fresh() && self.invalid[usize::from(end)]
    }

    /// Either field is [`invalid`](Self::invalid). It doesn't count a value that can't be picked
    /// ([`DatePicker::holds_blocked`]).
    pub fn any_invalid(&self) -> bool {
        self.invalid(false) || self.invalid(true)
    }

    /// The start (`end` false) or the end of the calendar's value can't be picked: it is out of
    /// bounds or unavailable, as a value the app sets can be. The field reads invalid for it, as
    /// in vercel. A range's first day waiting for its end isn't the value yet, so it never counts.
    pub fn holds_blocked(&self, end: bool, days: &Days<'_>) -> bool {
        let held = match self.calendar.value() {
            Value::Single(d) => d.filter(|_| !end),
            Value::Range(range) => range.map(|(start, finish)| if end { finish } else { start }),
            Value::Multiple(_) => None,
        };
        held.is_some_and(|d| self.blocked(d, days))
    }

    /// The user changed the start field's (`end` false) or the end field's text. Text typed over
    /// a value that has changed since is dropped first.
    pub fn set_text(&mut self, end: bool, text: &str) {
        self.forget_stale();
        self.drafts[usize::from(end)] = Some(Draft::Text(text.to_owned()));
    }

    /// Enter or a blur in the start field (`end` false) or the end field: its typed text becomes
    /// the value, or the field reads invalid. `read` reads text that isn't blank as a date, or
    /// `None`. Nothing happens to a field with no typed text.
    ///
    /// In range mode the other field's typed text reads too: both ends set the range, both
    /// empty clear it, and one end waits, a start as the calendar's range start. The calendar
    /// turns to the date read.
    pub fn commit(
        &mut self,
        end: bool,
        read: &dyn Fn(&str) -> Option<Date>,
        days: &Days<'_>,
    ) -> Outcome {
        self.forget_stale();
        let at = usize::from(end);
        let Some(Draft::Text(text)) = self.draft(end).cloned() else {
            return Outcome::default();
        };
        let parsed = match self.reading(&text, read) {
            Reading::Date(d) if self.blocked(d, days) => Reading::Unreadable,
            reading => reading,
        };
        if parsed == Reading::Unreadable {
            self.invalid[at] = true;
            return Outcome::default();
        }
        if !self.is_range() {
            let Ok(out) = self.calendar.set_value(Value::Single(parsed.date()), days) else {
                self.invalid[at] = true;
                return Outcome::default();
            };
            self.clear_drafts();
            return self.revealing(out, parsed.date());
        }
        let ends = [false, true].map(|other| {
            if other == end {
                return parsed;
            }
            match self.draft(other).cloned() {
                None => self.date_at(other).map_or(Reading::Empty, Reading::Date),
                Some(Draft::Date(d)) => Reading::Date(d),
                Some(Draft::Text(text)) => match self.reading(&text, read) {
                    Reading::Date(d) if self.blocked(d, days) => Reading::Unreadable,
                    reading => reading,
                },
            }
        });
        let out = match ends {
            [Reading::Date(start), Reading::Date(finish)] => {
                match self.calendar.set_range(Some(start), Some(finish), days) {
                    Ok(out) => out,
                    Err(_) => {
                        self.invalid[at] = true;
                        return Outcome::default();
                    }
                }
            }
            [Reading::Empty, Reading::Empty] => match self.calendar.set_range(None, None, days) {
                Ok(out) => out,
                Err(_) => {
                    self.invalid[at] = true;
                    return Outcome::default();
                }
            },
            [start, finish] => {
                let Ok(out) = self.calendar.set_range(start.date(), finish.date(), days) else {
                    self.invalid[at] = true;
                    return Outcome::default();
                };
                let kept = self.drafts.clone();
                self.drafts = [0, 1].map(|i| match ends[i] {
                    Reading::Date(d) => Some(Draft::Date(d)),
                    Reading::Empty => None,
                    Reading::Unreadable => kept[i].clone(),
                });
                let other_invalid = self.invalid[1 - at];
                self.invalid = [false, false];
                self.invalid[1 - at] = other_invalid;
                self.over = self.now();
                return self.revealing(out, parsed.date());
            }
        };
        self.clear_drafts();
        self.revealing(out, parsed.date())
    }

    /// What a key pressed in a field asks for, while the popup is `open` or not: Enter commits,
    /// and Alt+Down opens a closed popup. Nothing on a disabled picker.
    pub fn input_key(&self, key: &KeyPress<'_>, open: bool) -> InputKey {
        if self.calendar.disabled() {
            return InputKey::Pass;
        }
        match key.key {
            KeyName::Enter => InputKey::Commit,
            KeyName::Down if key.mods.alt && !open => InputKey::Open,
            _ => InputKey::Pass,
        }
    }

    /// The popup opens: one transaction that commits the text still typed in either field,
    /// shows the first selected date's month (kept within min and max), else a range's waiting
    /// start's, else the month the picker first showed, forgets the day focused last, and names
    /// the day focus goes to in [`Outcome::focus`]: the calendar's Tab stop.
    pub fn open(&mut self, read: &dyn Fn(&str) -> Option<Date>, days: &Days<'_>) -> Outcome {
        let mut out = Outcome::default();
        for end in [false, true] {
            out = out.then(self.commit(end, read, days));
        }
        let config = self.calendar.config();
        let shown = self.calendar.value().dates().first().copied();
        let shown = shown.or(self.calendar.anchor());
        let turned = match shown {
            Some(d) => self.calendar.reveal(d.clamp_to(config.min, config.max)),
            None => self.calendar.set_month(self.first_month),
        };
        out.month = turned.month.or(out.month);
        self.calendar.reset_focus();
        out.focus = self.calendar.tab_stop(days);
        out
    }

    /// Whether the calendar's `out` closes the popup: a pick completed a value, a date in single
    /// mode or a range's end, and `close_on_select` is on. A pick of the selected date counts.
    pub fn closes_after(&self, out: &calendar::Outcome) -> bool {
        out.picked && self.close_on_select
    }

    /// A user picks a whole value, as a preset or Clear with an empty value does: it drops a
    /// range's waiting start and the typed text, and turns the calendar to its first date.
    /// [`Outcome::close`] asks to close the popup when `close_on_select` is on. Refused, changing
    /// nothing, where [`DatePicker::can_pick`] is false.
    pub fn pick(&mut self, value: Value, days: &Days<'_>) -> Result<Outcome, Refused> {
        let out = self.apply(value, days)?;
        self.clear_drafts();
        let first = self.calendar.value().dates().first().copied();
        let mut out = self.revealing(out, first);
        out.close = self.close_on_select;
        Ok(out)
    }

    /// Clear: an empty value, as [`DatePicker::pick`] picks one, without closing the popup.
    pub fn clear(&mut self, days: &Days<'_>) -> Result<Outcome, Refused> {
        let empty = Value::empty(self.calendar.config().mode);
        let out = self.apply(empty, days)?;
        self.clear_drafts();
        Ok(out.into())
    }

    /// Whether a user can pick `value`: the picker is enabled and not read-only, the value is of
    /// its mode, and each date in it can be picked, a range by the range rules too. A preset that
    /// can't is disabled.
    pub fn can_pick(&self, value: &Value, days: &Days<'_>) -> bool {
        self.clone().apply(value.clone(), days).is_ok()
    }

    /// Whether the value is `value`, its dates in order: a preset reads pressed.
    pub fn holds(&self, value: &Value) -> bool {
        let mut dates = value.dates();
        dates.sort();
        match (self.calendar.value(), value) {
            (Value::Single(_), Value::Single(_)) | (Value::Range(_), Value::Range(_)) => {
                self.calendar.value().dates() == dates
            }
            _ => false,
        }
    }

    /// The app sets the value, as a user could pick it, dropping a range's waiting start and
    /// the typed text, and turning the calendar to its first date. Refused, changing nothing,
    /// where [`DatePicker::can_pick`] is false.
    pub fn set_value(&mut self, value: Value, days: &Days<'_>) -> Result<Outcome, Refused> {
        let out = self.apply(value, days)?;
        self.clear_drafts();
        let first = self.calendar.value().dates().first().copied();
        Ok(self.revealing(out, first))
    }

    fn apply(&mut self, value: Value, days: &Days<'_>) -> Result<calendar::Outcome, Refused> {
        match value {
            Value::Range(range) if self.is_range() => {
                let (start, end) = range.map(|(a, b)| (a.min(b), a.max(b))).unzip();
                self.calendar.set_range(start, end, days)
            }
            value => self.calendar.set_value(value, days),
        }
    }

    fn revealing(&mut self, out: impl Into<Outcome>, d: Option<Date>) -> Outcome {
        let out = out.into();
        let Some(d) = d else {
            return out;
        };
        let turned = self.calendar.reveal(d);
        Outcome {
            month: turned.month.or(out.month),
            ..out
        }
    }

    fn reading(&self, text: &str, read: &dyn Fn(&str) -> Option<Date>) -> Reading {
        if text.trim().is_empty() {
            return Reading::Empty;
        }
        read(text).map_or(Reading::Unreadable, Reading::Date)
    }

    fn blocked(&self, d: Date, days: &Days<'_>) -> bool {
        let config = self.calendar.config();
        config.min.is_some_and(|min| d < min)
            || config.max.is_some_and(|max| d > max)
            || (days.unavailable)(d)
    }

    fn draft(&self, end: bool) -> Option<&Draft> {
        self.drafts[usize::from(end)]
            .as_ref()
            .filter(|_| self.fresh())
    }

    fn now(&self) -> (Value, Option<Date>) {
        (self.calendar.value().clone(), self.calendar.anchor())
    }

    fn fresh(&self) -> bool {
        self.over.0 == *self.calendar.value() && self.over.1 == self.calendar.anchor()
    }

    /// Drops the typed text for good once the value or the range's start it was typed over has
    /// changed, so returning to them doesn't bring it back.
    fn forget_stale(&mut self) {
        if !self.fresh() {
            self.clear_drafts();
        }
    }

    fn clear_drafts(&mut self) {
        self.drafts = [None, None];
        self.invalid = [false, false];
        self.over = self.now();
    }
}
