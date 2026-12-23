use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, all, new_words, said, states};

type Step<T = ()> = Result<T, PatternError>;

const GRID: &str = "grid";
const ROW: &str = "row";
const HEADER: &str = "column-header";
const CELL: &str = "grid-cell";
const BUTTON: &str = "button";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};

/// A date as the year, the month from 1 to 12 and the day of the month.
pub type CalendarDate = (i32, u32, u32);

/// A calendar's grids of days, by the APG date picker dialog's grid and vercel's calendar
/// specs, in single, multiple or range selection, left to right or right to left.
///
/// The fixture's app lays out a focusable control, Previous, Next, the grids and another
/// focusable control, in that Tab order, and no other grid. It shows two counts in the tree,
/// each as the name of an element: how many times its change callback ran, and how many keys
/// other than Tab reached its own key handler around the calendar. That handler consumes no
/// key, so Enter and Space on Previous and Next pass it on their way to the button's press.
///
/// Expected dates come from the checker's own naive calendar of years 1 to 9999, never from
/// `ui_behaviors::date`, and every other expected value from here and the pattern's rules.
#[derive(Clone, Debug)]
pub struct CalendarPattern {
    /// The focusable control just before Previous in tree order.
    pub before_key: String,
    /// The focusable control just after the grids in tree order.
    pub after_key: String,
    /// The Previous button's accessible name.
    pub previous_name: String,
    /// The Next button's accessible name.
    pub next_name: String,
    /// How many dates the calendar selects.
    pub mode: ExpectedCalendarMode,
    /// How many months show at once, from 1.
    pub months: u8,
    /// Previous, Next and a key past the months shown turn the months by a whole page, else by
    /// as few months as they must.
    pub page_by_page: bool,
    /// The first day of the week, 0 for Sunday to 6 for Saturday.
    pub week_start: u8,
    /// Every grid draws six weeks.
    pub fixed_weeks: bool,
    /// The first grid's leading days and the last grid's trailing days of the months around
    /// them show.
    pub show_outside_days: bool,
    /// The first month shown at the start, as its year and month.
    pub first_month: (i32, u32),
    /// Today's date, which reads as the current date.
    pub today: Option<CalendarDate>,
    /// The value at the start: no date or one in single mode, any in multiple mode, and none or
    /// a range's start and end in range mode.
    pub value: Vec<CalendarDate>,
    /// The earliest date that can be focused or picked.
    pub min: Option<CalendarDate>,
    /// The latest.
    pub max: Option<CalendarDate>,
    /// Whether a date is unavailable: it takes focus, reads disabled and can't be picked.
    pub unavailable: fn(i32, u32, u32) -> bool,
    /// The calendar is laid out right to left: Left goes to the next day.
    pub rtl: bool,
    /// The calendar reads read-only: its days take focus and nothing is picked.
    pub read_only: bool,
    /// The calendar reads disabled: no day takes focus and nothing is picked or turned.
    pub disabled: bool,
    /// A day's accessible name, unique among the dates.
    pub day_name: fn(i32, u32, u32) -> String,
    /// A grid's accessible name, from its year and month.
    pub grid_name: fn(i32, u32) -> String,
    /// The heading over the months shown, from the first month's year and month to the last's.
    /// It is said when a user turns the months.
    pub heading: fn((i32, u32), (i32, u32)) -> String,
    /// The weekdays' accessible names, from Sunday.
    pub weekday_names: [String; 7],
    /// Named by how many times the app's change callback ran.
    pub changes_key: String,
    /// Named by how many keys other than Tab reached the app's key handler.
    pub app_keys_key: String,
}

/// How many dates a calendar selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedCalendarMode {
    /// One date. With `deselectable`, a second pick of it clears it.
    Single {
        /// A second pick of the selected date clears it.
        deselectable: bool,
    },
    /// Any number of dates, each pick toggling one.
    Multiple,
    /// A range from its start to its end, both included, picked start first.
    Range {
        /// The fewest days a range holds.
        min_days: Option<u32>,
        /// The most days a range holds.
        max_days: Option<u32>,
        /// A range may hold unavailable days.
        allow_unavailable: bool,
    },
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &CalendarPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = CalendarCheck::new(rt, p)?;
    c.enter()?;
    if p.disabled {
        c.disabled()?;
        c.buttons()?;
        return c.run.report.result();
    }
    if !matches!(c.focus, At::Day(_)) {
        c.pointer()?;
        c.buttons()?;
        return c.run.report.result();
    }
    c.arrows()?;
    c.quick()?;
    c.keys_it_leaves()?;
    c.edge(false)?;
    c.edge(true)?;
    c.selection()?;
    c.pointer()?;
    c.buttons()?;
    c.run.report.result()
}

/// A date of the checker's own calendar, from 0001-01-01 to 9999-12-31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Day {
    y: i32,
    m: u32,
    d: u32,
}

const FIRST: Day = Day { y: 1, m: 1, d: 1 };
const LAST: Day = Day {
    y: 9999,
    m: 12,
    d: 31,
};
const FIRST_MONTH: i64 = 12;
const LAST_MONTH: i64 = 9999 * 12 + 11;

fn leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in(y: i32, m: u32) -> u32 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn month_index((y, m): (i32, u32)) -> i64 {
    i64::from(y) * 12 + i64::from(m) - 1
}

fn month_at(index: i64) -> (i32, u32) {
    (index.div_euclid(12) as i32, index.rem_euclid(12) as u32 + 1)
}

