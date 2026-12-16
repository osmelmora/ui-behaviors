use std::rc::Rc;

use rune::{Current, Cx, El, KeyEvent, LiveRegion, Tx, col, row, text};
use ui_behaviors::calendar::{DayView, Days, Mode, Outcome, Refused, Value};
use ui_behaviors::date::{Date, Month, Weekday};
use ui_behaviors::{Calendar as Model, LayoutDirection};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// A calendar's state for the app to store: the [`ui_behaviors::Calendar`]. Change it through
/// [`Calendar`], which reads the app's today and unavailable dates, so the model is read-only
/// from here.
pub struct CalendarState {
    model: Model,
}

impl CalendarState {
    /// Wraps `model`.
    pub fn new(model: Model) -> Self {
        CalendarState { model }
    }

    /// The model, read-only: change it with [`Calendar::set_value`] and the calls beside it.
    pub fn model(&self) -> &Model {
        &self.model
    }
}

/// The words a calendar reads and draws, each from the app's root state `S`, so a locale can
/// live there. The defaults are English, as in vercel-labs/ui's buttons.
pub struct CalendarWords<S> {
    /// A month and its year: a grid's name, as in "October 2026".
    pub month: fn(&S, Month) -> String,
    /// The heading over the months shown, first to last, which is also said when the months
    /// turn: "October 2026", "October – November 2026", "December 2026 – January 2027".
    pub heading: fn(&S, Month, Month) -> String,
    /// A weekday's full name, a column's name: "Monday".
    pub weekday: fn(&S, Weekday) -> String,
    /// A weekday's drawn name, over its column: "Mon".
    pub weekday_short: fn(&S, Weekday) -> String,
    /// A day's name: "Friday, October 16, 2026".
    pub date: fn(&S, Date) -> String,
    /// The Previous button's name: "Previous month".
    pub previous: fn(&S) -> String,
    /// The Next button's name: "Next month".
    pub next: fn(&S) -> String,
}

impl<S> Clone for CalendarWords<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for CalendarWords<S> {}

impl<S> Default for CalendarWords<S> {
    fn default() -> Self {
        CalendarWords {
            month: |_, m| english_month(m),
            heading: |_, first, last| english_heading(first, last),
            weekday: |_, w| WEEKDAYS[w.index()].to_owned(),
            weekday_short: |_, w| WEEKDAYS[w.index()][..3].to_owned(),
            date: |_, d| english_date(d),
            previous: |_| "Previous month".to_owned(),
            next: |_| "Next month".to_owned(),
        }
    }
}

/// Previous or Next of a calendar or a carousel, for the kit's renderer. The kit returns the
/// button's look; the adapter adds key, role, name, disabled state, focus and the press.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StepButtonView {
    /// Next, else Previous.
    pub forward: bool,
    /// The button goes nowhere: a calendar's months that way are past min or max, or it is
    /// disabled, or a carousel is on its last page that way. It still takes focus.
    pub disabled: bool,
    /// The widget's layout direction, which mirrors the arrows a kit draws.
    pub dir: LayoutDirection,
}

/// A calendar's parts, which the app lays out: the heading and the two buttons, usually in a
/// row above the grids, and one grid per month shown.
#[non_exhaustive]
pub struct CalendarParts {
    /// The months shown, in [`CalendarWords::heading`]'s words.
    pub heading: El,
    /// The button that turns to earlier months.
    pub previous: El,
    /// The button that turns to later months.
    pub next: El,
    /// One `grid` per month shown, first to last.
    pub grids: Vec<El>,
}

