//! A cursor or a typeahead query never survives into the next phase.
//!
//! # Multiple selection
//!
//! [`Select::multiple`] holds any number of values, as vercel's select with `multiple` does.
//! Choosing an option, by a press, Enter or Space, toggles it, and the list stays open with focus
//! on that option. A new value goes at the end of the values, and a toggled one leaves its
//! place, so the values keep the order the user chose them in. [`Input::SetValues`] sets them in
//! the app's order. No values is the empty value. A disabled option can't be toggled, and when
//! it holds a value it still reads as selected. Alt+Up closes the list without toggling, and
//! typing on the closed trigger does nothing. The list opens on the first enabled option, in row
//! order, that holds a value, else on the first enabled option.
//!
//! The trigger shows each value's label, in the values' order, joined by [`format_labels`]. The
//! label is the row's label now. When no row holds the value, it is the label its row had the last
//! time the select opened or its values changed with that row there, and `None` before any such
//! time. [`Select::labels`] reads them. A form's value is the values' keys in that order, one
//! entry per key, as vercel's hidden inputs submit them. [`Select::values`] reads them.
//!
//! Differences from vercel's select at `35162ea`:
//!
//! - Labels are cached for the select's values only. Vercel's list remembers the label of every
//!   item that ever mounted and never forgets it. Here a value's label goes when the value goes, so
//!   the cache holds at most one label per value.
//! - A value whose label was never seen has no label here, and the Rune adapter shows the key's
//!   text. Vercel shows the value itself, or the `itemToLabel` the app gave.
//! - [`format_labels`] joins in English only. Vercel joins in the page's language when the app
//!   gives `getMoreLabel`, and takes that function for the count's words.
//! - Vercel's select-all option, a row the list holds beside the items, isn't ported. Its
//!   behavior is. [`Input::ToggleAll`] selects every enabled option, or deselects them all when
//!   every one holds a value, and [`Select::coverage`] says whether a select-all control reads
//!   checked, mixed or unchecked. It covers the whole list, never one group.
//! - Vercel's clear button, a separate part, isn't ported. [`Input::SetValues`] with no keys
//!   clears the values as the app's change.
//! - Setting the values while the list is open leaves the highlight where it is, as vercel's does.
//!   A single select moves the highlight onto its new value.
//! - A held Enter or Space toggles the option once. Vercel's toggles it again on each repeat.
//! - [`Input::Choose`] moves the highlight and focus to the option it toggles, so the next Enter
//!   toggles that option. Vercel's `choose` leaves the highlight where it was.
//! - Space continues a live typeahead query by this crate's rules, which follow Rune core's
//!   type-select. A query other than one repeated character matches from the first row, so Space
//!   can move the highlight to an earlier match. Vercel's longer query matches from the active
//!   option, so the highlight stays on that option while it still matches. Vercel's query lives
//!   500 ms after the last key, and this one lives 1 s.

use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::many::{Many, Write};
use crate::nav::{self, Disabled};
use crate::popup::{
    self, Change, CloseReason, InitialFocus, Opener, OpeningKey, Phase, Popup, PopupKind,
    PopupPolicy, Scoped, Session,
};
use crate::{
    Collection, Coverage, Direction, Effect, KeyName, KeyPress, ListTarget, Listbox, Mods,
    Navigation, NavigationSelection,
};

/// A select input from a press or the app, for [`Select::apply`]. Keys go to
/// [`Select::on_trigger_key`] and [`Select::on_popup_key`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input<K> {
    /// Open the list on the value's option, else the first enabled one. Opened by Home or
    /// End, it lands on the first or last enabled option.
    Open(Opener),
    /// Close the list without choosing, when its policy allows the reason.
    Close(CloseReason),
    /// The user picked the option holding this key: a press on it. A multiple select toggles it
    /// and stays open with the highlight and focus on it.
    Choose(K),
    /// The app sets the value. Any key is accepted, a disabled or absent row's too. A multiple
    /// select then holds this key alone, or no values.
    SetValue(Option<K>),
    /// The app sets a multiple select's values, in this order. Any key is accepted, a disabled
    /// or absent row's too, and a key given twice counts at its first place. A single select
    /// takes the first key, or no value.
    SetValues(Vec<K>),
    /// The user pressed a select-all control of a multiple select. Every enabled option then
    /// holds a value, or, when every one already did, none does. Values whose rows are disabled
    /// or gone stay. New values go at the end, in row order. A single select and a disabled one don't
    /// take it.
    ToggleAll,
    /// The app disables or enables the select. Disabling closes it, and a disabled select
    /// doesn't open.
    SetDisabled(bool),
}

