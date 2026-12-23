use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{ExpectedEdge, PatternError, PatternReport, all, states};

const TABLIST: &str = "tab-list";
const TAB: &str = "tab";
const TABPANEL: &str = "tab-panel";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };

/// A tab strip with its panel, between two focusable sentinels: disabled tabs take focus and
/// are never selected, typed text does nothing, and a key with a modifier is the app's.
///
/// The fixture shows three counts in the tree, each as the name of an element: how often the
/// app's change callback ran, how many keys reached the app's own key handler around the
/// strip, and how often the window's default button was pressed. Build it twice, with Full
/// Keyboard Access on and off: the pattern is the same, and every Tab stop it names needs a key
/// handler for the second run.
///
/// The fixture needs at least two enabled tabs. The Tab order out of the strip is checked for
/// every enabled tab, so each [`ExpectedPanel`] kind the fixture has is covered. Expected values
/// come from here and the pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct TabsPattern {
    /// The `tablist` element.
    pub list_key: String,
    /// The tab list's accessible name.
    pub name: String,
    /// Focusable controls before and after the tabs and their panel, in tree order.
    pub before_key: String,
    /// The control after the tabs and their panel: Tab from a static panel lands there.
    pub after_key: String,
    /// In order. Names are unique.
    pub tabs: Vec<ExpectedTab>,
    /// Whether moving focus selects a tab.
    pub activation: ExpectedActivation,
    /// The strip's axis, which sets the arrows that move and the list's `orientation`.
    pub orientation: ExpectedOrientation,
    /// The strip is laid out right to left: Left goes to the next tab in a horizontal strip.
    pub rtl: bool,
    /// What the arrows do at the first and last tab.
    pub edge: ExpectedEdge,
    /// A way for the app to select a tab, when the fixture has one.
    pub app_select: Option<AppSelect>,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how many keys reached the app's key handler around the strip.
    pub app_keys_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
}

/// One tab as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedTab {
    /// The tab's accessible name, which also names its panel.
    pub name: String,
    /// `false` for a tab that reads as disabled: the arrows focus it, and nothing selects it.
    pub enabled: bool,
    /// What Tab reaches after this tab while it is selected. Read only for enabled tabs.
    pub panel: ExpectedPanel,
}

/// What Tab reaches from the selected tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedPanel {
    /// Nothing inside takes focus: Tab lands on the panel itself, then on `after_key`.
    Static,
    /// Tab lands on the control keyed this, inside the panel.
    FirstControl(String),
}

/// What selects a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedActivation {
    /// Moving focus onto an enabled tab selects it.
    Automatic,
    /// Only Enter, Space and a press select a tab.
    Manual,
}

/// The axis of a tab strip or a slider, as its `orientation` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedOrientation {
    /// Along a row, read as `horizontal`. Right to left swaps Left and Right.
    Horizontal,
    /// Along a column, read as `vertical`. Right to left changes nothing on it.
    Vertical,
}

/// A pressable element outside the strip, wired as an app's shortcut: an assistive-technology
/// Click on it selects a tab without moving focus.
#[derive(Clone, Debug)]
pub struct AppSelect {
    /// The check clicks it through assistive technology, which moves no focus.
    pub button_key: String,
    /// The tab it selects: enabled.
    pub selects: String,
    /// The strip scrolls: after Home that tab lies out of view, and after the Click inside
    /// the list's bounds.
    pub scrolls_into_view: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &TabsPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = TabsCheck::new(rt, p)?;
    c.arrows()?;
    c.inert_keys()?;
    c.activation()?;
    c.tab_order()?;
    c.pointer()?;
    c.app_select()?;
    let step = "the end";
    let tree = c.run.settle(step)?;
    let panel = c.tabpanel_key(step, &tree)?;
    let tab = c.keys[c.expected_selected].clone();
    let controls = super::named(c.run.keyed(step, &tree, &tab)?, "controls");
    c.run.check(
        "the end: the selected tab controls its panel",
        vec![panel],
        controls,
    )?;
    let list = c.run.keyed(step, &tree, &p.list_key)?;
    let orientation = list["orientation"].as_str().unwrap_or_default().to_owned();
    let expected = match p.orientation {
        ExpectedOrientation::Horizontal => "horizontal",
        ExpectedOrientation::Vertical => "vertical",
    };
    c.run
        .check("the end: the list's orientation", expected, &orientation)?;
    c.run.report.result()
}

