use rune::{Key, Runtime};
use serde_json::Value;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedMenuItem, ExpectedMenuKind, FRAME, PatternError, PatternReport, PopupFixture, actions,
    all, bounds, middle, named, states,
};

const MENU: &str = "menu";
const ITEM_ROLES: [&str; 3] = ["menu-item", "menu-item-check-box", "menu-item-radio"];
const REFERENCE_PAD: f32 = 8.0;
const ABOVE_THE_AREAS_BOTTOM: f32 = 20.0;
/// How far a second right-click keeps from the menu and the area's controls, and the step it
/// searches the area in.
const CLEARANCE: f32 = 4.0;
const SHORT_OF: f64 = 0.0005;
const PAST: f64 = 0.001;

/// A menu button whose menu has submenus. Its root items must hold:
/// - an enabled submenu item whose next item is enabled too, which the checks open and cross
///   from. The chain of first enabled submenu items under it is followed to its end, and
///   somewhere along it there must be an enabled action that closes the menu;
/// - a second enabled submenu item, for the switch between siblings.
///
/// A disabled submenu item in the root, and an enabled checkbox along the chain that keeps
/// the menu open, are checked when present.
///
/// The fixture lays the menu out as a kit does: items as rows one under the other, and room
/// beside the menu for a submenu on the side the layout runs toward.
#[derive(Clone, Debug)]
pub struct SubmenuPattern {
    /// The trigger and what sits around it.
    pub fixture: PopupFixture,
    /// The root's items, each submenu item with its own
    /// ([`ExpectedMenuKind::Submenu`]).
    pub items: Vec<ExpectedMenuItem>,
    /// The fixture's layer is right to left ([`Layer::rtl`](crate::Layer::rtl)): the arrows
    /// that open and close a submenu swap, and a submenu opens to its item's left.
    pub rtl: bool,
    /// Seconds the pointer rests on a submenu item before its submenu opens.
    pub open_delay: f64,
    /// Seconds a crossing may rest before it gives up.
    pub rest: f64,
}

/// A context menu over an area.
#[derive(Clone, Debug)]
pub struct ContextMenuPattern {
    /// The area: at least 200 by 80 points, at least 20 points from the window's edges, with
    /// room for the menu below and to the right of its top left part. A right-click goes 30
    /// points in from its left edge and 20 up from its bottom. Some of the area above and left
    /// of that point is clear of focusable controls, for a second right-click.
    pub area_key: String,
    /// The menu's accessible name.
    pub name: String,
    /// A focusable control outside the area: focused before a right-click, it has focus
    /// again when the menu closes.
    pub before_key: String,
    /// A focusable control inside the area, from which the keyboard opens the menu.
    pub inner_key: String,
    /// A pressable element outside the area and the menu, whose accessible name is the number
    /// of presses it has taken.
    pub outside_key: String,
    /// An element whose accessible name is the app's callback log, one line per activation:
    /// the item's name.
    pub log_key: String,
    /// The menu's items, the first an enabled action that closes the menu.
    pub items: Vec<ExpectedMenuItem>,
}

fn fixture_error(rule: &str, observed: String) -> PatternError {
    PatternError::Assertion {
        step: "fixture".into(),
        expected: rule.to_owned(),
        observed,
    }
}

fn submenu_items(item: &ExpectedMenuItem) -> &[ExpectedMenuItem] {
    match &item.kind {
        ExpectedMenuKind::Submenu(items) => items,
        _ => &[],
    }
}

fn opens(item: &ExpectedMenuItem) -> bool {
    item.enabled && !submenu_items(item).is_empty()
}

fn menus(tree: &Value) -> Vec<&Value> {
    all(tree, |n| n["role"] == MENU)
}

