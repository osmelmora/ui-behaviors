//! A virtual listbox: one focus stop over `virtual_rows`, every key handled by `behaviors`.

use std::borrow::Cow;
use std::fmt::Display;
use std::num::NonZeroUsize;

use behaviors::{
    ActivationSelection, Announcement, Collection, Effect, Input, ListTarget, Listbox,
};
use rune::{Cx, El, GrowthSpec, KeyEvent, LiveRegion, ScrollSpec, Tx, col};

use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::row::{self, Render, RowView};

/// A fixed row height, the unit PageUp and PageDown move by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowHeight(f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvalidRowHeight(pub f32);

impl RowHeight {
    /// A height in points, finite and positive.
    pub fn fixed(points: f32) -> Result<Self, InvalidRowHeight> {
        if points.is_finite() && points > 0.0 {
            Ok(RowHeight(points))
        } else {
            Err(InvalidRowHeight(points))
        }
    }

    pub fn points(self) -> f32 {
        self.0
    }

    /// Rows a page moves: the rows that fit the viewport, less one kept in view, at least one.
    /// A row fits within Rune's half-point tolerance, so this is the farthest fully visible row
    /// Rune core's native paging lands on.
    fn page_stride(self, viewport: Option<f32>) -> NonZeroUsize {
        let fit = viewport.map_or(0.0, |h| ((h + 0.5) / self.0).floor()) as usize;
        NonZeroUsize::new(fit.saturating_sub(1)).unwrap_or(NonZeroUsize::MIN)
    }
}

/// A listbox over the rows `C` in the app's root state `S`, with its state a
/// [`Listbox`](behaviors::Listbox) the app stores. A cheap descriptor: build it where needed,
/// in `view` and in the app's `poll`.
///
/// The listbox element is the one Tab stop and its own scroll viewport; rows are not
/// focusable. Its `focus_group` exists only so Rune reports unselected rows as unselected:
/// the focused node is the listbox itself, so core group navigation never runs.
pub struct VirtualListbox<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, Listbox<C::Key>>,
    row_height: RowHeight,
    revision: Option<fn(&S) -> u64>,
    render: Render<S, C::Key>,
}

impl<S: 'static, C> VirtualListbox<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the listbox element and prefixes its rows' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        lens: Lens<S, C, Listbox<C::Key>>,
        row_height: RowHeight,
    ) -> Self {
        VirtualListbox {
            keys: Keys::new(scope),
            lens,
            row_height,
            revision: None,
            render: row::label_only(),
        }
    }

    /// The kit's visuals for one row, `row_height` tall. Default: the label as text.
    pub fn row(mut self, render: impl Fn(&S, &RowView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = std::rc::Rc::new(render);
        self
    }

    /// A number that changes whenever rows are reordered or replaced at the same length
    /// (`El::virtual_rows_version`). Without it Rune reads every row's key each commit.
    pub fn revision(mut self, revision: fn(&S) -> u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// The listbox element: `host` (the kit's sized container) with the listbox's role, name,
    /// focus, keys and rows. `cx` is the view's; it reads the viewport height for paging.
    pub fn view(&self, s: &S, cx: &Cx<S>, host: El, name: &str) -> El {
        let (rows, list) = (self.lens.read)(s);
        let (keys, lens) = (self.keys, self.lens);
        let active = list.active(rows).map(|i| rows.key(i));
        let stride = self
            .row_height
            .page_stride(cx.layout_size(keys.owner()).map(|[_, h]| h));
        let build = row_builder(lens, keys, active.clone(), self.render.clone());
        let mut stack = col()
            .key(keys.stack())
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                rows.len(),
                self.row_height.points(),
                move |s: &S, i| Cow::Owned(keys.row(&(lens.read)(s).0.key(i))),
                build,
            );
        if let Some(revision) = self.revision {
            stack = stack.virtual_rows_version(revision(s));
        }
        let host = host
            .key(keys.owner())
            .role("listbox")
            .label(name)
            .focusable(true)
            .focus_group()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                let (rows, list) = (lens.split)(s);
                let out = list.on_key(rows, &press, stride);
                let wake = list.next_wake();
                carry_out(tx, keys, out.effects);
                if let Some(due) = wake {
                    tx.wake_at(due);
                }
                out.handled
            })
            .child(stack);
        match active {
            Some(key) => host.active_descendant(keys.row(&key)),
            None => host,
        }
    }

    /// Call from the app's one `poll` (Rune allows one): clears an expired typeahead query and
    /// re-arms the wake. Returns whether state changed.
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let (rows, list) = (self.lens.split)(s);
        let out = list.apply(rows, Input::Tick(now));
        if let Some(due) = list.next_wake() {
            tx.wake_at(due);
        }
        out.changes.any()
    }
}

/// `virtual_rows`' builder, run at layout time for the mounted window only. Handlers capture
/// the row's key, never its index.
fn row_builder<S: 'static, C>(
    lens: Lens<S, C, Listbox<C::Key>>,
    keys: Keys,
    active: Option<C::Key>,
    render: Render<S, C::Key>,
) -> impl Fn(&S, usize) -> El + 'static
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    move |s: &S, i: usize| {
        let (rows, list) = (lens.read)(s);
        let key = rows.key(i);
        let view = RowView {
            index: i,
            key: &key,
            label: rows.label(i),
            selected: list.is_selected(rows, i),
            active: active.as_ref() == Some(&key),
            disabled: rows.disabled(i),
        };
        let option = row::option(render(s, &view), keys, &view, rows.len()).focusable(false);
        if view.disabled {
            return option;
        }
        let key = key.clone();
        option.on_press_tx(move |s: &mut S, tx: &mut Tx| {
            let gesture = ActivationSelection::from_pointer(keys::mods(tx.mods()));
            let (rows, list) = (lens.split)(s);
            let out = list.apply(
                rows,
                Input::Activate {
                    key: key.clone(),
                    gesture,
                },
            );
            carry_out(tx, keys, out.effects);
        })
    }
}

fn carry_out<K: Display>(tx: &mut Tx, keys: Keys, effects: Vec<Effect<ListTarget<K>>>) {
    for effect in effects {
        match effect {
            Effect::Reveal {
                target: ListTarget::Item(key),
            } => tx.scroll_into_view_in(keys.owner(), keys.row(&key)),
            Effect::Reveal {
                target: ListTarget::Owner,
            } => tx.scroll_into_view(keys.owner()),
            // Rows are never focusable: focus for an item goes to the listbox.
            Effect::Focus { visible, .. } => tx.focus(keys.owner(), visible),
            Effect::Announce(Announcement::SelectedCount(n)) => {
                tx.announce(format!("{n} selected"), LiveRegion::Polite)
            }
            _ => {}
        }
    }
}
