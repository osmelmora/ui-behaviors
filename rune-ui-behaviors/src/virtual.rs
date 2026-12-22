use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rune::{Cx, El, GrowthSpec, KeyEvent, LiveRegion, ScrollSpec, Tx, col, el};
use ui_behaviors::listbox::Input;
use ui_behaviors::{
    ActivationSelection, Announcement, Collection, Edge, Effect, ListTarget, Listbox, RowKind,
    TypeaheadPolicy,
};

use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::row::{self, Places, Render, RowView};

/// A fixed row height, the unit PageUp and PageDown move by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowHeight(f32);

/// The points [`RowHeight::fixed`] refused: not finite or not positive.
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

    /// The height, in points.
    pub fn points(self) -> f32 {
        self.0
    }

    /// Rows a page moves: the rows that fit the viewport, less one kept in view, at least one.
    /// A row fits within Rune's half-point tolerance, so this is the farthest fully visible row
    /// Rune core's native paging lands on.
    pub(crate) fn page_stride(self, viewport: Option<f32>) -> NonZeroUsize {
        let fit = viewport.map_or(0.0, |h| ((h + 0.5) / self.0).floor()) as usize;
        NonZeroUsize::new(fit.saturating_sub(1)).unwrap_or(NonZeroUsize::MIN)
    }
}

/// A virtual listbox's state, stored by the app: the pure [`ui_behaviors::Listbox`] and what the
/// adapter tracks for virtual rows. Drive changes through [`VirtualListbox::apply`], so the
/// listbox is read-only from here.
#[derive(Clone, Debug)]
pub struct VirtualState<K> {
    list: Listbox<K>,
    in_view: InView,
    places: PlacesCache,
}

#[derive(Debug, Default)]
struct PlacesCache(Mutex<StampedPlaces>);

#[derive(Clone, Debug, Default)]
struct StampedPlaces {
    stamp: Stamp,
    places: Arc<Places>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stamp {
    #[default]
    ReadEveryView,
    Revision {
        len: usize,
        revision: u64,
    },
}

impl Stamp {
    fn of(len: usize, revision: Option<u64>) -> Self {
        revision.map_or(Stamp::ReadEveryView, |revision| Stamp::Revision {
            len,
            revision,
        })
    }

    fn still_holds_for(self, now: Stamp) -> bool {
        self != Stamp::ReadEveryView && self == now
    }
}

impl PlacesCache {
    fn stamped(&self) -> MutexGuard<'_, StampedPlaces> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn places<C: Collection + ?Sized>(&self, rows: &C, revision: Option<u64>) -> Arc<Places> {
        let stamp = Stamp::of(rows.len(), revision);
        let mut cached = self.stamped();
        if !cached.stamp.still_holds_for(stamp) {
            let places = Places::of(rows.len(), |i| rows.row_kind(i));
            *cached = StampedPlaces {
                stamp,
                places: Arc::new(places),
            };
        }
        cached.places.clone()
    }
}

impl Clone for PlacesCache {
    fn clone(&self) -> Self {
        PlacesCache(Mutex::new(self.stamped().clone()))
    }
}

impl<K> VirtualState<K> {
    /// Wraps `list` for a fresh [`VirtualListbox`]. On a mounted listbox, use
    /// [`VirtualState::set_edge`], [`VirtualState::set_typeahead`] or [`VirtualState::replace`]
    /// so the adapter keeps what it knows is in view.
    pub fn new(list: Listbox<K>) -> Self {
        VirtualState {
            list,
            in_view: InView::default(),
            places: PlacesCache::default(),
        }
    }

    /// The pure [`ui_behaviors::Listbox`], read-only: the active row, selection and typeahead.
    /// Drive changes through [`VirtualListbox::apply`].
    pub fn list(&self) -> &Listbox<K> {
        &self.list
    }

    /// Replaces the pure [`ui_behaviors::Listbox`] while keeping what the adapter knows is in
    /// view, for switching selection mode or resetting a mounted listbox in place.
    pub fn replace(&mut self, list: Listbox<K>) {
        self.list = list;
    }

    fn out_of_view(&self, index: usize) -> bool {
        self.in_view.out_of_view(index)
    }

    fn active_crosses_view(&mut self, visible: Range<usize>, active: Option<usize>) -> bool {
        self.in_view.record_and_report_crossing(visible, active)
    }
}

impl<K: Clone + Eq + Hash + Debug> VirtualState<K> {
    /// Changes what a move to the next or previous row does at the ends.
    pub fn set_edge(&mut self, edge: Edge) {
        self.list.set_edge(edge);
    }