type DayRender<S> = Rc<dyn Fn(&S, &DayView) -> El>;
type WeekdayRender<S> = Rc<dyn Fn(&S, Weekday) -> El>;
type ButtonRender<S> = Rc<dyn Fn(&S, &StepButtonView) -> El>;
type Blank<S> = Rc<dyn Fn(&S) -> El>;
type Today<S> = Rc<dyn Fn(&S) -> Option<Date>>;
type Unavailable<S> = Rc<dyn Fn(&S, Date) -> bool>;
type OnChange<S> = Rc<dyn Fn(&mut S, &Value, &mut Tx)>;
type OnMonth<S> = Rc<dyn Fn(&mut S, Month, &mut Tx)>;
type OnPick<S> = Rc<dyn Fn(&mut S, &mut Tx)>;
pub(crate) type Read<S> = Rc<dyn Fn(&S) -> &Model>;
pub(crate) type Write<S> = Rc<dyn Fn(&mut S) -> &mut Model>;

/// A calendar over the app's [`CalendarState`] in its root state `S`. A cheap descriptor: build
/// it where needed, in `view` and in a handler that sets the value.
///
/// Each month shown is a `grid` named by its month, with a `row` of `columnheader`s named by
/// the weekdays' full names, then a `row` per week of `gridcell`s named by their dates. A grid
/// in multiple or range mode is multiselectable. Each day of the grid's own month reads
/// selected or not, and today reads as the current date. A day that can't be picked reads
/// disabled. A day of the months around shows only at the outer edges, reads no selected
/// state, and takes no focus. A cell with no day to show, another month's day inside the page
/// or a day before year 1 or after 9999, is a blank the kit draws and the reader skips.
///
/// Every day the calendar shows takes real focus, from 0001-01-01 to 9999-12-31 within min and
/// max, and one is the calendar's Tab stop ([`ui_behaviors::Calendar::tab_stop`]).
/// `ui-behaviors` owns every key through a handler on each day: the arrows, Home, End, Page Up
/// and Page Down with or without Shift, Enter and Space, and Escape while a range's start
/// waits. A key with Alt, ⌘ or Control reaches the app's own key handler around the calendar,
/// but for Escape while a range's start waits, which drops the start first, as vercel does.
/// A key that turns the months focuses the new day as the new month mounts, and says the
/// heading politely. A day's element key is `scope/d/` and its ISO date, as in
/// `scope/d/2026-10-16`.
///
/// A press on a day picks it and focuses it without the ring. A press on another month's day
/// picks it, turns the months to it and focuses it. A press on a day past min or max leaves
/// focus where it was. An unavailable day, and while a range's start waits a day that can't end
/// it, takes focus from a press and picks nothing. While a range's start waits, the pointer moving
/// onto a day previews the range to it, as moving focus does. A day the months turn under a
/// resting pointer previews nothing until the pointer moves, and as the pointer leaves a day the
/// preview goes back to the focused day.
///
/// Previous and Next are buttons named by [`CalendarWords::previous`] and
/// [`CalendarWords::next`]. They take focus and read disabled past min or max, where a press
/// does nothing.
///
/// [`Calendar::on_change`] hears a value a user changed. [`Calendar::on_month`] hears months a
/// user turned. [`Calendar::on_pick`] hears a pick that completes a value, which closes a date
/// picker. The app's own calls, such as [`Calendar::set_value`], call none of them back.
///
/// Rune's web build mirrors a cell's selected state from its focus group only, so in a browser
/// a day doesn't read selected; native assistive technology reads it.
pub struct Calendar<S> {
    wiring: Wiring<S>,
    day: DayRender<S>,
    weekday: Option<WeekdayRender<S>>,
    button: ButtonRender<S>,
    blank: Blank<S>,
}

struct Wiring<S> {
    keys: Keys,
    read: Read<S>,
    write: Write<S>,
    words: CalendarWords<S>,
    today: Option<Today<S>>,
    unavailable: Option<Unavailable<S>>,
    change: Option<OnChange<S>>,
    month: Option<OnMonth<S>>,
    pick: Option<OnPick<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            read: self.read.clone(),
            write: self.write.clone(),
            words: self.words,
            today: self.today.clone(),
            unavailable: self.unavailable.clone(),
            change: self.change.clone(),
            month: self.month.clone(),
            pick: self.pick.clone(),
        }
    }
}

