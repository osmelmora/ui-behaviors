use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{
    ExpectedOption, FRAME, Headers, LISTBOX, OPTION, PAUSE, PatternError, PatternReport,
    SETTLE_FRAMES, TypeaheadStep, actions, all, group_rows, named, new_words, rows_at, said,
    states, with_parents,
};

const COMBOBOX: &str = "combo-box";
const BUTTON: &str = "button";
const MENU: &str = "menu";
const MENU_ITEM: &str = "menu-item";
const MENU_CHECKBOX: &str = "menu-item-check-box";
const MENU_RADIO: &str = "menu-item-radio";

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};
const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

/// What a popup fixture puts around the widget. The trigger sits between two focusable
/// sentinels, so Tab can prove it is one stop and that Tab in the popup moves on past it.
#[derive(Clone, Debug)]
pub struct PopupFixture {
    /// The trigger: a `combobox` for a select, a `button` for a menu button.
    pub trigger_key: String,
    /// The Tab stop just before the trigger, where Shift+Tab in the open popup lands.
    pub before_key: String,
    /// The Tab stop just after the trigger, where Tab in the open popup lands.
    pub after_key: String,
    /// The trigger's name, and the popup's.
    pub name: String,
    /// A pressable element the open popup doesn't cover, whose accessible name is the number
    /// of presses it has taken. It proves the press that dismisses a popup reaches nothing.
    pub outside_key: String,
    /// An element whose accessible name is the app's callback log, one line per call: the new
    /// value's option name for a select's change, the item's name for a menu's activation.
    /// Lines end at `\n` or `\r\n`, and no line break follows the last one, so a last empty
    /// line is a call: the change that left a multiple select no values.
    pub log_key: String,
}

/// A select-only combobox with at least two enabled options.
#[derive(Clone, Debug)]
pub struct SelectPattern {
    /// The trigger and what sits around it.
    pub fixture: PopupFixture,
    /// The options, in order. Whenever the list is open each option reads its place among the
    /// options, headers and separators left out, and their count, and each group header reads
    /// as a `group` around its options.
    pub options: Vec<ExpectedOption>,
    /// The value at the start, by option name: the trigger's accessibility value. May name a
    /// disabled option. `None` for a multiple select.
    pub value: Option<String>,
    /// `Some` for a multiple select, with its values at the start, by option name, in the order
    /// chosen. It may name a disabled option, or none. The list says
    /// `multiselectable` and every option holding a value reads `selected`. The trigger's value
    /// is the values' names in order, joined with ", ", as the adapter shows them without
    /// [`max_labels`](crate::Select::max_labels). A change logs one line, every value's name
    /// in order joined with ", ".
    ///
    /// Enter, Space and a press toggle an option, a new value going last, and the list stays
    /// open with focus on that option. A toggle announces nothing. Alt+Up closes without
    /// toggling, and typing on the closed trigger changes nothing, as vercel's select with
    /// `multiple` does. `closed_typeahead` is then empty.
    pub multiple: Option<Vec<String>>,
    /// A disabled select: it shows its value, is no Tab stop and can't open. Nothing else is
    /// checked.
    pub disabled: bool,
    /// Typing on the closed trigger: each step's `expect` is the new value, and the list stays
    /// closed.
    pub closed_typeahead: Vec<TypeaheadStep>,
    /// Typing in the open list, from its first enabled option: each step's `expect` is the
    /// highlighted option, and the value stays.
    pub open_typeahead: Vec<TypeaheadStep>,
    /// The option PageDown in the open list reaches from the first enabled one. PageUp from it
    /// goes back to the first.
    pub page_down_from_first: String,
}

/// A menu button with at least two items, the first and last enabled, and no submenu items:
/// a menu with those is a [`SubmenuPattern`](super::SubmenuPattern).
#[derive(Clone, Debug)]
pub struct MenuButtonPattern {
    /// The trigger and what sits around it.
    pub fixture: PopupFixture,
    /// The items, in order.
    pub items: Vec<ExpectedMenuItem>,
    /// Type-select in the open menu, from the first item: each step's `expect` is the
    /// highlighted item.
    pub typeahead: Vec<TypeaheadStep>,
}

/// One item as the user should meet it. Names must be unique in a fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedMenuItem {
    /// The item's accessible name.
    pub name: String,
    /// A disabled item still takes focus, and does nothing.
    pub enabled: bool,
    /// What the item is, which sets its role and what activating it does.
    pub kind: ExpectedMenuKind,
    /// Whether activating it closes the menu. The fixture states it, whatever the default for
    /// its kind.
    pub closes: bool,
}

/// What a menu item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedMenuKind {
    /// A plain `menuitem`: activating it checks nothing.
    Action,
    /// A `menuitemcheckbox`: activating it flips its checked state.
    Checkbox {
        /// Checked at the start.
        checked: bool,
    },
    /// Checking one unchecks the others with the same `group`.
    Radio {
        /// The name of its group.
        group: String,
        /// Checked at the start.
        checked: bool,
    },
    /// Opens a submenu of these items. Activating it invokes nothing and keeps the menu open,
    /// so its `closes` is false. [`Pattern::Submenu`](super::Pattern::Submenu) checks it.
    Submenu(Vec<ExpectedMenuItem>),
}

pub(super) fn check_select<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SelectPattern,
) -> Result<PatternReport, PatternError> {
    let index = |name: &str| {
        p.options
            .iter()
            .position(|o| o.name == name)
            .unwrap_or_else(|| panic!("fixture has no option named {name}"))
    };
    let held = match &p.multiple {
        None => Held::One(p.value.as_deref().map(index)),
        Some(values) => {
            let fixture = |observed: &str| PatternError::Assertion {
                step: "fixture: a multiple select pattern".into(),
                expected: "no `value` and no `closed_typeahead`".into(),
                observed: observed.into(),
            };
            if p.value.is_some() {
                return Err(fixture("a `value`"));
            }
            if !p.closed_typeahead.is_empty() {
                return Err(fixture("`closed_typeahead` steps"));
            }
            Held::Many(values.iter().map(|name| index(name)).collect())
        }
    };
    let mut check = SelectCheck {
        d: Driver::new(rt, &p.fixture, COMBOBOX, LISTBOX),
        p,
        held,
    };
    check.run()?;
    check.d.report.result()
}

