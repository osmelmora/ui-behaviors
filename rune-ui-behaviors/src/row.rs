use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{El, text};

use crate::keys::Keys;

/// One row, for the kit's row renderer. The kit returns the row's `El` with its visuals; the
/// adapter then adds key, role, label, selected state, position and handlers to that element,
/// so the kit sets none of those.
#[non_exhaustive]
pub struct RowView<'a, K> {
    /// The row's place among the rows, from 0. In a [`Combobox`](crate::Combobox), among the
    /// options listed now.
    pub index: usize,
    /// The row's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the row's accessible name.
    pub label: Cow<'a, str>,
    /// The row is selected. In a [`Select`](crate::Select) or a [`Combobox`](crate::Combobox), it
    /// holds the value.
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

pub(crate) fn option<K: Display>(row: El, keys: Keys, view: &RowView<'_, K>, len: usize) -> El {
    row.key(keys.row(view.key))
        .role("option")
        .label(view.label.to_string())
        .disabled(view.disabled)
        .focus_selected(view.selected)
        .position_in_set(view.index + 1, len)
}
