//! The listbox patterns, of one selected option at most or of any number. The check runs on its
//! own model of the selection: what each key and press must select, by the pattern's rules and
//! the fixture's options, never by `ui-behaviors`.

use std::collections::BTreeSet;

use rune::{Key, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode, Runtime};
use serde_json::Value;

use super::overlay::{PLAIN, SHIFT};
use super::{
    ExpectedEdge, ExpectedOption, FRAME, Headers, LISTBOX, OPTION, PAUSE, PatternError,
    PatternReport, SETTLE_FRAMES, all, bounds, group_rows, middle, new_words, rows_at, said,
    states, with_parents,
};

/// How the active option shows to assistive technology: by focus, or by `activeDescendant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusModel {
    /// Focus moves onto the options (Rune core's focus group).
    RovingItems,
    /// Focus stays on the listbox; `activeDescendant` names the active option.
    ActiveDescendant,
}

/// Text typed into the listbox, and the option it must make active.
#[derive(Clone, Debug)]
pub struct TypeaheadStep {
    /// Sent as one key event.
    pub text: String,
    /// Wait out the one-second typeahead pause first, so the text starts a new query.
    pub after_pause: bool,
    /// The name of the option, or menu item, the text must land on.
    pub expect: String,
}

/// A listbox between two focusable sentinels, so Tab traversal can prove it is one Tab stop.
/// [`Pattern::SingleListbox`](super::Pattern::SingleListbox) checks it with one selected
/// option at most, [`Pattern::MultiListbox`](super::Pattern::MultiListbox) with any number.
#[derive(Clone, Debug)]
pub struct ListboxPattern {
    /// The `listbox` element.
    pub listbox_key: String,
    /// The focusable sentinel just before the listbox.
    pub before_key: String,
    /// The focusable sentinel just after the listbox.
    pub after_key: String,
    /// The listbox's accessible name.
    pub name: String,
    /// Where focus sits while an option is active.
    pub focus: FocusModel,
    /// What the arrows do at the first and last enabled option.
    pub edge: ExpectedEdge,
    /// Names must be unique, and few enough that the listbox mounts every one at once: the
    /// check reads them all from one accessibility snapshot. In multiple selection at least three
    /// are enabled, and the first two enabled ones show at the top of the listbox's view, where
    /// the check presses them. After every step each option reads its place among the options,
    /// headers and separators left out, and their count, and each group header reads as
    /// [`ListboxPattern::virtual_rows`] says.
    pub options: Vec<ExpectedOption>,
    /// The listbox builds only the rows near its view, so a group header reads as a `heading`
    /// before its options. Otherwise it reads as a `group` around them.
    pub virtual_rows: bool,
    /// A move without a modifier selects the option it lands on, and only that one.
    pub follows_focus: bool,
    /// The option PageDown reaches from the first one: the host's geometry decides it.
    pub page_down_from_first_name: Option<String>,
    /// Typed in order, starting from the first enabled option.
    pub typeahead: Vec<TypeaheadStep>,
}

const PRIMARY: Mods = Mods {
    cmd: true,
    logo: cfg!(target_os = "macos"),
    ..PLAIN
};
const PRIMARY_SHIFT: Mods = Mods {
    shift: true,
    ..PRIMARY
};
/// Control on macOS, which Rune sends without `cmd`.
const CONTROL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
/// How far, in points, an option may miss an edge of the listbox's view and still show in it.
const EDGE: f32 = 1.0;

type Step<T = ()> = Result<T, PatternError>;

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ListboxPattern,
    multi: bool,
) -> Step<PatternReport> {
    let mut c = Checker {
        rt,
        p,
        multi,
        assertions: 0,
        active: None,
        selected: BTreeSet::new(),
        anchor: None,
        baseline: None,
        said_before: String::new(),
        selected_before: BTreeSet::new(),
    };
    c.structure()?;
    c.tab_stop()?;
    c.navigation()?;
    c.paging()?;
    c.typeahead()?;
    if multi {
        c.multiple()?;
    } else {
        c.selection()?;
    }
    Ok(PatternReport {
        assertions: c.assertions,
        unsupported: Vec::new(),
    })
}

