use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedEdge, ExpectedOrientation, FRAME, PatternError, PatternReport, states, with_parents,
};

const TOOLBAR: &str = "toolbar";
const BUTTON: &str = "button";
const GROUP: &str = "group";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const MODIFIERS: [(&str, Mods); 3] = [("Shift+", SHIFT), ("Alt+", ALT), ("Cmd+", CMD)];

/// A toolbar of buttons between two focusable sentinels, by the APG toolbar pattern: one Tab
/// stop, entered on the first enabled item until focus has been inside and then on the item
/// focused last, and the arrows along the axis, Home and End moving focus.
///
/// The fixture shows three counts in the tree, each as the name of an element: how many times
/// the app's press callback ran, how many keys reached the app's own key handler around the
/// toolbar, and how often the window's default button was pressed. It names the item pressed
/// last too. Build it twice, with Full Keyboard Access on and off: the pattern is the same.
///
/// The fixture needs at least two items that take focus. Expected values come from here and
/// the pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct ToolbarPattern {
    /// The `toolbar` element.
    pub toolbar_key: String,
    /// The toolbar's accessible name, not empty.
    pub name: String,
    /// The focusable control just before the toolbar in tree order.
    pub before_key: String,
    /// The focusable control just after the toolbar in tree order.
    pub after_key: String,
    /// The toolbar's items, each a `button`, in order. Names are unique, and no group shares one.
    pub items: Vec<ExpectedToolbarItem>,
    /// The toolbar's axis, which sets the arrows that move and its `orientation`.
    pub orientation: ExpectedOrientation,
    /// The toolbar is laid out right to left: a horizontal toolbar draws its first item at the
    /// right, and Left goes to the next item.
    pub rtl: bool,
    /// What the arrows do at the first and last item.
    pub edge: ExpectedEdge,
    /// Whether a disabled item takes focus.
    pub disabled_items: ExpectedDisabledItems,
    /// Named by how many times the app's press callback ran.
    pub presses_key: String,
    /// Named by the name of the item pressed last, and empty before any press.
    pub pressed_key: String,
    /// Named by how many keys reached the app's key handler around the toolbar.
    pub app_keys_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
}

/// One toolbar item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedToolbarItem {
    /// The item's accessible name.
    pub name: String,
    /// `false` for an item that reads as disabled and never presses.
    pub enabled: bool,
    /// The name of the `group` the item sits in, or `None` for an item straight in the toolbar.
    pub group: Option<String>,
}

/// Whether a disabled toolbar item takes focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedDisabledItems {
    /// The arrows, Home, End and the pointer focus it.
    Focusable,
    /// Nothing focuses it, and the arrows pass over it.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpectedFocus {
    Item(usize),
    Before,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ring {
    Shown,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppSees {
    Key,
    Nothing,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ToolbarPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = ToolbarCheck::new(rt, p)?;
    c.enter()?;
    c.arrows()?;
    c.keys_it_leaves()?;
    c.keys_on_a_disabled_item()?;
    c.presses()?;
    c.pointer()?;
    c.run.report.result()
}

struct ToolbarCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p ToolbarPattern,
    keys: Vec<String>,
    focus: ExpectedFocus,
    ring: Ring,
    stop: usize,
    presses: u64,
    pressed: String,
}

