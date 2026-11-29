//! Listbox: a list of options, none, one or many selected, that the keys move through and
//! typeahead searches.

use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::selection::Selection;
use crate::typeahead::{Typeahead, search};
use crate::{
    ActivationSelection, Announcement, Collection, Direction, Effect, KeyName, KeyPress,
    ListTarget, Mods, Navigation, NavigationSelection, RangeMode, TypeaheadPolicy,
};

/// What a relative move does past the last enabled row or before the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge {
    /// It goes on from the other end.
    #[default]
    Wrap,
    /// It stays where it is.
    Clamp,
}

/// A listbox input, from a key ([`Listbox::on_key`]) or from the app ([`Listbox::apply`]).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Input<K> {
    /// Move the active row. Clears the typeahead query.
    Navigate {
        /// Where the active row goes.
        to: Navigation<K>,
        /// What the move does to the selection.
        selection: NavigationSelection,
    },
    /// Pick the row holding `key`; the active row moves there.
    Activate {
        /// The row picked. A disabled row is refused, and the input is still consumed.
        key: K,
        /// What the pick does to the selection.
        gesture: ActivationSelection,
    },
    /// Typeahead: text typed at a time, in seconds.
    Type(String, f64),
    /// Select every enabled row. Multi only.
    SelectAll,
    /// Select every enabled row, or none when every one already is: ⌘A. Multi only.
    ToggleAll,
    /// Deselect every row, in any selection mode.
    Clear,
    /// The clock reached a time: clears an expired typeahead query. Idempotent.
    Tick(f64),
}

/// Which parts of the listbox an input changed. Read the new values from the listbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The row keys act on ([`Listbox::active`]) changed.
    pub active: bool,
    /// The selected rows changed.
    pub selection: bool,
    /// The typeahead query ([`Listbox::query`]) changed.
    pub typeahead: bool,
}

impl Changes {
    /// Whether any part changed.
    pub fn any(self) -> bool {
        self.active || self.selection || self.typeahead
    }
}

/// What one input did. Carry out the effects, then return `handled` to the renderer.
#[must_use = "carry out the effects and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The input was the listbox's: consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
    /// Which parts changed.
    pub changes: Changes,
    /// A reveal of the active row when it moved, and the selected count to announce when a
    /// multiple selection changed.
    pub effects: Vec<Effect<ListTarget<K>>>,
}

impl<K> Outcome<K> {
    fn unhandled() -> Self {
        Outcome {
            handled: false,
            changes: Changes::default(),
            effects: Vec::new(),
        }
    }
}

/// A listbox's behavior state. It stores keys, never rows: every method takes the rows as they
/// are now and resolves its keys against them.
#[derive(Clone, Debug)]
pub struct Listbox<K> {
    active: Option<Active<K>>,
    selection: Selection<K>,
    typeahead: Option<Typeahead>,
    edge: Edge,
}

#[derive(Clone, Debug, PartialEq)]
struct Active<K> {
    key: K,
    at: usize,
}

enum Keyed<K> {
    Input(Input<K>),
    Consume,
}

impl<K: Clone + Eq + Hash + Debug> Listbox<K> {
    fn new(selection: Selection<K>) -> Self {
        Listbox {
            active: None,
            selection,
            typeahead: Typeahead::new(TypeaheadPolicy::default()),
            edge: Edge::Wrap,
        }
    }

    /// Whether more than one row can be selected.
    pub fn is_multiple(&self) -> bool {
        self.selection.is_multi()
    }

    /// No selection: a list of actions.
    pub fn none() -> Self {
        Listbox::new(Selection::None)
    }

    /// At most one selected row. With `follows_focus`, moving selects the row moved to.
    pub fn single(follows_focus: bool) -> Self {
        Listbox::new(Selection::Single {
            selected: None,
            follows_focus,
        })
    }

