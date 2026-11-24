//! `check_pattern`: checks a rendered widget against its WAI-ARIA pattern through what
//! assistive technology and the keyboard see. It drives keys and reads `accessibility_json()`
//! and `elements()`; it never reads the app's state. Expected values come from the fixture
//! and the pattern's rules, never from `behaviors`.
//!
//! A pattern can need semantics this Rune revision can't expose. The checker still runs every
//! behavioral check first, then fails with [`PatternError::UnsupportedSemantics`] carrying the
//! report: how many assertions passed, and each missing property. A caller pins that list, so
//! a Rune that gains one shows up as a test diff.

mod combobox;
mod menus;
mod overlay;
mod popup;
mod slider;
mod tabs;
mod tree;

pub use combobox::{ComboboxDialog, ComboboxFixture, ComboboxPattern, FilterCase, InlineCase};
pub use menus::{ContextMenuPattern, SubmenuPattern};
pub use overlay::{
    DialogPattern, OverlayFixture, PopoverPattern, SelectInDialogPattern, TooltipPattern,
};
pub use popup::{
    ExpectedMenuItem, ExpectedMenuKind, MenuButtonPattern, PopupFixture, SelectPattern,
};
pub use slider::{ExpectedThumb, SliderPattern};
pub use tabs::{
    AppSelect, ExpectedActivation, ExpectedOrientation, ExpectedPanel, ExpectedTab, TabsPattern,
};
pub use tree::{AppCollapse, ExpectedTreeItem, ExpectedTreeSelection, LazyBranch, TreePattern};