impl<S: 'static> Calendar<S> {
    /// `scope` keys the calendar and prefixes its parts' keys; unique in the window. A debug
    /// build panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or
    /// `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, (), CalendarState>) -> Self {
        let read = reader(move |s| &(lens.read)(s).1.model);
        Calendar::over(scope, read, writer(move |s| &mut (lens.split)(s).1.model))
    }

    /// A calendar over a model the app's state holds some other way, as a date picker's.
    pub(crate) fn over(scope: &'static str, read: Read<S>, write: Write<S>) -> Self {
        Calendar {
            wiring: Wiring {
                keys: Keys::new(scope),
                read,
                write,
                words: CalendarWords::default(),
                today: None,
                unavailable: None,
                change: None,
                month: None,
                pick: None,
            },
            day: Rc::new(|_, day| column().child(text(day.date.day().to_string()))),
            weekday: None,
            button: Rc::new(|_, button| {
                let rtl = button.dir == LayoutDirection::RightToLeft;
                text(if button.forward != rtl { "›" } else { "‹" })
            }),
            blank: Rc::new(|_| column()),
        }
    }

    /// The kit's visuals for one day, which paint its state: selected, today, disabled, outside,
    /// a range's ends and middle, and a preview. Default: the day of the month as text.
    pub fn day(mut self, render: impl Fn(&S, &DayView) -> El + 'static) -> Self {
        self.day = Rc::new(render);
        self
    }

    /// The kit's visuals for a weekday over its column. Default: its
    /// [`CalendarWords::weekday_short`] as text.
    pub fn weekday(mut self, render: impl Fn(&S, Weekday) -> El + 'static) -> Self {
        self.weekday = Some(Rc::new(render));
        self
    }

    /// The kit's visuals for Previous and Next. Default: an arrow as text.
    pub fn button(mut self, render: impl Fn(&S, &StepButtonView) -> El + 'static) -> Self {
        self.button = Rc::new(render);
        self
    }

    /// The kit's box for a cell with no day to show, the size of a day so the columns line up.
    /// Default: an empty element.
    pub fn blank(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.blank = Rc::new(render);
        self
    }

    /// The calendar's words. Default: [`CalendarWords::default`], in English.
    pub fn words(mut self, words: CalendarWords<S>) -> Self {
        self.wiring.words = words;
        self
    }

    /// Today's date, which reads as the current date and is the Tab stop when nothing is
    /// selected. Default: none, since the calendar reads no clock.
    pub fn today(mut self, today: impl Fn(&S) -> Option<Date> + 'static) -> Self {
        self.wiring.today = Some(Rc::new(today));
        self
    }

    /// Whether a date is unavailable: it takes focus, reads disabled and can't be picked.
    /// Default: none is.
    pub fn unavailable(mut self, unavailable: impl Fn(&S, Date) -> bool + 'static) -> Self {
        self.wiring.unavailable = Some(Rc::new(unavailable));
        self
    }

    /// Called with the new value after a user changes it by a press, Enter or Space.
    pub fn on_change(mut self, change: impl Fn(&mut S, &Value, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// Called with the first month shown after a user turns the months by a key, Previous or
    /// Next, or a press on another month's day.
    pub fn on_month(mut self, month: impl Fn(&mut S, Month, &mut Tx) + 'static) -> Self {
        self.wiring.month = Some(Rc::new(month));
        self
    }

    /// Called after a user's pick completes a value: a date in single mode, a range's end. A
    /// pick of the date already selected counts, though it changes no value. Called after
    /// [`Calendar::on_change`] and [`Calendar::on_month`], so a date picker can close.
    pub fn on_pick(mut self, pick: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wiring.pick = Some(Rc::new(pick));
        self
    }

    /// The calendar's parts. `dir` is the window's layout direction,
    /// [`Layer::direction`](crate::Layer::direction) where there is a layer: the weeks are laid
    /// out in it and Left and Right read by it, so the two can't disagree. `cx` pins `S` to the
    /// view's root state.
    pub fn view(&self, s: &S, _cx: &Cx<S>, dir: LayoutDirection) -> CalendarParts {
        let model = (self.wiring.read)(s);
        let words = &self.wiring.words;
        let grids = self.wiring.with_days(s, |days| model.grids(days));
        let multiselectable = !matches!(model.config().mode, Mode::Single { .. });
        let grids = grids
            .iter()
            .map(|grid| {
                let weekdays = grid.weekdays.map(|w| {
                    let look = match &self.weekday {
                        Some(render) => render(s, w),
                        None => column().child(text((words.weekday_short)(s, w))),
                    };
                    look.role("columnheader").label((words.weekday)(s, w))
                });
                // Each header and day says its place, since a week's blanks don't reach the
                // reader: a week that starts on a Thursday starts under Thursday.
                let weekdays = (1..)
                    .zip(weekdays)
                    .map(|(column, header)| header.row_index(1).column_index(column));
                let weeks = (2..).zip(&grid.weeks).map(|(row_index, week)| {
                    let cells = (1..).zip(week).map(|(column, cell)| match cell {
                        Some(day) => self
                            .cell(s, day, dir)
                            .row_index(row_index)
                            .column_index(column),
                        None => (self.blank)(s).a11y_hidden(),
                    });
                    row().role("row").row_index(row_index).children(cells)
                });
                col()
                    .key(self.wiring.keys.part(&month_key(grid.month)))
                    .role("grid")
                    .label((words.month)(s, grid.month))
                    .multiselectable(multiselectable)
                    .read_only(model.read_only())
                    .aria_disabled(model.disabled())
                    .dir(rune_dir(dir))
                    .row_count(grid.weeks.len() + 1)
                    .column_count(7)
                    .child(row().role("row").row_index(1).children(weekdays))
                    .children(weeks)
            })
            .collect();
        CalendarParts {
            heading: text(self.wiring.heading(s)).key(self.wiring.keys.part("heading")),
            previous: self.step_button(s, false, dir),
            next: self.step_button(s, true, dir),
            grids,
        }
    }

    /// Sets the value, as a user could pick it, and calls nothing back. Refused, changing
    /// nothing, as [`ui_behaviors::Calendar::set_value`] refuses.
    pub fn set_value(&self, s: &mut S, value: Value) -> Result<(), Refused> {
        self.wiring
            .apply(s, |model, days| model.set_value(value, days))
            .map(drop)
    }

    /// Sets a range from its parts, as a date picker's two fields commit them, and calls
    /// nothing back. See [`ui_behaviors::Calendar::set_range`].
    pub fn set_range(
        &self,
        s: &mut S,
        start: Option<Date>,
        end: Option<Date>,
    ) -> Result<(), Refused> {
        self.wiring
            .apply(s, |model, days| model.set_range(start, end, days))
            .map(drop)
    }

    /// Shows `month` first, or the latest month from which every month shown fits before
    /// 10000, and calls nothing back. When the focused day stops showing, or shows only as
    /// another month's day, Rune moves focus on to the control after the grids: call
    /// [`Calendar::focus`] in the same handler to keep it on a day.
    pub fn set_month(&self, s: &mut S, month: Month) {
        let _ = (self.wiring.write)(s).set_month(month);
    }

    /// Moves focus to `d`, kept within min and max, turning the months to it. Call it from a
    /// handler. Returns `false`, moving nothing, on a disabled calendar.
    pub fn focus(&self, s: &mut S, d: Date, tx: &mut Tx) -> bool {
        let out = (self.wiring.write)(s).focus(d);
        let Some(to) = out.focus else {
            return false;
        };
        focus_and_reveal(tx, self.wiring.day_key(to), true);
        true
    }

    /// Forgets the day focused last, and returns the key of the day that now holds the Tab stop:
    /// the first selected date shown that can be picked, else today, else the first day that
    /// can be picked. For [`Popover::initial_focus`](crate::Popover::initial_focus), so a
    /// calendar in a popup opens on that day rather than where focus was left. `None` when no
    /// day takes focus.
    pub fn reset_focus(&self, s: &mut S) -> Option<String> {
        let stop = self.wiring.apply(s, |model, days| {
            model.reset_focus();
            model.tab_stop(days)
        });
        stop.map(|d| self.wiring.day_key(d))
    }

    /// Disables or enables the calendar: disabled, no day takes focus, and nothing is picked.
    pub fn set_disabled(&self, s: &mut S, disabled: bool) {
        (self.wiring.write)(s).set_disabled(disabled);
    }

    /// Makes the calendar read-only, or editable again: its days take focus and nothing is
    /// picked.
    pub fn set_read_only(&self, s: &mut S, read_only: bool) {
        (self.wiring.write)(s).set_read_only(read_only);
    }

    fn step_button(&self, s: &S, forward: bool, dir: LayoutDirection) -> El {
        let model = (self.wiring.read)(s);
        let view = StepButtonView {
            forward,
            disabled: !model.can_step(forward),
            dir,
        };
        let (part, name) = if forward {
            ("next", self.wiring.words.next)
        } else {
            ("previous", self.wiring.words.previous)
        };
        let button = (self.button)(s, &view)
            .key(self.wiring.keys.part(part))
            .role("button")
            .label(name(s))
            .focusable(true)
            .aria_disabled(view.disabled);
        // As a day does, a disabled button keeps its press, which turns nothing: Rune blurs on a
        // press of an element with no press handler.
        let wiring = self.wiring.clone();
        button
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let out = (wiring.write)(s).step(forward);
                wiring.report(s, &out, false, tx);
            })
    }

    fn cell(&self, s: &S, day: &DayView, dir: LayoutDirection) -> El {
        let date = day.date;
        let id = self.wiring.day_key(date);
        let mut cell = (self.day)(s, day)
            .key(id.clone())
            .role("gridcell")
            .label((self.wiring.words.date)(s, date))
            .aria_disabled(day.disabled);
        if day.today {
            cell = cell.current(Current::Date);
        }
        if !day.outside {
            cell = cell.a11y_selected(day.selected);
        }
        if day.focusable {
            let (on_key, on_focus) = (self.wiring.clone(), self.wiring.clone());
            // A day that moves to another grid as the months turn is a new element, and Rune
            // hands focus to it by key.
            cell = cell
                .focus_return(id)
                .focusable(true)
                .tab_index(if day.tab_stop { 0 } else { -1 })
                .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.key(s, date, ev, tx, dir)
                })
                .on_focus_change(move |s: &mut S, now: bool, _: &mut Tx| {
                    if now {
                        (on_focus.write)(s).focus_landed(date);
                    }
                });
        } else {
            // A press on a day past min or max leaves focus where it was, as vercel's
            // `preventDefault` on `mousedown` does. Web focus would make its press a Tab stop.
            cell = cell.focusable(false).preserve_focus_on_press(true);
        }
        // The pointer previews a range only as it moves: a day the months turn under a resting
        // pointer doesn't take the keyboard's preview. As it leaves the day, the preview goes
        // back to the focused day.
        let (on_move, on_leave) = (self.wiring.clone(), self.wiring.clone());
        cell = cell
            .on_pointer_move(move |s: &mut S, _| {
                let _ = (on_move.write)(s).hover(Some(date));
            })
            .on_hover_change(move |s: &mut S, now: bool, _: &mut Tx| {
                let model = (on_leave.write)(s);
                if !now && model.hover_date() == Some(date) {
                    let _ = model.hover(model.focused());
                }
            });
        // Every day keeps its press, and the model refuses what it must. Rune blurs on a press
        // of an element with no press handler, and offers no Click on an aria-disabled one.
        let wiring = self.wiring.clone();
        cell.on_press(move |s: &mut S, tx: &mut Tx| {
            let out = wiring.apply(s, |model, days| model.press(date, days));
            wiring.report(s, &out, false, tx);
        })
    }
}

