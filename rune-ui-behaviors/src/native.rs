use std::fmt::{Debug, Display};
use std::hash::Hash;

use rune::{Cx, El, ScrollSpec, Tx};
use ui_behaviors::{Collection, RowKind};

use crate::keys::Keys;
use crate::lens::Lens;
use crate::row::{self, Mounted, Places, Render, RowView};

/// A native listbox's state: its selection only. Rune owns focus, so there is no active row
/// to mirror, and the type cannot hold what core can't honour: multi-selection, clamping or
/// another typeahead timeout. Use [`VirtualListbox`](crate::VirtualListbox) for those.
#[derive(Clone, Debug)]
pub struct NativeState<K>(Mode<K>);

#[derive(Clone, Debug)]
enum Mode<K> {
    None,
    Single {
        selected: Option<K>,
        follows_focus: bool,
    },
}

impl<K: Clone + Eq + Hash + Debug> NativeState<K> {
    /// No selection: a list of actions.
    pub fn none() -> Self {
        NativeState(Mode::None)
    }

    /// At most one selected row. With `follows_focus`, core's arrows and type-select press the
    /// row they land on, which selects it.
    pub fn single(selected: Option<K>, follows_focus: bool) -> Self {
        NativeState(Mode::Single {
            selected,
            follows_focus,
        })
    }

    /// The selected row in `rows` now. A deleted or disabled row is not selected, nor is a
    /// group header or a separator.
    pub fn selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        match &self.0 {
            Mode::None => None,
            Mode::Single { selected, .. } => selected
                .as_ref()
                .and_then(|key| rows.index_of(key))
                .filter(|&i| rows.row_kind(i) == RowKind::Choice && !rows.disabled(i)),
        }
    }

    fn select(&mut self, key: K) {
        if let Mode::Single { selected, .. } = &mut self.0 {
            *selected = Some(key);
        }
    }

    fn follows_focus(&self) -> bool {
        matches!(
            self.0,
            Mode::Single {
                follows_focus: true,
                ..
            }
        )
    }
}

/// A listbox over the rows `C` in the app's root state `S`, every row mounted. For short
/// lists: Rune core handles arrows, Home/End, paging, wrapping, one-second type-select and
/// Space/Return over mounted rows. The adapter registers no key handler; it marks the
/// selected row and selects a row when core or the pointer presses it.
///
/// A group header's options sit in a `group` it names, and a separator is never read, as the
/// [crate docs](crate#group-headers-and-separators) say. Neither takes focus, so core's keys and
/// type-select pass over both.
pub struct NativeListbox<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, NativeState<C::Key>>,
    render: Render<S, C::Key>,
}

impl<S: 'static, C> NativeListbox<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the listbox element and prefixes its rows' keys; unique in the window.
    pub fn new(scope: &'static str, lens: Lens<S, C, NativeState<C::Key>>) -> Self {
        NativeListbox {
            keys: Keys::new(scope),
            lens,
            render: row::label_only(),
        }
    }

    /// The kit's visuals for one row. Default: the label as text.
    pub fn row(mut self, render: impl Fn(&S, &RowView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = std::rc::Rc::new(render);
        self
    }

    /// The listbox element: `host` (the kit's sized container) as the scroll viewport core
    /// pages by, with the listbox's role, name, focus group and rows. `cx` pins `S` to the
    /// view's root state.
    pub fn view(&self, s: &S, _cx: &Cx<S>, host: El, name: &str) -> El {
        let (rows, state) = (self.lens.read)(s);
        let (keys, lens) = (self.keys, self.lens);
        let selected = state.selected(rows);
        let len = rows.len();
        let host = host
            .key(keys.owner())
            .role("listbox")
            .label(name)
            .focus_group()
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        let host = if state.follows_focus() {
            host.focus_follows()
        } else {
            host
        };
        let places = Places::of(len, |i| rows.row_kind(i));
        let built = (0..len).map(|i| {
            let key = rows.key(i);
            let view = RowView {
                index: i,
                key: &key,
                label: rows.label(i),
                kind: rows.row_kind(i),
                selected: selected == Some(i),
                active: false,
                disabled: rows.disabled(i),
            };
            let row = row::row((self.render)(s, &view), keys, &view, &places);
            let picks = view.kind == RowKind::Choice && !view.disabled;
            let row = match picks {
                true => {
                    let picked = key.clone();
                    row.focusable(true)
                        .on_press_tx(move |s: &mut S, _: &mut Tx| {
                            (lens.split)(s).1.select(picked.clone())
                        })
                }
                false => row.focusable(false),
            };
            Mounted::of(view.kind, &key, &view.label, row)
        });
        host.children(row::in_groups(keys, built.collect::<Vec<_>>()))
    }
}
