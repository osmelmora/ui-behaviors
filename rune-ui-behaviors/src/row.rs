use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{El, col, text};
use ui_behaviors::RowKind;

use crate::keys::Keys;

/// One row, for the kit's row renderer. The kit returns the row's `El` with its visuals; the
/// adapter then adds key, role, label, selected state, position and handlers to that element,
/// so the kit sets none of those.
#[non_exhaustive]
pub struct RowView<'a, K> {
    /// The row's place among the rows, from 0, group headers and separators included. In a
    /// [`Combobox`](crate::Combobox), among the rows listed now.
    pub index: usize,
    /// The row's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the row's accessible name.
    pub label: Cow<'a, str>,
    /// What the row is ([`Collection::row_kind`](ui_behaviors::Collection::row_kind)). Draw a
    /// group header and a separator as the kit likes: the adapter reads them as the
    /// [crate docs](crate#group-headers-and-separators) say.
    pub kind: RowKind,
    /// The row is selected. In a [`Select`](crate::Select) or a [`Combobox`](crate::Combobox), it
    /// holds the value. Never for a group header or a separator.
    pub selected: bool,
    /// Virtual mode: this row is the active descendant; paint it. Native mode: always `false`,
    /// since Rune focuses the row itself and paints its focus ring. In a [`Select`](crate::Select)
    /// it is the option the keyboard last landed on; the adapter already paints the option
    /// that has focus with `focus_highlight`, which also follows the pointer. In a
    /// [`Combobox`](crate::Combobox) it is the highlighted option, from the keyboard or the
    /// pointer: paint it, since focus stays in the field and no option has a ring.
    pub active: bool,
    /// The row is disabled ([`Collection::disabled`](ui_behaviors::Collection::disabled)), so it
    /// can't be picked.
    pub disabled: bool,
}

pub(crate) type Render<S, K> = Rc<dyn for<'a> Fn(&S, &RowView<'a, K>) -> El>;

pub(crate) fn label_only<S, K>() -> Render<S, K> {
    Rc::new(|_, row| text(row.label.to_string()))
}

/// Each option's place among the options of a list, from 1, and how many there are: what a
/// reader says as "3 of 8". A group header or a separator takes no place.
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    /// How many options sit at or before each row.
    through: Vec<usize>,
}

impl Places {
    pub(crate) fn of(len: usize, kind: impl Fn(usize) -> RowKind) -> Self {
        let mut options = 0;
        let through = (0..len)
            .map(|index| {
                options += usize::from(kind(index) == RowKind::Choice);
                options
            })
            .collect();
        Places { through }
    }

    /// Option `index`'s place and the options' count.
    pub(crate) fn of_option(&self, index: usize) -> (usize, usize) {
        let count = self.through.last().copied().unwrap_or_default();
        (self.through[index], count)
    }
}

/// The element for one row, by its kind. The adapter adds an option's focus, height and
/// handlers.
pub(crate) fn row<K: Display>(row: El, keys: Keys, view: &RowView<'_, K>, places: &Places) -> El {
    let row = row.key(keys.row(view.key));
    match view.kind {
        RowKind::Choice => {
            let (position, size) = places.of_option(view.index);
            row.role("option")
                .label(view.label.to_string())
                .disabled(view.disabled)
                .focus_selected(view.selected)
                .position_in_set(position, size)
        }
        // The header's words are the group's name or the heading, said once.
        RowKind::GroupHeader | RowKind::Separator => row.a11y_hidden(),
    }
}

/// A virtual list's row for a group header: a `heading` named by its label, around the kit's
/// visuals, which would read the label a second time.
pub(crate) fn heading<K: Display>(row: El, keys: Keys, view: &RowView<'_, K>) -> El {
    col()
        .key(keys.row(view.key))
        .role("heading")
        .label(view.label.to_string())
        .w_full()
        .child(row.a11y_hidden())
}

/// One row of a list that mounts every row, by what it is to the rows around it.
pub(crate) enum Mounted<K> {
    /// It joins the group open above it, if any.
    Option(El),
    /// It opens a group, named by its label, that the options after it join.
    Header { key: K, label: String, row: El },
    /// It closes the group open above it.
    Separator(El),
}

impl<K: Clone> Mounted<K> {
    pub(crate) fn of(kind: RowKind, key: &K, label: &str, row: El) -> Self {
        match kind {
            RowKind::Choice => Mounted::Option(row),
            RowKind::GroupHeader => Mounted::Header {
                key: key.clone(),
                label: label.to_owned(),
                row,
            },
            RowKind::Separator => Mounted::Separator(row),
        }
    }
}

/// The rows of a list that mounts every row, each group header and the options after it, up
/// to the next header or separator, in a `group` named by the header's label.
pub(crate) fn in_groups<K: Display>(
    keys: Keys,
    rows: impl IntoIterator<Item = Mounted<K>>,
) -> Vec<El> {
    let mut out = Vec::new();
    let mut group: Option<El> = None;
    for row in rows {
        match (row, group.take()) {
            (Mounted::Option(row), Some(open)) => group = Some(open.child(row)),
            (Mounted::Option(row), None) => out.push(row),
            (Mounted::Header { key, label, row }, closed) => {
                out.extend(closed);
                let named = col().w_full().key(keys.group(&key)).role("group");
                group = Some(named.label(label).child(row));
            }
            (Mounted::Separator(row), closed) => {
                out.extend(closed);
                out.push(row);
            }
        }
    }
    out.extend(group);
    out
}
