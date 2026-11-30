use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use super::Outline;
use super::loads::Load;
use super::outline::Kind;
use crate::{Collection, Coverage};

/// A row's disclosure, as a view draws it and assistive technology reads it. Only branches
/// have one that opens, so "expanded on a leaf" can't be said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disclosure {
    /// A leaf: nothing to open, and no `expanded` state.
    Leaf,
    /// A branch with its children hidden, whether listed or not loaded yet.
    Collapsed,
    /// A listed branch whose children show below it.
    Expanded,
    /// Its children are loading: read as collapsed and busy.
    Loading,
    /// Its last load failed: read as collapsed. The next expand loads again.
    Failed,
}

impl Disclosure {
    /// The `expanded` state to emit: `None` on a leaf, so only branches carry it.
    pub fn expanded(self) -> Option<bool> {
        match self {
            Disclosure::Leaf => None,
            Disclosure::Expanded => Some(true),
            Disclosure::Collapsed | Disclosure::Loading | Disclosure::Failed => Some(false),
        }
    }

    /// Whether assistive technology should hear the row as busy.
    pub fn busy(self) -> bool {
        self == Disclosure::Loading
    }
}

/// One visible row: its place in the hierarchy and its state, derived on this call. Only the
/// tree's walk builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<K> {
    key: K,
    level: u32,
    position: usize,
    set_size: usize,
    parent: Option<usize>,
    disclosure: Disclosure,
    disabled: bool,
    selected: bool,
    checked: Option<Coverage>,
}

impl<K> Row<K> {
    /// The row's key in the outline.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// 1 at the top level.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// Its place among its siblings, counted from 1 (`aria-posinset`).
    pub fn position(&self) -> usize {
        self.position
    }

    /// How many siblings it has, itself included (`aria-setsize`).
    pub fn set_size(&self) -> usize {
        self.set_size
    }

    /// The parent's row. A visible row's parent is always visible, and always above it.
    pub fn parent(&self) -> Option<usize> {
        self.parent
    }

    /// Whether it opens, and how it stands now.
    pub fn disclosure(&self) -> Disclosure {
        self.disclosure
    }

    /// Whether the outline disables it ([`Outline::disabled`]).
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Never true for a disabled row.
    pub fn selected(&self) -> bool {
        self.selected
    }

    /// The row's checkbox, `None` when the tree has none ([`Tree::with_checkboxes`]). It reads
    /// [`Coverage::All`] (checked) when every leaf under the row is checked, [`Coverage::None`]
    /// (unchecked) when none is, and [`Coverage::Partial`] (mixed) otherwise. A row with no
    /// children listed is its own one leaf. A disabled row reads its state too.
    ///
    /// [`Tree::with_checkboxes`]: crate::Tree::with_checkboxes
    pub fn checked(&self) -> Option<Coverage> {
        self.checked
    }
}

/// The rows that show now: a depth-first walk of the outline entering only expanded branches,
/// with the active row resolved. Built once per call from the outline and the tree's keys,
/// never stored, so it can't go stale: O(visible rows) to build, O(1) to read.
#[derive(Clone, Debug)]
pub struct Rows<K> {
    rows: Vec<Row<K>>,
    at: HashMap<K, usize>,
    active: Option<usize>,
}

impl<K: Eq + Hash> Rows<K> {
    /// How many rows show.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether no row shows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row at `index` in display order, `None` past the last.
    pub fn get(&self, index: usize) -> Option<&Row<K>> {
        self.rows.get(index)
    }

    /// Where the row keyed `key` shows, `None` when it doesn't.
    pub fn index_of(&self, key: &K) -> Option<usize> {
        self.at.get(key).copied()
    }

    /// The row keys act on and assistive technology reads as focused. `None` only with no
    /// rows.
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// The rows in display order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Row<K>> {
        self.rows.iter()
    }

    pub(crate) fn tab_entry(&self) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.selected)
            .or((!self.rows.is_empty()).then_some(0))
    }

    pub(crate) fn first_child(&self, at: usize) -> Option<usize> {
        (self.rows.get(at + 1)?.parent == Some(at)).then_some(at + 1)
    }

    pub(crate) fn ancestors(&self, at: usize) -> Vec<K>
    where
        K: Clone,
    {
        let mut keys = Vec::new();
        let mut next = self.rows[at].parent;
        while let Some(p) = next {
            keys.push(self.rows[p].key.clone());
            next = self.rows[p].parent;
        }
        keys.reverse();
        keys
    }

    pub(crate) fn with_active(mut self, active: Option<usize>) -> Self {
        self.active = active;
        self
    }

    pub(crate) fn with_checks(
        mut self,
        mut coverage: impl FnMut(&K, Option<Coverage>) -> Coverage,
    ) -> Self {
        for i in 0..self.rows.len() {
            let parent_row = self.rows[i].parent.and_then(|p| self.rows[p].checked);
            self.rows[i].checked = Some(coverage(&self.rows[i].key, parent_row));
        }
        self
    }
}

