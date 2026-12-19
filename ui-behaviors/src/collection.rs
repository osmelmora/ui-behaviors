use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Debug};
use std::hash::Hash;

/// App-owned rows in display order, read by index on every call.
///
/// Behaviors never store rows or an index of them. They store [`Collection::Key`]s and
/// resolve them against the collection as it is now, so inserting, removing, filtering or
/// sorting rows needs no notification. A combobox also keeps its chosen option's label.
///
/// Laws, checked by [`audit`]: keys are unique, and `index_of(&key(i)) == Some(i)` for every
/// `i < len()`. Callers in this crate only pass `index < len()`.
///
/// For a `Vec<T>` or `[T]`, implement [`Item`] on `T` instead.
pub trait Collection {
    /// Stable identity of a row across inserts, removals and sorts. Cheap to clone and hash.
    type Key: Clone + Eq + Hash + Debug;

    /// How many rows there are now.
    fn len(&self) -> usize;

    /// Whether there are no rows.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The key of the row at `index`.
    fn key(&self, index: usize) -> Self::Key;

    /// What typeahead matches and what a reader hears.
    fn label(&self, index: usize) -> Cow<'_, str>;

    /// A disabled row can't be picked. A listbox and a select skip it in navigation and
    /// typeahead, and a listbox never reads it as selected. A menu still focuses it.
    fn disabled(&self, index: usize) -> bool {
        let _ = index;
        false
    }

    /// What row `index` is. Every widget passes over a [`RowKind::GroupHeader`] or a
    /// [`RowKind::Separator`] row: a key, typeahead or the pointer never highlights or focuses
    /// it, and it is never selected or activated. The default is [`RowKind::Choice`].
    fn row_kind(&self, index: usize) -> RowKind {
        let _ = index;
        RowKind::Choice
    }

    /// Whether the rows answer an earlier text than the one asked for now, as loaded options
    /// do while the new text's first page loads. A [free-text](crate::combobox::Combobox::free_text)
    /// combobox highlights none of them on its own, so Enter submits the text and not a
    /// suggestion for older text. The default is false.
    fn is_stale(&self) -> bool {
        false
    }

    /// The row holding `key` now. The default scans; override it when the collection keeps an
    /// index.
    fn index_of(&self, key: &Self::Key) -> Option<usize> {
        (0..self.len()).find(|&i| self.key(i) == *key)
    }
}

/// One row of a plain `Vec<T>` or `[T]`, which then is a [`Collection`] with no conversion.
pub trait Item {
    /// Stable identity of the row, as [`Collection::Key`].
    type Key: Clone + Eq + Hash + Debug;
    /// The row's key, unique in its list.
    fn key(&self) -> Self::Key;
    /// What typeahead matches and what a reader hears.
    fn label(&self) -> &str;
    /// Whether the row can't be picked, as [`Collection::disabled`] says.
    fn disabled(&self) -> bool {
        false
    }
    /// What the row is, as [`Collection::row_kind`] says.
    fn row_kind(&self) -> RowKind {
        RowKind::Choice
    }
}

/// What a row of a [`Collection`] is. Only a [`RowKind::Choice`] row takes the highlight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowKind {
    /// A row the user can highlight and pick: an option, a menu item, a tab.
    #[default]
    Choice,
    /// The label of the rows that follow it, up to the next header or separator.
    GroupHeader,
    /// A line between two rows.
    Separator,
}

impl<T: Item> Collection for [T] {
    type Key = T::Key;

    fn len(&self) -> usize {
        <[T]>::len(self)
    }

    fn key(&self, index: usize) -> T::Key {
        self[index].key()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self[index].label())
    }

    fn disabled(&self, index: usize) -> bool {
        self[index].disabled()
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self[index].row_kind()
    }
}

impl<T: Item> Collection for Vec<T> {
    type Key = T::Key;

    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn key(&self, index: usize) -> T::Key {
        self[index].key()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self[index].label())
    }

    fn disabled(&self, index: usize) -> bool {
        self[index].disabled()
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self[index].row_kind()
    }
}

/// A broken [`Collection`] law.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CollectionError<K> {
    /// Two rows hold the same key.
    DuplicateKey {
        /// The key they share.
        key: K,
        /// The index of the first row that holds it.
        first: usize,
        /// The index of the next row that holds it.
        second: usize,
    },
    /// `index_of(&key(index))` returned `found` instead of `Some(index)`.
    BrokenIndex {
        /// The row whose key was looked up.
        index: usize,
        /// What `index_of` returned.
        found: Option<usize>,
    },
}

impl<K: Debug> fmt::Display for CollectionError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CollectionError::DuplicateKey { key, first, second } => {
                write!(f, "key {key:?} is on rows {first} and {second}")
            }
            CollectionError::BrokenIndex { index, found } => {
                write!(f, "index_of(key({index})) is {found:?}")
            }
        }
    }
}

impl<K: Debug> std::error::Error for CollectionError<K> {}

/// Checks the [`Collection`] laws. For tests, and for apps that ingest rows from
/// outside; behaviors trust the laws and never check them per call.
pub fn audit<C: Collection + ?Sized>(rows: &C) -> Result<(), CollectionError<C::Key>> {
    let mut seen = HashMap::with_capacity(rows.len());
    for i in 0..rows.len() {
        if let Some(first) = seen.insert(rows.key(i), i) {
            return Err(CollectionError::DuplicateKey {
                key: rows.key(i),
                first,
                second: i,
            });
        }
    }
    for index in 0..rows.len() {
        let found = rows.index_of(&rows.key(index));
        if found != Some(index) {
            return Err(CollectionError::BrokenIndex { index, found });
        }
    }
    Ok(())
}