pub(super) fn check_menu<S: 'static>(
    rt: &mut Runtime<S>,
    p: &MenuButtonPattern,
) -> Result<PatternReport, PatternError> {
    let checked =
        p.items
            .iter()
            .map(|item| match item.kind {
                ExpectedMenuKind::Action | ExpectedMenuKind::Submenu(_) => None,
                ExpectedMenuKind::Checkbox { checked }
                | ExpectedMenuKind::Radio { checked, .. } => Some(checked),
            })
            .collect();
    if let Some(submenu) = p
        .items
        .iter()
        .find(|item| matches!(item.kind, ExpectedMenuKind::Submenu(_)))
    {
        return Err(PatternError::Assertion {
            step: "fixture: the menu button pattern covers no submenu item".into(),
            expected: "a menu with submenus checked as Pattern::Submenu".into(),
            observed: format!("the submenu item {}", submenu.name),
        });
    }
    let mut check = MenuCheck {
        d: Driver::new(rt, &p.fixture, BUTTON, MENU),
        p,
        checked,
        trigger: MenuTrigger::Button,
    };
    check.run()?;
    check.d.report.result()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum MenuTrigger {
    Button,
    HorizontalBarItem,
    VerticalBarItem(Key),
}

pub(super) struct BarMenu {
    pub(super) fixture: PopupFixture,
    pub(super) items: Vec<ExpectedMenuItem>,
    pub(super) typeahead: Vec<TypeaheadStep>,
    pub(super) trigger: MenuTrigger,
    pub(super) log: Vec<String>,
}

pub(super) fn check_bar_menu<S: 'static>(
    rt: &mut Runtime<S>,
    menu: BarMenu,
) -> Result<(usize, Vec<String>), PatternError> {
    let p = MenuButtonPattern {
        fixture: menu.fixture,
        items: menu.items,
        typeahead: menu.typeahead,
    };
    let checked =
        p.items
            .iter()
            .map(|item| match item.kind {
                ExpectedMenuKind::Action | ExpectedMenuKind::Submenu(_) => None,
                ExpectedMenuKind::Checkbox { checked }
                | ExpectedMenuKind::Radio { checked, .. } => Some(checked),
            })
            .collect();
    let mut d = Driver::new(rt, &p.fixture, MENU_ITEM, MENU);
    d.inert_while_open = false;
    d.log = menu.log;
    let mut check = MenuCheck {
        d,
        p: &p,
        checked,
        trigger: menu.trigger,
    };
    check.run()?;
    Ok((check.d.report.assertions, check.d.log))
}

struct Driver<'a, S: 'static> {
    rt: &'a mut Runtime<S>,
    fixture: &'a PopupFixture,
    trigger_role: &'static str,
    popup_role: &'static str,
    inert_while_open: bool,
    report: PatternReport,
    log: Vec<String>,
}

struct Focus {
    item: Option<String>,
    key: Option<String>,
    ring: bool,
}

