use std::collections::HashSet;
use std::hash::Hash;

use crate::nav;
use crate::{Collection, Mods};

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

/// What a range gesture keeps from the selection it started on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangeMode {
    /// The range alone. No key or press asks for it; an app's own input can.
    Replace,
    /// The selection at the gesture's start plus the range: Shift, with ⌘ or without, in a
    /// listbox and a tree.
    Add,
}

#[derive(Clone, Debug)]
pub(crate) enum Selection<K> {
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
pub(crate) struct RangeGesture<K> {
    baseline: HashSet<K>,
    mode: RangeMode,
}

impl<K: Clone + Eq + Hash> Selection<K> {
    pub(crate) fn is_multi(&self) -> bool {
        matches!(self, Selection::Multi { .. })
    }

    pub(crate) fn contains(&self, key: &K) -> bool {
        match self {
            Selection::None => false,
            Selection::Single { selected, .. } => selected.as_ref() == Some(key),
            Selection::Multi { selected, .. } => selected.contains(key),
        }
    }

    pub(crate) fn is_selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C, i: usize) -> bool {
        nav::pickable(rows, i) && self.contains(&rows.key(i))
    }

    pub(crate) fn selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<usize> {
        match self {
            Selection::None => Vec::new(),
            Selection::Single { selected, .. } => selected
                .as_ref()
                .and_then(|k| rows.index_of(k))
                .filter(|&i| nav::pickable(rows, i))
                .into_iter()
                .collect(),
            Selection::Multi { .. } => (0..rows.len())
                .filter(|&i| self.is_selected(rows, i))
                .collect(),
        }
    }

    pub(crate) fn first<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        match self {
            Selection::Multi { .. } => (0..rows.len()).find(|&i| self.is_selected(rows, i)),
            _ => self.selected(rows).first().copied(),
        }
    }

    pub(crate) fn navigate<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        anchor_fallback: usize,
        to: usize,
        gesture: NavigationSelection,
    ) -> bool {
        let follows = match self {
            Selection::None => false,
            Selection::Single { follows_focus, .. } | Selection::Multi { follows_focus, .. } => {
                *follows_focus
            }
        };
        match gesture {
            NavigationSelection::Policy if follows => {
                self.activate(rows, anchor_fallback, to, ActivationSelection::Replace)
            }
            NavigationSelection::Policy | NavigationSelection::Preserve => false,
            NavigationSelection::Extend(mode) => {
                self.activate(rows, anchor_fallback, to, ActivationSelection::Extend(mode))
            }
        }
    }

    pub(crate) fn activate<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        anchor_fallback: usize,
        to: usize,
        gesture: ActivationSelection,
    ) -> bool {
        let key = rows.key(to);
        match self {
            Selection::None => false,
            Selection::Single { selected, .. } => {
                let changed = selected.as_ref() != Some(&key);
                *selected = Some(key);
                changed
            }
            Selection::Multi {
                selected,
                anchor,
                range,
                ..
            } => match gesture {
                ActivationSelection::Replace => {
                    let changed = !(selected.len() == 1 && selected.contains(&key));
                    selected.clear();
                    selected.insert(key.clone());
                    *anchor = Some(key);
                    *range = None;
                    changed
                }
                ActivationSelection::Toggle => {
                    if !selected.remove(&key) {
                        selected.insert(key.clone());
                    }
                    *anchor = Some(key);
                    *range = None;
                    true
                }
                ActivationSelection::Extend(mode) => {
                    let start = match anchor.as_ref().and_then(|k| rows.index_of(k)) {
                        Some(start) => start,
                        None => {
                            *anchor = Some(rows.key(anchor_fallback));
                            *range = None;
                            anchor_fallback
                        }
                    };
                    if range.as_ref().is_none_or(|r| r.mode != mode) {
                        let baseline = match mode {
                            RangeMode::Replace => HashSet::new(),
                            RangeMode::Add => selected.clone(),
                        };
                        *range = Some(RangeGesture { baseline, mode });
                    }
                    let mut next = range
                        .as_ref()
                        .map(|r| r.baseline.clone())
                        .unwrap_or_default();
                    next.extend(
                        (start.min(to)..=start.max(to))
                            .filter(|&i| nav::pickable(rows, i))
                            .map(|i| rows.key(i)),
                    );
                    let changed = next != *selected;
                    *selected = next;
                    changed
                }
            },
        }
    }

    pub(crate) fn select_all<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> bool {
        let Selection::Multi {
            selected, range, ..
        } = self
        else {
            return false;
        };
        let all: HashSet<K> = (0..rows.len())
            .filter(|&i| nav::pickable(rows, i))
            .map(|i| rows.key(i))
            .collect();
        *range = None;
        let changed = all != *selected;
        *selected = all;
        changed
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> {
        let (single, multi) = match self {
            Selection::None => (None, None),
            Selection::Single { selected, .. } => (selected.as_ref(), None),
            Selection::Multi { selected, .. } => (None, Some(selected.iter())),
        };
        single.into_iter().chain(multi.into_iter().flatten())
    }

    pub(crate) fn toggle_deselecting<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        at: usize,
    ) -> bool {
        match self {
            Selection::None => false,
            Selection::Single { selected, .. } => {
                let key = rows.key(at);
                if selected.as_ref() == Some(&key) {
                    *selected = None;
                } else {
                    *selected = Some(key);
                }
                true
            }
            Selection::Multi { .. } => self.activate(rows, at, at, ActivationSelection::Toggle),
        }
    }

    pub(crate) fn toggle_all<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> bool {
        if !self.is_multi() {
            return false;
        }
        let mut enabled = (0..rows.len())
            .filter(|&i| nav::pickable(rows, i))
            .peekable();
        let all = enabled.peek().is_some() && enabled.all(|i| self.is_selected(rows, i));
        if all {
            self.clear()
        } else {
            self.select_all(rows)
        }
    }

    pub(crate) fn clear(&mut self) -> bool {
        match self {
            Selection::None => false,
            Selection::Single { selected, .. } => selected.take().is_some(),
            Selection::Multi {
                selected,
                anchor,
                range,
                ..
            } => {
                *anchor = None;
                *range = None;
                let changed = !selected.is_empty();
                selected.clear();
                changed
            }
        }
    }
}
