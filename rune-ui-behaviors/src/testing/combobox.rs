use rune::accesskit::Action as Ak;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedOption, FRAME, GROUP, HEADING, Headers, LISTBOX, OPTION, PatternError, PatternReport,
    all, group_rows, rows_at, states,
};

const COMBOBOX: &str = "editable-combo-box";
const DIALOG: &str = "dialog";
const STATUS: &str = "status";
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
    /// brought, one line each: `empty`, `option:NAME`, `custom:TEXT`.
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
    /// those of these options' groups ([`ExpectedOption::group`]), and no other, or none when
    /// [`ComboboxPattern::ranks_across_groups`] holds.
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

/// An editable combobox, with vercel's choices where they differ from the APG: nothing is
/// highlighted while typing, Home and End stay the caret's, a reopened list shows every
/// option, and every close that is no commit puts the text back.
#[derive(Clone, Debug)]
pub struct ComboboxPattern {
    /// The field and what sits around it.
    pub fixture: ComboboxFixture,
    /// Every option in order: at least three enabled ones, all names distinct, none
    /// containing another's. Whenever the list is open, what reads in it is these options and
    /// the headers of their groups, as [`ComboboxPattern::virtual_rows`] and
    /// [`ComboboxPattern::ranks_across_groups`] say.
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
    /// Text beyond spaces, typed since the list last closed, ranks the options across groups,
    /// as [`Filter::Fuzzy`](ui_behaviors::combobox::Filter::Fuzzy) does: while the field holds
    /// that text, the list reads no group header, and every option reads in no group.
    pub ranks_across_groups: bool,
    /// The option PageDown reaches from the first enabled one: the host's geometry decides.
    pub page_down_from_first: String,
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
    /// count.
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
        typed_since_the_list_closed: false,
    };
    checker.enter_the_dialog()?;
    checker.structure_closed()?;
    checker.one_tab_stop()?;
    checker.opening_keys()?;
    checker.navigation()?;
    checker.filtering()?;
    checker.loads_once_typing_pauses()?;
    checker.a_result_for_replaced_text_never_lists()?;
    checker.a_moved_highlight_holds_while_its_option_is_listed()?;
    checker.commit_by_enter()?;
    checker.commit_by_press()?;
    checker.commit_by_label()?;
    checker.text_that_names_nothing()?;
    checker.a_disabled_options_label()?;
    checker.every_close_settles_the_text()?;
    checker.composition()?;
    checker.emptied_text_clears_the_value()?;
    checker.inline_completion()?;
    checker.a_distant_option()?;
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
    typed_since_the_list_closed: bool,
}