fn names(nodes: &[&Value]) -> Vec<String> {
    nodes
        .iter()
        .map(|n| n["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// On `[x, y, w, h]` or within [`CLEARANCE`] of it.
fn near([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    px >= x - CLEARANCE && px <= x + w + CLEARANCE && py >= y - CLEARANCE && py <= y + h + CLEARANCE
}

fn strictly_inside([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    px > x && px < x + w && py > y && py < y + h
}

fn reference_in_triangle(a: (f32, f32), b: (f32, f32), c: (f32, f32), p: (f32, f32)) -> bool {
    let side = |from: (f32, f32), to: (f32, f32)| {
        (p.0 - to.0) * (from.1 - to.1) - (from.0 - to.0) * (p.1 - to.1)
    };
    let sides = [side(a, b), side(b, c), side(c, a)];
    !(sides.iter().any(|s| *s < 0.0) && sides.iter().any(|s| *s > 0.0))
}

impl<S: 'static> PatternRun<'_, S> {
    fn tree(&self) -> Value {
        self.rt.accessibility_json()
    }

    fn frames(&mut self, count: usize) -> Value {
        for _ in 0..count {
            self.rt.frame(FRAME);
        }
        self.tree()
    }

    fn open_menus(
        &mut self,
        step: &str,
        tree: &Value,
        expected: &[&str],
    ) -> Result<(), PatternError> {
        let expected: Vec<String> = expected.iter().map(|name| (*name).to_owned()).collect();
        self.check(
            &format!("{step}: the open menus, by name"),
            expected,
            names(&menus(tree)),
        )
    }

    fn expect_focus_on(
        &mut self,
        step: &str,
        tree: &Value,
        name: &str,
        ring: bool,
    ) -> Result<(), PatternError> {
        let focused = all(tree, |n| states(n).contains(&"focused"));
        self.check(
            &format!("{step}: what has focus"),
            vec![name.to_owned()],
            names(&focused),
        )?;
        let rings: Vec<bool> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| e.focus_visible)
            .collect();
        self.check(&format!("{step}: the focus ring"), vec![ring], rings)
    }

    fn item<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
        name: &str,
    ) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| {
            n["name"] == name && ITEM_ROLES.contains(&n["role"].as_str().unwrap_or_default())
        });
        self.check(&format!("{step}: one item named {name}"), 1, found.len())?;
        Ok(found[0])
    }

    fn menu<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
        name: &str,
    ) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| n["role"] == MENU && n["name"] == name);
        self.check(&format!("{step}: one menu named {name}"), 1, found.len())?;
        Ok(found[0])
    }

    fn move_to(&mut self, at: (f32, f32)) -> Value {
        self.hover_at(at);
        self.tree()
    }

    fn press_at(&mut self, step: &str, (x, y): (f32, f32)) -> Result<Value, PatternError> {
        self.hover_at((x, y));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.frame(FRAME);
        self.settle(step)
    }

    fn right_click(&mut self, (x, y): (f32, f32)) -> Value {
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.rt.frame(FRAME);
        self.tree()
    }

    fn last_logged(
        &mut self,
        step: &str,
        tree: &Value,
        log_key: &str,
        expected: &str,
    ) -> Result<(), PatternError> {
        let log = self.keyed(step, tree, log_key)?;
        let last = log["name"].as_str().unwrap_or_default().lines().last();
        self.check(
            &format!("{step}: the last line of the app's log"),
            Some(expected),
            last,
        )
    }

    fn close_menus(&mut self, step: &str) -> Result<Value, PatternError> {
        let mut tree = self.settle(step)?;
        for _ in 0..8 {
            if menus(&tree).is_empty() {
                break;
            }
            tree = self.key(step, Key::Escape, PLAIN)?;
        }
        self.open_menus(step, &tree, &[])?;
        Ok(tree)
    }
}

struct SubmenuKeys {
    into: Key,
    out_of: Key,
}

struct Plan<'a> {
    chain: Vec<&'a ExpectedMenuItem>,
    below: &'a ExpectedMenuItem,
    sibling: &'a ExpectedMenuItem,
    disabled: Option<&'a ExpectedMenuItem>,
    action: ItemAtDepth<'a>,
    checkbox: Option<ItemAtDepth<'a>>,
}

#[derive(Clone, Copy)]
struct ItemAtDepth<'a> {
    depth: usize,
    item: &'a ExpectedMenuItem,
}

impl<'a> Plan<'a> {
    fn of(p: &'a SubmenuPattern) -> Result<Self, PatternError> {
        let listed = || format!("{:?}", names_of(&p.items));
        let (parent, below) = p
            .items
            .windows(2)
            .find(|pair| opens(&pair[0]) && pair[1].enabled)
            .map(|pair| (&pair[0], &pair[1]))
            .ok_or_else(|| {
                fixture_error(
                    "an enabled submenu item followed by an enabled item",
                    listed(),
                )
            })?;
        let sibling = p
            .items
            .iter()
            .find(|item| opens(item) && item.name != parent.name)
            .ok_or_else(|| fixture_error("a second enabled submenu item", listed()))?;
        let mut chain = vec![parent];
        while let Some(next) = submenu_items(chain[chain.len() - 1])
            .iter()
            .find(|item| opens(item))
        {
            chain.push(next);
        }
        let along = |wanted: fn(&ExpectedMenuItem) -> bool| {
            chain.iter().enumerate().rev().find_map(|(depth, level)| {
                let item = submenu_items(level).iter().find(|item| wanted(item))?;
                Some(ItemAtDepth {
                    depth: depth + 1,
                    item,
                })
            })
        };
        let action =
            along(|item| item.enabled && item.closes && item.kind == ExpectedMenuKind::Action)
                .ok_or_else(|| {
                    fixture_error(
                        "an enabled action that closes the menu, in a submenu of the chain",
                        format!(
                            "{:?}",
                            names_of(&chain.iter().copied().cloned().collect::<Vec<_>>())
                        ),
                    )
                })?;
        let checkbox = along(|item| {
            item.enabled && !item.closes && matches!(item.kind, ExpectedMenuKind::Checkbox { .. })
        });
        Ok(Plan {
            below,
            sibling,
            disabled: p
                .items
                .iter()
                .find(|item| !item.enabled && !submenu_items(item).is_empty()),
            action,
            checkbox,
            chain,
        })
    }
}

