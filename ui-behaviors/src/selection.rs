use std::borrow::Cow;
use std::collections::{HashMap, HashSet, hash_set};
use std::fmt;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::nav;
use crate::tree::{Kind, Outline};
use crate::{Collection, Mods, RowKind};

/// What a move does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NavigationSelection {
    /// Replace the selection with the new row when selection follows focus; else nothing.
    Policy,
    /// Move without selecting.
    Preserve,
    /// Select the range from the anchor to the new row (multi).
    Extend(RangeMode),
}

/// What picking a row does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ActivationSelection {
    /// Select only this row.
    Replace,
    /// Flip this row (multi); single selects it, never deselects.
    Toggle,
    /// Select the range from the anchor to this row (multi); single selects it.
    Extend(RangeMode),
}

impl ActivationSelection {
    /// A pointer press's gesture: Shift, with ⌘ or without, extends from the anchor and adds the
    /// range to the selection; any other press toggles the row. In single selection both select
    /// the row.
    pub fn from_pointer(mods: Mods) -> Self {
        if mods.shift {
            ActivationSelection::Extend(RangeMode::Add)
        } else {
            ActivationSelection::Toggle
        }
    }
}

/// What a range gesture keeps from the selection it started on, and what
/// [`Selection::select_all`] and [`Selection::toggle_all`] keep of the keys outside their rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangeMode {
    /// The range alone. In a range, no key or press asks for it, and an app's own input can.
    /// ⌘A in a listbox and a tree selects all with it, and drops the keys outside the rows.
    Replace,
    /// The selection at the gesture's start plus the range. Shift asks for it in a listbox and
    /// a tree, with ⌘ or without. A select-all with it keeps the keys outside the rows.
    Add,
}

/// A [`Collection`] that says which rows a range between two of its rows covers.
/// [`Selection::navigate`] and [`Selection::activate`] read Shift ranges through it.
///
/// [`Ordered`] covers the rows between the two ends of a list, [`OutlineOrder`] the nodes
/// between two nodes of an outline in preorder, and [`Rectangular`] the cells of a grid between
/// two corners. Implement it for another layout, such as a grid with merged cells.
pub trait RangeOrder: Collection {
    /// Calls `visit` once with each index the range from row `anchor` to row `extent` covers,
    /// both ends included. Each index is below `len()`. It visits disabled rows, group headers
    /// and separators too, and [`Selection`] leaves out the rows it can't select. Callers pass
    /// `anchor` and `extent` below `len()`.
    fn visit_range(&self, anchor: usize, extent: usize, visit: impl FnMut(usize));
}

/// A list's rows in display order, as a [`RangeOrder`]. A range covers every row between its
/// two ends, both included.
///
/// It borrows the rows and copies none of them.
#[derive(Debug)]
pub struct Ordered<'a, C: ?Sized> {
    rows: &'a C,
}

impl<C: ?Sized> Clone for Ordered<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: ?Sized> Copy for Ordered<'_, C> {}

impl<'a, C: Collection + ?Sized> Ordered<'a, C> {
    /// `rows` in their own order.
    pub fn new(rows: &'a C) -> Self {
        Ordered { rows }
    }
}

impl<C: Collection + ?Sized> Collection for Ordered<'_, C> {
    type Key = C::Key;

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn key(&self, index: usize) -> C::Key {
        self.rows.key(index)
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.rows.label(index)
    }

    fn disabled(&self, index: usize) -> bool {
        self.rows.disabled(index)
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.rows.row_kind(index)
    }

    fn index_of(&self, key: &C::Key) -> Option<usize> {
        self.rows.index_of(key)
    }
}

impl<C: Collection + ?Sized> RangeOrder for Ordered<'_, C> {
    fn visit_range(&self, anchor: usize, extent: usize, visit: impl FnMut(usize)) {
        (anchor.min(extent)..=anchor.max(extent)).for_each(visit);
    }
}

