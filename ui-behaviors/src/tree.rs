//! Tree: an outline of rows that expand and collapse, with vercel's keys, selection and lazy
//! children.
//!
//! The app owns the hierarchy and reaches the tree through [`Outline`]; the tree stores keys
//! only: the expanded branches, the selection, the active row and in-flight loads. Every call
//! takes the outline as it is now and walks the visible rows once ([`Rows`], O(visible rows)),
//! so the app can change its data between calls with no notification.
//!
//! The arrows, Home and End move over visible rows, disabled ones included, clamped at the
//! ends. Right and Left (swapped right to left) open, enter, close and leave branches, with
//! Alt deeply; `*` opens a row's sibling branches. Enter presses, Space toggles the
//! selection, Ctrl or ⌘+A selects all or none, and printable text runs typeahead over visible
//! rows. The Page keys and every other key pass through.
//!
//! Three choices differ from vercel. Shift+Home and Shift+End extend a multiple selection with
//! or without Ctrl or ⌘ (vercel needs one): Shift means "extend" on every key, as in the
//! listbox and in native outlines. Assistive technology's press on a branch only opens or
//! closes it, since Rune runs Click, Expand and Collapse through one handler: a reader
//! activates a branch with Enter on the focused tree. And the primary modifier with Up or Down
//! passes, where vercel moves: on macOS ⌘↓ and ⌘↑ are the app's, as Finder opens an item with
//! ⌘↓ and goes to its parent with ⌘↑.
//!
//! [`Tree::with_checkboxes`] ports vercel's tri-state checkboxes (`tree-checked.ts`). A branch
//! reads checked when every leaf under it is checked, mixed when some are, and unchecked when
//! none is. Space or a press on the checkbox checks a row and every leaf under it. A view
//! reads [`Row::checked`], and assistive technology reads it as `checked` on the row. Five
//! choices differ from vercel:
//!
//! - Only vercel's default `"leaf"` strategy is ported, so [`Tree::checked`] lists the checked
//!   leaves. The `"trunk"`, `"branch"` and `"independent"` strategies aren't.
//! - Rows derive their checkboxes on each call from the checked keys and their ancestors, in
//!   O(visible rows + checked keys × depth). Vercel derives every node's state in one pass
//!   over the whole tree when the value changes.
//! - A press rewrites the checked keys under the outermost checked ancestor of the row it
//!   toggles, so a checked branch there is replaced by its leaves. Vercel rewrites the whole
//!   value to leaves on every press. They differ when the app later drops a checked branch's
//!   children: here that branch stays checked unless a press under it ran first.
//! - A checked key the outline doesn't hold stays checked until a write drops it, as in
//!   [`Selection`]. Vercel drops it at the next press.
//! - Alt+Space passes, as it does with selection. Vercel checks the row.

mod checks;
mod loads;
mod outline;
mod rows;

pub use loads::{Accepted, LoadId, LoadRequest, Loaded};
pub use outline::{Kind, Outline, OutlineError, audit};
pub use rows::{Disclosure, Row, Rows};

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

use loads::{Landed, Loads, Open};
use rows::Visible;

use crate::nav::Policy;
use crate::typeahead::{Typeahead, find};
use crate::{
    ActivationSelection, Edge, KeyName, KeyPress, LayoutDirection, Mods, NavigationSelection,
    Ordered, Orientation, RangeMode, Selection, Step, TypeaheadPolicy,
};

const CYCLE_STOP_DEPTH: usize = u16::MAX as usize;

const NAV: Policy = Policy::roving(Edge::Clamp);

/// Who pressed a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PressedBy {
    /// With the modifiers held. Multiple: Shift extends from the anchor, anything else
    /// toggles. Otherwise the primary modifier toggles (single: deselects the selected row),
    /// and a plain press selects. The primary modifier is ⌘ on macOS, where Control-click is
    /// the context menu's gesture, and Control elsewhere.
    Pointer(Mods),
    /// Click, Expand or Collapse. On a branch it opens or closes it and nothing else; on a leaf
    /// it selects it as a plain press would and runs the action.
    Assistive,
}

/// An input that isn't a key: a press, or the app.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Input<K> {
    /// A press on a row. A pointer press makes it active and focuses the tree, a disabled row
    /// too, then selects an enabled one by its gesture, toggles a branch when expand-on-press is
    /// on, and runs the action. See [`PressedBy::Assistive`] for the other kind.
    Press {
        /// The row pressed.
        key: K,
        /// Who pressed it, and how.
        by: PressedBy,
    },
    /// A press on a row's disclosure indicator: the row becomes active and the tree focused; an
    /// enabled branch toggles, deeply with `deep` (Alt). No selection, no action.
    Disclose {
        /// The row whose indicator was pressed.
        key: K,
        /// Alt was held: the enabled branches below it open or close with it.
        deep: bool,
    },
    /// The app expands an enabled branch, hidden or not, loading it if it is unloaded.
    Expand(K),
    /// The app collapses an enabled branch, revoking its load.
    Collapse(K),
    /// The app reveals a row: expands its ancestors, makes it active, focuses the tree and
    /// scrolls to it. Refused, with nothing changed, when a collapsed ancestor is disabled.
    /// Running it twice converges.
    Reveal(K),
    /// The app replaces the selection with these keys: none, one, or (in multiple mode) any
    /// number. Unreachable or disabled keys are ignored; single mode keeps at most the first
    /// reachable enabled key; none mode changes nothing. Moves no focus, changes no expansion
    /// and runs no action.
    SetSelection(Vec<K>),
    /// A press on a row's checkbox ([`Tree::with_checkboxes`]). The row becomes active and the
    /// tree focused, and an enabled row checks or unchecks as Space does. It selects nothing
    /// and runs no action. It passes in a tree without checkboxes.
    Check(K),
    /// The app replaces the checked keys with these, as given. A key with children stands for
    /// every leaf under it, and a key the outline doesn't hold reads nothing until the app adds
    /// it. It moves no focus and runs no action. It passes in a tree without checkboxes.
    SetChecked(Vec<K>),
    /// A load [`Tree::accepts`] took ended, its children installed (or not).
    Finish {
        /// The load [`Tree::accepts`] took.
        load: Accepted<K>,
        /// Whether the app listed the children ([`Loaded::Ok`]) or the load failed.
        result: Loaded,
    },
}