impl<S: 'static> Wiring<S> {
    fn day_key(&self, d: Date) -> String {
        self.keys.part(&format!("d/{d}"))
    }

    fn with_days<R>(&self, s: &S, f: impl FnOnce(&Days<'_>) -> R) -> R {
        let unavailable = |d: Date| self.unavailable.as_ref().is_some_and(|f| f(s, d));
        f(&Days {
            today: self.today.as_ref().and_then(|f| f(s)),
            unavailable: &unavailable,
        })
    }

    /// Runs `f` on a copy of the model, since the days read `s` while the model changes.
    fn apply<R>(&self, s: &mut S, f: impl FnOnce(&mut Model, &Days<'_>) -> R) -> R {
        let mut model = (self.read)(s).clone();
        let out = self.with_days(s, |days| f(&mut model, days));
        *(self.write)(s) = model;
        out
    }

    fn key(&self, s: &mut S, on: Date, ev: &KeyEvent, tx: &mut Tx, dir: LayoutDirection) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let out = self.apply(s, |model, days| model.on_key(on, &press, dir, days));
        self.report(s, &out, true, tx);
        out.handled
    }

    fn report(&self, s: &mut S, out: &Outcome, visible: bool, tx: &mut Tx) {
        if let Some(to) = out.focus {
            focus_and_reveal(tx, self.day_key(to), visible);
        }
        if let (Some(value), Some(change)) = (&out.value, &self.change) {
            change(s, value, tx);
        }
        if let Some(month) = out.month {
            // A turn swaps the page. Rune would slide a month's grid to its new place, frames
            // after the keys that turned it.
            tx.instant();
            tx.announce(self.heading(s), LiveRegion::Polite);
            if let Some(call) = &self.month {
                call(s, month, tx);
            }
        }
        if let (true, Some(pick)) = (out.picked, &self.pick) {
            pick(s, tx);
        }
    }

    fn heading(&self, s: &S) -> String {
        let model = (self.read)(s);
        let last = model.months().last().unwrap_or(model.month());
        (self.words.heading)(s, model.month(), last)
    }
}

