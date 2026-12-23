use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::toolbar::ExpectedDisabledItems;
use super::{FRAME, PatternError, PatternReport, all, states};

const GROUP: &str = "group";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const CMD: Mods = Mods { cmd: true, ..PLAIN };
/// Rune rounds a scrolling element's clip to whole pixels, so an item flush with its edge can
/// read as cut by less than one.
const A_POINT: f32 = 1.0;

/// A group of items placed anywhere, between two focusable sentinels. The APG has no pattern
/// for one, so this is its rules for a composite, with the arrows this crate's docs promise:
/// one Tab stop, entered on the first enabled item until focus has been inside and then on the
/// item focused last; an arrow that goes to the neighbor listed here and scrolls it into view, or
/// as much of it as its scrolling element shows; an arrow with no neighbor that does nothing; the
/// same arrows with Shift; Home and End; and every other key left to the app.
///
/// The items are controls that press on Enter, Space and a click. The fixture shows two counts in
/// the tree, each as the name of an element: how many times an item was pressed, and how many
/// keys reached the app's own key handler around the group. It names the item pressed last too.
///
/// List each item's neighbors by hand, from where the fixture draws them, so the check doesn't
/// share a mistake with the code it checks. The fixture needs two items that take focus, one
/// arrow that goes somewhere and one that goes nowhere. Put some items in a scrolling element,
/// out of its view, and the check also proves that the arrows reach them.
#[derive(Clone, Debug)]
pub struct SpatialFocusPattern {
    /// The `group` element.
    pub group_key: String,
    /// The group's accessible name, not empty.
    pub name: String,
    /// The focusable control just before the group in tree order.
    pub before_key: String,
    /// The focusable control just after the group in tree order.
    pub after_key: String,
    /// The items in the app's order. Names are unique.
    pub items: Vec<ExpectedSpatialItem>,
    /// Whether a disabled item takes focus.
    pub disabled_items: ExpectedDisabledItems,
    /// Named by how many times an item was pressed.
    pub presses_key: String,
    /// Named by the name of the item pressed last, and empty before any press.
    pub pressed_key: String,
    /// Named by how many keys reached the app's key handler around the group.
    pub app_keys_key: String,
}

/// One item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedSpatialItem {
    /// The item's accessible name.
    pub name: String,
    /// The role of the app's own control, such as `button`.
    pub role: String,
    /// `false` for an item that reads as disabled and never presses.
    pub enabled: bool,
    /// Where each arrow goes from this item. Nobody reads it for an item that takes no focus.
    pub neighbors: ExpectedNeighbors,
}

/// The name of the item each arrow goes to, or `None` when the arrow does nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectedNeighbors {
    /// Where Up goes.
    pub up: Option<String>,
    /// Where Down goes.
    pub down: Option<String>,
    /// Where Left goes, in either reading direction.
    pub left: Option<String>,
    /// Where Right goes, in either reading direction.
    pub right: Option<String>,
}