/// Why [`Tree::accepts`] refused a finished load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a current load: a duplicate, or one an explicit collapse revoked. Nothing changed.
    Stale,
    /// Its branch is gone or disabled now. The load is revoked, so the row no longer reads busy
    /// and the next expand of an enabled branch loads again.
    Revoked,
}

/// Which parts of the tree an input changed. Read the new values from [`Tree::rows`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The active row or its stored place changed.
    pub active: bool,
    /// The selection changed.
    pub selection: bool,
    /// A branch expanded or collapsed.
    pub expanded: bool,
    /// A load started, ended or was revoked.
    pub loading: bool,
    /// The typeahead query changed, or when it expires ([`Tree::next_wake`]).
    pub typeahead: bool,
    /// The checked keys changed ([`Tree::with_checkboxes`]).
    pub checked: bool,
}

impl Changes {
    /// Whether anything changed.
    pub fn any(self) -> bool {
        self.active
            || self.selection
            || self.expanded
            || self.loading
            || self.typeahead
            || self.checked
    }
}

/// Words for assistive technology, as data: the host words them in the user's language.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Announce<K> {
    /// Multiple mode: the selection now holds this many rows, hidden ones included.
    SelectedCount(usize),
    /// The active row opened or closed. A platform whose accessibility API carries no expanded
    /// state (macOS, at this AccessKit) needs this said; elsewhere a host drops it.
    Expanded(K),
    /// The active row closed: [`Announce::Expanded`]'s counterpart, for the same platforms.
    Collapsed(K),
    /// An expand started loading this branch: "Loading".
    Loading(K),
    /// This branch's load failed: "Couldn't load {label}".
    LoadFailed(K),
}

/// What one input did. Carry out `focus`, `reveal` and `announce`, then hand `loads` to the
/// loader and `action` to the app.
#[must_use = "carry out the outcome and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The input was the tree's: consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
    /// What the input changed, to read back from [`Tree::rows`].
    pub changes: Changes,
    /// Move real focus to the tree, without the ring: a pointer press or a reveal.
    pub focus: bool,
    /// Scroll this row into view: the active row moved, or the app revealed it.
    pub reveal: Option<K>,
    /// What to say to assistive technology, in order.
    pub announce: Vec<Announce<K>>,
    /// List each branch's children, then answer through [`Tree::accepts`] and
    /// [`Input::Finish`].
    pub loads: Vec<LoadRequest<K>>,
    /// Enter or a press activated this enabled row: the app's action (open the file).
    pub action: Option<K>,
}

impl<K> Outcome<K> {
    fn unhandled() -> Self {
        Outcome {
            handled: false,
            changes: Changes::default(),
            focus: false,
            reveal: None,
            announce: Vec::new(),
            loads: Vec::new(),
            action: None,
        }
    }
}

/// A tree's behavior state. It stores keys, never rows or items: every method takes the
/// outline as it is now.
///
/// Its one Tab stop enters on the first selected visible row, else the first row: the host
/// calls [`Tree::focus_left`] whenever focus is elsewhere, which forgets the active row, and
/// [`Tree::settle`] whenever it is inside, which stores it.
///
/// When the active row stops showing, it moves to its outermost collapsed ancestor; when the
/// app removed it, to its nearest remembered ancestor that remains (shown the same way); when
/// none remains, to the first row.
#[derive(Clone, Debug)]
pub struct Tree<K> {
    active: Option<Active<K>>,
    selection: Selection<K>,
    expanded: HashSet<K>,
    loads: Loads<K>,
    typeahead: Option<Typeahead>,
    expand_on_press: bool,
    checks: Option<Selection<K>>,
}

/// The active row as last stored. `ancestors`, outermost first, is its live parent chain at the
/// last store: where it sat, for recovery after the app removes it. `top_hint` is where a
/// top-level row sat among the top-level rows, looked at first.
#[derive(Clone, Debug, PartialEq)]
struct Active<K> {
    key: K,
    ancestors: Vec<K>,
    top_hint: usize,
}

impl<K: Clone + Eq + Hash> Active<K> {
    fn at(rows: &Rows<K>, at: usize) -> Self {
        let row = rows.get(at).expect("a visible row");
        Active {
            key: row.key().clone(),
            ancestors: rows.ancestors(at),
            top_hint: if row.parent().is_none() {
                row.position() - 1
            } else {
                0
            },
        }
    }
}

impl<K: Clone + Eq + Hash + Debug> Default for Tree<K> {
    /// Single selection, manual activation, expand on press.
    fn default() -> Self {
        Tree::single(false)
    }
}

impl<K: Clone + Eq + Hash + Debug> Tree<K> {
    fn new(selection: Selection<K>) -> Self {
        Tree {
            active: None,
            selection,
            expanded: HashSet::new(),
            loads: Loads::default(),
            typeahead: Typeahead::new(TypeaheadPolicy::default()),
            expand_on_press: true,
            checks: None,
        }
    }

    /// No selection: a tree of actions and folders.
    pub fn none() -> Self {
        Tree::new(Selection::none())
    }

    /// At most one selected row. With `follows_focus` (automatic activation), every key move
    /// selects the enabled row it lands on; without it (manual, vercel's default), Space,
    /// Enter and a press select.
    pub fn single(follows_focus: bool) -> Self {
        Tree::new(Selection::single(follows_focus))
    }

    /// Any number of selected rows: a plain press and Space toggle one, Shift extends from the
    /// anchor keeping the rest, Ctrl or ⌘+A selects all visible rows or none. Never automatic.
    pub fn multiple() -> Self {
        Tree::new(Selection::multi(false))
    }

