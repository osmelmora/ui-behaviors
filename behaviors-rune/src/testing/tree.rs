use std::collections::{HashMap, HashSet};

use rune::accesskit::Action as Ak;
use rune::{Key, Mods, PhysicalInput, Runtime};
use serde_json::Value;

use super::overlay::PatternRun;
use super::{MissingSemantics, PatternError, PatternReport, all, bounds, middle, states};

/// A tree view between two focusable sentinels, checked through the keyboard, the pointer,
/// assistive-technology actions and the accessibility tree. Expected values come from the
/// fixture's outline and the pattern's rules, run on the checker's own model of which rows
/// show; never from `behaviors`.
///
/// The tree may be taller than its view and mount only the rows near it. The check turns the
/// wheel to bring a row into view before it presses the row, as a person would. Down and Up
/// walk every row that shows, or the first and last hundred when more than two hundred show.
///
/// The fixture names three elements by a count: how often the app's action ran, how many keys
/// reached the app's key handler around the tree (keys the tree passed on), and how many loads
/// the app started. A lazy branch's load ends by an assistive-technology Click on one of two
/// buttons outside the tree, which moves no focus.
#[derive(Clone, Debug)]
pub struct TreePattern {
    /// The `tree` element.
    pub tree_key: String,
    pub name: String,
    /// Focusable controls before and after the tree, in tree order.
    pub before_key: String,
    pub after_key: String,
    /// The outline at first, top level in order. Names are unique across the outline, and
    /// nothing starts selected.
    pub items: Vec<ExpectedTreeItem>,
    pub selection: ExpectedTreeSelection,
    /// Laid out right to left: Left enters a branch.
    pub rtl: bool,
    pub expand_on_press: bool,
    /// The tree says "Expanded" and "Collapsed" (on macOS by default).
    pub announces_disclosure: bool,
    /// A row's disclosure indicator is keyed this followed by the row's name.
    pub indicator_prefix: String,
    pub lazy: Option<LazyBranch>,
    pub app_collapse: Option<AppCollapse>,
    /// Named by how often the app's action ran.
    pub actions_key: String,
    /// Named by how many keys reached the app's key handler around the tree.
    pub app_keys_key: String,
}

/// One row of the outline as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedTreeItem {
    pub name: String,
    pub enabled: bool,
    /// Expanded at first. Only for a branch.
    pub expanded: bool,
    /// Empty for a leaf. A lazy branch lists none: [`LazyBranch`] names them.
    pub children: Vec<ExpectedTreeItem>,
    pub branch: bool,
}

impl ExpectedTreeItem {
    pub fn leaf(name: &str) -> Self {
        ExpectedTreeItem {
            name: name.to_owned(),
            enabled: true,
            expanded: false,
            children: Vec::new(),
            branch: false,
        }
    }

    pub fn branch(name: &str, expanded: bool, children: Vec<ExpectedTreeItem>) -> Self {
        ExpectedTreeItem {
            expanded,
            children,
            branch: true,
            ..ExpectedTreeItem::leaf(name)
        }
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedTreeSelection {
    /// Rows carry no selected state.
    None,
    Single {
        /// Automatic: every key move selects the enabled row it lands on.
        follows_focus: bool,
    },
    /// At this Rune revision it adds `Multiselectable` to the unsupported list.
    Multiple,
}

/// A branch whose children load, and the fixture's two ways to end its load.
#[derive(Clone, Debug)]
pub struct LazyBranch {
    /// An enabled, collapsed top-level branch with no children listed.
    pub name: String,
    /// Clicking it lists the children and reports success.
    pub succeed_key: String,
    /// Clicking it reports failure and lists nothing.
    pub fail_key: String,
    /// Named by how many loads the app started.
    pub loads_key: String,
    /// Clicking it drops the children: the branch needs a load again.
    pub unload_key: String,
    /// The children's names once loaded, in order. At least one.
    pub children: Vec<String>,
}

/// A pressable element outside the tree that collapses a branch, as an app's command would.
#[derive(Clone, Debug)]
pub struct AppCollapse {
    pub button_key: String,
    /// Enabled and expanded at first, with an expanded branch child that has children, so the
    /// active row can sit two levels inside it.
    pub collapses: String,
}

const FRAME: f64 = 1.0 / 60.0;
const PAUSE: f64 = 1.5;
/// How far, in points, a row may miss an edge of the tree's view and still count as reaching it.
const EDGE: f32 = 1.0;
/// Turns of the wheel that bring a row into view before the check gives up.
const WHEEL_TURNS: usize = 12;
/// Rows the vertical walk covers at each end of a tree that shows more than twice as many.
const WALK_ENDS: usize = 100;
const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };
/// Control on macOS, which Rune sends without `cmd`.
const CONTROL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const PRIMARY: Mods = Mods {
    cmd: true,
    logo: cfg!(target_os = "macos"),
    ..PLAIN
};

type Step<T = ()> = Result<T, PatternError>;

pub(super) fn check<S: 'static>(rt: &mut Runtime<S>, p: &TreePattern) -> Step<PatternReport> {
    let mut c = TreeCheck::new(rt, p)?;
    c.structure("start")?;
    c.tab_stop()?;
    c.vertical()?;
    c.right_and_left()?;
    c.deep()?;
    c.star()?;
    c.typeahead()?;
    c.disabled()?;
    c.selection_by_key()?;
    c.pointer()?;
    c.assistive()?;
    c.collapse_with_focus_inside()?;
    c.lazy()?;
    c.passes_through()?;
    c.unsupported();
    c.run.report.result()
}

#[derive(Clone, Debug)]
struct Node {
    children: Vec<String>,
    enabled: bool,
    branch: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Vis {
    name: String,
    level: u64,
    position: usize,
    set_size: usize,
    branch: bool,
    expanded: bool,
    enabled: bool,
}

struct Model {
    roots: Vec<String>,
    nodes: HashMap<String, Node>,
    expanded: HashSet<String>,
    lazy: Option<(String, Vec<String>)>,
    loaded: bool,
    selected: HashSet<String>,
    anchor: Option<String>,
    baseline: Option<HashSet<String>>,
}

impl Model {
    fn new(p: &TreePattern) -> Self {
        fn add(m: &mut Model, item: &ExpectedTreeItem) {
            m.nodes.insert(
                item.name.clone(),
                Node {
                    children: item.children.iter().map(|c| c.name.clone()).collect(),
                    enabled: item.enabled,
                    branch: item.branch,
                },
            );
            if item.expanded {
                m.expanded.insert(item.name.clone());
            }
            for child in &item.children {
                add(m, child);
            }
        }
        let mut m = Model {
            roots: p.items.iter().map(|i| i.name.clone()).collect(),
            nodes: HashMap::new(),
            expanded: HashSet::new(),
            lazy: p
                .lazy
                .as_ref()
                .map(|l| (l.name.clone(), l.children.clone())),
            loaded: false,
            selected: HashSet::new(),
            anchor: None,
            baseline: None,
        };
        for item in &p.items {
            add(&mut m, item);
        }
        m
    }

