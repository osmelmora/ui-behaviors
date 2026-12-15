//! Checkbox group: which boxes of a group are checked, and the rules of a "Select all" checkbox
//! over them.
//!
//! A port of the group's rules in `checkbox-group.ts` and `checkbox.ts` in vercel-labs/ui, which
//! follow the WAI-ARIA APG's mixed-state checkbox. It is a value with no keys or focus of its
//! own, since each box and the parent is a checkbox with its own Tab stop. The app draws them
//! with its toolkit's checkbox.
//!
//! A box is a [`RowKind::Choice`] row of the app's [`Collection`]. A group header or a separator
//! is none.
//!
//! What it keeps from the source:
//!
//! - The parent reads checked when every box is checked, unchecked when none is, and mixed in
//!   between. Disabled boxes count: a cookie notice's locked "Essential" is checked.
//! - A press on the parent checks every enabled box. When they all are checked already, it
//!   unchecks them, so a parent that only a locked box keeps mixed still does something.
//! - A disabled box keeps its state, whatever the parent does.
//! - A press on the parent drops the checked keys that no row holds.
//!
//! Where it differs from the source:
//!
//! - The rows are every box of the group, as the source's `allValues` can be. The source keeps a
//!   disabled box that `allValues` leaves out and doesn't count it.
//! - [`CheckboxGroup::keys`] leaves out a key that no row holds. The source's value keeps it,
//!   after the others.
//! - It has no `disabled` or `readOnly` option for the whole group. To disable the group, the app
//!   reports every row disabled and disables the parent. For a read-only one it calls nothing on
//!   a press.
//! - What the source does for a form is the app's: the name and values it submits, `required` and
//!   the reset.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::{CheckboxGroup, Coverage, Item};
//!
//! struct Cookies {
//!     name: &'static str,
//!     locked: bool,
//! }
//!
//! impl Item for Cookies {
//!     type Key = &'static str;
//!     fn key(&self) -> &'static str {
//!         self.name
//!     }
//!     fn label(&self) -> &str {
//!         self.name
//!     }
//!     fn disabled(&self) -> bool {
//!         self.locked
//!     }
//! }
//!
//! let rows = vec![
//!     Cookies { name: "Essential", locked: true },
//!     Cookies { name: "Analytics", locked: false },
//!     Cookies { name: "Ads", locked: false },
//! ];
//! let mut group = CheckboxGroup::new(["Essential"]);
//!
//! // "Select all" takes its two flags from the group.
//! let parent = group.parent(&rows);
//! let (checked, mixed) = (parent == Coverage::All, parent == Coverage::Partial);
//! assert_eq!((checked, mixed), (false, true));
//!
//! // A press on it checks the rest, and the next one unchecks all but the locked box.
//! group.toggle_all(&rows);
//! assert_eq!(group.parent(&rows), Coverage::All);
//! group.toggle_all(&rows);
//! assert_eq!(group.keys(&rows), ["Essential"]);
//! ```

use std::collections::HashSet;
use std::hash::Hash;

use crate::{Collection, Coverage, RowKind, nav};

/// The checked keys of a group of checkboxes, and what a "Select all" parent reads and does.
///
/// It stores keys, never rows. A checked key stays checked when its row goes away or turns
/// disabled. A disabled row reads as checked while its key is, unlike in a
/// [`Selection`](crate::Selection), where a disabled row is never selected.
///
/// Every write returns whether the checked keys changed.
#[derive(Clone, Debug)]
pub struct CheckboxGroup<K> {
    checked: HashSet<K>,
}

impl<K: Clone + Eq + Hash> CheckboxGroup<K> {
    /// A group with the boxes of these keys checked.
    pub fn new(checked: impl IntoIterator<Item = K>) -> Self {
        CheckboxGroup {
            checked: checked.into_iter().collect(),
        }
    }

    /// Checks the boxes of these keys and unchecks every other one, disabled boxes too, as when
    /// the app loads or resets its settings.
    pub fn set(&mut self, checked: impl IntoIterator<Item = K>) -> bool {
        let next = checked.into_iter().collect();
        let changed = self.checked != next;
        self.checked = next;
        changed
    }

    /// Whether the box of `key` reads as checked, disabled or not.
    pub fn is_checked(&self, key: &K) -> bool {
        self.checked.contains(key)
    }

    /// The keys of the checked boxes in the order of `rows`, disabled ones too. A checked key
    /// that no row holds is left out.
    pub fn keys<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<K> {
        boxes(rows)
            .map(|i| rows.key(i))
            .filter(|key| self.is_checked(key))
            .collect()
    }

    /// What the parent reads: checked for [`Coverage::All`], mixed for [`Coverage::Partial`] and
    /// unchecked for [`Coverage::None`]. Every box counts, disabled or not. With no boxes it
    /// reads unchecked.
    pub fn parent<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Coverage {
        match self.keys(rows).len() {
            0 => Coverage::None,
            held if held == boxes(rows).count() => Coverage::All,
            _ => Coverage::Partial,
        }
    }

    /// Flips the box of `key`, as a press on it does. A disabled box, or a key no box holds,
    /// changes nothing.
    pub fn toggle<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) -> bool {
        let enabled = rows.index_of(key).is_some_and(|i| nav::pickable(rows, i));
        if enabled && !self.checked.remove(key) {
            self.checked.insert(key.clone());
        }
        enabled
    }

    /// What a press on the parent does: checks every enabled box, or unchecks them when they all
    /// are checked. A disabled box keeps its state.
    ///
    /// Pass every box of the group, also while a filter hides some: a checked key that no row
    /// holds is dropped.
    pub fn toggle_all<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> bool {
        let check = boxes(rows).any(|i| !rows.disabled(i) && !self.is_checked(&rows.key(i)));
        let next: HashSet<K> = boxes(rows)
            .map(|i| (rows.disabled(i), rows.key(i)))
            .filter(|(disabled, key)| {
                if *disabled {
                    self.is_checked(key)
                } else {
                    check
                }
            })
            .map(|(_, key)| key)
            .collect();
        self.set(next)
    }
}

fn boxes<C: Collection + ?Sized>(rows: &C) -> impl Iterator<Item = usize> {
    (0..rows.len()).filter(|&i| rows.row_kind(i) == RowKind::Choice)
}