struct Frame<'o, K> {
    parent: Option<usize>,
    level: u32,
    siblings: &'o [K],
    next: usize,
}

pub(crate) fn walk<O: Outline + ?Sized>(
    outline: &O,
    expanded: &HashSet<O::Key>,
    load: impl Fn(&O::Key) -> Load,
    selected: impl Fn(&O::Key) -> bool,
) -> Rows<O::Key> {
    let mut rows = Vec::new();
    let mut at = HashMap::new();
    let mut stack = vec![Frame {
        parent: None,
        level: 1,
        siblings: outline.children(None),
        next: 0,
    }];
    while let Some(frame) = stack.last_mut() {
        let Some(key) = frame.siblings.get(frame.next) else {
            stack.pop();
            continue;
        };
        frame.next += 1;
        if at.contains_key(key) {
            continue;
        }
        let (parent, level, position, set_size) =
            (frame.parent, frame.level, frame.next, frame.siblings.len());
        let disabled = outline.disabled(key);
        let disclosure = match (outline.kind(key), load(key)) {
            (Kind::Leaf, _) => Disclosure::Leaf,
            (Kind::Branch, _) if expanded.contains(key) => Disclosure::Expanded,
            (Kind::Branch | Kind::Unloaded, Load::Loading) => Disclosure::Loading,
            (Kind::Unloaded, Load::Failed) => Disclosure::Failed,
            (Kind::Branch | Kind::Unloaded, _) => Disclosure::Collapsed,
        };
        let index = rows.len();
        rows.push(Row {
            key: key.clone(),
            level,
            position,
            set_size,
            parent,
            disclosure,
            disabled,
            selected: !disabled && selected(key),
            checked: None,
        });
        at.insert(key.clone(), index);
        if disclosure == Disclosure::Expanded {
            stack.push(Frame {
                parent: Some(index),
                level: level + 1,
                siblings: outline.children(Some(key)),
                next: 0,
            });
        }
    }
    Rows {
        rows,
        at,
        active: None,
    }
}

pub(crate) struct Visible<'o, O: Outline + ?Sized> {
    pub outline: &'o O,
    pub rows: Rows<O::Key>,
}

impl<O: Outline + ?Sized> Visible<'_, O> {
    pub(crate) fn row(&self, index: usize) -> &Row<O::Key> {
        &self.rows.rows[index]
    }
}

impl<O: Outline + ?Sized> Collection for Visible<'_, O> {
    type Key = O::Key;

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn key(&self, index: usize) -> O::Key {
        self.rows.rows[index].key.clone()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.outline.label(&self.rows.rows[index].key)
    }

    fn disabled(&self, index: usize) -> bool {
        self.rows.rows[index].disabled
    }

    fn index_of(&self, key: &O::Key) -> Option<usize> {
        self.rows.index_of(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ListedUnloadedEmpty;

    impl Outline for ListedUnloadedEmpty {
        type Key = &'static str;
        fn children(&self, parent: Option<&&'static str>) -> &[&'static str] {
            match parent {
                None => &["a", "u", "e"],
                Some(&"a") => &["a1"],
                _ => &[],
            }
        }
        fn parent(&self, key: &&'static str) -> Option<&'static str> {
            (*key == "a1").then_some("a")
        }
        fn label(&self, key: &&'static str) -> Cow<'_, str> {
            Cow::Borrowed(key)
        }
        fn kind(&self, key: &&'static str) -> Kind {
            match *key {
                "u" => Kind::Unloaded,
                "a" | "e" => Kind::Branch,
                _ => Kind::Leaf,
            }
        }
    }

    fn disclosures(expanded: &[&'static str], load: Load) -> Vec<Disclosure> {
        let expanded: HashSet<&'static str> = expanded.iter().copied().collect();
        let rows = walk(&ListedUnloadedEmpty, &expanded, |_| load, |_| false);
        ["a", "u", "e"]
            .iter()
            .map(|k| rows.get(rows.index_of(k).unwrap()).unwrap().disclosure)
            .collect()
    }

    #[test]
    fn disclosure_derives_from_kind_expanded_and_the_load() {
        use Disclosure::*;
        assert_eq!(
            disclosures(&[], Load::Idle),
            [Collapsed, Collapsed, Collapsed]
        );
        assert_eq!(
            disclosures(&["a", "u", "e"], Load::Idle),
            [Expanded, Collapsed, Expanded],
            "an unloaded branch never reads expanded"
        );
        assert_eq!(disclosures(&[], Load::Loading), [Loading, Loading, Loading]);
        assert_eq!(
            disclosures(&["a"], Load::Loading),
            [Expanded, Loading, Loading],
            "a listed, expanded branch shows its children"
        );
        assert_eq!(
            disclosures(&[], Load::Failed),
            [Collapsed, Failed, Collapsed],
            "only a branch the app hasn't listed can have failed"
        );
    }
}