struct TabsCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p TabsPattern,
    keys: Vec<String>,
    expected_selected: usize,
    expected_focus: usize,
    expected_changes: u64,
}

impl<'a, 'p, S: 'static> TabsCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p TabsPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.tabs.iter().map(|t| &t.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique tab names", p.tabs.len(), names.len())?;
        let enabled = p.tabs.iter().filter(|t| t.enabled).count();
        run.check("fixture: at least two enabled tabs", true, enabled >= 2)?;
        let tree = run.settle("start")?;
        let list = run.keyed("start", &tree, &p.list_key)?;
        let tabs = tabs_of(list);
        let keys: Vec<String> = tabs
            .iter()
            .map(|t| t["key"].as_str().unwrap_or_default().to_owned())
            .collect();
        run.check("start: one tab per expected tab", p.tabs.len(), keys.len())?;
        let selected: Vec<usize> = (0..tabs.len())
            .filter(|&i| states(tabs[i]).contains(&"selected"))
            .collect();
        run.check("start: one tab reads as selected", 1, selected.len())?;
        let selected = selected[0];
        run.check(
            "start: the selected tab is enabled",
            true,
            p.tabs[selected].enabled,
        )?;
        let changes = run.presses("start", &tree, &p.changes_key)?;
        let mut c = TabsCheck {
            run,
            p,
            keys,
            expected_selected: selected,
            expected_focus: selected,
            expected_changes: changes,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let list = self.run.keyed(step, tree, &p.list_key)?;
        self.run.check(
            &format!("{step}: the list's role, name and set size"),
            (TABLIST, p.name.as_str(), Some(p.tabs.len() as u64)),
            (
                list["role"].as_str().unwrap_or_default(),
                list["name"].as_str().unwrap_or_default(),
                list["setSize"].as_u64(),
            ),
        )?;
        let observed: Vec<_> = tabs_of(list)
            .iter()
            .map(|t| {
                let s = states(t);
                let selection = match (s.contains(&"selected"), s.contains(&"unselected")) {
                    (true, false) => "selected",
                    (false, true) => "unselected",
                    _ => "neither or both",
                };
                (
                    t["key"].as_str().unwrap_or_default().to_owned(),
                    t["name"].as_str().unwrap_or_default().to_owned(),
                    t["position"].as_u64(),
                    s.contains(&"disabled"),
                    selection,
                )
            })
            .collect();
        let expected: Vec<_> = p
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let selection = if i == self.expected_selected {
                    "selected"
                } else {
                    "unselected"
                };
                (
                    self.keys[i].clone(),
                    t.name.clone(),
                    Some(i as u64 + 1),
                    !t.enabled,
                    selection,
                )
            })
            .collect();
        self.run.check(
            &format!("{step}: the tabs (key, name, position, disabled, selection)"),
            expected,
            observed,
        )?;
        let panels: Vec<&str> = all(tree, |n| n["role"] == TABPANEL)
            .iter()
            .map(|n| n["name"].as_str().unwrap_or_default())
            .collect();
        self.run.check(
            &format!("{step}: one panel, named as the selected tab"),
            vec![p.tabs[self.expected_selected].name.as_str()],
            panels,
        )?;
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run.check(
            &format!("{step}: change callbacks"),
            self.expected_changes,
            changes,
        )?;
        let defaults = self.run.presses(step, tree, &p.default_button_key)?;
        self.run
            .check(&format!("{step}: default button presses"), 0, defaults)
    }

    fn app_keys(&mut self, step: &str) -> Result<u64, PatternError> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the strip consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn press_expecting(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        focus_on: usize,
        keys_to_app: u64,
    ) -> Result<(), PatternError> {
        let before = self.app_keys(step)?;
        let tree = self.run.key(step, key, mods)?;
        self.expected_focus = focus_on;
        self.run.focused(step, &self.keys[focus_on], true)?;
        self.expect(step, &tree)?;
        let after = self.app_keys(step)?;
        self.run.check(
            &format!("{step}: keys that reached the app"),
            keys_to_app,
            after - before,
        )
    }

    fn press_move_to(&mut self, step: &str, key: Key, to: usize) -> Result<(), PatternError> {
        let automatic = self.p.activation == ExpectedActivation::Automatic;
        if automatic && self.p.tabs[to].enabled && to != self.expected_selected {
            self.expected_selected = to;
            self.expected_changes += 1;
        }
        self.press_expecting(step, key, PLAIN, to, 0)
    }

    fn activate(&mut self, step: &str, key: Key) -> Result<(), PatternError> {
        let on = self.expected_focus;
        if self.p.tabs[on].enabled && on != self.expected_selected {
            self.expected_selected = on;
            self.expected_changes += 1;
        }
        self.press_expecting(step, key, PLAIN, on, 0)
    }

    fn focus_tab(&mut self, step: &str, tab: usize) -> Result<(), PatternError> {
        let tree = self.run.focus(step, &self.keys[tab].clone())?;
        self.expected_focus = tab;
        self.run.focused(step, &self.keys[tab], true)?;
        self.expect(step, &tree)
    }

    fn enter_strip(&mut self, step: &str) -> Result<Value, PatternError> {
        self.run
            .focus(&format!("{step}: focus before"), &self.p.before_key)?;
        let tree = self.run.key(step, Key::Tab, PLAIN)?;
        self.expected_focus = self.expected_selected;
        self.run
            .focused(step, &self.keys[self.expected_selected], true)?;
        self.expect(step, &tree)?;
        Ok(tree)
    }

    fn forward(&self) -> Key {
        match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => Key::Down,
            (ExpectedOrientation::Horizontal, false) => Key::Right,
            (ExpectedOrientation::Horizontal, true) => Key::Left,
        }
    }

    fn backward(&self) -> Key {
        match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => Key::Up,
            (ExpectedOrientation::Horizontal, false) => Key::Left,
            (ExpectedOrientation::Horizontal, true) => Key::Right,
        }
    }

    fn across(&self) -> [Key; 2] {
        match self.p.orientation {
            ExpectedOrientation::Horizontal => [Key::Up, Key::Down],
            ExpectedOrientation::Vertical => [Key::Left, Key::Right],
        }
    }

    fn beside(&self, at: usize, forward: bool) -> usize {
        let last = self.p.tabs.len() - 1;
        match (forward, self.p.edge) {
            (true, ExpectedEdge::Wrap) => (at + 1) % (last + 1),
            (true, ExpectedEdge::Clamp) => (at + 1).min(last),
            (false, ExpectedEdge::Wrap) => (at + last) % (last + 1),
            (false, ExpectedEdge::Clamp) => at.saturating_sub(1),
        }
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        self.enter_strip("Tab from before onto the selected tab")?;
        let n = self.p.tabs.len();
        for forward in [true, false] {
            for _ in 0..n {
                let at = self.expected_focus;
                let key = if forward {
                    self.forward()
                } else {
                    self.backward()
                };
                let to = self.beside(at, forward);
                let step = format!("{key:?} from {}", self.p.tabs[at].name);
                self.press_move_to(&step, key, to)?;
            }
        }
        self.press_move_to("Home", Key::Home, 0)?;
        self.press_move_to("End", Key::End, n - 1)
    }

    fn inert_keys(&mut self) -> Result<(), PatternError> {
        let at = self.expected_focus;
        let another = &self.p.tabs[(at + 1) % self.p.tabs.len()].name;
        let other = another.chars().next().unwrap_or('x');
        let lower = other.to_lowercase().to_string();
        let upper = other.to_uppercase().to_string();
        let [up, down] = self.across();
        for (held, mods, key, reached) in [
            ("", PLAIN, up, 0),
            ("", PLAIN, down, 0),
            ("", PLAIN, Key::Text(lower), 0),
            ("Shift+", SHIFT, Key::Text(upper), 1),
            ("Shift+", SHIFT, self.forward(), 1),
            ("Alt+", ALT, self.forward(), 1),
            ("Cmd+", CMD, self.forward(), 1),
            ("", PLAIN, Key::PageDown, 1),
        ] {
            let step = format!("{held}{key:?} does nothing in the strip");
            self.press_expecting(&step, key, mods, at, reached)?;
        }
        Ok(())
    }

    fn activation(&mut self) -> Result<(), PatternError> {
        let first = self.expected_selected;
        let other = (0..self.p.tabs.len())
            .find(|&i| self.p.tabs[i].enabled && i != first)
            .expect("the fixture has two enabled tabs");
        for (tab, key, name) in [
            (other, Key::Enter, "Enter"),
            (first, Key::Text(" ".into()), "Space"),
        ] {
            let tab_name = &self.p.tabs[tab].name;
            self.focus_tab(&format!("focus {tab_name}"), tab)?;
            self.activate(&format!("{name} on {tab_name}"), key.clone())?;
            self.activate(&format!("{name} again on {tab_name}"), key)?;
        }
        if let Some(disabled) = self.p.tabs.iter().position(|t| !t.enabled) {
            let name = &self.p.tabs[disabled].name;
            self.focus_tab(&format!("focus {name}"), disabled)?;
            self.activate(&format!("Enter on {name}"), Key::Enter)?;
            self.activate(&format!("Space on {name}"), Key::Text(" ".into()))?;
        }
        Ok(())
    }

    fn stop_after_selected_tab(
        &mut self,
        step: &str,
        tree: &Value,
    ) -> Result<String, PatternError> {
        match &self.p.tabs[self.expected_selected].panel {
            ExpectedPanel::FirstControl(key) => Ok(key.clone()),
            ExpectedPanel::Static => self.tabpanel_key(step, tree),
        }
    }

    fn tabpanel_key(&mut self, step: &str, tree: &Value) -> Result<String, PatternError> {
        let panels = all(tree, |n| n["role"] == TABPANEL);
        self.run
            .check(&format!("{step}: one panel"), 1, panels.len())?;
        Ok(panels[0]["key"].as_str().unwrap_or_default().to_owned())
    }

    fn tab(&mut self, step: &str, shift: bool, to: &str) -> Result<Value, PatternError> {
        let mods = if shift { SHIFT } else { PLAIN };
        let tree = self.run.key(step, Key::Tab, mods)?;
        self.run.focused(step, to, true)?;
        Ok(tree)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        for i in (0..p.tabs.len()).filter(|&i| p.tabs[i].enabled) {
            let name = &p.tabs[i].name;
            self.focus_tab(&format!("focus {name}"), i)?;
            self.activate(&format!("Enter on {name}"), Key::Enter)?;
            let tab = self.keys[i].clone();
            let tree = self.enter_strip(&format!("Tab onto {name}"))?;
            let panel = self.stop_after_selected_tab(&format!("{name}'s panel"), &tree)?;
            self.tab(&format!("Tab from {name} into its panel"), false, &panel)?;
            if p.tabs[i].panel == ExpectedPanel::Static {
                self.tab(&format!("Tab out of {name}'s panel"), false, &p.after_key)?;
                self.tab(&format!("Shift+Tab into {name}'s panel"), true, &panel)?;
            }
            self.tab(&format!("Shift+Tab back onto {name}"), true, &tab)?;
            self.tab(&format!("Shift+Tab out before {name}"), true, &p.before_key)?;

            let to = self.beside(i, true);
            let automatic = p.activation == ExpectedActivation::Automatic;
            if to == i || (automatic && p.tabs[to].enabled) {
                continue;
            }
            self.enter_strip(&format!("Tab onto {name} again"))?;
            let step = format!("{:?} away from the selected {name}", self.forward());
            self.press_move_to(&step, self.forward(), to)?;
            let step = format!("Tab from {} into {name}'s panel", p.tabs[to].name);
            self.tab(&step, false, &panel)?;
            self.tab(
                &format!("Shift+Tab back onto the selected {name}"),
                true,
                &tab,
            )?;
            self.expected_focus = i;
        }
        Ok(())
    }

    fn shown(&self) -> Vec<bool> {
        let rects = |key: &str| {
            self.run
                .rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
                .map(|e| e.rect)
        };
        let list = rects(&self.p.list_key);
        self.keys
            .iter()
            .map(|key| match (list, rects(key)) {
                (Some(list), Some(tab)) => inside(list, tab),
                _ => false,
            })
            .collect()
    }

    fn click_tab(&mut self, step: &str, tab: usize) -> Result<Value, PatternError> {
        let key = self.keys[tab].clone();
        self.run.click(step, &key)
    }

    fn ax_click(&mut self, step: &str, key: &str) -> Result<Value, PatternError> {
        self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run.settle(step)
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.enter_strip("Tab onto the selected tab before the pointer")?;
        self.press_move_to("Home before the pointer", Key::Home, 0)?;
        let shown = self.shown();
        let pick = |selected: usize| {
            (0..p.tabs.len()).find(|&i| shown[i] && p.tabs[i].enabled && i != selected)
        };
        let Some(tab) = pick(self.expected_selected) else {
            return self
                .run
                .check("pointer: an unselected enabled tab shows", true, false);
        };
        let name = &p.tabs[tab].name;
        let step = format!("a press on {name}");
        let tree = self.click_tab(&step, tab)?;
        self.expected_selected = tab;
        self.expected_changes += 1;
        self.run.focused(&step, &self.keys[tab], false)?;
        self.expect(&step, &tree)?;

        if let Some(disabled) = (0..p.tabs.len()).find(|&i| !p.tabs[i].enabled) {
            let name = &p.tabs[disabled].name;
            self.run
                .check(&format!("pointer: {name} shows"), true, shown[disabled])?;
            let step = format!("a press on the disabled {name}");
            let tree = self.click_tab(&step, disabled)?;
            self.run.focused(&step, &self.keys[tab], false)?;
            self.expect(&step, &tree)?;
            let step = format!("an assistive Click on the disabled {name}");
            let key = self.keys[disabled].clone();
            let tree = self.ax_click(&step, &key)?;
            self.run.focused(&step, &self.keys[tab], false)?;
            self.expect(&step, &tree)?;
        }

        let Some(other) = pick(self.expected_selected) else {
            return self
                .run
                .check("pointer: another enabled tab shows", true, false);
        };
        let step = format!("an assistive Click on {}", p.tabs[other].name);
        let key = self.keys[other].clone();
        let tree = self.ax_click(&step, &key)?;
        self.expected_selected = other;
        self.expected_changes += 1;
        self.run.focused(&step, &self.keys[tab], false)?;
        self.expect(&step, &tree)
    }

    fn app_select(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let Some(app) = &p.app_select else {
            return Ok(());
        };
        let target = p.tabs.iter().position(|t| t.name == app.selects);
        let Some(target) = target.filter(|&i| p.tabs[i].enabled) else {
            return self
                .run
                .check("fixture: app_select names an enabled tab", true, false);
        };
        self.enter_strip("Tab onto the selected tab before the app selects")?;
        self.press_move_to("Home before the app selects", Key::Home, 0)?;
        self.run.check(
            &format!(
                "fixture: {} isn't selected before the app selects it",
                app.selects
            ),
            true,
            target != self.expected_selected,
        )?;
        if app.scrolls_into_view {
            let shown = self.shown()[target];
            self.run
                .check(&format!("{} starts out of view", app.selects), false, shown)?;
        }
        self.run
            .focus("focus before, away from the strip", &p.before_key)?;
        let step = format!("the app selects {}", app.selects);
        let tree = self.ax_click(&step, &app.button_key)?;
        self.expected_selected = target;
        self.run.focused(&step, &p.before_key, true)?;
        self.expect(&step, &tree)?;
        if app.scrolls_into_view {
            let shown = self.shown()[target];
            self.run
                .check(&format!("{step}: it is scrolled into view"), true, shown)?;
        }
        Ok(())
    }
}

fn tabs_of(list: &Value) -> Vec<&Value> {
    list["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["role"] == TAB)
        .collect()
}

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}