impl<'a, S: 'static> Driver<'a, S> {
    fn new(
        rt: &'a mut Runtime<S>,
        fixture: &'a PopupFixture,
        trigger_role: &'static str,
        popup_role: &'static str,
    ) -> Self {
        Driver {
            rt,
            fixture,
            trigger_role,
            popup_role,
            inert_while_open: true,
            report: PatternReport {
                assertions: 0,
                unsupported: Vec::new(),
            },
            log: Vec::new(),
        }
    }

    fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        step: &str,
        expected: T,
        observed: T,
    ) -> Result<(), PatternError> {
        self.report.assertions += 1;
        if expected == observed {
            return Ok(());
        }
        Err(PatternError::Assertion {
            step: step.to_owned(),
            expected: format!("{expected:?}"),
            observed: format!("{observed:?}"),
        })
    }

    fn settle(&mut self, step: &str) -> Result<Value, PatternError> {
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

    fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.rt.frame(FRAME);
    }

    fn focus_trigger(&mut self) {
        let key = self.fixture.trigger_key.clone();
        self.rt.update(move |_, tx| tx.focus(key, true));
        self.rt.frame(FRAME);
    }

    fn click(&mut self, node: &Value) {
        let b: Vec<f32> = node["bounds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_f64())
            .map(|v| v as f32)
            .collect();
        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.frame(FRAME);
    }

    fn keyed<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
        key: &str,
    ) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| n["key"] == key);
        self.check(&format!("{step}: one element keyed {key}"), 1, found.len())?;
        Ok(found[0])
    }

    fn popups<'t>(&self, tree: &'t Value) -> Vec<&'t Value> {
        all(tree, |n| n["role"] == self.popup_role)
            .into_iter()
            .filter(|n| n["name"] == self.fixture.name.as_str())
            .collect()
    }

    fn closed(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.settle(step)?;
        let f = self.fixture;
        let trigger = self.keyed(step, &tree, &f.trigger_key)?;
        self.check(
            &format!("{step}: trigger role"),
            self.trigger_role,
            trigger["role"].as_str().unwrap_or_default(),
        )?;
        self.check(
            &format!("{step}: trigger name"),
            f.name.as_str(),
            trigger["name"].as_str().unwrap_or_default(),
        )?;
        self.check(
            &format!("{step}: trigger is collapsed"),
            true,
            states(trigger).contains(&"collapsed"),
        )?;
        self.check(
            &format!("{step}: no popup in the tree"),
            0,
            self.popups(&tree).len(),
        )?;
        self.logged(step, &tree)?;
        Ok(tree)
    }

    fn open(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.settle(step)?;
        let popups = self.popups(&tree);
        self.check(
            &format!(
                "{step}: one {} named {}",
                self.popup_role, self.fixture.name
            ),
            1,
            popups.len(),
        )?;
        let popup: Vec<String> = popups[0]["key"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        let f = self.fixture;
        let trigger = self.keyed(step, &tree, &f.trigger_key)?;
        self.check(
            &format!("{step}: trigger role"),
            self.trigger_role,
            trigger["role"].as_str().unwrap_or_default(),
        )?;
        self.check(
            &format!("{step}: trigger is expanded"),
            true,
            states(trigger).contains(&"expanded"),
        )?;
        self.check(
            &format!("{step}: the trigger controls the popup"),
            popup,
            named(trigger, "controls"),
        )?;
        // The popup is modal. Rune keeps its trigger in the tree, readable but inert, and a
        // menubar's item, inside the bar that holds the modal, live.
        self.check(
            &format!("{step}: the popup leaves the trigger inert"),
            self.inert_while_open,
            actions(trigger).is_empty(),
        )?;
        Ok(tree)
    }

    fn focus(&mut self, step: &str, tree: &Value) -> Result<Focus, PatternError> {
        let in_tree: Vec<&Value> = all(tree, |n| states(n).contains(&"focused"));
        let elements: Vec<_> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .collect();
        self.check(
            &format!("{step}: elements() and the tree agree on focus"),
            elements
                .iter()
                .map(|e| e.key.as_deref())
                .collect::<Vec<_>>(),
            in_tree.iter().map(|n| n["key"].as_str()).collect(),
        )?;
        let node = in_tree.first().copied();
        let popup = self.popups(tree).first().copied();
        let item = match (popup, node) {
            (Some(popup), Some(node))
                if !std::ptr::eq(popup, node)
                    && all(popup, |n| std::ptr::eq(n, node)).len() == 1 =>
            {
                node["name"].as_str().map(String::from)
            }
            _ => None,
        };
        Ok(Focus {
            item,
            key: node.and_then(|n| n["key"].as_str().map(String::from)),
            ring: elements.first().is_some_and(|e| e.focus_visible),
        })
    }

    fn focused_item(
        &mut self,
        step: &str,
        tree: &Value,
        name: &str,
        ring: bool,
    ) -> Result<(), PatternError> {
        let focus = self.focus(step, tree)?;
        self.check(
            &format!("{step}: focused item"),
            Some(name),
            focus.item.as_deref(),
        )?;
        self.check(&format!("{step}: focus ring"), ring, focus.ring)
    }

    fn focused_key(&mut self, step: &str, tree: &Value, key: &str) -> Result<(), PatternError> {
        let focus = self.focus(step, tree)?;
        self.check(&format!("{step}: focus"), Some(key), focus.key.as_deref())
    }

    fn focused_trigger(
        &mut self,
        step: &str,
        tree: &Value,
        ring: bool,
    ) -> Result<(), PatternError> {
        let focus = self.focus(step, tree)?;
        self.check(
            &format!("{step}: focus is on the trigger"),
            Some(self.fixture.trigger_key.as_str()),
            focus.key.as_deref(),
        )?;
        self.check(&format!("{step}: focus ring"), ring, focus.ring)
    }

    fn logged(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let f = self.fixture;
        let node = self.keyed(step, tree, &f.log_key)?;
        let observed = log_lines(node["name"].as_str().unwrap_or_default());
        let expected = log_lines(&self.log.join("\n"));
        self.check(
            &format!("{step}: the app's callback log"),
            expected,
            observed,
        )
    }

    fn outside_presses(&mut self, step: &str, tree: &Value) -> Result<u64, PatternError> {
        let f = self.fixture;
        let node = self.keyed(step, tree, &f.outside_key)?;
        let count = node["name"].as_str().and_then(|n| n.parse().ok());
        self.check(
            &format!("{step}: the outside element's name is a count"),
            true,
            count.is_some(),
        )?;
        Ok(count.unwrap_or_default())
    }

    fn tab_stop(&mut self) -> Result<(), PatternError> {
        let f = self.fixture;
        let before = f.before_key.clone();
        self.rt.update(move |_, tx| tx.focus(before, true));
        self.rt.frame(FRAME);
        let stops = [
            ("Tab from the sentinel before", false, &f.trigger_key),
            ("a second Tab leaves: one Tab stop", false, &f.after_key),
            ("Shift+Tab returns to the trigger", true, &f.trigger_key),
            (
                "a second Shift+Tab leaves: one Tab stop",
                true,
                &f.before_key,
            ),
        ];
        for (step, shift, key) in stops {
            self.press(Key::Tab, if shift { SHIFT } else { PLAIN });
            let tree = self.closed(step)?;
            self.focused_key(step, &tree, key)?;
        }
        Ok(())
    }

    fn tab_closes(
        &mut self,
        mut open_with_highlight: impl FnMut(&mut Self) -> Result<(), PatternError>,
    ) -> Result<(), PatternError> {
        let f = self.fixture;
        for (step, mods, key) in [
            ("Tab in the popup", PLAIN, &f.after_key),
            ("Shift+Tab in the popup", SHIFT, &f.before_key),
        ] {
            self.focus_trigger();
            open_with_highlight(self)?;
            self.press(Key::Tab, mods);
            let tree = self.closed(step)?;
            self.focused_key(step, &tree, key)?;
        }
        Ok(())
    }

    /// `closed` is the tree before the popup opened: the modal hides the outside element.
    fn outside_press(&mut self, closed: &Value) -> Result<(), PatternError> {
        let f = self.fixture;
        let step = "a press outside";
        let before = self.outside_presses(step, closed)?;
        let outside = self.keyed(step, closed, &f.outside_key)?.clone();
        self.click(&outside);
        let tree = self.closed(step)?;
        let after = self.outside_presses(step, &tree)?;
        self.check(&format!("{step}: it reached nothing"), before, after)?;
        self.click(&outside);
        let step = "a second press outside";
        let tree = self.closed(step)?;
        let after = self.outside_presses(step, &tree)?;
        self.check(&format!("{step}: it lands"), before + 1, after)
    }
}