fn names_of(items: &[ExpectedMenuItem]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

fn lands_on(item: &ExpectedMenuItem) -> &str {
    submenu_items(item)
        .iter()
        .find(|item| item.enabled)
        .map_or(item.name.as_str(), |first| first.name.as_str())
}

pub(super) fn check_submenu<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SubmenuPattern,
) -> Result<PatternReport, PatternError> {
    let mut check = SubmenuCheck {
        run: PatternRun::new(rt),
        p,
        plan: Plan::of(p)?,
    };
    check.keys()?;
    check.disabled_item()?;
    check.checkable_item()?;
    check.tab()?;
    check.action()?;
    check.hover_delay()?;
    check.root_escape()?;
    check.crossing_rests()?;
    check.crossing_turns_back()?;
    check.sibling_switch()?;
    check.press_in_a_submenu()?;
    check.pending_hover_dies_with_the_menu()?;
    check.run.report.result()
}

struct SubmenuCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a SubmenuPattern,
    plan: Plan<'a>,
}

struct Crossing {
    leaves: (f32, f32),
    heads_there: (f32, f32),
    turns_back: (f32, f32),
}

impl<'a, S: 'static> SubmenuCheck<'a, S> {
    fn root(&self) -> &'a str {
        let p: &'a SubmenuPattern = self.p;
        &p.fixture.name
    }

    fn parent(&self) -> &'a ExpectedMenuItem {
        self.plan.chain[0]
    }

    fn submenu_keys(&self) -> SubmenuKeys {
        match self.p.rtl {
            false => SubmenuKeys {
                into: Key::Right,
                out_of: Key::Left,
            },
            true => SubmenuKeys {
                into: Key::Left,
                out_of: Key::Right,
            },
        }
    }

    fn open_to(&self, depth: usize) -> Vec<&'a str> {
        let chain = self.plan.chain[..depth]
            .iter()
            .map(|item| item.name.as_str());
        std::iter::once(self.root()).chain(chain).collect()
    }

    fn open_by_key(&mut self, step: &str) -> Result<Value, PatternError> {
        let f = &self.p.fixture;
        self.run.close_menus(step)?;
        self.run.focus(step, &f.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.run.open_menus(step, &tree, &[self.root()])?;
        self.run
            .expect_focus_on(step, &tree, &self.p.items[0].name, true)?;
        Ok(tree)
    }

    fn open_by_press(&mut self, step: &str) -> Result<Value, PatternError> {
        self.run.close_menus(step)?;
        let tree = self.run.click(step, &self.p.fixture.trigger_key)?;
        self.run.open_menus(step, &tree, &[self.root()])?;
        Ok(tree)
    }

    fn go_to(&mut self, step: &str, name: &str, len: usize) -> Result<Value, PatternError> {
        let mut tree = self.run.settle(step)?;
        for _ in 0..len {
            if names(&all(&tree, |n| states(n).contains(&"focused"))) == [name] {
                break;
            }
            tree = self.run.key(step, Key::Down, PLAIN)?;
        }
        self.run.expect_focus_on(step, &tree, name, true)?;
        Ok(tree)
    }

    fn descend(&mut self, step: &str, depth: usize) -> Result<Value, PatternError> {
        let SubmenuKeys { into, .. } = self.submenu_keys();
        let mut items: &[ExpectedMenuItem] = &self.p.items;
        let mut tree = self.run.settle(step)?;
        for level in 0..depth {
            let trigger = self.plan.chain[level];
            self.go_to(step, &trigger.name, items.len())?;
            tree = self.run.key(step, into.clone(), PLAIN)?;
            let open = self.open_to(level + 1);
            self.run.open_menus(step, &tree, &open)?;
            self.run
                .expect_focus_on(step, &tree, lands_on(trigger), true)?;
            items = submenu_items(trigger);
        }
        Ok(tree)
    }

    fn hover_open(&mut self, step: &str, name: &str) -> Result<Value, PatternError> {
        let tree = self.run.tree();
        let at = middle(bounds(self.run.item(step, &tree, name)?));
        self.run.move_to(at);
        self.run.rt.frame(self.p.open_delay + PAST);
        let tree = self.run.frames(3);
        self.run.open_menus(step, &tree, &[self.root(), name])?;
        Ok(tree)
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let SubmenuKeys { into, out_of } = self.submenu_keys();
        let parent = self.parent();
        let deepest = self.plan.chain.len();

        let tree = self.run.close_menus("closed")?;
        let trigger = self.run.keyed("closed", &tree, &f.trigger_key)?;
        self.run.check(
            "the trigger's hasPopup",
            MENU,
            trigger["hasPopup"].as_str().unwrap_or_default(),
        )?;

        let step = "Enter opens the menu";
        let tree = self.open_by_key(step)?;
        let menu: Vec<String> = self.run.menu(step, &tree, &f.name)?["key"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        let trigger = self.run.keyed(step, &tree, &f.trigger_key)?;
        self.run.check(
            &format!("{step}: the trigger is expanded"),
            true,
            states(trigger).contains(&"expanded"),
        )?;
        self.run.check(
            &format!("{step}: the trigger controls the menu"),
            menu,
            named(trigger, "controls"),
        )?;
        // The menu is modal. Rune keeps its trigger in the tree, readable but inert.
        self.run.check(
            &format!("{step}: the menu leaves the trigger inert"),
            Vec::<&str>::new(),
            actions(trigger),
        )?;
        let step = format!("Down to {}", parent.name);
        let tree = self.go_to(&step, &parent.name, self.p.items.len())?;
        let item = self.run.item(&step, &tree, &parent.name)?;
        self.run.check(
            &format!("{step}: its role"),
            ITEM_ROLES[0],
            item["role"].as_str().unwrap_or_default(),
        )?;
        self.run.check(
            &format!("{step}: collapsed while its submenu is closed"),
            true,
            states(item).contains(&"collapsed"),
        )?;
        self.run.check(
            &format!("{step}: its hasPopup"),
            MENU,
            item["hasPopup"].as_str().unwrap_or_default(),
        )?;

        let openers = [
            ("the forward arrow", into.clone()),
            ("Enter", Key::Enter),
            ("Space", Key::Text(" ".into())),
        ];
        let closers = [
            ("the backward arrow", out_of.clone()),
            ("Escape", Key::Escape),
            ("the backward arrow", out_of.clone()),
        ];
        for ((opener, open), (closer, close)) in openers.into_iter().zip(closers) {
            let step = format!("{opener} on {}", parent.name);
            let tree = self.run.key(&step, open, PLAIN)?;
            self.run.open_menus(&step, &tree, &self.open_to(1))?;
            self.run
                .expect_focus_on(&step, &tree, lands_on(parent), true)?;
            let item = self.run.item(&step, &tree, &parent.name)?;
            self.run.check(
                &format!("{step}: expanded while its submenu is open"),
                true,
                states(item).contains(&"expanded"),
            )?;
            let submenu = self.run.menu(&step, &tree, &parent.name)?;
            let submenu_key = submenu["key"].as_str().unwrap_or_default().to_owned();
            self.run.check(
                &format!("{step}: the row owns its submenu, laid out beside the menu"),
                vec![submenu_key],
                super::named(item, "owns"),
            )?;
            self.expect_placement(&step, &tree)?;

            let step = format!("{closer} in {}'s submenu", parent.name);
            let tree = self.run.key(&step, close, PLAIN)?;
            self.run.open_menus(&step, &tree, &[self.root()])?;
            self.run.expect_focus_on(&step, &tree, &parent.name, true)?;
        }

        let step = format!("the forward arrow, {deepest} submenus deep");
        self.descend(&step, deepest)?;
        for depth in (0..deepest).rev() {
            let step = format!("the backward arrow closes submenu {}", depth + 1);
            let tree = self.run.key(&step, out_of.clone(), PLAIN)?;
            self.run.open_menus(&step, &tree, &self.open_to(depth))?;
            self.run
                .expect_focus_on(&step, &tree, &self.plan.chain[depth].name, true)?;
        }
        let step = "the backward arrow in the root";
        let tree = self.run.key(step, out_of, PLAIN)?;
        self.run.open_menus(step, &tree, &[self.root()])
    }

    fn expect_placement(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let name = &self.parent().name;
        let item = bounds(self.run.item(step, tree, name)?);
        let submenu = bounds(self.run.menu(step, tree, name)?);
        let (side, apart) = match self.p.rtl {
            false => ("right", submenu[0] - (item[0] + item[2])),
            true => ("left", item[0] - (submenu[0] + submenu[2])),
        };
        self.run.check(
            &format!("{step}: the submenu starts at its item's {side} edge"),
            true,
            apart.abs() <= 1.0,
        )
    }

    fn disabled_item(&mut self) -> Result<(), PatternError> {
        let Some(disabled) = self.plan.disabled else {
            return Ok(());
        };
        let SubmenuKeys { into, .. } = self.submenu_keys();
        self.open_by_key("before the disabled submenu item")?;
        self.go_to(
            "to the disabled submenu item",
            &disabled.name,
            self.p.items.len(),
        )?;
        for (name, key) in [
            ("the forward arrow", into),
            ("Enter", Key::Enter),
            ("Space", Key::Text(" ".into())),
        ] {
            let step = format!("{name} on the disabled {}", disabled.name);
            let tree = self.run.key(&step, key, PLAIN)?;
            self.run.open_menus(&step, &tree, &[self.root()])?;
            self.run
                .expect_focus_on(&step, &tree, &disabled.name, true)?;
        }
        Ok(())
    }

    fn checkable_item(&mut self) -> Result<(), PatternError> {
        let Some(ItemAtDepth {
            depth,
            item: checkbox,
        }) = self.plan.checkbox
        else {
            return Ok(());
        };
        let level = submenu_items(self.plan.chain[depth - 1]);
        self.open_by_key("before the checkbox")?;
        self.descend("to the checkbox's submenu", depth)?;
        let tree = self.go_to("to the checkbox", &checkbox.name, level.len())?;
        let was =
            states(self.run.item("the checkbox", &tree, &checkbox.name)?).contains(&"checked");

        let step = format!("Space on the checkbox {}", checkbox.name);
        let tree = self.run.space(&step)?;
        self.run.open_menus(&step, &tree, &self.open_to(depth))?;
        self.run
            .expect_focus_on(&step, &tree, &checkbox.name, true)?;
        let now = states(self.run.item(&step, &tree, &checkbox.name)?).contains(&"checked");
        self.run
            .check(&format!("{step}: its checked state flips"), !was, now)
    }

    fn tab(&mut self) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let deepest = self.plan.chain.len();
        for (mods, lands, name) in [
            (PLAIN, &f.after_key, "Tab"),
            (SHIFT, &f.before_key, "Shift+Tab"),
        ] {
            self.open_by_key("before Tab")?;
            self.descend("before Tab", deepest)?;
            let step = format!("{name}, {deepest} submenus deep");
            let tree = self.run.key(&step, Key::Tab, mods)?;
            self.run.open_menus(&step, &tree, &[])?;
            self.run.focused(&step, lands, true)?;
        }
        Ok(())
    }

    fn action(&mut self) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let ItemAtDepth {
            depth,
            item: action,
        } = self.plan.action;
        let level = submenu_items(self.plan.chain[depth - 1]);
        self.open_by_key("before the action")?;
        self.descend("to the action's submenu", depth)?;
        self.go_to("to the action", &action.name, level.len())?;

        let step = format!("Enter on {}, {depth} submenus deep", action.name);
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.run.open_menus(&step, &tree, &[])?;
        self.run.focused(&step, &f.trigger_key, true)?;
        self.run.last_logged(&step, &tree, &f.log_key, &action.name)
    }

    fn hover_delay(&mut self) -> Result<(), PatternError> {
        let name = &self.parent().name;
        let tree = self.open_by_press("before the hover")?;
        let at = middle(bounds(self.run.item("the hover", &tree, name)?));

        let step = format!("the pointer moves onto {name}");
        let tree = self.run.move_to(at);
        self.run.open_menus(&step, &tree, &[self.root()])?;
        self.run.expect_focus_on(&step, &tree, name, false)?;

        let step = format!("the pointer keeps moving over {name}");
        for nudge in [1.0, 2.0, 3.0] {
            self.run.rt.frame(self.p.open_delay * 0.6);
            let tree = self.run.move_to((at.0 + nudge, at.1));
            self.run.open_menus(&step, &tree, &[self.root()])?;
        }

        let step = format!("just short of the open delay after the pointer came to rest on {name}");
        self.run.rt.frame(self.p.open_delay - SHORT_OF);
        let tree = self.run.tree();
        self.run.open_menus(&step, &tree, &[self.root()])?;

        let step = format!("two frames past the open delay at rest on {name}");
        self.run.rt.frame(PAST);
        let tree = self.run.frames(2);
        self.run.open_menus(&step, &tree, &[self.root(), name])?;
        self.run.expect_focus_on(&step, &tree, name, false)?;
        self.expect_placement(&step, &tree)
    }

    fn root_escape(&mut self) -> Result<(), PatternError> {
        let name = &self.parent().name;
        self.open_by_press("before Escape in the root")?;
        self.hover_open("a submenu the pointer opened", name)?;
        let step = "Escape in the root under a submenu the pointer opened";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.run.open_menus(step, &tree, &[])?;
        self.run.focused(step, &self.p.fixture.trigger_key, false)
    }

    fn crossing(&mut self, tree: &Value) -> Result<Crossing, PatternError> {
        let (name, below) = (&self.parent().name, &self.plan.below.name);
        let item = bounds(self.run.item("the crossing", tree, name)?);
        let under = bounds(self.run.item("the crossing", tree, below)?);
        let submenu = bounds(self.run.menu("the crossing", tree, name)?);
        let from = item[0] + item[2] / 2.0;
        let near = match submenu[0] >= from {
            true => submenu[0],
            false => submenu[0] + submenu[2],
        };
        let toward = |part: f32| from + (near - from) * part;
        let level = under[1] + under[3] / 2.0;
        let crossing = Crossing {
            leaves: (from, under[1] + 1.0),
            heads_there: (toward(0.6), level),
            turns_back: (toward(0.2), level),
        };
        let path = [crossing.leaves, crossing.heads_there, crossing.turns_back];
        let over_the_item_below = path.iter().all(|at| {
            strictly_inside(under, *at)
                && !strictly_inside(item, *at)
                && !strictly_inside(submenu, *at)
        });
        let heads_for_the_submenu = reference_in_triangle(
            crossing.leaves,
            (near, submenu[1] - REFERENCE_PAD),
            (near, submenu[1] + submenu[3] + REFERENCE_PAD),
            crossing.heads_there,
        );
        if !(over_the_item_below && heads_for_the_submenu) {
            return Err(fixture_error(
                "items laid out so that a pointer can cross the item below a submenu's item \
                 on its way to the submenu",
                format!("{name} at {item:?}, {below} at {under:?}, the submenu at {submenu:?}"),
            ));
        }
        Ok(crossing)
    }

    fn crossing_under_way(&mut self) -> Result<Crossing, PatternError> {
        let (name, below) = (&self.parent().name, &self.plan.below.name);
        self.open_by_press("before the crossing")?;
        let tree = self.hover_open("before the crossing", name)?;
        let path = self.crossing(&tree)?;
        for (step, at) in [
            (
                format!("the pointer leaves {name} onto {below}"),
                path.leaves,
            ),
            (
                format!("the pointer crosses {below} toward the submenu"),
                path.heads_there,
            ),
        ] {
            let tree = self.run.move_to(at);
            self.run.open_menus(&step, &tree, &[self.root(), name])?;
            self.run.expect_focus_on(&step, &tree, name, false)?;
        }
        Ok(path)
    }

    fn crossing_rests(&mut self) -> Result<(), PatternError> {
        let (name, below) = (&self.parent().name, &self.plan.below.name);
        self.crossing_under_way()?;

        let step = format!("just short of the rest time over {below}");
        self.run.rt.frame(self.p.rest - SHORT_OF);
        let tree = self.run.tree();
        self.run.open_menus(&step, &tree, &[self.root(), name])?;
        self.run.expect_focus_on(&step, &tree, name, false)?;

        let step = format!("two frames past the rest time over {below}");
        self.run.rt.frame(PAST);
        let tree = self.run.frames(2);
        self.run.open_menus(&step, &tree, &[self.root()])?;
        self.run.expect_focus_on(&step, &tree, below, false)
    }

    fn crossing_turns_back(&mut self) -> Result<(), PatternError> {
        let below = &self.plan.below.name;
        let path = self.crossing_under_way()?;
        let step = format!("the pointer turns back over {below}");
        let tree = self.run.move_to(path.turns_back);
        self.run.open_menus(&step, &tree, &[self.root()])?;
        self.run.expect_focus_on(&step, &tree, below, false)
    }

    fn sibling_switch(&mut self) -> Result<(), PatternError> {
        let (name, sibling) = (&self.parent().name, &self.plan.sibling.name);
        self.open_by_press("before the switch")?;
        let tree = self.hover_open("before the switch", name)?;
        let item = bounds(self.run.item("the switch", &tree, name)?);
        let other = bounds(self.run.item("the switch", &tree, sibling)?);
        let submenu = bounds(self.run.menu("the switch", &tree, name)?);
        let away = match submenu[0] >= item[0] + item[2] / 2.0 {
            true => -8.0,
            false => 8.0,
        };
        let (x, y) = middle(other);

        self.run.move_to((x, y));
        let step = format!("the pointer moves on over {sibling}, away from the submenu");
        let tree = self.run.move_to((x + away, y));
        self.run.open_menus(&step, &tree, &[self.root()])?;
        self.run.expect_focus_on(&step, &tree, sibling, false)?;

        let step = format!("just short of the open delay on {sibling}");
        self.run.rt.frame(self.p.open_delay - SHORT_OF);
        let tree = self.run.tree();
        self.run.open_menus(&step, &tree, &[self.root()])?;

        let step = format!("two frames past the open delay on {sibling}");
        self.run.rt.frame(PAST);
        let tree = self.run.frames(2);
        self.run.open_menus(&step, &tree, &[self.root(), sibling])
    }

    fn press_in_a_submenu(&mut self) -> Result<(), PatternError> {
        let f = &self.p.fixture;
        let name = &self.parent().name;
        let ItemAtDepth {
            depth,
            item: action,
        } = self.plan.action;
        let step = format!("a press on {name}");
        let tree = self.open_by_press(&step)?;
        let at = middle(bounds(self.run.item(&step, &tree, name)?));
        let tree = self.run.press_at(&step, at)?;
        self.run.open_menus(&step, &tree, &[self.root(), name])?;
        self.run.expect_focus_on(&step, &tree, name, false)?;

        let again = format!("a second press on {name}");
        let tree = self.run.press_at(&again, at)?;
        self.run.open_menus(&again, &tree, &[self.root(), name])?;

        if depth != 1 {
            return Ok(());
        }
        let step = format!("a press on {} in the submenu", action.name);
        let at = middle(bounds(self.run.item(&step, &tree, &action.name)?));
        let tree = self.run.press_at(&step, at)?;
        self.run.open_menus(&step, &tree, &[])?;
        self.run.focused(&step, &f.trigger_key, false)?;
        self.run.last_logged(&step, &tree, &f.log_key, &action.name)
    }

    fn pending_hover_dies_with_the_menu(&mut self) -> Result<(), PatternError> {
        let name = &self.parent().name;
        let tree = self.open_by_press("before a hover that the menu's close cuts short")?;
        let at = middle(bounds(self.run.item("the hover", &tree, name)?));
        self.run.move_to(at);
        self.run.rt.frame(self.p.open_delay / 2.0);

        let step = "Escape half way through the open delay";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.run.open_menus(step, &tree, &[])?;
        let step = "well past the open delay of a menu that closed";
        self.run.rt.frame(self.p.open_delay * 2.0);
        let tree = self.run.frames(3);
        self.run.open_menus(step, &tree, &[])
    }
}

