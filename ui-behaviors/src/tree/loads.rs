use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LOAD_ID: AtomicU64 = AtomicU64::new(1);

/// One load of a branch's children, minted when an expand finds the branch
/// [`Kind::Unloaded`](super::Kind::Unloaded). Only the tree mints one, and only the newest load
/// of a branch is current: a result for any other (a duplicate, a load an explicit collapse
/// revoked, a branch the app removed or disabled) is refused before the app installs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LoadId(u64);

/// The host's work: list `key`'s children, then hand the result back through
/// [`Tree::accepts`](super::Tree::accepts) and [`Input::Finish`](super::Input::Finish).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadRequest<K> {
    /// The load's token: hand it to [`Tree::accepts`](super::Tree::accepts) when the load ends.
    pub id: LoadId,
    /// The branch whose children to list.
    pub key: K,
}

/// How a load ended, as the app reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// The children are listed in the outline now.
    Ok,
    /// Nothing changed in the outline. The row reads failed until the next explicit expand,
    /// which loads again.
    Failed,
}

/// A load the tree still wants, checked against the outline before the app installs its
/// children. Only [`Tree::accepts`](super::Tree::accepts) makes one, so
/// [`Input::Finish`](super::Input::Finish) can't be built for a stale result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted<K> {
    pub(crate) id: LoadId,
    pub(crate) key: K,
}

impl<K> Accepted<K> {
    /// The branch whose children to install.
    pub fn key(&self) -> &K {
        &self.key
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Load {
    Idle,
    Loading,
    Failed,
}

/// How far an open reaches, and who asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Open {
    One,
    Deep,
    /// A branch below a deep open: its load says nothing when it starts, and a collapse above
    /// it revokes it.
    ByDeepIntent,
}

impl Open {
    pub(crate) fn deep(self) -> bool {
        self != Open::One
    }

    /// Two asks for one load: deep when either is, by deep intent only when both are.
    fn join(self, other: Open) -> Open {
        match (self, other) {
            (Open::One, Open::One) => Open::One,
            (Open::ByDeepIntent, Open::ByDeepIntent) => Open::ByDeepIntent,
            _ => Open::Deep,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct InFlight {
    pub id: LoadId,
    pub open: Open,
}

#[derive(Clone, Copy, Debug)]
enum Branch {
    InFlight(InFlight),
    Failed,
}

/// A current load that ended.
pub(crate) struct Landed<K> {
    pub key: K,
    pub open: Open,
    pub step_into: bool,
}

/// `step_into` names an in-flight load or nothing.
#[derive(Clone, Debug)]
pub(crate) struct Loads<K> {
    branches: HashMap<K, Branch>,
    step_into: Option<LoadId>,
}

impl<K> Default for Loads<K> {
    fn default() -> Self {
        Loads {
            branches: HashMap::new(),
            step_into: None,
        }
    }
}

impl<K: Clone + Eq + Hash> Loads<K> {
    pub(crate) fn state(&self, key: &K) -> Load {
        match self.branches.get(key) {
            None => Load::Idle,
            Some(Branch::InFlight(_)) => Load::Loading,
            Some(Branch::Failed) => Load::Failed,
        }
    }

    pub(crate) fn failed(&self, key: &K) -> bool {
        matches!(self.branches.get(key), Some(Branch::Failed))
    }

    pub(crate) fn start(&mut self, key: &K, open: Open) -> Option<LoadRequest<K>> {
        if let Some(Branch::InFlight(load)) = self.branches.get_mut(key) {
            load.open = load.open.join(open);
            return None;
        }
        let id = LoadId(NEXT_LOAD_ID.fetch_add(1, Ordering::Relaxed));
        self.branches
            .insert(key.clone(), Branch::InFlight(InFlight { id, open }));
        Some(LoadRequest {
            id,
            key: key.clone(),
        })
    }

    pub(crate) fn key_of(&self, id: LoadId) -> Option<&K> {
        self.in_flight()
            .find(|(_, load)| load.id == id)
            .map(|(key, _)| key)
    }

    pub(crate) fn land(&mut self, id: LoadId, failed: bool) -> Option<Landed<K>> {
        let (key, open) = self
            .in_flight()
            .find(|(_, load)| load.id == id)
            .map(|(key, load)| (key.clone(), load.open))?;
        if failed {
            self.branches.insert(key.clone(), Branch::Failed);
        } else {
            self.branches.remove(&key);
        }
        let step_into = self.step_into == Some(id);
        if step_into {
            self.step_into = None;
        }
        Some(Landed {
            key,
            open,
            step_into,
        })
    }

    pub(crate) fn revoke(&mut self, key: &K) -> bool {
        let Some(Branch::InFlight(load)) = self.branches.get(key) else {
            return false;
        };
        if self.step_into == Some(load.id) {
            self.step_into = None;
        }
        self.branches.remove(key);
        true
    }

    pub(crate) fn in_flight(&self) -> impl Iterator<Item = (&K, &InFlight)> {
        self.branches
            .iter()
            .filter_map(|(key, branch)| match branch {
                Branch::InFlight(load) => Some((key, load)),
                Branch::Failed => None,
            })
    }

    pub(crate) fn end_deep(&mut self, key: &K) {
        if let Some(Branch::InFlight(load)) = self.branches.get_mut(key)
            && load.open == Open::Deep
        {
            load.open = Open::One;
        }
    }

    pub(crate) fn want_step_into(&mut self, key: &K) {
        self.step_into = match self.branches.get(key) {
            Some(Branch::InFlight(load)) => Some(load.id),
            _ => None,
        };
    }

    pub(crate) fn forget_step_into(&mut self) -> bool {
        self.step_into.take().is_some()
    }
}
