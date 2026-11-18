//! A menu is not a listbox. A disabled item still takes the cursor and typeahead (it is
//! announced, and does nothing), and checked state is a value of the item, not a selection.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::popup::{
    self, Change, CloseReason, InitialFocus, Opener, OpeningKey, Popup, PopupKind, PopupPolicy,
    Scoped,
};
use crate::typeahead::{Typeahead, search};
use crate::{Collection, Direction, Effect, Item, KeyName, KeyPress, Mods};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind<G> {
    Action,
    Checkbox,
    /// At most one item of a group is checked.
    Radio {
        group: G,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseOnSelect {
    /// An action closes it; a checkbox or radio item keeps it open.
    #[default]
    ByKind,
    Close,
    KeepOpen,
}

/// Menu rows: a [`Collection`] whose rows also say what kind of item they are. The checked
/// state is not here: the [`Menu`] holds it.
///
/// For a `Vec<T>` or `[T]`, implement [`MenuItem`] on `T` instead.
pub trait MenuCollection: Collection {
    type Group: Clone + Eq + Hash + Debug;

    fn kind(&self, index: usize) -> ItemKind<Self::Group>;

    fn close_on_select(&self, index: usize) -> CloseOnSelect {
        let _ = index;
        CloseOnSelect::ByKind
    }
}

pub trait MenuItem: Item {
    type Group: Clone + Eq + Hash + Debug;

    fn kind(&self) -> ItemKind<Self::Group>;

    fn close_on_select(&self) -> CloseOnSelect {
        CloseOnSelect::ByKind
    }
}

impl<T: MenuItem> MenuCollection for [T] {
    type Group = T::Group;

    fn kind(&self, index: usize) -> ItemKind<T::Group> {
        self[index].kind()
    }

    fn close_on_select(&self, index: usize) -> CloseOnSelect {
        self[index].close_on_select()
    }
}

impl<T: MenuItem> MenuCollection for Vec<T> {
    type Group = T::Group;

    fn kind(&self, index: usize) -> ItemKind<T::Group> {
        self[index].kind()
    }

    fn close_on_select(&self, index: usize) -> CloseOnSelect {
        self[index].close_on_select()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input<K> {
    Open(Opener),
    Close(CloseReason),
    /// The user activated the item holding this key: a press on it.
    Activate(K),
    /// The app sets a checkbox item's state. Invokes nothing.
    SetChecked {
        key: K,
        checked: bool,
    },
    /// The app checks a radio item, in the group its row names now. Invokes nothing.
    SetRadio {
        key: K,
    },
    SetDisabled(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation<K, G> {
    Action(K),
    /// `checked` is the item's new state.
    Checkbox {
        key: K,
        checked: bool,
    },
    Radio {
        key: K,
        group: G,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target<K> {
    /// The menu itself, with no item highlighted.
    Surface,
    Item(K),
}

#[must_use = "carry out the effects and the popup's return plan, and deliver the invocation"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K, G> {
    /// The input was the menu's: consume it.
    pub handled: bool,
    pub checks_changed: bool,
    pub invocation: Option<Invocation<K, G>>,
    /// An open's initial focus is already in `effects`; a close's return plan is the host's, from
    /// [`PopupPolicy::return_plan`].
    pub popup: Option<Change>,
    pub effects: Vec<Effect<Target<K>>>,
}

impl<K, G> Outcome<K, G> {
    fn new(handled: bool) -> Self {
        Outcome {
            handled,
            checks_changed: false,
            invocation: None,
            popup: None,
            effects: Vec::new(),
        }
    }
}

/// The menu's content. Its open phase is a [`Popup`] the caller passes in, which the window's
/// [`Overlays`](crate::overlay::Overlays) stores. The cursor and the typeahead query belong to
/// one session of that popup, so they start fresh however the last one ended.
#[derive(Clone, Debug)]
pub struct Menu<K, G> {
    open: Scoped<Transient<K>>,
    checks: HashSet<K>,
    radios: HashMap<G, K>,
    disabled: bool,
}

#[derive(Clone, Debug)]
struct Transient<K> {
    cursor: Option<Cursor<K>>,
    typeahead: Typeahead,
}

impl<K> Default for Transient<K> {
    fn default() -> Self {
        Transient {
            cursor: None,
            typeahead: Typeahead::default(),
        }
    }
}

#[derive(Clone, Debug)]
struct Cursor<K> {
    key: K,
    at: usize,
}

impl<K, G> Default for Menu<K, G>
where
    K: Clone + Eq + Hash + Debug,
    G: Clone + Eq + Hash + Debug,
{
    fn default() -> Self {
        Menu::new()
    }
}

impl<K, G> Menu<K, G>
where
    K: Clone + Eq + Hash + Debug,
    G: Clone + Eq + Hash + Debug,
{
    pub fn new() -> Self {
        Menu {
            open: Scoped::default(),
            checks: HashSet::new(),
            radios: HashMap::new(),
            disabled: false,
        }
    }

    /// The menu button preset: the policy its [`Popup`] opens under.
    pub fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Menu)
    }

    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The highlighted item, which may be a disabled one. `None` while closed, and after a
    /// press opened the menu until a key moves into it. An item that moved is followed; one
    /// that is gone leaves the cursor on the row at its old place.
    pub fn active<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<usize> {
        let cursor = self.open.get(popup.session())?.cursor.as_ref()?;
        let last = rows.len().checked_sub(1)?;
        if cursor.at <= last && rows.key(cursor.at) == cursor.key {
            return Some(cursor.at);
        }
        Some(rows.index_of(&cursor.key).unwrap_or(cursor.at.min(last)))
    }

    /// Whether row `index` is checked: `None` for an action. It follows the row's kind and
    /// group as they are now, so state stored for another kind or group doesn't show.
    pub fn checked<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> Option<bool> {
        let key = rows.key(index);
        match rows.kind(index) {
            ItemKind::Action => None,
            ItemKind::Checkbox => Some(self.checks.contains(&key)),
            ItemKind::Radio { group } => Some(self.radios.get(&group) == Some(&key)),
        }
    }

    /// The checked item of `group`, if a row still holds it as a radio item of that group.
    pub fn radio<'a, C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &'a self,
        rows: &C,
        group: &G,
    ) -> Option<&'a K> {
        self.radios.get(group).filter(|key| {
            rows.index_of(key).is_some_and(
                |i| matches!(rows.kind(i), ItemKind::Radio { group: g } if g == *group),
            )
        })
    }

    pub fn apply<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: Input<K>,
    ) -> Outcome<K, G> {
        match input {
            Input::Open(by) => self.open(rows, popup, by),
            Input::Close(reason) => self.close(popup, reason),
            Input::Activate(key) => self.activate(rows, popup, key),
            Input::SetChecked { key, checked } => Outcome {
                checks_changed: self.set_checked(key, checked),
                ..Outcome::new(true)
            },
            Input::SetRadio { key } => match rows.index_of(&key).map(|i| rows.kind(i)) {
                Some(ItemKind::Radio { group }) => Outcome {
                    checks_changed: self.set_radio(group, key),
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

    /// A key on the closed trigger: Enter, Space and Down open on the first item, Up on the
    /// last.
    pub fn on_trigger_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
    ) -> Outcome<K, G> {
        if self.disabled || popup.is_open() || press.mods != Mods::default() {
            return Outcome::new(false);
        }
        let key = match press.key {
            KeyName::Enter => OpeningKey::Enter,
            KeyName::Space => OpeningKey::Space,
            KeyName::Down => OpeningKey::Down,
            KeyName::Up => OpeningKey::Up,
            _ => return Outcome::new(false),
        };
        if press.repeat {
            return Outcome::new(true);
        }
        self.open(rows, popup, Opener::Keyboard(key))
    }

    /// A key in the open menu. The arrows wrap over every item, disabled ones included; Home,
    /// End and paging jump; typed text finds an item; Enter and Space activate the highlighted
    /// one; Escape and Tab close. Left and Right pass through: there are no submenus. Typed
    /// text is consumed even when it matches nothing, so no host typeahead sees it.
    pub fn on_popup_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<K, G> {
        if !popup.is_open() {
            return Outcome::new(false);
        }
        let Mods {
            shift,
            primary,
            alt,
        } = press.mods;
        let plain = !shift && !primary && !alt;
        let at = self.active(rows, popup);
        match press.key {
            KeyName::Escape if !primary && !alt => Outcome {
                handled: true,
                ..self.close(popup, CloseReason::Escape)
            },
            KeyName::Tab if !primary && !alt => self.close(
                popup,
                CloseReason::Tab(if shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                }),
            ),
            KeyName::Enter | KeyName::Space if plain => match at {
                Some(i) if !press.repeat => self.activate(rows, popup, rows.key(i)),
                _ => Outcome::new(true),
            },
            KeyName::Text(_) => {
                let Some(text) = press.typed() else {
                    return Outcome::new(false);
                };
                let to = search(
                    &EveryItemTakesCursor(rows),
                    self.transient(popup).typeahead.push(text, press.now),
                    at,
                );
                Outcome {
                    effects: self.move_to(rows, popup, to, true),
                    ..Outcome::new(true)
                }
            }
            key if plain && is_navigation(key) => {
                self.transient(popup).typeahead.clear();
                Outcome {
                    effects: self.move_to(rows, popup, step(key, at, rows.len(), page), true),
                    ..Outcome::new(true)
                }
            }
            _ => Outcome::new(false),
        }
    }

    /// Real focus is on the item holding `key`, or on the menu itself for `None`, however it
    /// got there: the cursor follows. Call it before each key in the open menu. It keeps the
    /// typeahead query, and ignores a key no row holds.
    pub fn observe_focus<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        key: Option<&K>,
    ) {
        if !popup.is_open() {
            return;
        }
        match key {
            None => self.transient(popup).cursor = None,
            Some(key) => {
                if let Some(at) = rows.index_of(key) {
                    self.transient(popup).cursor = Some(Cursor {
                        key: key.clone(),
                        at,
                    });
                }
            }
        }
    }

    fn open<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        by: Opener,
    ) -> Outcome<K, G> {
        if self.disabled {
            return Outcome::new(false);
        }
        let Some(change @ Change::Opened { focus, visible, .. }) =
            popup.apply(popup::Input::Open(by))
        else {
            return Outcome::new(false);
        };
        let last = rows.len().checked_sub(1);
        let to = match focus {
            InitialFocus::First => last.map(|_| 0),
            InitialFocus::Last => last,
            _ => None,
        };
        let effects = match to {
            Some(_) => self.move_to(rows, popup, to, visible),
            None => vec![Effect::Focus {
                target: Target::Surface,
                visible,
            }],
        };
        Outcome {
            popup: Some(change),
            effects,
            ..Outcome::new(true)
        }
    }

    fn close(&mut self, popup: &mut Popup, reason: CloseReason) -> Outcome<K, G> {
        let change = popup.apply(popup::Input::Close(reason));
        Outcome {
            popup: change,
            ..Outcome::new(change.is_some())
        }
    }

    fn activate<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        key: K,
    ) -> Outcome<K, G> {
        if !popup.is_open() {
            return Outcome::new(false);
        }
        let Some(i) = rows.index_of(&key) else {
            return Outcome::new(false);
        };
        if rows.disabled(i) {
            return Outcome::new(true);
        }
        let kind = rows.kind(i);
        let closes = match rows.close_on_select(i) {
            CloseOnSelect::ByKind => kind == ItemKind::Action,
            CloseOnSelect::Close => true,
            CloseOnSelect::KeepOpen => false,
        };
        let moved = self.active(rows, popup) != Some(i);
        let (invocation, checks_changed) = match kind {
            ItemKind::Action => (Invocation::Action(key), false),
            ItemKind::Checkbox => {
                let checked = !self.checks.contains(&key);
                self.set_checked(key.clone(), checked);
                (Invocation::Checkbox { key, checked }, true)
            }
            ItemKind::Radio { group } => {
                let changed = self.set_radio(group.clone(), key.clone());
                (Invocation::Radio { key, group }, changed)
            }
        };
        let mut out = Outcome {
            checks_changed,
            invocation: Some(invocation),
            ..Outcome::new(true)
        };
        if closes {
            out.popup = self.close(popup, CloseReason::Selection).popup;
        } else if moved {
            out.effects = self.move_to(rows, popup, Some(i), false);
        }
        out
    }

    fn set_checked(&mut self, key: K, checked: bool) -> bool {
        if checked {
            self.checks.insert(key)
        } else {
            self.checks.remove(&key)
        }
    }

    fn set_radio(&mut self, group: G, key: K) -> bool {
        self.radios.insert(group, key.clone()) != Some(key)
    }

    fn transient(&mut self, popup: &Popup) -> &mut Transient<K> {
        self.open
            .get_or_insert_with(popup.session(), Transient::default)
    }

    fn move_to<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        to: Option<usize>,
        visible: bool,
    ) -> Vec<Effect<Target<K>>> {
        let Some(at) = to else {
            return Vec::new();
        };
        let key = rows.key(at);
        self.transient(popup).cursor = Some(Cursor {
            key: key.clone(),
            at,
        });
        let target = Target::Item(key);
        vec![
            Effect::Focus {
                target: target.clone(),
                visible,
            },
            Effect::Reveal { target },
        ]
    }
}

fn is_navigation(key: KeyName<'_>) -> bool {
    matches!(
        key,
        KeyName::Up
            | KeyName::Down
            | KeyName::Home
            | KeyName::End
            | KeyName::PageUp
            | KeyName::PageDown
    )
}

fn step(key: KeyName<'_>, at: Option<usize>, n: usize, page: NonZeroUsize) -> Option<usize> {
    let last = n.checked_sub(1)?;
    Some(match (key, at) {
        (KeyName::Home, _) | (KeyName::Down | KeyName::PageDown, None) => 0,
        (KeyName::End, _) | (KeyName::Up | KeyName::PageUp, None) => last,
        (KeyName::Down, Some(i)) => (i + 1) % n,
        (KeyName::Up, Some(i)) => (i + last) % n,
        (KeyName::PageDown, Some(i)) => (i + page.get()).min(last),
        (KeyName::PageUp, Some(i)) => i.saturating_sub(page.get()),
        _ => return None,
    })
}

struct EveryItemTakesCursor<'a, C: ?Sized>(&'a C);

impl<C: Collection + ?Sized> Collection for EveryItemTakesCursor<'_, C> {
    type Key = C::Key;

    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, index: usize) -> C::Key {
        self.0.key(index)
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.0.label(index)
    }
}