/// Whether an input changed the value, and who did it. An app's change callback is for
/// `User` only, so setting the value from that callback can't echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValueChange {
    /// The value is as it was.
    None,
    /// The app set it.
    Programmatic,
    /// The user changed it: a choice, a toggle, typing, or a combobox's clear button.
    User,
}

/// What one input did. Carry out the effects and the popup's return plan, then tell the app of
/// a change the user made.
#[must_use = "carry out the effects and the popup's return plan, then notify the app"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The input was the select's: consume it.
    pub handled: bool,
    /// Whether the value changed, and who changed it.
    pub value: ValueChange,
    /// An open's initial focus is already in `effects`; a close's return plan is the host's, from
    /// [`PopupPolicy::return_plan`].
    pub popup: Option<Change>,
    /// Focus on the highlighted option and a reveal of it, or focus on the list itself when no
    /// option is enabled.
    pub effects: Vec<Effect<ListTarget<K>>>,
}

impl<K> Outcome<K> {
    fn new(handled: bool) -> Self {
        Outcome {
            handled,
            value: ValueChange::None,
            popup: None,
            effects: Vec::new(),
        }
    }
}

/// The select's content. Its open phase is a [`Popup`] the caller passes in, which the window's
/// [`Overlays`](crate::overlay::Overlays) stores. The cursor and the typeahead query belong to
/// one session of that popup, so they start fresh however the last one ended.
#[derive(Clone, Debug)]
pub struct Select<K> {
    value: Value<K>,
    list: Scoped<Listbox<K>>,
    disabled: bool,
}

#[derive(Clone, Debug)]
enum Value<K> {
    One(Option<K>),
    Many(Many<K>),
}

impl<K: Clone + Eq + Hash + Debug> Select<K> {
    /// An enabled select holding `value`. Any key is accepted, as for [`Input::SetValue`].
    pub fn new(value: Option<K>) -> Self {
        Select::with(Value::One(value))
    }

    /// An enabled select holding any number of values, these at the start, in this order.
    /// Any key is accepted, as for [`Input::SetValues`]. Their labels are unknown until the
    /// select first opens or its values change with their rows there.
    pub fn multiple(values: impl IntoIterator<Item = K>) -> Self {
        Select::with(Value::Many(Many::new(values, None)))
    }

    fn with(value: Value<K>) -> Self {
        Select {
            value,
            list: Scoped::new(Session::default(), Listbox::none()),
            disabled: false,
        }
    }

    /// Whether the select holds any number of values ([`Select::multiple`]).
    pub fn is_multiple(&self) -> bool {
        matches!(self.value, Value::Many(_))
    }

