use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::{self, Debug};
use std::hash::Hash;

/// The app's hierarchy, read by key on every call: [`Collection`](crate::Collection)'s
/// counterpart for an outline.
///
/// The tree stores keys, never items: which branches are expanded, the selection, the active
/// row and in-flight loads. It re-reads the outline on every call, so the app may insert,
/// remove, move, rename or disable rows between calls with no notification. Keep an index by
/// key (a `HashMap<K, Node>` with each node's parent and child keys): [`Outline::children`]
/// runs once per expanded visible row, and [`Outline::parent`] once per level of a hidden row's
/// ancestry.
///
/// Laws, checked by [`audit`]: keys are unique across the whole outline, every key listed in
/// `children(p)` has `parent(key) == p`, and no key is its own ancestor. The tree trusts the
/// laws and never checks them per call; a broken outline shows each key once at most.
pub trait Outline {
    /// Stable identity of a row across inserts, removals, moves and renames. Cheap to clone
    /// and hash.
    type Key: Clone + Eq + Hash + Debug;

    /// The children of `parent` in display order; `None` names the top level. Empty for a
    /// leaf, for an empty branch, and for a branch whose children aren't loaded yet.
    fn children(&self, parent: Option<&Self::Key>) -> &[Self::Key];

    /// The row `key` is nested in: `None` at the top level, and for a key the outline doesn't
    /// hold.
    fn parent(&self, key: &Self::Key) -> Option<Self::Key>;

    /// What typeahead matches and what a reader hears.
    fn label(&self, key: &Self::Key) -> Cow<'_, str>;

    /// A disabled row takes focus and navigation, but nothing selects, expands, collapses,
    /// loads or activates it: no key, press, assistive-technology action or app input.
    fn disabled(&self, key: &Self::Key) -> bool {
        let _ = key;
        false
    }

    /// Whether `key` is a leaf, a branch with its children listed, or a branch whose children
    /// the app loads on first expand. Default: a branch when it has children. Override it for
    /// empty folders ([`Kind::Branch`]) and lazy ones ([`Kind::Unloaded`]).
    fn kind(&self, key: &Self::Key) -> Kind {
        if self.children(Some(key)).is_empty() {
            Kind::Leaf
        } else {
            Kind::Branch
        }
    }
}

/// What a row is, as the app knows it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A row with no children: nothing expands it.
    Leaf,
    /// Its children are listed, possibly none: an empty folder.
    Branch,
    /// Its children come from the app's loader on first expand. Once the app lists them it
    /// reports [`Kind::Branch`].
    Unloaded,
}

/// A broken [`Outline`] law.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutlineError<K> {
    /// `key` is listed under two parents, twice under one, or under its own descendant.
    DuplicateKey {
        /// The key the walk met a second time.
        key: K,
    },
    /// `key` is listed under `listed_under` but says its parent is `parent`.
    WrongParent {
        /// The key whose parent disagrees with where it is listed.
        key: K,
        /// The row whose children list it, `None` for the top level.
        listed_under: Option<K>,
        /// What [`Outline::parent`] returns for it.
        parent: Option<K>,
    },
}

impl<K: Debug> fmt::Display for OutlineError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutlineError::DuplicateKey { key } => write!(f, "key {key:?} is listed twice"),
            OutlineError::WrongParent {
                key,
                listed_under,
                parent,
            } => write!(
                f,
                "key {key:?} is listed under {listed_under:?} but its parent is {parent:?}"
            ),
        }
    }
}

impl<K: Debug> std::error::Error for OutlineError<K> {}

type Listed<'o, K> = (Option<&'o K>, &'o [K]);

/// Checks the [`Outline`] laws over every row, expanded or not. For tests, and for apps that
/// ingest a hierarchy from outside. A cycle shows up as a duplicate key: the walk meets a key
/// it already listed.
pub fn audit<O: Outline + ?Sized>(outline: &O) -> Result<(), OutlineError<O::Key>> {
    let mut seen = HashSet::new();
    let mut stack: Vec<Listed<'_, O::Key>> = vec![(None, outline.children(None))];
    while let Some((listed_under, children)) = stack.pop() {
        for key in children {
            if !seen.insert(key) {
                return Err(OutlineError::DuplicateKey { key: key.clone() });
            }
            let parent = outline.parent(key);
            if parent.as_ref() != listed_under {
                return Err(OutlineError::WrongParent {
                    key: key.clone(),
                    listed_under: listed_under.cloned(),
                    parent,
                });
            }
            stack.push((Some(key), outline.children(Some(key))));
        }
    }
    Ok(())
}