    /// Whether Enter and a press toggle a branch, after selecting it. Default on. The
    /// disclosure indicator, Right and Left, and assistive technology toggle either way.
    pub fn with_expand_on_press(mut self, on: bool) -> Self {
        self.expand_on_press = on;
        self
    }

    /// Changes whether Enter and a press toggle a branch, after selecting it.
    pub fn set_expand_on_press(&mut self, on: bool) {
        self.expand_on_press = on;
    }

    /// The branches expanded at first. Keys the outline doesn't hold are kept and open their
    /// branch if the app adds it.
    pub fn with_expanded(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.expanded.extend(keys);
        self
    }

    /// Gives every row a tri-state checkbox, apart from the selection, with `checked` checked
    /// at first. A key with children stands for every leaf under it, and keys the outline
    /// doesn't hold are kept, as [`Tree::with_expanded`] keeps them.
    ///
    /// Space and a press on the checkbox ([`Input::Check`]) check a row and every leaf under
    /// it, hidden ones included, or uncheck them when every leaf it can change is checked. A
    /// disabled row keeps its state, and so does every node under it. A row with no children
    /// listed checks as a leaf, so a branch checked before its children load stands for them
    /// once they do. Space then never selects. Enter and a press on the row select as before.
    /// Pair it with [`Tree::none`] unless a row is both checked and selected.
    pub fn with_checkboxes(mut self, checked: impl IntoIterator<Item = K>) -> Self {
        let mut checks = Selection::multi(false);
        checks.replace_validated(checked);
        self.checks = Some(checks);
        self
    }

    /// How printable text searches the visible rows: [`TypeaheadPolicy::Off`] passes it on. A
    /// one-second prefix search by default.
    pub fn with_typeahead(mut self, policy: TypeaheadPolicy) -> Self {
        self.typeahead = Typeahead::new(policy);
        self
    }

    /// Changes how printable text searches the visible rows, clearing any live query.
    pub fn set_typeahead(&mut self, policy: TypeaheadPolicy) {
        self.typeahead = Typeahead::new(policy);
    }

    /// Whether rows read as selected or unselected; `false` for [`Tree::none`].
    pub fn selects(&self) -> bool {
        self.selection.selects()
    }

    /// Whether any number of rows can be selected ([`Tree::multiple`]).
    pub fn is_multiple(&self) -> bool {
        self.selection.is_multi()
    }

    /// Whether rows carry checkboxes ([`Tree::with_checkboxes`]).
    pub fn has_checkboxes(&self) -> bool {
        self.checks.is_some()
    }

    /// The visible rows and the active row, for a view: call once per view and read every row
    /// from it. O(visible rows). Checkboxes add O(checked keys × depth), since a row's checkbox
    /// reads the checked keys and their ancestors and never the leaves of an unchecked branch.
    pub fn rows<O: Outline<Key = K> + ?Sized>(&self, outline: &O) -> Rows<K> {
        let rows = rows::walk(
            outline,
            &self.expanded,
            |key| self.loads.state(key),
            |key| self.selection.stored_contains(key),
        );
        let rows = match &self.checks {
            Some(checked) => {
                let mut coverage = checks::VisibleCoverage::new(outline, checked);
                rows.with_checks(|key, parent_row| coverage.row(key, parent_row))
            }
            None => rows,
        };
        let active = self.resolve(outline, &rows);
        rows.with_active(active)
    }

    /// Every checked leaf the outline lists, hidden and disabled ones included, in outline
    /// order. A row with no children listed is a leaf. Empty without checkboxes. O(rows in the
    /// outline), for the app's reads and not for a view.
    pub fn checked<O: Outline<Key = K> + ?Sized>(&self, outline: &O) -> Vec<K> {
        self.checks
            .as_ref()
            .map_or_else(Vec::new, |checked| checks::checked_leaves(outline, checked))
    }