/// A grid's cells in row-major order, as a [`RangeOrder`]. A range covers the rectangle whose
/// opposite corners are its two ends.
///
/// The cells form whole rows of `columns` cells, so the cell at row `r` and column `c` is at
/// index `r * columns + c`. [`Rectangular::new`] checks that the cell count fills whole rows.
/// When the count changes after that and leaves a short last row, a range leaves out the places
/// past the last cell. Each cell keeps its own key, and its disabled state and row kind decide
/// whether a range selects it. A grid's header row is no part of the cells unless the app lists
/// it as cells. A grid with merged cells, or with rows of different lengths, implements
/// [`RangeOrder`] itself.
///
/// It borrows the cells and copies none of them.
#[derive(Debug)]
pub struct Rectangular<'a, C: ?Sized> {
    cells: &'a C,
    columns: NonZeroUsize,
}

impl<C: ?Sized> Clone for Rectangular<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: ?Sized> Copy for Rectangular<'_, C> {}

/// Why [`Rectangular::new`] refused a grid. Its cells don't fill whole rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RectangleError {
    /// How many cells the grid has.
    pub cells: usize,
    /// How many cells each row was to have.
    pub columns: NonZeroUsize,
}

impl fmt::Display for RectangleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} cells don't fill whole rows of {} columns",
            self.cells, self.columns
        )
    }
}

impl std::error::Error for RectangleError {}

impl<'a, C: Collection + ?Sized> Rectangular<'a, C> {
    /// `cells` as rows of `columns` cells each. Refused when the cell count isn't a multiple of
    /// `columns`. No cells is a grid with no rows.
    pub fn new(cells: &'a C, columns: NonZeroUsize) -> Result<Self, RectangleError> {
        match cells.len() % columns {
            0 => Ok(Rectangular { cells, columns }),
            _ => Err(RectangleError {
                cells: cells.len(),
                columns,
            }),
        }
    }

    /// How many cells each row has.
    pub fn columns(&self) -> NonZeroUsize {
        self.columns
    }

    /// How many rows the cells fill now. A short last row, left when the cells shrank after
    /// [`Rectangular::new`], counts as a row.
    pub fn rows(&self) -> usize {
        self.cells.len().div_ceil(self.columns.get())
    }
}

impl<C: Collection + ?Sized> Collection for Rectangular<'_, C> {
    type Key = C::Key;

    fn len(&self) -> usize {
        self.cells.len()
    }

    fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    fn key(&self, index: usize) -> C::Key {
        self.cells.key(index)
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.cells.label(index)
    }

    fn disabled(&self, index: usize) -> bool {
        self.cells.disabled(index)
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.cells.row_kind(index)
    }

    fn index_of(&self, key: &C::Key) -> Option<usize> {
        self.cells.index_of(key)
    }
}

impl<C: Collection + ?Sized> RangeOrder for Rectangular<'_, C> {
    fn visit_range(&self, anchor: usize, extent: usize, mut visit: impl FnMut(usize)) {
        let (columns, len) = (self.columns.get(), self.cells.len());
        let between = |a: usize, b: usize| a.min(b)..=a.max(b);
        for row in between(anchor / columns, extent / columns) {
            for col in between(anchor % columns, extent % columns) {
                match row
                    .checked_mul(columns)
                    .and_then(|start| start.checked_add(col))
                {
                    Some(at) if at < len => visit(at),
                    _ => {}
                }
            }
        }
    }
}

/// An outline's nodes in preorder, as a [`RangeOrder`]. A range covers every node between its
/// two ends in that order, whatever their depth.
///
/// [`OutlineOrder::visible`] lists the rows a tree shows, and [`OutlineOrder::all`] every node
/// the outline lists, hidden ones too. Each key is listed once, at its first place in
/// preorder, so an outline that breaks its laws by listing a key twice or in a cycle still ends.
///
/// It reads the outline's keys and their order once, when it is made, and keeps them with an
/// index by key. It doesn't see keys the outline adds, removes or moves later, so make one for
/// each call. It reads each row's label and `disabled` from the outline at each call, and every
/// row is a [`RowKind::Choice`].
#[derive(Debug)]
pub struct OutlineOrder<'a, O: Outline + ?Sized> {
    outline: &'a O,
    keys: Vec<O::Key>,
    at: HashMap<O::Key, usize>,
}

impl<'a, O: Outline + ?Sized> OutlineOrder<'a, O> {
    /// Every node `outline` lists, expanded or not, in preorder. O(nodes listed).
    pub fn all(outline: &'a O) -> Self {
        OutlineOrder::walk(outline, |_| true)
    }