impl Day {
    fn of((y, m, d): CalendarDate) -> Day {
        Day { y, m, d }
    }

    fn month(self) -> (i32, u32) {
        (self.y, self.m)
    }

    /// Days since 0001-01-01.
    fn ordinal(self) -> i64 {
        let years = i64::from(self.y) - 1;
        let months: i64 = (1..self.m).map(|m| i64::from(days_in(self.y, m))).sum();
        years * 365 + years / 4 - years / 100 + years / 400 + months + i64::from(self.d) - 1
    }

    /// 0 for Sunday: 0001-01-01 was a Monday.
    fn weekday(self) -> i64 {
        (self.ordinal() + 1) % 7
    }

    fn next(self) -> Option<Day> {
        Some(if self.d < days_in(self.y, self.m) {
            Day {
                d: self.d + 1,
                ..self
            }
        } else if self.m < 12 {
            Day {
                m: self.m + 1,
                d: 1,
                ..self
            }
        } else if self.y < 9999 {
            Day {
                y: self.y + 1,
                m: 1,
                d: 1,
            }
        } else {
            return None;
        })
    }

    fn previous(self) -> Option<Day> {
        Some(if self.d > 1 {
            Day {
                d: self.d - 1,
                ..self
            }
        } else if self.m > 1 {
            Day {
                m: self.m - 1,
                d: days_in(self.y, self.m - 1),
                ..self
            }
        } else if self.y > 1 {
            Day {
                y: self.y - 1,
                m: 12,
                d: 31,
            }
        } else {
            return None;
        })
    }

    /// `n` days on, a day at a time, stopping at either end of the dates.
    fn walk(self, n: i64) -> Day {
        let mut day = self;
        for _ in 0..n.unsigned_abs() {
            match if n > 0 { day.next() } else { day.previous() } {
                Some(next) => day = next,
                None => break,
            }
        }
        day
    }

    fn add_months(self, n: i64) -> Day {
        let index = month_index(self.month()) + n;
        if index < FIRST_MONTH {
            return FIRST;
        }
        if index > LAST_MONTH {
            return LAST;
        }
        let (y, m) = month_at(index);
        Day {
            y,
            m,
            d: self.d.min(days_in(y, m)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Day(Day),
    Before,
    After,
    Previous,
    Next,
}

/// What the calendar holds, as the pattern's rules say it changes.
struct Model {
    first: i64,
    focused: Option<Day>,
    value: Vec<Day>,
    anchor: Option<Day>,
    hover: Option<Day>,
    changes: u64,
}

/// One cell as it reads: its name, its states but focus, whether it reads as the current date,
/// and whether it takes focus.
type CellRead = (String, Vec<String>, bool, bool);

enum Input {
    Key(Key, Mods),
    Quick(Vec<Key>),
    Click(Day),
    ClickButton(bool),
    /// A key on Next (`true`) or Previous, which the checker focuses first.
    ButtonKey(bool, Key),
    Hover(Day),
    Focus(Day),
}

struct CalendarCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p CalendarPattern,
    m: Model,
    focus: At,
    ring: bool,
    /// The day the pointer moved onto last, until it moves away.
    pointer: Option<Day>,
}

impl<'a, 'p, S: 'static> CalendarCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p CalendarPattern) -> Step<Self> {
        let mut run = PatternRun::new(rt);
        let mut value: Vec<Day> = p.value.iter().copied().map(Day::of).collect();
        value.sort();
        if !matches!(p.mode, ExpectedCalendarMode::Range { .. }) {
            value.dedup();
        }
        let shape = match p.mode {
            ExpectedCalendarMode::Single { .. } => value.len() <= 1,
            ExpectedCalendarMode::Multiple => true,
            ExpectedCalendarMode::Range { .. } => matches!(value.len(), 0 | 2),
        };
        run.check("fixture: a value of its mode's shape", true, shape)?;
        run.check("fixture: a week start from 0 to 6", true, p.week_start < 7)?;
        run.check("fixture: at least one month", true, p.months >= 1)?;
        let bounds = match (p.min, p.max) {
            (Some(min), Some(max)) => Day::of(min) <= Day::of(max),
            _ => true,
        };
        run.check("fixture: min before max", true, bounds)?;
        let mut c = CalendarCheck {
            run,
            p,
            m: Model {
                first: month_index(p.first_month),
                focused: None,
                value,
                anchor: None,
                hover: None,
                changes: 0,
            },
            focus: At::Before,
            ring: true,
            pointer: None,
        };
        let changes = c.counted("start", &p.changes_key)?;
        c.m.changes = changes;
        let tree = c.run.focus("start: focus before", &p.before_key)?;
        c.expect("start", &tree)?;
        Ok(c)
    }

    // The pattern's rules.

    fn count(&self) -> i64 {
        i64::from(self.p.months)
    }

    fn months(&self) -> Vec<(i32, u32)> {
        (0..self.count())
            .map(|i| month_at(self.m.first + i))
            .collect()
    }

    fn visible(&self) -> (Day, Day) {
        let (y, m) = month_at(self.m.first);
        let (ly, lm) = month_at(self.m.first + self.count() - 1);
        (
            Day { y, m, d: 1 },
            Day {
                y: ly,
                m: lm,
                d: days_in(ly, lm),
            },
        )
    }

    fn shows(&self, d: Day) -> bool {
        let (start, end) = self.visible();
        start <= d && d <= end
    }