    /// Changes how typed text finds a row, clearing any live query.
    pub fn set_typeahead(&mut self, policy: TypeaheadPolicy) {
        self.list.set_typeahead(policy);
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct InView(Range<usize>);

impl InView {
    pub(crate) fn out_of_view(&self, index: usize) -> bool {
        !self.0.contains(&index)
    }

    pub(crate) fn record_and_report_crossing(
        &mut self,
        visible: Range<usize>,
        active: Option<usize>,
    ) -> bool {
        let before = active.map(|i| self.out_of_view(i));
        self.0 = visible;
        before != active.map(|i| self.out_of_view(i))
    }
}

impl<K> From<Listbox<K>> for VirtualState<K> {
    fn from(list: Listbox<K>) -> Self {
        VirtualState::new(list)
    }
}

/// A listbox over the rows `C` in the app's root state `S`, with its state a [`VirtualState`]
/// the app stores. A cheap descriptor: build it where needed, in `view`, in `poll`, and in a
/// handler that applies an input.
///
/// The listbox element is the one Tab stop and its own scroll viewport; rows are not
/// focusable. Its `focus_group` exists only so Rune reports unselected rows as unselected:
/// the focused node is the listbox itself, so core group navigation never runs.
///
/// A group header reads as a `heading` before its options, and a separator is never read, as
/// the [crate docs](crate#group-headers-and-separators) say.
///
/// The rows share one height, the [`RowHeight`] it is built with. A plain list whose rows have
/// their own heights uses Rune's `El::virtual_rows` with `virtual_row_heights`.
pub struct VirtualListbox<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, VirtualState<C::Key>>,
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
        lens: Lens<S, C, VirtualState<C::Key>>,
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

    /// A number that changes whenever rows are reordered or replaced at the same length, or a
    /// row's [`Collection::row_kind`] changes under the same key (`El::virtual_rows_version`). The
    /// adapter counts each option's place among the options again only when the length or this
    /// number changes. Without it Rune reads every row's key each commit, and the adapter every
    /// row's kind.
    pub fn revision(mut self, revision: fn(&S) -> u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// The listbox element: `host` (the kit's sized container) with the listbox's role, name,
    /// focus, keys and rows. `cx` is the view's; it reads the viewport height for paging.
    pub fn view(&self, s: &S, cx: &Cx<S>, host: El, name: &str) -> El {
        let (rows, state) = (self.lens.read)(s);
        let (keys, lens, height) = (self.keys, self.lens, self.row_height.points());
        let active = state.list.active(rows).map(|i| (i, rows.key(i)));
        let out_of_view = active.clone().filter(|&(i, _)| state.out_of_view(i));
        let stride = self
            .row_height
            .page_stride(cx.layout_size(keys.owner()).map(|[_, h]| h));
        let descendant = active.as_ref().map(|(_, key)| {
            if out_of_view.is_some() {
                keys.pinned_option(key)
            } else {
                keys.row(key)
            }
        });
        let places = state
            .places
            .places(rows, self.revision.map(|revision| revision(s)));
        let option = option_builder(
            lens,
            keys,
            active.map(|(_, key)| key),
            self.render.clone(),
            height,
            places,
        );
        let blank_row = out_of_view.as_ref().map(|(_, key)| key.clone());
        let pinned_option = out_of_view.map(|(i, key)| {
            option(s, i)
                .key(keys.pinned_option(&key))
                .w_full()
                .absolute(0.0, i as f32 * height)
        });
        let mut stack = col()
            .key(keys.stack())
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                rows.len(),
                height,
                move |s: &S, i| Cow::Owned(keys.row(&(lens.read)(s).0.key(i))),
                move |s: &S, i| {
                    if blank_row.as_ref() == Some(&(lens.read)(s).0.key(i)) {
                        el().w_full().h(height).a11y_hidden()
                    } else {
                        option(s, i)
                    }
                },
            )
            .virtual_overscan(row::OVERSCAN, row::OVERSCAN_EDGE)
            .on_visible_rows(move |s: &mut S, visible| {
                let (rows, state) = (lens.split)(s);
                let active = state.list.active(rows);
                state.active_crosses_view(visible, active)
            });
        if let Some(revision) = self.revision {
            stack = stack.virtual_rows_version(revision(s));
        }
        let host = host
            .key(keys.owner())
            .role("listbox")
            .label(name)
            .multiselectable(state.list.is_multiple())
            .focusable(true)
            .focus_group()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            // Focus comes back on the first selected row, else the first enabled one. The keyboard
            // brought it, so it scrolls into view; a press activates the row it lands on itself.
            .on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                let (rows, state) = (lens.split)(s);
                state.list.focus_left();
                if focused
                    && let Some(key) = state.list.focus_entered(rows)
                    && tx.focus_visible()
                {
                    tx.scroll_into_view_in(keys.owner(), keys.row(&key));
                }
            })
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    let Some(press) = keys::press_with_control(ev, tx) else {
                        return false;
                    };
                    let (rows, state) = (lens.split)(s);
                    let list = &mut state.list;
                    let _ = list.settle(rows);
                    let out = list.on_key(rows, &press, stride);
                    let wake = list.next_wake();
                    carry_out(tx, keys, out.effects);
                    if let Some(due) = wake {
                        tx.wake_at(due);
                    }
                    out.handled
                },
            ))
            .child(
                col()
                    .w_full()
                    .instant_changes()
                    .child(stack)
                    .children(pinned_option),
            );
        match descendant {
            Some(key) => host.active_descendant(key),
            None => host,
        }
    }

    /// The app's input: [`Input::Activate`], [`Input::Navigate`], [`Input::SelectAll`],
    /// [`Input::ToggleAll`], [`Input::Clear`], [`Input::Type`] or [`Input::Tick`]. Carries out
    /// announcements, any typeahead wake, and scrolling when the active row changes; it leaves
    /// focus where it is, and when focus later enters, the active row resets to the first
    /// selected row, else the first enabled one. Whether the listbox changed.
    pub fn apply(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) -> bool {
        let (rows, state) = (self.lens.split)(s);
        let mut changed = false;
        if tx.focused() == Some(self.keys.owner()) {
            changed |= state.list.settle(rows);
        }
        let out = state.list.apply(rows, input);
        let wake = state.list.next_wake();
        carry_out(tx, self.keys, out.effects);
        if let Some(due) = wake {
            tx.wake_at(due);
        }
        changed || out.changes.any()
    }

    /// Call from the app's one `poll` (Rune allows one): clears an expired typeahead query,
    /// settles the active row while focused, and re-arms the wake. Returns whether state changed.
    /// An app that also has a [`Window`](crate::Window) passes this to
    /// [`Window::poll_with`](crate::Window::poll_with), so that neither poll can skip the other.
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let (rows, state) = (self.lens.split)(s);
        let list = &mut state.list;
        let mut changed = false;
        if tx.focused() == Some(self.keys.owner()) {
            changed |= list.settle(rows);
        }
        let out = list.apply(rows, Input::Tick(now));
        if let Some(due) = list.next_wake() {
            tx.wake_at(due);
        }
        changed || out.changes.any()
    }
}