    /// Any number of selected rows. Space, Enter and a press toggle a row, Shift adds the range
    /// from the anchor to what was selected, and ⌘A selects every enabled row, then none: the
    /// tree's rules. With `follows_focus`, a move without a modifier selects only the row moved to.
    pub fn multi(follows_focus: bool) -> Self {
        Listbox::new(Selection::Multi {
            selected: Default::default(),
            anchor: None,
            range: None,
            follows_focus,
        })
    }

    /// What a move to the next or previous row does at the ends: [`Edge::Wrap`] by default.
    /// Home, End and paging ignore it.
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// Changes what a move to the next or previous row does at the ends.
    pub fn set_edge(&mut self, edge: Edge) {
        self.edge = edge;
    }

    /// How typed text finds a row: prefix matching with a one-second pause by default.
    /// [`TypeaheadPolicy::Off`] leaves typed text unhandled, for the host.
    pub fn with_typeahead(mut self, policy: TypeaheadPolicy) -> Self {
        self.typeahead = Typeahead::new(policy);
        self
    }

    /// Changes how typed text finds a row, clearing any live query.
    pub fn set_typeahead(&mut self, policy: TypeaheadPolicy) {
        self.typeahead = Typeahead::new(policy);
    }

    /// The row keys act on: the active row, else the first selected row, else the first enabled
    /// row. `None` only when no row is enabled.
    pub fn active<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.resolve(rows)
            .or_else(|| self.selection.first(rows))
            .or_else(|| (0..rows.len()).find(|&i| !rows.disabled(i)))
    }

    /// Focus left the listbox: forget the active row, so focus comes back on the first selected
    /// row, else the first enabled one. Idempotent. Whether anything changed.
    pub fn focus_left(&mut self) -> bool {
        self.active.take().is_some()
    }

    /// Focus came into the listbox: store the row keys act on, so a change to the selection,
    /// such as select-all, can't move it. Returns that row's key when it stored one, for the
    /// host to reveal: `None` when a row was already active or no row is enabled.
    pub fn focus_entered<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> Option<K> {
        if self.active.is_some() {
            return None;
        }
        let at = self.active(rows)?;
        self.set_active(rows, at);
        Some(rows.key(at))
    }

    /// Focus is in the listbox: store the row keys act on now, recovering a removed or disabled
    /// active row onto the row it resolves to so later inserts, removals or selection changes
    /// can't move it again. Idempotent. Whether the stored active row changed.
    pub fn settle<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C) -> bool {
        match self.active(rows) {
            Some(at) => {
                let key = rows.key(at);
                if self
                    .active
                    .as_ref()
                    .is_some_and(|a| a.key == key && a.at == at)
                {
                    return false;
                }
                self.active = Some(Active { key, at });
                true
            }
            None => self.active.take().is_some(),
        }
    }

    /// Whether row `index` reads as selected. A disabled row never does.
    pub fn is_selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        self.selection.is_selected(rows, index)
    }

    /// The selected rows, in collection order.
    pub fn selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Vec<usize> {
        self.selection.selected(rows)
    }

    /// The live typeahead query at `now`, `""` when idle or expired.
    pub fn query(&self, now: f64) -> &str {
        self.typeahead.as_ref().map_or("", |t| t.query(now))
    }

    /// The last instant the typeahead query is live. A host that shows the query wakes after
    /// it and applies [`Input::Tick`]; nothing else needs a timer.
    pub fn next_wake(&self) -> Option<f64> {
        self.typeahead.as_ref().and_then(Typeahead::expires)
    }

    /// One key press through the listbox key table. `page` is how many rows PageUp and
    /// PageDown move, a fact of the host's viewport.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<K> {
        let active = || self.active(rows).map(|i| rows.key(i));
        match keymap(press, self.selection.is_multi(), active, page) {
            Some(Keyed::Input(input)) => self.apply(rows, input),
            Some(Keyed::Consume) => Outcome {
                handled: true,
                ..Outcome::unhandled()
            },
            None => Outcome::unhandled(),
        }
    }

    /// One input: a pointer pick, a programmatic move, a clock tick.
    pub fn apply<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        input: Input<K>,
    ) -> Outcome<K> {
        let stored_before = self.active.clone();
        let active_before = self.active(rows).map(|i| rows.key(i));
        let mut changes = Changes::default();
        let from = self.active(rows);
        let handled = match input {
            Input::Navigate { to, selection } => {
                changes.typeahead = self.typeahead.as_mut().is_some_and(Typeahead::clear);
                if let Some(to) = resolve_move(rows, from, &to, self.edge) {
                    changes.selection = self.move_to(rows, from, to, selection);
                }
                true
            }
            Input::Activate { key, gesture } => match rows.index_of(&key) {
                None => false,
                Some(i) if rows.disabled(i) => true,
                Some(i) => {
                    self.set_active(rows, i);
                    changes.selection =
                        self.selection.activate(rows, from.unwrap_or(i), i, gesture);
                    true
                }
            },
            Input::Type(text, now) => match self.typeahead.as_mut() {
                None => false,
                Some(typeahead) => {
                    changes.typeahead = true;
                    match search(rows, typeahead.push(&text, now), from) {
                        Some(to) => {
                            changes.selection =
                                self.move_to(rows, from, to, NavigationSelection::Policy);
                            true
                        }
                        None => false,
                    }
                }
            },
            Input::SelectAll if self.selection.is_multi() => {
                changes.selection = self.selection.select_all(rows);
                true
            }
            Input::ToggleAll if self.selection.is_multi() => {
                changes.selection = self.selection.toggle_all(rows);
                true
            }
            Input::SelectAll | Input::ToggleAll => false,
            Input::Clear => {
                changes.selection = self.selection.clear();
                true
            }
            Input::Tick(now) => {
                changes.typeahead = self.typeahead.as_mut().is_some_and(|t| t.tick(now));
                true
            }
        };
        let mut effects = Vec::new();
        let active_after = self.active(rows).map(|i| rows.key(i));
        changes.active = self.active != stored_before || active_after != active_before;
        if active_after != active_before
            && let Some(key) = active_after
        {
            effects.push(Effect::Reveal {
                target: ListTarget::Item(key),
            });
        }
        if changes.selection && self.selection.is_multi() {
            let count = self.selected(rows).len();
            effects.push(Effect::Announce(Announcement::SelectedCount(count)));
        }
        Outcome {
            handled,
            changes,
            effects,
        }
    }

    pub(crate) fn observe_active<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) {
        if let Some(at) = rows.index_of(key).filter(|&i| !rows.disabled(i)) {
            self.set_active(rows, at);
        }
    }

    pub(crate) fn type_from<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        text: &str,
        now: f64,
        from: Option<usize>,
    ) -> Option<usize> {
        search(rows, self.typeahead.as_mut()?.push(text, now), from)
    }

    fn set_active<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, at: usize) {
        self.active = Some(Active {
            key: rows.key(at),
            at,
        });
    }

    fn move_to<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        from: Option<usize>,
        to: usize,
        selection: NavigationSelection,
    ) -> bool {
        self.set_active(rows, to);
        self.selection
            .navigate(rows, from.unwrap_or(to), to, selection)
    }

    fn resolve<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        let active = self.active.as_ref()?;
        let n = rows.len();
        let found = if active.at < n && rows.key(active.at) == active.key {
            Some(active.at)
        } else {
            rows.index_of(&active.key)
        };
        match found {
            Some(i) if !rows.disabled(i) => Some(i),
            Some(i) => nearest_enabled(rows, i),
            None => nearest_enabled(rows, active.at),
        }
    }
}

