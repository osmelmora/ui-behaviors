use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::nav::{self, Disabled};
use crate::{Collection, Coverage, RangeMode, Selection};

#[derive(Clone, Debug)]
pub(crate) struct Many<K> {
    selection: Selection<K>,
    chosen: Vec<Chosen<K>>,
    max: Option<usize>,
}

#[derive(Clone, Debug)]
struct Chosen<K> {
    key: K,
    last_seen_label: Option<String>,
}

impl<K> Chosen<K> {
    fn label<'a, C: Collection + ?Sized>(
        &'a self,
        rows: &'a C,
        holding: Option<usize>,
    ) -> Option<Cow<'a, str>> {
        match holding {
            Some(row) => Some(rows.label(row)),
            None => self.last_seen_label.as_deref().map(Cow::Borrowed),
        }
    }
}

/// Whether a write changed the values: which keys they are, or the keys' order.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Write {
    Same,
    Changed,
}

struct ValueRow {
    place: usize,
    row: usize,
}

impl<K: Clone + Eq + Hash> Many<K> {
    pub(crate) fn new(keys: impl IntoIterator<Item = K>, max: Option<usize>) -> Self {
        let mut many = Many {
            selection: Selection::multi(false),
            chosen: Vec::new(),
            max,
        };
        let _ = many.replace(keys);
        many
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> {
        self.chosen.iter().map(|chosen| &chosen.key)
    }

    pub(crate) fn max(&self) -> Option<usize> {
        self.max
    }

    pub(crate) fn contains(&self, key: &K) -> bool {
        self.selection.stored_contains(key)
    }

    pub(crate) fn place_of(&self, key: &K) -> Option<usize> {
        self.keys().position(|held| held == key)
    }

    pub(crate) fn at(&self, place: usize) -> Option<&K> {
        self.chosen.get(place).map(|chosen| &chosen.key)
    }

    pub(crate) fn last(&self) -> Option<&K> {
        self.chosen.last().map(|chosen| &chosen.key)
    }

    pub(crate) fn blocks(&self, key: &K) -> bool {
        self.is_full() && !self.contains(key)
    }

    fn is_full(&self) -> bool {
        self.max.is_some_and(|max| self.chosen.len() >= max)
    }

    pub(crate) fn coverage<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Coverage {
        self.selection.coverage(rows)
    }

    pub(crate) fn first_enabled<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.selection.first(rows)
    }

    pub(crate) fn labels<'a, C: Collection<Key = K> + ?Sized>(
        &'a self,
        rows: &'a C,
    ) -> Vec<(&'a K, Option<Cow<'a, str>>)> {
        let mut holding = vec![None; self.chosen.len()];
        for ValueRow { place, row } in self.value_rows(rows) {
            holding[place] = Some(row);
        }
        (self.chosen.iter().zip(holding))
            .map(|(chosen, row)| (&chosen.key, chosen.label(rows, row)))
            .collect()
    }

    pub(crate) fn label<'a, C: Collection<Key = K> + ?Sized>(
        &'a self,
        rows: &'a C,
        key: &K,
    ) -> Option<Cow<'a, str>> {
        let chosen = self.chosen.iter().find(|chosen| chosen.key == *key)?;
        let row = rows.index_of(key);
        chosen.label(
            rows,
            row.filter(|&row| nav::takes(Disabled::Focus, rows, row)),
        )
    }

    pub(crate) fn set<C: Collection<Key = K> + ?Sized>(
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

    pub(crate) fn toggle<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, at: usize) -> Write {
        let adds = !self.contains(&rows.key(at));
        if adds && self.is_full() {
            return Write::Same;
        }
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

    pub(crate) fn toggle_all<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Write {
        let pickable = || (0..rows.len()).filter(|&i| nav::pickable(rows, i));
        let missing = pickable().filter(|&i| !self.contains(&rows.key(i))).count();
        let fits = self
            .max
            .is_none_or(|max| self.chosen.len() + missing <= max);
        if missing > 0 && !fits {
            return Write::Same;
        }
        if !self.selection.toggle_all(rows, RangeMode::Add) {
            return Write::Same;
        }
        let selection = &self.selection;
        self.chosen
            .retain(|chosen| selection.stored_contains(&chosen.key));
        let listed: HashSet<K> = self.keys().cloned().collect();
        for i in pickable() {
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

    pub(crate) fn remove(&mut self, key: &K) -> Write {
        if !self.contains(key) {
            return Write::Same;
        }
        self.chosen.retain(|chosen| chosen.key != *key);
        let kept: Vec<K> = self.keys().cloned().collect();
        self.selection.replace_validated(kept);
        Write::Changed
    }

    pub(crate) fn store_row_labels<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) {
        for ValueRow { place, row } in self.value_rows(rows) {
            self.chosen[place].last_seen_label = Some(rows.label(row).into_owned());
        }
    }

    pub(crate) fn replace(&mut self, keys: impl IntoIterator<Item = K>) -> Write {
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