    fn in_bounds(&self, d: Day) -> bool {
        self.p.min.is_none_or(|min| Day::of(min) <= d)
            && self.p.max.is_none_or(|max| d <= Day::of(max))
    }

    fn clamped(&self, d: Day) -> Day {
        let d = self.p.max.map_or(d, |max| d.min(Day::of(max)));
        self.p.min.map_or(d, |min| d.max(Day::of(min)))
    }

    fn unavailable(&self, d: Day) -> bool {
        (self.p.unavailable)(d.y, d.m, d.d)
    }

    fn pickable(&self, d: Day) -> bool {
        self.in_bounds(d) && !self.unavailable(d)
    }

    fn focusable(&self, d: Day) -> bool {
        !self.p.disabled && self.shows(d) && self.in_bounds(d)
    }

    fn range_to(&self, anchor: Day, d: Day) -> Option<(Day, Day)> {
        let ExpectedCalendarMode::Range {
            min_days,
            max_days,
            allow_unavailable,
        } = self.p.mode
        else {
            return None;
        };
        if !self.pickable(anchor) || !self.pickable(d) {
            return None;
        }
        let (start, end) = (anchor.min(d), anchor.max(d));
        let length = end.ordinal() - start.ordinal() + 1;
        if min_days.is_some_and(|least| length < i64::from(least))
            || max_days.is_some_and(|most| length > i64::from(most))
        {
            return None;
        }
        let mut day = Some(start);
        while let Some(at) = day.filter(|&at| at <= end) {
            if !allow_unavailable && self.unavailable(at) {
                return None;
            }
            day = at.next();
        }
        Some((start, end))
    }

    fn shown_range(&self) -> Option<(Day, Day)> {
        if !matches!(self.p.mode, ExpectedCalendarMode::Range { .. }) {
            return None;
        }
        match self.m.anchor {
            Some(anchor) => Some(
                self.m
                    .hover
                    .and_then(|hover| self.range_to(anchor, hover))
                    .unwrap_or((anchor, anchor)),
            ),
            None => match self.m.value[..] {
                [start, end] => Some((start, end)),
                _ => None,
            },
        }
    }

    fn selected(&self, d: Day) -> bool {
        match self.shown_range() {
            Some((start, end)) => start <= d && d <= end,
            None => self.m.value.contains(&d),
        }
    }

    fn day_disabled(&self, d: Day) -> bool {
        let refused_end = self
            .m
            .anchor
            .is_some_and(|anchor| d != anchor && self.range_to(anchor, d).is_none());
        self.p.disabled || !self.in_bounds(d) || self.unavailable(d) || refused_end
    }

    /// The day focused last while it shows, else the first selected date that shows and can be
    /// picked, else today, else the first date that can be picked from the first day shown
    /// within min and max, else that first date when it takes focus.
    fn stop(&self) -> Option<Day> {
        if self.p.disabled {
            return None;
        }
        if let Some(focused) = self.m.focused.filter(|&d| self.focusable(d)) {
            return Some(focused);
        }
        let shown_and_pickable = |d: &Day| self.shows(*d) && self.pickable(*d);
        if let Some(&selected) = self.m.value.iter().find(|d| shown_and_pickable(d)) {
            return Some(selected);
        }
        if let Some(today) = self.p.today.map(Day::of).filter(shown_and_pickable) {
            return Some(today);
        }
        let (start, end) = self.visible();
        let first = self.clamped(start);
        if !self.focusable(first) {
            return None;
        }
        let mut day = Some(first);
        while let Some(at) = day.filter(|&at| at <= end && self.in_bounds(at)) {
            if !self.unavailable(at) {
                return Some(at);
            }
            day = at.next();
        }
        Some(first)
    }

    /// Each week of the `i`th grid, with the days it shows.
    fn weeks(&self, i: i64) -> Vec<Vec<Day>> {
        let (y, m) = month_at(self.m.first + i);
        let first = Day { y, m, d: 1 };
        let last = Day {
            y,
            m,
            d: days_in(y, m),
        };
        let lead = (first.weekday() - i64::from(self.p.week_start)).rem_euclid(7);
        let cells = lead + i64::from(last.d);
        let rows = if self.p.fixed_weeks {
            6
        } else {
            (cells + 6) / 7
        };
        let start = first.ordinal() - lead;
        (0..rows)
            .map(|row| {
                (0..7)
                    .filter_map(|col| {
                        let ordinal = start + row * 7 + col;
                        if ordinal < 0 || ordinal > LAST.ordinal() {
                            return None;
                        }
                        let day = first.walk(ordinal - first.ordinal());
                        let shown = (first <= day && day <= last)
                            || (self.p.show_outside_days
                                && if day < first {
                                    i == 0
                                } else {
                                    i == self.count() - 1
                                });
                        shown.then_some(day)
                    })
                    .collect()
            })
            .collect()
    }

    fn fit(&self, index: i64) -> i64 {
        index.clamp(FIRST_MONTH, LAST_MONTH - (self.count() - 1))
    }

    /// Turns the months, if they must, to show `d`. Returns whether they turned.
    fn turn_to(&mut self, d: Day) -> bool {
        if self.shows(d) {
            return false;
        }
        let target = month_index(d.month());
        let first = if self.p.page_by_page {
            let offset = target - self.m.first;
            self.m.first + offset.div_euclid(self.count()) * self.count()
        } else if target < self.m.first {
            target
        } else {
            target - (self.count() - 1)
        };
        self.turn(first)
    }

