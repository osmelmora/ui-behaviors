use std::collections::HashSet;
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Load {
    Idle,
    Loading,
    Failed,
}

/// In-flight loads and failures.
///
/// Invariant: `failed` and in-flight are disjoint.
#[derive(Clone, Debug)]
pub(crate) struct Loads<K> {
    in_flight: HashSet<K>,
    failed: HashSet<K>,
}

impl<K> Default for Loads<K> {
    fn default() -> Self {
        Loads {
            in_flight: HashSet::new(),
            failed: HashSet::new(),
        }
    }
}

impl<K: Eq + Hash> Loads<K> {
    pub(crate) fn state(&self, key: &K) -> Load {
        if self.in_flight.contains(key) {
            Load::Loading
        } else if self.failed.contains(key) {
            Load::Failed
        } else {
            Load::Idle
        }
    }
}