fn nearest_enabled<C: Collection + ?Sized>(rows: &C, index: usize) -> Option<usize> {
    let n = rows.len();
    let i = index.min(n.checked_sub(1)?);
    (i..n)
        .find(|&j| !rows.disabled(j))
        .or_else(|| (0..i).rev().find(|&j| !rows.disabled(j)))
}

pub(crate) fn resolve_move<C: Collection + ?Sized>(
    rows: &C,
    from: Option<usize>,
    to: &Navigation<C::Key>,
    next_and_previous_at_an_end: Edge,
) -> Option<usize> {
    let n = rows.len();
    let enabled = |i: &usize| !rows.disabled(*i);
    let first = || (0..n).find(enabled);
    let last = || (0..n).rev().find(enabled);
    let Some(i) = from else {
        return match to {
            Navigation::Last | Navigation::Previous => last(),
            Navigation::To(key) => rows.index_of(key).filter(enabled),
            _ => first(),
        };
    };
    match to {
        Navigation::First => first(),
        Navigation::Last => last(),
        Navigation::Next => {
            (i + 1..n)
                .find(enabled)
                .or_else(|| match next_and_previous_at_an_end {
                    Edge::Wrap => first(),
                    Edge::Clamp => Some(i),
                })
        }
        Navigation::Previous => {
            (0..i)
                .rev()
                .find(enabled)
                .or_else(|| match next_and_previous_at_an_end {
                    Edge::Wrap => last(),
                    Edge::Clamp => Some(i),
                })
        }
        Navigation::Page {
            direction: Direction::Forward,
            stride,
        } => {
            let t = i.saturating_add(stride.get()).min(n - 1);
            (i + 1..=t)
                .rev()
                .find(enabled)
                .or_else(|| (t + 1..n).find(enabled))
                .or(Some(i))
        }
        Navigation::Page {
            direction: Direction::Backward,
            stride,
        } => {
            let t = i.saturating_sub(stride.get());
            (t..i)
                .find(enabled)
                .or_else(|| (0..t).rev().find(enabled))
                .or(Some(i))
        }
        Navigation::To(key) => rows.index_of(key).filter(enabled),
    }
}