    /// The nodes a tree shows when `expanded` says which branches are open, in preorder. It
    /// enters a node only when the outline lists it as a [`Kind::Branch`] and `expanded`
    /// holds it, as [`Tree::rows`](crate::Tree::rows) does. O(nodes shown).
    pub fn visible(outline: &'a O, expanded: impl Fn(&O::Key) -> bool) -> Self {
        OutlineOrder::walk(outline, |key| {
            outline.kind(key) == Kind::Branch && expanded(key)
        })
    }

    fn walk(outline: &'a O, enters: impl Fn(&O::Key) -> bool) -> Self {
        let mut keys = Vec::new();
        let mut at = HashMap::new();
        let mut stack = vec![outline.children(None).iter()];
        while let Some(level) = stack.last_mut() {
            let Some(key) = level.next() else {
                stack.pop();
                continue;
            };
            if at.contains_key(key) {
                continue;
            }
            at.insert(key.clone(), keys.len());
            keys.push(key.clone());
            if enters(key) {
                stack.push(outline.children(Some(key)).iter());
            }
        }
        OutlineOrder { outline, keys, at }
    }
}

impl<O: Outline + ?Sized> Collection for OutlineOrder<'_, O> {
    type Key = O::Key;

    fn len(&self) -> usize {
        self.keys.len()
    }

    fn key(&self, index: usize) -> O::Key {
        self.keys[index].clone()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.outline.label(&self.keys[index])
    }

    fn disabled(&self, index: usize) -> bool {
        self.outline.disabled(&self.keys[index])
    }

    fn index_of(&self, key: &O::Key) -> Option<usize> {
        self.at.get(key).copied()
    }
}

impl<O: Outline + ?Sized> RangeOrder for OutlineOrder<'_, O> {
    fn visit_range(&self, anchor: usize, extent: usize, visit: impl FnMut(usize)) {
        (anchor.min(extent)..=anchor.max(extent)).for_each(visit);
    }
}

/// How much of a collection is selected or checked. [`Selection::coverage`] counts the rows that
/// can be selected, and [`CheckboxGroup::parent`](crate::CheckboxGroup::parent) every box,
/// disabled or not. A "select all" checkbox reads checked for [`Coverage::All`] and mixed for
/// [`Coverage::Partial`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// No row that counts is selected, or no row counts.
    None,
    /// Some rows that count are selected, and some aren't.
    Partial,
    /// Every row that counts is selected, and there is at least one.
    All,
}

/// Which keys are selected, and in multiple selection the anchor a Shift range runs from.
///
/// It has one of three modes, fixed when it is made:
///
/// - none ([`Selection::none`]), which stores no key;
/// - single ([`Selection::single`]), which stores one key at most;
/// - multiple ([`Selection::multi`]), which stores any number of keys, the anchor and the Shift
///   range in progress. The other modes hold no anchor.
///
/// It stores keys, never rows or indexes. Each write takes the rows as they are now, and none
/// selects a key no row holds, a group header, a separator or a disabled row. A stored key
/// stays stored when its row goes away or turns disabled, until a write drops it. The reads
/// that take rows ([`Selection::is_selected`], [`Selection::selected`],
/// [`Selection::selected_keys`]) leave such keys out. [`Selection::stored_keys`] and
/// [`Selection::stored_contains`] keep them.
///
/// Every write that can change the stored keys returns whether they changed. A second
/// [`Selection::set`] with the same keys, a second [`Selection::clear`], or a second extension
/// of a range to the same row changes nothing. [`Selection::toggle`] and
/// [`ActivationSelection::Toggle`] flip once per call.
#[derive(Clone, Debug)]
pub struct Selection<K> {
    state: State<K>,
}

#[derive(Clone, Debug)]
enum State<K> {
    None,
    Single {
        selected: Option<K>,
        follows_focus: bool,
    },
    Multi {
        selected: HashSet<K>,
        anchor: Option<K>,
        range: Option<RangeGesture<K>>,
        follows_focus: bool,
    },
}

#[derive(Clone, Debug)]
enum RangeGesture<K> {
    Replace,
    Add { baseline: HashSet<K> },
}

/// The keys a [`Selection`] stores, in no particular order, from [`Selection::stored_keys`].
/// Some may name rows the app removed or disabled since.
#[derive(Clone, Debug)]
pub struct StoredKeys<'a, K> {
    inner: Stored<'a, K>,
}