pub(super) fn check_context_menu<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ContextMenuPattern,
) -> Result<PatternReport, PatternError> {
    let first = p
        .items
        .first()
        .filter(|item| item.enabled && item.closes && item.kind == ExpectedMenuKind::Action)
        .ok_or_else(|| {
            fixture_error(
                "a first item that is an enabled action and closes the menu",
                format!("{:?}", names_of(&p.items)),
            )
        })?;
    let mut check = ContextMenuCheck {
        run: PatternRun::new(rt),
        p,
        first,
    };
    check.right_click()?;
    check.keyboard()?;
    check.right_click_while_open()?;
    check.outside_press()?;
    check.activation()?;
    check.run.report.result()
}

struct ContextMenuCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a ContextMenuPattern,
    first: &'a ExpectedMenuItem,
}

impl<S: 'static> ContextMenuCheck<'_, S> {
    fn rect(&mut self, step: &str, key: &str) -> Result<[f32; 4], PatternError> {
        let rects: Vec<[f32; 4]> = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.run
            .check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        Ok(rects[0])
    }

    fn in_area(&mut self, step: &str, across: f32) -> Result<(f32, f32), PatternError> {
        let [x, y, w, h] = self.rect(step, &self.p.area_key)?;
        if w < 200.0 || h < 80.0 {
            return Err(fixture_error(
                "an area at least 200 by 80 points",
                format!("{:?}", [x, y, w, h]),
            ));
        }
        Ok((x + across, y + h - ABOVE_THE_AREAS_BOTTOM))
    }