fn keymap<K>(
    press: &KeyPress<'_>,
    multi: bool,
    active: impl FnOnce() -> Option<K>,
    page: NonZeroUsize,
) -> Option<Keyed<K>> {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if alt || secondary {
        return None;
    }
    // In multiple selection a range adds to what was selected when it began, with ⌘ or without.
    let range = RangeMode::Add;
    let navigate = |to| {
        let selection = match (shift, primary) {
            (true, _) if !multi => return None,
            (true, _) => NavigationSelection::Extend(range),
            (false, true) => NavigationSelection::Preserve,
            (false, false) => NavigationSelection::Policy,
        };
        Some(Keyed::Input(Input::Navigate { to, selection }))
    };
    let once = |input: Option<Input<K>>| match press.repeat {
        true => Some(Keyed::Consume),
        false => Some(input.map_or(Keyed::Consume, Keyed::Input)),
    };
    let activate = |gesture| once(active().map(|key| Input::Activate { key, gesture }));
    let page = |direction| Navigation::Page {
        direction,
        stride: page,
    };
    match press.key {
        KeyName::Up => navigate(Navigation::Previous),
        KeyName::Down => navigate(Navigation::Next),
        KeyName::Home => navigate(Navigation::First),
        KeyName::End => navigate(Navigation::Last),
        KeyName::PageUp => navigate(page(Direction::Backward)),
        KeyName::PageDown => navigate(page(Direction::Forward)),
        KeyName::Space => match (shift, primary, multi) {
            (true, _, true) => activate(ActivationSelection::Extend(range)),
            (false, _, true) => activate(ActivationSelection::Toggle),
            (false, false, false) => activate(ActivationSelection::Replace),
            _ => None,
        },
        KeyName::Enter if multi && !primary && shift => {
            activate(ActivationSelection::Extend(range))
        }
        KeyName::Enter if multi && !primary => activate(ActivationSelection::Toggle),
        KeyName::Enter if !shift && !primary => activate(ActivationSelection::Replace),
        KeyName::Shortcut('a') if primary && !shift && multi => once(Some(Input::ToggleAll)),
        KeyName::Text(text) if !primary && !text.trim().is_empty() => {
            Some(Keyed::Input(Input::Type(text.to_owned(), press.now)))
        }
        _ => None,
    }
}