impl ExpectedNeighbors {
    fn arrows(&self) -> [(Key, Option<&str>); 4] {
        [
            (Key::Up, self.up.as_deref()),
            (Key::Down, self.down.as_deref()),
            (Key::Left, self.left.as_deref()),
            (Key::Right, self.right.as_deref()),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpectedFocus {
    Item(usize),
    Before,
}

/// Whose key it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    Group,
    App,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SpatialFocusPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = SpatialFocusCheck::new(rt, p)?;
    c.enter()?;
    c.arrows()?;
    c.home_and_end()?;
    c.keys_it_leaves()?;
    c.presses()?;
    c.pointer()?;
    c.run.report.result()
}

struct SpatialFocusCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p SpatialFocusPattern,
    keys: Vec<String>,
    focus: ExpectedFocus,
    ring: bool,
    stop: usize,
    presses: u64,
    pressed: String,
}

impl<'a, 'p, S: 'static> SpatialFocusCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p SpatialFocusPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.items.iter().map(|item| item.name.as_str()).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", p.items.len(), names.len())?;
        run.check("fixture: the group has a name", true, !p.name.is_empty())?;
        let takes: Vec<usize> = (0..p.items.len()).filter(|&i| takes_focus(p, i)).collect();
        run.check("fixture: two items take focus", true, takes.len() >= 2)?;
        let arrows = || takes.iter().flat_map(|&i| p.items[i].neighbors.arrows());
        for (_, to) in arrows() {
            let known = to.is_none_or(|to| takes.iter().any(|&i| p.items[i].name == to));
            run.check("fixture: each neighbor takes focus", true, known)?;
        }
        run.check(
            "fixture: one arrow goes somewhere and one goes nowhere",
            (true, true),
            (
                arrows().any(|(_, to)| to.is_some()),
                arrows().any(|(_, to)| to.is_none()),
            ),
        )?;
        let first_enabled = p.items.iter().position(|item| item.enabled);
        let stop = first_enabled.unwrap_or(takes[0]);
        let tree = run.focus("start: focus before", &p.before_key)?;
        let group = run.keyed("start", &tree, &p.group_key)?;
        let mut keys = Vec::new();
        for item in &p.items {
            let found = all(group, |n| {
                n["role"] == item.role.as_str() && n["name"] == item.name.as_str()
            });
            run.check(
                &format!("start: one {} named {} in the group", item.role, item.name),
                1,
                found.len(),
            )?;
            keys.push(found[0]["key"].as_str().unwrap_or_default().to_owned());
        }
        let presses = run.presses("start", &tree, &p.presses_key)?;
        let pressed = run.keyed("start", &tree, &p.pressed_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let mut c = SpatialFocusCheck {
            run,
            p,
            keys,
            focus: ExpectedFocus::Before,
            ring: true,
            stop,
            presses,
            pressed,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let group = self.run.keyed(step, tree, &p.group_key)?;
        self.run.check(
            &format!("{step}: the group's role and name"),
            (Some(GROUP), Some(p.name.as_str())),
            (group["role"].as_str(), group["name"].as_str()),
        )?;
        for (i, item) in p.items.iter().enumerate() {
            let key = self.keys[i].clone();
            let node = self.run.keyed(step, group, &key)?;
            let elements = self.run.rt.elements();
            let focusable = (elements.iter())
                .any(|e| e.key.as_deref() == Some(&key) && !e.exiting && e.focusable);
            self.run.check(
                &format!("{step}: {} (role, name, disabled, focusable)", item.name),
                (
                    item.role.as_str(),
                    item.name.as_str(),
                    !item.enabled,
                    takes_focus(p, i),
                ),
                (
                    node["role"].as_str().unwrap_or_default(),
                    node["name"].as_str().unwrap_or_default(),
                    states(node).contains(&"disabled"),
                    focusable,
                ),
            )?;
        }
        let focused = match self.focus {
            ExpectedFocus::Item(i) => self.keys[i].clone(),
            ExpectedFocus::Before => p.before_key.clone(),
        };
        self.run.focused(step, &focused, self.ring)?;
        let presses = self.run.presses(step, tree, &p.presses_key)?;
        let pressed = self.run.keyed(step, tree, &p.pressed_key)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.run.check(
            &format!("{step}: presses and the item pressed last"),
            (self.presses, self.pressed.as_str()),
            (presses, pressed.as_str()),
        )
    }

    fn app_keys(&mut self, step: &str) -> Result<u64, PatternError> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the group consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn landed(&mut self, on: usize, ring: bool) {
        self.focus = ExpectedFocus::Item(on);
        self.ring = ring;
        self.stop = on;
    }

    /// Where each item is drawn, and how much of it is and can be in view.
    fn drawn(&self) -> Vec<Drawn> {
        let elements = self.run.rt.elements();
        let item = |key: &String| {
            let e = (elements.iter()).find(|e| e.key.as_deref() == Some(key) && !e.exiting)?;
            let scroller = |axis: usize| {
                std::iter::successors(e.parent, |&i| elements[i].parent)
                    .map(|i| &elements[i])
                    .find(|e| e.scroll_axes[axis])
            };
            let fits = |axis: usize| {
                let size = e.rect[axis + 2];
                scroller(axis).map_or(size, |around| size.min(around.rect[axis + 2]))
            };
            Some(Drawn {
                rect: e.rect,
                seen: [e.visible[2], e.visible[3]],
                fits: [fits(0), fits(1)],
            })
        };
        self.keys.iter().filter_map(item).collect()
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
        self.ring = true;
        let tree = self.run.settle(step)?;
        self.expect(&format!("{step}, after the Tab probe"), &tree)
    }

    fn press(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        to: usize,
        takes: Takes,
    ) -> Result<(), PatternError> {
        let before = self.app_keys(step)?;
        let was = self.drawn();
        let stays = self.focus == ExpectedFocus::Item(to);
        let tree = self.run.key(step, key.clone(), mods)?;
        self.landed(to, true);
        self.expect(step, &tree)?;
        let now = self.drawn();
        match (takes, stays) {
            (Takes::App, _) => {}
            (Takes::Group, true) => self.run.check(
                &format!("{step}: nothing moved or scrolled"),
                was.iter().map(|d| d.rect).collect::<Vec<_>>(),
                now.iter().map(|d| d.rect).collect(),
            )?,
            (Takes::Group, false) => self.run.check(
                &format!("{step}: as much of the item as fits is in view"),
                now[to].fits,
                now[to].seen_within_a_point(),
            )?,
        }
        let released = format!("{step}, released");
        let tree = self.run.key_up(&released, key, mods)?;
        self.expect(&released, &tree)?;
        let after = self.app_keys(step)?;
        self.run.check(
            &format!("{step}: keys that reached the app"),
            match takes {
                Takes::App => 1,
                Takes::Group => 0,
            },
            after - before,
        )?;
        self.walk_tab_stop_with_tab_and_shift_tab(step)
    }

    fn focus_item(&mut self, on: usize) -> Result<(), PatternError> {
        let step = format!("the app focuses {}", self.p.items[on].name);
        let key = self.keys[on].clone();
        let tree = self.run.focus(&step, &key)?;
        self.landed(on, true);
        self.expect(&step, &tree)
    }

    fn enter(&mut self) -> Result<(), PatternError> {
        self.walk_tab_stop_with_tab_and_shift_tab("Tab from before onto the first enabled item")?;
        let step = "Tab onto the first enabled item";
        let tree = self.run.key(step, Key::Tab, PLAIN)?;
        self.landed(self.stop, true);
        self.expect(step, &tree)
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        for from in self.order() {
            let item = &self.p.items[from];
            for (key, to) in item.neighbors.arrows() {
                let index = to.and_then(|to| self.p.items.iter().position(|i| i.name == to));
                let to = index.unwrap_or(from);
                for (held, mods) in [("", PLAIN), ("Shift+", SHIFT)] {
                    self.focus_item(from)?;
                    let step = format!("{held}{key:?} from {}", item.name);
                    self.press(&step, key.clone(), mods, to, Takes::Group)?;
                }
            }
        }
        Ok(())
    }

    fn home_and_end(&mut self) -> Result<(), PatternError> {
        let order = self.order();
        let (first, last) = (order[0], order[order.len() - 1]);
        for (step, key, to) in [
            ("End", Key::End, last),
            ("End on the last item", Key::End, last),
            ("Home", Key::Home, first),
            ("Home on the first item", Key::Home, first),
        ] {
            self.press(step, key, PLAIN, to, Takes::Group)?;
        }
        Ok(())
    }

    fn keys_it_leaves(&mut self) -> Result<(), PatternError> {
        let on = self.order().into_iter().find(|&i| {
            let arrows = self.p.items[i].neighbors.arrows();
            arrows.into_iter().any(|(_, to)| to.is_some())
        });
        let Some(on) = on else {
            return Ok(());
        };
        self.focus_item(on)?;
        for (held, mods) in [("Alt+", ALT), ("Ctrl+", CTRL), ("Cmd+", CMD)] {
            for key in [
                Key::Up,
                Key::Down,
                Key::Left,
                Key::Right,
                Key::Home,
                Key::End,
            ] {
                let step = format!("{held}{key:?} goes to the app");
                self.press(&step, key, mods, on, Takes::App)?;
            }
        }
        for key in [Key::Text("q".into()), Key::PageDown] {
            let step = format!("{key:?} goes to the app");
            self.press(&step, key, PLAIN, on, Takes::App)?;
        }
        Ok(())
    }

    fn presses(&mut self) -> Result<(), PatternError> {
        for on in self.order() {
            let item = &self.p.items[on];
            self.focus_item(on)?;
            for (key, word) in [(Key::Enter, "Enter"), (Key::Text(" ".into()), "Space")] {
                if item.enabled {
                    self.presses += 1;
                    self.pressed = item.name.clone();
                }
                let step = format!("{word} on {}", item.name);
                self.press(&step, key, PLAIN, on, Takes::App)?;
            }
        }
        Ok(())
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let order = self.order();
        let enabled = |&&i: &&usize| self.p.items[i].enabled;
        let on_enabled = order.iter().find(enabled).copied();
        let on_disabled = order.iter().find(|i| !enabled(i)).copied();
        for on in on_enabled.into_iter().chain(on_disabled) {
            let item = &self.p.items[on];
            let key = self.keys[on].clone();
            let step = format!("the pointer goes down on {}", item.name);
            let shown = key.clone();
            self.run.rt.update(move |_, tx| tx.scroll_into_view(shown));
            self.run.rt.frame(FRAME);
            self.run.settle(&step)?;
            let (x, y) = self.run.point(&step, &key)?;
            self.run.hover_at((x, y));
            self.run.rt.pointer_down(x, y);
            self.run.rt.frame(FRAME);
            let tree = self.run.settle(&step)?;
            self.landed(on, false);
            self.expect(&step, &tree)?;
            let step = format!("the pointer comes up on {}", item.name);
            self.run.rt.pointer_up(x, y);
            self.run.rt.frame(FRAME);
            let tree = self.run.settle(&step)?;
            if item.enabled {
                self.presses += 1;
                self.pressed = item.name.clone();
            }
            self.expect(&step, &tree)?;
            self.walk_tab_stop_with_tab_and_shift_tab(&step)?;
        }
        Ok(())
    }

    fn order(&self) -> Vec<usize> {
        (0..self.p.items.len())
            .filter(|&i| takes_focus(self.p, i))
            .collect()
    }
}

struct Drawn {
    rect: [f32; 4],
    /// The width and height of the part in view.
    seen: [f32; 2],
    /// The most of them that can be: the item's own, or those of the scrolling element around it
    /// where that is smaller.
    fits: [f32; 2],
}

impl Drawn {
    /// The size in view: `fits` when no more than a rounded clip is missing from it.
    fn seen_within_a_point(&self) -> [f32; 2] {
        let near = |(fits, seen): (&f32, f32)| (fits - seen).abs() < A_POINT;
        match self.fits.iter().zip(self.seen).all(near) {
            true => self.fits,
            false => self.seen,
        }
    }
}

fn takes_focus(p: &SpatialFocusPattern, i: usize) -> bool {
    p.items[i].enabled || p.disabled_items == ExpectedDisabledItems::Focusable
}
