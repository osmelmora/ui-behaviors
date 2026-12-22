use rune::rune_json::Value;
use rune::{Key, Keybind, Mods, Runtime};

use super::combobox::FilterCase;
use super::overlay::{PLAIN, PatternRun};
use super::{
    GROUP, LISTBOX, OPTION, PAUSE, PatternError, PatternReport, all, new_words, read_under, said,
    states,
};

const FIELD: &str = "editable-combo-box";
const DIALOG: &str = "dialog";

/// One command as the user should meet it. Names must be unique in a fixture.
#[derive(Clone, Debug)]
pub struct ExpectedCommand {
    /// The option's accessible name.
    pub name: String,
    /// `false` for a command that reads disabled, which the arrows skip and nothing runs.
    pub enabled: bool,
    /// The label of the group it sits in, `None` for a command in no group.
    pub group: Option<String>,
    /// What the fixture's last-action element is named once the command runs, vercel's
    /// `"action:<value>"`. Unused for a command that opens a page.
    pub ran: String,
    /// The keys that run it as vercel writes them, such as `"mod+p"`: `mod`, `shift` and `alt`
    /// with one character or `enter`. The option must read them as Rune's
    /// [`Keybind::label`](rune::Keybind::label) writes them for this platform.
    pub shortcut: Option<String>,
}

/// A command that opens a page, and the page.
#[derive(Clone, Debug)]
pub struct ExpectedPage {
    /// Text whose first listed command is the one that opens the page, with what it lists.
    pub typed: FilterCase,
    /// The page's commands in order.
    pub commands: Vec<ExpectedCommand>,
}

/// The same commands in a palette: a modal dialog that a window-level shortcut opens, with a
/// title and the command list first in its content.
#[derive(Clone, Debug)]
pub struct ExpectedPalette {
    /// The palette's trigger, a `button` on the page.
    pub trigger_key: String,
    /// The shortcut that opens it from anywhere as vercel writes it, such as `"mod+k"`. `None`
    /// for a fixture whose window keys never reach the palette's `on_key`, as in a gallery
    /// story: the check then opens it by Enter on the trigger, where focus goes back.
    pub shortcut: Option<String>,
    /// The dialog's title, which names it.
    pub title: String,
    /// The palette's search field, named as [`CommandPattern::name`].
    pub field_key: String,
    /// The palette's list.
    pub list_key: String,
}

/// A command list, vercel's `Command`, by its specs and the APG's combobox with a list that
/// stays open.
#[derive(Clone, Debug)]
pub struct CommandPattern {
    /// The search field, an editable `combobox`.
    pub field_key: String,
    /// The list, a `listbox`.
    pub list_key: String,
    /// The field's accessible name, which names the list too.
    pub name: String,
    /// A Tab stop on the page outside the list, where focus rests before the palette opens.
    pub before_key: String,
    /// An element whose accessible name is what the app's last action did
    /// ([`ExpectedCommand::ran`]).
    pub last_action_key: String,
    /// The first page's commands in order. At least three enabled ones, the first enabled one
    /// not the last, and one disabled command after an enabled one, with a shortcut when
    /// [`CommandPattern::shortcuts_run`].
    pub commands: Vec<ExpectedCommand>,
    /// A command that opens a page, and the page.
    pub page: ExpectedPage,
    /// Text typed into the empty field, one character at a time, with what it lists and says.
    /// One case must list nothing: the check hides every command with it to press their
    /// shortcuts. One must list only disabled commands. With nothing highlighted, Enter must
    /// run nothing.
    pub searches: Vec<FilterCase>,
    /// The empty message, a `status` shown while nothing is listed, `None` when the fixture has
    /// none.
    pub empty_message: Option<String>,
    /// The palette that holds the same commands, `None` when the fixture has none.
    pub palette: Option<ExpectedPalette>,
    /// The app passes its window keys (`rt.on_key`) to the lists' `on_key`, so the check presses
    /// each command's shortcut with a text that hides every command, and a disabled command's
    /// must run nothing. `false` for a fixture whose window keys never reach them, as in a
    /// gallery story: the check then reads each shortcut and presses none.
    pub shortcuts_run: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &CommandPattern,
) -> Result<PatternReport, PatternError> {
    let enabled = p.commands.iter().filter(|c| c.enabled).count();
    assert!(enabled >= 3, "the fixture has three enabled commands");
    assert!(
        p.searches.iter().any(|case| case.listed.is_empty()),
        "a search lists nothing"
    );
    let enabled_named = |name: &String| p.commands.iter().any(|c| c.enabled && c.name == *name);
    assert!(
        (p.searches.iter())
            .any(|case| !case.listed.is_empty() && !case.listed.iter().any(enabled_named)),
        "a search lists only disabled commands"
    );
    assert!(
        !p.shortcuts_run
            || p.commands
                .iter()
                .any(|c| !c.enabled && c.shortcut.is_some()),
        "a disabled command has a shortcut"
    );
    let mut check = CommandCheck {
        run: PatternRun::new(rt),
        p,
        last_action: String::new(),
        said: String::new(),
    };
    check.run()?;
    check.run.report.result()
}

