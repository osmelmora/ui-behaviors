//! Tree: an outline of rows that expand and collapse, with vercel's keys, selection and lazy
//! children.
//!
//! The app owns the hierarchy and reaches the tree through [`Outline`]; the tree stores keys
//! only: the expanded branches, the selection, the active row and in-flight loads. Every call
//! takes the outline as it is now and walks the visible rows once ([`Rows`], O(visible rows)),
//! so the app can change its data between calls with no notification.

mod loads;
mod outline;
mod rows;

pub use outline::{Kind, Outline, OutlineError, audit};
pub use rows::{Disclosure, Row, Rows};

use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;

use loads::Loads;

use crate::selection::Selection;

/// A tree's behavior state. It stores keys, never rows or items: every method takes the
/// outline as it is now.
#[derive(Clone, Debug)]
pub struct Tree<K> {
    selection: Selection<K>,
    expanded: HashSet<K>,
    loads: Loads<K>,
}

impl<K: Clone + Eq + Hash + Debug> Default for Tree<K> {
    /// Single selection, manual activation.
    fn default() -> Self {
        Tree::single(false)
    }
}

impl<K: Clone + Eq + Hash + Debug> Tree<K> {
    fn new(selection: Selection<K>) -> Self {
        Tree {
            selection,
            expanded: HashSet::new(),
            loads: Loads::default(),
        }
    }

    /// No selection: a tree of actions and folders.
    pub fn none() -> Self {
        Tree::new(Selection::None)
    }

    /// At most one selected row. With `follows_focus` (automatic activation), every key move
    /// selects the enabled row it lands on; without it (manual, vercel's default), Space,
    /// Enter and a press select.
    pub fn single(follows_focus: bool) -> Self {
        Tree::new(Selection::Single {
            selected: None,
            follows_focus,
        })
    }

    /// Any number of selected rows. Never automatic.
    pub fn multiple() -> Self {
        Tree::new(Selection::Multi {
            selected: HashSet::new(),
            anchor: None,
            range: None,
            follows_focus: false,
        })
    }

    /// The branches expanded at first. Keys the outline doesn't hold are kept and open their
    /// branch if the app adds it.
    pub fn with_expanded(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.expanded.extend(keys);
        self
    }

    /// Whether rows read as selected or unselected; `false` for [`Tree::none`].
    pub fn selects(&self) -> bool {
        !matches!(self.selection, Selection::None)
    }

    pub fn is_multiple(&self) -> bool {
        self.selection.is_multi()
    }

    /// The visible rows and the active row, for a view: call once per view and read every row
    /// from it. O(visible rows).
    pub fn rows<O: Outline<Key = K> + ?Sized>(&self, outline: &O) -> Rows<K> {
        let rows = rows::walk(
            outline,
            &self.expanded,
            |key| self.loads.state(key),
            |key| self.selection.contains(key),
        );
        let active = rows.tab_entry();
        rows.with_active(active)
    }
}