fn option_builder<S: 'static, C>(
    lens: Lens<S, C, VirtualState<C::Key>>,
    keys: Keys,
    active: Option<C::Key>,
    render: Render<S, C::Key>,
    height: f32,
    places: Arc<Places>,
) -> impl Fn(&S, usize) -> El + 'static
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    move |s: &S, i: usize| {
        let (rows, state) = (lens.read)(s);
        let key = rows.key(i);
        let view = RowView {
            index: i,
            key: &key,
            label: rows.label(i),
            kind: rows.row_kind(i),
            selected: state.list.is_selected(rows, i),
            active: active.as_ref() == Some(&key),
            disabled: rows.disabled(i),
            matched: &[],
        };
        let visuals = render(s, &view);
        let option = match view.kind {
            RowKind::Choice => row::option(visuals, keys, &view, &places),
            RowKind::GroupHeader => row::heading(visuals, keys, &view),
            RowKind::Separator => row::hidden(visuals, keys, &view),
        };
        let option = option.focusable(false).h(height);
        if view.kind != RowKind::Choice || view.disabled {
            return option;
        }
        let key = key.clone();
        option.on_press(move |s: &mut S, tx: &mut Tx| {
            let gesture = ActivationSelection::from_pointer(keys::mods(tx.mods(), tx));
            let (rows, state) = (lens.split)(s);
            let out = state.list.apply(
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
            Effect::Focus { visible, .. } => tx.focus(keys.owner(), visible),
            Effect::Announce(Announcement::SelectedCount(n)) => {
                tx.announce(format!("{n} selected"), LiveRegion::Polite)
            }
            _ => {}
        }
    }
}