    /// Every selected row the outline holds and enables, hidden ones included, in outline
    /// order. O(rows in the outline): for the app's reads, not for a view.
    pub fn selected<O: Outline<Key = K> + ?Sized>(&self, outline: &O) -> Vec<K> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut stack = vec![outline.children(None).iter()];
        while let Some(level) = stack.last_mut() {
            let Some(key) = level.next() else {
                stack.pop();
                continue;
            };
            if !seen.insert(key) {
                continue;
            }
            if self.selection.stored_contains(key) && !outline.disabled(key) {
                out.push(key.clone());
            }
            stack.push(outline.children(Some(key)).iter());
        }
        out
    }

    /// Whether the tree holds `key` expanded. A view reads [`Row::disclosure`] instead, which
    /// also knows loading and unloaded branches.
    pub fn is_expanded(&self, key: &K) -> bool {
        self.expanded.contains(key)
    }

    /// The live typeahead query at `now`, `""` when idle or expired.
    pub fn query(&self, now: f64) -> &str {
        self.typeahead.as_ref().map_or("", |t| t.query(now))
    }

    /// When the typeahead query expires; a host that shows it wakes then and calls
    /// [`Tree::tick`].
    pub fn next_wake(&self) -> Option<f64> {
        self.typeahead.as_ref().and_then(Typeahead::expires)
    }

    /// One key press, on the tree's active row, in a window laid out in `dir`.
    ///
    /// | Key | Does |
    /// |---|---|
    /// | Up, Down, Home, End | Move over visible rows, disabled ones included, clamped. Single automatic: select the enabled row landed on, unless Shift is held. Multiple: Shift extends from the anchor, Home and End with or without the primary modifier. |
    /// | Right (Left right to left) | Collapsed branch: expand, or load. Loading branch: step in when it lands. Expanded branch: first child. Leaf, or a disabled collapsed branch: passes. Alt: expand deeply, loading what needs it. |
    /// | Left (Right right to left) | Expanded branch: collapse. Otherwise: the parent; at the top level, passes. Alt on a branch: collapse deeply. |
    /// | `*`, with any modifiers the tree receives (logo chords are the OS's) | Expand every loaded, enabled sibling branch of the active row, itself included. Focus stays. Always consumed. |
    /// | Enter | Press the active row: select it (multiple: toggle; Shift extends), toggle a branch when expand-on-press is on, run the action. |
    /// | Space, Ctrl or ⌘+Space | Typeahead while a query is live; else, with checkboxes, check or uncheck the active row and every leaf under it; else toggle the active row's selection (single: deselects it when selected); Shift extends in multiple mode. Passes in none mode without checkboxes. |
    /// | Ctrl or ⌘+A | Multiple: select every visible enabled row, or none when all are. |
    /// | Printable text | Typeahead over visible rows' labels, disabled ones included, with the one-second pause. |
    /// | Tab | Passes, and forgets the active row: focus is leaving. |
    ///
    /// Repeats of Enter, Space and Ctrl or ⌘+A are consumed and do nothing. On macOS, Control
    /// counts as the primary modifier for A and Space only: with the other keys it is the
    /// system's, so ⌃⇧End passes where ⌘⇧End extends.
    pub fn on_key<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let live = !self.query(press.now).is_empty();
        let modes = Modes {
            multi: self.is_multiple(),
            selects: self.selects(),
            checks: self.has_checkboxes(),
        };
        match keymap(press, modes, live, dir) {
            Keyed::Pass => Outcome::unhandled(),
            Keyed::Leave => {
                let mut out = Outcome::unhandled();
                out.changes.active = self.focus_left();
                out
            }
            keyed => {
                self.settle(outline);
                self.run(outline, |tree, view| {
                    tree.act_on_key(view, keyed, press.now)
                })
            }
        }
    }

    /// One input that isn't a key.
    pub fn apply<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        input: Input<K>,
    ) -> Outcome<K> {
        self.run(outline, |tree, view| tree.act_on_input(view, input))
    }

    /// Whether a finished load is still wanted: it is the branch's current load, and the
    /// outline still holds the branch, enabled. Install its children only on `Ok`, then answer
    /// with [`Input::Finish`]. A stale, duplicate or revoked load's result, and a removed or
    /// disabled branch's, is refused and must change nothing in the app's data.
    pub fn accepts<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        id: LoadId,
    ) -> Result<Accepted<K>, Refused> {
        let key = self.loads.key_of(id).ok_or(Refused::Stale)?.clone();
        if reachable_from_top(outline, &key) && !outline.disabled(&key) {
            Ok(Accepted { id, key })
        } else {
            self.loads.revoke(&key);
            Err(Refused::Revoked)
        }
    }

    /// Focus is elsewhere: forget the active row and a pending step into a loading branch, so
    /// the next entry lands on the first selected visible row, else the first row. O(1) and
    /// idempotent: a host calls it every frame focus is outside the tree. Whether anything
    /// changed.
    pub fn focus_left(&mut self) -> bool {
        self.store(None)
    }

    /// Focus is in the tree: a host calls it every frame. With no active row stored, focus just
    /// came in: stores the row Tab enters on, walking the visible rows once. Otherwise stores
    /// where the active row shows now, by the recovery order on [`Tree`], with its ancestry
    /// refreshed from the outline: a row the app's data hid or removed (no input of the
    /// tree's) stays recovered, and a branch that shows it again doesn't pull it back.
    /// Iterative and O(depth). A top-level row is found where it last sat in the top level,
    /// without a scan unless the top level moved; a removed row costs one pass over the top
    /// level. Whether the stored row changed: a second call changes nothing.
    pub fn settle<O: Outline<Key = K> + ?Sized>(&mut self, outline: &O) -> bool {
        if self.active.is_some() {
            return self.recover(outline);
        }
        let rows = self.rows(outline);
        let entry = rows.active().map(|at| Active::at(&rows, at));
        self.store(entry)
    }

    /// The clock reached `now`: clears an expired typeahead query. O(1), idempotent.
    pub fn tick(&mut self, now: f64) -> bool {
        self.typeahead.as_mut().is_some_and(|t| t.tick(now))
    }

    fn view<'o, O: Outline<Key = K> + ?Sized>(&self, outline: &'o O) -> Visible<'o, O> {
        Visible {
            outline,
            rows: self.rows(outline),
        }
    }

    fn open_now<O: Outline<Key = K> + ?Sized>(&self, outline: &O, key: &K) -> bool {
        self.expanded.contains(key) && outline.kind(key) == Kind::Branch
    }

    /// Where `active` shows now, by the recovery order on [`Tree`]. `None` for an empty outline.
    fn shown_as<O: Outline<Key = K> + ?Sized>(
        &self,
        outline: &O,
        active: &Active<K>,
    ) -> Option<Active<K>> {
        let (key, chain, top_hint) = match placed(outline, &active.key, active.top_hint) {
            Some((chain, hint)) => (active.key.clone(), chain, hint),
            None => {
                let mut top: Option<HashSet<&K>> = None;
                let remaining = active.ancestors.iter().rev().find(|a| {
                    outline.parent(a).is_some()
                        || top
                            .get_or_insert_with(|| outline.children(None).iter().collect())
                            .contains(a)
                });
                let Some((key, (chain, hint))) =
                    remaining.and_then(|a| Some((a.clone(), placed(outline, a, 0)?)))
                else {
                    return outline.children(None).first().map(|first| Active {
                        key: first.clone(),
                        ancestors: Vec::new(),
                        top_hint: 0,
                    });
                };
                (key, chain, hint)
            }
        };
        Some(
            match chain.iter().position(|a| !self.open_now(outline, a)) {
                Some(0) => Active {
                    top_hint: placed(outline, &chain[0], 0).map_or(0, |(_, hint)| hint),
                    key: chain.into_iter().next().expect("a closed ancestor"),
                    ancestors: Vec::new(),
                },
                Some(closed) => Active {
                    key: chain[closed].clone(),
                    ancestors: chain[..closed].to_vec(),
                    top_hint: 0,
                },
                None => Active {
                    key,
                    ancestors: chain,
                    top_hint,
                },
            },
        )
    }

    fn resolve<O: Outline<Key = K> + ?Sized>(&self, outline: &O, rows: &Rows<K>) -> Option<usize> {
        let Some(active) = &self.active else {
            return rows.tab_entry();
        };
        self.shown_as(outline, active)
            .and_then(|shown| rows.index_of(&shown.key))
            .or((!rows.is_empty()).then_some(0))
    }

    fn recover<O: Outline<Key = K> + ?Sized>(&mut self, outline: &O) -> bool {
        let Some(active) = &self.active else {
            return false;
        };
        let shown = self.shown_as(outline, active);
        self.store(shown)
    }

    /// The one writer of the active row. Another row drops a pending step into a loading
    /// branch: focus moved, so the load landing must not pull it back.
    fn store(&mut self, active: Option<Active<K>>) -> bool {
        if self.active == active {
            return false;
        }
        if self.active.as_ref().map(|a| &a.key) != active.as_ref().map(|a| &a.key) {
            self.loads.forget_step_into();
        }
        self.active = active;
        true
    }

    fn run<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        act: impl FnOnce(&mut Self, &Visible<'_, O>) -> Acted<K>,
    ) -> Outcome<K> {
        self.recover(outline);
        let before = self.view(outline);
        let stored = self.active.clone();
        let typed = self.typeahead.clone();
        let mut acted = act(self, &before);
        let after = if acted.rows_changed() {
            self.view(outline)
        } else {
            let active = self.resolve(outline, &before.rows);
            Visible {
                outline,
                rows: before.rows.clone().with_active(active),
            }
        };
        if let Some(key) = &acted.activate
            && let Some(at) = after.rows.index_of(key)
        {
            let from = after.rows.active().unwrap_or(at);
            self.make_active(&after, at);
            if acted.follow {
                acted.selection |= self.follow(&after, from, at);
            }
        }
        self.recover(outline);
        let after_active = self.resolve(outline, &after.rows);
        let key_at = |view: &Visible<'_, O>, i: Option<usize>| {
            i.and_then(|i| view.rows.get(i))
                .map(|row| row.key().clone())
        };
        let (was, now) = (
            key_at(&before, before.rows.active()),
            key_at(&after, after_active),
        );
        let mut announce = acted.said;
        if let (Some(key), Some(i)) = (&now, after_active)
            && self.active.is_some()
        {
            let turned = before
                .rows
                .index_of(key)
                .map(|b| before.row(b).disclosure());
            match (
                turned.and_then(Disclosure::expanded),
                after.row(i).disclosure(),
            ) {
                (Some(false), Disclosure::Expanded) => {
                    announce.push(Announce::Expanded(key.clone()))
                }
                (Some(true), d) if d != Disclosure::Expanded => {
                    announce.push(Announce::Collapsed(key.clone()))
                }
                _ => {}
            }
        }
        if acted.selection
            && let Some(count) = self.count(&after)
        {
            announce.push(Announce::SelectedCount(count));
        }
        let changes = Changes {
            active: stored != self.active || was != now,
            selection: acted.selection,
            expanded: acted.expanded,
            loading: acted.loading,
            typeahead: typed != self.typeahead,
            checked: acted.checked,
        };
        Outcome {
            handled: acted.handled,
            changes,
            focus: acted.focus,
            reveal: if (was != now && self.active.is_some()) || acted.reveal {
                now
            } else {
                None
            },
            announce,
            loads: acted.loads,
            action: acted.action,
        }
    }

    fn count<O: Outline<Key = K> + ?Sized>(&self, view: &Visible<'_, O>) -> Option<usize> {
        if !self.is_multiple() {
            return None;
        }
        let rows = &view.rows;
        let outline = view.outline;
        let mut under_visible: HashMap<K, bool> = HashMap::new();
        let mut total = 0;
        for key in self.selection.stored_keys() {
            if let Some(i) = rows.index_of(key) {
                if rows.get(i).is_some_and(|row| !row.disabled()) {
                    total += 1;
                }
                continue;
            }
            let mut path = Vec::new();
            let mut visiting = HashSet::new();
            let mut cur = outline.parent(key);
            let reachable = loop {
                let Some(p) = cur else {
                    break false;
                };
                if rows.index_of(&p).is_some() {
                    break true;
                }
                if let Some(&known) = under_visible.get(&p) {
                    break known;
                }
                if !visiting.insert(p.clone()) {
                    break false;
                }
                cur = outline.parent(&p);
                path.push(p);
            };
            for p in path {
                under_visible.insert(p, reachable);
            }
            if reachable && !outline.disabled(key) {
                total += 1;
            }
        }
        Some(total)
    }

    fn make_active<O: Outline<Key = K> + ?Sized>(&mut self, view: &Visible<'_, O>, at: usize) {
        self.store(Some(Active::at(&view.rows, at)));
    }

    fn follow<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        at: usize,
        to: usize,
    ) -> bool {
        self.selection.navigate_at(
            &Ordered::new(view),
            Some(at),
            to,
            NavigationSelection::Policy,
        )
    }

    fn act_on_key<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        keyed: Keyed<'_>,
        now: f64,
    ) -> Acted<K> {
        let mut acted = Acted::handled();
        let Some(at) = view.rows.active() else {
            return acted;
        };
        let row = view.row(at);
        let (key, disabled, disclosure) = (row.key().clone(), row.disabled(), row.disclosure());
        let outline = view.outline;
        match keyed {
            Keyed::Move { step, shift } => {
                let to = NAV.land(view, Some(at), &step.navigation()).unwrap_or(at);
                if let Some(t) = &mut self.typeahead {
                    t.clear();
                }
                self.make_active(view, to);
                acted.selection = match (shift, self.is_multiple()) {
                    (true, true) => self.selection.navigate_at(
                        &Ordered::new(view),
                        Some(at),
                        to,
                        NavigationSelection::Extend(RangeMode::Add),
                    ),
                    (true, false) => false,
                    (false, _) => self.follow(view, at, to),
                };
            }
            Keyed::Into { deep } => match disclosure {
                Disclosure::Leaf => return Acted::pass(),
                _ if deep => {
                    if !disabled {
                        self.open(outline, &key, Open::Deep, &mut acted);
                    }
                }
                _ if disabled && disclosure != Disclosure::Expanded => return Acted::pass(),
                Disclosure::Collapsed | Disclosure::Failed => {
                    self.open(outline, &key, Open::One, &mut acted)
                }
                Disclosure::Loading => self.loads.want_step_into(&key),
                Disclosure::Expanded => {
                    if let Some(child) = view.rows.first_child(at) {
                        self.make_active(view, child);
                        acted.selection = self.follow(view, at, child);
                    }
                }
            },
            Keyed::OutOf { deep } => {
                let branch = disclosure != Disclosure::Leaf;
                if deep && branch && !disabled {
                    self.close(outline, &key, true, &mut acted);
                } else if disclosure == Disclosure::Expanded && !disabled {
                    self.close(outline, &key, false, &mut acted);
                } else if let Some(parent) = row.parent() {
                    self.make_active(view, parent);
                    acted.selection = self.follow(view, at, parent);
                } else {
                    return Acted::pass();
                }
            }
            Keyed::ExpandSiblings => {
                let parent = outline.parent(&key);
                for sibling in outline.children(parent.as_ref()) {
                    if !outline.disabled(sibling)
                        && outline.kind(sibling) == Kind::Branch
                        && self.expanded.insert(sibling.clone())
                    {
                        acted.expanded = true;
                    }
                }
            }
            Keyed::ToggleAll => {
                acted.selection = self.selection.toggle_all(view, RangeMode::Replace)
            }
            Keyed::Press { extend } => {
                if !disabled {
                    let gesture = match (self.is_multiple(), extend) {
                        (true, true) => Gesture::Extend,
                        (true, false) => Gesture::Toggle,
                        (false, _) => Gesture::Choose,
                    };
                    self.press(view, at, at, gesture, self.expand_on_press, &mut acted);
                }
            }
            Keyed::Toggle { extend } => {
                if !disabled {
                    let gesture = if extend {
                        Gesture::Extend
                    } else {
                        Gesture::Toggle
                    };
                    acted.selection = self.select(view, at, at, gesture);
                }
            }
            Keyed::Check => acted.checked = self.check(outline, &key),
            Keyed::Type(text) => {
                let Some(typeahead) = &mut self.typeahead else {
                    return Acted::pass();
                };
                let query = typeahead.push(text, now).to_owned();
                let Some(to) = find(view, &query, Some(at), NAV.disabled) else {
                    return Acted::pass();
                };
                self.make_active(view, to);
                acted.selection = self.follow(view, at, to);
            }
            Keyed::Consume => {}
            Keyed::Pass | Keyed::Leave => return Acted::pass(),
        }
        acted
    }

    fn act_on_input<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        input: Input<K>,
    ) -> Acted<K> {
        let outline = view.outline;
        let mut acted = Acted::handled();
        match input {
            Input::Press { key, by } => {
                let Some(at) = view.rows.index_of(&key) else {
                    return Acted::pass();
                };
                let row = view.row(at);
                let (disabled, branch) = (row.disabled(), row.disclosure() != Disclosure::Leaf);
                let from = view.rows.active().unwrap_or(at);
                match by {
                    PressedBy::Pointer(mods) => {
                        self.make_active(view, at);
                        acted.focus = true;
                        acted.reveal = true;
                        if !disabled {
                            let gesture = match (self.is_multiple(), mods.shift, mods.primary) {
                                (true, true, _) => Gesture::Extend,
                                (true, false, _) | (false, _, true) => Gesture::Toggle,
                                (false, _, false) => Gesture::Choose,
                            };
                            self.press(view, from, at, gesture, self.expand_on_press, &mut acted);
                        }
                    }
                    PressedBy::Assistive if disabled => return Acted::pass(),
                    PressedBy::Assistive => {
                        self.make_active(view, at);
                        if branch {
                            self.toggle(view, at, false, &mut acted);
                        } else {
                            let gesture = if self.is_multiple() {
                                Gesture::Toggle
                            } else {
                                Gesture::Choose
                            };
                            self.press(view, from, at, gesture, false, &mut acted);
                        }
                    }
                }
            }
            Input::Disclose { key, deep } => {
                let Some(at) = view.rows.index_of(&key) else {
                    return Acted::pass();
                };
                self.make_active(view, at);
                acted.focus = true;
                if !view.row(at).disabled() {
                    self.toggle(view, at, deep, &mut acted);
                }
            }
            Input::Expand(key) => self.open(outline, &key, Open::One, &mut acted),
            Input::Collapse(key) => self.close(outline, &key, false, &mut acted),
            Input::Reveal(key) => {
                if !reachable_from_top(outline, &key) {
                    return Acted::pass();
                }
                let chain = ancestors(outline, &key);
                let closed: Vec<&K> = chain
                    .iter()
                    .filter(|a| !self.open_now(outline, a))
                    .collect();
                if closed
                    .iter()
                    .any(|a| outline.disabled(a) || outline.kind(a) != Kind::Branch)
                {
                    return Acted::pass();
                }
                for a in closed {
                    acted.expanded |= self.expanded.insert(a.clone());
                }
                acted.activate = Some(key);
                acted.focus = true;
                acted.reveal = true;
            }
            Input::SetSelection(keys) => {
                let mut top: Option<HashSet<&K>> = None;
                let mut by_parent = HashMap::new();
                let mut verified = HashMap::new();
                acted.selection = self
                    .selection
                    .replace_validated(keys.into_iter().filter(|k| {
                        let top =
                            top.get_or_insert_with(|| outline.children(None).iter().collect());
                        listed_from_top(outline, top, &mut by_parent, &mut verified, k)
                    }));
            }
            Input::Check(key) => {
                let Some(at) = view.rows.index_of(&key).filter(|_| self.has_checkboxes()) else {
                    return Acted::pass();
                };
                self.make_active(view, at);
                acted.focus = true;
                acted.checked = self.check(outline, &key);
            }
            Input::SetChecked(keys) => {
                let Some(checked) = &mut self.checks else {
                    return Acted::pass();
                };
                acted.checked = checked.replace_validated(keys);
            }
            Input::Finish { load, result } => {
                let gone = !reachable_from_top(outline, &load.key) || outline.disabled(&load.key);
                let listed = outline.kind(&load.key) == Kind::Branch;
                let failed = result == Loaded::Failed || !listed;
                let Some(Landed {
                    key,
                    open,
                    step_into,
                }) = self.loads.land(load.id, failed && !gone)
                else {
                    return Acted::pass();
                };
                acted.loading = true;
                if gone {
                    return acted;
                }
                if failed {
                    acted.said.push(Announce::LoadFailed(key));
                    return acted;
                }
                acted.expanded |= self.expanded.insert(key.clone());
                if open.deep() {
                    self.open_below(outline, &key, &mut acted);
                }
                let at_branch = self.active.as_ref().is_some_and(|a| a.key == key);
                if step_into
                    && at_branch
                    && let Some(child) = outline.children(Some(&key)).first()
                {
                    acted.activate = Some(child.clone());
                    acted.follow = true;
                }
            }
        }
        acted
    }

    fn check<O: Outline<Key = K> + ?Sized>(&mut self, outline: &O, key: &K) -> bool {
        self.checks
            .as_mut()
            .is_some_and(|checked| checks::toggle(outline, checked, key) == checks::Stored::Changed)
    }

    fn press<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        from: usize,
        at: usize,
        gesture: Gesture,
        toggles: bool,
        acted: &mut Acted<K>,
    ) {
        acted.selection = self.select(view, from, at, gesture);
        if toggles && view.row(at).disclosure() != Disclosure::Leaf {
            self.toggle(view, at, false, acted);
        }
        acted.action = Some(view.row(at).key().clone());
    }

    fn select<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        from: usize,
        at: usize,
        gesture: Gesture,
    ) -> bool {
        let gesture = match gesture {
            Gesture::Choose => ActivationSelection::Replace,
            Gesture::Toggle => return self.selection.toggle_at(view, at),
            Gesture::Extend => ActivationSelection::Extend(RangeMode::Add),
        };
        self.selection
            .activate_at(&Ordered::new(view), Some(from), at, gesture)
    }

    fn toggle<O: Outline<Key = K> + ?Sized>(
        &mut self,
        view: &Visible<'_, O>,
        at: usize,
        deep: bool,
        acted: &mut Acted<K>,
    ) {
        let row = view.row(at);
        let key = row.key().clone();
        if row.disclosure() == Disclosure::Expanded {
            self.close(view.outline, &key, deep, acted);
        } else {
            let how = if deep { Open::Deep } else { Open::One };
            self.open(view.outline, &key, how, acted);
        }
    }

    fn open<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        key: &K,
        how: Open,
        acted: &mut Acted<K>,
    ) {
        if outline.disabled(key) {
            return;
        }
        match outline.kind(key) {
            Kind::Leaf => {}
            Kind::Unloaded => {
                if let Some(request) = self.loads.start(key, how) {
                    acted.loading = true;
                    if how != Open::ByDeepIntent {
                        acted.said.push(Announce::Loading(key.clone()));
                    }
                    acted.loads.push(request);
                }
            }
            Kind::Branch => {
                acted.expanded |= self.expanded.insert(key.clone());
                if how.deep() {
                    self.open_below(outline, key, acted);
                }
            }
        }
    }

    fn open_below<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        key: &K,
        acted: &mut Acted<K>,
    ) {
        let mut stack = vec![outline.children(Some(key)).iter()];
        let mut seen = HashSet::new();
        while let Some(level) = stack.last_mut() {
            let Some(child) = level.next() else {
                stack.pop();
                continue;
            };
            if !seen.insert(child) || outline.disabled(child) {
                continue;
            }
            match outline.kind(child) {
                Kind::Leaf => {}
                Kind::Unloaded if self.loads.failed(child) => {}
                Kind::Unloaded => self.open(outline, child, Open::ByDeepIntent, acted),
                Kind::Branch => {
                    acted.expanded |= self.expanded.insert(child.clone());
                    stack.push(outline.children(Some(child)).iter());
                }
            }
        }
    }

    fn close<O: Outline<Key = K> + ?Sized>(
        &mut self,
        outline: &O,
        key: &K,
        deep: bool,
        acted: &mut Acted<K>,
    ) {
        if outline.disabled(key) {
            return;
        }
        acted.expanded |= self.expanded.remove(key);
        acted.loading |= self.loads.revoke(key);
        if deep {
            let mut stack = vec![outline.children(Some(key)).iter()];
            let mut seen = HashSet::new();
            while let Some(level) = stack.last_mut() {
                let Some(child) = level.next() else {
                    stack.pop();
                    continue;
                };
                if !seen.insert(child) || outline.disabled(child) {
                    continue;
                }
                acted.expanded |= self.expanded.remove(child);
                acted.loading |= self.loads.revoke(child);
                stack.push(outline.children(Some(child)).iter());
            }
        }
        let below: Vec<(K, Open)> = self
            .loads
            .in_flight()
            .filter(|(k, _)| ancestors(outline, k).contains(key))
            .map(|(k, load)| (k.clone(), load.open))
            .collect();
        for (k, open) in below {
            if open == Open::ByDeepIntent {
                acted.loading |= self.loads.revoke(&k);
            } else {
                self.loads.end_deep(&k);
            }
        }
    }
}

