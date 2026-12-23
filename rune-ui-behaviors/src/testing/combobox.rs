use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedOption, FRAME, GROUP, HEADING, Headers, LISTBOX, OPTION, PatternError, PatternReport,
    all, group_rows, rows_at, states, with_set_sizes,
};

const COMBOBOX: &str = "editable-combo-box";
const DIALOG: &str = "dialog";
const STATUS: &str = "status";
const TOOLBAR: &str = "toolbar";
const BUTTON: &str = "button";
const ALT: Mods = Mods { alt: true, ..PLAIN };

/// What a combobox fixture puts around the widget. It starts closed, with no value and no
/// text.
#[derive(Clone, Debug)]
pub struct ComboboxFixture {
    /// The text field, which reads as the `combobox`.
    pub field_key: String,
    /// The list's key while it is open.
    pub list_key: String,
    /// The Tab stops just before and just after the field.
    pub before_key: String,
    /// The Tab stop just after the field.
    pub after_key: String,
    /// The visible label's words, which name the combobox, the field and the list.
    pub name: String,
    /// An element that toggles the list when pressed, if the fixture has one.
    pub trigger_key: Option<String>,
    /// An element that empties text and value when pressed, if the fixture has one.
    pub clear_key: Option<String>,
    /// A pressable element the open list doesn't cover, whose accessible name is the number
    /// of presses it has taken. A press on it takes focus from the field.
    pub outside_key: String,
    /// A control the open list doesn't cover, a press on which moves no focus: one with
    /// `keeps_text_selection` or `preserve_focus_on_press(true)`. Its accessible name is the
    /// number of presses it has taken.
    pub keeps_focus_key: String,
    /// An element whose accessible name is every value the fixture's change callback
    /// brought, one line each: `empty`, `option:NAME`, `custom:TEXT`. A multiple combobox's
    /// callback brings every value: `values:` and their names in order, joined with ", ".
    pub log_key: String,
    /// The dialog the combobox sits in, with everything above inside it. `None` on the page.
    pub dialog: Option<ComboboxDialog>,
}

/// A dialog around the combobox, and the trigger that opens it.
#[derive(Clone, Debug)]
pub struct ComboboxDialog {
    /// The dialog's trigger. The check presses it first, and focus returns to it when the dialog
    /// closes.
    pub trigger_key: String,
    /// The dialog's title, which names it.
    pub title: String,
}

/// Text typed over whatever the field holds, the options it must list, in order, and the
/// words it must announce. The cases run in one open of the list, where a count is said only
/// when it differs from the last one said: `None` is a case that must stay silent.
#[derive(Clone, Debug)]
pub struct FilterCase {
    /// Typed over the field's whole text, one character at a time.
    pub text: String,
    /// The names of the options the list must show, in order. The group headers it shows are
    /// those of these options' groups ([`ExpectedOption::group`]), and no other. Under a fuzzy
    /// filter, the order is vercel's ranking, with each option in its group
    /// ([`Filter::Fuzzy`](ui_behaviors::combobox::Filter::Fuzzy)).
    pub listed: Vec<String>,
    /// What the announcer must say, or `None` to stay silent. A count counts options only.
    pub announcement: Option<String>,
}

/// What inline completion must show. Each `*_shown` is the field's whole text, of which
/// everything after what was typed is selected.
#[derive(Clone, Debug)]
pub struct InlineCase {
    /// Typed over the field's text.
    pub typed: String,
    /// The field's text once `typed` is completed.
    pub shown: String,
    /// One more character, typed over the selected completion.
    pub next: String,
    /// The field's text once `next` is completed.
    pub next_shown: String,
}

/// Words a free-text combobox takes as its value, and where its app shows what it submits.
#[derive(Clone, Debug)]
pub struct FreeTextCase {
    /// Typed into the emptied field, one character at a time. It ends with a space, so a trim
    /// shows, and holds a character that is no space.
    pub text: String,
    /// The names of the options [`text`](Self::text) lists, in order: as it is typed, and in
    /// the list reopened on it.
    pub listed: Vec<String>,
    /// An element whose accessible name is the number of times the app has submitted, which
    /// the field's `on_submit`, or else the window's default button, does on Enter.
    pub submits_key: String,
    /// An element whose accessible name is every value the field's Enter submitted, one line
    /// each, written as [`ComboboxFixture::log_key`] writes a value: `custom:TEXT`, spaces and
    /// all.
    pub submitted_key: String,
}

/// An editable combobox, with vercel's choices where they differ from the APG: nothing is
/// highlighted while typing, Home and End stay the caret's, a reopened list shows every
/// option, emptied text says no count, and every close that is no commit puts the text back.
#[derive(Clone, Debug)]
pub struct ComboboxPattern {
    /// The field and what sits around it.
    pub fixture: ComboboxFixture,
    /// Every option in order: at least three enabled ones, all names distinct, none
    /// containing another's. Whenever the list is open, what reads in it is these options and
    /// the headers of their groups, as [`ComboboxPattern::virtual_rows`] says.
    pub options: Vec<ExpectedOption>,
    /// Text that is no option's becomes the value when the list closes.
    pub allow_custom_value: bool,
    /// Typing highlights the first enabled option listed.
    pub auto_highlight: bool,
    /// At least one case, the first listing two enabled options or more.
    pub filtering: Vec<FilterCase>,
    /// Text no option's name contains, in any case.
    pub no_match: String,
    /// Inline completion, `None` when the combobox doesn't complete inline. The field's
    /// `autoComplete` must read `both` with it, else `list`.
    pub inline: Option<InlineCase>,
    /// The list builds only the options near its viewport, so a group header reads as a
    /// `heading` before its options. Otherwise it reads as a `group` around them.
    pub virtual_rows: bool,
    /// The option PageDown reaches from the first enabled one: the host's geometry decides.
    pub page_down_from_first: String,
    /// `Some` for a multiple combobox, as vercel's with `multiple`. Its fixture takes its values
    /// from the list only (`allow_custom_value` false), builds every option (`virtual_rows`
    /// false) and loads none, and the check fails with a `fixture:` step otherwise.
    pub multiple: Option<MultipleCombobox>,
    /// `Some` for a free-text combobox, as vercel's autocomplete, built by
    /// [`Combobox::free_text`](ui_behaviors::Combobox::free_text). Every edit makes what was
    /// typed the value, spaces and all, so no close puts the text back and none trims it, and
    /// [`allow_custom_value`](Self::allow_custom_value) is ignored. A list reopened on the text
    /// lists what it matches. Enter with an option highlighted fills it in and submits nothing;
    /// otherwise it closes the list and submits the text once, which the check reads in
    /// [`FreeTextCase::submitted_key`]. As every edit brings a value, the check reads every
    /// line the fixture's log gained in a step: each is heard once, a change from the line
    /// before it, and the last is the value the step leaves. Its fixture takes one value
    /// (`multiple` `None`) and loads no options, and the check fails with a `fixture:` step
    /// otherwise.
    ///
    /// Where vercel's autocomplete at `21c25165` differs, the check expects this combobox's
    /// rules: an inline completion only shown is no part of the value, and one accepted is;
    /// inline completion highlights only with `auto_highlight`, where vercel's always
    /// highlights and prefers the completion's option; a choice is `option:NAME`, not the label as text;
    /// the option chosen reads selected in the reopened list. It checks none of what isn't
    /// ported: arrows that fill in the text, `openOnFocus`, `emptyItems` and the sheet.
    pub free_text: Option<FreeTextCase>,
}

/// A multiple combobox: its values, its chips, and the most values a choice may add.
///
/// After every step the check reads every option and every chip against the values it expects.
/// While the list is open it says `multiselectable`, every option holding a value reads
/// `selected`, and every option reads `disabled` when it is disabled or, with the values at
/// [`max`](Self::max), holds none. The chips read in a `toolbar` named as the combobox, one
/// `group` per value in the order chosen, named by its option's name, with one `button` in it
/// named by [`remove_name`](Self::remove_name). With no value no toolbar reads.
///
/// A choice by Enter, a press, an assistive click or Enter on an option's label toggles it, a
/// new value going last, and leaves the list open with the highlight where it was and the text
/// emptied, every option listed, as vercel's does. A toggle announces nothing. Every close empties the text
/// and keeps the values, and so does emptied text. The arrow toward the chips at the start of
/// the empty field focuses the last chip. On a chip that arrow moves to the chip before it and
/// stops at the first, the other arrow moves to the chip after it and from the last one back
/// to the field, and Escape goes back to the field and leaves the list as it was, as vercel's
/// chip keys do. Backspace and Delete on a chip remove its value, announce "NAME removed" and
/// focus the chip before it, else after it, else the field, each with a ring, and the key's
/// release changes nothing. Backspace in the empty field removes the last value, and with text
/// in the field deletes a character. A press or an assistive click on a remove button removes
/// its value and leaves focus in the field. Enter on a chip changes nothing. Focus on a chip
/// keeps the list open. At the maximum a press, the arrows and the pointer reach an option
/// holding no value, and it adds nothing. The check presses no select-all control: the adapter
/// draws none.
#[derive(Clone, Debug)]
pub struct MultipleCombobox {
    /// The values at the start, by option name, in the order chosen. It may name a disabled
    /// option. The check adds values until three chips read, so the fixture has three enabled
    /// options it can add.
    pub values: Vec<String>,
    /// The most values a choice may add, vercel's `maxSelected`, or `None`. At least three,
    /// more than [`values`](Self::values) and fewer than the enabled options.
    pub max: Option<usize>,
    /// The chips' toolbar. It sits between the fixture's stops before and after the field, so
    /// Tab from the stop before reaching the field shows that no chip is a Tab stop.
    pub chips_key: String,
    /// The name a chip's remove button reads, from its value's name.
    pub remove_name: fn(&str) -> String,
    /// The arrow toward the chips: Left, or Right in a right-to-left window.
    pub toward_chips: Key,
}

/// An editable combobox whose options the app loads for the typed text, as vercel's async
/// options load them. A load starts once typing pauses, the list keeps its options and reads
/// busy while the next ones load, and a load an edit replaced never lists its options.
///
/// Every read of the tree first waits the pause, the answer and six frames, so a key typed in
/// the same frame as text is not checked.
#[derive(Clone, Debug)]
pub struct AsyncComboboxPattern {
    /// The combobox, its options those a load for no text brings. Every typed text's options
    /// are those its load brings. With a status message, each [`FilterCase::announcement`] is
    /// `None`. Without one, it is the count said once the options land, even an unchanged
    /// count. One of its filtering cases has two characters or more, so the check can replace
    /// the load for its first part.
    pub combobox: ComboboxPattern,
    /// Seconds typing must pause before a load starts, the app's
    /// [`Config::debounce`](ui_behaviors::async_options::Config::debounce). The load starts on
    /// the first frame this long after the frame the app hears the text on, and on a later
    /// frame even at 0.
    pub pause: f64,
    /// Seconds the app's server takes to answer a load, the same for every load. The answer
    /// lands on the first frame this long after the frame its load starts on, and on a later
    /// frame even at 0, so an edit can replace a running load. Its answer to a load an edit
    /// replaced still arrives.
    pub answer: f64,
    /// The list's status message, which reads as a polite `status` in the open list. The
    /// announcer then says no count.
    pub status_key: Option<String>,
    /// The list's empty message, which reads as a polite `status` in the open list while it
    /// lists no option, and only then. The announcer then says no "No results".
    pub empty_key: Option<String>,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ComboboxPattern,
) -> Result<PatternReport, PatternError> {
    check_with(rt, p, None)
}

pub(super) fn check_loads<S: 'static>(
    rt: &mut Runtime<S>,
    p: &AsyncComboboxPattern,
) -> Result<PatternReport, PatternError> {
    check_with(rt, &p.combobox, Some(p))
}

