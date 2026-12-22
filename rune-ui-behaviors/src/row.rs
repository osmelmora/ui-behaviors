use std::borrow::Cow;
use std::fmt::Display;
use std::ops::Range;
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
    /// holds the value, or one of a multiple select's or combobox's values. Never for a group
    /// header or a separator.
    pub selected: bool,
    /// Virtual mode: this row is the active descendant; paint it. Native mode: always `false`,
    /// since Rune focuses the row itself and paints its focus ring. In a [`Select`](crate::Select)
    /// it is the option the keyboard last landed on; the adapter already paints the option
    /// that has focus with `focus_highlight`, which also follows the pointer. In a
    /// [`Combobox`](crate::Combobox) it is the highlighted option, from the keyboard or the
    /// pointer: paint it, since focus stays in the field and no option has a ring.
    pub active: bool,
    /// The row is disabled ([`Collection::disabled`](ui_behaviors::Collection::disabled)), so it
    /// can't be picked. In a multiple [`Combobox`](crate::Combobox) holding its maximum, so is an
    /// option holding no value
    /// ([`Presentation::blocked`](ui_behaviors::combobox::Presentation::blocked)).
    pub disabled: bool,
    /// The parts of `label` the typed text matched, for the kit to mark: byte ranges in order
    /// on character boundaries. Rune draws them with `text(label).spans(..)`, one
    /// [`Span`](rune::Span) per range. A [`Combobox`](crate::Combobox) fills it from
    /// [`Presentation::matched`](ui_behaviors::combobox::Presentation::matched), and it is empty
    /// in every other widget.
    pub matched: &'a [Range<usize>],
}

pub(crate) type Render<S, K> = Rc<dyn for<'a> Fn(&S, &RowView<'a, K>) -> El>;

/// How many views of rows a virtual list builds past each side of its view, and how near a side
/// the view comes before it builds more. A reader reaches only the rows built, and Rune's default
/// builds too few to read a short list whole.
pub(crate) const OVERSCAN: f32 = 2.0;
pub(crate) const OVERSCAN_EDGE: f32 = 1.75;

pub(crate) fn label_only<S, K>() -> Render<S, K> {
    Rc::new(|_, row| text(row.label.to_string()))
}

pub(crate) type Group<S> = Rc<dyn Fn(&S) -> El>;

pub(crate) fn full_width<S>() -> Group<S> {
    Rc::new(|_| col().w_full())
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    running_count: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) position: usize,
    pub(crate) size: usize,
}

impl Places {
    pub(crate) fn of(len: usize, kind: impl Fn(usize) -> RowKind) -> Self {
        let mut options = 0;
        let running_count = (0..len)
            .map(|index| {
                options += usize::from(kind(index) == RowKind::Choice);
                options
            })
            .collect();
        Places { running_count }
    }

    pub(crate) fn of_option(&self, index: usize) -> Place {
        Place {
            position: self.running_count[index],
            size: self.running_count.last().copied().unwrap_or_default(),
        }
    }
}

pub(crate) fn option<K: Display>(
    row: El,
    keys: Keys,
    view: &RowView<'_, K>,
    places: &Places,
) -> El {
    let Place { position, size } = places.of_option(view.index);
    row.key(keys.row(view.key))
        .role("option")
        .label(view.label.to_string())
        .disabled(view.disabled)
        .focus_selected(view.selected)
        .position_in_set(position, size)
}

pub(crate) fn hidden<K: Display>(row: El, keys: Keys, view: &RowView<'_, K>) -> El {
    row.key(keys.row(view.key)).a11y_hidden()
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

pub(crate) struct Header<K> {
    key: K,
    label: String,
    row: El,
}

pub(crate) enum Mounted<K> {
    Option(El),
    Header(Header<K>),
    Separator(El),
}

impl<K: Clone> Mounted<K> {
    pub(crate) fn of(kind: RowKind, key: &K, label: &str, row: El) -> Self {
        match kind {
            RowKind::Choice => Mounted::Option(row),
            RowKind::GroupHeader => Mounted::Header(Header {
                key: key.clone(),
                label: label.to_owned(),
                row,
            }),
            RowKind::Separator => Mounted::Separator(row),
        }
    }
}

enum Open<K> {
    Nothing,
    HeaderAwaitingOption(Header<K>),
    Group(El),
}

impl<K> Open<K> {
    fn close_into(self, out: &mut Vec<El>) {
        match self {
            Open::Nothing => {}
            Open::HeaderAwaitingOption(header) => out.push(header.row),
            Open::Group(group) => out.push(group),
        }
    }
}

pub(crate) fn in_groups<K: Display>(
    keys: Keys,
    container: impl Fn() -> El,
    rows: impl IntoIterator<Item = Mounted<K>>,
) -> Vec<El> {
    let mut out = Vec::new();
    let mut open = Open::Nothing;
    for row in rows {
        open = match (row, open) {
            (Mounted::Option(row), Open::Nothing) => {
                out.push(row);
                Open::Nothing
            }
            (Mounted::Option(row), Open::Group(group)) => Open::Group(group.child(row)),
            (Mounted::Option(row), Open::HeaderAwaitingOption(header)) => {
                let group = container().key(keys.group(&header.key)).role("group");
                Open::Group(group.label(header.label).child(header.row).child(row))
            }
            (Mounted::Header(header), open) => {
                open.close_into(&mut out);
                Open::HeaderAwaitingOption(header)
            }
            (Mounted::Separator(row), open) => {
                open.close_into(&mut out);
                out.push(row);
                Open::Nothing
            }
        };
    }
    open.close_into(&mut out);
    out
}