    fn turn(&mut self, first: i64) -> bool {
        let first = self.fit(first);
        let turned = first != self.m.first;
        self.m.first = first;
        turned
    }

    fn can_step(&self, forward: bool) -> bool {
        if self.p.disabled {
            return false;
        }
        let last = self.m.first + self.count() - 1;
        if forward {
            last < LAST_MONTH
                && self
                    .p
                    .max
                    .is_none_or(|max| month_index(Day::of(max).month()) > last)
        } else {
            self.m.first > FIRST_MONTH
                && self
                    .p
                    .min
                    .is_none_or(|min| month_index(Day::of(min).month()) < self.m.first)
        }
    }

    fn pick(&mut self, d: Day) {
        if self.p.disabled || self.p.read_only || !self.pickable(d) {
            return;
        }
        let before = self.m.value.clone();
        match self.p.mode {
            ExpectedCalendarMode::Single { deselectable } => {
                self.m.value = if deselectable && before == [d] {
                    Vec::new()
                } else {
                    vec![d]
                };
            }
            ExpectedCalendarMode::Multiple => match self.m.value.binary_search(&d) {
                Ok(at) => {
                    self.m.value.remove(at);
                }
                Err(at) => self.m.value.insert(at, d),
            },
            ExpectedCalendarMode::Range { .. } => match self.m.anchor {
                None => {
                    self.m.anchor = Some(d);
                    self.m.hover = Some(d);
                }
                Some(anchor) => match self.range_to(anchor, d) {
                    Some((start, end)) => {
                        self.m.anchor = None;
                        self.m.hover = None;
                        self.m.value = vec![start, end];
                    }
                    None => self.m.hover = Some(d),
                },
            },
        }
        if self.m.value != before {
            self.m.changes += 1;
        }
    }

    fn hover(&mut self, d: Day) {
        if self.m.anchor.is_some() {
            self.m.hover = Some(d);
        }
    }

    /// The pointer leaves `d`: a preview that ends on it goes back to the focused day.
    fn leave(&mut self, d: Day) {
        if self.m.anchor.is_some() && self.m.hover == Some(d) {
            self.m.hover = self.m.focused;
        }
    }

    /// A key on the focused day `on`: whether a month turned, and whether the key reached the
    /// app.
    fn on_key(&mut self, on: Day, key: &Key, mods: Mods) -> (bool, bool) {
        let modified = mods.alt || mods.cmd || mods.ctrl || mods.logo;
        let back = if self.p.rtl { 1 } else { -1 };
        let along = (on.weekday() - i64::from(self.p.week_start)).rem_euclid(7);
        let target = match key {
            Key::Enter if !modified => {
                self.pick(on);
                return (false, false);
            }
            Key::Text(t) if t == " " && !modified => {
                self.pick(on);
                return (false, false);
            }
            Key::Escape if self.m.anchor.is_some() => {
                self.m.anchor = None;
                self.m.hover = None;
                return (false, false);
            }
            _ if modified => return (false, true),
            Key::Left => on.walk(back),
            Key::Right => on.walk(-back),
            Key::Up => on.walk(-7),
            Key::Down => on.walk(7),
            Key::Home => on.walk(-along),
            Key::End => on.walk(6 - along),
            Key::PageUp => on.add_months(if mods.shift { -12 } else { -1 }),
            Key::PageDown => on.add_months(if mods.shift { 12 } else { 1 }),
            _ => return (false, true),
        };
        let to = self.clamped(target);
        self.m.focused = Some(to);
        let turned = self.turn_to(to);
        if to != on {
            self.focus = At::Day(to);
            self.ring = true;
            self.hover_after_a_move(to);
        }
        (turned, false)
    }

    fn hover_after_a_move(&mut self, to: Day) {
        if self.m.anchor.is_some() {
            self.m.hover = Some(to);
        }
    }

    /// A pointer press on the day `d`, which the pointer moved onto first. Returns whether a
    /// month turned.
    fn press(&mut self, d: Day) -> bool {
        self.ring = false;
        if self.p.disabled {
            return false;
        }
        self.hover(d);
        self.pick(d);
        if !self.in_bounds(d) {
            return false;
        }
        let turned = self.turn_to(d);
        self.m.focused = Some(d);
        self.focus = At::Day(d);
        turned
    }

    fn heading(&self) -> String {
        let months = self.months();
        (self.p.heading)(months[0], months[months.len() - 1])
    }

    // Reading the tree.

