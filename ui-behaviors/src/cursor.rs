use crate::Collection;
use crate::nav::{self, Disabled};

/// The row a flat list's keys act on, remembered by key.
///
/// It holds a key and the index the row last had. The index is a hint for recovery and never
/// binds the cursor to old rows. A cursor always holds a row, so a widget stores
/// `Option<Cursor<K>>` for "no row yet".
///
/// [`Cursor::index_in`] resolves it against the rows as they are now. A row that moved is
/// followed. When the app removed the row, disabled it under [`Disabled::Skip`], or turned it
/// into a group header or a separator, the cursor goes to the first row at or after a start
/// index that takes it, else the nearest one before. The start is the row's index now, or its
/// last index when the row is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor<K> {
    key: K,
    last_index: usize,
}

impl<K> Cursor<K> {
    /// A cursor on the row holding `key`. `None` when no row holds it, when the row is a group
    /// header or a separator, or when it is disabled under [`Disabled::Skip`].
    pub fn at<C: Collection<Key = K> + ?Sized>(
        rows: &C,
        key: &K,
        disabled: Disabled,
    ) -> Option<Self> {
        let at = rows
            .index_of(key)
            .filter(|&at| nav::takes(disabled, rows, at))?;
        Some(Cursor::from_trusted_index(rows, at))
    }

    pub(crate) fn from_trusted_index<C: Collection<Key = K> + ?Sized>(rows: &C, at: usize) -> Self {
        Cursor {
            key: rows.key(at),
            last_index: at,
        }
    }

    /// The key of the row the cursor holds.
    pub fn key(&self) -> &K {
        &self.key
    }
}

impl<K: Eq> Cursor<K> {
    /// The row the cursor resolves to in `rows` now. It looks at the remembered index first,
    /// then for the key. From the row found, or from the old index clamped to the rows when the
    /// key is gone, it takes the first row forward that takes the cursor under `disabled`, else
    /// the nearest one back. `None` when no row takes it. Store [`Cursor::recovered`] to keep
    /// the result.
    pub fn index_in<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        disabled: Disabled,
    ) -> Option<usize> {
        let n = rows.len();
        let found = if self.last_index < n && rows.key(self.last_index) == self.key {
            Some(self.last_index)
        } else {
            rows.index_of(&self.key)
        };
        let i = found.unwrap_or(self.last_index).min(n.checked_sub(1)?);
        let takes = |j: &usize| nav::takes(disabled, rows, *j);
        (i..n).find(takes).or_else(|| (0..i).rev().find(takes))
    }

    /// The cursor on the row [`Cursor::index_in`] resolves to, with that row's key and index.
    /// Storing it settles the recovery, so a row inserted or enabled later can't pull the cursor
    /// back. `None` when no row takes the cursor. A second call on the same rows returns the
    /// same cursor.
    pub fn recovered<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        disabled: Disabled,
    ) -> Option<Self> {
        let at = self.index_in(rows, disabled)?;
        Some(Cursor::from_trusted_index(rows, at))
    }
}
