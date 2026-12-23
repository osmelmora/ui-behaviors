use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::popup::{BarMenu, MenuTrigger, check_bar_menu};
use super::{
    EDGE_PAD, ExpectedEdge, ExpectedMenuItem, ExpectedMenuKind, ExpectedOrientation, FRAME, PAUSE,
    PatternError, PatternReport, PopupFixture, TypeaheadStep, actions, all, bounds, states,
    with_set_sizes,
};

const MENUBAR: &str = "menu-bar";
const MENU: &str = "menu";
const MENU_ITEM: &str = "menu-item";
const ITEM_ROLES: [&str; 3] = [MENU_ITEM, "menu-item-check-box", "menu-item-radio"];
const PAST: f64 = 0.001;

/// A menubar between two focusable sentinels, by the WAI-ARIA APG menubar pattern and vercel's
/// menubar specs.
///
/// After every step it drives, it reads every part: the bar's role, name and orientation, and
/// that it offers assistive technology no action, as vercel's doesn't; each item's role, name,
/// place and set size, disabled state, whether it opens a menu and whether that menu is open;
/// the open menu and submenus by name; and focus with its ring. After every step that leaves
/// every menu closed and focus on an item, it walks Tab and Shift+Tab out of the bar and back,
/// which proves the bar is one Tab stop and that the stop is the item focus was on last. Each
/// item's menu is then checked as [`Pattern::MenuButton`](super::Pattern) checks a menu, its
/// item standing in for the trigger, except that the item stays live to the pointer while the
/// menu is open, and in a vertical bar Up opens nothing.
///
/// The fixture lays the bar out as a kit does: items side by side in a horizontal bar, one under
/// the other in a vertical one, and each menu below its item, or beside it in a vertical bar.
/// Expected values come from here and the pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct MenubarPattern {
    /// The `menubar` element.
    pub menubar_key: String,
    /// The bar's accessible name, not empty.
    pub name: String,
    /// The focusable control just before the bar in tree order.
    pub before_key: String,
    /// The focusable control just after the bar in tree order.
    pub after_key: String,
    /// A pressable element no menu covers, whose accessible name is the number of presses it
    /// has taken.
    pub outside_key: String,
    /// An element whose accessible name is the app's callback log, one line per activation:
    /// the item's name.
    pub log_key: String,
    /// The bar's items, in order. It needs at least two items whose menus open. Names are
    /// unique across the bar and every menu. A menu whose first item opens a submenu has an
    /// enabled item in it.
    pub items: Vec<ExpectedBarItem>,
    /// The bar's axis, which sets the arrows that move along it and its `orientation`.
    pub orientation: ExpectedOrientation,
    /// The bar is laid out right to left: a horizontal bar draws its first item at the right,
    /// and Left goes to the next item, in the bar and in an open menu.
    pub rtl: bool,
    /// What the arrows do at the first and last item, on the bar and between open menus.
    pub edge: ExpectedEdge,
    /// Seconds a pointer crossing another item on its way to the open menu may rest before that
    /// item takes over. Checked in a horizontal bar only.
    pub rest: f64,
}

/// One bar item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedBarItem {
    /// The item's element key.
    pub key: String,
    /// The item's accessible name, and its menu's.
    pub name: String,
    /// `false` for an item that reads as disabled and opens nothing. It still takes focus.
    pub enabled: bool,
    /// Its menu's items, as [`MenuButtonPattern::items`](super::MenuButtonPattern::items) states
    /// them. Empty for an item with no menu.
    pub menu: Vec<ExpectedMenuItem>,
    /// Type-select in its open menu, from the menu's first item.
    pub typeahead: Vec<TypeaheadStep>,
}

#[derive(Clone, Debug, PartialEq)]
enum At {
    Sentinel(String),
    Item(usize),
    MenuItem(String),
    Menu(usize),
}