fn ancestors<O: Outline + ?Sized>(outline: &O, key: &O::Key) -> Vec<O::Key> {
    let mut chain = Vec::new();
    let mut next = outline.parent(key);
    while let Some(p) = next {
        if chain.len() == CYCLE_STOP_DEPTH {
            break;
        }
        next = outline.parent(&p);
        chain.push(p);
    }
    chain.reverse();
    chain
}

/// `key`'s live ancestors while the outline holds it (it has a parent, or it is listed at the
/// top level), and where a top-level key sits there, looking at `hint` first.
fn placed<O: Outline + ?Sized>(
    outline: &O,
    key: &O::Key,
    hint: usize,
) -> Option<(Vec<O::Key>, usize)> {
    let chain = ancestors(outline, key);
    if !chain.is_empty() {
        return Some((chain, 0));
    }
    let top = outline.children(None);
    let at = if top.get(hint) == Some(key) {
        Some(hint)
    } else {
        top.iter().position(|k| k == key)
    };
    at.map(|at| (chain, at))
}

fn reachable_from_top<O: Outline + ?Sized>(outline: &O, key: &O::Key) -> bool {
    let chain = ancestors(outline, key);
    let top = chain.first().unwrap_or(key);
    chain.len() < CYCLE_STOP_DEPTH && outline.children(None).contains(top)
}

