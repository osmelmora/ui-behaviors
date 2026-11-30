//! A cursor or a typeahead query never survives into the next phase.

use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::nav::{self, Disabled};
use crate::popup::{
    self, Change, CloseReason, InitialFocus, Opener, OpeningKey, Phase, Popup, PopupKind,
    PopupPolicy, Scoped, Session,
};
use crate::{
    Collection, Direction, Effect, KeyName, KeyPress, ListTarget, Listbox, Mods, Navigation,
    NavigationSelection,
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
    /// The user picked the option holding this key: a press on it.
    Choose(K),
    /// The app sets the value. Any key is accepted, a disabled or absent row's too.
    SetValue(Option<K>),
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
    /// The user changed it: a choice, typing, or a combobox's clear button.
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
    value: Option<K>,
    list: Scoped<Listbox<K>>,
    disabled: bool,
}

impl<K: Clone + Eq + Hash + Debug> Select<K> {
    /// An enabled select holding `value`. Any key is accepted, as for [`Input::SetValue`].
    pub fn new(value: Option<K>) -> Self {
        Select {
            value,
            list: Scoped::new(Session::default(), Listbox::none()),
            disabled: false,
        }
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

    /// The committed value, whatever its row is now: enabled, disabled or gone.
    pub fn value(&self) -> Option<&K> {
        self.value.as_ref()
    }

    /// The row holding the value now, a disabled one too. `None` with no value, when no row
    /// holds it, or when the row holding it is a group header or a separator.
    pub fn value_index<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.value
            .as_ref()
            .and_then(|key| rows.index_of(key))
            .filter(|&i| nav::takes(Disabled::Focus, rows, i))
    }

    /// Whether row `index` holds the value. True for a disabled row too, and never for a group
    /// header or a separator.
    pub fn is_value<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        self.value_index(rows) == Some(index)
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
            Input::Choose(key) => self.choose(rows, popup, key),
            Input::SetValue(value) => {
                let mut out = Outcome::new(true);
                out.value = self.commit(value, ValueChange::Programmatic);
                if let (ValueChange::Programmatic, Phase::Open { by }) = (out.value, popup.phase())
                {
                    self.seed(rows, popup, InitialFocus::SelectedOrFirst);
                    out.effects = self.landing(rows, popup, matches!(by, Opener::Keyboard(_)));
                }
                out
            }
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
    /// native select does.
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
            KeyName::Enter | KeyName::Space if plain => {
                self.choose_active(rows, popup, press.repeat)
            }
            KeyName::Up if alt && !shift && !primary && !secondary => {
                self.choose_active(rows, popup, press.repeat)
            }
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

    fn choose<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        key: K,
    ) -> Outcome<K> {
        if !popup.is_open() {
            return Outcome::new(false);
        }
        match rows.index_of(&key) {
            None => Outcome::new(false),
            Some(i) if !nav::pickable(rows, i) => Outcome::new(true),
            Some(_) => {
                let value = self.commit(Some(key), ValueChange::User);
                Outcome {
                    value,
                    ..self.close(popup, CloseReason::Selection)
                }
            }
        }
    }

    fn choose_active<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        repeat: bool,
    ) -> Outcome<K> {
        match self.active(rows, popup) {
            Some(i) if !repeat => self.choose(rows, popup, rows.key(i)),
            _ => Outcome::new(true),
        }
    }

    fn commit(&mut self, value: Option<K>, by: ValueChange) -> ValueChange {
        if self.value == value {
            return ValueChange::None;
        }
        self.value = value;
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
        let enabled_value = self.value_index(rows).filter(|&i| nav::pickable(rows, i));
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