use rune::{Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusModel {
    /// Focus moves onto the options (Rune core's focus group).
    RovingItems,
    /// Focus stays on the listbox; `activeDescendant` names the active option.
    ActiveDescendant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedEdge {
    Wrap,
    Clamp,
}

/// One option as the user should meet it. Names must be unique in a fixture.
#[derive(Clone, Debug)]
pub struct ExpectedOption {
    pub name: String,
    pub enabled: bool,
}

/// Text typed into the listbox, and the option it must make active.
#[derive(Clone, Debug)]
pub struct TypeaheadStep {
    pub text: String,
    /// Wait out the one-second typeahead pause first, so the text starts a new query.
    pub after_pause: bool,
    pub expect: String,
}

/// A single-selection listbox. It sits between two focusable sentinels so Tab traversal can prove it is one Tab stop.
#[derive(Clone, Debug)]
pub struct SingleListboxPattern {
    pub listbox_key: String,
    pub before_key: String,
    pub after_key: String,
    pub name: String,
    pub focus: FocusModel,
    pub edge: ExpectedEdge,
    pub options: Vec<ExpectedOption>,
    pub follows_focus: bool,
    /// The option PageDown reaches from the first one: the host's geometry decides it.
    pub page_down_from_first_name: Option<String>,
    pub typeahead: Vec<TypeaheadStep>,
}

#[derive(Clone, Debug)]
pub enum Pattern {
    SingleListbox(SingleListboxPattern),
    /// Not checked yet: always `UnsupportedSemantics` (`Multiselectable`), never success.
    MultiListbox,
    /// A select-only combobox, with vercel's (native) choices where they differ from the APG:
    /// typing on the closed trigger selects without opening, Up opens on the value, Tab closes
    /// and moves on, and the trigger's `hasPopup`. At this Rune revision it ends in
    /// `UnsupportedSemantics` listing `Controls` and `ExpandedWhileOpen`.
    Select(SelectPattern),
    /// A menu button with action, checkbox and radio items, and the trigger's `hasPopup`. At
    /// this Rune revision it ends in `UnsupportedSemantics` listing `ExpandedWhileOpen`.
    MenuButton(MenuButtonPattern),
    /// A non-modal popover: toggle, flow Tab order, Escape, focus-out with the press going
    /// through, what counts as inside, and the trigger's `hasPopup` and, while open, its
    /// `controls`. At this Rune revision it ends in `UnsupportedSemantics` listing
    /// `UnseenOutsidePress`.
    Popover(PopoverPattern),
    /// A modal dialog, and its trigger's `hasPopup`. At this Rune revision it ends in
    /// `UnsupportedSemantics` listing `ExpandedWhileOpen`.
    Dialog(DialogPattern),
    /// An alert dialog: a dialog that no outside press closes and that opens on its cancel
    /// action. It ends as `Dialog` does.
    AlertDialog(DialogPattern),
    /// A tooltip on hover and keyboard focus, with the warm group and a second trigger. It
    /// ends in `UnsupportedSemantics` listing `TooltipReadOnce`, which no headless run can
    /// verify.
    Tooltip(TooltipPattern),
    /// A select inside a dialog: two modals, one level of Escape each, Tab moving on inside
    /// the dialog, both closing in one commit, and the select's `hasPopup`. It ends in
    /// `UnsupportedSemantics` listing `ParentModalHidden` and the select's own `Controls` and
    /// `ExpandedWhileOpen`.
    SelectInDialog(SelectInDialogPattern),
    /// A menu button whose menu has submenus: the keys of each level, hover with its delay,
    /// a pointer crossing a sibling on its way to the open submenu, the sibling switch, and
    /// every way the whole menu closes, with the trigger's and the submenu item's `hasPopup`
    /// and the item owning its open submenu. Left to right or right to left. It ends in
    /// `UnsupportedSemantics` listing the trigger's `ExpandedWhileOpen`.
    Submenu(SubmenuPattern),
    /// A context menu over an area: a right-click and the keyboard open it, Escape gives
    /// focus back, and a right-click moves or closes it. It ends in `UnsupportedSemantics`
    /// listing `ContextMenuSwitch`.
    ContextMenu(ContextMenuPattern),
    /// An editable combobox: what opens it, filtering and its announcements, the highlight,
    /// commits by Enter, by a press and by label, every close settling the text, composition,
    /// and, where the fixture has them, inline completion, a virtual list and a dialog around
    /// it, and the field's `hasPopup` and, while open, its `controls`. It ends in
    /// `UnsupportedSemantics` listing `UnseenOutsidePress`, `PressToOpen`, `AutoComplete` and
    /// `FieldComboboxRole`.
    Combobox(Box<ComboboxPattern>),
    /// A tab strip and its panel, automatic or manual, horizontal or vertical, left to right
    /// or right to left, wrapping or not: the arrows along the axis only, disabled tabs
    /// focused and never selected, no typeahead, keys with a modifier left to the app, Enter
    /// and Space selecting once and never pressing the default button, the selected tab as the
    /// one Tab stop, Tab into and out of the panel, the panel's name, the pointer, an app-made
    /// selection, the selected tab controlling its panel, and the list's orientation.
    Tabs(Box<TabsPattern>),
    /// A slider of one or more thumbs, horizontal or vertical, left to right or right to left:
    /// every arrow stepping by one (right to left reversing Left and Right only when
    /// horizontal), Shift with an arrow and the Page keys taking the large step, Home and End
    /// to the thumb's own bounds, assistive technology's Increment, Decrement and set value
    /// (halfway between two steps, the greater) moving no focus, a track press, a drag past the
    /// track and the window, Escape and a window blur cancelling it, thumbs that never cross,
    /// disabled, each thumb a Tab stop, and each thumb's role, name, own range, step and value
    /// text and orientation, with the callback counts after every step.
    Slider(Box<SliderPattern>),
    /// A tree view in none, single (manual or automatic) or multiple selection, left to right or
    /// right to left: rows as the tree's direct children with their level, `expanded` on branches
    /// only and selected state, one Tab stop entering on the first selected row, Up and Down
    /// clamped over visible rows, Right and Left into and out of branches, Alt deeply, `*`
    /// consumed, typeahead over visible rows only, disabled rows focused and never selected,
    /// expanded or activated, selection by key (⌘A, and Control+A on macOS) and by pointer, the
    /// indicator, assistive technology's Expand, Collapse and Click, focus recovery when the app
    /// collapses around the active row, a lazy branch busy, failing then loading, a load that lands
    /// while focus is elsewhere taking none, and the keys it passes on. Each row reads its position
    /// and set size among its siblings, its own set size else its container's, and the tree
    /// says `multiselectable` exactly in multiple mode.
    Tree(Box<TreePattern>),
}

/// Semantics a pattern requires that this Rune revision can't expose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingSemantics {
    /// A trigger's `controls` naming its modal popup: the popup shows only while open, and an
    /// open Rune modal leaves the trigger out of the tree.
    Controls,
    /// Multiple selection in a listbox: [`Pattern::MultiListbox`] checks nothing yet and
    /// reports this.
    Multiselectable,
    /// A trigger's `expanded` while its popup is open: an open Rune modal leaves only itself in
    /// the tree, so the trigger is absent until it closes.
    ExpandedWhileOpen,
    /// The outer dialog while an inner modal is open: Rune's tree keeps only the inner one.
    ParentModalHidden,
    /// Not a property but a behavior Rune gives no way to see: a press outside a non-modal
    /// popup that moves no focus (on a `preserve_focus_on_press` control) leaves it open.
    UnseenOutsidePress,
    /// Unverified, not known to be missing: whether a screen reader reads a tooltip's words
    /// once. The tooltip is in the tree as an element and again as its trigger's description.
    TooltipReadOnce,
    /// Not a property but a behavior Rune gives no way to build: a right-click on another
    /// context menu's area while one is open should open that area's menu. A modal's page is
    /// inert, so nothing tells which area the pointer is over, and the open menu only closes.
    ContextMenuSwitch,
    /// `aria-autocomplete` on a combobox's field: `list`, or `both` with inline completion.
    AutoComplete,
    /// The `combobox` role on the field itself: Rune keeps a text field's own role, so the
    /// role sits on the element around it.
    FieldComboboxRole,
    /// Not a property but a behavior Rune gives no way to build: a press on a combobox's
    /// text should open its list. Rune hands that press to the editor and runs no handler.
    PressToOpen,
}

/// One property a pattern requires and the tree doesn't have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedProperty {
    /// The element that should carry it, `None` when the pattern as a whole can't be told
    /// apart (a multi-select listbox reads as a single-select one).
    pub node_key: Option<String>,
    pub semantics: MissingSemantics,
    pub expected: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PatternError {
    Assertion {
        step: String,
        expected: String,
        observed: String,
    },
    /// Every behavioral check passed; `unsupported` lists what the tree can't say.
    UnsupportedSemantics(PatternReport),
    /// The accessibility tree kept changing for 12 frames after `step`.
    DidNotSettle { step: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternReport {
    pub assertions: usize,
    /// Required properties found absent, each once, in the order first met. Empty in an `Ok`.
    pub unsupported: Vec<UnsupportedProperty>,
}

impl PatternReport {
    fn result(self) -> Result<PatternReport, PatternError> {
        if self.unsupported.is_empty() {
            Ok(self)
        } else {
            Err(PatternError::UnsupportedSemantics(self))
        }
    }
}

/// Runs `pattern` against the app in `rt`: roles and names, option positions, set size,
/// disabled and explicit selected states, one Tab stop in both directions, arrows at both
/// edges, Home/End, PageDown, the fixture's typeahead script, Space and Enter, and that the
/// active option exists exactly once under the listbox after every step.
pub fn check_pattern<S: 'static>(
    rt: &mut Runtime<S>,
    pattern: Pattern,
) -> Result<PatternReport, PatternError> {
    match pattern {
        Pattern::MultiListbox => PatternReport {
            assertions: 0,
            unsupported: vec![UnsupportedProperty {
                node_key: None,
                semantics: MissingSemantics::Multiselectable,
                expected: "true".into(),
            }],
        }
        .result(),
        Pattern::Select(p) => popup::check_select(rt, &p),
        Pattern::MenuButton(p) => popup::check_menu(rt, &p),
        Pattern::Popover(p) => overlay::check_popover(rt, &p),
        Pattern::Dialog(p) => overlay::check_dialog(rt, &p, false),
        Pattern::AlertDialog(p) => overlay::check_dialog(rt, &p, true),
        Pattern::Tooltip(p) => overlay::check_tooltip(rt, &p),
        Pattern::SelectInDialog(p) => overlay::check_select_in_dialog(rt, &p),
        Pattern::Submenu(p) => menus::check_submenu(rt, &p),
        Pattern::ContextMenu(p) => menus::check_context_menu(rt, &p),
        Pattern::Combobox(p) => combobox::check(rt, &p),
        Pattern::Tabs(p) => tabs::check(rt, &p),
        Pattern::Slider(p) => slider::check(rt, &p),
        Pattern::Tree(p) => tree::check(rt, &p),
        Pattern::SingleListbox(p) => {
            let mut checker = Checker {
                rt,
                p: &p,
                assertions: 0,
                expected_selected: None,
            };
            checker.structure()?;
            checker.tab_stop()?;
            checker.navigation()?;
            checker.paging()?;
            checker.typeahead()?;
            checker.selection()?;
            Ok(PatternReport {
                assertions: checker.assertions,
                unsupported: Vec::new(),
            })
        }
    }
}

const FRAME: f64 = 1.0 / 60.0;
const SETTLE_FRAMES: usize = 12;
/// Longer than the one-second pause after which Rune core and `behaviors` start a new query.
const PAUSE: f64 = 1.5;

const LISTBOX: &str = "list-box";
const OPTION: &str = "list-box-option";

struct Checker<'a, S: 'static> {
    rt: &'a mut Runtime<S>,
    p: &'a SingleListboxPattern,
    assertions: usize,
    expected_selected: Option<usize>,
}

struct Seen {
    focused: Option<String>,
    in_listbox: bool,
    active: Option<String>,
    selected: Vec<String>,
}

impl<'a, S: 'static> Checker<'a, S> {
    fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        step: &str,
        expected: T,
        observed: T,
    ) -> Result<(), PatternError> {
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

    fn press(&mut self, key: Key, shift: bool) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        });
        self.rt.frame(FRAME);
    }

    fn listbox<'t>(&mut self, step: &str, tree: &'t Value) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| n["key"] == self.p.listbox_key.as_str());
        self.check(step, 1, found.len())?;
        Ok(found[0])
    }

    fn observe(&mut self, step: &str) -> Result<Seen, PatternError> {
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
        let active = match (self.p.focus, focused) {
            (FocusModel::RovingItems, Some(f)) if in_listbox && f["role"] == OPTION => {
                f["name"].as_str().map(String::from)
            }
            (FocusModel::ActiveDescendant, Some(f)) if std::ptr::eq(f, listbox) => {
                match listbox["activeDescendant"].as_str() {
                    Some(target) => {
                        let found: Vec<_> = options.iter().filter(|o| o["key"] == target).collect();
                        self.check(
                            &format!("{step}: the active descendant exists once under the listbox"),
                            1,
                            found.len(),
                        )?;
                        found[0]["name"].as_str().map(String::from)
                    }
                    None => None,
                }
            }
            _ => None,
        };
        let selected = options
            .iter()
            .filter(|o| states(o).contains(&"selected"))
            .filter_map(|o| o["name"].as_str().map(String::from))
            .collect();
        Ok(Seen {
            focused: focused_keys.into_iter().next(),
            in_listbox,
            active,
            selected,
        })
    }

    fn expect_active_with_selection(
        &mut self,
        step: &str,
        active: usize,
    ) -> Result<(), PatternError> {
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
        let selected: Vec<&str> = self
            .expected_selected
            .iter()
            .map(|&i| self.name(i))
            .collect();
        self.check(
            &format!("{step}: selected options"),
            selected,
            seen.selected.iter().map(String::as_str).collect(),
        )
    }

    fn focused_on(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let seen = self.observe(step)?;
        self.check(step, Some(key), seen.focused.as_deref())
    }

    fn go(&mut self, step: &str, key: Key, to: usize) -> Result<(), PatternError> {
        self.press(key, false);
        if self.p.follows_focus {
            self.expected_selected = Some(to);
        }
        self.expect_active_with_selection(step, to)
    }

    fn name(&self, i: usize) -> &'a str {
        let p: &'a SingleListboxPattern = self.p;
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

    fn structure(&mut self) -> Result<(), PatternError> {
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
        self.expected_selected = options
            .iter()
            .position(|(o, _)| states(o).contains(&"selected"));
        Ok(())
    }

    fn tab_stop(&mut self) -> Result<(), PatternError> {
        let (before, after) = (self.p.before_key.clone(), self.p.after_key.clone());
        let entry = self.expected_selected.unwrap_or(self.enabled()[0]);
        let focus = before.clone();
        self.rt.update(move |_, tx| tx.focus(focus, true));
        self.rt.frame(FRAME);
        self.focused_on("focus starts on the sentinel before", &before)?;
        self.press(Key::Tab, false);
        self.expect_active_with_selection(
            "Tab enters on the selected option, else the first enabled one",
            entry,
        )?;
        self.press(Key::Tab, false);
        self.focused_on("a second Tab leaves the listbox: one Tab stop", &after)?;
        self.press(Key::Tab, true);
        self.expect_active_with_selection("Shift+Tab re-enters on the same option", entry)?;
        self.press(Key::Tab, true);
        self.focused_on(
            "a second Shift+Tab leaves the listbox: one Tab stop",
            &before,
        )?;
        self.press(Key::Tab, false);
        self.expect_active_with_selection("Tab enters again", entry)
    }

    fn navigation(&mut self) -> Result<(), PatternError> {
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

    fn paging(&mut self) -> Result<(), PatternError> {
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

    fn typeahead(&mut self) -> Result<(), PatternError> {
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

    fn selection(&mut self) -> Result<(), PatternError> {
        let first = self.enabled()[0];
        let next = self.beside(first, true);
        self.go("Home", Key::Home, first)?;
        self.press(Key::Text(" ".into()), false);
        self.expected_selected = Some(first);
        self.expect_active_with_selection("Space selects the active option", first)?;
        self.go("Down", Key::Down, next)?;
        self.press(Key::Enter, false);
        self.expected_selected = Some(next);
        self.expect_active_with_selection(
            "Enter selects the active option, replacing the selection",
            next,
        )?;
        self.press(Key::Tab, false);
        self.focused_on("Tab leaves", &self.p.after_key.clone())?;
        self.press(Key::Tab, true);
        self.expect_active_with_selection("Shift+Tab returns to the selected option", next)
    }
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// A node's bounds, `[x, y, width, height]` in window points: zeros for what it doesn't give.
fn bounds(node: &Value) -> [f32; 4] {
    let mut bounds = [0.0; 4];
    let reported = node["bounds"].as_array().into_iter().flatten();
    for (side, value) in bounds.iter_mut().zip(reported) {
        *side = value.as_f64().unwrap_or_default() as f32;
    }
    bounds
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

/// The keys a node's `controls` or `owns` names. Rune leaves out a key whose element isn't
/// there.
fn named(node: &Value, relation: &str) -> Vec<String> {
    node[relation]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_str().map(str::to_owned))
        .collect()
}

fn all(root: &Value, pred: impl Fn(&Value) -> bool + Copy) -> Vec<&Value> {
    with_parents(root, pred)
        .into_iter()
        .map(|(n, _)| n)
        .collect()
}

fn with_parents(
    root: &Value,
    pred: impl Fn(&Value) -> bool + Copy,
) -> Vec<(&Value, Option<&Value>)> {
    fn walk<'t>(
        n: &'t Value,
        parent: Option<&'t Value>,
        pred: impl Fn(&Value) -> bool + Copy,
        out: &mut Vec<(&'t Value, Option<&'t Value>)>,
    ) {
        if pred(n) {
            out.push((n, parent));
        }
        for child in n["children"].as_array().into_iter().flatten() {
            walk(child, Some(n), pred, out);
        }
    }
    let mut out = Vec::new();
    walk(root, None, pred, &mut out);
    out
}
