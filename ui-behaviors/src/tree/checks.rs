use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use super::{Outline, ancestors};
use crate::{Collection, Coverage, RangeMode, Selection};

pub(crate) struct VisibleCoverage<'a, O: Outline + ?Sized> {
    outline: &'a O,
    checked: &'a Selection<O::Key>,
    above_checked: HashSet<O::Key>,
    every_leaf_checked: HashMap<O::Key, bool>,
}

impl<'a, O: Outline + ?Sized> VisibleCoverage<'a, O> {
    pub(crate) fn new(outline: &'a O, checked: &'a Selection<O::Key>) -> Self {
        let mut above_checked = HashSet::new();
        for key in checked.stored_keys() {
            let mut next = outline.parent(key);
            while let Some(parent) = next {
                if above_checked.contains(&parent) {
                    break;
                }
                next = outline.parent(&parent);
                above_checked.insert(parent);
            }
        }
        VisibleCoverage {
            outline,
            checked,
            above_checked,
            every_leaf_checked: HashMap::new(),
        }
    }

    pub(crate) fn row(&mut self, key: &O::Key, parent_row: Option<Coverage>) -> Coverage {
        match parent_row {
            Some(inherited @ (Coverage::All | Coverage::None)) => inherited,
            Some(Coverage::Partial) | None => self.with_no_checked_ancestor(key),
        }
    }

    fn with_no_checked_ancestor(&mut self, key: &O::Key) -> Coverage {
        if self.checked.stored_contains(key) {
            Coverage::All
        } else if !self.above_checked.contains(key) {
            Coverage::None
        } else if self.every_leaf_checked(key) {
            Coverage::All
        } else {
            Coverage::Partial
        }
    }