    /// The select-only combobox preset: the policy its [`Popup`] opens under.
    pub fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Select)
    }

    /// Whether the app disabled the select ([`Input::SetDisabled`]). It then takes no key on
    /// its trigger and doesn't open.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The committed value, whatever its row is now: enabled, disabled or gone. `None` in a
    /// multiple select, whose values [`Select::values`] reads.
    pub fn value(&self) -> Option<&K> {
        match &self.value {
            Value::One(value) => value.as_ref(),
            Value::Many(_) => None,
        }
    }

    /// The committed values, whatever their rows are now. A single select has one value or none,
    /// and a multiple select gives its values in the order chosen.
    pub fn values(&self) -> impl Iterator<Item = &K> {
        let (one, many) = match &self.value {
            Value::One(value) => (value.as_ref(), None),
            Value::Many(many) => (None, Some(many.keys())),
        };
        one.into_iter().chain(many.into_iter().flatten())
    }

    /// Each value of [`Select::values`] with its label, in the same order. The label is that of
    /// the row holding the value now, a disabled one too. When no row holds it, a multiple
    /// select gives the label its row had the last time the select opened or its values changed
    /// with that row there, and `None` before any such time. A single select gives `None`.
    ///
    /// A multiple select reads each row's kind and key once: O(rows + values).
    pub fn labels<'a, C: Collection<Key = K> + ?Sized>(
        &'a self,
        rows: &'a C,
    ) -> Vec<(&'a K, Option<Cow<'a, str>>)> {
        match &self.value {
            Value::One(value) => value
                .iter()
                .map(|key| (key, self.value_index(rows).map(|i| rows.label(i))))
                .collect(),
            Value::Many(many) => many.labels(rows),
        }
    }

    /// The row holding the value now, a disabled one too. `None` with no value, when no row
    /// holds it, or when the row holding it is a group header or a separator. `None` in a
    /// multiple select, which [`Select::is_value`] reads row by row.
    pub fn value_index<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.value()
            .and_then(|key| rows.index_of(key))
            .filter(|&i| nav::takes(Disabled::Focus, rows, i))
    }

    /// Whether row `index` holds a value. True for a disabled row too, and never for a group
    /// header, a separator or an index past the last row. O(1).
    pub fn is_value<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        index < rows.len()
            && nav::takes(Disabled::Focus, rows, index)
            && self.holds(&rows.key(index))
    }

    /// How many of the enabled options hold a value, for the checked, mixed or unchecked state
    /// of a select-all control. Values whose rows are disabled or gone count for nothing.
    /// `None` in a single select, which has no select-all. O(rows).
    pub fn coverage<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<Coverage> {
        match &self.value {
            Value::One(_) => None,
            Value::Many(many) => Some(many.coverage(rows)),
        }
    }

    fn holds(&self, key: &K) -> bool {
        match &self.value {
            Value::One(value) => value.as_ref() == Some(key),
            Value::Many(many) => many.contains(key),
        }
    }

    /// The highlighted option while open: never a disabled one. `None` while closed, or when no
    /// option is enabled.
    pub fn active<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<usize> {
        let list = self.list.get(popup.session()).filter(|_| popup.is_open())?;
        list.active(rows)
    }

    /// One input from a press or the app. See [`Input`].
    pub fn apply<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: Input<K>,
    ) -> Outcome<K> {
        match input {
            Input::Open(by) => self.open(rows, popup, by),
            Input::Close(reason) => self.close(popup, reason),
            Input::Choose(key) => self.choose(rows, popup, key, false),
            Input::SetValue(value) => self.set(rows, popup, value.into_iter().collect()),
            Input::SetValues(values) => self.set(rows, popup, values),
            Input::ToggleAll => match &mut self.value {
                Value::Many(many) if !self.disabled => Outcome {
                    value: changed_by(many.toggle_all(rows), ValueChange::User),
                    ..Outcome::new(true)
                },
                _ => Outcome::new(false),
            },
            Input::SetDisabled(disabled) => {
                self.disabled = disabled;
                let closed = if disabled {
                    self.close(popup, CloseReason::Disabled)
                } else {
                    Outcome::new(true)
                };
                Outcome {
                    handled: true,
                    ..closed
                }
            }
        }
    }

    /// A key on the closed trigger. Enter, Space, the arrows, Home, End and Alt+Down open the
    /// list; text picks the next match after the value and commits it without opening, as a
    /// native select does. A multiple select leaves text unhandled, as vercel's does.
    pub fn on_trigger_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
    ) -> Outcome<K> {
        if self.disabled || popup.is_open() {
            return Outcome::new(false);
        }
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let plain = !shift && !primary && !alt && !secondary;
        let opening = match press.key {
            KeyName::Down if alt && !shift && !primary && !secondary => Some(OpeningKey::AltDown),
            KeyName::Enter if plain => Some(OpeningKey::Enter),
            KeyName::Space if plain => Some(OpeningKey::Space),
            KeyName::Down if plain => Some(OpeningKey::Down),
            KeyName::Up if plain => Some(OpeningKey::Up),
            KeyName::Home if plain => Some(OpeningKey::Home),
            KeyName::End if plain => Some(OpeningKey::End),
            _ => None,
        };
        match (opening, press.typed()) {
            (Some(_), _) if press.repeat => Outcome::new(true),
            (Some(key), _) => self.open(rows, popup, Opener::Keyboard(key)),
            (None, Some(_)) if self.is_multiple() => Outcome::new(false),
            (None, Some(text)) => {
                let from = self.value_index(rows);
                let mut out = Outcome::new(true);
                if let Some(to) = self.list(popup).type_from(rows, text, press.now, from) {
                    out.value = self.commit(Some(rows.key(to)), ValueChange::User);
                }
                out
            }
            _ => Outcome::new(false),
        }
    }

    /// A key in the open list. Enter, Space and Alt+Up choose the highlighted option; Escape
    /// and Tab close without choosing; the rest is the listbox's navigation and typeahead.
    /// Typed text is consumed even when it matches nothing, so no host typeahead sees it.
    /// While a typeahead query is live, Space adds a space to it, as vercel's does, and chooses
    /// only when no option matches the longer query.
    ///
    /// In a multiple select, Enter and Space toggle the highlighted option and the list stays
    /// open, and Alt+Up closes it without toggling, as vercel's does.
    pub fn on_popup_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<K> {
        if !popup.is_open() {
            return Outcome::new(false);
        }
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let plain = !shift && !primary && !alt && !secondary;
        match press.key {
            KeyName::Escape if !primary && !alt && !secondary => Outcome {
                handled: true,
                ..self.close(popup, CloseReason::Escape)
            },
            KeyName::Tab if !primary && !alt && !secondary => self.close(
                popup,
                CloseReason::Tab(if shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                }),
            ),
            KeyName::Space if plain && self.typing(popup, press.now) => {
                let typed = self
                    .list(popup)
                    .apply(rows, crate::listbox::Input::Type(" ".to_owned(), press.now));
                if !typed.handled {
                    self.list(popup).forget_query();
                    return self.choose_active(rows, popup, press.repeat);
                }
                let mut out = Outcome::new(true);
                if typed.changes.active {
                    out.effects = self.landing(rows, popup, true);
                }
                out
            }
            KeyName::Enter | KeyName::Space if plain => {
                self.choose_active(rows, popup, press.repeat)
            }
            KeyName::Up if alt && !shift && !primary && !secondary => match self.value {
                Value::Many(_) if !press.repeat => self.close(popup, CloseReason::Selection),
                Value::Many(_) => Outcome::new(true),
                Value::One(_) => self.choose_active(rows, popup, press.repeat),
            },
            _ => {
                let moved = self.list(popup).on_key(rows, press, page);
                let mut out = Outcome::new(moved.handled || press.typed().is_some());
                if moved.changes.active {
                    out.effects = self.landing(rows, popup, true);
                }
                out
            }
        }
    }

    /// Real focus is on the option holding `key`, however it got there: the highlight follows.
    /// Call it before each key in the open list. It commits nothing and keeps the query.
    pub fn observe_focus<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        key: &K,
    ) {
        if popup.is_open() {
            self.list(popup).observe_active(rows, key);
        }
    }

    fn open<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        by: Opener,
    ) -> Outcome<K> {
        if self.disabled {
            return Outcome::new(false);
        }
        let Some(change @ Change::Opened { focus, visible, .. }) =
            popup.apply(popup::Input::Open(by))
        else {
            return Outcome::new(false);
        };
        if let Value::Many(many) = &mut self.value {
            many.store_row_labels(rows);
        }
        self.seed(rows, popup, focus);
        Outcome {
            handled: true,
            value: ValueChange::None,
            popup: Some(change),
            effects: self.landing(rows, popup, visible),
        }
    }

    fn close(&mut self, popup: &mut Popup, reason: CloseReason) -> Outcome<K> {
        let change = popup.apply(popup::Input::Close(reason));
        Outcome {
            popup: change,
            ..Outcome::new(change.is_some())
        }
    }

    /// A multiple select's toggle always focuses its option, since focus may be on the list
    /// itself while the highlight already resolves to that option.
    fn choose<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        key: K,
        visible: bool,
    ) -> Outcome<K> {
        if !popup.is_open() {
            return Outcome::new(false);
        }
        match rows.index_of(&key) {
            None => Outcome::new(false),
            Some(i) if !nav::pickable(rows, i) => Outcome::new(true),
            Some(i) => match &mut self.value {
                Value::Many(many) => {
                    let value = changed_by(many.toggle(rows, i), ValueChange::User);
                    self.list(popup).observe_active(rows, &key);
                    Outcome {
                        value,
                        effects: self.landing(rows, popup, visible),
                        ..Outcome::new(true)
                    }
                }
                Value::One(_) => {
                    let value = self.commit(Some(key), ValueChange::User);
                    Outcome {
                        value,
                        ..self.close(popup, CloseReason::Selection)
                    }
                }
            },
        }
    }

    fn choose_active<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        repeat: bool,
    ) -> Outcome<K> {
        match self.active(rows, popup) {
            Some(i) if !repeat => self.choose(rows, popup, rows.key(i), true),
            _ => Outcome::new(true),
        }
    }

    fn typing(&self, popup: &Popup, now: f64) -> bool {
        (self.list.get(popup.session())).is_some_and(|list| !list.query(now).is_empty())
    }

    fn set<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        values: Vec<K>,
    ) -> Outcome<K> {
        let mut out = Outcome::new(true);
        if let Value::Many(many) = &mut self.value {
            out.value = changed_by(many.set(rows, values), ValueChange::Programmatic);
            return out;
        }
        out.value = self.commit(values.into_iter().next(), ValueChange::Programmatic);
        if let (ValueChange::Programmatic, Phase::Open { by }) = (out.value, popup.phase()) {
            self.seed(rows, popup, InitialFocus::SelectedOrFirst);
            out.effects = self.landing(rows, popup, matches!(by, Opener::Keyboard(_)));
        }
        out
    }

    fn commit(&mut self, value: Option<K>, by: ValueChange) -> ValueChange {
        let Value::One(held) = &mut self.value else {
            return ValueChange::None;
        };
        if *held == value {
            return ValueChange::None;
        }
        *held = value;
        by
    }

    fn list(&mut self, popup: &Popup) -> &mut Listbox<K> {
        self.list.get_or_insert_with(popup.session(), Listbox::none)
    }

    fn seed<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        focus: InitialFocus,
    ) {
        let mut list = Listbox::none();
        let enabled_value = match &self.value {
            Value::One(_) => self.value_index(rows).filter(|&i| nav::pickable(rows, i)),
            Value::Many(many) => many.first_enabled(rows),
        };
        let to = match (focus, enabled_value) {
            (InitialFocus::Last, _) => Navigation::Last,
            (InitialFocus::SelectedOrFirst, Some(i)) => Navigation::To(rows.key(i)),
            _ => Navigation::First,
        };
        let _ = list.apply(
            rows,
            crate::listbox::Input::Navigate {
                to,
                selection: NavigationSelection::Preserve,
            },
        );
        self.list = Scoped::new(popup.session(), list);
    }

    fn landing<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
        visible: bool,
    ) -> Vec<Effect<ListTarget<K>>> {
        match self.active(rows, popup) {
            Some(i) => {
                let target = ListTarget::Item(rows.key(i));
                vec![
                    Effect::Focus {
                        target: target.clone(),
                        visible,
                    },
                    Effect::Reveal { target },
                ]
            }
            None => vec![Effect::Focus {
                target: ListTarget::Owner,
                visible,
            }],
        }
    }
}

fn changed_by(write: Write, by: ValueChange) -> ValueChange {
    match write {
        Write::Same => ValueChange::None,
        Write::Changed => by,
    }
}

/// Labels as one text, as vercel's `formatLabels` makes it in English. Without `max`, they are
/// joined with ", ": "Apple, Banana, Cherry". With it, the first `max` labels and a count of the
/// rest are joined as an English list: "Apple and Banana", "Apple, Banana, and 2 more".
pub fn format_labels<S: AsRef<str>>(labels: &[S], max: Option<usize>) -> String {
    let Some(max) = max else {
        return labels
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(", ");
    };
    let more = labels.len().checked_sub(max).filter(|&n| n > 0);
    let mut shown: Vec<Cow<'_, str>> = (labels.iter().take(max))
        .map(|label| Cow::Borrowed(label.as_ref()))
        .collect();
    shown.extend(more.map(|n| Cow::Owned(format!("{n} more"))));
    match shown.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}
