use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::nav::{self, Disabled};
use crate::{Collection, Coverage, RangeMode, Selection};

#[derive(Clone, Debug)]
pub(super) struct Many<K> {
    selection: Selection<K>,
    chosen: Vec<Chosen<K>>,
}

#[derive(Clone, Debug)]
struct Chosen<K> {
    key: K,
    last_seen_label: Option<String>,
}

/// Whether a write changed the values: which keys they are, or the keys' order.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Write {
    Same,
    Changed,
}

struct ValueRow {
    place: usize,
    row: usize,
}

impl<K: Clone + Eq + Hash> Many<K> {
    pub(super) fn new(keys: impl IntoIterator<Item = K>) -> Self {
        let mut many = Many {
            selection: Selection::multi(false),
            chosen: Vec::new(),
        };
        let _ = many.replace(keys);
        many
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &K> {
        self.chosen.iter().map(|chosen| &chosen.key)
    }

    pub(super) fn contains(&self, key: &K) -> bool {
        self.selection.stored_contains(key)
    }

    pub(super) fn coverage<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Coverage {
        self.selection.coverage(rows)
    }

    pub(super) fn first_enabled<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.selection.first(rows)
    }

    pub(super) fn labels<'a, C: Collection<Key = K> + ?Sized>(
        &'a self,
        rows: &'a C,
    ) -> Vec<(&'a K, Option<Cow<'a, str>>)> {
        let mut labels: Vec<_> = (self.chosen.iter())
            .map(|chosen| {
                let seen = chosen.last_seen_label.as_deref().map(Cow::Borrowed);
                (&chosen.key, seen)
            })
            .collect();
        for ValueRow { place, row } in self.value_rows(rows) {
            labels[place].1 = Some(rows.label(row));
        }
        labels
    }

    pub(super) fn set<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        keys: impl IntoIterator<Item = K>,
    ) -> Write {
        let write = self.replace(keys);
        if write == Write::Changed {
            self.store_row_labels(rows);
        }
        write
    }

    pub(super) fn toggle<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, at: usize) -> Write {
        if !self.selection.toggle_at(rows, at) {
            return Write::Same;
        }
        let key = rows.key(at);
        if self.selection.stored_contains(&key) {
            self.chosen.push(Chosen {
                key,
                last_seen_label: None,
            });
        } else {
            self.chosen.retain(|chosen| chosen.key != key);
        }
        self.store_row_labels(rows);
        Write::Changed
    }

    pub(super) fn toggle_all<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Write {
        if !self.selection.toggle_all(rows, RangeMode::Add) {
            return Write::Same;
        }
        let selection = &self.selection;
        self.chosen
            .retain(|chosen| selection.stored_contains(&chosen.key));
        let listed: HashSet<K> = self.keys().cloned().collect();
        for i in (0..rows.len()).filter(|&i| nav::pickable(rows, i)) {
            let key = rows.key(i);
            if selection.stored_contains(&key) && !listed.contains(&key) {
                self.chosen.push(Chosen {
                    key,
                    last_seen_label: None,
                });
            }
        }
        self.store_row_labels(rows);
        Write::Changed
    }

    pub(super) fn store_row_labels<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) {
        for ValueRow { place, row } in self.value_rows(rows) {
            self.chosen[place].last_seen_label = Some(rows.label(row).into_owned());
        }
    }

    fn replace(&mut self, keys: impl IntoIterator<Item = K>) -> Write {
        let mut seen = HashSet::new();
        let keys: Vec<K> = keys
            .into_iter()
            .filter(|key| seen.insert(key.clone()))
            .collect();
        if keys.iter().eq(self.keys()) {
            return Write::Same;
        }
        let mut labels: HashMap<K, Option<String>> = (self.chosen.drain(..))
            .map(|chosen| (chosen.key, chosen.last_seen_label))
            .collect();
        self.selection.replace_validated(keys.iter().cloned());
        self.chosen = keys
            .into_iter()
            .map(|key| Chosen {
                last_seen_label: labels.remove(&key).flatten(),
                key,
            })
            .collect();
        Write::Changed
    }

    fn value_rows<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<ValueRow> {
        let place: HashMap<&K, usize> = (self.keys().enumerate())
            .map(|(place, key)| (key, place))
            .collect();
        (0..rows.len())
            .filter(|&row| nav::takes(Disabled::Focus, rows, row))
            .filter_map(|row| {
                let &place = place.get(&rows.key(row))?;
                Some(ValueRow { place, row })
            })
            .collect()
    }
}