// `str::lines` would drop a last empty line, the call that left a multiple select no values.
fn log_lines(log: &str) -> Vec<String> {
    (log.split('\n'))
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect()
}

struct Neighbor {
    option: usize,
    arrow: Key,
}

enum Held {
    One(Option<usize>),
    Many(Vec<usize>),
}

struct SelectCheck<'a, S: 'static> {
    d: Driver<'a, S>,
    p: &'a SelectPattern,
    held: Held,
}

impl<'a, S: 'static> SelectCheck<'a, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let tree = self.closed("closed")?;
        let f = &self.p.fixture;
        let trigger = self.d.keyed("closed", &tree, &f.trigger_key)?;
        self.d.check(
            "trigger hasPopup",
            "listbox",
            trigger["hasPopup"].as_str().unwrap_or_default(),
        )?;
        if self.p.disabled {
            return self.cannot_open(&tree);
        }
        self.d.tab_stop()?;
        match self.held {
            Held::One(_) => self.closed_typeahead()?,
            Held::Many(_) => self.closed_typing_changes_nothing()?,
        }
        self.opening_keys()?;
        self.structure_and_navigation()?;
        match self.held {
            Held::One(_) => self.choosing()?,
            Held::Many(_) => self.toggling()?,
        }
        self.d.focus_trigger();
        let away = self.beside(self.landing());
        let p = self.p;
        self.d.tab_closes(|d| {
            d.press(Key::Down, PLAIN);
            d.press(away.arrow.clone(), PLAIN);
            let tree = d.open("moving the highlight before Tab")?;
            d.focused_item(
                "moving the highlight before Tab",
                &tree,
                &p.options[away.option].name,
                true,
            )
        })?;
        self.closed("after Tab closed the list")?;
        match self.held {
            Held::One(_) => self.pointer(),
            Held::Many(_) => self.pointer_toggles(),
        }
    }

    fn name(&self, i: usize) -> &'a str {
        let p: &'a SelectPattern = self.p;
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

    fn landing(&self) -> usize {
        let value = match &self.held {
            Held::One(value) => value.filter(|&i| self.p.options[i].enabled),
            Held::Many(_) => self.enabled().into_iter().find(|&i| self.holds(i)),
        };
        value.unwrap_or(self.enabled()[0])
    }

    fn holds(&self, i: usize) -> bool {
        match &self.held {
            Held::One(value) => *value == Some(i),
            Held::Many(values) => values.contains(&i),
        }
    }

    fn shown(&self) -> Option<String> {
        match &self.held {
            Held::One(value) => value.map(|i| self.name(i).to_owned()),
            Held::Many(values) if values.is_empty() => None,
            Held::Many(values) => {
                let names: Vec<&str> = values.iter().map(|&i| self.name(i)).collect();
                Some(names.join(", "))
            }
        }
    }

    fn selected_names(&self) -> Vec<&'a str> {
        (0..self.p.options.len())
            .filter(|&i| self.holds(i))
            .map(|i| self.name(i))
            .collect()
    }

    fn toggle(&mut self, i: usize) {
        let Held::Many(values) = &mut self.held else {
            unreachable!("only a multiple select toggles")
        };
        match values.iter().position(|&v| v == i) {
            Some(at) => {
                values.remove(at);
            }
            None => values.push(i),
        }
    }

    fn check_toggle(
        &mut self,
        step: &str,
        i: usize,
        ring: bool,
        act: impl FnOnce(&mut Driver<'a, S>),
    ) -> Result<(), PatternError> {
        let before = said(&self.d.rt.accessibility_json());
        act(&mut self.d);
        self.toggle(i);
        self.d.log.push(self.shown().unwrap_or_default());
        let tree = self.open(step, i, ring)?;
        self.d.check(
            &format!("{step}: announced"),
            None,
            new_words(said(&tree), &before),
        )
    }

    fn beside(&self, from: usize) -> Neighbor {
        let enabled = self.enabled();
        let at = enabled
            .iter()
            .position(|&i| i == from)
            .expect("from is enabled");
        match enabled.get(at + 1) {
            Some(&next) => Neighbor {
                option: next,
                arrow: Key::Down,
            },
            None => Neighbor {
                option: enabled[at - 1],
                arrow: Key::Up,
            },
        }
    }

    fn closed(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.d.closed(step)?;
        let trigger = self.d.keyed(step, &tree, &self.p.fixture.trigger_key)?;
        self.d.check(
            &format!("{step}: the trigger shows the value"),
            self.shown().as_deref(),
            trigger["value"].as_str(),
        )?;
        Ok(tree)
    }

    fn open(&mut self, step: &str, at: usize, ring: bool) -> Result<Value, PatternError> {
        let tree = self.opened(step)?;
        self.d.focused_item(step, &tree, self.name(at), ring)?;
        Ok(tree)
    }

    fn opened(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.d.open(step)?;
        let trigger = self.d.keyed(step, &tree, &self.p.fixture.trigger_key)?;
        self.d.check(
            &format!("{step}: the trigger shows the value"),
            self.shown().as_deref(),
            trigger["value"].as_str(),
        )?;
        let list = self.d.popups(&tree)[0];
        self.rows(step, list)?;
        self.d.check(
            &format!("{step}: listbox multiselectable"),
            matches!(self.held, Held::Many(_)),
            states(list).contains(&"multiselectable"),
        )?;
        let options = all(list, |n| n["role"] == OPTION);
        let reading = |state: fn(&[&str]) -> bool| -> Vec<&str> {
            (options.iter())
                .filter(|o| state(&states(o)))
                .filter_map(|o| o["name"].as_str())
                .collect()
        };
        self.d.check(
            &format!("{step}: selected options"),
            self.selected_names(),
            reading(|states| states.contains(&"selected")),
        )?;
        let checkable = reading(|states| {
            (states.iter()).any(|state| ["checked", "unchecked", "mixed"].contains(state))
        });
        self.d.check(
            &format!("{step}: options reading a checked state"),
            Vec::<&str>::new(),
            checkable,
        )?;
        Ok(tree)
    }

    fn rows(&mut self, step: &str, list: &Value) -> Result<(), PatternError> {
        let held = group_rows(list, &self.p.options, Headers::Groups);
        self.d.report.assertions += rows_at(step, held)?;
        let n = self.p.options.len() as u64;
        for (option, parent) in with_parents(list, |n| n["role"] == OPTION) {
            let name = option["name"].as_str().unwrap_or_default();
            let place = self.index(name) as u64 + 1;
            let read = option["position"].as_u64();
            self.d
                .check(&format!("{step}: {name}: position"), Some(place), read)?;
            let size = parent.and_then(|p| p["setSize"].as_u64());
            self.d.check(
                &format!("{step}: {name}: set size on its parent"),
                Some(n),
                size,
            )?;
        }
        Ok(())
    }

    fn cannot_open(&mut self, closed: &Value) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let trigger = self.d.keyed("disabled", closed, &f.trigger_key)?.clone();
        self.d.check(
            "a disabled select reads as disabled",
            true,
            states(&trigger).contains(&"disabled"),
        )?;
        let before = f.before_key.clone();
        self.d.rt.update(move |_, tx| tx.focus(before, true));
        self.d.rt.frame(FRAME);
        self.d.press(Key::Tab, PLAIN);
        let tree = self.closed("Tab past a disabled select")?;
        self.d
            .focused_key("Tab past a disabled select", &tree, &f.after_key)?;
        self.d.click(&trigger);
        self.closed("a press on a disabled select")?;
        Ok(())
    }

    fn closed_typeahead(&mut self) -> Result<(), PatternError> {
        self.d.focus_trigger();
        let p = self.p;
        for step in &p.closed_typeahead {
            if step.after_pause {
                self.d.rt.frame(PAUSE);
            }
            self.d.press(Key::Text(step.text.clone()), PLAIN);
            let to = self.index(&step.expect);
            if !self.holds(to) {
                self.held = Held::One(Some(to));
                self.d.log.push(step.expect.clone());
            }
            let label = format!("typing {:?} on the closed trigger", step.text);
            let tree = self.closed(&label)?;
            self.d.focused_trigger(&label, &tree, true)?;
        }
        Ok(())
    }

    fn opening_keys(&mut self) -> Result<(), PatternError> {
        let enabled = self.enabled();
        let (first, last) = (enabled[0], enabled[enabled.len() - 1]);
        let value = self.landing();
        let keys = [
            ("Down", Key::Down, PLAIN, value),
            ("Up", Key::Up, PLAIN, value),
            ("Enter", Key::Enter, PLAIN, value),
            ("Space", Key::Text(" ".into()), PLAIN, value),
            ("Alt+Down", Key::Down, ALT, value),
            ("Home", Key::Home, PLAIN, first),
            ("End", Key::End, PLAIN, last),
        ];
        for (name, key, mods, at) in keys {
            self.d.focus_trigger();
            self.d.press(key, mods);
            self.open(&format!("{name} opens the list"), at, true)?;
            self.d.press(Key::Escape, PLAIN);
            let step = format!("Escape after {name}");
            let tree = self.closed(&step)?;
            self.d.focused_trigger(&step, &tree, true)?;
        }
        Ok(())
    }

    fn structure_and_navigation(&mut self) -> Result<(), PatternError> {
        self.d.focus_trigger();
        self.d.press(Key::Down, PLAIN);
        let tree = self.open("structure", self.landing(), true)?;
        let list = self.d.popups(&tree)[0];
        let options = with_parents(list, |n| n["role"] == OPTION);
        let names: Vec<&str> = options
            .iter()
            .map(|(o, _)| o["name"].as_str().unwrap_or_default())
            .collect();
        let expected: Vec<&str> = self.p.options.iter().map(|o| o.name.as_str()).collect();
        self.d.check("option names, in order", expected, names)?;
        let n = self.p.options.len();
        for (i, (option, parent)) in options.iter().enumerate() {
            let name = self.name(i);
            let states = states(option);
            self.d.check(
                &format!("{name}: position"),
                Some(i as u64 + 1),
                option["position"].as_u64(),
            )?;
            self.d.check(
                &format!("{name}: set size on its parent"),
                Some(n as u64),
                parent.and_then(|p| p["setSize"].as_u64()),
            )?;
            self.d.check(
                &format!("{name}: disabled"),
                !self.p.options[i].enabled,
                states.contains(&"disabled"),
            )?;
            self.d.check(
                &format!("{name}: selected state"),
                if self.holds(i) {
                    "selected"
                } else {
                    "unselected"
                },
                states
                    .iter()
                    .copied()
                    .find(|s| ["selected", "unselected"].contains(s))
                    .unwrap_or("neither"),
            )?;
        }

        let enabled = self.enabled();
        let (first, last) = (enabled[0], enabled[enabled.len() - 1]);
        let moves = [
            ("Home", Key::Home, first),
            ("Down skips disabled options", Key::Down, enabled[1]),
            ("Up", Key::Up, first),
            ("End", Key::End, last),
            (
                "Up skips disabled options",
                Key::Up,
                enabled[enabled.len() - 2],
            ),
            ("Home", Key::Home, first),
            (
                "PageDown from the first",
                Key::PageDown,
                self.index(&self.p.page_down_from_first),
            ),
            ("PageUp back to the first", Key::PageUp, first),
        ];
        for (step, key, at) in moves {
            self.d.press(key, PLAIN);
            self.open(step, at, true)?;
        }
        let p = self.p;
        for step in &p.open_typeahead {
            if step.after_pause {
                self.d.rt.frame(PAUSE);
            }
            self.d.press(Key::Text(step.text.clone()), PLAIN);
            let at = self.index(&step.expect);
            self.open(&format!("typing {:?} in the list", step.text), at, true)?;
        }
        self.d.press(Key::Escape, PLAIN);
        self.closed("Escape after navigating")?;
        Ok(())
    }

    fn choosing(&mut self) -> Result<(), PatternError> {
        let keys = [
            ("Enter", Key::Enter, PLAIN),
            ("Space", Key::Text(" ".into()), PLAIN),
            ("Alt+Up", Key::Up, ALT),
        ];
        for (name, key, mods) in keys {
            self.d.focus_trigger();
            self.d.press(Key::Down, PLAIN);
            let Neighbor { option: to, arrow } = self.beside(self.landing());
            self.d.press(arrow, PLAIN);
            self.open(&format!("before {name} chooses"), to, true)?;
            self.d.press(key, mods);
            self.held = Held::One(Some(to));
            self.d.log.push(self.name(to).to_owned());
            let step = format!("{name} chooses the highlighted option");
            let tree = self.closed(&step)?;
            self.d.focused_trigger(&step, &tree, true)?;
            self.d.press(Key::Down, PLAIN);
            self.open(&format!("reopening after {name}"), to, true)?;
            self.d.press(Key::Escape, PLAIN);
            self.closed(&format!("Escape after reopening after {name}"))?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let closed = self.closed("before the pointer")?;
        let trigger = self
            .d
            .keyed("before the pointer", &closed, &self.p.fixture.trigger_key)?
            .clone();
        self.d.click(&trigger);
        self.open("a press on the trigger opens", self.landing(), false)?;
        self.d.outside_press(&closed)?;
        self.closed("after the presses outside")?;

        self.d.click(&trigger);
        let step = "a press on a disabled option";
        let tree = self.open("a press on the trigger opens again", self.landing(), false)?;
        let option = |name: &str| {
            all(&tree, |n| n["role"] == OPTION)
                .into_iter()
                .find(|o| o["name"] == name)
                .cloned()
                .unwrap_or_else(|| panic!("no option named {name}"))
        };
        if let Some(disabled) = (0..self.p.options.len()).find(|&i| !self.p.options[i].enabled) {
            self.d.click(&option(self.name(disabled)));
            let tree = self.d.open(step)?;
            let selected = all(&tree, |n| states(n).contains(&"selected")).len();
            self.d.check(
                &format!("{step}: the value's option is still the selected one"),
                self.selected_names().len(),
                selected,
            )?;
        }
        let to = self.beside(self.landing()).option;
        self.d.click(&option(self.name(to)));
        self.held = Held::One(Some(to));
        self.d.log.push(self.name(to).to_owned());
        self.closed("a press on an option chooses it")?;
        Ok(())
    }

    fn closed_typing_changes_nothing(&mut self) -> Result<(), PatternError> {
        self.d.focus_trigger();
        let letter: String = self.name(self.enabled()[0]).chars().take(1).collect();
        self.d.press(Key::Text(letter.clone()), PLAIN);
        let step = format!("typing {letter:?} on a multiple select's closed trigger");
        let tree = self.closed(&step)?;
        self.d.focused_trigger(&step, &tree, true)
    }

    fn toggling(&mut self) -> Result<(), PatternError> {
        let keys = [("Enter", Key::Enter), ("Space", Key::Text(" ".into()))];
        for (name, key) in keys {
            let from = self.landing();
            let Neighbor { option: to, arrow } = self.beside(from);
            let back = if arrow == Key::Down {
                Key::Up
            } else {
                Key::Down
            };
            self.d.focus_trigger();
            self.d.press(Key::Down, PLAIN);
            self.open(&format!("{name}: the list opens"), from, true)?;
            self.d.press(arrow, PLAIN);
            self.open(&format!("{name}: on the option beside"), to, true)?;
            let step = format!("{name} toggles {}", self.name(to));
            self.check_toggle(&step, to, true, |d| d.press(key.clone(), PLAIN))?;
            self.d.press(back, PLAIN);
            self.open(&format!("{name}: back on {}", self.name(from)), from, true)?;
            let step = format!("{name} toggles {}", self.name(from));
            self.check_toggle(&step, from, true, |d| d.press(key, PLAIN))?;
            self.d.press(Key::Escape, PLAIN);
            let step = format!("Escape after {name} toggled");
            let tree = self.closed(&step)?;
            self.d.focused_trigger(&step, &tree, true)?;
        }
        let Neighbor { option: to, arrow } = self.beside(self.landing());
        self.d.focus_trigger();
        self.d.press(Key::Down, PLAIN);
        self.d.press(arrow, PLAIN);
        self.open("before Alt+Up", to, true)?;
        self.d.press(Key::Up, ALT);
        let step = "Alt+Up closes without toggling";
        let tree = self.closed(step)?;
        self.d.focused_trigger(step, &tree, true)
    }

    fn pointer_toggles(&mut self) -> Result<(), PatternError> {
        let closed = self.closed("before the pointer")?;
        let trigger = self
            .d
            .keyed("before the pointer", &closed, &self.p.fixture.trigger_key)?
            .clone();
        self.d.click(&trigger);
        self.open("a press on the trigger opens", self.landing(), false)?;
        self.d.outside_press(&closed)?;
        self.closed("after the presses outside")?;

        self.d.click(&trigger);
        let from = self.landing();
        let tree = self.open("a press on the trigger opens again", from, false)?;
        let option = |tree: &Value, name: &str| {
            all(tree, |n| n["role"] == OPTION)
                .into_iter()
                .find(|o| o["name"] == name)
                .cloned()
                .unwrap_or_else(|| panic!("no option named {name}"))
        };
        if let Some(disabled) = (0..self.p.options.len()).find(|&i| !self.p.options[i].enabled) {
            self.d.click(&option(&tree, self.name(disabled)));
            self.opened("a press on a disabled option")?;
        }
        let to = self.beside(from).option;
        for at in [to, from] {
            let tree = self.opened("before a press on an option")?;
            let pressed = option(&tree, self.name(at));
            let step = format!("a press toggles {}", self.name(at));
            self.check_toggle(&step, at, false, |d| d.click(&pressed))?;
        }
        self.d.press(Key::Escape, PLAIN);
        self.closed("Escape after the presses toggled")?;
        Ok(())
    }
}

