use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::calendar::CalendarDate;
use super::overlay::{PLAIN, PatternRun};
use super::{PatternError, PatternReport, all, states};

type Step<T = ()> = Result<T, PatternError>;

const ALT: Mods = Mods { alt: true, ..PLAIN };
const BUTTON: &str = "button";
const DIALOG: &str = "dialog";
const CELL: &str = "grid-cell";
const TEXT_INPUT: &str = "text-input";

/// A date picker, by the APG date picker dialog and vercel's date picker specs: a text field,
/// or a start and an end field for a range, where a user types a date, a trigger that opens a
/// calendar in a `dialog`, and Clear.
///
/// The fixture's app lays out a focusable control, the field or the two fields, the trigger,
/// Clear and another focusable control, in that Tab order. It shows how many times its change
/// callback ran in the tree, as the name of an element. Today's month shows at the start, and
/// the three days from today on are in it and can be picked; the refused date is in that month
/// too, and isn't one of them.
///
/// It checks:
/// - At the start and after every step: each field's role, name, value in the fixture's format,
///   description (the hint) and invalid state; the trigger's role and name, which is the
///   dialog's name, then ", " and the date's name, or the range's two joined by " to "; the
///   dialogs open; and the change count.
/// - Tab runs through the fields, the trigger and Clear.
/// - A press on the trigger opens a `dialog` named on its own, with focus on the selected
///   day, else today, without the ring; Escape closes it with focus back on the trigger.
/// - Enter on the trigger opens it with the ring. From today, Enter on a day picks it, closes
///   it, fills the field and returns focus to the trigger. In range mode the first pick fills
///   the start field only, keeps it open, and changes nothing.
/// - Alt+Down in a field opens it on the selected day.
/// - A date typed in the fixture's format commits on Enter and as focus leaves the field.
///   In range mode a lone start changes nothing, and an end before the start reads invalid.
/// - Text that reads as no date, and the refused date typed, keep their text and read invalid.
///   A value that holds the refused date reads invalid too, in the field of that end, even while
///   a new range waits for its end.
/// - A press on the refused date picks nothing and keeps the dialog open. A press on today
///   picks it as Enter does, focus back on the trigger without the ring; in range mode a press
///   on the next day ends the range.
/// - A press outside closes it.
/// - Clear empties the value and focuses the start field.
#[derive(Clone, Debug)]
pub struct DatePickerPattern {
    /// The focusable control just before the field in tree order.
    pub before_key: String,
    /// The focusable control just after Clear in tree order.
    pub after_key: String,
    /// The field, or a range's start field.
    pub input_key: String,
    /// A range's end field, `None` for a single date.
    pub end_input_key: Option<String>,
    /// The trigger.
    pub trigger_key: String,
    /// Clear.
    pub clear_key: String,
    /// The field's accessible name, or the start's then the end's.
    pub field_names: Vec<String>,
    /// The dialog's accessible name, which also starts the trigger's.
    pub dialog_name: String,
    /// The fields' description: the format to type.
    pub hint: String,
    /// Today's date, which the calendar shows at the start.
    pub today: CalendarDate,
    /// The value at the start: none or one date, or none or a range's start and end. It can hold
    /// the refused date, whose field then reads invalid until the value leaves it.
    pub value: Vec<CalendarDate>,
    /// A date in today's month that can't be typed or picked: unavailable, or past min or max.
    pub refused: CalendarDate,
    /// Text that reads as no date.
    pub unreadable: String,
    /// A date as the fields show it, which a user types too.
    pub format: fn(i32, u32, u32) -> String,
    /// A day's accessible name, as the calendar's days and the trigger read it.
    pub day_name: fn(i32, u32, u32) -> String,
    /// Named by how many times the app's change callback ran.
    pub changes_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &DatePickerPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.expect("start")?;
    c.tab_order()?;
    c.press_opens()?;
    c.keyboard_pick()?;
    c.alt_down()?;
    c.typing()?;
    c.refusing()?;
    c.pointer_pick()?;
    c.outside()?;
    c.clear()?;
    if c.range() {
        c.range_typing()?;
    }
    c.expect("the end")?;
    c.run.report.result()
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p DatePickerPattern,
    /// The value: none, one date, or a range's two.
    value: Vec<CalendarDate>,
    /// What each field shows.
    texts: Vec<String>,
    /// Each field's text was committed and is no date that can be picked.
    invalid: Vec<bool>,
    changes: u64,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p DatePickerPattern) -> Step<Self> {
        let mut run = PatternRun::new(rt);
        let range = p.end_input_key.is_some();
        let fields = 1 + usize::from(range);
        run.check("fixture: a name per field", fields, p.field_names.len())?;
        run.check(
            "fixture: the value has as many dates as a value of its mode",
            true,
            p.value.is_empty() || p.value.len() == fields,
        )?;
        let today = p.today;
        let near: Vec<CalendarDate> = (0..3).map(|n| add_days(today, n)).collect();
        run.check(
            "fixture: the three days from today and the refused date are in today's month",
            true,
            near.iter()
                .chain([&p.refused])
                .all(|d| (d.0, d.1) == (today.0, today.1)),
        )?;
        run.check(
            "fixture: the refused date isn't one of the three days from today",
            false,
            near.contains(&p.refused),
        )?;
        let texts = (0..fields)
            .map(|i| p.value.get(i).map(|&d| show(p, d)).unwrap_or_default())
            .collect();
        let mut c = Check {
            run,
            p,
            value: p.value.clone(),
            texts,
            invalid: vec![false; fields],
            changes: 0,
        };
        let tree = c.run.settle("start")?;
        c.changes = c.run.presses("start", &tree, &p.changes_key)?;
        Ok(c)
    }

    fn range(&self) -> bool {
        self.p.end_input_key.is_some()
    }

    fn fields(&self) -> Vec<&'p str> {
        let mut keys = vec![self.p.input_key.as_str()];
        keys.extend(self.p.end_input_key.as_deref());
        keys
    }

    fn trigger_name(&self) -> String {
        let p = self.p;
        let names: Vec<String> = self.value.iter().map(|&d| name(p, d)).collect();
        match names.as_slice() {
            [] => p.dialog_name.clone(),
            [date] => format!("{}, {date}", p.dialog_name),
            [start, end, ..] => format!("{}, {start} to {end}", p.dialog_name),
        }
    }

    /// The date the calendar's Tab stop holds as it opens: the value's first that can be picked
    /// in the months it shows, else today. A day of the months around them reads no selected
    /// state and takes no focus.
    fn stop(&self, tree: &Value) -> CalendarDate {
        let shown = |date: CalendarDate| {
            let day = name(self.p, date);
            let cells = all(tree, |n| n["role"] == CELL && n["name"] == day.as_str());
            let of_its_month = |state: &&str| matches!(*state, "selected" | "unselected");
            (cells.into_iter()).any(|cell| states(cell).iter().any(of_its_month))
        };
        let mut held = self.value.iter().copied();
        held.find(|&date| date != self.p.refused && shown(date))
            .unwrap_or(self.p.today)
    }

    /// The value's own date for the field `i` can't be picked.
    fn holds_refused(&self, i: usize) -> bool {
        self.value.get(i) == Some(&self.p.refused)
    }

    fn expect(&mut self, step: &str) -> Step<Value> {
        let tree = self.run.settle(step)?;
        let p = self.p;
        for (i, key) in self.fields().into_iter().enumerate() {
            let field = self.run.keyed(step, &tree, key)?;
            let read = (
                field["role"].as_str().unwrap_or_default(),
                field["name"].as_str().unwrap_or_default(),
                field["value"].as_str().unwrap_or_default(),
                field["description"].as_str().unwrap_or_default(),
                states(field).contains(&"invalid"),
            );
            self.run.check(
                &format!("{step}: {key}'s role, name, value, description and invalid state"),
                (
                    TEXT_INPUT,
                    p.field_names[i].as_str(),
                    self.texts[i].as_str(),
                    p.hint.as_str(),
                    self.invalid[i] || self.holds_refused(i),
                ),
                read,
            )?;
        }
        let trigger = self.run.keyed(step, &tree, &p.trigger_key)?;
        let read = (
            trigger["role"].as_str().unwrap_or_default().to_owned(),
            trigger["name"].as_str().unwrap_or_default().to_owned(),
        );
        self.run.check(
            &format!("{step}: the trigger's role and name"),
            (BUTTON.to_owned(), self.trigger_name()),
            read,
        )?;
        let changes = self.run.presses(step, &tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        Ok(tree)
    }

    fn dialogs(&mut self, step: &str, tree: &Value, open: bool) -> Step {
        let found = all(tree, |n| n["role"] == DIALOG).len();
        self.run
            .check(&format!("{step}: dialogs open"), usize::from(open), found)?;
        if open {
            self.run.count(step, tree, DIALOG, &self.p.dialog_name, 1)?;
        }
        Ok(())
    }

    /// Focus is on the day `date`, read by its name, with the ring or not.
    fn on_day(&mut self, step: &str, tree: &Value, date: CalendarDate, ring: bool) -> Step {
        let focused: Vec<(String, String, bool)> = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| {
                let key = e.key.unwrap_or_default();
                let node = all(tree, |n| n["key"] == key.as_str());
                let read = |field: &str| {
                    node.first()
                        .and_then(|n| n[field].as_str())
                        .unwrap_or_default()
                        .to_owned()
                };
                (read("role"), read("name"), e.focus_visible)
            })
            .collect();
        self.run.check(
            &format!("{step}: focus on the day and its ring"),
            vec![(CELL.to_owned(), name(self.p, date), ring)],
            focused,
        )
    }

    fn day_key(&mut self, step: &str, date: CalendarDate) -> Step<String> {
        let tree = self.run.settle(step)?;
        let day = name(self.p, date);
        let keys: Vec<String> = all(&tree, |n| n["role"] == CELL && n["name"] == day.as_str())
            .into_iter()
            .filter_map(|n| n["key"].as_str().map(str::to_owned))
            .collect();
        self.run
            .check(&format!("{step}: one keyed day named {day}"), 1, keys.len())?;
        Ok(keys[0].clone())
    }

    fn tab_order(&mut self) -> Step {
        let p = self.p;
        self.run.focus("focus the control before", &p.before_key)?;
        let mut stops = self.fields();
        stops.extend([
            p.trigger_key.as_str(),
            p.clear_key.as_str(),
            p.after_key.as_str(),
        ]);
        for stop in stops {
            let step = format!("Tab onto {stop}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, stop, true)?;
        }
        Ok(())
    }

    fn press_opens(&mut self) -> Step {
        let p = self.p;
        let step = "a press on the trigger opens";
        let tree = self.run.click(step, &p.trigger_key)?;
        self.dialogs(step, &tree, true)?;
        let stop = self.stop(&tree);
        self.on_day(step, &tree, stop, false)?;
        let tree = self.run.key("Escape", Key::Escape, PLAIN)?;
        self.dialogs("Escape", &tree, false)?;
        self.run.focused("Escape", &p.trigger_key, false)?;
        self.expect("Escape").map(drop)
    }

    fn open_by_keyboard(&mut self, step: &str) -> Step<Value> {
        self.run.focus(step, &self.p.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.dialogs(step, &tree, true)?;
        let stop = self.stop(&tree);
        self.on_day(step, &tree, stop, true)?;
        Ok(tree)
    }

    fn keyboard_pick(&mut self) -> Step {
        let p = self.p;
        self.open_by_keyboard("Enter on the trigger opens")?;
        // Only today and the two days after it are sure to be pickable, wherever focus opened.
        let key = self.day_key("focus today", p.today)?;
        self.run.focus("focus today", &key)?;
        if self.range() {
            let start = p.today;
            let step = "Enter picks a range's start";
            let tree = self.run.key(step, Key::Enter, PLAIN)?;
            self.dialogs(step, &tree, true)?;
            // The value stays until the end is picked.
            self.texts = vec![show(p, start), String::new()];
            self.expect(step)?;
            let end = add_days(start, 2);
            self.run.key("Right", Key::Right, PLAIN)?;
            let tree = self.run.key("Right again", Key::Right, PLAIN)?;
            self.on_day("Right again", &tree, end, true)?;
            let step = "Enter picks a range's end";
            let tree = self.run.key(step, Key::Enter, PLAIN)?;
            self.dialogs(step, &tree, false)?;
            self.run.focused(step, &p.trigger_key, true)?;
            self.picked(vec![start, end]);
            return self.expect(step).map(drop);
        }
        let next = add_days(p.today, 1);
        let tree = self.run.key("Right", Key::Right, PLAIN)?;
        self.on_day("Right", &tree, next, true)?;
        let step = "Enter picks the day";
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.dialogs(step, &tree, false)?;
        self.run.focused(step, &p.trigger_key, true)?;
        self.picked(vec![next]);
        self.expect(step).map(drop)
    }

    /// The value became `value`, which every field shows, and the app heard it.
    fn picked(&mut self, value: Vec<CalendarDate>) {
        if value != self.value {
            self.changes += 1;
        }
        self.texts = self
            .fields()
            .iter()
            .enumerate()
            .map(|(i, _)| value.get(i).map(|&d| show(self.p, d)).unwrap_or_default())
            .collect();
        self.invalid = vec![false; self.texts.len()];
        self.value = value;
    }

    fn alt_down(&mut self) -> Step {
        let p = self.p;
        let step = "Alt+Down in the field opens";
        self.run.focus(step, &p.input_key)?;
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.dialogs(step, &tree, true)?;
        let stop = self.stop(&tree);
        self.on_day(step, &tree, stop, true)?;
        let tree = self.run.key("Escape after Alt+Down", Key::Escape, PLAIN)?;
        self.dialogs("Escape after Alt+Down", &tree, false)?;
        self.run
            .focused("Escape after Alt+Down", &p.trigger_key, true)?;
        self.expect("Escape after Alt+Down").map(drop)
    }

    /// Focuses the field `at` and types `text` over what it shows.
    fn retype(&mut self, step: &str, at: usize, text: &str) -> Step {
        let key = self.fields()[at];
        self.run.focus(step, key)?;
        for _ in 0..self.texts[at].chars().count() {
            self.run.key(step, Key::Backspace, PLAIN)?;
        }
        self.run.key(step, Key::Text(text.into()), PLAIN)?;
        self.texts[at] = text.to_owned();
        Ok(())
    }

    fn typing(&mut self) -> Step {
        let p = self.p;
        let (today, last) = (p.today, self.fields().len() - 1);
        let date = add_days(today, 1);
        let step = "Enter commits a typed date";
        self.retype(step, last, &show(p, date))?;
        self.run.key(step, Key::Enter, PLAIN)?;
        let mut value = self.value.clone();
        value[last] = date;
        self.picked(value);
        self.expect(step)?;

        let date = add_days(today, 2);
        let step = "focus leaving the field commits a typed date";
        self.retype(step, last, &show(p, date))?;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.run.focused(step, &p.trigger_key, true)?;
        let mut value = self.value.clone();
        value[last] = date;
        self.picked(value);
        self.expect(step).map(drop)
    }

    fn refusing(&mut self) -> Step {
        let p = self.p;
        let last = self.fields().len() - 1;
        for (step, text) in [
            ("unreadable text reads invalid", p.unreadable.clone()),
            ("the refused date typed reads invalid", show(p, p.refused)),
        ] {
            self.retype(step, last, &text)?;
            self.run.key(step, Key::Enter, PLAIN)?;
            self.invalid[last] = true;
            self.expect(step)?;
        }

        let step = "a press on the refused date";
        self.run.click(step, &p.trigger_key)?;
        let key = self.day_key(step, p.refused)?;
        let tree = self.run.click(step, &key)?;
        self.dialogs(step, &tree, true)?;
        self.expect(step)?;
        let tree = self.run.key("Escape", Key::Escape, PLAIN)?;
        self.dialogs("Escape", &tree, false)
    }

    /// A press on today picks it, or starts a range that a press on the next day ends.
    fn pointer_pick(&mut self) -> Step {
        let p = self.p;
        let tree = self.run.click("a press opens", &p.trigger_key)?;
        self.dialogs("a press opens", &tree, true)?;
        let (day, value) = match self.range() {
            true => {
                let step = "a press on a day starts a range";
                let key = self.day_key(step, p.today)?;
                let tree = self.run.click(step, &key)?;
                self.dialogs(step, &tree, true)?;
                // The end's text was typed over the range this start leaves behind.
                self.texts = vec![show(p, p.today), String::new()];
                self.invalid = vec![false, false];
                self.expect(step)?;
                let end = add_days(p.today, 1);
                (end, vec![p.today, end])
            }
            false => (p.today, vec![p.today]),
        };
        let step = match self.range() {
            true => "a press on a day ends the range",
            false => "a press on a day picks it",
        };
        let key = self.day_key(step, day)?;
        let tree = self.run.click(step, &key)?;
        self.dialogs(step, &tree, false)?;
        self.run.focused(step, &p.trigger_key, false)?;
        self.picked(value);
        self.expect(step).map(drop)
    }

    fn outside(&mut self) -> Step {
        let p = self.p;
        let tree = self.run.click("a press opens", &p.trigger_key)?;
        self.dialogs("a press opens", &tree, true)?;
        let step = "a press outside closes";
        let tree = self.run.click(step, &p.before_key)?;
        self.dialogs(step, &tree, false)
    }

    fn clear(&mut self) -> Step {
        let p = self.p;
        let step = "Clear";
        self.run.click(step, &p.clear_key)?;
        self.run.focused(step, &p.input_key, false)?;
        self.picked(Vec::new());
        self.expect(step).map(drop)
    }

    fn range_typing(&mut self) -> Step {
        let p = self.p;
        let start = add_days(p.today, 1);
        let step = "a typed start alone changes nothing";
        self.retype(step, 0, &show(p, start))?;
        self.run.key(step, Key::Enter, PLAIN)?;
        self.expect(step)?;

        let step = "a typed end before the start reads invalid";
        self.retype(step, 1, &show(p, p.today))?;
        self.run.key(step, Key::Enter, PLAIN)?;
        self.invalid[1] = true;
        self.expect(step)?;

        let end = add_days(p.today, 2);
        let step = "a typed end sets the range";
        self.retype(step, 1, &show(p, end))?;
        self.run.key(step, Key::Enter, PLAIN)?;
        self.picked(vec![start, end]);
        self.expect(step).map(drop)
    }
}

fn show(p: &DatePickerPattern, (y, m, d): CalendarDate) -> String {
    (p.format)(y, m, d)
}

fn name(p: &DatePickerPattern, (y, m, d): CalendarDate) -> String {
    (p.day_name)(y, m, d)
}

fn days_in(y: i32, m: u32) -> u32 {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The date `n` days after `date`, by the checker's own calendar.
fn add_days((mut y, mut m, mut d): CalendarDate, n: u32) -> CalendarDate {
    for _ in 0..n {
        d += 1;
        if d > days_in(y, m) {
            d = 1;
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
    (y, m, d)
}