impl<'a, 'p, S: 'static> ToolbarCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p ToolbarPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.items.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", p.items.len(), names.len())?;
        let shared = p
            .items
            .iter()
            .filter_map(|t| t.group.as_deref())
            .any(|group| names.binary_search(&group).is_ok());
        run.check("fixture: no group named as an item", false, shared)?;
        run.check("fixture: the toolbar has a name", true, !p.name.is_empty())?;
        let takes: Vec<usize> = (0..p.items.len()).filter(|&i| takes_focus(p, i)).collect();
        run.check("fixture: two items take focus", true, takes.len() >= 2)?;
        let first_enabled = p.items.iter().position(|t| t.enabled);
        let stop = first_enabled.or(takes.first().copied()).unwrap_or(0);
        let tree = run.focus("start: focus before", &p.before_key)?;
        let toolbar = run.keyed("start", &tree, &p.toolbar_key)?;
        let mut keys = Vec::new();
        for item in &p.items {
            let found = with_parents(toolbar, |n| n["role"] == BUTTON && n["name"] == item.name);
            run.check(
                &format!("start: one button named {} in the toolbar", item.name),
                1,
                found.len(),
            )?;
            keys.push(found[0].0["key"].as_str().unwrap_or_default().to_owned());
        }
        let mut along = Vec::new();
        for (item, key) in p.items.iter().zip(&keys) {
            let (x, y) = run.point("start", key)?;
            let at = match (p.orientation, p.rtl) {
                (ExpectedOrientation::Vertical, _) => y,
                (ExpectedOrientation::Horizontal, false) => x,
                (ExpectedOrientation::Horizontal, true) => -x,
            };
            along.push((at, item.name.as_str()));
        }
        along.sort_by(|a, b| a.0.total_cmp(&b.0));
        run.check(
            "start: no two items draw at one place along the axis",
            true,
            along.windows(2).all(|pair| pair[0].0 < pair[1].0),
        )?;
        run.check(
            "start: the items in the order they draw along the axis, from its start",
            p.items.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            along.iter().map(|&(_, name)| name).collect(),
        )?;
        let pressed = run.keyed("start", &tree, &p.pressed_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let presses = run.presses("start", &tree, &p.presses_key)?;
        let mut c = ToolbarCheck {
            run,
            p,
            keys,
            focus: ExpectedFocus::Before,
            ring: Ring::Shown,
            stop,
            presses,
            pressed,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let toolbar = self.run.keyed(step, tree, &p.toolbar_key)?;
        let orientation = match p.orientation {
            ExpectedOrientation::Horizontal => "horizontal",
            ExpectedOrientation::Vertical => "vertical",
        };
        self.run.check(
            &format!("{step}: the toolbar's role, name and orientation"),
            (Some(TOOLBAR), Some(p.name.as_str()), Some(orientation)),
            (
                toolbar["role"].as_str(),
                toolbar["name"].as_str(),
                toolbar["orientation"].as_str(),
            ),
        )?;
        let buttons = with_parents(toolbar, |n| n["role"] == BUTTON);
        let elements = self.run.rt.elements();
        let focusable = |key: &str| {
            elements
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && !e.exiting && e.focusable)
        };
        let observed: Vec<_> = buttons
            .iter()
            .map(|(n, parent)| {
                let key = n["key"].as_str().unwrap_or_default();
                let group = parent
                    .filter(|g| g["role"] == GROUP)
                    .and_then(|g| g["name"].as_str())
                    .map(str::to_owned);
                (
                    key.to_owned(),
                    n["name"].as_str().unwrap_or_default().to_owned(),
                    states(n).contains(&"disabled"),
                    focusable(key),
                    group,
                )
            })
            .collect();
        let expected: Vec<_> = p
            .items
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    self.keys[i].clone(),
                    t.name.clone(),
                    !t.enabled,
                    takes_focus(p, i),
                    t.group.clone(),
                )
            })
            .collect();
        self.run.check(
            &format!("{step}: the buttons (key, name, disabled, focusable, group)"),
            expected,
            observed,
        )?;
        let focused = match self.focus {
            ExpectedFocus::Item(i) => self.keys[i].clone(),
            ExpectedFocus::Before => p.before_key.clone(),
        };
        self.run.focused(step, &focused, self.ring == Ring::Shown)?;
        let presses = self.run.presses(step, tree, &p.presses_key)?;
        let pressed = self.run.keyed(step, tree, &p.pressed_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.run.check(
            &format!("{step}: presses and the item pressed last"),
            (self.presses, self.pressed.as_str()),
            (presses, pressed.as_str()),
        )?;
        let defaults = self.run.presses(step, tree, &p.default_button_key)?;
        self.run
            .check(&format!("{step}: default button presses"), 0, defaults)
    }

    fn app_keys(&mut self, step: &str) -> Result<u64, PatternError> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the toolbar consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn landed(&mut self, focus: ExpectedFocus, ring: Ring) {
        self.focus = focus;
        self.ring = ring;
        if let ExpectedFocus::Item(i) = focus {
            self.stop = i;
        }
    }

    fn walk_tab_stop_with_tab_and_shift_tab(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        let stop = self.keys[self.stop].clone();
        let walk: Vec<(bool, &str)> = match self.focus {
            ExpectedFocus::Item(_) => vec![
                (false, &p.after_key),
                (true, &stop),
                (true, &p.before_key),
                (false, &stop),
            ],
            ExpectedFocus::Before => vec![
                (false, &stop),
                (false, &p.after_key),
                (true, &stop),
                (true, &p.before_key),
            ],
        };
        for (shift, to) in walk {
            let name = if shift { "Shift+Tab" } else { "Tab" };
            let probe = format!("{step}, then {name} to {to}");
            let mods = if shift { SHIFT } else { PLAIN };
            self.run.key(&probe, Key::Tab, mods)?;
            self.run.focused(&probe, to, true)?;
        }
        self.ring = Ring::Shown;
        let tree = self.run.settle(step)?;
        self.expect(&format!("{step}, after the Tab probe"), &tree)
    }

    fn press(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        to: ExpectedFocus,
        app_sees: AppSees,
    ) -> Result<(), PatternError> {
        let before = self.app_keys(step)?;
        let tree = self.run.key(step, key.clone(), mods)?;
        self.landed(to, Ring::Shown);
        self.expect(step, &tree)?;
        let released = format!("{step}, released");
        let tree = self.run.key_up(&released, key, mods)?;
        self.expect(&released, &tree)?;
        let after = self.app_keys(step)?;
        let reached: u64 = match app_sees {
            AppSees::Key => 1,
            AppSees::Nothing => 0,
        };
        self.run.check(
            &format!("{step}: keys that reached the app"),
            reached,
            after - before,
        )?;
        self.walk_tab_stop_with_tab_and_shift_tab(step)
    }

    fn focus_item(&mut self, step: &str, i: usize) -> Result<(), PatternError> {
        let key = self.keys[i].clone();
        let tree = self.run.focus(step, &key)?;
        self.landed(ExpectedFocus::Item(i), Ring::Shown);
        self.expect(step, &tree)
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
        let order: Vec<usize> = (0..self.p.items.len())
            .filter(|&i| takes_focus(self.p, i))
            .collect();
        let Some(pos) = order.iter().position(|&i| i == at) else {
            return at;
        };
        let last = order.len() - 1;
        let to = match (forward, self.p.edge) {
            (true, ExpectedEdge::Wrap) => (pos + 1) % order.len(),
            (true, ExpectedEdge::Clamp) => (pos + 1).min(last),
            (false, ExpectedEdge::Wrap) => (pos + last) % order.len(),
            (false, ExpectedEdge::Clamp) => pos.saturating_sub(1),
        };
        order[to]
    }

    fn enter(&mut self) -> Result<(), PatternError> {
        self.walk_tab_stop_with_tab_and_shift_tab("Tab from before onto the first enabled item")?;
        let stop = self.stop;
        let step = "Tab onto the first enabled item";
        let tree = self.run.key(step, Key::Tab, PLAIN)?;
        self.landed(ExpectedFocus::Item(stop), Ring::Shown);
        self.expect(step, &tree)
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        let n = self.p.items.len();
        for forward in [true, false] {
            for _ in 0..n {
                let ExpectedFocus::Item(at) = self.focus else {
                    return self.run.check("arrows: focus in the toolbar", true, false);
                };
                let key = if forward {
                    self.forward()
                } else {
                    self.backward()
                };
                let to = self.beside(at, forward);
                let step = format!("{key:?} from {}", self.p.items[at].name);
                self.press(&step, key, PLAIN, ExpectedFocus::Item(to), AppSees::Nothing)?;
            }
        }
        let order: Vec<usize> = (0..n).filter(|&i| takes_focus(self.p, i)).collect();
        let (first, last) = (order[0], order[order.len() - 1]);
        self.press(
            "End",
            Key::End,
            PLAIN,
            ExpectedFocus::Item(last),
            AppSees::Nothing,
        )?;
        self.press(
            "Home",
            Key::Home,
            PLAIN,
            ExpectedFocus::Item(first),
            AppSees::Nothing,
        )
    }

    fn keys_it_leaves(&mut self) -> Result<(), PatternError> {
        let Some(on) = self.p.items.iter().position(|t| t.enabled) else {
            return Ok(());
        };
        self.focus_item(&format!("focus {}", self.p.items[on].name), on)?;
        let [up, down] = self.across();
        let letter = Key::Text("q".into());
        for (held, mods, key) in [
            ("", PLAIN, up),
            ("", PLAIN, down),
            ("", PLAIN, letter),
            ("", PLAIN, Key::PageDown),
        ]
        .into_iter()
        .chain(MODIFIERS.map(|(held, mods)| (held, mods, self.forward())))
        {
            let step = format!("{held}{key:?} on an enabled item goes to the app");
            self.press(&step, key, mods, ExpectedFocus::Item(on), AppSees::Key)?;
        }
        Ok(())
    }

    fn keys_on_a_disabled_item(&mut self) -> Result<(), PatternError> {
        let on =
            (0..self.p.items.len()).find(|&i| !self.p.items[i].enabled && takes_focus(self.p, i));
        let Some(on) = on else {
            return Ok(());
        };
        let name = self.p.items[on].name.clone();
        self.focus_item(&format!("focus the disabled {name}"), on)?;
        let [up, down] = self.across();
        for key in [Key::Enter, Key::Text(" ".into()), up, down] {
            let step = format!("{key:?} on the disabled {name} does nothing");
            self.press(&step, key, PLAIN, ExpectedFocus::Item(on), AppSees::Nothing)?;
        }
        for (held, mods) in MODIFIERS {
            let key = self.forward();
            let step = format!("{held}{key:?} on the disabled {name} goes to the app");
            self.press(&step, key, mods, ExpectedFocus::Item(on), AppSees::Key)?;
        }
        let step = format!("an assistive Click on the disabled {name}");
        let key = self.keys[on].clone();
        self.run.rt.accessibility_action(&key, Ak::Click, None);
        let tree = self.run.settle(&step)?;
        self.expect(&step, &tree)?;
        self.walk_tab_stop_with_tab_and_shift_tab(&step)
    }

    fn presses(&mut self) -> Result<(), PatternError> {
        let enabled: Vec<usize> = (0..self.p.items.len())
            .filter(|&i| self.p.items[i].enabled)
            .collect();
        for &on in &enabled {
            let name = self.p.items[on].name.clone();
            self.focus_item(&format!("focus {name}"), on)?;
            for (key, word) in [(Key::Enter, "Enter"), (Key::Text(" ".into()), "Space")] {
                self.presses += 1;
                self.pressed = name.clone();
                let step = format!("{word} on {name}");
                self.press(&step, key, PLAIN, ExpectedFocus::Item(on), AppSees::Key)?;
            }
        }
        let ExpectedFocus::Item(at) = self.focus else {
            return Ok(());
        };
        let Some(&other) = enabled.iter().find(|&&i| i != at) else {
            return Ok(());
        };
        let step = format!("an assistive Click on {}", self.p.items[other].name);
        let key = self.keys[other].clone();
        self.run.rt.accessibility_action(&key, Ak::Click, None);
        self.presses += 1;
        self.pressed = self.p.items[other].name.clone();
        let tree = self.run.settle(&step)?;
        self.expect(&step, &tree)?;
        self.walk_tab_stop_with_tab_and_shift_tab(&step)
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let ExpectedFocus::Item(at) = self.focus else {
            return Ok(());
        };
        let enabled = (0..self.p.items.len()).find(|&i| self.p.items[i].enabled && i != at);
        let disabled =
            (0..self.p.items.len()).find(|&i| !self.p.items[i].enabled && takes_focus(self.p, i));
        for on in enabled.into_iter().chain(disabled) {
            let name = self.p.items[on].name.clone();
            let key = self.keys[on].clone();
            let step = format!("the pointer goes down on {name}");
            let (x, y) = self.run.point(&step, &key)?;
            self.run.hover_at((x, y));
            self.run.rt.pointer_down(x, y);
            self.run.rt.frame(FRAME);
            let tree = self.run.settle(&step)?;
            self.landed(ExpectedFocus::Item(on), Ring::Hidden);
            self.expect(&step, &tree)?;
            let step = format!("the pointer comes up on {name}");
            self.run.rt.pointer_up(x, y);
            self.run.rt.frame(FRAME);
            let tree = self.run.settle(&step)?;
            if self.p.items[on].enabled {
                self.presses += 1;
                self.pressed = name;
            }
            self.expect(&step, &tree)?;
            self.walk_tab_stop_with_tab_and_shift_tab(&step)?;
        }
        Ok(())
    }
}

fn takes_focus(p: &ToolbarPattern, i: usize) -> bool {
    p.items[i].enabled || p.disabled_items == ExpectedDisabledItems::Focusable
}