struct Model {
    open: Option<usize>,
    submenus: Vec<String>,
    focus: At,
    ring: bool,
    stop: usize,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &MenubarPattern,
) -> Result<PatternReport, PatternError> {
    let opening: Vec<usize> = (0..p.items.len())
        .filter(|&i| p.items[i].enabled && !p.items[i].menu.is_empty())
        .collect();
    if opening.len() < 2 {
        return Err(fixture_error(
            "two items whose menus open",
            format!("{:?}", opening),
        ));
    }
    if let Some(item) = p.items.iter().find(|item| {
        item.menu
            .first()
            .is_some_and(|first| submenu_first(first).is_none())
    }) {
        return Err(fixture_error(
            "an enabled item in the submenu a menu's first item opens",
            format!("{}'s menu", item.name),
        ));
    }
    let stop = (0..p.items.len())
        .find(|&i| p.items[i].enabled)
        .unwrap_or(0);
    let mut c = MenubarCheck {
        run: PatternRun::new(rt),
        p,
        model: Model {
            open: None,
            submenus: Vec::new(),
            focus: At::Sentinel(p.before_key.clone()),
            ring: true,
            stop,
        },
        log: Vec::new(),
    };
    c.enter()?;
    c.arrows()?;
    c.typeahead_on_the_bar()?;
    c.keys_on_a_disabled_item()?;
    c.menus()?;
    c.arrows_in_a_menu()?;
    c.submenus()?;
    c.pointer()?;
    c.crossing()?;
    c.run.report.result()
}

/// For a menu's first item, the item its submenu opens on: `Some(None)` for an item that opens
/// no submenu.
fn submenu_first(first: &ExpectedMenuItem) -> Option<Option<&ExpectedMenuItem>> {
    match &first.kind {
        ExpectedMenuKind::Submenu(sub) if first.enabled => {
            sub.iter().find(|item| item.enabled).map(Some)
        }
        _ => Some(None),
    }
}

fn fixture_error(rule: &str, observed: String) -> PatternError {
    PatternError::Assertion {
        step: "fixture".into(),
        expected: rule.to_owned(),
        observed,
    }
}

struct MenubarCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p MenubarPattern,
    model: Model,
    log: Vec<String>,
}

impl<'p, S: 'static> MenubarCheck<'_, 'p, S> {
    fn n(&self) -> usize {
        self.p.items.len()
    }

    fn opens(&self, i: usize) -> bool {
        self.p.items[i].enabled && !self.p.items[i].menu.is_empty()
    }

    fn opening(&self) -> Vec<usize> {
        (0..self.n()).filter(|&i| self.opens(i)).collect()
    }

    fn disabled(&self) -> Vec<usize> {
        (0..self.n())
            .filter(|&i| !self.p.items[i].enabled)
            .collect()
    }