#[derive(Clone, Debug)]
enum Stored<'a, K> {
    Single(std::option::Iter<'a, K>),
    Multi(hash_set::Iter<'a, K>),
}

impl<'a, K> Iterator for StoredKeys<'a, K> {
    type Item = &'a K;

    fn next(&mut self) -> Option<&'a K> {
        match &mut self.inner {
            Stored::Single(keys) => keys.next(),
            Stored::Multi(keys) => keys.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.inner {
            Stored::Single(keys) => keys.size_hint(),
            Stored::Multi(keys) => keys.size_hint(),
        }
    }
}

impl<K> ExactSizeIterator for StoredKeys<'_, K> {}

impl<K: Clone + Eq + Hash> Selection<K> {
    /// No selection, as in a list of actions. Every write changes nothing.
    pub fn none() -> Self {
        Selection { state: State::None }
    }

    /// At most one selected key. With `follows_focus`, a plain move
    /// ([`NavigationSelection::Policy`]) selects the row moved to.
    pub fn single(follows_focus: bool) -> Self {
        Selection {
            state: State::Single {
                selected: None,
                follows_focus,
            },
        }
    }

    /// Any number of selected keys, with an anchor for Shift ranges. With `follows_focus`, a
    /// plain move ([`NavigationSelection::Policy`]) selects only the row moved to.
    pub fn multi(follows_focus: bool) -> Self {
        Selection {
            state: State::Multi {
                selected: HashSet::new(),
                anchor: None,
                range: None,
                follows_focus,
            },
        }
    }

    /// Whether rows can be selected at all. `false` for [`Selection::none`].
    pub fn selects(&self) -> bool {
        !matches!(self.state, State::None)
    }

    /// Whether more than one key can be selected.
    pub fn is_multi(&self) -> bool {
        matches!(self.state, State::Multi { .. })
    }

    /// Whether `key` is stored, whatever the rows hold now.
    pub fn stored_contains(&self, key: &K) -> bool {
        match &self.state {
            State::None => false,
            State::Single { selected, .. } => selected.as_ref() == Some(key),
            State::Multi { selected, .. } => selected.contains(key),
        }
    }

    /// Every stored key, in no particular order, whatever the rows hold now.
    pub fn stored_keys(&self) -> StoredKeys<'_, K> {
        let inner = match &self.state {
            State::None => Stored::Single(None.iter()),
            State::Single { selected, .. } => Stored::Single(selected.iter()),
            State::Multi { selected, .. } => Stored::Multi(selected.iter()),
        };
        StoredKeys { inner }
    }

    /// Whether the row holding `key` reads as selected. It does when the key is stored and the
    /// row is an enabled choice.
    pub fn is_selected_key<C: Collection<Key = K> + ?Sized>(&self, rows: &C, key: &K) -> bool {
        self.stored_contains(key) && rows.index_of(key).is_some_and(|i| nav::pickable(rows, i))
    }

    /// Whether row `index` reads as selected. It does when its key is stored and the row is an
    /// enabled choice. `index` is below `rows.len()`.
    pub fn is_selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        nav::pickable(rows, index) && self.stored_contains(&rows.key(index))
    }

    /// The rows that read as selected, in the order of `rows`.
    pub fn selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<usize> {
        match &self.state {
            State::None => Vec::new(),
            State::Single { selected, .. } => selected
                .as_ref()
                .and_then(|k| rows.index_of(k))
                .filter(|&i| nav::pickable(rows, i))
                .into_iter()
                .collect(),
            State::Multi { .. } => (0..rows.len())
                .filter(|&i| self.is_selected(rows, i))
                .collect(),
        }
    }

    /// The keys of the rows that read as selected, in the order of `rows`.
    pub fn selected_keys<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<K> {
        self.selected(rows)
            .into_iter()
            .map(|i| rows.key(i))
            .collect()
    }

    pub(crate) fn first<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        match &self.state {
            State::Multi { .. } => (0..rows.len()).find(|&i| self.is_selected(rows, i)),
            _ => self.selected(rows).first().copied(),
        }
    }

    /// What a move of the widget's cursor from `from` to `to` does to the selection. The widget
    /// has moved its cursor already.
    ///
    /// - [`NavigationSelection::Policy`] selects `to` alone when selection follows focus and
    ///   the row is enabled. Otherwise it does nothing.
    /// - [`NavigationSelection::Preserve`] does nothing.
    /// - [`NavigationSelection::Extend`] in multiple selection selects the range from the
    ///   anchor to `to`, as [`Selection::activate`] does, except that a disabled `to` may end
    ///   it. The range then stops at that row without selecting it, as Shift+Down onto a
    ///   disabled tree row does. In single selection it selects `to` when the row is enabled.
    ///
    /// A `to` no row of `order` holds, or a group header or a separator, changes nothing.
    ///
    /// A gesture that can't change the selection reads no keys. Otherwise it finds `to` with
    /// [`Collection::index_of`], and `from` only when a range needs it.
    pub fn navigate<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: Option<&K>,
        to: &K,
        gesture: NavigationSelection,
    ) -> bool {
        self.navigate_with(
            order,
            || from.and_then(|k| order.index_of(k)),
            || order.index_of(to),
            gesture,
        )
    }

    /// Selects the rows between `from` and `to` that can be selected, with `mode`, whatever
    /// row `to` is. For a range whose far corner stays put when its row stops being a choice.
    pub(crate) fn extend_between<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: usize,
        to: usize,
        mode: RangeMode,
    ) -> bool {
        self.extend(order, || Some(from), to, mode)
    }

    pub(crate) fn navigate_at<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: Option<usize>,
        to: usize,
        gesture: NavigationSelection,
    ) -> bool {
        self.navigate_with(order, || from, || Some(to), gesture)
    }

    fn navigate_with<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: impl FnOnce() -> Option<usize>,
        to: impl FnOnce() -> Option<usize>,
        gesture: NavigationSelection,
    ) -> bool {
        let follows = match &self.state {
            State::None => return false,
            State::Single { follows_focus, .. } | State::Multi { follows_focus, .. } => {
                *follows_focus
            }
        };
        let mode = match gesture {
            NavigationSelection::Policy if follows => None,
            NavigationSelection::Policy | NavigationSelection::Preserve => return false,
            NavigationSelection::Extend(mode) => Some(mode),
        };
        let Some(to) = to() else {
            return false;
        };
        if order.row_kind(to) != RowKind::Choice {
            return false;
        }
        match (mode, &self.state) {
            (Some(mode), State::Multi { .. }) => self.extend(order, from, to, mode),
            _ if order.disabled(to) => false,
            _ => self.replace(order.key(to)),
        }
    }

    /// What picking `to` with a press, Space or Enter does to the selection. `from` is the key
    /// of the row the widget's cursor was on before. A range starts from it when the anchor is
    /// gone from `order`, and from `to` when `from` is gone too.
    ///
    /// - [`ActivationSelection::Replace`] selects `to` alone, and `to` becomes the anchor.
    /// - [`ActivationSelection::Toggle`] in multiple selection flips `to`, and `to` becomes the
    ///   anchor. In single selection it selects `to` and never deselects it. [`Selection::toggle`]
    ///   deselects.
    /// - [`ActivationSelection::Extend`] in multiple selection selects the range from the anchor
    ///   to `to`, with what its [`RangeMode`] keeps. In single selection it selects `to`.
    ///
    /// A `to` no row of `order` holds, a disabled row, or a group header or a separator,
    /// changes nothing. A range leaves out every row it can't select.
    ///
    /// A selection that selects nothing reads no keys. Otherwise it finds `to` with
    /// [`Collection::index_of`], and `from` only when a range needs it.
    pub fn activate<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: Option<&K>,
        to: &K,
        gesture: ActivationSelection,
    ) -> bool {
        self.activate_with(
            order,
            || from.and_then(|k| order.index_of(k)),
            || order.index_of(to),
            gesture,
        )
    }

    pub(crate) fn activate_at<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: Option<usize>,
        to: usize,
        gesture: ActivationSelection,
    ) -> bool {
        self.activate_with(order, || from, || Some(to), gesture)
    }

    fn activate_with<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: impl FnOnce() -> Option<usize>,
        to: impl FnOnce() -> Option<usize>,
        gesture: ActivationSelection,
    ) -> bool {
        if !self.selects() {
            return false;
        }
        let Some(to) = to().filter(|&to| nav::pickable(order, to)) else {
            return false;
        };
        match (gesture, &self.state) {
            (ActivationSelection::Toggle, State::Multi { .. }) => self.flip(order.key(to)),
            (ActivationSelection::Extend(mode), State::Multi { .. }) => {
                self.extend(order, from, to, mode)
            }
            _ => self.replace(order.key(to)),
        }
    }

    /// Flips `key`, as a checkbox's press does. Single deselects a selected `key` and otherwise
    /// selects it alone. Multiple makes `key` the anchor too. A key no row of `rows` holds, a
    /// disabled row, or a group header or a separator, changes nothing.
    pub fn toggle<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) -> bool {
        self.selects()
            && rows
                .index_of(key)
                .is_some_and(|at| self.toggle_at(rows, at))
    }

    pub(crate) fn toggle_at<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        at: usize,
    ) -> bool {
        if !self.selects() || !nav::pickable(rows, at) {
            return false;
        }
        let key = rows.key(at);
        match &mut self.state {
            State::Single { selected, .. } if selected.as_ref() == Some(&key) => {
                *selected = None;
                true
            }
            State::Single { .. } => self.replace(key),
            _ => self.flip(key),
        }
    }

    /// Replaces the stored keys with those of `keys` that `rows` holds on enabled choice rows.
    /// Single keeps the first of them. A change ends the range and forgets the anchor. The same
    /// keys again change nothing.
    pub fn set<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        keys: impl IntoIterator<Item = K>,
    ) -> bool {
        self.replace_validated(
            keys.into_iter()
                .filter(|k| rows.index_of(k).is_some_and(|i| nav::pickable(rows, i))),
        )
    }

    pub(crate) fn replace_validated(&mut self, keys: impl IntoIterator<Item = K>) -> bool {
        match &mut self.state {
            State::None => false,
            State::Single { selected, .. } => {
                let next = keys.into_iter().next();
                let changed = *selected != next;
                *selected = next;
                changed
            }
            State::Multi {
                selected,
                anchor,
                range,
                ..
            } => {
                let next: HashSet<K> = keys.into_iter().collect();
                if *selected == next {
                    return false;
                }
                *selected = next;
                *anchor = None;
                *range = None;
                true
            }
        }
    }

    /// How much of `rows` reads as selected. Only enabled choice rows count, so a stored key
    /// whose row is gone, disabled, a group header or a separator counts for nothing. O(rows).
    pub fn coverage<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Coverage {
        let (mut held, mut selectable) = (0, 0);
        for i in (0..rows.len()).filter(|&i| nav::pickable(rows, i)) {
            selectable += 1;
            held += usize::from(self.stored_contains(&rows.key(i)));
        }
        match held {
            0 => Coverage::None,
            _ if held == selectable => Coverage::All,
            _ => Coverage::Partial,
        }
    }

    /// Selects every enabled choice row of `rows`, in multiple selection only. It ends the
    /// range and keeps the anchor.
    ///
    /// - [`RangeMode::Replace`] keeps those keys alone, as ⌘A does in a listbox and a tree.
    /// - [`RangeMode::Add`] adds them to what is selected, as a grid's "select this row" does,
    ///   or a branch's checkbox over the branch's rows.
    pub fn select_all<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        mode: RangeMode,
    ) -> bool {
        let State::Multi {
            selected, range, ..
        } = &mut self.state
        else {
            return false;
        };
        let rows = (0..rows.len())
            .filter(|&i| nav::pickable(rows, i))
            .map(|i| rows.key(i));
        *range = None;
        match mode {
            RangeMode::Replace => {
                let next: HashSet<K> = rows.collect();
                let changed = next != *selected;
                *selected = next;
                changed
            }
            RangeMode::Add => rows.fold(false, |changed, key| selected.insert(key) | changed),
        }
    }

    /// [`Selection::select_all`], or its undoing when [`Selection::coverage`] of `rows` is
    /// [`Coverage::All`], in multiple selection only.
    ///
    /// - [`RangeMode::Replace`] undoes it by clearing every key and the anchor, as ⌘A a second
    ///   time does.
    /// - [`RangeMode::Add`] undoes it by deselecting only the keys of `rows`, and keeps the
    ///   anchor, as a branch's checkbox unchecks its branch.
    pub fn toggle_all<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        mode: RangeMode,
    ) -> bool {
        if !self.is_multi() {
            return false;
        }
        // The Coverage::All test stops here at the first selectable row that isn't selected.
        let mut pickable = (0..rows.len())
            .filter(|&i| nav::pickable(rows, i))
            .peekable();
        if pickable.peek().is_none() || !pickable.all(|i| self.stored_contains(&rows.key(i))) {
            return self.select_all(rows, mode);
        }
        let State::Multi {
            selected, range, ..
        } = &mut self.state
        else {
            return false;
        };
        match mode {
            RangeMode::Replace => self.clear(),
            RangeMode::Add => {
                *range = None;
                let mut changed = false;
                for i in (0..rows.len()).filter(|&i| nav::pickable(rows, i)) {
                    changed |= selected.remove(&rows.key(i));
                }
                fit(selected);
                changed
            }
        }
    }

    /// Deselects every key, in any mode, and forgets the anchor and the range.
    pub fn clear(&mut self) -> bool {
        match &mut self.state {
            State::None => false,
            State::Single { selected, .. } => selected.take().is_some(),
            State::Multi {
                selected,
                anchor,
                range,
                ..
            } => {
                *anchor = None;
                *range = None;
                let changed = !selected.is_empty();
                selected.clear();
                fit(selected);
                changed
            }
        }
    }

    /// Ends the range gesture and keeps the selection and the anchor. The next Shift range
    /// starts a new gesture from what is selected then. For an app that ends a drag or changes
    /// the range's geometry.
    pub fn end_range(&mut self) {
        if let State::Multi { range, .. } = &mut self.state {
            *range = None;
        }
    }

    fn replace(&mut self, key: K) -> bool {
        match &mut self.state {
            State::None => false,
            State::Single { selected, .. } => {
                let changed = selected.as_ref() != Some(&key);
                *selected = Some(key);
                changed
            }
            State::Multi {
                selected,
                anchor,
                range,
                ..
            } => {
                let changed = !(selected.len() == 1 && selected.contains(&key));
                selected.clear();
                selected.insert(key.clone());
                fit(selected);
                *anchor = Some(key);
                *range = None;
                changed
            }
        }
    }

    fn flip(&mut self, key: K) -> bool {
        let State::Multi {
            selected,
            anchor,
            range,
            ..
        } = &mut self.state
        else {
            return false;
        };
        if selected.remove(&key) {
            fit(selected);
        } else {
            selected.insert(key.clone());
        }
        *anchor = Some(key);
        *range = None;
        true
    }

    fn extend<R: RangeOrder<Key = K> + ?Sized>(
        &mut self,
        order: &R,
        from: impl FnOnce() -> Option<usize>,
        to: usize,
        mode: RangeMode,
    ) -> bool {
        let State::Multi {
            selected,
            anchor,
            range,
            ..
        } = &mut self.state
        else {
            return false;
        };
        let start = match anchor.as_ref().and_then(|k| order.index_of(k)) {
            Some(start) => start,
            None => {
                let start = from().unwrap_or(to);
                *anchor = Some(order.key(start));
                *range = None;
                start
            }
        };
        let gesture = match (range.take(), mode) {
            (Some(RangeGesture::Add { baseline }), RangeMode::Add) => {
                RangeGesture::Add { baseline }
            }
            (_, RangeMode::Add) => RangeGesture::Add {
                baseline: selected.clone(),
            },
            (_, RangeMode::Replace) => RangeGesture::Replace,
        };
        let mut next = match &gesture {
            RangeGesture::Replace => HashSet::new(),
            RangeGesture::Add { baseline } => baseline.clone(),
        };
        order.visit_range(start, to, |i| {
            if nav::pickable(order, i) {
                next.insert(order.key(i));
            }
        });
        *range = Some(gesture);
        let changed = next != *selected;
        *selected = next;
        changed
    }
}

/// Iterating a `HashSet` walks its capacity, which a removal keeps. Shrinking it once it holds
/// under a quarter of that keeps [`Selection::stored_keys`] as cheap as the keys it holds.
fn fit<K: Eq + Hash>(keys: &mut HashSet<K>) {
    const FLOOR: usize = 64;
    if keys.capacity() > FLOOR && keys.capacity() / 4 > keys.len() {
        keys.shrink_to(keys.len() * 2);
    }
}