struct MenuCheck<'a, S: 'static> {
    d: Driver<'a, S>,
    p: &'a MenuButtonPattern,
    checked: Vec<Option<bool>>,
    trigger: MenuTrigger,
}

impl<'a, S: 'static> MenuCheck<'a, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let tree = self.d.closed("closed")?;
        let trigger = self.d.keyed("closed", &tree, &self.p.fixture.trigger_key)?;
        self.d.check(
            "trigger hasPopup",
            "menu",
            trigger["hasPopup"].as_str().unwrap_or_default(),
        )?;
        self.d.tab_stop()?;
        self.opening_keys()?;
        self.navigation()?;
        self.disabled_items()?;
        self.typeahead()?;
        self.activation()?;
        self.d.tab_closes(|d| {
            d.press(Key::Enter, PLAIN);
            d.open("before Tab").map(|_| ())
        })?;
        self.pointer()
    }

    fn name(&self, i: usize) -> &'a str {
        let p: &'a MenuButtonPattern = self.p;
        &p.items[i].name
    }

    fn index(&self, name: &str) -> usize {
        self.p
            .items
            .iter()
            .position(|item| item.name == name)
            .unwrap_or_else(|| panic!("fixture has no item named {name}"))
    }

    fn last(&self) -> usize {
        self.p.items.len() - 1
    }

    fn activates(&self, i: usize) -> bool {
        let item = &self.p.items[i];
        item.enabled && !matches!(item.kind, ExpectedMenuKind::Submenu(_))
    }

    fn open(&mut self, step: &str, at: usize, ring: bool) -> Result<Value, PatternError> {
        let tree = self.d.open(step)?;
        self.d.focused_item(step, &tree, self.name(at), ring)?;
        self.structure(step, &tree)?;
        Ok(tree)
    }

    fn structure(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let menu = self.d.popups(tree)[0];
        let items = with_parents(menu, |n| {
            [MENU_ITEM, MENU_CHECKBOX, MENU_RADIO].contains(&n["role"].as_str().unwrap_or_default())
        });
        let names: Vec<&str> = items
            .iter()
            .map(|(item, _)| item["name"].as_str().unwrap_or_default())
            .collect();
        let expected: Vec<&str> = self.p.items.iter().map(|item| item.name.as_str()).collect();
        self.d
            .check(&format!("{step}: item names, in order"), expected, names)?;
        let n = self.p.items.len();
        for (i, (item, parent)) in items.iter().enumerate() {
            let name = self.name(i);
            let states = states(item);
            let role = match self.p.items[i].kind {
                ExpectedMenuKind::Action | ExpectedMenuKind::Submenu(_) => MENU_ITEM,
                ExpectedMenuKind::Checkbox { .. } => MENU_CHECKBOX,
                ExpectedMenuKind::Radio { .. } => MENU_RADIO,
            };
            self.d.check(
                &format!("{step}: {name}: role"),
                role,
                item["role"].as_str().unwrap_or_default(),
            )?;
            self.d.check(
                &format!("{step}: {name}: position"),
                Some(i as u64 + 1),
                item["position"].as_u64(),
            )?;
            self.d.check(
                &format!("{step}: {name}: set size on its parent"),
                Some(n as u64),
                parent.and_then(|p| p["setSize"].as_u64()),
            )?;
            self.d.check(
                &format!("{step}: {name}: disabled"),
                !self.p.items[i].enabled,
                states.contains(&"disabled"),
            )?;
            let checked = match (states.contains(&"checked"), states.contains(&"unchecked")) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            };
            self.d.check(
                &format!("{step}: {name}: checked state"),
                self.checked[i],
                checked,
            )?;
        }
        Ok(())
    }

    fn opening_keys(&mut self) -> Result<(), PatternError> {
        let mut keys = vec![
            ("Enter", Key::Enter, 0),
            ("Space", Key::Text(" ".into()), 0),
            ("Down", Key::Down, 0),
            ("Up", Key::Up, self.last()),
        ];
        if let MenuTrigger::VerticalBarItem(toward) = &self.trigger {
            keys.truncate(2);
            keys.push(("the arrow toward the menu", toward.clone(), 0));
        }
        for (name, key, at) in keys {
            self.d.focus_trigger();
            self.d.press(key, PLAIN);
            self.open(&format!("{name} opens the menu"), at, true)?;
            self.d.press(Key::Escape, PLAIN);
            let step = format!("Escape after {name}");
            let tree = self.d.closed(&step)?;
            self.d.focused_trigger(&step, &tree, true)?;
        }
        Ok(())
    }

    fn go_to(&mut self, step: &str, at: usize) -> Result<Value, PatternError> {
        let tree = self.d.settle(step)?;
        if self.d.popups(&tree).is_empty() {
            self.d.focus_trigger();
            self.d.press(Key::Enter, PLAIN);
        }
        self.d.press(Key::Home, PLAIN);
        for _ in 0..at {
            self.d.press(Key::Down, PLAIN);
        }
        self.open(step, at, true)
    }

    fn navigation(&mut self) -> Result<(), PatternError> {
        let last = self.last();
        self.go_to("Home", 0)?;
        let moves = [
            ("Up wraps from the first item", Key::Up, last),
            ("Down wraps from the last item", Key::Down, 0),
            ("End", Key::End, last),
            ("Home", Key::Home, 0),
        ];
        for (step, key, at) in moves {
            self.d.press(key, PLAIN);
            self.open(step, at, true)?;
        }
        for at in 1..=last {
            self.d.press(Key::Down, PLAIN);
            self.open("Down visits every item, disabled ones too", at, true)?;
        }
        Ok(())
    }

    fn disabled_items(&mut self) -> Result<(), PatternError> {
        for at in (0..self.p.items.len()).filter(|&i| !self.p.items[i].enabled) {
            self.go_to("a disabled item takes focus", at)?;
            for (name, key) in [("Enter", Key::Enter), ("Space", Key::Text(" ".into()))] {
                self.d.press(key, PLAIN);
                self.open(&format!("{name} on a disabled item does nothing"), at, true)?;
            }
        }
        Ok(())
    }

    fn typeahead(&mut self) -> Result<(), PatternError> {
        self.go_to("Home before typing", 0)?;
        let p = self.p;
        for step in &p.typeahead {
            if step.after_pause {
                self.d.rt.frame(PAUSE);
            }
            self.d.press(Key::Text(step.text.clone()), PLAIN);
            let at = self.index(&step.expect);
            self.open(&format!("typing {:?} in the menu", step.text), at, true)?;
        }
        Ok(())
    }

    fn expect_activation(&mut self, at: usize) {
        self.d.log.push(self.name(at).to_owned());
        match &self.p.items[at].kind {
            ExpectedMenuKind::Action | ExpectedMenuKind::Submenu(_) => {}
            ExpectedMenuKind::Checkbox { .. } => {
                self.checked[at] = self.checked[at].map(|checked| !checked)
            }
            ExpectedMenuKind::Radio { group, .. } => {
                for (i, item) in self.p.items.iter().enumerate() {
                    if matches!(&item.kind, ExpectedMenuKind::Radio { group: g, .. } if g == group)
                    {
                        self.checked[i] = Some(i == at);
                    }
                }
            }
        }
    }

    fn activation(&mut self) -> Result<(), PatternError> {
        for (name, key) in [("Enter", Key::Enter), ("Space", Key::Text(" ".into()))] {
            let activated: Vec<usize> = (0..self.p.items.len())
                .filter(|&i| self.activates(i))
                .collect();
            for at in activated {
                let item = self.name(at);
                self.go_to(&format!("moving to {item}"), at)?;
                self.d.press(key.clone(), PLAIN);
                self.expect_activation(at);
                let step = format!("{name} on {item}");
                if self.p.items[at].closes {
                    let tree = self.d.closed(&step)?;
                    self.d.focused_trigger(&step, &tree, true)?;
                    self.go_to(&format!("reopening after {step}"), at)?;
                } else {
                    self.open(&step, at, true)?;
                }
            }
        }
        self.submenus_open_without_a_call()?;
        self.d.press(Key::Escape, PLAIN);
        self.d.closed("Escape after activating").map(|_| ())
    }

    fn submenus_open_without_a_call(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        for (at, item) in p.items.iter().enumerate() {
            let ExpectedMenuKind::Submenu(sub) = &item.kind else {
                continue;
            };
            let Some(first) = sub.iter().find(|sub| sub.enabled).filter(|_| item.enabled) else {
                continue;
            };
            self.go_to(&format!("moving to {}", item.name), at)?;
            self.d.press(Key::Enter, PLAIN);
            let step = format!("Enter on {} opens its submenu", item.name);
            let tree = self.d.open(&step)?;
            let submenus = all(&tree, |n| {
                n["role"] == MENU && n["name"] == item.name.as_str()
            });
            self.d
                .check(&format!("{step}: the submenu, by name"), 1, submenus.len())?;
            let focus = all(&tree, |n| {
                n["name"] == first.name.as_str()
                    && [MENU_ITEM, MENU_CHECKBOX, MENU_RADIO]
                        .contains(&n["role"].as_str().unwrap_or_default())
            });
            let first_key = focus
                .first()
                .and_then(|n| n["key"].as_str())
                .unwrap_or_default();
            let first_key = first_key.to_owned();
            self.d.focused_key(&step, &tree, &first_key)?;
            self.d.press(Key::Escape, PLAIN);
            self.open(&format!("Escape in {}'s submenu", item.name), at, true)?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let closed = self.d.closed("before the pointer")?;
        let trigger = self
            .d
            .keyed("before the pointer", &closed, &self.p.fixture.trigger_key)?
            .clone();
        self.d.click(&trigger);
        let tree = self.d.open("a press on the trigger opens")?;
        self.structure("a press on the trigger opens", &tree)?;
        self.d.click(&trigger);
        self.d.closed("a press on the open trigger closes")?;
        self.d.rt.frame(FRAME);
        self.d.closed("and it stays closed")?;

        self.d.click(&trigger);
        self.d.open("a press on the trigger opens again")?;
        self.d.outside_press(&closed)?;

        self.d.click(&trigger);
        let tree = self.d.open("a press on the trigger opens a third time")?;
        let item = |name: &str| {
            all(&tree, |n| n["name"] == name)
                .first()
                .map(|n| (*n).clone())
                .unwrap_or_else(|| panic!("no item named {name}"))
        };
        if let Some(disabled) = (0..self.p.items.len()).find(|&i| !self.p.items[i].enabled) {
            self.d.click(&item(self.name(disabled)));
            let step = "a press on a disabled item does nothing";
            let tree = self.d.open(step)?;
            self.structure(step, &tree)?;
        }
        let pressed = (0..self.p.items.len())
            .find(|&i| self.activates(i) && self.p.items[i].closes)
            .or_else(|| (0..self.p.items.len()).find(|&i| self.activates(i)));
        let Some(at) = pressed else {
            return Ok(());
        };
        self.d.click(&item(self.name(at)));
        self.expect_activation(at);
        let step = format!("a press on {}", self.name(at));
        if self.p.items[at].closes {
            let tree = self.d.closed(&step)?;
            self.d
                .focused_key(&step, &tree, &self.p.fixture.trigger_key)
        } else {
            let tree = self.d.open(&step)?;
            self.structure(&step, &tree)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::log_lines;

    #[test]
    fn a_log_reads_one_call_per_line_and_a_last_empty_line_as_a_call() {
        assert_eq!(log_lines("Cut\r\nHidden\nWrap"), ["Cut", "Hidden", "Wrap"]);
        assert_eq!(log_lines("Apple\n"), ["Apple", ""]);
        assert_eq!(log_lines("Apple\r\n"), ["Apple", ""]);
    }
}