    fn children(&self, name: &str) -> Vec<String> {
        match &self.lazy {
            Some((lazy, children)) if lazy == name => {
                if self.loaded {
                    children.clone()
                } else {
                    Vec::new()
                }
            }
            _ => self.nodes[name].children.clone(),
        }
    }

    fn node(&self, name: &str) -> Node {
        self.nodes.get(name).cloned().unwrap_or(Node {
            children: Vec::new(),
            enabled: true,
            branch: false,
        })
    }

    fn listed(&self, name: &str) -> bool {
        self.node(name).branch
            && self
                .lazy
                .as_ref()
                .is_none_or(|(l, _)| l != name || self.loaded)
    }

    fn visible(&self) -> Vec<Vis> {
        let mut out = Vec::new();
        self.walk(&self.roots, 1, &mut out);
        out
    }

    fn walk(&self, names: &[String], level: u64, out: &mut Vec<Vis>) {
        for (i, name) in names.iter().enumerate() {
            let node = self.node(name);
            let expanded = node.branch && self.listed(name) && self.expanded.contains(name);
            out.push(Vis {
                name: name.clone(),
                level,
                position: i + 1,
                set_size: names.len(),
                branch: node.branch,
                expanded,
                enabled: node.enabled,
            });
            if expanded {
                self.walk(&self.children(name), level + 1, out);
            }
        }
    }

    fn index(&self, name: &str) -> usize {
        self.visible()
            .iter()
            .position(|v| v.name == name)
            .unwrap_or_else(|| panic!("{name} doesn't show"))
    }

    fn typed(&self, from: usize, query: &str) -> Option<usize> {
        let rows = self.visible();
        let query = query.to_lowercase();
        let first = query.chars().next()?;
        let cycle = query.chars().all(|c| c == first);
        let start = if cycle { from + 1 } else { 0 };
        let prefix = if cycle { first.to_string() } else { query };
        (0..rows.len())
            .map(|k| (start + k) % rows.len())
            .find(|&i| rows[i].name.to_lowercase().starts_with(&prefix))
    }

    fn open_deep(&mut self, name: &str, open: bool) {
        for child in self.children(name) {
            let node = self.node(&child);
            if !node.enabled || !node.branch || !self.listed(&child) {
                continue;
            }
            if open {
                self.expanded.insert(child.clone());
            } else {
                self.expanded.remove(&child);
            }
            self.open_deep(&child, open);
        }
    }

    fn toggle(&mut self, name: &str, multi: bool) {
        if multi {
            if !self.selected.remove(name) {
                self.selected.insert(name.to_owned());
            }
        } else if self.selected.contains(name) {
            self.selected.clear();
        } else {
            self.selected = HashSet::from([name.to_owned()]);
        }
        self.anchor = Some(name.to_owned());
        self.baseline = None;
    }

    fn extend(&mut self, from: &str, to: &str) {
        let rows = self.visible();
        let anchor = self
            .anchor
            .clone()
            .filter(|a| rows.iter().any(|r| &r.name == a))
            .unwrap_or_else(|| from.to_owned());
        self.anchor = Some(anchor.clone());
        let baseline = self
            .baseline
            .get_or_insert_with(|| self.selected.clone())
            .clone();
        let (a, b) = (self.index(&anchor), self.index(to));
        let mut next = baseline;
        next.extend(
            rows[a.min(b)..=a.max(b)]
                .iter()
                .filter(|r| r.enabled)
                .map(|r| r.name.clone()),
        );
        self.selected = next;
    }
}

struct TreeCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p TreePattern,
    model: Model,
    expected_active: String,
    actions: u64,
    app_keys: u64,
    loads: u64,
    sibling_gaps: Vec<(String, String)>,
}

struct Seen {
    tree: Value,
    /// The tree element's bounds: its scroll view.
    view: [f32; 4],
    rows: Vec<Value>,
    active: Option<String>,
    /// The tree's own set size: a row that carries none reads it.
    set_size: Option<usize>,
}