    fn every_leaf_checked(&mut self, key: &O::Key) -> bool {
        if let Some(&known) = self.every_leaf_checked.get(key) {
            return known;
        }
        let outline = self.outline;
        let mut stack = vec![(key.clone(), 0)];
        let mut open = HashSet::from([key.clone()]);
        while let Some((branch, at)) = stack.last_mut() {
            let children = outline.children(Some(branch));
            let found = loop {
                let Some(child) = children.get(*at) else {
                    break if children.is_empty() {
                        Leaves::NotAllChecked
                    } else {
                        Leaves::AllChecked
                    };
                };
                let under_child = if self.checked.stored_contains(child) {
                    Leaves::AllChecked
                } else if !self.above_checked.contains(child) || open.contains(child) {
                    Leaves::NotAllChecked
                } else {
                    match self.every_leaf_checked.get(child) {
                        Some(true) => Leaves::AllChecked,
                        Some(false) => Leaves::NotAllChecked,
                        None => Leaves::Unsearched,
                    }
                };
                match under_child {
                    Leaves::AllChecked => *at += 1,
                    other => break other,
                }
            };
            match found {
                Leaves::Unsearched => {
                    let child = children[*at].clone();
                    open.insert(child.clone());
                    stack.push((child, 0));
                }
                decided => {
                    let (branch, _) = stack.pop().expect("the branch on top");
                    open.remove(&branch);
                    self.every_leaf_checked
                        .insert(branch, decided == Leaves::AllChecked);
                }
            }
        }
        self.every_leaf_checked[key]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaves {
    AllChecked,
    NotAllChecked,
    Unsearched,
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    Changed,
    Unchanged,
}

pub(crate) fn toggle<O: Outline + ?Sized>(
    outline: &O,
    checked: &mut Selection<O::Key>,
    key: &O::Key,
) -> Stored {
    if outline.disabled(key) {
        return Stored::Unchanged;
    }
    let outermost_checked = ancestors(outline, key)
        .into_iter()
        .find(|a| checked.stored_contains(a))
        .unwrap_or_else(|| key.clone());
    let walk = Walk::down(outline, checked, outermost_checked, key);
    let rewritten = walk.rewrite_checked_branches_as_leaves(checked);
    let toggled = checked.toggle_all(&walk.pressed_leaves, RangeMode::Add);
    if rewritten || toggled {
        Stored::Changed
    } else {
        Stored::Unchanged
    }
}

struct Walk<K> {
    checked_branches: HashSet<K>,
    leaves_they_check: Vec<K>,
    pressed_leaves: PressedLeaves<K>,
}

impl<K: Clone + Eq + Hash> Walk<K> {
    fn down<O: Outline<Key = K> + ?Sized>(
        outline: &O,
        checked: &Selection<K>,
        top: K,
        pressed: &K,
    ) -> Self {
        let mut walk = Walk {
            checked_branches: HashSet::new(),
            leaves_they_check: Vec::new(),
            pressed_leaves: PressedLeaves(Vec::new()),
        };
        let mut seen = HashSet::new();
        let mut stack = vec![Visit {
            at_or_under_pressed: top == *pressed,
            key: top,
            under_checked_branch: false,
            disabled_or_shielded: false,
        }];
        while let Some(at) = stack.pop() {
            if !seen.insert(at.key.clone()) {
                continue;
            }
            let stored = checked.stored_contains(&at.key);
            let children = outline.children(Some(&at.key));
            if children.is_empty() {
                if at.under_checked_branch && !stored {
                    walk.leaves_they_check.push(at.key.clone());
                }
                if at.at_or_under_pressed {
                    walk.pressed_leaves.0.push(PressedLeaf {
                        key: at.key,
                        disabled_or_shielded: at.disabled_or_shielded,
                    });
                }
                continue;
            }
            if stored {
                walk.checked_branches.insert(at.key.clone());
            }
            for child in children.iter().rev() {
                stack.push(Visit {
                    key: child.clone(),
                    under_checked_branch: at.under_checked_branch || stored,
                    at_or_under_pressed: at.at_or_under_pressed || child == pressed,
                    disabled_or_shielded: at.at_or_under_pressed
                        && (at.disabled_or_shielded || outline.disabled(child)),
                });
            }
        }
        walk
    }

    fn rewrite_checked_branches_as_leaves(&self, checked: &mut Selection<K>) -> bool {
        if self.checked_branches.is_empty() {
            return false;
        }
        let kept: Vec<K> = checked
            .stored_keys()
            .filter(|k| !self.checked_branches.contains(*k))
            .cloned()
            .collect();
        checked.replace_validated(
            kept.into_iter()
                .chain(self.leaves_they_check.iter().cloned()),
        )
    }
}

pub(crate) fn checked_leaves<O: Outline + ?Sized>(
    outline: &O,
    checked: &Selection<O::Key>,
) -> Vec<O::Key> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<(&O::Key, bool)> = outline
        .children(None)
        .iter()
        .rev()
        .map(|k| (k, false))
        .collect();
    while let Some((key, covered)) = stack.pop() {
        if !seen.insert(key) {
            continue;
        }
        let covered = covered || checked.stored_contains(key);
        let children = outline.children(Some(key));
        if children.is_empty() {
            if covered {
                out.push(key.clone());
            }
        } else {
            stack.extend(children.iter().rev().map(|c| (c, covered)));
        }
    }
    out
}

struct Visit<K> {
    key: K,
    under_checked_branch: bool,
    at_or_under_pressed: bool,
    disabled_or_shielded: bool,
}

struct PressedLeaf<K> {
    key: K,
    disabled_or_shielded: bool,
}

struct PressedLeaves<K>(Vec<PressedLeaf<K>>);

impl<K: Clone + Eq + Hash + std::fmt::Debug> Collection for PressedLeaves<K> {
    type Key = K;

    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, index: usize) -> K {
        self.0[index].key.clone()
    }

    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn disabled(&self, index: usize) -> bool {
        self.0[index].disabled_or_shielded
    }
}