fn check_with<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ComboboxPattern,
    loads: Option<&AsyncComboboxPattern>,
) -> Result<PatternReport, PatternError> {
    let mut run = PatternRun::new(rt);
    run.settle_waits_first = loads.map_or(0.0, |loads| loads.pause + loads.answer + 6.0 * FRAME);
    let mut checker = Checker {
        run,
        p,
        loads,
        committed: String::new(),
        log: Vec::new(),
        expected_values: p.multiple.as_ref().map(|m| m.values.clone()),
        submitted: Vec::new(),
        heard: 0,
    };
    checker.a_fixture_for_multiple_values()?;
    checker.a_fixture_for_free_text()?;
    checker.enter_the_dialog()?;
    checker.structure_closed()?;
    checker.one_tab_stop()?;
    checker.opening_keys()?;
    checker.navigation()?;
    checker.filtering()?;
    checker.loads_once_typing_pauses()?;
    checker.a_result_for_replaced_text_never_lists()?;
    checker.a_moved_highlight_holds_while_its_option_is_listed()?;
    if p.multiple.is_some() {
        checker.toggle_by_enter()?;
        checker.toggle_by_press()?;
        checker.toggle_by_label()?;
    } else {
        checker.commit_by_enter()?;
        checker.commit_by_press()?;
        checker.commit_by_label()?;
    }
    checker.text_that_names_nothing()?;
    checker.a_disabled_options_label()?;
    checker.free_text_submits()?;
    checker.every_close_settles_the_text()?;
    checker.composition()?;
    match p.multiple {
        Some(_) => checker.emptied_text_keeps_the_values()?,
        None => checker.emptied_text_clears_the_value()?,
    }
    checker.inline_completion()?;
    checker.a_distant_option()?;
    if p.multiple.is_some() {
        checker.chips_by_keys()?;
        checker.backspace_in_the_empty_field()?;
        checker.remove_buttons()?;
        checker.the_maximum()?;
    }
    checker.parts()?;
    checker.presses_that_move_no_focus()?;
    checker.escape_on_the_closed_field()?;
    checker.run.report.result()
}

struct Checker<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a ComboboxPattern,
    loads: Option<&'a AsyncComboboxPattern>,
    committed: String,
    log: Vec<String>,
    expected_values: Option<Vec<String>>,
    /// Every value a free-text fixture has submitted so far, as its `submitted_key` writes them.
    submitted: Vec<String>,
    /// The lines of a free-text fixture's log read by the last settled step.
    heard: usize,
}

type Step<T = ()> = Result<T, PatternError>;

#[derive(Clone, Copy)]
enum ChipPart {
    Chip,
    RemoveButton,
}

#[derive(Debug, PartialEq, Eq)]
struct Listing {
    by_place: Vec<(u64, String)>,
    set_size: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
struct Shown {
    typed: String,
    selected: String,
}

impl Shown {
    fn nothing_selected(typed: &str) -> Self {
        Shown {
            typed: typed.to_owned(),
            selected: String::new(),
        }
    }

    fn completing(typed: &str, whole: &str) -> Self {
        Shown {
            typed: typed.to_owned(),
            selected: whole[typed.len()..].to_owned(),
        }
    }
}

/// Frames until the clock reaches `seconds` after a frame, one at least. A frame within a
/// microsecond of a time reaches it, as a load of `ui-behaviors` starts.
fn frames_reaching(seconds: f64) -> usize {
    (((seconds - 1e-6) / FRAME).ceil() as usize).max(1)
}

/// Frames the check waits for an answer after the first frame it can land on. The app may hear
/// text a frame after its key, and the clock and the answer's due time each round.
const LATE_FRAMES: usize = 6;

fn and_its_last_char(text: &str) -> (&str, &str) {
    let at = text.char_indices().next_back().map_or(0, |(at, _)| at);
    text.split_at(at)
}

fn without_repeat_marker(announcement: &str) -> &str {
    announcement.trim_end_matches('\u{200B}')
}

impl<S: 'static> Checker<'_, S> {
    fn enabled(&self) -> Vec<&str> {
        let enabled = self.p.options.iter().filter(|option| option.enabled);
        enabled.map(|option| option.name.as_str()).collect()
    }

    fn names(&self) -> Vec<String> {
        let options = self.p.options.iter();
        options.map(|option| option.name.clone()).collect()
    }

    fn free(&self) -> bool {
        self.p.free_text.is_some()
    }

    /// Text that is no option's stays when the list closes.
    fn keeps_text(&self) -> bool {
        self.p.allow_custom_value || self.free()
    }