type Step<T = ()> = Result<T, PatternError>;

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

    fn check<T: PartialEq + std::fmt::Debug>(&mut self, step: &str, expected: T, seen: T) -> Step {
        self.run.check(step, expected, seen)
    }

    fn press_then_park_pointer(&mut self, step: &str, key: &str) -> Step<Value> {
        self.run.click(step, key)?;
        self.run.hover(step, &self.p.fixture.keeps_focus_key)?;
        self.run.settle(step)
    }

    fn key(&mut self, step: &str, key: Key) -> Step<Value> {
        let tree = self.run.key(step, key, PLAIN)?;
        self.sees(&tree);
        Ok(tree)
    }

    fn type_text(&mut self, step: &str, text: &str) -> Step<Value> {
        let mut tree = Value::Null;
        for c in text.chars() {
            tree = self.key(step, Key::Text(c.to_string()))?;
            self.typed_since_the_list_closed |= self.list_is_open(&tree);
        }
        Ok(tree)
    }

    fn list_is_open(&self, tree: &Value) -> bool {
        !all(tree, |n| n["key"] == self.p.fixture.list_key.as_str()).is_empty()
    }

    fn sees(&mut self, tree: &Value) {
        self.typed_since_the_list_closed &= self.list_is_open(tree);
    }

    fn ranked(&mut self, step: &str, tree: &Value) -> Step<bool> {
        let text = self.text(step, tree)?;
        let typed = self.typed_since_the_list_closed && !text.trim().is_empty();
        Ok(self.p.ranks_across_groups && typed)
    }

    fn options_as_read(&mut self, step: &str, tree: &Value) -> Step<Vec<ExpectedOption>> {
        let mut options = self.p.options.clone();
        if self.ranked(step, tree)? {
            options.iter_mut().for_each(|option| option.group = None);
        }
        Ok(options)
    }

    fn retype(&mut self, step: &str, text: &str) -> Step<Value> {
        self.key(step, Key::Command('a'))?;
        self.type_text(step, text)
    }

    fn empty_then_escape(&mut self, step: &str) -> Step {
        self.key(step, Key::Command('a'))?;
        let tree = self.key(step, Key::Backspace)?;
        self.highlight(
            &format!("{step}: emptied text highlights nothing"),
            &tree,
            None,
        )?;
        let tree = self.key(step, Key::Escape)?;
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
        let log = self.run.keyed(step, tree, &self.p.fixture.log_key)?;
        let lines: Vec<String> = log["name"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let expected = self.log.clone();
        self.check(
            &format!("{step}: the value changes so far"),
            expected,
            lines,
        )
    }

    fn commits(&mut self, text: &str, line: String) {
        self.committed = text.to_owned();
        self.log.push(line);
    }

    fn open_state(&mut self, step: &str, tree: &Value, open: bool) -> Step {
        self.sees(tree);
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
            self.rows(step, tree, list)?;
            let status = self.loads.and_then(|loads| loads.status_key.clone());
            if let Some(key) = status {
                self.polite_status(step, list, &key, true)?;
            }
        }
        Ok(())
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

    fn rows(&mut self, step: &str, tree: &Value, list: &Value) -> Step {
        let options = self.options_as_read(step, tree)?;
        let list = self.without_messages(list);
        let held = group_rows(&list, &options, self.headers());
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
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let empty = self.loads.and_then(|loads| loads.empty_key.clone());
        if let Some(key) = empty {
            self.polite_status(step, list, &key, expected.is_empty())?;
        }
        let options = all(list, |n| n["role"] == OPTION);
        let mut places = Vec::new();
        for option in &options {
            let name = option["name"].as_str().unwrap_or_default();
            let place = option["position"].as_u64().unwrap_or_default() as usize;
            let at_place = place.checked_sub(1).and_then(|index| expected.get(index));
            let at_place = at_place.map(String::as_str);
            self.check(
                &format!("{step}: the option at place {place}"),
                at_place,
                Some(name),
            )?;
            let enabled = self.p.options.iter().find(|o| o.name == name);
            let enabled = enabled.is_some_and(|o| o.enabled);
            let reads_disabled = states(option).contains(&"disabled");
            self.check(
                &format!("{step}: {name} reads disabled"),
                !enabled,
                reads_disabled,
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
        let as_read = self.options_as_read(step, tree)?;
        let groups: Vec<&str> = as_read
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
        let sizes: Vec<u64> = all(list, |n| n.get("setSize").is_some())
            .iter()
            .filter_map(|n| n["setSize"].as_u64())
            .collect();
        let sized = !sizes.is_empty() || expected.is_empty();
        self.check(&format!("{step}: the list says its size"), true, sized)?;
        let size = expected.len() as u64;
        let agree = sizes.iter().all(|s| *s == size);
        self.check(&format!("{step}: the size is {size}"), true, agree)
    }

    fn selected(&mut self, step: &str, tree: &Value, expected: Option<&str>) -> Step {
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let selected: Vec<String> = all(list, |n| n["role"] == OPTION)
            .into_iter()
            .filter(|option| states(option).contains(&"selected"))
            .map(|option| option["name"].as_str().unwrap_or_default().to_owned())
            .collect();
        let expected: Vec<String> = expected.map(str::to_owned).into_iter().collect();
        if self.p.virtual_rows && selected.is_empty() {
            return Ok(());
        }
        self.check(
            &format!("{step}: the options that read selected"),
            expected,
            selected,
        )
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
        self.typed_since_the_list_closed = true;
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
            .find(|case| case.text.chars().count() > 1);
        let Some(case) = longer.cloned() else {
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
        let held = self.names_listed(&step, &tree)?;
        self.type_without_waiting(last);
        let step_while_replaced =
            format!("{step}: the options before its last key while the replaced load answers");
        let own_answer_soonest = 1 + starts + answers;
        let mut tree = self.run.rt.accessibility_json();
        for frame in 1..=own_answer_soonest + LATE_FRAMES {
            if frame >= own_answer_soonest && self.names_listed(&step, &tree)? != held {
                break;
            }
            self.listed(
                &format!("{step_while_replaced}, frame {frame}"),
                &tree,
                &held,
            )?;
            tree = self.frames(1);
        }
        self.listed(&format!("{step}: its own options"), &tree, &case.listed)?;
        self.empty_then_escape("empty the field and close after a replaced load")
    }

    fn names_listed(&mut self, step: &str, tree: &Value) -> Step<Vec<String>> {
        let list = self.run.keyed(step, tree, &self.p.fixture.list_key)?;
        let mut placed: Vec<(u64, String)> = all(list, |n| n["role"] == OPTION)
            .iter()
            .map(|option| {
                let place = option["position"].as_u64().unwrap_or_default();
                let name = option["name"].as_str().unwrap_or_default();
                (place, name.to_owned())
            })
            .collect();
        placed.sort();
        Ok(placed.into_iter().map(|(_, name)| name).collect())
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
        self.typed_since_the_list_closed = true;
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
        if !self.p.virtual_rows {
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
        let step = "Enter on text that is an option's label";
        self.focus_field(step)?;
        self.retype(step, &format!(" {} ", first.to_lowercase()))?;
        let tree = self.key(step, Key::Enter)?;
        self.commits(&first, format!("option:{first}"));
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
        if self.p.allow_custom_value {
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
        if self.p.allow_custom_value {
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
            if self.p.allow_custom_value {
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
        if self.p.allow_custom_value {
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
        self.key(step, Key::Down)?;
        let tree = self.key(step, Key::Enter)?;
        if self.committed != first {
            self.commits(&first, format!("option:{first}"));
        }
        self.settled(step, &tree)?;
        let step = "emptied text, then Escape, keeps the value";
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
        if self.p.allow_custom_value {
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
        self.retype(step, &case.typed)?;
        let completed = Shown::completing(&case.typed, &case.shown);
        let shown = self.shown(step)?;
        self.check(step, completed, shown)?;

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

        let step = "Escape drops a completion and closes in one press";
        self.retype(step, &case.typed)?;
        let tree = self.key(step, Key::Escape)?;
        if self.p.allow_custom_value {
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
        if !self.committed.is_empty() {
            self.commits("", "empty".to_owned());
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