#[derive(Clone, Copy)]
struct Place<'a> {
    field: &'a str,
    list: &'a str,
}

struct Shown<'a> {
    listed: Vec<&'a ExpectedCommand>,
    highlighted: Option<&'a str>,
    ring: bool,
}

struct CommandCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a CommandPattern,
    last_action: String,
    said: String,
}

type Step<T = ()> = Result<T, PatternError>;

fn first_enabled<'a>(listed: &[&'a ExpectedCommand]) -> Option<&'a str> {
    listed.iter().find(|c| c.enabled).map(|c| c.name.as_str())
}

fn step_to<'a>(listed: &[&'a ExpectedCommand], from: Option<&str>, by: isize) -> Option<&'a str> {
    let enabled: Vec<&str> = listed
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.name.as_str())
        .collect();
    let n = enabled.len() as isize;
    let at = from.and_then(|name| enabled.iter().position(|e| *e == name));
    let next = match at {
        Some(at) => (at as isize + by).rem_euclid(n),
        None if by > 0 => 0,
        None => n - 1,
    };
    enabled.get(next as usize).copied()
}

fn chord(spec: &str) -> (Key, Mods) {
    let mut mods = PLAIN;
    let mut key = String::new();
    for part in spec.split('+') {
        match part {
            "mod" => mods.cmd = true,
            "shift" => mods.shift = true,
            "alt" => mods.alt = true,
            other => key = other.to_owned(),
        }
    }
    let key = match key.as_str() {
        "enter" => Key::Enter,
        _ => Key::Text(key),
    };
    (key, mods)
}