impl<'a, 'p, S: 'static> TreeCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p TreePattern) -> Step<Self> {
        let model = Model::new(p);
        let mut names = HashSet::new();
        for name in model.nodes.keys() {
            assert!(names.insert(name.clone()), "fixture names {name} twice");
        }
        let first = model.visible()[0].name.clone();
        Ok(TreeCheck {
            run: PatternRun::new(rt),
            p,
            model,
            expected_active: first,
            actions: 0,
            app_keys: 0,
            loads: 0,
            sibling_gaps: Vec::new(),
        })
    }

    fn multi(&self) -> bool {
        self.p.selection == ExpectedTreeSelection::Multiple
    }

    fn follows(&self) -> bool {
        self.p.selection
            == ExpectedTreeSelection::Single {
                follows_focus: true,
            }
    }

    fn forward(&self) -> Key {
        if self.p.rtl { Key::Left } else { Key::Right }
    }

    fn backward(&self) -> Key {
        if self.p.rtl { Key::Right } else { Key::Left }
    }

    fn observe(&mut self, step: &str) -> Step<Seen> {
        let tree = self.run.settle(step)?;
        let host = self.run.keyed(step, &tree, &self.p.tree_key)?.clone();
        let rows: Vec<Value> = host["children"].as_array().cloned().unwrap_or_default();
        let active = match host["activeDescendant"].as_str() {
            Some(target) => {
                let found: Vec<&Value> = rows.iter().filter(|r| r["key"] == target).collect();
                self.run.check(
                    &format!("{step}: the active descendant is one of the tree's rows"),
                    1,
                    found.len(),
                )?;
                found[0]["name"].as_str().map(str::to_owned)
            }
            None => None,
        };
        let set_size = host["setSize"].as_u64().map(|n| n as usize);
        Ok(Seen {
            view: bounds(&host),
            tree,
            rows,
            active,
            set_size,
        })
    }

    fn row<'t>(&mut self, step: &str, seen: &'t Seen, name: &str) -> Step<&'t Value> {
        let found: Vec<&Value> = seen.rows.iter().filter(|r| r["name"] == name).collect();
        self.run
            .check(&format!("{step}: one row named {name}"), 1, found.len())?;
        Ok(found[0])
    }

    /// Turns the wheel over the tree until the row `name` is mounted and inside its view, as a
    /// person does before pressing a row out of view. The wheel moves neither focus nor the
    /// active row.
    fn reveal(&mut self, step: &str, name: &str) -> Step<Seen> {
        let target = self.model.index(name);
        let visible = self.model.visible();
        let mut seen = self.observe(step)?;
        for _ in 0..WHEEL_TURNS {
            let [_, top, _, height] = seen.view;
            let center = top + height / 2.0;
            let aim = match seen.rows.iter().find(|r| r["name"] == name).map(bounds) {
                Some([_, y, _, h]) => {
                    let inside = if h <= height {
                        y >= top - EDGE && y + h <= top + height + EDGE
                    } else {
                        (top..=top + height).contains(&(y + h / 2.0))
                    };
                    if inside {
                        return Ok(seen);
                    }
                    y + h / 2.0
                }
                // Not mounted: aim by its distance from a row that is.
                None => {
                    let known = seen.rows.iter().find_map(|r| {
                        let i = visible.iter().position(|v| r["name"] == v.name.as_str())?;
                        Some((i, bounds(r)))
                    });
                    let Some((i, [_, y, _, h])) = known else {
                        break;
                    };
                    y + h / 2.0 + (target as f32 - i as f32) * h
                }
            };
            let (x, y) = middle(seen.view);
            self.run.rt.wheel(x, y, center - aim);
            self.run.rt.frame(FRAME);
            seen = self.observe(step)?;
        }
        let shown = seen.rows.iter().find(|r| r["name"] == name).map(bounds);
        Err(PatternError::Assertion {
            step: format!("{step}: the wheel brings {name} into the tree's view"),
            expected: format!("inside {:?}", seen.view),
            observed: match shown {
                Some(b) => format!("at {b:?}"),
                None => "not mounted".into(),
            },
        })
    }

    fn count(&mut self, step: &str, tree: &Value, key: &str) -> Step<u64> {
        self.run.presses(step, tree, key)
    }

    fn said(tree: &Value) -> String {
        all(tree, |n| n["role"] == "status" && n.get("key").is_none())
            .first()
            .and_then(|n| n["name"].as_str())
            .unwrap_or("")
            .to_owned()
    }

    /// What was said since the announcer read `before`, without Rune's repeat marker.
    fn new_words(now: String, before: &str) -> Option<String> {
        (now != before).then(|| now.trim_end_matches('\u{200B}').to_owned())
    }

    fn expect(&mut self, step: &str, said: Option<&str>, before: &str) -> Step<Seen> {
        let seen = self.observe(step)?;
        self.run.check(
            &format!("{step}: focus stays on the tree"),
            vec![Some(self.p.tree_key.clone())],
            self.run
                .rt
                .elements()
                .into_iter()
                .filter(|e| e.focused)
                .map(|e| e.key)
                .collect::<Vec<_>>(),
        )?;
        self.run.check(
            &format!("{step}: the active row"),
            Some(self.expected_active.as_str()),
            seen.active.as_deref(),
        )?;
        self.rows(step, &seen)?;
        for (key, expected) in [
            (self.p.actions_key.clone(), self.actions),
            (self.p.app_keys_key.clone(), self.app_keys),
        ] {
            let observed = self.count(step, &seen.tree, &key)?;
            self.run
                .check(&format!("{step}: {key}"), expected, observed)?;
        }
        let new = Self::new_words(Self::said(&seen.tree), before);
        self.run.check(
            &format!("{step}: what was said"),
            said.map(str::to_owned),
            new,
        )?;
        Ok(seen)
    }

    /// The shown rows the tree mounts, each as its index among them and its node. A tree may
    /// mount only the rows near its view, and keep its active row mounted after them while it
    /// is scrolled away. So its rows are a run of the shown rows, in order, perhaps followed by
    /// the active row, which the run then skips. The run reaches both edges of the view, unless
    /// it holds the first or the last row, so no row in view is missing.
    fn mounted<'t>(
        &mut self,
        step: &str,
        visible: &[Vis],
        seen: &'t Seen,
    ) -> Step<Vec<(usize, &'t Value)>> {
        let index: HashMap<&str, usize> = visible
            .iter()
            .enumerate()
            .map(|(i, v)| (v.name.as_str(), i))
            .collect();
        let names: Vec<&str> = seen
            .rows
            .iter()
            .map(|r| r["name"].as_str().unwrap_or(""))
            .collect();
        let unknown: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| !index.contains_key(n))
            .collect();
        self.run.check(
            &format!("{step}: the tree's rows are rows it shows"),
            Vec::<&str>::new(),
            unknown,
        )?;
        self.run.check(
            &format!("{step}: the tree mounts rows"),
            !visible.is_empty(),
            !names.is_empty(),
        )?;
        let Some(last) = names.len().checked_sub(1) else {
            return Ok(Vec::new());
        };
        let at: Vec<usize> = names.iter().map(|n| index[n]).collect();
        let pinned = (last > 0
            && seen.active.as_deref() == Some(names[last])
            && at[last] != at[last - 1] + 1)
            .then_some(at[last]);
        let run = if pinned.is_some() {
            &at[..last]
        } else {
            &at[..]
        };
        let expected: Vec<&str> = (run[0]..visible.len())
            .filter(|&i| Some(i) != pinned)
            .take(run.len())
            .map(|i| visible[i].name.as_str())
            .collect();
        let observed: Vec<&str> = run.iter().map(|&i| visible[i].name.as_str()).collect();
        self.run.check(
            &format!("{step}: the tree's rows, in order"),
            expected,
            observed,
        )?;
        let (first, end) = (run[0], run[run.len() - 1]);
        let lo = pinned.filter(|&p| p + 1 == first).unwrap_or(first);
        let hi = pinned.filter(|&p| p == end + 1).unwrap_or(end);
        let at_row = |i: usize| bounds(&seen.rows[at.iter().position(|&j| j == i).unwrap()]);
        let [_, top, _, height] = seen.view;
        if lo > 0 {
            let [_, y, _, _] = at_row(lo);
            self.run.check(
                &format!(
                    "{step}: {}, the first row mounted, reaches the top of the view",
                    visible[lo].name
                ),
                true,
                y <= top + EDGE,
            )?;
        }
        if hi + 1 < visible.len() {
            let [_, y, _, h] = at_row(hi);
            self.run.check(
                &format!(
                    "{step}: {}, the last row mounted, reaches the bottom of the view",
                    visible[hi].name
                ),
                true,
                y + h >= top + height - EDGE,
            )?;
        }
        Ok(at.into_iter().zip(&seen.rows).collect())
    }

    fn rows(&mut self, step: &str, seen: &Seen) -> Step {
        let visible = self.model.visible();
        for (i, row) in self.mounted(step, &visible, seen)? {
            let v = &visible[i];
            let st = states(row);
            let name = &v.name;
            self.run.check(
                &format!("{step}: {name} is a tree item, a direct child of the tree"),
                "tree-item",
                row["role"].as_str().unwrap_or_default(),
            )?;
            self.run.check(
                &format!("{step}: {name}: level"),
                Some(v.level),
                row["level"].as_u64(),
            )?;
            let disclosure = (st.contains(&"expanded"), st.contains(&"collapsed"));
            let want = if v.branch {
                (v.expanded, !v.expanded)
            } else {
                (false, false)
            };
            self.run.check(
                &format!("{step}: {name}: expanded on branches only"),
                want,
                disclosure,
            )?;
            self.run.check(
                &format!("{step}: {name}: disabled"),
                !v.enabled,
                st.contains(&"disabled"),
            )?;
            let selected = (st.contains(&"selected"), st.contains(&"unselected"));
            let want = match self.p.selection {
                ExpectedTreeSelection::None => (false, false),
                _ => {
                    let on = self.model.selected.contains(name) && v.enabled;
                    (on, !on)
                }
            };
            self.run
                .check(&format!("{step}: {name}: selected"), want, selected)?;
            let placed = (
                row["position"].as_u64().map(|p| p as usize),
                row["setSize"]
                    .as_u64()
                    .map(|n| n as usize)
                    .or(seen.set_size),
            );
            let sibling = (Some(v.position), Some(v.set_size));
            let flat = (Some(i + 1), Some(visible.len()));
            self.run.check(
                &format!("{step}: {name}: position and set size, among siblings or the flat rows"),
                true,
                placed == sibling || placed == flat,
            )?;
            let key = row["key"].as_str().unwrap_or_default().to_owned();
            if placed != sibling && !self.sibling_gaps.iter().any(|(k, _)| *k == key) {
                self.sibling_gaps
                    .push((key, format!("{} of {}", v.position, v.set_size)));
            }
            let actions = row["actions"].to_string();
            if !v.enabled {
                self.run.check(
                    &format!("{step}: {name}: a disabled row offers no press"),
                    false,
                    actions.contains("\"click\"")
                        || actions.contains("expand")
                        || actions.contains("collapse"),
                )?;
            } else if v.branch {
                let offers = if v.expanded {
                    "\"collapse\""
                } else {
                    "\"expand\""
                };
                self.run.check(
                    &format!("{step}: {name}: offers {offers}"),
                    true,
                    actions.contains(offers),
                )?;
            }
        }
        Ok(())
    }

    fn structure(&mut self, step: &str) -> Step {
        let seen = self.observe(step)?;
        let host = self.run.keyed(step, &seen.tree, &self.p.tree_key)?.clone();
        self.run.check(
            "tree role",
            "tree",
            host["role"].as_str().unwrap_or_default(),
        )?;
        self.run.check(
            "tree name",
            self.p.name.as_str(),
            host["name"].as_str().unwrap_or_default(),
        )?;
        self.rows(step, &seen)
    }

    fn key(&mut self, step: &str, key: Key, mods: Mods) -> Step<String> {
        let before = Self::said(&self.run.settle(step)?);
        self.run.key(step, key, mods)?;
        Ok(before)
    }

    fn go(&mut self, step: &str, key: Key, mods: Mods, to: &str) -> Step<Seen> {
        let before = self.key(step, key, mods)?;
        self.moved(to);
        self.expect(step, None, &before)
    }

    fn moved(&mut self, to: &str) {
        self.expected_active = to.to_owned();
        if self.follows() && self.model.node(to).enabled {
            self.model.selected = HashSet::from([to.to_owned()]);
        }
    }

    fn goto(&mut self, step: &str, name: &str) -> Step {
        let first = self.model.visible()[0].name.clone();
        self.go(&format!("{step}: Home"), Key::Home, PLAIN, &first)?;
        let at = self.model.index(name);
        for i in 1..=at {
            let to = self.model.visible()[i].name.clone();
            self.go(&format!("{step}: Down to {name}"), Key::Down, PLAIN, &to)?;
        }
        Ok(())
    }

    fn entry(&self) -> String {
        let rows = self.model.visible();
        rows.iter()
            .find(|r| r.enabled && self.model.selected.contains(&r.name))
            .unwrap_or(&rows[0])
            .name
            .clone()
    }

    fn tab_stop(&mut self) -> Step {
        let step = "tab_stop";
        self.run.focus(
            &format!("{step}: focus the sentinel before"),
            &self.p.before_key,
        )?;
        let before = self.key(step, Key::Tab, PLAIN)?;
        self.run.focused(
            &format!("{step}: Tab enters the tree"),
            &self.p.tree_key,
            true,
        )?;
        self.expected_active = self.entry();
        self.expect(
            &format!("{step}: Tab enters on the first row"),
            None,
            &before,
        )?;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.app_keys += 1;
        self.run.focused(
            &format!("{step}: a second Tab leaves: one Tab stop"),
            &self.p.after_key,
            true,
        )?;
        self.run.key(step, Key::Tab, SHIFT)?;
        self.run.focused(
            &format!("{step}: Shift+Tab comes back"),
            &self.p.tree_key,
            true,
        )?;
        self.run.key(step, Key::Tab, SHIFT)?;
        self.app_keys += 1;
        self.run.focused(
            &format!("{step}: a second Shift+Tab leaves"),
            &self.p.before_key,
            true,
        )?;
        self.run.key(step, Key::Tab, PLAIN)?;
        let target = self
            .model
            .visible()
            .iter()
            .skip(1)
            .find(|r| r.enabled && !r.branch)
            .expect("an enabled leaf below the first row")
            .name
            .clone();
        self.goto(step, &target)?;
        if self.p.selection != ExpectedTreeSelection::None {
            let before = self.key(step, Key::Text(" ".into()), PLAIN)?;
            self.model.toggle(&target, self.multi());
            let said = self.multi().then_some("1 selected");
            self.expect(&format!("{step}: Space selects {target}"), said, &before)?;
        }
        let last = self.model.visible().last().unwrap().name.clone();
        self.go(&format!("{step}: End"), Key::End, PLAIN, &last)?;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.app_keys += 1;
        let before = self.key(step, Key::Tab, SHIFT)?;
        self.expected_active = self.entry();
        self.expect(
            &format!("{step}: re-entry is on the first selected row, not the last one focused"),
            None,
            &before,
        )?;
        self.go(&format!("{step}: End again"), Key::End, PLAIN, &last)?;
        let at = self.run.point(step, &self.p.after_key)?;
        self.click_at(PLAIN, at);
        let focused: Vec<Option<String>> = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect();
        self.run.check(
            &format!("{step}: a press elsewhere takes focus"),
            vec![Some(self.p.after_key.clone())],
            focused,
        )?;
        let before = self.key(step, Key::Tab, SHIFT)?;
        self.expected_active = self.entry();
        self.expect(
            &format!("{step}: after a press elsewhere, re-entry is on the first selected row"),
            None,
            &before,
        )?;
        if self.p.selection != ExpectedTreeSelection::None {
            self.goto(step, &target)?;
            let before = self.key(step, Key::Text(" ".into()), PLAIN)?;
            self.model.toggle(&target, self.multi());
            let said = self.multi().then_some("0 selected");
            self.expect(&format!("{step}: Space again"), said, &before)?;
        }
        Ok(())
    }

    fn vertical(&mut self) -> Step {
        let step = "vertical";
        let rows = self.model.visible();
        let n = rows.len();
        let ends = n > 2 * WALK_ENDS;
        let last = rows[n - 1].name.clone();
        self.go(&format!("{step}: Home"), Key::Home, PLAIN, &rows[0].name)?;
        for r in &rows[1..=if ends { WALK_ENDS } else { n - 1 }] {
            self.go(
                &format!("{step}: Down to {}", r.name),
                Key::Down,
                PLAIN,
                &r.name,
            )?;
        }
        if ends {
            self.go(&format!("{step}: End"), Key::End, PLAIN, &last)?;
        }
        self.go(
            &format!("{step}: Down at the last row stays"),
            Key::Down,
            PLAIN,
            &last,
        )?;
        for r in rows[if ends { n - 1 - WALK_ENDS } else { 0 }..n - 1]
            .iter()
            .rev()
        {
            self.go(
                &format!("{step}: Up to {}", r.name),
                Key::Up,
                PLAIN,
                &r.name,
            )?;
        }
        if ends {
            self.go(&format!("{step}: Home"), Key::Home, PLAIN, &rows[0].name)?;
        }
        self.go(
            &format!("{step}: Up at the first row stays"),
            Key::Up,
            PLAIN,
            &rows[0].name,
        )?;
        self.go(&format!("{step}: End"), Key::End, PLAIN, &last)?;
        self.go(&format!("{step}: Home"), Key::Home, PLAIN, &rows[0].name)?;
        Ok(())
    }

    fn words(&self, open: bool) -> Option<&'static str> {
        self.p
            .announces_disclosure
            .then_some(if open { "Expanded" } else { "Collapsed" })
    }

    fn right_and_left(&mut self) -> Step {
        let step = "right_and_left";
        let target = self
            .model
            .visible()
            .into_iter()
            .find(|v| {
                v.level == 1
                    && v.branch
                    && v.enabled
                    && !v.expanded
                    && self.model.listed(&v.name)
                    && !self.model.children(&v.name).is_empty()
            })
            .expect("an enabled, collapsed top-level branch with children")
            .name;
        self.goto(step, &target)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.model.expanded.insert(target.clone());
        self.expect(&format!("{step}: Right expands"), self.words(true), &before)?;
        let child = self.model.children(&target)[0].clone();
        self.go(
            &format!("{step}: Right again enters the first child"),
            self.forward(),
            PLAIN,
            &child,
        )?;
        if !self.model.node(&child).branch {
            let before = self.key(step, self.forward(), PLAIN)?;
            self.app_keys += 1;
            self.expect(
                &format!("{step}: Right on a leaf reaches the app"),
                None,
                &before,
            )?;
        }
        self.go(
            &format!("{step}: Left goes to the parent"),
            self.backward(),
            PLAIN,
            &target,
        )?;
        let before = self.key(step, self.backward(), PLAIN)?;
        self.model.expanded.remove(&target);
        self.expect(
            &format!("{step}: Left collapses"),
            self.words(false),
            &before,
        )?;
        let before = self.key(step, self.backward(), PLAIN)?;
        self.app_keys += 1;
        self.expect(
            &format!("{step}: Left at the top level reaches the app"),
            None,
            &before,
        )?;
        Ok(())
    }

    fn deep(&mut self) -> Step {
        let step = "deep";
        let target = self
            .model
            .visible()
            .into_iter()
            .find(|v| {
                v.level == 1
                    && v.enabled
                    && !v.expanded
                    && self.model.listed(&v.name)
                    && self.model.children(&v.name).iter().any(|c| {
                        let n = self.model.node(c);
                        n.branch && n.enabled && !self.model.expanded.contains(c)
                    })
            })
            .expect("a collapsed top-level branch with a collapsed enabled branch inside")
            .name;
        self.goto(step, &target)?;
        let before = self.key(step, self.forward(), ALT)?;
        self.model.expanded.insert(target.clone());
        self.model.open_deep(&target, true);
        self.expect(
            &format!("{step}: Alt+Right expands deeply"),
            self.words(true),
            &before,
        )?;
        let before = self.key(step, self.backward(), ALT)?;
        self.model.expanded.remove(&target);
        self.model.open_deep(&target, false);
        self.expect(
            &format!("{step}: Alt+Left collapses deeply"),
            self.words(false),
            &before,
        )?;
        Ok(())
    }

    fn star(&mut self) -> Step {
        let step = "star";
        let start = self.model.visible()[0].name.clone();
        self.goto(step, &start)?;
        let opened: Vec<String> = self
            .model
            .roots
            .clone()
            .into_iter()
            .filter(|r| {
                let n = self.model.node(r);
                n.branch && n.enabled && self.model.listed(r) && !self.model.expanded.contains(r)
            })
            .collect();
        let before = self.key(step, Key::Text("*".into()), PLAIN)?;
        self.model.expanded.extend(opened.iter().cloned());
        let said = (opened.contains(&start))
            .then(|| self.words(true))
            .flatten();
        self.expect(
            &format!("{step}: `*` expands the siblings, moves nothing, is consumed"),
            said,
            &before,
        )?;
        let rows = self.model.visible();
        let letter = rows[1].name.chars().next().unwrap().to_string();
        let to = self.model.typed(0, &letter).map(|i| rows[i].name.clone());
        let to = to.expect("the letter matches a row");
        self.go(
            &format!("{step}: a letter right after `*` still type-selects"),
            Key::Text(letter),
            PLAIN,
            &to,
        )?;
        for name in opened.iter().rev() {
            self.goto(step, name)?;
            let before = self.key(step, self.backward(), PLAIN)?;
            self.model.expanded.remove(name);
            self.expect(
                &format!("{step}: collapse {name} again"),
                self.words(false),
                &before,
            )?;
        }
        Ok(())
    }

    fn typeahead(&mut self) -> Step {
        let step = "typeahead";
        let rows = self.model.visible();
        self.run.wait(step, PAUSE)?;
        let from = self.model.index(&self.expected_active);
        let target = rows.last().unwrap().name.clone();
        let letter = target.chars().next().unwrap().to_string();
        let to = rows[self.model.typed(from, &letter).unwrap()].name.clone();
        self.go(
            &format!("{step}: typing {letter:?}"),
            Key::Text(letter),
            PLAIN,
            &to,
        )?;
        let shown: Vec<String> = rows.iter().map(|r| r.name.to_lowercase()).collect();
        let hidden = self
            .model
            .nodes
            .keys()
            .filter(|n| !rows.iter().any(|r| &r.name == *n))
            .find(|n| !shown.iter().any(|s| s.starts_with(&n.to_lowercase())))
            .cloned();
        if let Some(hidden) = hidden {
            self.run.wait(step, PAUSE)?;
            let before = self.key(step, Key::Text(hidden.to_lowercase()), PLAIN)?;
            self.app_keys += 1;
            self.expect(
                &format!("{step}: a hidden row's name finds nothing"),
                None,
                &before,
            )?;
        }
        Ok(())
    }

    fn press_row(&mut self, step: &str, name: &str, held: Mods) -> Step<String> {
        let seen = self.reveal(step, name)?;
        let at = middle(bounds(self.row(step, &seen, name)?));
        let before = Self::said(&seen.tree);
        self.click_at(held, at);
        Ok(before)
    }

    fn click_at(&mut self, held: Mods, (x, y): (f32, f32)) {
        let rt = &mut *self.run.rt;
        rt.physical_input(PhysicalInput::Modifiers(held));
        rt.frame(FRAME);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        rt.frame(FRAME);
    }

    fn press_indicator(&mut self, step: &str, name: &str, held: Mods) -> Step<String> {
        let before = Self::said(&self.reveal(step, name)?.tree);
        let at = self
            .run
            .point(step, &format!("{}{name}", self.p.indicator_prefix))?;
        self.click_at(held, at);
        Ok(before)
    }

    fn assist(&mut self, step: &str, name: &str, action: Ak) -> Step<String> {
        let seen = self.reveal(step, name)?;
        let key = self.row(step, &seen, name)?["key"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let before = Self::said(&seen.tree);
        self.run.rt.accessibility_action(&key, action, None);
        self.run.rt.frame(FRAME);
        Ok(before)
    }

    fn disabled(&mut self) -> Step {
        let step = "disabled";
        let target = self
            .model
            .visible()
            .into_iter()
            .find(|v| !v.enabled)
            .expect("a visible disabled row")
            .name;
        self.goto(step, &target)?;
        for (name, key) in [("Space", Key::Text(" ".into())), ("Enter", Key::Enter)] {
            let before = self.key(step, key, PLAIN)?;
            if name == "Space" && self.p.selection == ExpectedTreeSelection::None {
                self.app_keys += 1;
            }
            self.expect(
                &format!("{step}: {name} on a disabled row selects and runs nothing"),
                None,
                &before,
            )?;
        }
        if self.model.node(&target).branch {
            let before = self.key(step, self.forward(), PLAIN)?;
            self.app_keys += 1;
            self.expect(
                &format!("{step}: Right on a disabled branch passes"),
                None,
                &before,
            )?;
        }
        let other = self.model.visible()[0].name.clone();
        self.go(&format!("{step}: Home"), Key::Home, PLAIN, &other)?;
        let before = self.press_row(step, &target, PLAIN)?;
        self.expected_active = target.clone();
        self.expect(
            &format!("{step}: a press makes it active and nothing else"),
            None,
            &before,
        )?;
        let before = self.assist(step, &target, Ak::Click)?;
        self.expect(
            &format!("{step}: an assistive press does nothing"),
            None,
            &before,
        )?;
        Ok(())
    }

    fn leaf_and_branch(&self) -> (String, String) {
        let rows = self.model.visible();
        let leaf = rows
            .iter()
            .find(|r| r.enabled && !r.branch)
            .expect("an enabled leaf");
        let branch = rows
            .iter()
            .find(|r| {
                r.enabled
                    && r.branch
                    && !r.expanded
                    && self.model.listed(&r.name)
                    && !self.model.children(&r.name).is_empty()
            })
            .expect("an enabled collapsed branch");
        (leaf.name.clone(), branch.name.clone())
    }

    fn count_said(&self) -> Option<String> {
        self.multi()
            .then(|| format!("{} selected", self.model.selected.len()))
    }

    fn changed_said(&self, before: &HashSet<String>) -> Option<String> {
        (*before != self.model.selected)
            .then(|| self.count_said())
            .flatten()
    }

    fn joined(parts: &[Option<String>]) -> Option<String> {
        let parts: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
        (!parts.is_empty()).then(|| parts.join(". "))
    }

    fn selection_by_key(&mut self) -> Step {
        let step = "selection_by_key";
        let (leaf, branch) = self.leaf_and_branch();
        self.goto(step, &leaf)?;
        if self.p.selection == ExpectedTreeSelection::None {
            let before = self.key(step, Key::Text(" ".into()), PLAIN)?;
            self.app_keys += 1;
            self.expect(
                &format!("{step}: Space reaches the app in none mode"),
                None,
                &before,
            )?;
            let before = self.key(step, Key::Enter, PLAIN)?;
            self.actions += 1;
            self.expect(&format!("{step}: Enter runs the action"), None, &before)?;
            return Ok(());
        }
        let before = self.key(step, Key::Text(" ".into()), PLAIN)?;
        self.model.toggle(&leaf, self.multi());
        let said = self.count_said();
        self.expect(&format!("{step}: Space selects"), said.as_deref(), &before)?;
        let before = self.key(step, Key::Text(" ".into()), PLAIN)?;
        self.model.toggle(&leaf, self.multi());
        let said = self.count_said();
        self.expect(
            &format!("{step}: Space again deselects"),
            said.as_deref(),
            &before,
        )?;
        let before = self.key(step, Key::Enter, PLAIN)?;
        if self.multi() {
            self.model.toggle(&leaf, true);
        } else {
            self.model.selected = HashSet::from([leaf.clone()]);
            self.model.anchor = Some(leaf.clone());
        }
        self.actions += 1;
        let said = self.count_said();
        self.expect(
            &format!("{step}: Enter selects and runs the action"),
            said.as_deref(),
            &before,
        )?;
        if self.multi() {
            let rows = self.model.visible();
            let at = self.model.index(&leaf);
            for to in [rows.get(at + 1), rows.get(at + 2)].into_iter().flatten() {
                let before = self.key(step, Key::Down, SHIFT)?;
                let (from, was) = (self.expected_active.clone(), self.model.selected.clone());
                self.model.extend(&from, &to.name);
                self.expected_active = to.name.clone();
                let said = self.changed_said(&was);
                self.expect(
                    &format!("{step}: Shift+Down extends keeping the rest"),
                    said.as_deref(),
                    &before,
                )?;
            }
            let last = rows.last().unwrap().name.clone();
            let before = self.key(step, Key::End, SHIFT)?;
            let (from, was) = (self.expected_active.clone(), self.model.selected.clone());
            self.model.extend(&from, &last);
            self.expected_active = last;
            let said = self.changed_said(&was);
            self.expect(
                &format!("{step}: Shift+End extends"),
                said.as_deref(),
                &before,
            )?;
            let mut chords = vec![("⌘A", Key::Command('a'), PRIMARY)];
            if cfg!(target_os = "macos") {
                chords.push(("Control+A", Key::Text("a".into()), CONTROL));
            }
            for (chord, name, key, mods) in chords.into_iter().flat_map(|(chord, key, mods)| {
                ["selects every row", "again selects none"]
                    .map(|name| (chord, name, key.clone(), mods))
            }) {
                let before = self.key(step, key, mods)?;
                let enabled: HashSet<String> = self
                    .model
                    .visible()
                    .into_iter()
                    .filter(|r| r.enabled)
                    .map(|r| r.name)
                    .collect();
                self.model.selected = if enabled.is_subset(&self.model.selected) {
                    HashSet::new()
                } else {
                    enabled
                };
                self.model.baseline = None;
                let said = self.count_said();
                self.expect(&format!("{step}: {chord} {name}"), said.as_deref(), &before)?;
            }
            self.model.anchor = None;
        }
        self.goto(step, &branch)?;
        let before = self.key(step, Key::Enter, PLAIN)?;
        if self.multi() {
            self.model.toggle(&branch, true);
        } else {
            self.model.selected = HashSet::from([branch.clone()]);
            self.model.anchor = Some(branch.clone());
        }
        self.actions += 1;
        if self.p.expand_on_press {
            self.model.expanded.insert(branch.clone());
        }
        let opened = self
            .p
            .expand_on_press
            .then(|| self.words(true))
            .flatten()
            .map(str::to_owned);
        let said = Self::joined(&[opened, self.count_said()]);
        self.expect(
            &format!("{step}: Enter on a branch selects, toggles it when expand-on-press, acts"),
            said.as_deref(),
            &before,
        )?;
        if self.p.expand_on_press {
            let before = self.key(step, self.backward(), PLAIN)?;
            self.model.expanded.remove(&branch);
            self.expect(
                &format!("{step}: collapse it again"),
                self.words(false),
                &before,
            )?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Step {
        let step = "pointer";
        let (leaf, branch) = self.leaf_and_branch();
        let multi = self.multi();
        let selects = self.p.selection != ExpectedTreeSelection::None;
        let before = self.press_row(step, &leaf, PLAIN)?;
        self.expected_active = leaf.clone();
        self.actions += 1;
        if multi {
            self.model.toggle(&leaf, true);
        } else if selects {
            self.model.selected = HashSet::from([leaf.clone()]);
            self.model.anchor = Some(leaf.clone());
        }
        let said = self.count_said();
        self.observe_after_press(
            &format!("{step}: a plain press on {leaf}"),
            said.as_deref(),
            &before,
        )?;
        let before = self.press_row(step, &leaf, PRIMARY)?;
        self.actions += 1;
        if selects {
            self.model.toggle(&leaf, multi);
        }
        let said = self.count_said();
        self.observe_after_press(
            &format!("{step}: ⌘-press toggles {leaf}"),
            said.as_deref(),
            &before,
        )?;
        let before = self.press_row(step, &branch, PLAIN)?;
        self.expected_active = branch.clone();
        self.actions += 1;
        if multi {
            self.model.toggle(&branch, true);
        } else if selects {
            self.model.selected = HashSet::from([branch.clone()]);
            self.model.anchor = Some(branch.clone());
        }
        if self.p.expand_on_press {
            self.model.expanded.insert(branch.clone());
        }
        let opened = self
            .p
            .expand_on_press
            .then(|| self.words(true))
            .flatten()
            .map(str::to_owned);
        let said = Self::joined(&[opened, self.count_said()]);
        self.observe_after_press(
            &format!("{step}: a press on a branch"),
            said.as_deref(),
            &before,
        )?;
        if multi {
            let last = self.model.visible().last().unwrap().name.clone();
            let before = self.press_row(step, &last, SHIFT)?;
            let (from, was) = (self.expected_active.clone(), self.model.selected.clone());
            self.model.extend(&from, &last);
            self.expected_active = last.clone();
            self.actions += 1;
            let said = self.changed_said(&was);
            self.observe_after_press(
                &format!("{step}: Shift-press extends"),
                said.as_deref(),
                &before,
            )?;
        }
        let open = self.model.expanded.contains(&branch);
        let before = self.press_indicator(step, &branch, PLAIN)?;
        self.expected_active = branch.clone();
        if open {
            self.model.expanded.remove(&branch);
        } else {
            self.model.expanded.insert(branch.clone());
        }
        let said = self.words(!open);
        self.observe_after_press(
            &format!("{step}: the indicator toggles and selects nothing"),
            said,
            &before,
        )?;
        let open = self.model.expanded.contains(&branch);
        let before = self.press_indicator(step, &branch, ALT)?;
        if open {
            self.model.expanded.remove(&branch);
        } else {
            self.model.expanded.insert(branch.clone());
        }
        self.model.open_deep(&branch, !open);
        let said = self.words(!open);
        self.observe_after_press(
            &format!("{step}: Alt on the indicator toggles deeply"),
            said,
            &before,
        )?;
        if self.model.expanded.contains(&branch) {
            let before = self.press_indicator(step, &branch, ALT)?;
            self.model.expanded.remove(&branch);
            self.model.open_deep(&branch, false);
            self.observe_after_press(
                &format!("{step}: close it again"),
                self.words(false),
                &before,
            )?;
        }
        Ok(())
    }

    fn observe_after_press(&mut self, step: &str, said: Option<&str>, before: &str) -> Step {
        let seen = self.observe(step)?;
        let ring = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect::<Vec<_>>();
        self.run.check(
            &format!("{step}: focus is on the tree"),
            vec![Some(self.p.tree_key.clone())],
            ring,
        )?;
        self.run.check(
            &format!("{step}: the active row"),
            Some(self.expected_active.as_str()),
            seen.active.as_deref(),
        )?;
        self.rows(step, &seen)?;
        let observed = self.count(step, &seen.tree, &self.p.actions_key.clone())?;
        self.run
            .check(&format!("{step}: actions"), self.actions, observed)?;
        let new = Self::new_words(Self::said(&seen.tree), before);
        self.run.check(
            &format!("{step}: what was said"),
            said.map(str::to_owned),
            new,
        )
    }

    fn assistive(&mut self) -> Step {
        let step = "assistive";
        let (leaf, branch) = self.leaf_and_branch();
        for (action, open) in [
            (Ak::Expand, true),
            (Ak::Collapse, false),
            (Ak::Click, true),
            (Ak::Click, false),
        ] {
            let before = self.assist(step, &branch, action)?;
            self.expected_active = branch.clone();
            if open {
                self.model.expanded.insert(branch.clone());
            } else {
                self.model.expanded.remove(&branch);
            }
            self.observe_after_press(
                &format!("{step}: {action:?} on a branch only toggles it"),
                self.words(open),
                &before,
            )?;
        }
        let before = self.assist(step, &leaf, Ak::Click)?;
        self.expected_active = leaf.clone();
        self.actions += 1;
        match self.p.selection {
            ExpectedTreeSelection::None => {}
            ExpectedTreeSelection::Multiple => self.model.toggle(&leaf, true),
            ExpectedTreeSelection::Single { .. } => {
                self.model.selected = HashSet::from([leaf.clone()]);
                self.model.anchor = Some(leaf.clone());
            }
        }
        let said = self.count_said();
        self.observe_after_press(
            &format!("{step}: Click on a leaf selects it and acts"),
            said.as_deref(),
            &before,
        )
    }

    fn collapse_with_focus_inside(&mut self) -> Step {
        let step = "collapse_with_focus_inside";
        let Some(app) = self.p.app_collapse.clone() else {
            return Ok(());
        };
        let inner = self
            .model
            .children(&app.collapses)
            .into_iter()
            .find(|c| self.model.expanded.contains(c))
            .expect("an expanded branch inside the app's collapse");
        let deepest = self.model.children(&inner)[0].clone();
        self.goto(step, &deepest)?;
        let tree = self.run.settle(step)?;
        let before = Self::said(&tree);
        self.run
            .rt
            .accessibility_action(&app.button_key, Ak::Click, None);
        self.run.rt.frame(FRAME);
        self.model.expanded.remove(&app.collapses);
        self.expected_active = app.collapses.clone();
        self.expect(
            &format!("{step}: the app's collapse names the outermost collapsed ancestor"),
            self.words(false),
            &before,
        )?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.model.expanded.insert(app.collapses.clone());
        self.expect(
            &format!("{step}: expanding it again keeps it"),
            self.words(true),
            &before,
        )?;
        Ok(())
    }

    fn busy(&mut self, step: &str, name: &str, expected: bool) -> Step {
        let seen = self.reveal(step, name)?;
        let key = self.row(step, &seen, name)?["key"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let busy = self
            .run
            .rt
            .accessibility_tree()
            .nodes
            .iter()
            .any(|(_, n)| n.author_id() == Some(key.as_str()) && n.is_busy());
        self.run.check(
            &format!("{step}: {name} is busy on the accessibility node"),
            expected,
            busy,
        )
    }

    fn lazy_end(&mut self, step: &str, button: &str) -> Step<String> {
        let tree = self.run.settle(step)?;
        let before = Self::said(&tree);
        self.run.rt.accessibility_action(button, Ak::Click, None);
        self.run.rt.frame(FRAME);
        Ok(before)
    }

    fn loads(&mut self, step: &str, key: &str) -> Step {
        let tree = self.run.settle(step)?;
        let observed = self.count(step, &tree, key)?;
        self.run.check(
            &format!("{step}: loads the app started"),
            self.loads,
            observed,
        )
    }

    fn lazy(&mut self) -> Step {
        let step = "lazy";
        let Some(lazy) = self.p.lazy.clone() else {
            return Ok(());
        };
        self.goto(step, &lazy.name)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.loads += 1;
        self.expect(
            &format!("{step}: Right on a lazy branch loads it"),
            Some("Loading"),
            &before,
        )?;
        self.busy(step, &lazy.name, true)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.expect(
            &format!("{step}: Right again asks for no second load"),
            None,
            &before,
        )?;
        self.loads(step, &lazy.loads_key)?;
        let before = self.lazy_end(step, &lazy.fail_key)?;
        let failed = format!("Couldn't load {}", lazy.name);
        self.expect(
            &format!("{step}: a failed load says so"),
            Some(&failed),
            &before,
        )?;
        self.busy(&format!("{step}: after failing"), &lazy.name, false)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.loads += 1;
        self.expect(
            &format!("{step}: the next Right retries"),
            Some("Loading"),
            &before,
        )?;
        self.loads(step, &lazy.loads_key)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.expect(
            &format!("{step}: Right while it loads is remembered"),
            None,
            &before,
        )?;
        let before = self.lazy_end(step, &lazy.succeed_key)?;
        self.model.loaded = true;
        self.model.expanded.insert(lazy.name.clone());
        self.moved(&lazy.children[0].clone());
        self.expect(
            &format!("{step}: the load lands, its children show, Right steps in"),
            None,
            &before,
        )?;
        self.busy(&format!("{step}: after landing"), &lazy.name, false)?;
        let before = self.lazy_end(step, &lazy.succeed_key)?;
        self.expect(
            &format!("{step}: a second success is stale and changes nothing"),
            None,
            &before,
        )?;
        let before = self.lazy_end(step, &lazy.unload_key)?;
        self.model.loaded = false;
        self.expected_active = lazy.name.clone();
        self.expect(
            &format!("{step}: the app drops the children: the branch is active again"),
            None,
            &before,
        )?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.loads += 1;
        self.expect(
            &format!("{step}: Right loads it again"),
            Some("Loading"),
            &before,
        )?;
        self.loads(step, &lazy.loads_key)?;
        let before = self.key(step, self.forward(), PLAIN)?;
        self.expect(
            &format!("{step}: and Right while it loads is remembered again"),
            None,
            &before,
        )?;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.app_keys += 1;
        self.run.focused(
            &format!("{step}: Tab leaves with the step pending"),
            &self.p.after_key,
            true,
        )?;
        self.lazy_end(step, &lazy.succeed_key)?;
        self.model.loaded = true;
        self.run.settle(step)?;
        self.run.focused(
            &format!("{step}: the load lands while focus is elsewhere and takes no focus"),
            &self.p.after_key,
            true,
        )?;
        let before = self.key(step, Key::Tab, SHIFT)?;
        self.expected_active = self.entry();
        self.expect(
            &format!("{step}: re-entry is on the first selected row, not a step into the load"),
            None,
            &before,
        )?;
        Ok(())
    }

    fn passes_through(&mut self) -> Step {
        let step = "passes_through";
        for (name, key, mods) in [
            ("PageDown", Key::PageDown, PLAIN),
            ("PageUp", Key::PageUp, PLAIN),
            ("Escape", Key::Escape, PLAIN),
            ("⌘+Right", Key::Right, PRIMARY),
        ] {
            let before = self.key(step, key, mods)?;
            self.app_keys += 1;
            self.expect(&format!("{step}: {name} reaches the app"), None, &before)?;
        }
        Ok(())
    }

    fn unsupported(&mut self) {
        if self.multi() {
            let tree = self.p.tree_key.clone();
            self.run
                .missing(&tree, MissingSemantics::Multiselectable, "true");
        }
        for (key, expected) in std::mem::take(&mut self.sibling_gaps) {
            self.run
                .missing(&key, MissingSemantics::SiblingPosition, &expected);
        }
    }
}