    fn expect(&mut self, step: &str, tree: &Value) -> Step {
        let p = self.p;
        let months = self.months();
        let grids = all(tree, |n| n["role"] == GRID);
        self.run.check(
            &format!("{step}: the grids' names"),
            months.iter().map(|&(y, m)| (p.grid_name)(y, m)).collect(),
            grids
                .iter()
                .map(|g| g["name"].as_str().unwrap_or_default().to_owned())
                .collect::<Vec<_>>(),
        )?;
        let weekdays: Vec<String> = (0..7)
            .map(|i| p.weekday_names[(usize::from(p.week_start) + i) % 7].clone())
            .collect();
        let elements = self.run.rt.elements();
        let focusable = |key: &str| {
            elements
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && !e.exiting && e.focusable)
        };
        let multiple = !matches!(p.mode, ExpectedCalendarMode::Single { .. });
        let grid_states: Vec<&str> = [
            (p.disabled, "disabled"),
            (p.read_only, "read-only"),
            (multiple, "multiselectable"),
        ]
        .into_iter()
        .filter_map(|(on, state)| on.then_some(state))
        .collect();
        for (i, (grid, &(y, m))) in grids.iter().zip(&months).enumerate() {
            let grid_name = (p.grid_name)(y, m);
            let read: Vec<&str> = states(grid)
                .into_iter()
                .filter(|s| ["disabled", "read-only", "multiselectable"].contains(s))
                .collect();
            self.run.check(
                &format!("{step}: {grid_name}'s disabled, read-only and multiselectable states"),
                grid_states.clone(),
                read,
            )?;
            let rows: Vec<&Value> = grid["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["role"] == ROW)
                .collect();
            let headers: Vec<String> = rows
                .first()
                .map(|row| children_with(row, HEADER))
                .into_iter()
                .flatten()
                .map(|h| h["name"].as_str().unwrap_or_default().to_owned())
                .collect();
            self.run.check(
                &format!("{step}: {grid_name}'s first row, its column headers"),
                weekdays.clone(),
                headers,
            )?;
            let observed: Vec<Vec<CellRead>> = rows
                .iter()
                .skip(1)
                .map(|row| {
                    children_with(row, CELL)
                        .into_iter()
                        .map(|cell| {
                            let key = cell["key"].as_str().unwrap_or_default();
                            (
                                cell["name"].as_str().unwrap_or_default().to_owned(),
                                states(cell)
                                    .into_iter()
                                    .filter(|&s| s != "focused")
                                    .map(str::to_owned)
                                    .collect(),
                                cell["current"] == "date",
                                focusable(key),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|week| !week.is_empty())
                .collect();
            let expected: Vec<Vec<CellRead>> = self
                .weeks(i as i64)
                .into_iter()
                .map(|week| week.into_iter().map(|d| self.cell(d)).collect::<Vec<_>>())
                .filter(|week| !week.is_empty())
                .collect();
            self.run.check(
                &format!("{step}: {grid_name}'s weeks (name, states, today, takes focus)"),
                expected,
                observed,
            )?;
            let inside: Vec<&Value> = all(grid, |n| n["role"] == CELL)
                .into_iter()
                .flat_map(|cell| cell["children"].as_array().into_iter().flatten())
                .flat_map(|child| all(child, |n| actions(n).contains(&"focus")))
                .collect();
            self.run.check(
                &format!("{step}: {grid_name}'s days hold nothing that takes focus"),
                Vec::<String>::new(),
                inside
                    .iter()
                    .map(|n| n["name"].as_str().unwrap_or_default().to_owned())
                    .collect(),
            )?;
        }
        for (forward, name) in [(false, &p.previous_name), (true, &p.next_name)] {
            let found = all(tree, |n| n["role"] == BUTTON && n["name"] == name.as_str());
            self.run
                .check(&format!("{step}: one button named {name}"), 1, found.len())?;
            let disabled = states(found[0]).contains(&"disabled");
            self.run.check(
                &format!("{step}: {name} reads disabled"),
                !self.can_step(forward),
                disabled,
            )?;
        }
        let heading = self.heading();
        let headings = all(tree, |n| n["name"] == heading.as_str() && n["role"] != GRID);
        self.run.check(
            &format!("{step}: the heading {heading:?} shows"),
            true,
            !headings.is_empty(),
        )?;
        let focus = self.key_of(step, tree, self.focus)?;
        self.run.focused(step, &focus, self.ring)?;
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run.check(
            &format!("{step}: change callbacks"),
            self.m.changes,
            changes,
        )
    }

    fn cell(&self, d: Day) -> CellRead {
        let mut states = Vec::new();
        if self.day_disabled(d) {
            states.push("disabled".to_owned());
        }
        if self.shows(d) {
            let selected = if self.selected(d) {
                "selected"
            } else {
                "unselected"
            };
            states.push(selected.to_owned());
        }
        (
            (self.p.day_name)(d.y, d.m, d.d),
            states,
            self.p.today.map(Day::of) == Some(d),
            self.focusable(d),
        )
    }

    fn key_of(&mut self, step: &str, tree: &Value, at: At) -> Step<String> {
        let p = self.p;
        let (role, name) = match at {
            At::Before => return Ok(p.before_key.clone()),
            At::After => return Ok(p.after_key.clone()),
            At::Previous => (BUTTON, p.previous_name.clone()),
            At::Next => (BUTTON, p.next_name.clone()),
            At::Day(d) => (CELL, (p.day_name)(d.y, d.m, d.d)),
        };
        let found = all(tree, |n| n["role"] == role && n["name"] == name.as_str());
        self.run
            .check(&format!("{step}: one {role} named {name}"), 1, found.len())?;
        Ok(found[0]["key"].as_str().unwrap_or_default().to_owned())
    }

    fn counted(&mut self, step: &str, key: &str) -> Step<u64> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the calendar consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, key)
    }

    // Driving it.

    fn act(&mut self, step: &str, input: Input) -> Step {
        let before = said(&self.run.settle(step)?);
        let keys_before = self.counted(step, &self.p.app_keys_key)?;
        let tree = self.run.settle(step)?;
        let (turned, app_keys) = match &input {
            Input::Key(key, mods) => self.key_on_day(step, key, *mods)?,
            Input::Quick(keys) => {
                let mut turned = false;
                for key in keys {
                    turned |= self.key_on_day(step, key, PLAIN)?.0;
                }
                (turned, false)
            }
            Input::Click(d) => {
                let turned = self.press(*d);
                self.leave(*d);
                (turned, false)
            }
            Input::ClickButton(forward) | Input::ButtonKey(forward, _) => {
                let by_key = matches!(input, Input::ButtonKey(..));
                self.ring = by_key;
                self.focus = if *forward { At::Next } else { At::Previous };
                let turned = self.can_step(*forward) && {
                    let by = if self.p.page_by_page { self.count() } else { 1 };
                    self.turn(self.m.first + if *forward { by } else { -by })
                };
                (turned, by_key)
            }
            Input::Hover(d) => {
                self.hover(*d);
                self.pointer = Some(*d);
                (false, false)
            }
            Input::Focus(d) => {
                self.m.focused = Some(*d);
                self.focus = At::Day(*d);
                self.ring = true;
                (false, false)
            }
        };
        let tree = match input {
            Input::Key(key, mods) => self.run.key(step, key, mods)?,
            Input::Quick(keys) => {
                for key in keys {
                    self.run.rt.key(KeyEvent { key, mods: PLAIN });
                    self.run.rt.frame(FRAME);
                }
                self.run.settle(step)?
            }
            Input::Click(d) => {
                let key = self.key_of(step, &tree, At::Day(d))?;
                self.click(step, &key)?
            }
            Input::ClickButton(forward) => {
                let at = if forward { At::Next } else { At::Previous };
                let key = self.key_of(step, &tree, at)?;
                self.click(step, &key)?
            }
            Input::ButtonKey(forward, key) => {
                let at = if forward { At::Next } else { At::Previous };
                let name = self.key_of(step, &tree, at)?;
                self.run.focus(step, &name)?;
                self.run.key(step, key.clone(), PLAIN)?;
                self.run.key_up(step, key, PLAIN)?
            }
            Input::Hover(d) => {
                let key = self.key_of(step, &tree, At::Day(d))?;
                self.run.hover(step, &key)?;
                self.run.settle(step)?
            }
            Input::Focus(d) => {
                let key = self.key_of(step, &tree, At::Day(d))?;
                self.run.focus(step, &key)?
            }
        };
        self.expect(step, &tree)?;
        let words = turned.then(|| self.heading());
        let new = new_words(said(&tree), &before);
        self.run
            .check(&format!("{step}: what was said"), words, new)?;
        self.away(step)?;
        let keys_after = self.counted(step, &self.p.app_keys_key)?;
        self.run.check(
            &format!("{step}: keys that reached the app"),
            u64::from(app_keys),
            keys_after - keys_before,
        )?;
        self.tab_probe(step)
    }

    fn key_on_day(&mut self, step: &str, key: &Key, mods: Mods) -> Step<(bool, bool)> {
        let At::Day(on) = self.focus else {
            self.run
                .check(&format!("{step}: focus on a day"), true, false)?;
            return Ok((false, false));
        };
        Ok(self.on_key(on, key, mods))
    }

    /// A press and release where the pointer moved onto `key`, then the pointer away, onto the
    /// control before, so it previews nothing as the months turn under it.
    fn click(&mut self, step: &str, key: &str) -> Step<Value> {
        let away = self.run.point(step, &self.p.before_key)?;
        let (x, y) = self.run.point(step, key)?;
        self.run.hover_at((x, y));
        self.run.rt.pointer_down(x, y);
        self.run.rt.pointer_up(x, y);
        self.run.hover_at(away);
        self.run.settle(step)
    }

    fn away(&mut self, step: &str) -> Step {
        let away = self.run.point(step, &self.p.before_key)?;
        self.run.hover_at(away);
        if let Some(d) = self.pointer.take() {
            self.leave(d);
        }
        Ok(())
    }

    fn tab(&mut self, step: &str, shift: bool) -> Step {
        let stop = self.stop().map(At::Day);
        let order: Vec<At> = [At::Before, At::Previous, At::Next]
            .into_iter()
            .chain(stop)
            .chain([At::After])
            .collect();
        let here = match self.focus {
            At::Day(_) => order.iter().position(|&at| Some(at) == stop),
            at => order.iter().position(|&o| o == at),
        };
        let Some(here) = here else {
            return self
                .run
                .check(&format!("{step}: focus in the Tab order"), true, false);
        };
        let to = if shift {
            here.saturating_sub(1)
        } else {
            (here + 1).min(order.len() - 1)
        };
        let name = if shift { "Shift+Tab" } else { "Tab" };
        let probe = format!("{step}, then {name}");
        let tree = self
            .run
            .key(&probe, Key::Tab, if shift { SHIFT } else { PLAIN })?;
        self.focus = order[to];
        self.ring = true;
        if let At::Day(d) = self.focus {
            self.m.focused = Some(d);
        }
        let key = self.key_of(&probe, &tree, self.focus)?;
        self.run.focused(&probe, &key, true)
    }

    /// From a day, Tab leaves the grids and Shift+Tab comes back to the same day, past which
    /// Shift+Tab reaches Next: the grids hold one Tab stop.
    fn tab_probe(&mut self, step: &str) -> Step {
        if !matches!(self.focus, At::Day(_)) {
            return Ok(());
        }
        for shift in [false, true, true, false] {
            self.tab(step, shift)?;
        }
        let tree = self.run.settle(step)?;
        self.expect(&format!("{step}, after the Tab probe"), &tree)
    }

    // The steps.

    fn enter(&mut self) -> Step {
        let walk = if self.stop().is_some() { 4 } else { 3 };
        for _ in 0..walk {
            self.tab("Tab from before", false)?;
        }
        let tree = self.run.settle("Tab from before")?;
        self.expect("Tab from before", &tree)?;
        if self.stop().is_some() {
            self.tab("Shift+Tab back onto the stop", true)?;
        }
        Ok(())
    }

    fn disabled(&mut self) -> Step {
        let (start, end) = self.visible();
        for d in [start, end] {
            self.act(
                &format!("a press on {d:?} of a disabled calendar"),
                Input::Click(d),
            )?;
        }
        self.act("a press on the disabled Next", Input::ClickButton(true))
    }

    fn arrows(&mut self) -> Step {
        let shift_page_down = Input::Key(Key::PageDown, SHIFT);
        let shift_page_up = Input::Key(Key::PageUp, SHIFT);
        let keys = [
            ("Right", Input::Key(Key::Right, PLAIN)),
            ("Down", Input::Key(Key::Down, PLAIN)),
            ("Left", Input::Key(Key::Left, PLAIN)),
            ("Up", Input::Key(Key::Up, PLAIN)),
            ("End", Input::Key(Key::End, PLAIN)),
            ("Home", Input::Key(Key::Home, PLAIN)),
            ("PageDown", Input::Key(Key::PageDown, PLAIN)),
            ("PageUp", Input::Key(Key::PageUp, PLAIN)),
            ("Shift+PageDown", shift_page_down),
            ("Shift+PageUp", shift_page_up),
        ];
        for (name, input) in keys {
            let step = format!("{name} from {:?}", self.focus);
            self.act(&step, input)?;
        }
        Ok(())
    }

    fn quick(&mut self) -> Step {
        let keys = vec![
            Key::PageDown,
            Key::PageDown,
            Key::PageDown,
            Key::Right,
            Key::Right,
        ];
        self.act(
            "three Page Downs and two Rights, a frame each",
            Input::Quick(keys),
        )?;
        self.act(
            "three Page Ups, a frame each",
            Input::Quick(vec![Key::PageUp, Key::PageUp, Key::PageUp]),
        )
    }

    fn keys_it_leaves(&mut self) -> Step {
        for (name, key, mods) in [
            ("Alt+Right", Key::Right, ALT),
            ("Cmd+Right", Key::Right, CMD),
            ("Ctrl+Right", Key::Right, CTRL),
            ("Cmd+PageDown", Key::PageDown, CMD),
            ("Ctrl+Enter", Key::Enter, CTRL),
            ("q", Key::Text("q".into()), PLAIN),
        ] {
            self.act(&format!("{name} goes to the app"), Input::Key(key, mods))?;
        }
        if self.m.anchor.is_none() {
            self.act(
                "Escape with no range started goes to the app",
                Input::Key(Key::Escape, PLAIN),
            )?;
        }
        Ok(())
    }

    /// Walks focus to min, or to the first date, and on: every key that would go past it stays
    /// on it. Only when that end is within about a year of focus.
    fn edge(&mut self, forward: bool) -> Step {
        let edge = if forward {
            self.p.max.map_or(LAST, Day::of)
        } else {
            self.p.min.map_or(FIRST, Day::of)
        };
        let At::Day(mut on) = self.focus else {
            return Ok(());
        };
        if (edge.ordinal() - on.ordinal()).abs() > 400 {
            return Ok(());
        }
        let sign: i64 = if forward { 1 } else { -1 };
        let (page, week, day) = if forward {
            (
                Key::PageDown,
                Key::Down,
                if self.p.rtl { Key::Left } else { Key::Right },
            )
        } else {
            (
                Key::PageUp,
                Key::Up,
                if self.p.rtl { Key::Right } else { Key::Left },
            )
        };
        let toward = |from: Day, to: Day| (to.ordinal() - from.ordinal()) * sign;
        for _ in 0..40 {
            if on == edge {
                break;
            }
            let key = if toward(on.add_months(sign), edge) >= 0 && on.add_months(sign) != on {
                page.clone()
            } else if toward(on.walk(7 * sign), edge) >= 0 {
                week.clone()
            } else {
                day.clone()
            };
            self.act(
                &format!("{key:?} toward {edge:?} from {on:?}"),
                Input::Key(key, PLAIN),
            )?;
            let At::Day(now) = self.focus else {
                return Ok(());
            };
            on = now;
        }
        let end = if forward { Key::End } else { Key::Home };
        for (key, mods) in [
            (day, PLAIN),
            (week, PLAIN),
            (end, PLAIN),
            (page.clone(), PLAIN),
            (page, SHIFT),
        ] {
            let step = format!("{key:?} at {edge:?} stays");
            self.act(&step, Input::Key(key, mods))?;
        }
        Ok(())
    }

    fn selection(&mut self) -> Step {
        let enter = || Input::Key(Key::Enter, PLAIN);
        let space = || Input::Key(Key::Text(" ".into()), PLAIN);
        let right = || Input::Key(Key::Right, PLAIN);
        match self.p.mode {
            ExpectedCalendarMode::Single { .. } | ExpectedCalendarMode::Multiple => {
                self.act("Enter picks the focused day", enter())?;
                self.act("Right", right())?;
                self.act("Space picks the focused day", space())?;
                self.act("Space on it again", space())?;
            }
            ExpectedCalendarMode::Range { .. } => {
                self.act("Enter starts a range", enter())?;
                self.act("Right previews the range", right())?;
                self.act("Right previews a longer range", right())?;
                self.act("Escape drops the start", Input::Key(Key::Escape, PLAIN))?;
                self.act("Enter starts a range again", enter())?;
                self.act(
                    "Left ends it before its start",
                    Input::Key(Key::Left, PLAIN),
                )?;
                self.act("Left again", Input::Key(Key::Left, PLAIN))?;
                self.act("Enter ends the range", enter())?;
                if self.m.anchor.is_some() {
                    self.act(
                        "Escape drops the start kept",
                        Input::Key(Key::Escape, PLAIN),
                    )?;
                }
                self.range_to_the_last_day()?;
            }
        }
        let (start, end) = self.visible();
        let unavailable = {
            let mut day = Some(start);
            let mut found = None;
            while let Some(at) = day.filter(|&at| at <= end) {
                if self.focusable(at) && self.unavailable(at) {
                    found = Some(at);
                    break;
                }
                day = at.next();
            }
            found
        };
        if let Some(d) = unavailable {
            self.act(&format!("focus the unavailable {d:?}"), Input::Focus(d))?;
            self.act(&format!("Enter on the unavailable {d:?}"), enter())?;
        }
        Ok(())
    }

    /// A range from three days before the last day the calendar shows within max to that day:
    /// with the last month 9999-12, a range that ends on the last date.
    fn range_to_the_last_day(&mut self) -> Step {
        let last = self.clamped(self.visible().1);
        let start = last.walk(-3);
        if !self.focusable(start) || !self.focusable(last) {
            return Ok(());
        }
        self.act(&format!("focus {start:?}"), Input::Focus(start))?;
        self.act("Enter starts a range", Input::Key(Key::Enter, PLAIN))?;
        let later = if self.p.rtl { Key::Left } else { Key::Right };
        for _ in 0..3 {
            self.act("a day later", Input::Key(later.clone(), PLAIN))?;
        }
        self.act(
            &format!("Enter ends the range on {last:?}"),
            Input::Key(Key::Enter, PLAIN),
        )?;
        if self.m.anchor.is_some() {
            self.act(
                "Escape drops the start kept",
                Input::Key(Key::Escape, PLAIN),
            )?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Step {
        let (start, end) = self.visible();
        let at = match self.focus {
            At::Day(d) => Some(d),
            _ => None,
        };
        let mut pickable = Vec::new();
        let mut day = Some(start);
        while let Some(d) = day.filter(|&d| d <= end) {
            if self.focusable(d) && self.pickable(d) && Some(d) != at {
                pickable.push(d);
            }
            day = d.next();
        }
        if let Some(&first) = pickable.first() {
            self.act(&format!("a press on {first:?}"), Input::Click(first))?;
        }
        if let Some(&other) = pickable.get(2) {
            if self.m.anchor.is_some() {
                self.act(
                    &format!("the pointer rests on {other:?}"),
                    Input::Hover(other),
                )?;
            }
            self.act(&format!("a press on {other:?}"), Input::Click(other))?;
            if self.m.anchor.is_some() {
                self.act(
                    "Escape drops the start kept",
                    Input::Key(Key::Escape, PLAIN),
                )?;
            }
        }
        let grids: Vec<Vec<Day>> = (0..self.count()).flat_map(|i| self.weeks(i)).collect();
        let shown: Vec<Day> = grids.into_iter().flatten().collect();
        if let Some(&past) = shown.iter().find(|&&d| !self.in_bounds(d)) {
            self.act(
                &format!("a press on {past:?}, past min or max"),
                Input::Click(past),
            )?;
        }
        if let Some(&outside) = shown.iter().find(|&&d| !self.shows(d) && self.in_bounds(d)) {
            self.act(
                &format!("a press on {outside:?}, another month's day"),
                Input::Click(outside),
            )?;
        }
        for forward in [true, false] {
            let name = if forward { "Next" } else { "Previous" };
            self.act(&format!("a press on {name}"), Input::ClickButton(forward))?;
        }
        Ok(())
    }

    /// Enter and Space on Next, then on Previous, each turning the months as a press does.
    fn buttons(&mut self) -> Step {
        for forward in [true, false] {
            let name = if forward { "Next" } else { "Previous" };
            for (key_name, key) in [("Enter", Key::Enter), ("Space", Key::Text(" ".into()))] {
                self.act(
                    &format!("{key_name} on {name}"),
                    Input::ButtonKey(forward, key),
                )?;
            }
        }
        Ok(())
    }
}

fn actions(node: &Value) -> Vec<&str> {
    node["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn children_with<'t>(node: &'t Value, role: &str) -> Vec<&'t Value> {
    node["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["role"] == role)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_naive_calendar_knows_its_weekdays_and_ends() {
        assert_eq!(Day::of((1, 1, 1)).weekday(), 1, "a Monday");
        assert_eq!(Day::of((2026, 10, 16)).weekday(), 5, "a Friday");
        assert_eq!(Day::of((9999, 12, 31)).weekday(), 5, "a Friday");
        assert_eq!(LAST.next(), None);
        assert_eq!(FIRST.previous(), None);
        assert_eq!(Day::of((2024, 1, 31)).add_months(1), Day::of((2024, 2, 29)));
        assert_eq!(Day::of((1, 2, 15)).add_months(-2), FIRST);
        assert_eq!(Day::of((9999, 12, 30)).walk(5), LAST);
        assert_eq!(
            Day::of((2000, 3, 1)).previous(),
            Some(Day::of((2000, 2, 29)))
        );
    }
}