/// Whether `key` is genuinely listed by every ancestor from the top level down and enabled.
/// Memoizes verified ancestors in `verified` so bulk checks stay linear in deep trees and
/// detects cycles without a fixed depth cutoff.
fn listed_from_top<'o, O: Outline + ?Sized>(
    outline: &'o O,
    top: &HashSet<&'o O::Key>,
    by_parent: &mut HashMap<O::Key, HashSet<&'o O::Key>>,
    verified: &mut HashMap<O::Key, bool>,
    key: &O::Key,
) -> bool {
    let ok = if let Some(&known) = verified.get(key) {
        known
    } else {
        let mut path = Vec::new();
        let mut visiting = HashSet::new();
        let mut cur = key.clone();
        let ok = loop {
            if let Some(&known) = verified.get(&cur) {
                break known;
            }
            if !visiting.insert(cur.clone()) {
                break false;
            }
            match outline.parent(&cur) {
                None => {
                    let at_top = top.contains(&cur);
                    path.push(cur);
                    break at_top;
                }
                Some(parent) => {
                    let listed = by_parent
                        .entry(parent.clone())
                        .or_insert_with(|| outline.children(Some(&parent)).iter().collect())
                        .contains(&cur);
                    path.push(cur);
                    if !listed {
                        break false;
                    }
                    cur = parent;
                }
            }
        };
        for node in path {
            verified.insert(node, ok);
        }
        ok
    };
    ok && !outline.disabled(key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Choose,
    Toggle,
    Extend,
}

#[derive(Debug)]
struct Acted<K> {
    handled: bool,
    expanded: bool,
    loading: bool,
    focus: bool,
    reveal: bool,
    activate: Option<K>,
    follow: bool,
    selection: bool,
    checked: bool,
    loads: Vec<LoadRequest<K>>,
    action: Option<K>,
    said: Vec<Announce<K>>,
}

impl<K> Acted<K> {
    fn rows_changed(&self) -> bool {
        self.expanded || self.loading || self.selection || self.checked
    }

    fn handled() -> Self {
        Acted {
            handled: true,
            expanded: false,
            loading: false,
            focus: false,
            reveal: false,
            activate: None,
            follow: false,
            selection: false,
            checked: false,
            loads: Vec::new(),
            action: None,
            said: Vec::new(),
        }
    }

    fn pass() -> Self {
        Acted {
            handled: false,
            ..Acted::handled()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed<'a> {
    Move { step: Step, shift: bool },
    Into { deep: bool },
    OutOf { deep: bool },
    ExpandSiblings,
    ToggleAll,
    Press { extend: bool },
    Toggle { extend: bool },
    Check,
    Type(&'a str),
    Consume,
    Leave,
    Pass,
}

#[derive(Clone, Copy)]
struct Modes {
    multi: bool,
    selects: bool,
    checks: bool,
}

fn keymap<'a>(
    press: &KeyPress<'a>,
    Modes {
        multi,
        selects,
        checks,
    }: Modes,
    query_live: bool,
    dir: LayoutDirection,
) -> Keyed<'a> {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if secondary {
        return Keyed::Pass;
    }
    let once = |keyed| {
        if press.repeat { Keyed::Consume } else { keyed }
    };
    let vertical = Step::from_key(press.key, Orientation::Vertical, dir);
    match press.key {
        KeyName::Text("*") | KeyName::Shortcut('*') => Keyed::ExpandSiblings,
        KeyName::Up | KeyName::Down | KeyName::Home | KeyName::End if !primary && !alt => {
            vertical.map_or(Keyed::Pass, |step| Keyed::Move { step, shift })
        }
        KeyName::Home | KeyName::End if primary && shift && !alt && multi => {
            vertical.map_or(Keyed::Pass, |step| Keyed::Move { step, shift: true })
        }
        KeyName::Left | KeyName::Right if !primary => {
            match Step::from_key(press.key, Orientation::Horizontal, dir) {
                Some(Step::Next) => Keyed::Into { deep: alt },
                Some(_) => Keyed::OutOf { deep: alt },
                None => Keyed::Pass,
            }
        }
        KeyName::Shortcut('a') if primary && !shift && !alt && multi => once(Keyed::ToggleAll),
        KeyName::Enter if !primary && !alt => once(Keyed::Press {
            extend: shift && multi,
        }),
        KeyName::Space if query_live && !primary && !alt => Keyed::Type(" "),
        KeyName::Space if checks && !alt => once(Keyed::Check),
        KeyName::Space if selects && !alt => once(Keyed::Toggle {
            extend: shift && multi,
        }),
        KeyName::Text(text) if press.typed().is_some() => Keyed::Type(text),
        KeyName::Tab => Keyed::Leave,
        _ => Keyed::Pass,
    }
}