impl<'a, S: 'static> CommandCheck<'a, S> {
    fn run(&mut self) -> Step {
        let p = self.p;
        let page = Place {
            field: &p.field_key,
            list: &p.list_key,
        };
        let all_listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let first = first_enabled(&all_listed);

        let step = "focus the field: the first command is highlighted from the start";
        let tree = self.run.focus(step, page.field)?;
        self.last_action = self.text(step, &tree, &p.last_action_key)?;
        self.said = said(&tree);
        let mut shown = Shown {
            listed: all_listed.clone(),
            highlighted: first,
            ring: true,
        };
        self.expect(step, &tree, page, &shown)?;
        self.shortcuts_read(step, &tree, page)?;

        self.arrows(page, &mut shown)?;
        self.caret_keys(page, &shown)?;
        self.enter_runs_the_highlighted(page, &mut shown)?;
        for case in &p.searches {
            self.search(page, case)?;
        }
        if p.shortcuts_run {
            self.shortcuts_run_while_hidden(page)?;
        }
        self.pointer(page)?;
        self.open_the_page_and_go_back_to_the_typed_text(page, false)?;
        if let Some(palette) = &p.palette {
            self.palette(palette)?;
        }
        Ok(())
    }

    fn arrows(&mut self, place: Place<'_>, shown: &mut Shown<'_>) -> Step {
        let enabled = shown.listed.iter().filter(|c| c.enabled).count();
        for n in 0..enabled {
            let step = format!("Down #{}: the next enabled command, wrapping", n + 1);
            shown.highlighted = step_to(&shown.listed, shown.highlighted, 1);
            let tree = self.run.key(&step, Key::Down, PLAIN)?;
            self.expect(&step, &tree, place, shown)?;
        }
        let step = "Up from the first command wraps to the last";
        shown.highlighted = step_to(&shown.listed, shown.highlighted, -1);
        let tree = self.run.key(step, Key::Up, PLAIN)?;
        self.expect(step, &tree, place, shown)?;
        let step = "Down from the last wraps to the first";
        shown.highlighted = step_to(&shown.listed, shown.highlighted, 1);
        let tree = self.run.key(step, Key::Down, PLAIN)?;
        self.expect(step, &tree, place, shown)
    }

    fn caret_keys(&mut self, place: Place<'_>, shown: &Shown<'_>) -> Step {
        for (name, key) in [
            ("Home", Key::Home),
            ("End", Key::End),
            ("Left", Key::Left),
            ("Right", Key::Right),
        ] {
            let step = format!("{name} stays the field's: the highlight stays");
            let tree = self.run.key(&step, key, PLAIN)?;
            self.expect(&step, &tree, place, shown)?;
        }
        Ok(())
    }

    fn enter_runs_the_highlighted(&mut self, place: Place<'_>, shown: &mut Shown<'_>) -> Step {
        let step = "Down, then Enter runs the highlighted command";
        shown.highlighted = step_to(&shown.listed, shown.highlighted, 1);
        self.run.key(step, Key::Down, PLAIN)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        let ran = self.command(shown.highlighted).ran.clone();
        self.ran(step, &tree, &ran)?;
        self.expect(step, &tree, place, shown)?;
        let step = "Up back to the first command";
        shown.highlighted = step_to(&shown.listed, shown.highlighted, -1);
        let tree = self.run.key(step, Key::Up, PLAIN)?;
        self.expect(step, &tree, place, shown)
    }

    fn search(&mut self, place: Place<'_>, case: &FilterCase) -> Step {
        let p = self.p;
        let mut tree = Value::Null;
        for c in case.text.chars() {
            let step = format!("type {:?} of {:?}", c, case.text);
            tree = self.run.key(&step, Key::Text(c.to_string()), PLAIN)?;
        }
        let step = format!(
            "{:?} lists its commands, the first match highlighted",
            case.text
        );
        let listed: Vec<&ExpectedCommand> = case.listed.iter().map(|n| self.named(n)).collect();
        let shown = Shown {
            highlighted: first_enabled(&listed),
            listed,
            ring: true,
        };
        self.expect(&step, &tree, place, &shown)?;
        let words = new_words(said(&tree), &self.said);
        self.run
            .check(&format!("{step}: nothing said while typing"), None, words)?;
        let step = format!("{:?}: the count once typing pauses", case.text);
        let tree = self.run.wait(&step, PAUSE)?;
        let words = new_words(said(&tree), &self.said);
        self.run.check(&step, case.announcement.clone(), words)?;
        self.said = said(&tree);
        self.expect(&step, &tree, place, &shown)?;
        if shown.highlighted.is_none() {
            let step = format!(
                "{:?}: Enter with nothing highlighted runs nothing",
                case.text
            );
            let tree = self.run.key(&step, Key::Enter, PLAIN)?;
            let last = self.last_action.clone();
            self.ran(&step, &tree, &last)?;
            self.expect(&step, &tree, place, &shown)?;
        }
        let step = format!("Escape clears {:?}", case.text);
        let tree = self.run.key(&step, Key::Escape, PLAIN)?;
        let listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let shown = Shown {
            highlighted: first_enabled(&listed),
            listed,
            ring: true,
        };
        self.expect(&step, &tree, place, &shown)
    }

    fn shortcuts_read(&mut self, step: &str, tree: &Value, place: Place<'_>) -> Step {
        let list = self.run.keyed(step, tree, place.list)?;
        let options = all(list, |n| n["role"] == OPTION);
        for command in &self.p.commands {
            let option = options.iter().find(|n| n["name"] == command.name.as_str());
            let read = option
                .and_then(|n| n["shortcut"].as_str())
                .map(str::to_owned);
            let expected = command
                .shortcut
                .as_deref()
                .map(|spec| Keybind::new(spec).label());
            let step = format!("{step}: {} reads its shortcut", command.name);
            self.run.check(&step, expected, read)?;
        }
        Ok(())
    }

    fn hide_every_command(&mut self, text: &str) -> Step {
        for c in text.chars() {
            self.run
                .key("hide every command", Key::Text(c.to_string()), PLAIN)?;
        }
        Ok(())
    }

    /// Runs another command from the cleared field. The last action then names that one, so it
    /// tells whether `command` runs next.
    fn run_another_than(&mut self, command: &ExpectedCommand) -> Step {
        let p = self.p;
        let opens_the_page = p.page.typed.listed.first();
        let (downs, other) = (p.commands.iter().filter(|c| c.enabled).enumerate())
            .find(|(_, c)| c.ran != command.ran && Some(&c.name) != opens_the_page)
            .expect("three enabled commands, at most one of which opens the page");
        let step = format!("Enter runs {} before {}", other.name, command.name);
        for _ in 0..downs {
            self.run.key(&step, Key::Down, PLAIN)?;
        }
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.ran(&step, &tree, &other.ran)
    }

    fn shortcuts_run_while_hidden(&mut self, place: Place<'_>) -> Step {
        let p = self.p;
        let hiding = p.searches.iter().find(|case| case.listed.is_empty());
        let hiding = hiding.map(|case| case.text.clone()).unwrap_or_default();
        self.hide_every_command(&hiding)?;
        for command in &p.commands {
            let Some(spec) = &command.shortcut else {
                continue;
            };
            if command.enabled && command.ran == self.last_action {
                let step = "Escape clears the text to run another command";
                self.run.key(step, Key::Escape, PLAIN)?;
                self.run_another_than(command)?;
                self.hide_every_command(&hiding)?;
            }
            let (step, ran) = match command.enabled {
                true => (
                    format!("{spec} runs {} while the text hides it", command.name),
                    command.ran.clone(),
                ),
                false => (
                    format!("{spec} runs nothing: {} is disabled", command.name),
                    self.last_action.clone(),
                ),
            };
            let (key, mods) = chord(spec);
            let tree = self.run.key(&step, key, mods)?;
            self.ran(&step, &tree, &ran)?;
            let shown = Shown {
                listed: Vec::new(),
                highlighted: None,
                ring: true,
            };
            self.expect(&step, &tree, place, &shown)?;
        }
        let tree = self.run.key("Escape clears the text", Key::Escape, PLAIN)?;
        let listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let shown = Shown {
            highlighted: first_enabled(&listed),
            listed,
            ring: true,
        };
        self.expect("Escape clears the text", &tree, place, &shown)
    }

    fn pointer(&mut self, place: Place<'_>) -> Step {
        let p = self.p;
        let listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let target = step_to(&listed, first_enabled(&listed), 1);
        let target = self.command(target);
        if target.ran == self.last_action {
            self.run_another_than(target)?;
        }
        let option = self.option_key(place, &target.name)?;
        let step = format!("the pointer on {} highlights it", target.name);
        self.run.hover(&step, &option)?;
        let tree = self.run.settle(&step)?;
        let shown = Shown {
            listed: listed.clone(),
            highlighted: Some(&target.name),
            ring: true,
        };
        self.expect(&step, &tree, place, &shown)?;
        let step = format!(
            "a press on {} runs it, and focus stays in the field",
            target.name
        );
        let tree = self.run.click(&step, &option)?;
        self.ran(&step, &tree, &target.ran)?;
        let shown = Shown {
            ring: false,
            ..shown
        };
        self.expect(&step, &tree, place, &shown)?;
        let disabled = listed
            .iter()
            .find(|c| !c.enabled)
            .expect("a disabled command");
        let option = self.option_key(place, &disabled.name)?;
        let step = format!("a press on the disabled {} runs nothing", disabled.name);
        let tree = self.run.click(&step, &option)?;
        let last = self.last_action.clone();
        self.ran(&step, &tree, &last)?;
        self.expect(&step, &tree, place, &shown)?;
        let step = "focus the field again";
        let tree = self.run.focus(step, place.field)?;
        let shown = Shown {
            ring: true,
            ..shown
        };
        self.expect(step, &tree, place, &shown)
    }

    fn open_the_page_and_go_back_to_the_typed_text(
        &mut self,
        place: Place<'_>,
        the_palette_stays_open: bool,
    ) -> Step {
        let p = self.p;
        let case = &p.page.typed;
        let typed: Vec<&ExpectedCommand> = case.listed.iter().map(|n| self.named(n)).collect();
        let on_typed = Shown {
            highlighted: first_enabled(&typed),
            listed: typed.clone(),
            ring: true,
        };
        let page_commands: Vec<&ExpectedCommand> = p.page.commands.iter().collect();
        let on_page = Shown {
            highlighted: first_enabled(&page_commands),
            listed: page_commands,
            ring: true,
        };
        for (n, back) in [(1, Key::Backspace), (2, Key::Escape)] {
            if n == 1 {
                for c in case.text.chars() {
                    let step = format!("type {c:?} of {:?}", case.text);
                    self.run.key(&step, Key::Text(c.to_string()), PLAIN)?;
                }
            }
            let step = format!("{:?} highlights the page's opener", case.text);
            let tree = self.run.settle(&step)?;
            self.expect(&step, &tree, place, &on_typed)?;
            let step = format!("Enter opens the page #{n}: its commands, the field empty");
            let tree = self.run.key(&step, Key::Enter, PLAIN)?;
            self.expect(&step, &tree, place, &on_page)?;
            let text = self.field_text(&step, &tree, place)?;
            self.run
                .check(&format!("{step}: the field's text"), String::new(), text)?;
            let step = format!("{back:?} goes back a page with the text typed there");
            let tree = self.run.key(&step, back, PLAIN)?;
            self.expect(&step, &tree, place, &on_typed)?;
            let text = self.field_text(&step, &tree, place)?;
            self.run.check(
                &format!("{step}: the field's text"),
                case.text.clone(),
                text,
            )?;
            if the_palette_stays_open {
                let open = !all(&tree, |n| n["role"] == DIALOG).is_empty();
                self.run
                    .check(&format!("{step}: the palette stays open"), true, open)?;
            }
        }
        let step = "Escape clears the text";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        let listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let shown = Shown {
            highlighted: first_enabled(&listed),
            listed,
            ring: true,
        };
        self.expect(step, &tree, place, &shown)
    }

    fn palette(&mut self, palette: &ExpectedPalette) -> Step {
        let p = self.p;
        let place = Place {
            field: &palette.field_key,
            list: &palette.list_key,
        };
        let listed: Vec<&ExpectedCommand> = p.commands.iter().collect();
        let opened = Shown {
            highlighted: first_enabled(&listed),
            listed: listed.clone(),
            ring: true,
        };
        let (from, back_to) = match &palette.shortcut {
            Some(_) => (p.before_key.as_str(), p.before_key.as_str()),
            None => (palette.trigger_key.as_str(), palette.trigger_key.as_str()),
        };
        let how = match &palette.shortcut {
            Some(spec) => format!("{spec} from {from}"),
            None => "Enter on the trigger".to_owned(),
        };

        let step = format!("{how} opens the palette with focus in its field");
        let tree = self.open(&step, palette, from)?;
        self.open_palette(&step, &tree, palette, true)?;
        self.expect(&step, &tree, place, &opened)?;
        let step = "Escape closes it, and focus goes back where it was";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.open_palette(step, &tree, palette, false)?;
        self.run.focused(step, back_to, true)?;

        let step = format!("{how} opens it again");
        let tree = self.open(&step, palette, from)?;
        self.expect(&step, &tree, place, &opened)?;
        self.open_the_page_and_go_back_to_the_typed_text(place, true)?;
        let step = "Escape with no text and no page closes the palette";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.open_palette(step, &tree, palette, false)?;
        self.run.focused(step, back_to, true)?;

        let step = "in the palette, Down then Enter runs the highlighted command";
        self.open(step, palette, from)?;
        let second = step_to(&listed, first_enabled(&listed), 1);
        let tree = self.run.key(step, Key::Down, PLAIN)?;
        let shown = Shown {
            highlighted: second,
            ..opened
        };
        self.expect(step, &tree, place, &shown)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        let ran = self.command(second).ran.clone();
        self.ran(step, &tree, &ran)?;
        self.open_palette(step, &tree, palette, false)?;
        self.run.focused(step, back_to, true)
    }

    fn open(&mut self, step: &str, palette: &ExpectedPalette, from: &str) -> Step<Value> {
        self.run.focus(step, from)?;
        match &palette.shortcut {
            Some(spec) => {
                let (key, mods) = chord(spec);
                self.run.key(step, key, mods)
            }
            None => self.run.key(step, Key::Enter, PLAIN),
        }
    }

    fn open_palette(&mut self, step: &str, tree: &Value, p: &ExpectedPalette, open: bool) -> Step {
        let dialogs = all(tree, |n| {
            n["role"] == DIALOG && n["name"] == p.title.as_str()
        });
        self.run.check(
            &format!("{step}: the palette is open"),
            open,
            dialogs.len() == 1,
        )?;
        if open {
            self.run.focused(step, &p.field_key, true)?;
        }
        Ok(())
    }

    fn expect(&mut self, step: &str, tree: &Value, place: Place<'_>, shown: &Shown<'_>) -> Step {
        let p = self.p;
        let field = self.run.keyed(step, tree, place.field)?;
        let role = field["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's role"), FIELD, role)?;
        let name = field["name"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the field's name"), p.name.as_str(), name)?;
        let expanded = states(field).contains(&"expanded");
        self.run
            .check(&format!("{step}: the field is expanded"), true, expanded)?;
        let controls = field["controls"]
            .as_array()
            .and_then(|c| c.first())
            .cloned();
        let controls = controls.and_then(|c| c.as_str().map(str::to_owned));
        let expected = Some(place.list.to_owned());
        self.run.check(
            &format!("{step}: the field controls the list"),
            expected,
            controls,
        )?;
        let completes = field["autoComplete"].as_str().map(str::to_owned);
        let list_completes = Some("list".to_owned());
        self.run
            .check(&format!("{step}: autoComplete"), list_completes, completes)?;
        let descendant = field["activeDescendant"].as_str().map(str::to_owned);

        let list = self.run.keyed(step, tree, place.list)?;
        let role = list["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the list's role"), LISTBOX, role)?;
        let name = list["name"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the list's name"), p.name.as_str(), name)?;
        let rows = read_under(list);
        let options: Vec<_> = rows.iter().filter(|r| r.role == OPTION).collect();
        let names: Vec<&str> = options.iter().map(|r| r.name).collect();
        let expected: Vec<&str> = shown.listed.iter().map(|c| c.name.as_str()).collect();
        self.run
            .check(&format!("{step}: the listed commands"), expected, names)?;
        for (read, command) in options.iter().zip(&shown.listed) {
            let what = format!("{step}: {}", command.name);
            let group = command.group.as_deref();
            self.run
                .check(&format!("{what} sits in its group"), group, read.in_group)?;
            let read_states = states(read.node);
            let disabled = read_states.contains(&"disabled");
            self.run.check(
                &format!("{what} reads disabled"),
                !command.enabled,
                disabled,
            )?;
            let highlighted = shown.highlighted == Some(command.name.as_str());
            let selected = read_states.contains(&"selected");
            self.run
                .check(&format!("{what} reads selected"), highlighted, selected)?;
            let key = read.node["key"].as_str().map(str::to_owned);
            if highlighted {
                let named = format!("{what} is the active descendant");
                self.run.check(&named, key.clone(), descendant.clone())?;
            }
        }
        let mut groups: Vec<&str> = rows
            .iter()
            .filter(|r| r.role == GROUP && !r.name.is_empty())
            .map(|r| r.name)
            .collect();
        groups.dedup();
        let mut expected: Vec<&str> = shown
            .listed
            .iter()
            .filter_map(|c| c.group.as_deref())
            .collect();
        expected.dedup();
        self.run
            .check(&format!("{step}: the groups shown"), expected, groups)?;
        if shown.highlighted.is_none() {
            let none = format!("{step}: no active descendant");
            self.run.check(&none, None, descendant)?;
        }
        let headings = self.texts_drawn_in_headers(place);
        let commands = p.commands.iter().chain(&p.page.commands);
        let mut hidden: Vec<&str> = commands.filter_map(|c| c.group.as_deref()).collect();
        hidden.dedup();
        let shows = |label: &str| (shown.listed.iter()).any(|c| c.group.as_deref() == Some(label));
        for group in hidden.into_iter().filter(|group| !shows(group)) {
            let heading = format!("{step}: no heading for {group}, whose commands are hidden");
            let drawn = headings.iter().any(|text| text == group);
            self.run.check(&heading, false, drawn)?;
        }
        if let Some(words) = &p.empty_message {
            let empty = all(tree, |n| {
                n["role"] == "status" && n["name"] == words.as_str()
            });
            let shows = format!("{step}: the empty message shows while nothing is listed");
            self.run
                .check(&shows, shown.listed.is_empty(), !empty.is_empty())?;
        }
        self.run.focused(step, place.field, shown.ring)
    }

    /// The texts drawn in the list's rows that aren't options: its group headers and
    /// separators, never what a command's row draws. The adapter keys every row
    /// `<field key>/row/<row key>` (`Keys::row`).
    fn texts_drawn_in_headers(&self, place: Place<'_>) -> Vec<String> {
        let elements = self.run.rt.elements();
        let row = format!("{}/row/", place.field);
        let headers: Vec<String> = (elements.iter())
            .filter(|e| !e.exiting && e.role != "option")
            .filter(|e| e.key.as_deref().is_some_and(|key| key.starts_with(&row)))
            .map(|e| format!("{}/", e.path))
            .collect();
        let in_a_header = |path: &str| {
            let path = format!("{path}/");
            headers.iter().any(|header| path.starts_with(header))
        };
        (elements.into_iter())
            .filter(|e| !e.exiting && in_a_header(&e.path))
            .filter_map(|e| e.text)
            .collect()
    }

    fn ran(&mut self, step: &str, tree: &Value, expected: &str) -> Step {
        let ran = self.text(step, tree, &self.p.last_action_key)?;
        self.run
            .check(&format!("{step}: the last action"), expected, &ran)?;
        self.last_action = ran;
        Ok(())
    }

    fn text(&mut self, step: &str, tree: &Value, key: &str) -> Step<String> {
        let node = self.run.keyed(step, tree, key)?;
        Ok(node["name"].as_str().unwrap_or_default().to_owned())
    }

    fn field_text(&mut self, step: &str, tree: &Value, place: Place<'_>) -> Step<String> {
        let field = self.run.keyed(step, tree, place.field)?;
        Ok(field["value"].as_str().unwrap_or_default().to_owned())
    }

    fn option_key(&mut self, place: Place<'_>, name: &str) -> Step<String> {
        let tree = self.run.rt.accessibility_json();
        let list = self.run.keyed("find the option", &tree, place.list)?;
        let found = all(list, |n| n["role"] == OPTION && n["name"] == name);
        let key = found
            .first()
            .and_then(|n| n["key"].as_str())
            .unwrap_or_default();
        Ok(key.to_owned())
    }

    fn command(&self, name: Option<&str>) -> &'a ExpectedCommand {
        self.named(name.expect("a highlighted command"))
    }

    fn named(&self, name: &str) -> &'a ExpectedCommand {
        let p = self.p;
        let commands = p.commands.iter().chain(&p.page.commands);
        commands
            .into_iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("the fixture has no command named {name}"))
    }
}