    fn first_item(&self, i: usize) -> &'p str {
        let p: &'p MenubarPattern = self.p;
        &p.items[i].menu[0].name
    }

    fn horizontal(&self) -> bool {
        self.p.orientation == ExpectedOrientation::Horizontal
    }

    fn along(&self) -> (Key, Key) {
        match (self.horizontal(), self.p.rtl) {
            (true, false) => (Key::Right, Key::Left),
            (true, true) => (Key::Left, Key::Right),
            (false, _) => (Key::Down, Key::Up),
        }
    }

    fn sideways(&self) -> (Key, Key) {
        match self.p.rtl {
            false => (Key::Right, Key::Left),
            true => (Key::Left, Key::Right),
        }
    }

    fn next(&self, i: usize) -> usize {
        match self.p.edge {
            ExpectedEdge::Wrap => (i + 1) % self.n(),
            ExpectedEdge::Clamp => (i + 1).min(self.n() - 1),
        }
    }

    fn previous(&self, i: usize) -> usize {
        match (self.p.edge, i) {
            (ExpectedEdge::Wrap, 0) => self.n() - 1,
            (ExpectedEdge::Clamp, 0) => 0,
            _ => i - 1,
        }
    }

    fn landed(&mut self, focus: At, ring: bool) {
        if let At::Item(i) = focus {
            self.model.stop = i;
        }
        self.model.focus = focus;
        self.model.ring = ring;
    }

    fn opened(&mut self, i: usize, focus: At, ring: bool) {
        self.model.open = Some(i);
        self.model.submenus.clear();
        self.model.stop = i;
        self.model.focus = focus;
        self.model.ring = ring;
    }

    fn closed(&mut self) {
        self.model.open = None;
        self.model.submenus.clear();
    }

    fn expect(&mut self, step: &str) -> Result<Value, PatternError> {
        let tree = self.run.settle(step)?;
        let p = self.p;
        let bar = self.run.keyed(step, &tree, &p.menubar_key)?;
        let orientation = match p.orientation {
            ExpectedOrientation::Horizontal => "horizontal",
            ExpectedOrientation::Vertical => "vertical",
        };
        for (what, expected, read) in [
            ("role", MENUBAR, &bar["role"]),
            ("name", p.name.as_str(), &bar["name"]),
            ("orientation", orientation, &bar["orientation"]),
        ] {
            self.run.check(
                &format!("{step}: the bar's {what}"),
                expected,
                read.as_str().unwrap_or_default(),
            )?;
        }
        self.run.check(
            &format!("{step}: the bar's actions"),
            Vec::<&str>::new(),
            actions(bar),
        )?;
        let sizes = with_set_sizes(&tree, |n| n["role"] == MENU_ITEM);
        for (i, item) in p.items.iter().enumerate() {
            let node = self.run.keyed(step, &tree, &item.key)?;
            let name = &item.name;
            let read = states(node);
            self.run.check(
                &format!("{step}: {name}: role"),
                MENU_ITEM,
                node["role"].as_str().unwrap_or_default(),
            )?;
            self.run.check(
                &format!("{step}: {name}: name"),
                name.as_str(),
                node["name"].as_str().unwrap_or_default(),
            )?;
            self.run.check(
                &format!("{step}: {name}: place"),
                Some(i as u64 + 1),
                node["position"].as_u64(),
            )?;
            let size = sizes.iter().find(|(n, _)| std::ptr::eq(*n, node));
            self.run.check(
                &format!("{step}: {name}: set size"),
                Some(self.n() as u64),
                size.and_then(|(_, size)| *size),
            )?;
            self.run.check(
                &format!("{step}: {name}: disabled"),
                !item.enabled,
                read.contains(&"disabled"),
            )?;
            let has_menu = !item.menu.is_empty();
            self.run.check(
                &format!("{step}: {name}: hasPopup"),
                has_menu.then_some(MENU),
                node["hasPopup"].as_str(),
            )?;
            if has_menu {
                let open = self.model.open == Some(i);
                self.run.check(
                    &format!("{step}: {name}: expanded, collapsed"),
                    (open, !open),
                    (read.contains(&"expanded"), read.contains(&"collapsed")),
                )?;
            }
        }
        let open: Vec<String> = (self.model.open.iter())
            .map(|&i| p.items[i].name.clone())
            .chain(self.model.submenus.iter().cloned())
            .collect();
        let menus: Vec<String> = all(&tree, |n| n["role"] == MENU)
            .iter()
            .map(|n| n["name"].as_str().unwrap_or_default().to_owned())
            .collect();
        self.run
            .check(&format!("{step}: the open menus, by name"), open, menus)?;
        let key = match &self.model.focus {
            At::Sentinel(key) => Some(key.clone()),
            At::Item(i) => Some(p.items[*i].key.clone()),
            At::MenuItem(name) => all(&tree, |n| {
                n["name"] == name.as_str()
                    && ITEM_ROLES.contains(&n["role"].as_str().unwrap_or_default())
            })
            .first()
            .and_then(|n| n["key"].as_str().map(str::to_owned)),
            At::Menu(i) => all(&tree, |n| {
                n["role"] == MENU && n["name"] == p.items[*i].name.as_str()
            })
            .first()
            .and_then(|n| n["key"].as_str().map(str::to_owned)),
        };
        let Some(key) = key else {
            return Err(PatternError::Assertion {
                step: format!("{step}: what should have focus"),
                expected: format!("{:?} in the tree", self.model.focus),
                observed: "absent".into(),
            });
        };
        self.run.focused(step, &key, self.model.ring)?;
        Ok(tree)
    }

    fn check_tab_stop(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        if self.model.open.is_some() || !matches!(self.model.focus, At::Item(_)) {
            return Ok(());
        }
        let stop = p.items[self.model.stop].key.clone();
        for (shift, to) in [
            (false, &p.after_key),
            (true, &stop),
            (true, &p.before_key),
            (false, &stop),
        ] {
            let name = if shift { "Shift+Tab" } else { "Tab" };
            let probe = format!("{step}, then {name} to {to}");
            self.run
                .key(&probe, Key::Tab, if shift { SHIFT } else { PLAIN })?;
            self.run.focused(&probe, to, true)?;
        }
        self.model.focus = At::Item(self.model.stop);
        self.model.ring = true;
        self.expect(&format!("{step}, after the Tab probe"))
            .map(|_| ())
    }

    fn key(&mut self, step: &str, key: Key, mods: Mods) -> Result<Value, PatternError> {
        self.run.key(step, key, mods)?;
        self.expect(step)
    }

    fn focus_item(&mut self, step: &str, i: usize) -> Result<(), PatternError> {
        let key = self.p.items[i].key.clone();
        self.run.focus(step, &key)?;
        self.landed(At::Item(i), true);
        self.expect(step).map(|_| ())
    }

    fn enter(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        self.run.focus("focus the sentinel before", &p.before_key)?;
        self.expect("focus the sentinel before")?;
        let step = "Tab onto the first enabled item";
        let stop = self.model.stop;
        self.run.key(step, Key::Tab, PLAIN)?;
        self.landed(At::Item(stop), true);
        self.expect(step)?;
        self.check_tab_stop(step)
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        let (next, previous) = self.along();
        let last = self.n() - 1;
        let step = "Home";
        self.run.key(step, Key::Home, PLAIN)?;
        self.landed(At::Item(0), true);
        self.expect(step)?;
        for _ in 0..self.n() {
            let At::Item(at) = self.model.focus else {
                break;
            };
            let to = self.next(at);
            let step = format!("{next:?} from {}", self.p.items[at].name);
            self.run.key(&step, next.clone(), PLAIN)?;
            self.landed(At::Item(to), true);
            self.expect(&step)?;
            self.check_tab_stop(&step)?;
        }
        let moves = [
            ("Home", Key::Home, 0),
            ("the backward arrow", previous, self.previous(0)),
            ("Home", Key::Home, 0),
            ("End", Key::End, last),
            ("the forward arrow", next, self.next(last)),
            ("End", Key::End, last),
        ];
        for (name, key, to) in moves {
            let At::Item(from) = self.model.focus else {
                break;
            };
            let step = format!("{name} from {}", self.p.items[from].name);
            self.run.key(&step, key, PLAIN)?;
            self.landed(At::Item(to), true);
            self.expect(&step)?;
            self.check_tab_stop(&step)?;
        }
        if !self.horizontal() {
            let away = self.sideways().1;
            let step = format!("{away:?}, away from the menus, on the last item");
            self.key(&step, away, PLAIN)?;
            self.check_tab_stop(&step)?;
        }
        Ok(())
    }

    fn typeahead_on_the_bar(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let n = self.n();
        let initial = |i: usize| {
            let first = p.items[i].name.chars().next();
            first
                .map(|c| c.to_lowercase().to_string())
                .unwrap_or_default()
        };
        self.run.key("Home before typing", Key::Home, PLAIN)?;
        self.landed(At::Item(0), true);
        for target in 1..n {
            let letter = initial(target);
            let At::Item(from) = self.model.focus else {
                return Ok(());
            };
            let to = (1..=n)
                .map(|k| (from + k) % n)
                .find(|&i| initial(i) == letter)
                .unwrap_or(from);
            self.run.rt.frame(PAUSE);
            let step = format!("typing {letter:?} on {}", p.items[from].name);
            self.run.key(&step, Key::Text(letter), PLAIN)?;
            self.landed(At::Item(to), true);
            self.expect(&step)?;
        }
        let unmatched = ('a'..='z')
            .map(String::from)
            .find(|letter| (0..n).all(|i| initial(i) != *letter));
        if let Some(letter) = unmatched {
            self.run.rt.frame(PAUSE);
            let step = format!("typing {letter:?}, which no item starts with");
            self.key(&step, Key::Text(letter), PLAIN)?;
            self.check_tab_stop(&step)?;
        }
        Ok(())
    }

    fn opening_keys(&self) -> Vec<(&'static str, Key)> {
        let toward = match self.horizontal() {
            true => Key::Down,
            false => self.sideways().0,
        };
        vec![
            ("Enter", Key::Enter),
            ("Space", Key::Text(" ".into())),
            ("the arrow toward the menu", toward),
        ]
    }

    fn keys_on_a_disabled_item(&mut self) -> Result<(), PatternError> {
        for i in self.disabled() {
            let name = &self.p.items[i].name;
            self.focus_item(&format!("focus the disabled {name}"), i)?;
            for (key_name, key) in self.opening_keys() {
                let step = format!("{key_name} on the disabled {name}");
                self.key(&step, key, PLAIN)?;
            }
            self.check_tab_stop(&format!("keys on the disabled {name}"))?;
        }
        Ok(())
    }

    fn menus(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        for i in self.opening() {
            let item = &p.items[i];
            self.focus_item(&format!("before checking {}'s menu", item.name), i)?;
            let fixture = PopupFixture {
                trigger_key: item.key.clone(),
                before_key: p.before_key.clone(),
                after_key: p.after_key.clone(),
                name: item.name.clone(),
                outside_key: p.outside_key.clone(),
                log_key: p.log_key.clone(),
            };
            let menu = BarMenu {
                fixture,
                items: item.menu.clone(),
                typeahead: item.typeahead.clone(),
                trigger: match self.horizontal() {
                    true => MenuTrigger::HorizontalBarItem,
                    false => MenuTrigger::VerticalBarItem(self.sideways().0),
                },
                log: std::mem::take(&mut self.log),
            };
            let (assertions, log) = check_bar_menu(self.run.rt, menu)?;
            self.run.report.assertions += assertions;
            self.log = log;
            let step = format!("after checking {}'s menu", item.name);
            let tree = self.run.settle(&step)?;
            if !all(&tree, |n| n["role"] == MENU).is_empty() {
                self.run.key(&step, Key::Escape, PLAIN)?;
            }
        }
        let first = (0..self.n()).find(|&i| self.opens(i)).unwrap_or(0);
        self.focus_item("after checking every menu", first)
    }

    fn open_by_enter(&mut self, i: usize) -> Result<(), PatternError> {
        let name = &self.p.items[i].name;
        self.focus_item(&format!("focus {name}"), i)?;
        let step = format!("Enter on {name}");
        self.run.key(&step, Key::Enter, PLAIN)?;
        self.opened(i, At::MenuItem(self.first_item(i).to_owned()), true);
        self.expect(&step).map(|_| ())
    }

    fn moved_along(&mut self, from: usize, to: usize) {
        if to == from {
            return;
        }
        match self.opens(to) {
            true => self.opened(to, At::MenuItem(self.first_item(to).to_owned()), true),
            false => {
                self.closed();
                self.landed(At::Item(to), true);
            }
        }
    }

    fn escape_all(&mut self, step: &str) -> Result<(), PatternError> {
        while let Some(open) = self.model.open {
            let step = format!("{step}: Escape");
            self.run.key(&step, Key::Escape, PLAIN)?;
            match self.model.submenus.pop() {
                Some(submenu) => {
                    let ring = self.model.ring;
                    self.landed(At::MenuItem(submenu), ring);
                }
                None => {
                    let ring = self.model.ring;
                    self.closed();
                    self.landed(At::Item(open), ring);
                }
            }
            self.expect(&step)?;
        }
        self.check_tab_stop(step)
    }

    fn arrows_in_a_menu(&mut self) -> Result<(), PatternError> {
        let (into, out_of) = self.sideways();
        for i in self.opening() {
            let name = self.p.items[i].name.clone();
            if self.horizontal() {
                for (arrow, toward_the_next) in [(into.clone(), true), (out_of.clone(), false)] {
                    self.open_by_enter(i)?;
                    let step = format!("{arrow:?} in {name}'s menu");
                    self.run.key(&step, arrow, PLAIN)?;
                    match toward_the_next {
                        true => self.arrow_away_on_the_first_item(i),
                        false => self.moved_along(i, self.previous(i)),
                    }
                    self.expect(&step)?;
                    self.escape_all(&step)?;
                }
            } else {
                self.open_by_enter(i)?;
                let step = format!("{into:?} on the first item of {name}'s menu");
                self.run.key(&step, into.clone(), PLAIN)?;
                self.arrow_away_on_the_first_item(i);
                self.expect(&step)?;
                if let Some(submenu) = self.model.submenus.pop() {
                    let step = format!("{out_of:?} in {submenu}'s submenu");
                    self.run.key(&step, out_of.clone(), PLAIN)?;
                    self.landed(At::MenuItem(submenu), true);
                    self.expect(&step)?;
                }
                let step = format!("{out_of:?} in {name}'s menu");
                self.run.key(&step, out_of.clone(), PLAIN)?;
                self.closed();
                self.landed(At::Item(i), true);
                self.expect(&step)?;
                self.check_tab_stop(&step)?;
            }
        }
        Ok(())
    }

    fn arrow_away_on_the_first_item(&mut self, i: usize) {
        let p = self.p;
        let first = &p.items[i].menu[0];
        match submenu_first(first) {
            Some(Some(inside)) => {
                self.model.submenus.push(first.name.clone());
                self.landed(At::MenuItem(inside.name.clone()), true);
            }
            _ if !first.enabled && matches!(first.kind, ExpectedMenuKind::Submenu(_)) => {}
            _ if self.horizontal() => self.moved_along(i, self.next(i)),
            _ => {}
        }
    }

    fn submenus(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let (into, out_of) = self.sideways();
        let found = (0..self.n()).filter(|&i| self.opens(i)).find_map(|i| {
            let menu = &p.items[i].menu;
            menu.iter()
                .enumerate()
                .find_map(|(at, item)| match &item.kind {
                    ExpectedMenuKind::Submenu(sub) if item.enabled => {
                        let first = sub.iter().find(|item| item.enabled)?;
                        (!matches!(first.kind, ExpectedMenuKind::Submenu(_)))
                            .then_some((i, at, item, first))
                    }
                    _ => None,
                })
        });
        let Some((i, at, parent, first)) = found else {
            return Ok(());
        };
        self.open_by_enter(i)?;
        for item in &p.items[i].menu[1..=at] {
            let step = format!("Down to {}", item.name);
            self.run.key(&step, Key::Down, PLAIN)?;
            self.landed(At::MenuItem(item.name.clone()), true);
            self.expect(&step)?;
        }
        let step = format!("{into:?} on {}", parent.name);
        self.run.key(&step, into.clone(), PLAIN)?;
        self.model.submenus.push(parent.name.clone());
        self.landed(At::MenuItem(first.name.clone()), true);
        self.expect(&step)?;
        let step = format!("{out_of:?} in {}'s submenu", parent.name);
        self.run.key(&step, out_of, PLAIN)?;
        self.model.submenus.clear();
        self.landed(At::MenuItem(parent.name.clone()), true);
        self.expect(&step)?;
        let step = format!("{into:?} on {} again", parent.name);
        self.run.key(&step, into.clone(), PLAIN)?;
        self.model.submenus.push(parent.name.clone());
        self.landed(At::MenuItem(first.name.clone()), true);
        self.expect(&step)?;
        let step = format!("{into:?} on {}, which opens no submenu", first.name);
        self.run.key(&step, into, PLAIN)?;
        if self.horizontal() {
            let to = self.next(i);
            if to == i {
                self.model.submenus.clear();
                self.landed(At::MenuItem(self.first_item(i).to_owned()), true);
            } else {
                self.moved_along(i, to);
            }
        }
        self.expect(&step)?;
        self.escape_all(&step)
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let opening = self.opening();
        let (a, b) = (opening[0], opening[1]);
        for item in &p.items {
            let step = format!("the pointer on {} with every menu closed", item.name);
            self.run.hover(&step, &item.key)?;
            self.expect(&step)?;
        }
        let step = format!("a press on {}", p.items[a].name);
        self.run.click(&step, &p.items[a].key)?;
        self.opened(a, At::Menu(a), false);
        self.expect(&step)?;
        let step = format!(
            "the pointer on {} while {}'s menu is open",
            p.items[b].name, p.items[a].name
        );
        self.run.hover(&step, &p.items[b].key)?;
        self.opened(b, At::Menu(b), false);
        self.expect(&step)?;
        let step = format!(
            "a press on {}, whose menu the pointer opened",
            p.items[b].name
        );
        self.run.click(&step, &p.items[b].key)?;
        self.expect(&step)?;
        let step = format!("a second press on {}", p.items[b].name);
        self.run.click(&step, &p.items[b].key)?;
        self.closed();
        self.landed(At::Item(b), false);
        self.expect(&step)?;
        let Some(d) = (0..self.n()).find(|&i| !p.items[i].enabled) else {
            return Ok(());
        };
        let step = format!("a press on {} again", p.items[a].name);
        self.run.click(&step, &p.items[a].key)?;
        self.opened(a, At::Menu(a), false);
        self.expect(&step)?;
        let step = format!("the pointer on the disabled {}", p.items[d].name);
        self.run.hover(&step, &p.items[d].key)?;
        self.closed();
        self.landed(At::Item(d), false);
        self.expect(&step)?;
        let step = format!("then the pointer on {}", p.items[b].name);
        self.run.hover(&step, &p.items[b].key)?;
        self.opened(b, At::Menu(b), false);
        self.expect(&step)?;
        self.escape_all("Escape in a menu the pointer opened")
    }

    fn crossing(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        if !self.horizontal() {
            return Ok(());
        }
        let Some(a) = (0..self.n()).find(|&i| self.opens(i) && i + 1 < self.n()) else {
            return Ok(());
        };
        let b = a + 1;
        let step = format!("a press on {} before the crossing", p.items[a].name);
        self.run.click(&step, &p.items[a].key)?;
        self.opened(a, At::Menu(a), false);
        let tree = self.expect(&step)?;
        let item = bounds(self.run.keyed(&step, &tree, &p.items[a].key)?);
        let next = bounds(self.run.keyed(&step, &tree, &p.items[b].key)?);
        let menu = all(&tree, |n| {
            n["role"] == MENU && n["name"] == p.items[a].name.as_str()
        });
        let menu = bounds(menu.first().copied().unwrap_or(&Value::Null));
        let (leaves, heads_there) = match p.rtl {
            false => (
                (item[0] + item[2] - 6.0, item[1] + 6.0),
                (next[0] + 8.0, next[1] + next[3] - 4.0),
            ),
            true => (
                (item[0] + 6.0, item[1] + 6.0),
                (next[0] + next[2] - 8.0, next[1] + next[3] - 4.0),
            ),
        };
        let toward_the_menu = in_triangle(
            leaves,
            (menu[0] - EDGE_PAD, menu[1]),
            (menu[0] + menu[2] + EDGE_PAD, menu[1]),
            heads_there,
        );
        let on_the_next_item =
            inside(next, heads_there) && inside(item, leaves) && menu[1] > leaves.1;
        if !(toward_the_menu && on_the_next_item) {
            return Err(fixture_error(
                "items side by side, each menu below its item, so that a pointer can cross the \
                 next item on its way to the open menu",
                format!("the item at {item:?}, the next at {next:?}, the menu at {menu:?}"),
            ));
        }
        let step = format!(
            "the pointer leaves {} over {} toward the menu",
            p.items[a].name, p.items[b].name
        );
        self.run.hover_at(leaves);
        self.run.hover_at(heads_there);
        self.expect(&step)?;
        let step = format!(
            "the pointer rests on {} past the crossing's rest",
            p.items[b].name
        );
        self.run.rt.frame(p.rest + PAST);
        self.run.rt.frame(FRAME);
        match self.opens(b) {
            true => self.opened(b, At::Menu(b), false),
            false => {
                self.closed();
                self.landed(At::Item(b), false);
            }
        }
        self.expect(&step)?;
        self.escape_all(&step)
    }
}

fn inside([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    px > x && px < x + w && py > y && py < y + h
}

fn in_triangle(a: (f32, f32), b: (f32, f32), c: (f32, f32), p: (f32, f32)) -> bool {
    let side = |from: (f32, f32), to: (f32, f32)| {
        (p.0 - to.0) * (from.1 - to.1) - (from.0 - to.0) * (p.1 - to.1)
    };
    let sides = [side(a, b), side(b, c), side(c, a)];
    !(sides.iter().any(|s| *s < 0.0) && sides.iter().any(|s| *s > 0.0))
}