struct Checker<'a, S: 'static> {
    rt: &'a mut Runtime<S>,
    p: &'a ListboxPattern,
    multi: bool,
    assertions: usize,
    /// The option the last step made active.
    active: Option<usize>,
    /// The options that must read as selected, by index.
    selected: BTreeSet<usize>,
    /// Where a range starts: the option last toggled or pressed.
    anchor: Option<usize>,
    /// What was selected when the range being drawn began.
    baseline: Option<BTreeSet<usize>>,
    /// What the announcer said, and the selection, before the last key or press.
    said_before: String,
    selected_before: BTreeSet<usize>,
}

struct Seen {
    focused: Option<String>,
    in_listbox: bool,
    active: Option<String>,
    /// The active option's bounds, and the listbox's: its scroll view.
    active_bounds: Option<[f32; 4]>,
    view: [f32; 4],
    selected: Vec<String>,
    said: String,
}

/// What a move does to the selection.
#[derive(Clone, Copy)]
enum Moved {
    /// No modifier: it selects only the option moved to when selection follows focus.
    Plainly,
    /// With ⌘: it selects nothing.
    Preserving,
    /// With Shift: it adds the range from the anchor to what the range began on.
    Extending,
}

impl<'a, S: 'static> Checker<'a, S> {
    fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        step: &str,
        expected: T,
        observed: T,
    ) -> Step {
        self.assertions += 1;
        if expected == observed {
            return Ok(());
        }
        Err(PatternError::Assertion {
            step: step.to_owned(),
            expected: format!("{expected:?}"),
            observed: format!("{observed:?}"),
        })
    }

    fn settle(&mut self, step: &str) -> Step<Value> {
        let mut tree = self.rt.accessibility_json();
        for _ in 0..SETTLE_FRAMES {
            self.rt.frame(FRAME);
            let next = self.rt.accessibility_json();
            if next == tree {
                return Ok(next);
            }
            tree = next;
        }
        Err(PatternError::DidNotSettle {
            step: step.to_owned(),
        })
    }

    fn before_input(&mut self) {
        self.said_before = said(&self.rt.accessibility_json());
        self.selected_before = self.selected.clone();
    }

    fn press(&mut self, key: Key, mods: Mods) {
        self.before_input();
        self.rt.key(KeyEvent { key, mods });
        self.rt.frame(FRAME);
    }

    fn listbox<'t>(&mut self, step: &str, tree: &'t Value) -> Step<&'t Value> {
        let found = all(tree, |n| n["key"] == self.p.listbox_key.as_str());
        self.check(step, 1, found.len())?;
        Ok(found[0])
    }

    fn observe(&mut self, step: &str) -> Step<Seen> {
        let tree = self.settle(step)?;
        let listbox = self.listbox(step, &tree)?;
        let options = all(listbox, |n| n["role"] == OPTION);
        let focused_nodes = all(&tree, |n| states(n).contains(&"focused"));
        let focused_elements: Vec<String> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .filter_map(|e| e.key)
            .collect();
        let focused_keys: Vec<String> = focused_nodes
            .iter()
            .filter_map(|n| n["key"].as_str())
            .map(String::from)
            .collect();
        self.check(
            &format!("{step}: elements() and the tree agree on focus"),
            &focused_elements,
            &focused_keys,
        )?;
        let focused = focused_nodes.first().copied();
        let in_listbox = focused.is_some_and(|f| all(listbox, |n| std::ptr::eq(n, f)).len() == 1);
        let active_node = match (self.p.focus, focused) {
            (FocusModel::RovingItems, Some(f)) if in_listbox && f["role"] == OPTION => Some(f),
            (FocusModel::ActiveDescendant, Some(f)) if std::ptr::eq(f, listbox) => {
                match listbox["activeDescendant"].as_str() {
                    Some(target) => {
                        let found: Vec<_> = options.iter().filter(|o| o["key"] == target).collect();
                        self.check(
                            &format!("{step}: the active descendant exists once under the listbox"),
                            1,
                            found.len(),
                        )?;
                        Some(*found[0])
                    }
                    None => None,
                }
            }
            _ => None,
        };
        self.rows(step, listbox)?;
        let active = active_node.and_then(|n| n["name"].as_str().map(String::from));
        let selected = options
            .iter()
            .filter(|o| states(o).contains(&"selected"))
            .filter_map(|o| o["name"].as_str().map(String::from))
            .collect();
        Ok(Seen {
            focused: focused_keys.into_iter().next(),
            in_listbox,
            active,
            active_bounds: active_node.map(bounds),
            view: bounds(listbox),
            selected,
            said: said(&tree),
        })
    }

    /// What reads under the listbox, and each option's place and the options' count.
    fn rows(&mut self, step: &str, listbox: &Value) -> Step {
        let headers = match self.p.virtual_rows {
            true => Headers::Headings,
            false => Headers::Groups,
        };
        self.assertions += rows_at(step, group_rows(listbox, &self.p.options, headers))?;
        let n = self.p.options.len() as u64;
        for (option, parent) in with_parents(listbox, |n| n["role"] == OPTION) {
            let name = option["name"].as_str().unwrap_or_default();
            let place = self.index(name) as u64 + 1;
            let read = option["position"].as_u64();
            self.check(&format!("{step}: {name}: position"), Some(place), read)?;
            let size = parent.and_then(|p| p["setSize"].as_u64());
            self.check(
                &format!("{step}: {name}: set size on its parent"),
                Some(n),
                size,
            )?;
        }
        Ok(())
    }

    /// After a key or a press: focus in the listbox on `active`, the model's selection and, in
    /// multiple selection, the new count said exactly when the selection changed.
    fn expect_active_with_selection(&mut self, step: &str, active: usize) -> Step {
        self.active = Some(active);
        let seen = self.observe(step)?;
        self.check(
            &format!("{step}: focus is in the listbox"),
            true,
            seen.in_listbox,
        )?;
        self.check(
            &format!("{step}: active option"),
            Some(self.name(active)),
            seen.active.as_deref(),
        )?;
        let shows = seen.active_bounds.is_some_and(|at| shows_in(at, seen.view));
        self.check(
            &format!("{step}: the active option shows in the listbox's view"),
            true,
            shows,
        )?;
        let selected: Vec<&str> = self.selected.iter().map(|&i| self.name(i)).collect();
        self.check(
            &format!("{step}: selected options"),
            selected,
            seen.selected.iter().map(String::as_str).collect(),
        )?;
        if !self.multi {
            return Ok(());
        }
        let expected = (self.selected != self.selected_before)
            .then(|| format!("{} selected", self.selected.len()));
        let said = new_words(seen.said, &self.said_before);
        self.check(&format!("{step}: what was said"), expected, said)
    }

    fn focused_on(&mut self, step: &str, key: &str) -> Step {
        let seen = self.observe(step)?;
        self.check(step, Some(key), seen.focused.as_deref())
    }

    fn go(&mut self, step: &str, key: Key, to: usize) -> Step {
        self.go_with(step, key, PLAIN, to, Moved::Plainly)
    }

    fn go_with(&mut self, step: &str, key: Key, mods: Mods, to: usize, moved: Moved) -> Step {
        let from = self.active.unwrap_or(to);
        self.press(key, mods);
        match moved {
            Moved::Plainly if self.p.follows_focus => self.replace(to),
            Moved::Plainly | Moved::Preserving => {}
            Moved::Extending => self.extend(from, to),
        }
        self.expect_active_with_selection(step, to)
    }

    fn replace(&mut self, i: usize) {
        self.selected = BTreeSet::from([i]);
        self.anchor = Some(i);
        self.baseline = None;
    }

    fn toggle(&mut self, i: usize) {
        if !self.selected.remove(&i) {
            self.selected.insert(i);
        }
        self.anchor = Some(i);
        self.baseline = None;
    }

    /// The range from the anchor, else from `from`, to `to`, added to what was selected when
    /// the range began. Disabled options in it stay unselected.
    fn extend(&mut self, from: usize, to: usize) {
        let anchor = match self.anchor {
            Some(anchor) => anchor,
            None => {
                self.baseline = None;
                *self.anchor.insert(from)
            }
        };
        let baseline = self
            .baseline
            .get_or_insert_with(|| self.selected.clone())
            .clone();
        let range = anchor.min(to)..=anchor.max(to);
        let enabled = range.filter(|&i| self.p.options[i].enabled);
        self.selected = baseline.into_iter().chain(enabled).collect();
    }

    /// Every enabled option, or none when every one already is selected.
    fn toggle_all(&mut self) {
        let enabled: BTreeSet<usize> = self.enabled().into_iter().collect();
        if enabled.is_subset(&self.selected) {
            self.selected.clear();
            self.anchor = None;
        } else {
            self.selected = enabled;
        }
        self.baseline = None;
    }

    fn name(&self, i: usize) -> &'a str {
        let p: &'a ListboxPattern = self.p;
        &p.options[i].name
    }

    fn index(&self, name: &str) -> usize {
        self.p
            .options
            .iter()
            .position(|o| o.name == name)
            .unwrap_or_else(|| panic!("fixture has no option named {name}"))
    }

    fn enabled(&self) -> Vec<usize> {
        (0..self.p.options.len())
            .filter(|&i| self.p.options[i].enabled)
            .collect()
    }

    /// Where Tab lands: the first selected option, else the first enabled one.
    fn entry(&self) -> usize {
        self.selected
            .first()
            .copied()
            .unwrap_or_else(|| self.enabled()[0])
    }

    fn beside(&self, from: usize, forward: bool) -> usize {
        let enabled = self.enabled();
        let at = enabled
            .iter()
            .position(|&i| i == from)
            .expect("from is enabled");
        let n = enabled.len();
        let next = match (forward, self.p.edge) {
            (true, ExpectedEdge::Wrap) => (at + 1) % n,
            (false, ExpectedEdge::Wrap) => (at + n - 1) % n,
            (true, ExpectedEdge::Clamp) => (at + 1).min(n - 1),
            (false, ExpectedEdge::Clamp) => at.saturating_sub(1),
        };
        enabled[next]
    }

    fn structure(&mut self) -> Step {
        let step = "structure";
        let tree = self.settle(step)?;
        let listbox = self.listbox(step, &tree)?;
        self.check(
            "listbox role",
            LISTBOX,
            listbox["role"].as_str().unwrap_or_default(),
        )?;
        self.check(
            "listbox name",
            self.p.name.as_str(),
            listbox["name"].as_str().unwrap_or_default(),
        )?;
        self.check(
            "listbox: multiselectable",
            self.multi,
            states(listbox).contains(&"multiselectable"),
        )?;
        let options = with_parents(listbox, |n| n["role"] == OPTION);
        let names: Vec<&str> = options
            .iter()
            .map(|(o, _)| o["name"].as_str().unwrap_or_default())
            .collect();
        let expected: Vec<&str> = self.p.options.iter().map(|o| o.name.as_str()).collect();
        self.check("option names, in order", expected, names)?;
        let n = self.p.options.len();
        for (i, (option, parent)) in options.iter().enumerate() {
            let name = self.name(i);
            let states = states(option);
            self.check(
                &format!("{name}: position"),
                Some(i as u64 + 1),
                option["position"].as_u64(),
            )?;
            // Rune puts the set size on the options' semantic parent, not on each option.
            self.check(
                &format!("{name}: set size on its parent"),
                Some(n as u64),
                parent.and_then(|p| p["setSize"].as_u64()),
            )?;
            self.check(
                &format!("{name}: disabled"),
                !self.p.options[i].enabled,
                states.contains(&"disabled"),
            )?;
            let explicit = states.contains(&"selected") || states.contains(&"unselected");
            self.check(&format!("{name}: explicit selected state"), true, explicit)?;
        }
        self.selected = options
            .iter()
            .enumerate()
            .filter(|(_, (o, _))| states(o).contains(&"selected"))
            .map(|(i, _)| i)
            .collect();
        if !self.multi {
            self.check(
                "at most one option starts selected",
                true,
                self.selected.len() <= 1,
            )?;
        }
        Ok(())
    }

    fn tab_stop(&mut self) -> Step {
        let (before, after) = (self.p.before_key.clone(), self.p.after_key.clone());
        let entry = self.entry();
        let focus = before.clone();
        self.rt.update(move |_, tx| tx.focus(focus, true));
        self.rt.frame(FRAME);
        self.focused_on("focus starts on the sentinel before", &before)?;
        self.press(Key::Tab, PLAIN);
        self.expect_active_with_selection(
            "Tab enters on the first selected option, else the first enabled one",
            entry,
        )?;
        self.press(Key::Tab, PLAIN);
        self.focused_on("a second Tab leaves the listbox: one Tab stop", &after)?;
        self.press(Key::Tab, SHIFT);
        self.expect_active_with_selection("Shift+Tab re-enters on the same option", entry)?;
        self.press(Key::Tab, SHIFT);
        self.focused_on(
            "a second Shift+Tab leaves the listbox: one Tab stop",
            &before,
        )?;
        self.press(Key::Tab, PLAIN);
        self.expect_active_with_selection("Tab enters again", entry)
    }

    fn navigation(&mut self) -> Step {
        let enabled = self.enabled();
        let (first, last) = (enabled[0], enabled[enabled.len() - 1]);
        self.go("Home", Key::Home, first)?;
        self.go(
            "Down skips disabled options",
            Key::Down,
            self.beside(first, true),
        )?;
        self.go("Up", Key::Up, first)?;
        self.go("Up at the first option", Key::Up, self.beside(first, false))?;
        self.go("End", Key::End, last)?;
        self.go(
            "Down at the last option",
            Key::Down,
            self.beside(last, true),
        )?;
        self.go("Home", Key::Home, first)
    }

    fn paging(&mut self) -> Step {
        let Some(name) = self.p.page_down_from_first_name.clone() else {
            return Ok(());
        };
        let first = self.enabled()[0];
        self.go("Home", Key::Home, first)?;
        self.go(
            "PageDown from the first option",
            Key::PageDown,
            self.index(&name),
        )?;
        self.go("Home", Key::Home, first)
    }

    fn typeahead(&mut self) -> Step {
        self.go("Home", Key::Home, self.enabled()[0])?;
        let p = self.p;
        for step in &p.typeahead {
            if step.after_pause {
                self.rt.frame(PAUSE);
            }
            let to = self.index(&step.expect);
            let pause = if step.after_pause {
                "after a pause, "
            } else {
                ""
            };
            self.go(
                &format!("{pause}typing {:?}", step.text),
                Key::Text(step.text.clone()),
                to,
            )?;
        }
        Ok(())
    }

    /// Moves the active option off where Tab enters, without selecting, so re-entry can tell.
    fn move_off_entry(&mut self, step: &str) -> Step {
        let (at, entry) = (self.active.expect("an active option"), self.entry());
        let (mods, moved) = if self.p.follows_focus {
            (PRIMARY, Moved::Preserving)
        } else {
            (PLAIN, Moved::Plainly)
        };
        for (key, forward) in [(Key::Down, true), (Key::Up, false)] {
            let to = self.beside(at, forward);
            if to != entry && to != at {
                return self.go_with(&format!("{step}: move off the entry"), key, mods, to, moved);
            }
        }
        assert_ne!(at, entry, "the fixture has an option besides the entry");
        Ok(())
    }

    /// Re-entry from either side lands on the first selected option, else the first enabled
    /// one, wherever the active option was.
    fn reentry(&mut self, step: &str) -> Step {
        let (before, after) = (self.p.before_key.clone(), self.p.after_key.clone());
        let what = if self.selected.is_empty() {
            "the first enabled option"
        } else {
            "the first selected option"
        };
        self.move_off_entry(step)?;
        self.press(Key::Tab, PLAIN);
        self.focused_on(&format!("{step}: Tab leaves"), &after)?;
        self.press(Key::Tab, SHIFT);
        let entry = self.entry();
        self.expect_active_with_selection(
            &format!("{step}: Shift+Tab comes back on {what}, not the last one active"),
            entry,
        )?;
        self.move_off_entry(step)?;
        self.press(Key::Tab, SHIFT);
        self.focused_on(&format!("{step}: Shift+Tab leaves"), &before)?;
        self.press(Key::Tab, PLAIN);
        self.expect_active_with_selection(
            &format!("{step}: Tab comes back on {what}, not the last one active"),
            entry,
        )
    }

    fn selection(&mut self) -> Step {
        let first = self.enabled()[0];
        let next = self.beside(first, true);
        self.go("Home", Key::Home, first)?;
        self.press(Key::Text(" ".into()), PLAIN);
        self.replace(first);
        self.expect_active_with_selection("Space selects the active option", first)?;
        self.go("Down", Key::Down, next)?;
        self.press(Key::Enter, PLAIN);
        self.replace(next);
        self.expect_active_with_selection(
            "Enter selects the active option, replacing the selection",
            next,
        )?;
        self.reentry("selection")
    }

    fn toggle_key(&mut self, step: &str, key: Key, mods: Mods) -> Step {
        let at = self.active.expect("an active option");
        self.press(key, mods);
        self.toggle(at);
        self.expect_active_with_selection(step, at)
    }

    /// Holds a key that already acted: its repeats and its release change nothing and say
    /// nothing.
    fn hold(&mut self, step: &str, key: Key, code: PhysicalKeyCode, mods: Mods) -> Step {
        let at = self.active.expect("an active option");
        self.before_input();
        // One repeat: two that each acted would cancel out.
        for (pressed, repeat) in [(true, true), (false, false)] {
            let event = PhysicalInput::Key {
                key: code,
                mods,
                pressed,
                repeat,
                text: None,
                consumed_mods: Mods::default(),
            };
            let base = match &key {
                Key::Text(t) => t.chars().next(),
                Key::Command(c) => Some(*c),
                _ => None,
            };
            self.rt.physical_key_input(
                event,
                KeyEvent {
                    key: key.clone(),
                    mods,
                },
                base,
            );
            self.rt.frame(FRAME);
        }
        self.expect_active_with_selection(step, at)
    }

    fn extend_key(&mut self, step: &str, key: Key) -> Step {
        let at = self.active.expect("an active option");
        self.press(key, SHIFT);
        self.extend(at, at);
        self.expect_active_with_selection(step, at)
    }

    /// Presses option `i` with `held` down, as a person does, once it shows in the view.
    fn press_option(&mut self, step: &str, i: usize, held: Mods) -> Step {
        let name = self.name(i);
        let tree = self.settle(step)?;
        let listbox = self.listbox(step, &tree)?;
        let view = bounds(listbox);
        let found = all(listbox, |n| n["role"] == OPTION && n["name"] == name);
        self.check(&format!("{step}: one option named {name}"), 1, found.len())?;
        let at = bounds(found[0]);
        let shows = shows_in(at, view);
        self.check(
            &format!("{step}: {name} shows in the listbox's view"),
            true,
            shows,
        )?;
        let (x, y) = middle(at);
        let from = self.active.unwrap_or(i);
        self.before_input();
        self.rt.physical_input(PhysicalInput::Modifiers(held));
        self.rt.frame(FRAME);
        self.rt.pointer_move(x, y);
        self.rt.frame(FRAME);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.frame(FRAME);
        self.rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        self.rt.frame(FRAME);
        if held.shift {
            self.extend(from, i);
        } else {
            self.toggle(i);
        }
        self.expect_active_with_selection(step, i)
    }

    /// Multiple selection, by the tree's rules: Space, Enter and a press toggle an option; Shift
    /// with a move, Space, Enter or a press adds the range from the anchor to what was selected
    /// when the range began; ⌘ with a move moves without selecting; ⌘A, and Control+A on macOS,
    /// selects every enabled option, then none. Each change says the new count.
    fn multiple(&mut self) -> Step {
        let enabled = self.enabled();
        assert!(
            enabled.len() >= 3,
            "a multi-select fixture has three enabled options"
        );
        let (first, second, third) = (enabled[0], enabled[1], enabled[2]);
        let last = enabled[enabled.len() - 1];
        let space = || Key::Text(" ".into());
        self.go("Home", Key::Home, first)?;
        self.toggle_key("Space toggles the active option", space(), PLAIN)?;
        self.hold(
            "holding Space toggles it once",
            space(),
            PhysicalKeyCode::Space,
            PLAIN,
        )?;
        self.toggle_key("Enter toggles it back as Space does", Key::Enter, PLAIN)?;
        self.hold(
            "holding Enter toggles it once",
            Key::Enter,
            PhysicalKeyCode::Enter,
            PLAIN,
        )?;
        self.toggle_key("Space toggles it again", space(), PLAIN)?;
        self.go("Down", Key::Down, second)?;
        for (step, key, to) in [
            (
                "Shift+Down adds the range from the anchor",
                Key::Down,
                third,
            ),
            ("Shift+Up shrinks it toward the anchor", Key::Up, second),
            ("Shift+End", Key::End, last),
            (
                "Shift+Home turns the range past the anchor",
                Key::Home,
                first,
            ),
        ] {
            self.go_with(step, key, SHIFT, to, Moved::Extending)?;
        }
        self.go_with(
            "⌘+Down moves without selecting",
            Key::Down,
            PRIMARY,
            second,
            Moved::Preserving,
        )?;
        self.go_with("⌘+Down", Key::Down, PRIMARY, third, Moved::Preserving)?;
        self.toggle_key("Space toggles the option moved to", space(), PLAIN)?;
        self.go_with(
            "Shift+Up adds the range to what was selected",
            Key::Up,
            SHIFT,
            second,
            Moved::Extending,
        )?;
        self.go_with(
            "⌘+Shift+End adds the range too",
            Key::End,
            PRIMARY_SHIFT,
            last,
            Moved::Extending,
        )?;
        self.go_with("⌘+Home", Key::Home, PRIMARY, first, Moved::Preserving)?;
        self.extend_key("Shift+Space adds the range to the active option", space())?;
        self.go_with("⌘+End", Key::End, PRIMARY, last, Moved::Preserving)?;
        self.extend_key("Shift+Enter adds it as Shift+Space does", Key::Enter)?;
        let mut chords = vec![("⌘A", Key::Command('a'), PRIMARY)];
        if cfg!(target_os = "macos") {
            chords.push(("Control+A", Key::Text("a".into()), CONTROL));
        }
        for (chord, key, mods) in chords {
            for what in ["selects every enabled option", "again selects none"] {
                let at = self.active.expect("an active option");
                self.press(key.clone(), mods);
                self.toggle_all();
                self.expect_active_with_selection(&format!("{chord} {what}"), at)?;
                self.hold(
                    &format!("holding {chord} acts once"),
                    key.clone(),
                    PhysicalKeyCode::KeyA,
                    mods,
                )?;
            }
        }
        self.reentry("nothing selected")?;
        self.go("End", Key::End, last)?;
        self.toggle_key("Space toggles the last option", space(), PLAIN)?;
        self.go("Home", Key::Home, first)?;
        for (step, i, held) in [
            ("a press toggles an option and keeps the rest", first, PLAIN),
            (
                "a Shift-press adds the range from the anchor",
                second,
                SHIFT,
            ),
            ("a ⌘-press toggles too", second, PRIMARY),
            ("a press again toggles it back", first, PLAIN),
        ] {
            self.press_option(step, i, held)?;
        }
        self.reentry("multiple")?;
        let at = self.active.expect("an active option");
        for what in ["selects every enabled option", "again selects none"] {
            self.press(Key::Command('a'), PRIMARY);
            self.toggle_all();
            self.expect_active_with_selection(
                &format!("right after re-entry, ⌘A {what} and the active option stays"),
                at,
            )?;
        }
        Ok(())
    }
}

/// Whether `at` lies within `view` from top to bottom, give or take [`EDGE`].
fn shows_in(at: [f32; 4], view: [f32; 4]) -> bool {
    at[1] >= view[1] - EDGE && at[1] + at[3] <= view[1] + view[3] + EDGE
}