    fn first_enabled<'n>(&self, listed: &'n [String]) -> Option<&'n String> {
        let enabled = self.enabled();
        listed.iter().find(|name| enabled.contains(&name.as_str()))
    }

    fn check<T: PartialEq + std::fmt::Debug>(&mut self, step: &str, expected: T, seen: T) -> Step {
        self.run.check(step, expected, seen)
    }

    fn press_then_park_pointer(&mut self, step: &str, key: &str) -> Step<Value> {
        self.run.click(step, key)?;
        self.run.hover(step, &self.p.fixture.keeps_focus_key)?;
        self.run.settle(step)
    }

    fn key(&mut self, step: &str, key: Key) -> Step<Value> {
        self.run.key(step, key, PLAIN)
    }

    fn type_text(&mut self, step: &str, text: &str) -> Step<Value> {
        let mut tree = Value::Null;
        for c in text.chars() {
            tree = self.key(step, Key::Text(c.to_string()))?;
        }
        Ok(tree)
    }

    fn retype(&mut self, step: &str, text: &str) -> Step<Value> {
        self.key(step, Key::Command('a'))?;
        self.type_text(step, text)
    }

    fn empty_then_escape(&mut self, step: &str) -> Step {
        let tree = self.key(step, Key::Command('a'))?;
        let before = self.announcer(step, &tree)?;
        let tree = self.key(step, Key::Backspace)?;
        self.highlight(
            &format!("{step}: emptied text highlights nothing"),
            &tree,
            None,
        )?;
        self.said(&format!("{step}: emptied text"), &before, &tree, None)?;
        let tree = self.key(step, Key::Escape)?;
        if self.free() {
            self.commits("", "empty".to_owned());
        }
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn text(&mut self, step: &str, tree: &Value) -> Step<String> {
        let field = self.run.keyed(step, tree, &self.p.fixture.field_key)?;
        Ok(field["value"].as_str().unwrap_or_default().to_owned())
    }

    fn settled(&mut self, step: &str, tree: &Value) -> Step {
        let text = self.text(step, tree)?;
        let committed = self.committed.clone();
        self.check(&format!("{step}: the field's text"), committed, text)?;
        let lines = self.log_lines(step, tree)?;
        if self.free() {
            self.each_heard_once(step, &lines)?;
            let expected = self.log.last().map_or("empty", String::as_str).to_owned();
            let last = lines.last().map_or("empty", String::as_str).to_owned();
            self.check(&format!("{step}: the last value change"), expected, last)?;
            let submits = self.submits(step, tree)?;
            let expected = self.submitted.len() as u64;
            self.check(&format!("{step}: the submits"), expected, submits)?;
            let submitted = self.submitted_lines(step, tree)?;
            let expected = self.submitted.clone();
            return self.check(
                &format!("{step}: the values submitted"),
                expected,
                submitted,
            );
        }
        let expected = self.log.clone();
        self.check(
            &format!("{step}: the value changes so far"),
            expected,
            lines,
        )
    }

    /// Every line a free-text fixture's log gained since the last settled step is a change:
    /// none repeats the line before it, as a value heard twice would.
    fn each_heard_once(&mut self, step: &str, lines: &[String]) -> Step {
        let from = self.heard.min(lines.len());
        let new = lines[from..].to_vec();
        let mut changes = Vec::new();
        let mut before = from.checked_sub(1).map(|at| &lines[at]);
        for line in &new {
            if before != Some(line) {
                changes.push(line.clone());
            }
            before = Some(line);
        }
        self.heard = lines.len();
        let what = format!("{step}: every value heard since the last step, each once");
        self.check(&what, changes, new)
    }

    fn log_lines(&mut self, step: &str, tree: &Value) -> Step<Vec<String>> {
        let log = self.run.keyed(step, tree, &self.p.fixture.log_key)?;
        let lines = log["name"].as_str().unwrap_or_default().lines();
        Ok(lines.map(str::to_owned).collect())
    }

    /// Checks the value a free-text fixture heard last, with the list open or closed.
    fn value_is(&mut self, step: &str, tree: &Value, line: &str) -> Step {
        let lines = self.log_lines(step, tree)?;
        let last = lines.last().map_or("empty", String::as_str);
        self.check(&format!("{step}: the value"), line, last)
    }

    fn submits(&mut self, step: &str, tree: &Value) -> Step<u64> {
        let key = self
            .p
            .free_text
            .as_ref()
            .map(|case| case.submits_key.clone());
        let node = self.run.keyed(step, tree, &key.unwrap_or_default())?;
        let count = node["name"].as_str().and_then(|name| name.parse().ok());
        self.check(
            &format!("{step}: the submits_key is named by its count"),
            true,
            count.is_some(),
        )?;
        Ok(count.unwrap_or_default())
    }

    fn submitted_lines(&mut self, step: &str, tree: &Value) -> Step<Vec<String>> {
        let case = self.p.free_text.as_ref();
        let key = case
            .map(|case| case.submitted_key.clone())
            .unwrap_or_default();
        let node = self.run.keyed(step, tree, &key)?;
        let lines = node["name"].as_str().unwrap_or_default().lines();
        Ok(lines.map(str::to_owned).collect())
    }

    /// Enter submits `text`, which a free-text fixture shows as `custom:TEXT`.
    fn submits_text(&mut self, text: &str) {
        self.submitted.push(format!("custom:{text}"));
    }

    fn commits(&mut self, text: &str, line: String) {
        self.committed = text.to_owned();
        self.log.push(line);
    }

    fn open_state(&mut self, step: &str, tree: &Value, open: bool) -> Step {
        let f = &self.p.fixture;
        let state = if open { "expanded" } else { "collapsed" };
        let node = self.run.keyed(step, tree, &f.field_key)?;
        let reads = states(node).contains(&state);
        self.check(&format!("{step}: {} is {state}", f.field_key), true, reads)?;
        let lists = all(tree, |n| n["key"] == f.list_key.as_str());
        self.check(
            &format!("{step}: the list is in the tree"),
            open,
            !lists.is_empty(),
        )?;
        if let Some(list) = lists.first() {
            let role = list["role"].as_str().unwrap_or_default();
            self.check(&format!("{step}: the list's role"), LISTBOX, role)?;
            let name = list["name"].as_str().unwrap_or_default();
            self.check(&format!("{step}: the list's name"), f.name.as_str(), name)?;
            self.rows(step, list)?;
            let status = self.loads.and_then(|loads| loads.status_key.clone());
            if let Some(key) = status {
                self.polite_status(step, list, &key, true)?;
            }
            if self.expected_values.is_some() {
                let multiselectable = states(list).contains(&"multiselectable");
                let step = format!("{step}: the list is multiselectable");
                self.check(&step, true, multiselectable)?;
                self.selected(&step, tree, None)?;
                self.options_read_disabled(&step, tree)?;
            }
        }
        self.chips(step, tree)
    }

    fn without_messages(&self, list: &Value) -> Value {
        let mut list = list.clone();
        let loads = self.loads.into_iter();
        let keys: Vec<&str> = loads
            .flat_map(|loads| [&loads.status_key, &loads.empty_key])
            .filter_map(|key| key.as_deref())
            .collect();
        if let Some(children) = list["children"].as_array_mut() {
            children.retain(|child| !keys.iter().any(|key| child["key"] == *key));
        }
        list
    }

    fn polite_status(&mut self, step: &str, list: &Value, key: &str, shown: bool) -> Step {
        let found = all(list, |n| n["key"] == key);
        self.check(
            &format!("{step}: {key} in the list"),
            shown,
            !found.is_empty(),
        )?;
        if let Some(message) = found.first() {
            let role = message["role"].as_str().unwrap_or_default();
            self.check(&format!("{step}: {key}'s role"), STATUS, role)?;
            let polite = states(message).contains(&"live-polite");
            self.check(&format!("{step}: {key} is polite"), true, polite)?;
        }
        Ok(())
    }

    fn headers(&self) -> Headers {
        match self.p.virtual_rows {
            true => Headers::Headings,
            false => Headers::Groups,
        }
    }

    fn rows(&mut self, step: &str, list: &Value) -> Step {
        let list = self.without_messages(list);
        let held = group_rows(&list, &self.p.options, self.headers());
        self.run.report.assertions += rows_at(step, held)?;
        Ok(())
    }

    fn highlighted(&mut self, step: &str, tree: &Value) -> Step<Option<String>> {
        let field = self.run.keyed(step, tree, &self.p.fixture.field_key)?;
        let Some(key) = field["activeDescendant"].as_str() else {
            let names_one = field.get("activeDescendant").is_some();
            self.check(
                &format!("{step}: no dangling activeDescendant"),
                false,
                names_one,
            )?;
            return Ok(None);
        };
        let named = all(tree, |n| n["key"] == key && n["role"] == OPTION);
        self.check(&format!("{step}: one option keyed {key}"), 1, named.len())?;
        let name = named[0]["name"].as_str().unwrap_or_default().to_owned();
        self.run.count(step, tree, OPTION, &name, 1)?;
        Ok(Some(name))
    }

    fn highlight(&mut self, step: &str, tree: &Value, expected: Option<&str>) -> Step {
        let highlighted = self.highlighted(step, tree)?;
        let expected = expected.map(str::to_owned);
        self.check(
            &format!("{step}: the highlighted option"),
            expected,
            highlighted,
        )
    }

    fn listed(&mut self, step: &str, tree: &Value, expected: &[String]) -> Step {
        let field = self.run.keyed(step, tree, &self.p.fixture.field_key)?;
        let highlighted = field["activeDescendant"].as_str();
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let empty = self.loads.and_then(|loads| loads.empty_key.clone());
        if let Some(key) = empty {
            self.polite_status(step, list, &key, expected.is_empty())?;
        }
        let options = with_set_sizes(list, |n| n["role"] == OPTION);
        // A virtual combobox reads its highlighted option from a copy after the rows, out of
        // their order. A copy anywhere else keeps to it.
        let read_last = options.last().map(|(option, _)| option["key"].as_str());
        let pinned_copy_last =
            self.p.virtual_rows && highlighted.is_some() && read_last == Some(highlighted);
        let size = expected.len() as u64;
        let mut place_read_before = 0;
        let mut places = Vec::new();
        for (index, &(option, set_size)) in options.iter().enumerate() {
            let name = option["name"].as_str().unwrap_or_default();
            let place = option["position"].as_u64().unwrap_or_default() as usize;
            if !(pinned_copy_last && index + 1 == options.len()) {
                self.check(
                    &format!(
                        "{step}: {name} at place {place} reads after place {place_read_before}"
                    ),
                    true,
                    place > place_read_before,
                )?;
                place_read_before = place;
            }
            let at_place = place.checked_sub(1).and_then(|index| expected.get(index));
            let at_place = at_place.map(String::as_str);
            self.check(
                &format!("{step}: the option at place {place}"),
                at_place,
                Some(name),
            )?;
            let reads_disabled = states(option).contains(&"disabled");
            self.check(
                &format!("{step}: {name} reads disabled"),
                self.reads_disabled(name),
                reads_disabled,
            )?;
            self.check(
                &format!("{step}: {name} reads a set of {size}"),
                Some(size),
                set_size,
            )?;
            places.push(place);
        }
        places.sort_unstable();
        places.dedup();
        self.check(
            &format!("{step}: each place is read once"),
            options.len(),
            places.len(),
        )?;
        if self.p.virtual_rows {
            let built =
                options.len() <= expected.len() && options.is_empty() == expected.is_empty();
            self.check(
                &format!("{step}: a virtual list reads what it built"),
                true,
                built,
            )?;
        } else {
            self.check(
                &format!("{step}: every option is read"),
                expected.len(),
                options.len(),
            )?;
        }
        let groups: Vec<&str> = self
            .p
            .options
            .iter()
            .filter(|o| expected.contains(&o.name))
            .filter_map(|o| o.group.as_deref())
            .collect();
        let headers = all(list, |n| {
            (n["role"] == GROUP || n["role"] == HEADING) && n.get("name").is_some()
        });
        for header in headers {
            let name = header["name"].as_str().unwrap_or_default();
            self.check(
                &format!("{step}: the header {name:?} has an option listed"),
                true,
                groups.contains(&name),
            )?;
        }
        Ok(())
    }

    fn selected(&mut self, step: &str, tree: &Value, expected: Option<&str>) -> Step {
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let options = all(list, |n| n["role"] == OPTION);
        let name = |option: &Value| option["name"].as_str().unwrap_or_default().to_owned();
        let selected: Vec<String> = (options.iter())
            .filter(|option| states(option).contains(&"selected"))
            .map(|option| name(option))
            .collect();
        let expected: Vec<String> = match &self.expected_values {
            Some(values) => (options.iter().map(|option| name(option)))
                .filter(|name| values.contains(name))
                .collect(),
            None => expected.map(str::to_owned).into_iter().collect(),
        };
        if self.p.virtual_rows && selected.is_empty() {
            return Ok(());
        }
        self.check(
            &format!("{step}: the options that read selected"),
            expected,
            selected,
        )
    }

    fn options_read_disabled(&mut self, step: &str, tree: &Value) -> Step {
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        for option in all(list, |n| n["role"] == OPTION) {
            let name = option["name"].as_str().unwrap_or_default().to_owned();
            let reads = states(option).contains(&"disabled");
            let disabled = self.reads_disabled(&name);
            self.check(&format!("{step}: {name} reads disabled"), disabled, reads)?;
        }
        Ok(())
    }

    fn announcer(&mut self, step: &str, tree: &Value) -> Step<String> {
        let nodes = all(tree, |n| n["role"] == STATUS && n.get("key").is_none());
        self.check(&format!("{step}: the window's announcer"), 1, nodes.len())?;
        let polite = states(nodes[0]).contains(&"live-polite");
        self.check(&format!("{step}: the announcer is polite"), true, polite)?;
        Ok(nodes[0]["name"].as_str().unwrap_or_default().to_owned())
    }

    fn said(&mut self, step: &str, before: &str, tree: &Value, expected: Option<&str>) -> Step {
        let now = self.announcer(step, tree)?;
        let new = (now != before).then(|| without_repeat_marker(&now).to_owned());
        let expected = expected.map(str::to_owned);
        self.check(&format!("{step}: what was announced"), expected, new)
    }

    fn focus_field(&mut self, step: &str) -> Step<Value> {
        let tree = self.run.focus(step, &self.p.fixture.field_key)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        Ok(tree)
    }

    fn dialog_is_open(&mut self, step: &str, tree: &Value, open: bool) -> Step {
        let Some(dialog) = &self.p.fixture.dialog else {
            return Ok(());
        };
        let title = dialog.title.as_str();
        let found = all(tree, |n| n["role"] == DIALOG && n["name"] == title).len();
        self.check(
            &format!("{step}: dialogs named {title}"),
            usize::from(open),
            found,
        )
    }

    fn enter_the_dialog(&mut self) -> Step {
        let Some(dialog) = &self.p.fixture.dialog else {
            return Ok(());
        };
        let step = "open the dialog around the combobox";
        let tree = self.press_then_park_pointer(step, &dialog.trigger_key)?;
        self.dialog_is_open(step, &tree, true)
    }

    fn structure_closed(&mut self) -> Step {
        let step = "closed";
        let tree = self.run.settle(step)?;
        let f = &self.p.fixture;
        let field = self.run.keyed(step, &tree, &f.field_key)?;
        let role = field["role"].as_str().unwrap_or_default();
        self.check("closed: the field is the combobox", COMBOBOX, role)?;
        let name = field["name"].as_str().unwrap_or_default();
        self.check("closed: the field's name", f.name.as_str(), name)?;
        self.open_state(step, &tree, false)?;
        self.highlight(step, &tree, None)?;
        self.settled(step, &tree)
    }

    fn one_tab_stop(&mut self) -> Step {
        let f = &self.p.fixture;
        self.run.focus("focus the stop before", &f.before_key)?;
        let tree = self.run.key("Tab onto the field", Key::Tab, PLAIN)?;
        self.run.focused("Tab onto the field", &f.field_key, true)?;
        self.open_state("focus alone opens nothing", &tree, false)?;
        self.run.key("Tab past the field", Key::Tab, PLAIN)?;
        self.run.focused("Tab past the field", &f.after_key, true)?;
        self.run.key("Shift+Tab back", Key::Tab, SHIFT)?;
        self.run.focused("Shift+Tab back", &f.field_key, true)?;
        self.run.key("Shift+Tab past the field", Key::Tab, SHIFT)?;
        self.run
            .focused("Shift+Tab past the field", &f.before_key, true)
    }

    fn opening_keys(&mut self) -> Step {
        let enabled = self.enabled();
        let (first, last) = (enabled[0].to_owned(), enabled[enabled.len() - 1].to_owned());
        let names = self.names();
        self.focus_field("focus the field")?;

        let step = "Down opens on the first enabled option";
        let tree = self.key(step, Key::Down)?;
        self.open_state(step, &tree, true)?;
        self.highlight(step, &tree, Some(&first))?;
        if !self.p.virtual_rows {
            self.listed(step, &tree, &names)?;
        }
        self.selected(step, &tree, None)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        let step = "Escape closes the open list";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        self.settled(step, &tree)?;

        let step = "Up opens on the last enabled option";
        let tree = self.key(step, Key::Up)?;
        self.open_state(step, &tree, true)?;
        self.highlight(step, &tree, Some(&last))?;
        let step = "Alt+Up closes";
        let tree = self.run.key(step, Key::Up, ALT)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        let step = "Alt+Down opens on nothing";
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.open_state(step, &tree, true)?;
        self.highlight(step, &tree, None)?;
        let tree = self.key("PageUp from no highlight", Key::PageUp)?;
        self.highlight(
            "PageUp from no highlight lands on the last",
            &tree,
            Some(&last),
        )?;
        self.key("Escape after PageUp", Key::Escape)?;
        self.run.key("Alt+Down again", Key::Down, ALT)?;
        let tree = self.key("PageDown from no highlight", Key::PageDown)?;
        self.highlight(
            "PageDown from no highlight lands on the first",
            &tree,
            Some(&first),
        )?;
        let tree = self.key("Escape after PageDown", Key::Escape)?;
        self.open_state("Escape after PageDown", &tree, false)
    }

    fn navigation(&mut self) -> Step {
        let enabled: Vec<String> = self.enabled().into_iter().map(str::to_owned).collect();
        let (first, last) = (enabled[0].as_str(), enabled[enabled.len() - 1].as_str());
        let tree = self.key("Down on the closed list", Key::Down)?;
        self.highlight("Down on the closed list", &tree, Some(first))?;
        let tree = self.key("Down moves on", Key::Down)?;
        self.highlight("Down skips disabled options", &tree, Some(&enabled[1]))?;
        let tree = self.key("Up moves back", Key::Up)?;
        self.highlight("Up moves back", &tree, Some(first))?;
        let tree = self.key("Up from the first", Key::Up)?;
        self.highlight("Up wraps to the last", &tree, Some(last))?;
        let tree = self.key("PageDown on the last", Key::PageDown)?;
        self.highlight("PageDown stops at the last", &tree, Some(last))?;
        let tree = self.key("Down from the last", Key::Down)?;
        self.highlight("Down wraps to the first", &tree, Some(first))?;
        let tree = self.key("PageUp on the first", Key::PageUp)?;
        self.highlight("PageUp stops at the first", &tree, Some(first))?;
        let tree = self.key("PageDown from the first", Key::PageDown)?;
        let page = self.p.page_down_from_first.clone();
        self.highlight("PageDown from the first", &tree, Some(&page))?;
        self.selected("moving selects nothing", &tree, None)?;
        self.run.focused(
            "moving keeps focus in the field",
            &self.p.fixture.field_key,
            true,
        )?;

        let no_match = self.p.no_match.clone();
        self.type_text("type at the end", &no_match)?;
        self.key("Home", Key::Home)?;
        self.type_text("type at the start", &no_match)?;
        self.key("End", Key::End)?;
        let tree = self.type_text("Space", " ")?;
        let text = self.text("Home, End and Space", &tree)?;
        let caret_keys = format!("{no_match}{no_match} ");
        self.check("Home, End and Space are the field's", caret_keys, text)?;
        self.open_state("the caret keys close nothing", &tree, true)?;
        self.empty_then_escape("empty the field and close")
    }

    fn filtering(&mut self) -> Step {
        let cases = self.p.filtering.clone();
        for case in &cases {
            let step = format!("type {:?}", case.text);
            let (before, tree) = match self.loads {
                Some(loads) => self.retype_watching_the_last_load(&step, &case.text, loads)?,
                None => {
                    let tree = self.run.settle(&step)?;
                    let before = self.announcer(&step, &tree)?;
                    (before, self.retype(&step, &case.text)?)
                }
            };
            self.open_state(&step, &tree, true)?;
            self.listed(&step, &tree, &case.listed)?;
            self.said(&step, &before, &tree, case.announcement.as_deref())?;
            let first_enabled = case.listed.iter().find(|name| {
                let option = self.p.options.iter().find(|o| &o.name == *name);
                option.is_some_and(|o| o.enabled)
            });
            let auto = first_enabled.filter(|_| self.p.auto_highlight && !case.text.is_empty());
            let auto = auto.map(String::as_str);
            self.highlight(&format!("{step}: typing"), &tree, auto)?;
            let text = self.text(&step, &tree)?;
            if self.p.inline.is_none() {
                self.check(&format!("{step}: the text typed"), case.text.clone(), text)?;
            }
        }
        let tree = self.run.settle("polls after typing")?;
        let before = self.announcer("polls after typing", &tree)?;
        for _ in 0..6 {
            self.run.rt.frame(FRAME);
        }
        let tree = self.run.settle("polls after typing")?;
        self.said("polls say nothing", &before, &tree, None)?;
        self.empty_then_escape("empty the field and close after filtering")
    }

    /// What the announcer reads after the last key, and the tree once that key's load lands.
    fn retype_watching_the_last_load(
        &mut self,
        step: &str,
        text: &str,
        loads: &AsyncComboboxPattern,
    ) -> Step<(String, Value)> {
        let (first_part, last) = and_its_last_char(text);
        let mut tree = self.key(step, Key::Command('a'))?;
        if !first_part.is_empty() {
            tree = self.type_text(step, first_part)?;
        }
        let before = self.announcer(step, &tree)?;
        self.type_without_waiting(last);
        let tree = self.frames(2);
        let loading = loads.status_key.is_none().then_some("Loading");
        self.said(&format!("{step}: its last key"), &before, &tree, loading)?;
        let said = self.announcer(step, &tree)?;
        Ok((said, self.run.settle(step)?))
    }

    fn type_without_waiting(&mut self, text: &str) {
        for c in text.chars() {
            self.run.rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: PLAIN,
            });
            self.run.rt.frame(FRAME);
        }
    }

    fn frames(&mut self, count: usize) -> Value {
        for _ in 0..count {
            self.run.rt.frame(FRAME);
        }
        self.run.rt.accessibility_json()
    }

    fn list_busy(&mut self, step: &str, expected: bool) -> Step {
        let key = self.p.fixture.list_key.as_str();
        let tree = self.run.rt.accessibility_tree();
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        let busy = nodes.any(|node| node.author_id() == Some(key) && node.is_busy());
        self.check(&format!("{step}: the list reads busy"), expected, busy)
    }

    fn loads_once_typing_pauses(&mut self) -> Step {
        let Some(loads) = self.loads else {
            return Ok(());
        };
        let case = self.p.filtering[0].clone();
        let names = self.names();
        let step = format!("type {:?}: the old options while its load waits", case.text);
        self.focus_field(&step)?;
        self.type_without_waiting(&case.text);
        let tree = self.frames(2);
        self.open_state(&step, &tree, true)?;
        self.listed(&step, &tree, &names)?;
        self.list_busy(&step, true)?;

        let step = format!(
            "type {:?}: no options sooner than the pause and the answer",
            case.text
        );
        let soonest = ((loads.pause + loads.answer) / FRAME).floor() as usize;
        let tree = self.frames(soonest.saturating_sub(4));
        self.listed(&step, &tree, &names)?;
        self.list_busy(&step, true)?;

        let step = format!("type {:?}: its options land", case.text);
        let tree = self.run.settle(&step)?;
        self.listed(&step, &tree, &case.listed)?;
        self.list_busy(&step, false)?;
        self.empty_then_escape("empty the field and close after a load")
    }

    fn a_result_for_replaced_text_never_lists(&mut self) -> Step {
        let Some(loads) = self.loads else {
            return Ok(());
        };
        let longer = self
            .p
            .filtering
            .iter()
            .find(|case| case.text.chars().count() > 1)
            .cloned();
        self.check(
            "fixture: a filtering case of two characters or more",
            true,
            longer.is_some(),
        )?;
        let Some(case) = longer else {
            return Ok(());
        };
        let step = format!(
            "type {:?} while the load for its first part runs",
            case.text
        );
        self.focus_field(&step)?;
        // Open first. A key that opens the list draws it a frame late, and the check may read
        // the frame after the first part's key.
        let tree = self.run.key(&step, Key::Down, ALT)?;
        self.open_state(&step, &tree, true)?;
        let (first_part, last) = and_its_last_char(&case.text);
        let (starts, answers) = (frames_reaching(loads.pause), frames_reaching(loads.answer));
        self.type_without_waiting(first_part);
        // The app hears the last key while the first part's load runs. When the answer outlasts
        // the pause, it hears it soon enough that the replaced answer arrives while the last
        // key's own load runs, where only that load's token rejects it. The key comes midway
        // between the first and last frames that allow this, so a load a frame off still does.
        let latest = match answers > starts {
            true => answers - 1,
            false => starts + answers - 1,
        };
        let tree = self.frames(starts + (latest - starts) / 2 - 1);
        let held = self.listing(&step, &tree)?;
        self.type_without_waiting(last);
        let step_while_replaced =
            format!("{step}: the options before its last key while the replaced load answers");
        let own_answer_soonest = 1 + starts + answers;
        let mut tree = self.run.rt.accessibility_json();
        for frame in 1..=own_answer_soonest + LATE_FRAMES {
            let listing = self.listing(&step, &tree)?;
            if frame >= own_answer_soonest && listing != held {
                break;
            }
            let step = format!("{step_while_replaced}, frame {frame}");
            self.check(&step, &held, &listing)?;
            tree = self.frames(1);
        }
        self.listed(&format!("{step}: its own options"), &tree, &case.listed)?;
        self.empty_then_escape("empty the field and close after a replaced load")
    }

    fn listing(&mut self, step: &str, tree: &Value) -> Step<Listing> {
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let options = with_set_sizes(list, |n| n["role"] == OPTION);
        let mut by_place: Vec<(u64, String)> = (options.iter())
            .map(|(option, _)| {
                let place = option["position"].as_u64().unwrap_or_default();
                let name = option["name"].as_str().unwrap_or_default();
                (place, name.to_owned())
            })
            .collect();
        by_place.sort();
        Ok(Listing {
            by_place,
            set_size: options.first().and_then(|&(_, size)| size),
        })
    }

    fn a_moved_highlight_holds_while_its_option_is_listed(&mut self) -> Step {
        let case = self.p.filtering[0].clone();
        let enabled: Vec<String> = case
            .listed
            .iter()
            .filter(|name| self.enabled().contains(&name.as_str()))
            .cloned()
            .collect();
        let (first, second) = (enabled[0].clone(), enabled[1].clone());
        let auto = usize::from(self.p.auto_highlight);

        let step = match self.loads {
            Some(_) => "a key once the typed text's options land",
            None => "a key that follows typing in the same frame",
        };
        self.focus_field(step)?;
        if self.loads.is_some() {
            self.type_text(step, &case.text)?;
        } else {
            for c in case.text.chars() {
                self.run.rt.key(KeyEvent {
                    key: Key::Text(c.to_string()),
                    mods: PLAIN,
                });
            }
        }
        let tree = self.key(step, Key::Down)?;
        self.listed(step, &tree, &case.listed)?;
        let landed = [first, second.clone()][auto].clone();
        self.highlight(step, &tree, Some(&landed))?;

        let step = "Down moves within the filtered options";
        let before = self.announcer(step, &tree)?;
        let mut tree = tree;
        for _ in auto..1 {
            tree = self.key(step, Key::Down)?;
        }
        self.highlight(step, &tree, Some(&second))?;
        self.said("moving announces nothing", &before, &tree, None)?;

        let step = "typing that still lists the moved highlight";
        let tree = self.retype(step, &second.to_lowercase())?;
        self.highlight(step, &tree, Some(&second))?;
        let step = "typing that no longer lists it";
        let no_match = self.p.no_match.clone();
        let tree = self.type_text(step, &no_match)?;
        self.highlight(step, &tree, None)?;
        self.empty_then_escape("empty the field and close after moving")
    }

    fn commit_by_enter(&mut self) -> Step {
        let second = self.enabled()[1].to_owned();
        let names = self.names();
        self.key("Down opens", Key::Down)?;
        self.key("Down to the second option", Key::Down)?;
        let step = "Enter commits the highlighted option";
        let tree = self.key(step, Key::Enter)?;
        self.commits(&second, format!("option:{second}"));
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        let caret_at_end = self.caret_at_end(step)?;
        self.check(
            &format!("{step}: the caret is at the end"),
            true,
            caret_at_end,
        )?;

        let step = "a list reopened after a choice";
        let tree = self.run.key(step, Key::Down, ALT)?;
        // A free-text list reopens on what its text matches, the free text case's own check.
        if !self.p.virtual_rows && !self.free() {
            self.listed(step, &tree, &names)?;
        }
        self.selected(step, &tree, Some(&second))?;
        self.highlight(step, &tree, None)?;
        let tree = self.key("Escape with nothing typed", Key::Escape)?;
        self.settled("Escape with nothing typed changes nothing", &tree)
    }

    fn commit_by_press(&mut self) -> Step {
        let target = self.enabled()[2].to_owned();
        let step = "the pointer over an option";
        if self.free() {
            self.empty_then_escape(&format!("{step}: empty the field to list every option"))?;
        }
        let tree = self.run.key(step, Key::Down, ALT)?;
        let before = self.announcer(step, &tree)?;
        let key = self.option_key(step, &tree, &target)?;
        self.run.hover(step, &key)?;
        let tree = self.run.settle(step)?;
        self.highlight(step, &tree, Some(&target))?;
        self.said("hovering announces nothing", &before, &tree, None)?;
        self.run
            .focused("hovering moves no focus", &self.p.fixture.field_key, true)?;

        let disabled = self.p.options.iter().find(|option| !option.enabled);
        if let Some(disabled) = disabled.map(|option| option.name.clone())
            && let Ok(key) = self.option_key(step, &tree, &disabled)
        {
            let step = "a press on a disabled option";
            let tree = self.press_then_park_pointer(step, &key)?;
            self.open_state(step, &tree, true)?;
            self.settled(step, &tree)?;
        }

        let step = "a press on an option commits it";
        let tree = self.run.settle(step)?;
        let key = self.highlighted_key(step, &tree)?;
        let tree = self.press_then_park_pointer(step, &key)?;
        self.commits(&target, format!("option:{target}"));
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &self.p.fixture.field_key, false)
    }

    fn commit_by_label(&mut self) -> Step {
        let first = self.enabled()[0].to_owned();
        let typed = format!(" {} ", first.to_lowercase());
        if self.free() {
            return self.free_text_that_spells_a_label(&typed);
        }
        let step = "Enter on text that is an option's label";
        self.focus_field(step)?;
        self.retype(step, &typed)?;
        let tree = self.key(step, Key::Enter)?;
        self.commits(&first, format!("option:{first}"));
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    /// Free text stays text, so Enter fills in only the option highlighted before it: the
    /// first enabled one the app's matcher lists with `auto_highlight`, else none.
    fn free_text_that_spells_a_label(&mut self, typed: &str) -> Step {
        let step = "free text that spells an option's label";
        self.focus_field(step)?;
        let tree = self.retype(step, typed)?;
        let highlighted = self.highlighted(step, &tree)?;
        let expected = match self.p.auto_highlight {
            true => {
                let listing = self.listing(step, &tree)?;
                let listed: Vec<String> = listing.by_place.into_iter().map(|(_, n)| n).collect();
                self.first_enabled(&listed).cloned()
            }
            false => None,
        };
        let what = format!("{step}: the highlighted option");
        self.check(&what, expected, highlighted.clone())?;
        let step = match &highlighted {
            Some(_) => {
                "Enter on free text that spells an option's label fills in the highlighted one"
            }
            None => "Enter on free text that spells an option's label submits it as text",
        };
        let tree = self.key(step, Key::Enter)?;
        match highlighted {
            Some(name) => self.commits(&name, format!("option:{name}")),
            None => {
                self.submits_text(typed);
                self.commits(typed, format!("custom:{typed}"));
            }
        }
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn text_that_names_nothing(&mut self) -> Step {
        let no_match = self.p.no_match.clone();
        let step = "text no option contains";
        let tree = self.run.settle(step)?;
        let before = self.announcer(step, &tree)?;
        let tree = self.retype(step, &no_match)?;
        self.listed(step, &tree, &[])?;
        let messages = self.loads.into_iter();
        let said_by_a_message = messages
            .flat_map(|loads| [&loads.status_key, &loads.empty_key])
            .any(Option::is_some);
        let no_results = (!said_by_a_message).then_some("No results");
        self.said(step, &before, &tree, no_results)?;
        self.highlight(step, &tree, None)?;
        let step = "Enter on text no option contains";
        let tree = self.key(step, Key::Enter)?;
        if self.keeps_text() {
            if self.free() {
                self.submits_text(&no_match);
            }
            self.commits(&no_match, format!("custom:{no_match}"));
            self.open_state(step, &tree, false)?;
            return self.settled(step, &tree);
        }
        self.open_state("Enter with nothing to commit keeps the list", &tree, true)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        let tree = self.key("Escape puts the text back", Key::Escape)?;
        self.open_state("Escape puts the text back", &tree, false)?;
        self.settled("Escape puts the text back", &tree)
    }

    fn a_disabled_options_label(&mut self) -> Step {
        let disabled = self.p.options.iter().find(|option| !option.enabled);
        let Some(typed) = disabled.map(|option| option.name.to_lowercase()) else {
            return Ok(());
        };
        let step = "Enter on a disabled option's label";
        self.focus_field(step)?;
        self.retype(step, &typed)?;
        let tree = self.key(step, Key::Enter)?;
        if self.keeps_text() {
            if self.free() {
                self.submits_text(&typed);
            }
            self.commits(&typed, format!("custom:{typed}"));
            self.open_state(step, &tree, false)?;
            return self.settled(step, &tree);
        }
        self.open_state(&format!("{step} commits nothing"), &tree, true)?;
        let step = "Escape after a disabled option's label";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn free_text_submits(&mut self) -> Step {
        let Some(case) = self.p.free_text.clone() else {
            return Ok(());
        };
        let text = case.text.as_str();
        let step = "words typed into the emptied field";
        self.focus_field(step)?;
        self.empty_then_escape(step)?;
        let tree = self.type_text(step, text)?;
        self.open_state(step, &tree, true)?;
        self.listed(step, &tree, &case.listed)?;
        let shown = self.shown(step)?;
        self.check(
            &format!("{step}: what was typed"),
            text,
            shown.typed.as_str(),
        )?;
        self.value_is(step, &tree, &format!("custom:{text}"))?;

        let auto = self
            .first_enabled(&case.listed)
            .filter(|_| self.p.auto_highlight);
        let step = match auto {
            Some(_) => "Enter on words typed fills in the highlighted option",
            None => "Enter on words typed submits them once",
        };
        let tree = self.key(step, Key::Enter)?;
        match auto {
            Some(name) => self.commits(name, format!("option:{name}")),
            None => {
                let whole = format!("{}{}", shown.typed, shown.selected);
                self.submits_text(&whole);
                self.commits(&whole, format!("custom:{whole}"));
            }
        }
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        type Leave<S> = fn(&mut Checker<'_, S>, &str) -> Step<Value>;
        let ways: [(&str, bool, Leave<S>); 3] = [
            ("Escape", true, |c, step| c.key(step, Key::Escape)),
            ("Tab", false, |c, step| {
                let tree = c.key(step, Key::Tab)?;
                c.run.focused(step, &c.p.fixture.after_key, true)?;
                Ok(tree)
            }),
            ("the window losing focus", false, |c, step| {
                let tree = c.run.blur_window(step)?;
                c.run.rt.window_focus(true);
                c.open_state(step, &tree, false)?;
                c.run.settle(step)
            }),
        ];
        for (way, drops_the_completion, leave) in ways {
            let step = format!("words typed, then {way}, keep their spaces");
            self.focus_field(&step)?;
            self.retype(&step, text)?;
            let shown = self.shown(&step)?;
            let tree = leave(self, &step)?;
            let kept = match drops_the_completion {
                true => shown.typed,
                false => format!("{}{}", shown.typed, shown.selected),
            };
            self.commits(&kept, format!("custom:{kept}"));
            self.open_state(&step, &tree, false)?;
            self.settled(&step, &tree)?;
        }

        self.focus_field("Escape left the words")?;
        self.retype("Escape left the words", text)?;
        self.key("Escape left the words", Key::Escape)?;
        self.commits(text, format!("custom:{text}"));
        let step = "Enter on the closed field submits the words once";
        let tree = self.key(step, Key::Enter)?;
        self.submits_text(text);
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        let step = "a list reopened on the words lists what they match";
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.open_state(step, &tree, true)?;
        self.listed(step, &tree, &case.listed)?;
        self.highlight(step, &tree, None)?;
        let step = "Enter in the reopened list submits the words once";
        let tree = self.key(step, Key::Enter)?;
        self.submits_text(text);
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &self.p.fixture.field_key, true)
    }

    fn every_close_settles_the_text(&mut self) -> Step {
        type Leave<S> = fn(&mut Checker<'_, S>, &str) -> Step<Value>;
        let mut ways: Vec<(&str, Leave<S>)> = vec![
            ("Escape", |c, step| c.key(step, Key::Escape)),
            ("Alt+Up", |c, step| c.run.key(step, Key::Up, ALT)),
            ("Tab", |c, step| {
                let tree = c.key(step, Key::Tab)?;
                c.run.focused(step, &c.p.fixture.after_key, true)?;
                Ok(tree)
            }),
            ("Shift+Tab", |c, step| {
                let tree = c.run.key(step, Key::Tab, SHIFT)?;
                c.run.focused(step, &c.p.fixture.before_key, true)?;
                Ok(tree)
            }),
            ("focus moving away", |c, step| {
                c.run.focus(step, &c.p.fixture.before_key)
            }),
            ("a press outside", |c, step| {
                let outside = c.p.fixture.outside_key.clone();
                let tree = c.run.settle(step)?;
                let presses = c.run.presses(step, &tree, &outside)?;
                let tree = c.press_then_park_pointer(step, &outside)?;
                let now = c.run.presses(step, &tree, &outside)?;
                c.check(&format!("{step}: the press went through"), presses + 1, now)?;
                Ok(tree)
            }),
            ("the window losing focus", |c, step| {
                let tree = c.run.blur_window(step)?;
                c.open_state(step, &tree, false)?;
                c.run.rt.window_focus(true);
                let tree = c.run.settle(step)?;
                c.open_state("the window gaining focus opens nothing", &tree, false)?;
                Ok(tree)
            }),
        ];
        if self.p.fixture.trigger_key.is_some() {
            ways.push(("the trigger", |c, step| {
                let trigger = c.p.fixture.trigger_key.clone().unwrap_or_default();
                c.press_then_park_pointer(step, &trigger)
            }));
        }
        let no_match = self.p.no_match.clone();
        for (way, leave) in ways {
            let step = format!("typed text, then {way}");
            self.focus_field(&step)?;
            self.key(&step, Key::End)?;
            let tree = self.type_text(&step, &no_match)?;
            self.open_state(&step, &tree, true)?;
            let typed = format!("{}{no_match}", self.committed);
            let tree = leave(self, &step)?;
            if self.keeps_text() {
                self.commits(&typed, format!("custom:{typed}"));
            }
            self.open_state(&step, &tree, false)?;
            self.settled(&step, &tree)?;
            let tree = self.run.settle(&format!("{step}: afterwards"))?;
            self.open_state(&format!("{step}: nothing reopens"), &tree, false)?;
            self.settled(&format!("{step}: settled once"), &tree)?;
        }

        let step = "an edit as the window loses focus";
        self.focus_field(step)?;
        self.key(step, Key::End)?;
        let stray: String = no_match.chars().take(1).collect();
        self.run.rt.key(KeyEvent {
            key: Key::Text(stray.clone()),
            mods: PLAIN,
        });
        self.run.rt.window_focus(false);
        for frame in 0..6 {
            self.run.rt.frame(FRAME);
            let tree = self.run.rt.accessibility_json();
            self.open_state(&format!("{step}: frame {frame}"), &tree, false)?;
        }
        self.run.rt.window_focus(true);
        let tree = self.run.settle(step)?;
        if self.keeps_text() {
            let typed = format!("{}{stray}", self.committed);
            self.commits(&typed, format!("custom:{typed}"));
        }
        self.open_state(&format!("{step} opens nothing"), &tree, false)?;
        self.settled(step, &tree)
    }

    fn emptied_text_clears_the_value(&mut self) -> Step {
        let first = self.enabled()[0].to_owned();
        let step = "a value to empty";
        self.focus_field(step)?;
        if self.free() {
            self.empty_then_escape(&format!("{step}: empty the field to list every option"))?;
        }
        self.key(step, Key::Down)?;
        let tree = self.key(step, Key::Enter)?;
        if self.committed != first {
            self.commits(&first, format!("option:{first}"));
        }
        self.settled(step, &tree)?;
        let step = match self.free() {
            true => "emptied free text, then Escape, is no value",
            false => "emptied text, then Escape, keeps the value",
        };
        self.empty_then_escape(step)?;
        let step = "emptied text, then Tab, clears the value";
        self.key(step, Key::Command('a'))?;
        self.key(step, Key::Backspace)?;
        let tree = self.key(step, Key::Tab)?;
        self.commits("", "empty".to_owned());
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &self.p.fixture.after_key, true)
    }

    fn composition(&mut self) -> Step {
        let first = self.enabled()[0].to_owned();
        let step = "an arrow while composing";
        self.focus_field(step)?;
        if self.free() {
            self.empty_then_escape(&format!("{step}: empty the field to list every option"))?;
        }
        let tree = self.key(step, Key::Down)?;
        self.highlight("Down before composing", &tree, Some(&first))?;
        self.ime(Ime::Preedit("か".into(), None, Vec::new()));
        let tree = self.key(step, Key::Down)?;
        self.highlight(step, &tree, Some(&first))?;
        let tree = self.key("Enter while composing", Key::Enter)?;
        self.open_state("Enter while composing commits nothing", &tree, true)?;
        self.ime(Ime::Preedit(String::new(), None, Vec::new()));
        let tree = self.key("Escape after composing", Key::Escape)?;
        self.open_state("Escape after composing", &tree, false)?;
        self.settled("composing changed nothing", &tree)?;

        let step = "a composition that a blur commits";
        let tree = self.run.settle(step)?;
        let before = self.announcer(step, &tree)?;
        self.key(step, Key::End)?;
        self.ime(Ime::Preedit("さ".into(), None, Vec::new()));
        let before_key = self.p.fixture.before_key.clone();
        self.run.rt.update(move |_, tx| tx.focus(before_key, true));
        for frame in 0..6 {
            self.run.rt.frame(FRAME);
            let tree = self.run.rt.accessibility_json();
            self.open_state(&format!("{step}: frame {frame}"), &tree, false)?;
        }
        let tree = self.run.settle(step)?;
        self.said(&format!("{step} announces nothing"), &before, &tree, None)?;
        if self.keeps_text() {
            let text = format!("{}さ", self.committed);
            self.commits(&text, format!("custom:{text}"));
        }
        self.settled(step, &tree)
    }

    fn ime(&mut self, event: Ime) {
        self.run.rt.ime(event);
        self.run.rt.frame(FRAME);
    }

    fn inline_completion(&mut self) -> Step {
        let Some(case) = self.p.inline.clone() else {
            return Ok(());
        };
        let step = "an insertion at the end is completed";
        self.focus_field(step)?;
        let tree = self.retype(step, &case.typed)?;
        let completed = Shown::completing(&case.typed, &case.shown);
        let shown = self.shown(step)?;
        self.check(step, completed, shown)?;
        if self.free() {
            let step = "a completion only shown is no part of the free text's value";
            self.value_is(step, &tree, &format!("custom:{}", case.typed))?;
        }

        let step = "a character typed over the completion";
        let tree = self.type_text(step, &case.next)?;
        let typed = format!("{}{}", case.typed, case.next);
        let completed = Shown::completing(&typed, &case.next_shown);
        let shown = self.shown(step)?;
        self.check(step, completed, shown)?;
        if !self.p.auto_highlight {
            self.highlight("completing highlights nothing", &tree, None)?;
        }

        let step = "Backspace takes the completion and nothing comes back";
        self.key(step, Key::Backspace)?;
        let shown = self.shown(step)?;
        self.check(step, Shown::nothing_selected(&typed), shown)?;

        let step = "Right accepts a completion";
        self.retype(step, &case.typed)?;
        let tree = self.key(step, Key::Right)?;
        let shown = self.shown(step)?;
        self.check(step, Shown::nothing_selected(&case.shown), shown)?;
        self.open_state(step, &tree, true)?;
        if self.free() {
            let step = "an accepted completion is part of the free text's value";
            self.value_is(step, &tree, &format!("custom:{}", case.shown))?;
        }

        let step = "Escape drops a completion and closes in one press";
        self.retype(step, &case.typed)?;
        let tree = self.key(step, Key::Escape)?;
        if self.keeps_text() {
            self.commits(&case.typed, format!("custom:{}", case.typed));
        }
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn shown(&mut self, step: &str) -> Step<Shown> {
        let (text, range) = self.field_element(step)?;
        Ok(match range {
            Some([from, to]) if from != to => Shown {
                typed: text[..from].to_owned(),
                selected: text[from..to].to_owned(),
            },
            _ => Shown::nothing_selected(&text),
        })
    }

    fn caret_at_end(&mut self, step: &str) -> Step<bool> {
        let (text, range) = self.field_element(step)?;
        Ok(range == Some([text.len(), text.len()]))
    }

    fn field_element(&mut self, step: &str) -> Step<(String, Option<[usize; 2]>)> {
        let key = self.p.fixture.field_key.as_str();
        let elements = self.run.rt.elements().into_iter();
        let mut fields: Vec<_> = elements
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .collect();
        self.check(&format!("{step}: one field element"), 1, fields.len())?;
        let field = fields.remove(0);
        Ok((field.text.unwrap_or_default(), field.edit_range))
    }

    fn in_the_lists_view(&mut self, step: &str, key: &str) -> Step<bool> {
        let rect = |c: &mut Self, key: &str| -> Step<[f32; 4]> {
            let elements = c.run.rt.elements().into_iter();
            let rects: Vec<[f32; 4]> = elements
                .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
                .map(|e| e.rect)
                .collect();
            c.check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
            Ok(rects[0])
        };
        let list_key = self.p.fixture.list_key.clone();
        let (list, option) = (rect(self, &list_key)?, rect(self, key)?);
        Ok(option[1] >= list[1] - 0.5 && option[1] + option[3] <= list[1] + list[3] + 0.5)
    }

    fn option_key(&mut self, step: &str, tree: &Value, name: &str) -> Step<String> {
        let options = all(tree, |n| n["role"] == OPTION && n["name"] == name);
        self.check(&format!("{step}: options named {name}"), 1, options.len())?;
        Ok(options[0]["key"].as_str().unwrap_or_default().to_owned())
    }

    fn highlighted_key(&mut self, step: &str, tree: &Value) -> Step<String> {
        let field = self.run.keyed(step, tree, &self.p.fixture.field_key)?;
        Ok(field["activeDescendant"]
            .as_str()
            .unwrap_or_default()
            .to_owned())
    }

    fn a_distant_option(&mut self) -> Step {
        if !self.p.virtual_rows {
            return Ok(());
        }
        let enabled = self.enabled();
        let (first, last) = (enabled[0].to_owned(), enabled[enabled.len() - 1].to_owned());
        let size = self.p.options.len();
        let place = self.p.options.iter().position(|o| o.name == last);
        self.focus_field("focus the field of a virtual list")?;
        if self.free() {
            self.empty_then_escape("empty the free text to list every option")?;
        }
        let step = "Up opens a virtual list on its last option";
        let tree = self.key(step, Key::Up)?;
        self.highlight(step, &tree, Some(&last))?;
        let key = self.highlighted_key(step, &tree)?;
        let option = self.run.keyed(step, &tree, &key)?;
        let read_place = option["position"].as_u64().map(|p| p as usize - 1);
        self.check(&format!("{step}: its place"), place, read_place)?;
        let list = self.run.keyed(step, &tree, &self.p.fixture.list_key)?;
        let built = all(list, |n| n["role"] == OPTION).len();
        self.check(
            &format!("{step}: only some options are built"),
            true,
            built < size,
        )?;

        let revealed = self.in_the_lists_view(step, &key)?;
        self.check(&format!("{step}: the move revealed it"), true, revealed)?;

        let step = "the wheel scrolls the list away from the highlight";
        let (x, y) = self.run.point(step, &self.p.fixture.list_key)?;
        for _ in 0..20 {
            self.run.rt.wheel(x, y, 400.0);
            for _ in 0..4 {
                self.run.rt.frame(FRAME);
            }
        }
        let tree = self.run.settle(step)?;
        self.highlight(step, &tree, Some(&last))?;
        let away = !self.in_the_lists_view(step, &key)?;
        self.check(&format!("{step}: the highlight is out of view"), true, away)?;
        self.run.focused(step, &self.p.fixture.field_key, true)?;
        let step = "Down wraps a virtual list to its first option";
        let tree = self.key(step, Key::Down)?;
        self.highlight(step, &tree, Some(&first))?;
        let key = self.highlighted_key(step, &tree)?;
        let revealed = self.in_the_lists_view(step, &key)?;
        self.check(&format!("{step}: the move revealed it"), true, revealed)?;
        let tree = self.key("Escape closes the virtual list", Key::Escape)?;
        self.settled("Escape closes the virtual list", &tree)
    }

    fn parts(&mut self) -> Step {
        let f = self.p.fixture.clone();
        if let Some(trigger) = &f.trigger_key {
            let step = "the trigger opens the list";
            self.run.focus(step, &f.before_key)?;
            let tree = self.press_then_park_pointer(step, trigger)?;
            self.open_state(step, &tree, true)?;
            self.highlight(step, &tree, None)?;
            self.run.focused(
                &format!("{step} and focuses the field"),
                &f.field_key,
                false,
            )?;
            let step = "the trigger closes the list";
            let tree = self.press_then_park_pointer(step, trigger)?;
            self.open_state(step, &tree, false)?;
            self.settled(step, &tree)?;
        }
        let step = "an assistive expand opens the list";
        self.run.focus(step, &f.before_key)?;
        let accepted = self
            .run
            .rt
            .accessibility_action(&f.field_key, Ak::Expand, None);
        self.check(&format!("{step}: the combobox takes it"), true, accepted)?;
        self.run.rt.frame(FRAME);
        let tree = self.run.settle(step)?;
        self.open_state(step, &tree, true)?;
        self.run.focused(
            &format!("{step} and focuses the field"),
            &f.field_key,
            false,
        )?;
        let step = "an assistive collapse closes the list";
        let accepted = self
            .run
            .rt
            .accessibility_action(&f.field_key, Ak::Collapse, None);
        self.check(&format!("{step}: the combobox takes it"), true, accepted)?;
        self.run.rt.frame(FRAME);
        let tree = self.run.settle(step)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        let Some(clear) = &f.clear_key else {
            return Ok(());
        };
        let step = "the clear button empties text and value";
        let tree = self.press_then_park_pointer(step, clear)?;
        match &mut self.expected_values {
            Some(values) if !values.is_empty() => {
                values.clear();
                self.log_values();
            }
            Some(_) => {}
            None if !self.committed.is_empty() => self.commits("", "empty".to_owned()),
            None => {}
        }
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        let focused = self.run.rt.elements().into_iter().find(|e| e.focused);
        let on_field = focused.and_then(|e| e.key) == Some(f.field_key.clone());
        self.check(&format!("{step}: focus stays in the field"), true, on_field)
    }

    fn presses_that_move_no_focus(&mut self) -> Step {
        let f = self.p.fixture.clone();
        let step = "Alt+Down opens the list";
        self.focus_field(step)?;
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.open_state(step, &tree, true)?;
        let field = self.run.keyed(step, &tree, &f.field_key)?;
        let (popup, controls) = (
            field["hasPopup"].as_str().unwrap_or_default().to_owned(),
            super::named(field, "controls"),
        );
        let completes = field["autoComplete"].as_str().map(str::to_owned);
        self.check(&format!("{step}: the field's hasPopup"), "listbox", &popup)?;
        let expected = match self.p.inline {
            Some(_) => "both",
            None => "list",
        };
        self.check(
            &format!("{step}: the field's autoComplete"),
            Some(expected.to_owned()),
            completes,
        )?;
        self.check(
            &format!("{step}: the field controls the open list"),
            vec![f.list_key.clone()],
            controls,
        )?;

        let step = "a press that moves no focus";
        let presses = self.run.presses(step, &tree, &f.keeps_focus_key)?;
        let tree = self.run.click(step, &f.keeps_focus_key)?;
        let now = self.run.presses(step, &tree, &f.keeps_focus_key)?;
        self.check(&format!("{step}: the press went through"), presses + 1, now)?;
        self.open_state(&format!("{step} closes the list"), &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &f.field_key, false)?;

        let step = "a press on the field's text";
        let tree = self.press_then_park_pointer(step, &f.field_key)?;
        self.open_state(&format!("{step} opens the list"), &tree, true)?;
        self.run.focused(step, &f.field_key, false)?;
        let tree = self.key("Escape after the press on the text", Key::Escape)?;
        self.open_state("Escape after the press on the text", &tree, false)
    }

    fn escape_on_the_closed_field(&mut self) -> Step {
        let f = self.p.fixture.clone();
        let step = "Escape on the closed field";
        self.focus_field(step)?;
        let tree = self.key(step, Key::Escape)?;
        let Some(dialog) = &f.dialog else {
            let focused = self.run.rt.elements().into_iter().any(|e| e.focused);
            return self.check(
                &format!("{step}: on the page the field blurs"),
                false,
                focused,
            );
        };
        self.dialog_is_open(&format!("{step} closes its dialog"), &tree, false)?;
        self.run.focused(step, &dialog.trigger_key, false)
    }
}

impl<S: 'static> Checker<'_, S> {
    fn a_fixture_for_multiple_values(&mut self) -> Step {
        let Some(m) = self.p.multiple.clone() else {
            return Ok(());
        };
        let enabled = self.enabled().len();
        let addable = (self.enabled().into_iter())
            .filter(|name| !m.values.iter().any(|value| value == name))
            .count();
        let named = (m.values.iter()).all(|value| self.p.options.iter().any(|o| &o.name == value));
        let max_fits = (m.max).is_none_or(|max| max >= 3 && max > m.values.len() && max < enabled);
        let holds = [
            (
                "takes its values from the list only",
                !self.p.allow_custom_value,
            ),
            ("builds every option", !self.p.virtual_rows),
            ("loads no options", self.loads.is_none()),
            ("starts with values its options hold", named),
            (
                "has enabled options to add for three chips",
                m.values.len() + addable >= 3,
            ),
            (
                "has a maximum of three or more, above its values, below its enabled options",
                max_fits,
            ),
            (
                "has Left or Right toward its chips",
                matches!(m.toward_chips, Key::Left | Key::Right),
            ),
        ];
        for (what, holds) in holds {
            self.check(&format!("fixture: a multiple combobox {what}"), true, holds)?;
        }
        Ok(())
    }

    fn a_fixture_for_free_text(&mut self) -> Step {
        let Some(case) = self.p.free_text.clone() else {
            return Ok(());
        };
        let holds = [
            ("takes one value", self.p.multiple.is_none()),
            ("loads no options", self.loads.is_none()),
            (
                "types words that end with a space",
                case.text.ends_with(' ') && !case.text.trim().is_empty(),
            ),
        ];
        for (what, holds) in holds {
            self.check(
                &format!("fixture: a free-text combobox {what}"),
                true,
                holds,
            )?;
        }
        Ok(())
    }

    fn held(&self) -> Vec<String> {
        self.expected_values.clone().unwrap_or_default()
    }

    fn holds(&self, name: &str) -> bool {
        (self.expected_values.iter().flatten()).any(|value| value == name)
    }

    fn blocked(&self, name: &str) -> bool {
        let (Some(m), Some(values)) = (&self.p.multiple, &self.expected_values) else {
            return false;
        };
        m.max.is_some_and(|max| values.len() >= max) && !self.holds(name)
    }

    fn reads_disabled(&self, name: &str) -> bool {
        let option = self.p.options.iter().find(|o| o.name == name);
        !option.is_some_and(|o| o.enabled) || self.blocked(name)
    }

    fn log_values(&mut self) {
        self.log.push(format!("values:{}", self.held().join(", ")));
    }

    fn toggle(&mut self, name: &str) {
        let blocked = self.blocked(name);
        let Some(values) = &mut self.expected_values else {
            return;
        };
        match values.iter().position(|value| value == name) {
            Some(at) => drop(values.remove(at)),
            None if blocked => return,
            None => values.push(name.to_owned()),
        }
        self.log_values();
    }

    fn remove(&mut self, name: &str) {
        if let Some(values) = &mut self.expected_values {
            values.retain(|value| value != name);
        }
        self.log_values();
    }

    fn arrows(&self) -> (Key, Key) {
        let toward = (self.p.multiple.as_ref()).map_or(Key::Left, |m| m.toward_chips.clone());
        let away = match toward {
            Key::Left => Key::Right,
            _ => Key::Left,
        };
        (toward, away)
    }

    fn chips(&mut self, step: &str, tree: &Value) -> Step {
        let (Some(m), Some(values)) = (self.p.multiple.clone(), self.expected_values.clone())
        else {
            return Ok(());
        };
        let toolbars = all(tree, |n| n["key"] == m.chips_key.as_str());
        if values.is_empty() {
            let step = format!("{step}: with no value no toolbar reads");
            return self.check(&step, 0, toolbars.len());
        }
        let step_one = format!("{step}: one toolbar keyed {}", m.chips_key);
        self.check(&step_one, 1, toolbars.len())?;
        let toolbar = toolbars[0];
        let role = toolbar["role"].as_str().unwrap_or_default();
        self.check(&format!("{step}: the chips' role"), TOOLBAR, role)?;
        let name = toolbar["name"].as_str().unwrap_or_default();
        let expected = self.p.fixture.name.as_str();
        self.check(&format!("{step}: the chips' name"), expected, name)?;
        let chips = all(toolbar, |n| n["role"] == GROUP);
        let names: Vec<&str> = (chips.iter())
            .map(|chip| chip["name"].as_str().unwrap_or_default())
            .collect();
        let expected: Vec<&str> = values.iter().map(String::as_str).collect();
        self.check(&format!("{step}: the chips, in order"), expected, names)?;
        for (chip, value) in chips.iter().zip(&values) {
            let buttons: Vec<String> = (all(chip, |n| n["role"] == BUTTON).into_iter())
                .map(|button| button["name"].as_str().unwrap_or_default().to_owned())
                .collect();
            let step_button = format!("{step}: {value}'s chip holds its remove button");
            self.check(&step_button, vec![(m.remove_name)(value)], buttons)?;
            let disabled = states(chip).contains(&"disabled");
            self.check(
                &format!("{step}: {value}'s chip is enabled"),
                false,
                disabled,
            )?;
        }
        Ok(())
    }

    fn chip_part(&mut self, step: &str, tree: &Value, value: &str, part: ChipPart) -> Step<String> {
        let chips_key = (self.p.multiple.as_ref()).map_or("", |m| m.chips_key.as_str());
        let toolbar = self.run.keyed(step, tree, chips_key)?;
        let chips = all(toolbar, |n| n["role"] == GROUP && n["name"] == value);
        self.check(&format!("{step}: chips named {value}"), 1, chips.len())?;
        let part = match part {
            ChipPart::Chip => chips[0],
            ChipPart::RemoveButton => {
                let buttons = all(chips[0], |n| n["role"] == BUTTON);
                let step = format!("{step}: buttons in {value}'s chip");
                self.check(&step, 1, buttons.len())?;
                buttons[0]
            }
        };
        Ok(part["key"].as_str().unwrap_or_default().to_owned())
    }

    fn focused_ignoring_ring(&mut self, step: &str, key: &str) -> Step {
        let focused: Vec<Option<String>> = (self.run.rt.elements().into_iter())
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect();
        self.check(
            &format!("{step}: focus"),
            vec![Some(key.to_owned())],
            focused,
        )
    }

    fn add_values_until_chips_read(&mut self, step: &str, count: usize) -> Step {
        let addable: Vec<String> = (self.enabled().into_iter())
            .filter(|name| !self.holds(name))
            .map(str::to_owned)
            .collect();
        let missing = count.saturating_sub(self.held().len());
        if missing == 0 {
            return Ok(());
        }
        for name in addable.into_iter().take(missing) {
            let step = format!("{step}: {name}");
            self.retype(&step, &name.to_lowercase())?;
            let tree = self.key(&step, Key::Enter)?;
            self.toggle(&name);
            self.open_state(&step, &tree, true)?;
            self.settled(&step, &tree)?;
        }
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn toggle_by_enter(&mut self) -> Step {
        let enabled: Vec<String> = self.enabled().into_iter().map(str::to_owned).collect();
        let second = enabled[1].clone();
        let field = self.p.fixture.field_key.clone();
        self.focus_field("toggle by Enter")?;
        self.key("Down opens", Key::Down)?;
        self.key("Down to the second option", Key::Down)?;
        for round in ["toggles", "toggles back"] {
            let step = format!("Enter {round} {second}");
            let tree = self.run.settle(&step)?;
            let before = self.announcer(&step, &tree)?;
            let tree = self.key(&step, Key::Enter)?;
            self.toggle(&second);
            self.open_state(&step, &tree, true)?;
            self.highlight(&step, &tree, Some(&second))?;
            self.settled(&step, &tree)?;
            self.said(&step, &before, &tree, None)?;
            self.run.focused(&step, &field, true)?;
        }

        let case = self.p.filtering[0].clone();
        let listed: Vec<&String> = (case.listed.iter())
            .filter(|name| enabled.contains(name))
            .collect();
        let landed = listed[usize::from(self.p.auto_highlight)].clone();
        let names = self.names();
        let step = "Escape before typing";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        let step = format!("Enter toggles {landed} after typing {:?}", case.text);
        self.retype(&step, &case.text)?;
        self.key(&step, Key::Down)?;
        let tree = self.key(&step, Key::Enter)?;
        self.toggle(&landed);
        self.open_state(&step, &tree, true)?;
        self.listed(&format!("{step}: the emptied text"), &tree, &names)?;
        self.highlight(&step, &tree, Some(&landed))?;
        self.settled(&step, &tree)?;
        let step = "Escape after Enter toggled";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn toggle_by_press(&mut self) -> Step {
        let enabled: Vec<String> = self.enabled().into_iter().map(str::to_owned).collect();
        let field = self.p.fixture.field_key.clone();
        let step = "Alt+Down before the presses";
        self.focus_field(step)?;
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.highlight(step, &tree, None)?;
        let target = enabled[2].clone();
        for round in ["toggles", "toggles back"] {
            let step = format!("a press {round} {target}");
            let tree = self.run.settle(&step)?;
            let before = self.announcer(&step, &tree)?;
            let key = self.option_key(&step, &tree, &target)?;
            let tree = self.press_then_park_pointer(&step, &key)?;
            self.toggle(&target);
            self.open_state(&step, &tree, true)?;
            self.highlight(&step, &tree, Some(&target))?;
            self.settled(&step, &tree)?;
            self.said(&step, &before, &tree, None)?;
            self.run.focused(&step, &field, false)?;
        }
        let disabled = self.p.options.iter().find(|option| !option.enabled);
        if let Some(disabled) = disabled.map(|option| option.name.clone()) {
            let step = format!("a press on {disabled}, a disabled option");
            let tree = self.run.settle(&step)?;
            let key = self.option_key(&step, &tree, &disabled)?;
            let tree = self.press_then_park_pointer(&step, &key)?;
            self.open_state(&step, &tree, true)?;
            self.highlight(&step, &tree, Some(&target))?;
            self.settled(&step, &tree)?;
        }
        let other = enabled[0].clone();
        for round in ["toggles", "toggles back"] {
            let step = format!("an assistive click {round} {other}");
            let tree = self.run.settle(&step)?;
            let key = self.option_key(&step, &tree, &other)?;
            let accepted = self.run.rt.accessibility_action(&key, Ak::Click, None);
            self.check(&format!("{step}: the option takes it"), true, accepted)?;
            self.run.rt.frame(FRAME);
            let tree = self.run.settle(&step)?;
            self.toggle(&other);
            self.open_state(&step, &tree, true)?;
            self.highlight(&format!("{step}: as it was"), &tree, Some(&target))?;
            self.settled(&step, &tree)?;
            self.focused_ignoring_ring(&step, &field)?;
        }
        let step = "Escape after the presses toggled";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn toggle_by_label(&mut self) -> Step {
        let first = self.enabled()[0].to_owned();
        let step = "Enter on text that is an option's label";
        self.focus_field(step)?;
        let tree = self.retype(step, &format!(" {} ", first.to_lowercase()))?;
        let auto = self.p.auto_highlight.then_some(first.as_str());
        self.highlight(&format!("{step}: typing"), &tree, auto)?;
        let tree = self.key(step, Key::Enter)?;
        self.toggle(&first);
        self.open_state(step, &tree, true)?;
        self.highlight(&format!("{step}: as it was"), &tree, auto)?;
        self.settled(step, &tree)?;
        let step = "Escape after the label's toggle";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn emptied_text_keeps_the_values(&mut self) -> Step {
        let step = "emptied text, then Tab, keeps the values";
        self.focus_field(step)?;
        let no_match = self.p.no_match.clone();
        self.type_text(step, &no_match)?;
        self.key(step, Key::Command('a'))?;
        self.key(step, Key::Backspace)?;
        let tree = self.key(step, Key::Tab)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        self.run.focused(step, &self.p.fixture.after_key, true)
    }

    fn chips_by_keys(&mut self) -> Step {
        self.focus_field("chips by keys")?;
        self.add_values_until_chips_read("values for three chips", 3)?;
        let (toward, away) = self.arrows();
        let field = self.p.fixture.field_key.clone();
        let values = self.held();
        let last = values.len() - 1;
        for at in (0..=last).rev() {
            let step = format!("the arrow toward the chips reaches {}", values[at]);
            let tree = self.run.key(&step, toward.clone(), PLAIN)?;
            let chip = self.chip_part(&step, &tree, &values[at], ChipPart::Chip)?;
            self.run.focused(&step, &chip, true)?;
            self.open_state(&step, &tree, false)?;
            self.settled(&step, &tree)?;
        }
        let step = "the arrow toward the chips stops at the first";
        let tree = self.run.key(step, toward.clone(), PLAIN)?;
        let chip = self.chip_part(step, &tree, &values[0], ChipPart::Chip)?;
        self.run.focused(step, &chip, true)?;
        self.open_state(step, &tree, false)?;
        for value in &values[1..] {
            let step = format!("the other arrow reaches {value}");
            let tree = self.run.key(&step, away.clone(), PLAIN)?;
            let chip = self.chip_part(&step, &tree, value, ChipPart::Chip)?;
            self.run.focused(&step, &chip, true)?;
            self.open_state(&step, &tree, false)?;
        }
        let step = "the other arrow from the last chip goes back to the field";
        let tree = self.run.key(step, away.clone(), PLAIN)?;
        self.run.focused(step, &field, true)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        let step = "the arrow toward the chips from the open list";
        self.run.key(step, Key::Down, ALT)?;
        let tree = self.run.key(step, toward.clone(), PLAIN)?;
        let chip = self.chip_part(step, &tree, &values[last], ChipPart::Chip)?;
        self.run.focused(step, &chip, true)?;
        self.open_state(&format!("{step}: focus on a chip"), &tree, true)?;
        let step = "Enter on a chip";
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.run.focused(step, &chip, true)?;
        self.open_state(step, &tree, true)?;
        self.settled(step, &tree)?;
        let step = "Escape on a chip goes back to the field";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.run.focused(step, &field, true)?;
        self.open_state(step, &tree, true)?;
        let step = "Escape in the field closes the list";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;

        for _ in 1..=last {
            self.run
                .key("toward the second chip", toward.clone(), PLAIN)?;
        }
        let (first, second) = (values[0].clone(), values[1].clone());
        let step = format!("Backspace on {second}'s chip");
        let chip = self.remove_by_key(&step, Key::Backspace, &second, Some(&first))?;
        let step = format!("the release of Backspace on {second}'s chip");
        let tree = self.run.key_up(&step, Key::Backspace, PLAIN)?;
        self.run.focused(&step, &chip, true)?;
        self.open_state(&step, &tree, false)?;
        self.settled(&step, &tree)?;
        let after = self.held()[1].clone();
        let step = format!("Delete on {first}'s chip, the first");
        self.remove_by_key(&step, Key::Delete, &first, Some(&after))?;
        while let Some(on) = self.held().first().cloned() {
            let next = self.held().get(1).cloned();
            let step = format!("Backspace on {on}'s chip, the first");
            self.remove_by_key(&step, Key::Backspace, &on, next.as_deref())?;
        }
        Ok(())
    }

    fn remove_by_key(
        &mut self,
        step: &str,
        key: Key,
        value: &str,
        focus_chip_else_field: Option<&str>,
    ) -> Step<String> {
        let tree = self.run.settle(step)?;
        let before = self.announcer(step, &tree)?;
        let tree = self.run.key(step, key, PLAIN)?;
        self.remove(value);
        let focus = match focus_chip_else_field {
            Some(chip) => self.chip_part(step, &tree, chip, ChipPart::Chip)?,
            None => self.p.fixture.field_key.clone(),
        };
        self.run.focused(step, &focus, true)?;
        self.said(step, &before, &tree, Some(&format!("{value} removed")))?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)?;
        Ok(focus)
    }

    fn backspace_in_the_empty_field(&mut self) -> Step {
        let field = self.p.fixture.field_key.clone();
        self.focus_field("Backspace in the empty field")?;
        self.add_values_until_chips_read("values for Backspace in the field", 2)?;
        let last = self.held().last().cloned().unwrap_or_default();
        let step = format!("Backspace in the empty field removes {last}");
        let tree = self.run.settle(&step)?;
        let before = self.announcer(&step, &tree)?;
        let tree = self.key(&step, Key::Backspace)?;
        self.remove(&last);
        self.said(&step, &before, &tree, Some(&format!("{last} removed")))?;
        self.run.focused(&step, &field, true)?;
        self.open_state(&step, &tree, false)?;
        self.settled(&step, &tree)?;

        let step = "Backspace with text in the field";
        let no_match = self.p.no_match.clone();
        self.type_text(step, &no_match)?;
        let tree = self.key(step, Key::Backspace)?;
        let text = self.text(step, &tree)?;
        let kept = and_its_last_char(&no_match).0.to_owned();
        self.check(&format!("{step} deletes a character"), kept, text)?;
        self.open_state(step, &tree, true)?;
        self.empty_then_escape("empty the field and close after Backspace")
    }

    fn remove_buttons(&mut self) -> Step {
        let field = self.p.fixture.field_key.clone();
        self.focus_field("remove buttons")?;
        self.add_values_until_chips_read("values for the remove buttons", 3)?;
        let name = self.held()[1].clone();
        let step = format!("a press on {name}'s remove button");
        self.press_remove(&step, &name)?;
        self.run.focused(&step, &field, false)?;

        let (toward, _) = self.arrows();
        let step = "the arrow toward the chips before a press";
        let tree = self.run.key(step, toward, PLAIN)?;
        let last = self.held().last().cloned().unwrap_or_default();
        let chip = self.chip_part(step, &tree, &last, ChipPart::Chip)?;
        self.run.focused(step, &chip, true)?;
        let name = self.held()[0].clone();
        let step = format!("a press on {name}'s remove button from {last}'s chip");
        self.press_remove(&step, &name)?;
        self.run.focused(&step, &field, false)?;

        let name = self.held()[0].clone();
        let step = format!("an assistive click on {name}'s remove button");
        let tree = self.run.settle(&step)?;
        let before = self.announcer(&step, &tree)?;
        let key = self.chip_part(&step, &tree, &name, ChipPart::RemoveButton)?;
        let accepted = self.run.rt.accessibility_action(&key, Ak::Click, None);
        self.check(&format!("{step}: the button takes it"), true, accepted)?;
        self.run.rt.frame(FRAME);
        let tree = self.run.settle(&step)?;
        self.remove(&name);
        self.said(&step, &before, &tree, Some(&format!("{name} removed")))?;
        self.focused_ignoring_ring(&step, &field)?;
        self.open_state(&step, &tree, false)?;
        self.settled(&step, &tree)
    }

    fn press_remove(&mut self, step: &str, name: &str) -> Step {
        let tree = self.run.settle(step)?;
        let before = self.announcer(step, &tree)?;
        let key = self.chip_part(step, &tree, name, ChipPart::RemoveButton)?;
        let tree = self.press_then_park_pointer(step, &key)?;
        self.remove(name);
        self.said(step, &before, &tree, Some(&format!("{name} removed")))?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }

    fn the_maximum(&mut self) -> Step {
        let Some(max) = self.p.multiple.as_ref().and_then(|m| m.max) else {
            return Ok(());
        };
        self.focus_field("the maximum")?;
        self.add_values_until_chips_read("values up to the maximum", max)?;
        let blocked = (self.enabled().into_iter())
            .find(|name| self.blocked(name))
            .map(str::to_owned);
        let step = "fixture: an enabled option the maximum blocks";
        self.check(step, true, blocked.is_some())?;
        let blocked = blocked.unwrap_or_default();

        let step = "Alt+Down at the maximum";
        let tree = self.run.key(step, Key::Down, ALT)?;
        self.open_state(step, &tree, true)?;
        let step = format!("a press on {blocked}, which the maximum blocks");
        let key = self.option_key(&step, &tree, &blocked)?;
        let tree = self.press_then_park_pointer(&step, &key)?;
        self.open_state(&step, &tree, true)?;
        self.highlight(
            &format!("{step}: the pointer reaches it"),
            &tree,
            Some(&blocked),
        )?;
        self.settled(&step, &tree)?;

        let step = format!("the arrows reach {blocked}, which the maximum blocks");
        self.key(&step, Key::Escape)?;
        self.run.key(&step, Key::Down, ALT)?;
        let mut reached = false;
        for _ in 0..self.p.options.len() {
            let tree = self.key(&step, Key::Down)?;
            if self.highlighted(&step, &tree)?.as_deref() == Some(blocked.as_str()) {
                reached = true;
                break;
            }
        }
        self.check(&step, true, reached)?;
        let step = format!("Enter on {blocked}, which the maximum blocks");
        let tree = self.key(&step, Key::Enter)?;
        self.open_state(&step, &tree, true)?;
        self.highlight(&step, &tree, Some(&blocked))?;
        self.settled(&step, &tree)?;

        let last = self.held().last().cloned().unwrap_or_default();
        let step = format!("Backspace removes {last}, below the maximum");
        let tree = self.key(&step, Key::Backspace)?;
        self.remove(&last);
        self.open_state(&step, &tree, true)?;
        self.settled(&step, &tree)?;
        let step = "Escape below the maximum";
        let tree = self.key(step, Key::Escape)?;
        self.open_state(step, &tree, false)?;
        self.settled(step, &tree)
    }
}