    /// A point in the area off the menu open at `first` and off every focusable element. It
    /// lies above and left of `first`, so a menu opened there has at least the room below and
    /// to the right that it had at `first`.
    fn elsewhere_in_area(
        &mut self,
        step: &str,
        tree: &Value,
        first: (f32, f32),
    ) -> Result<(f32, f32), PatternError> {
        let p = self.p;
        let [x, y, _, _] = self.rect(step, &p.area_key)?;
        let menu = bounds(self.run.menu(step, tree, &p.name)?);
        let mut taken: Vec<[f32; 4]> = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focusable && !e.exiting && e.key.as_deref() != Some(&p.area_key))
            .map(|e| e.rect)
            .collect();
        taken.push(menu);
        let clear = |at: (f32, f32)| !taken.iter().any(|&r| near(r, at));
        let mut below = first.1 - CLEARANCE;
        while below > y + CLEARANCE {
            let mut across = first.0;
            while across > x + CLEARANCE {
                if clear((across, below)) {
                    return Ok((across, below));
                }
                across -= CLEARANCE;
            }
            below -= CLEARANCE;
        }
        Err(fixture_error(
            "room in the area above and left of the first right-click, off its controls",
            format!("the area at {:?}, the menu at {menu:?}", (x, y)),
        ))
    }

    fn expect_open_at(
        &mut self,
        step: &str,
        tree: &Value,
        at: (f32, f32),
    ) -> Result<(), PatternError> {
        let p = self.p;
        self.run.open_menus(step, tree, &[&p.name])?;
        let [x, y, _, _] = bounds(self.run.menu(step, tree, &p.name)?);
        self.run.check(
            &format!("{step}: the menu's corner is at {at:?}"),
            true,
            (x - at.0).abs() <= 1.0 && (y - at.1).abs() <= 1.0,
        )
    }

    fn closed(&mut self, step: &str) -> Result<Value, PatternError> {
        self.run.close_menus(step)
    }

    fn right_click(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.closed("closed")?;
        self.run.focus("focus outside the area", &p.before_key)?;
        let at = self.in_area("a right-click in the area", 30.0)?;

        let step = "a right-click in the area";
        let tree = self.run.right_click(at);
        self.expect_open_at(step, &tree, at)?;
        self.run.expect_focus_on(step, &tree, &p.name, false)?;
        // The menu is modal. With no trigger to keep readable, it leaves only itself in the tree.
        self.run.check(
            &format!("{step}: the menu hides the control outside it"),
            0,
            all(&tree, |n| n["key"] == p.before_key.as_str()).len(),
        )?;
        let menu = self.run.menu(step, &tree, &p.name)?;
        let items = all(menu, |n| {
            ITEM_ROLES.contains(&n["role"].as_str().unwrap_or_default())
        });
        let expected: Vec<String> = p.items.iter().map(|item| item.name.clone()).collect();
        self.run.check(
            &format!("{step}: its items, in order"),
            expected,
            names(&items),
        )?;

        let step = "Escape after a right-click";
        let tree = self.run.key(step, Key::Escape, PLAIN)?;
        self.run.open_menus(step, &tree, &[])?;
        self.run.focused(step, &p.before_key, false)
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        for (name, key, mods) in [
            ("Shift+F10", Key::Function(10), SHIFT),
            ("the Menu key", Key::ContextMenu, PLAIN),
        ] {
            self.closed("before a keyboard open")?;
            self.run.focus("focus inside the area", &p.inner_key)?;
            let [x, y, _, h] = self.rect("the control inside the area", &p.inner_key)?;

            let step = format!("{name} inside the area");
            let tree = self.run.key(&step, key, mods)?;
            self.expect_open_at(&step, &tree, (x, y + h))?;
            self.run
                .expect_focus_on(&step, &tree, &self.first.name, true)?;

            let step = format!("Escape after {name}");
            let tree = self.run.key(&step, Key::Escape, PLAIN)?;
            self.run.open_menus(&step, &tree, &[])?;
            self.run.focused(&step, &p.inner_key, true)?;
        }
        Ok(())
    }

    fn right_click_while_open(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let tree = self.closed("before a second right-click")?;
        let before = self
            .run
            .presses("before a second right-click", &tree, &p.outside_key)?;
        self.run.focus("focus outside the area", &p.before_key)?;
        let first = self.in_area("a right-click in the area", 30.0)?;
        self.run.right_click(first);
        let tree = self.run.settle("a right-click in the area")?;

        let step = "a right-click over the open menu";
        let over = middle(bounds(self.run.item(step, &tree, &self.first.name)?));
        let tree = self.run.right_click(over);
        self.expect_open_at(step, &tree, first)?;

        let step = "a second right-click in the area";
        let second = self.elsewhere_in_area(step, &tree, first)?;
        let tree = self.run.right_click(second);
        if cfg!(target_os = "windows") {
            // Rune closes the menu and passes the press on, as Chrome does on Windows.
            self.expect_open_at(step, &tree, second)?;
            let tree = self.run.settle(step)?;
            self.run.expect_focus_on(step, &tree, &p.name, false)?;
        } else {
            // Rune closes the menu and the press goes no further, as Chrome does on macOS,
            // Linux and the web.
            let tree = self.run.settle(step)?;
            self.run.open_menus(step, &tree, &[])?;
            self.run.focused(step, &p.before_key, false)?;
            self.run.right_click(first);
            self.run.settle("a right-click in the area again")?;
        }

        let step = "a right-click outside the area";
        let outside = self.run.point(step, &p.outside_key)?;
        self.run.right_click(outside);
        let tree = self.run.settle(step)?;
        self.run.open_menus(step, &tree, &[])?;
        self.run.focused(step, &p.before_key, false)?;
        let after = self.run.presses(step, &tree, &p.outside_key)?;
        self.run
            .check(&format!("{step}: it reached nothing"), before, after)
    }

    fn outside_press(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let tree = self.closed("before an outside press")?;
        let before = self
            .run
            .presses("before an outside press", &tree, &p.outside_key)?;
        self.run.focus("focus outside the area", &p.before_key)?;
        let at = self.in_area("a right-click in the area", 30.0)?;
        self.run.right_click(at);
        self.run.settle("a right-click in the area")?;

        let step = "a press outside the open menu";
        let outside = self.run.point(step, &p.outside_key)?;
        let tree = self.run.press_at(step, outside)?;
        self.run.open_menus(step, &tree, &[])?;
        self.run.focused(step, &p.before_key, false)?;
        let after = self.run.presses(step, &tree, &p.outside_key)?;
        self.run
            .check(&format!("{step}: it reached nothing"), before, after)
    }

    fn activation(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.closed("before an activation")?;
        self.run.focus("focus inside the area", &p.inner_key)?;

        let step = format!("Enter on {}", self.first.name);
        self.run.key(&step, Key::ContextMenu, PLAIN)?;
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        self.run.open_menus(&step, &tree, &[])?;
        self.run.focused(&step, &p.inner_key, true)?;
        self.run
            .last_logged(&step, &tree, &p.log_key, &self.first.name)
    }
}