/// Pins a closure to the signature that ties the model's borrow to the state's.
pub(crate) fn reader<S>(read: impl Fn(&S) -> &Model + 'static) -> Read<S> {
    Rc::new(read)
}

/// [`reader`] for the mutable borrow.
pub(crate) fn writer<S>(write: impl Fn(&mut S) -> &mut Model + 'static) -> Write<S> {
    Rc::new(write)
}

/// Rune's focus doesn't scroll, and a browser's `focus()`, which the source calls, scrolls the
/// day into view.
fn focus_and_reveal(tx: &mut Tx, day: String, visible: bool) {
    tx.focus(day.clone(), visible);
    tx.scroll_into_view(day);
}

/// The default days, blanks and headers share one width, so each day sits under its weekday.
fn column() -> El {
    row().w(DEFAULT_COLUMN).center()
}

const DEFAULT_COLUMN: f32 = 32.0;

fn month_key(m: Month) -> String {
    format!("grid/{:04}-{:02}", m.year(), m.month())
}

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn month_name(m: Month) -> &'static str {
    MONTHS[usize::from(m.month()) - 1]
}

fn english_month(m: Month) -> String {
    format!("{} {}", month_name(m), m.year())
}

fn english_heading(first: Month, last: Month) -> String {
    if first == last {
        english_month(first)
    } else if first.year() == last.year() {
        format!("{} – {}", month_name(first), english_month(last))
    } else {
        format!("{} – {}", english_month(first), english_month(last))
    }
}

fn english_date(d: Date) -> String {
    format!(
        "{}, {} {}, {}",
        WEEKDAYS[d.weekday().index()],
        month_name(d.of_month()),
        d.day(),
        d.year()
    )
}
