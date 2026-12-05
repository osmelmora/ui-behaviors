//! A menu is not a listbox. A disabled item still takes the cursor and typeahead (it is
//! announced, and does nothing), and checked state is a value of the item, not a selection.
//!
//! A menu is a tree. An [`ItemKind::Submenu`] row opens the rows its collection gives for it
//! ([`MenuCollection::submenu`]) as a nested menu, to any depth. The whole tree is one popup
//! of the window's [`Overlays`](crate::overlay::Overlays): the root's. Its submenus are levels
//! of that popup's session ([`Level`]), each named by the key of the row that opens it. So
//! they close with the root however it closes, and at most one path of submenus is open.
//!
//! The menu owns hover intent too. A hover highlights a row at once and opens a submenu row
//! once the pointer has rested on it for [`MenuTiming::open_delay`], and the safe area
//! ([`crate::safe_area`]) keeps a pointer that crosses sibling rows on its way to an open
//! submenu from switching it. Only a move over a sibling row judges such a crossing. Those
//! timers are the menu's: the host asks [`Menu::next_wake`] after each input and calls
//! [`Menu::tick`] when that time comes.

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::geometry::{Point, Rect};
use crate::menu_tree::{Highlight, LevelState, Opened, OverRow, Tree};
use crate::nav::{self, Policy};
use crate::overlay::PopupId;
use crate::popup::{
    self, Change, CloseReason, InitialFocus, Opener, OpeningKey, OutsideTarget, Popup, PopupKind,
    PopupPolicy, Scoped,
};
use crate::typeahead::find;
use crate::{
    Collection, Cursor, Direction, Effect, Item, KeyName, KeyPress, LayoutDirection, Mods,
    Navigation,
};

/// What kind of item a menu row is: what activating it does, and whether it has a checked
/// state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind<G> {
    /// Activating it invokes the app's action ([`Invocation::Action`]) and, by default, closes
    /// the menu.
    Action,
    /// Activating it flips its checked state, which the [`Menu`] holds, and by default keeps
    /// the menu open.
    Checkbox,
    /// At most one item of a group is checked.
    Radio {
        /// The group the item belongs to.
        group: G,
    },
    /// Opens a nested menu of the rows [`MenuCollection::submenu`] gives for it.
    Submenu,
}

/// Whether activating an item closes the menu. A submenu row only opens its submenu, whatever
/// this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseOnSelect {
    /// An action closes it; a checkbox or radio item keeps it open.
    #[default]
    ByKind,
    /// The item closes it, a checkbox or radio item too.
    Close,
    /// The item keeps it open, an action too.
    KeepOpen,
}

/// Menu rows: a [`Collection`] whose rows also say what kind of item they are. The checked
/// state is not here: the [`Menu`] holds it.
///
/// Keys are unique across the whole tree, submenus included: the checked state and the open
/// levels name rows by key alone.
///
/// For a `Vec<T>` or `[T]`, implement [`MenuItem`] on `T` instead.
pub trait MenuCollection: Collection {
    /// What names a radio group ([`ItemKind::Radio`]).
    type Group: Clone + Eq + Hash + Debug;

    /// What kind of item row `index` is.
    fn kind(&self, index: usize) -> ItemKind<Self::Group>;

    /// Whether activating row `index` closes the menu. The default goes by its kind
    /// ([`CloseOnSelect::ByKind`]).
    fn close_on_select(&self, index: usize) -> CloseOnSelect {
        let _ = index;
        CloseOnSelect::ByKind
    }

    /// The rows of the submenu that row `index` opens. Read only for an
    /// [`ItemKind::Submenu`] row, where `None` opens nothing.
    fn submenu(&self, index: usize) -> Option<&Self> {
        let _ = index;
        None
    }
}

/// One row of a plain `Vec<T>` or `[T]`, which then is a [`MenuCollection`] with no
/// conversion. A submenu item holds its own rows ([`MenuItem::submenu`]).
pub trait MenuItem: Item {
    /// What names a radio group ([`ItemKind::Radio`]).
    type Group: Clone + Eq + Hash + Debug;

    /// What kind of item this is.
    fn kind(&self) -> ItemKind<Self::Group>;

    /// Whether activating this item closes the menu. The default goes by its kind
    /// ([`CloseOnSelect::ByKind`]).
    fn close_on_select(&self) -> CloseOnSelect {
        CloseOnSelect::ByKind
    }

    /// The rows of the submenu this item opens, for an [`ItemKind::Submenu`] item.
    fn submenu(&self) -> Option<&Vec<Self>>
    where
        Self: Sized,
    {
        None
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

    fn submenu(&self, index: usize) -> Option<&Self> {
        self[index].submenu().map(Vec::as_slice)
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

    fn submenu(&self, index: usize) -> Option<&Self> {
        self[index].submenu()
    }
}

/// A level of an open menu: the menu itself, or the submenu that the row keyed `K` opens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Level<K> {
    /// The menu itself.
    Root,
    /// The submenu that the row holding this key opens.
    Sub(K),
}

/// The menu's hover timings, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuTiming {
    /// The pointer rests this long on a submenu row before its submenu opens. Every move over
    /// the row starts the wait again.
    pub open_delay: f64,
    /// A pointer crossing to an open submenu that rests this long gives the crossing up: the
    /// row under it takes over.
    pub rest: f64,
}

impl Default for MenuTiming {
    fn default() -> Self {
        MenuTiming {
            open_delay: 0.1,
            rest: 0.3,
        }
    }
}

/// What a context menu opened on, for the host to anchor it to.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    /// A point, in window points: where the pointer pressed.
    Point(Point),
    /// An element, by the host's own name for it: the one that held focus when the keyboard
    /// opened the menu.
    Element(String),
}

/// What the user, the app or the host's layout did, for [`Menu::apply`]. Keys go to
/// [`Menu::on_trigger_key`] and [`Menu::on_popup_key`], the pointer to [`Menu::pointer`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Input<K> {
    /// Open on the trigger. A press focuses the menu itself, Up the last item, any other
    /// opener the first. While open it does nothing.
    Open(Opener),
    /// Open at a point, in window points: a context menu. While open it opens there afresh,
    /// so its submenus close and focus goes where the opener says.
    OpenAt(Opener, Point),
    /// Open on an element the host names: a context menu the keyboard opened, on the element
    /// that held focus. While open it opens afresh, as [`Input::OpenAt`] does.
    OpenOn(Opener, String),
    /// Close the whole menu, its submenus with it, when its policy allows the reason.
    Close(CloseReason),
    /// The user pressed the item holding this key, at any open level. A submenu row opens its
    /// submenu and keeps focus.
    Activate(K),
    /// The app sets a checkbox item's state. Invokes nothing.
    SetChecked {
        /// The item's key, at any level.
        key: K,
        /// Whether it is checked now.
        checked: bool,
    },
    /// The app checks a radio item, in the group its row names now. Invokes nothing.
    SetRadio {
        /// The item's key, at any level.
        key: K,
    },
    /// The app disables or enables the whole menu. Disabling closes it, and a disabled menu
    /// doesn't open.
    SetDisabled(bool),
    /// The host laid `level`'s surface out at `rect`, in window points. Repeatable. The rect
    /// stands until the next report, across opens: a host reports a surface when it shows and
    /// when it moves, and one that opens again where it was reports nothing.
    LaidOut {
        /// The level whose surface it is.
        level: Level<K>,
        /// The surface's bounds.
        rect: Rect,
    },
    /// The host laid a context menu's area out at this rect, in window points as it shows.
    /// Repeatable, and it stands like a level's.
    AreaLaidOut(Rect),
}

/// What the pointer did over an open menu, as the host reports it. Points are window points.
///
/// A host reports a move over a row as [`PointerInput::Over`], and may report the same move
/// as [`PointerInput::Moved`] too, in either order. It reports a row the pointer left after
/// the move that took the pointer off it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PointerInput<K> {
    /// The pointer moved to `at`, which is over the row keyed `row`, at any open level.
    Over {
        /// The key of the row under the pointer.
        row: K,
        /// Where the pointer is, in window points.
        at: Point,
    },
    /// The pointer left the row holding this key.
    Left(K),
    /// The pointer moved to this point, wherever the host sees it: over a row, in a gap
    /// beside one, or off the menu. Only the point is recorded, as where a crossing starts
    /// from if the pointer just left a row.
    Moved(Point),
    /// A secondary press (a right-click) at this point while the menu is open. Over the menu
    /// it does nothing. Inside the area ([`Input::AreaLaidOut`]) the menu opens afresh
    /// there. Anywhere else it closes the menu.
    Secondary(Point),
}

/// An item the user activated, at any level, for the app to act on. A submenu row and the
/// app's own `Set…` inputs invoke nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation<K, G> {
    /// The action item holding this key: run its action.
    Action(K),
    /// `checked` is the item's new state.
    Checkbox {
        /// The checkbox item's key.
        key: K,
        /// Whether it is checked now.
        checked: bool,
    },
    /// A radio item, now the checked one of its group, whether or not it was before.
    Radio {
        /// The radio item's key.
        key: K,
        /// Its group, as its row names it now.
        group: G,
    },
}

/// What a focus or reveal effect of the menu names, for the host to find the element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target<K> {
    /// The menu itself, with no item highlighted.
    Surface,
    /// The submenu that the row keyed `K` opens, with no item highlighted.
    Submenu(K),
    /// The item holding this key, at any open level.
    Item(K),
}

/// One open level, for the view: its rows and what shows on them.
#[non_exhaustive]
pub struct OpenLevel<'a, C: MenuCollection + ?Sized> {
    /// Which level this is.
    pub level: Level<C::Key>,
    /// The level's rows: the menu's own, or those its submenu row gives.
    pub rows: &'a C,
    /// The highlighted row, which may be disabled.
    pub active: Option<usize>,
    /// The highlighted row's submenu is open: it is the next level.
    pub expanded: bool,
}

/// What one input did to the menu. Carry out `effects` and the popup's return plan, then hand
/// `invocation` to the app.
#[must_use = "carry out the effects and the popup's return plan, and deliver the invocation"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K, G> {
    /// The input was the menu's: consume the event that carried it. A pointer move, a leave
    /// and a tick carry none.
    pub consume: bool,
    /// `false` promises that nothing the view shows changed, so the host can skip drawing.
    pub changed: bool,
    /// The checked state the menu holds changed: a checkbox flipped, a radio group's checked
    /// item moved, or a `Set…` input changed one.
    pub checks_changed: bool,
    /// The item the user activated, for the app to act on.
    pub invocation: Option<Invocation<K, G>>,
    /// An open's initial focus is already in `effects`; a close's return plan is the host's, from
    /// [`PopupPolicy::return_plan`].
    pub popup: Option<Change>,
    /// Where real focus goes and what scrolls into view.
    pub effects: Vec<Effect<Target<K>>>,
}

impl<K, G> Outcome<K, G> {
    fn taken() -> Self {
        Outcome::taken_if(true)
    }

    fn passed() -> Self {
        Outcome::taken_if(false)
    }

    fn taken_if(taken: bool) -> Self {
        Outcome {
            consume: taken,
            changed: taken,
            checks_changed: false,
            invocation: None,
            popup: None,
            effects: Vec::new(),
        }
    }
}

/// The menu's content and its open tree. Its open phase is a [`Popup`] the caller passes in,
/// which the window's [`Overlays`](crate::overlay::Overlays) stores. Everything one open
/// shows (highlights, typeahead, open submenus, hover intent, a context menu's anchor) belongs
/// to one session of that popup, so it starts fresh however the last one ended. Two popups
/// that share one `Menu` never read each other's, because a session names its popup.
#[derive(Clone, Debug)]
pub struct Menu<K, G> {
    open: Scoped<Tree<K>>,
    laid_out: HashMap<Option<PopupId>, LaidOut<K>>,
    checks: HashSet<K>,
    radios: HashMap<G, K>,
    disabled: bool,
    timing: MenuTiming,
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

/// Where the host last laid one popup's menu out. It is no part of an open's tree: the
/// surfaces of a menu that opens again where it was report nothing new.
#[derive(Clone, Debug)]
struct LaidOut<K> {
    area: Option<Rect>,
    levels: HashMap<Level<K>, Rect>,
}

impl<K> Default for LaidOut<K> {
    fn default() -> Self {
        LaidOut {
            area: None,
            levels: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activated {
    Key,
    Press,
}

impl<K, G> Menu<K, G>
where
    K: Clone + Eq + Hash + Debug,
    G: Clone + Eq + Hash + Debug,
{
    /// An enabled menu with nothing checked, on the default hover timings.
    pub fn new() -> Self {
        Menu::with_timing(MenuTiming::default())
    }

    /// An enabled menu with nothing checked, on these hover timings.
    pub fn with_timing(timing: MenuTiming) -> Self {
        Menu {
            open: Scoped::default(),
            laid_out: HashMap::new(),
            checks: HashSet::new(),
            radios: HashMap::new(),
            disabled: false,
            timing,
        }
    }

    /// The menu preset: the policy a menu button's [`Popup`] and a context menu's open under.
    pub fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Menu)
    }

    /// Whether the app disabled the menu ([`Input::SetDisabled`]). A disabled menu doesn't open.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The root level's highlighted item, which may be a disabled one. `None` while closed,
    /// and after a press opened the menu until a key or the pointer picks a row. An item that
    /// moved is followed; one that is gone leaves the cursor on the row at its old place.
    pub fn active<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<usize> {
        self.levels(rows, popup).first()?.active
    }

    /// The open levels, the root first, each with its rows and its highlight. Empty while
    /// closed. A level whose trigger row is gone, is a group header or a separator now, or no
    /// longer opens a submenu, ends the list.
    pub fn levels<'a, C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &'a C,
        popup: &Popup,
    ) -> Vec<OpenLevel<'a, C>> {
        if !popup.is_open() {
            return Vec::new();
        }
        let fresh = Tree::default();
        let tree = self.open.get(popup.session()).unwrap_or(&fresh);
        let mut levels = Vec::new();
        let (mut level, mut level_rows, mut state) = (Level::Root, rows, &tree.root);
        loop {
            let child = state.opened().and_then(|opened| {
                let child_rows = child_rows(level_rows, opened.cursor.key())?;
                Some((opened, child_rows))
            });
            levels.push(OpenLevel {
                level,
                rows: level_rows,
                active: state
                    .cursor()
                    .and_then(|cursor| cursor.index_in(level_rows, Policy::MENU.disabled)),
                expanded: child.is_some(),
            });
            let Some((opened, child_rows)) = child else {
                return levels;
            };
            level = Level::Sub(opened.cursor.key().clone());
            level_rows = child_rows;
            state = &opened.child;
        }
    }

    /// What a context menu opened on. `None` for a menu on its trigger, and for a context
    /// menu opened with a bare [`Input::Open`].
    pub fn anchor(&self, popup: &Popup) -> Option<&Anchor> {
        self.tree_of(popup)?.anchor.as_ref()
    }

    /// Where the host last laid `popup`'s area out ([`Input::AreaLaidOut`]).
    pub fn area(&self, popup: &Popup) -> Option<Rect> {
        self.laid_out.get(&popup.session().popup())?.area
    }

    /// The tree's next timer, on the clock its inputs come on: a submenu row's open delay, or
    /// a crossing's rest. The host wakes then and calls [`Menu::tick`].
    pub fn next_wake(&self, popup: &Popup) -> Option<f64> {
        self.tree_of(popup)?.next_wake()
    }

    /// Whether row `index` of `rows` is checked: `None` for an action or a submenu row, a group
    /// header or a separator. It follows the row's kind and group as they are now, so state
    /// stored for another kind or group doesn't show. `rows` is the level the row is in.
    pub fn checked<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> Option<bool> {
        if !nav::takes(Policy::MENU.disabled, rows, index) {
            return None;
        }
        let key = rows.key(index);
        match rows.kind(index) {
            ItemKind::Action | ItemKind::Submenu => None,
            ItemKind::Checkbox => Some(self.checks.contains(&key)),
            ItemKind::Radio { group } => Some(self.radios.get(&group) == Some(&key)),
        }
    }

    /// The checked item of `group`, if a row anywhere in the tree still holds it as a radio
    /// item of that group. A group header or a separator holds no radio item.
    pub fn radio<'a, C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &'a self,
        rows: &C,
        group: &G,
    ) -> Option<&'a K> {
        let in_group = |(rows, i): (&C, usize)| match rows.kind(i) {
            ItemKind::Radio { group: g } => {
                g == *group && nav::takes(Policy::MENU.disabled, rows, i)
            }
            _ => false,
        };
        self.radios
            .get(group)
            .filter(|key| find_in_whole_tree(rows, key).is_some_and(in_group))
    }

    /// One input from the user, the app or the host's layout. See [`Input`].
    pub fn apply<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: Input<K>,
    ) -> Outcome<K, G> {
        match input {
            Input::Open(by) => self.open(rows, popup, by, None),
            Input::OpenAt(by, at) => self.open_afresh(rows, popup, by, Anchor::Point(at)),
            Input::OpenOn(by, element) => {
                self.open_afresh(rows, popup, by, Anchor::Element(element))
            }
            Input::Close(reason) => self.close(popup, reason),
            Input::Activate(key) => {
                let open = self.prune_stale_levels(rows, popup);
                match find_in_open_levels(&open, &key) {
                    Some((depth, i)) => self.activate(&open, popup, depth, i, Activated::Press),
                    None => Outcome::passed(),
                }
            }
            Input::SetChecked { key, checked } => Outcome {
                checks_changed: self.set_checked(key, checked),
                ..Outcome::taken()
            },
            Input::SetRadio { key } => {
                match find_in_whole_tree(rows, &key).map(|(rows, i)| rows.kind(i)) {
                    Some(ItemKind::Radio { group }) => Outcome {
                        checks_changed: self.set_radio(group, key),
                        ..Outcome::taken()
                    },
                    _ => Outcome::passed(),
                }
            }
            Input::SetDisabled(disabled) => {
                self.disabled = disabled;
                let closed = if disabled {
                    self.close(popup, CloseReason::Disabled)
                } else {
                    Outcome::taken()
                };
                Outcome {
                    consume: true,
                    changed: true,
                    ..closed
                }
            }
            Input::LaidOut { level, rect } => {
                self.laid_out_mut(popup).levels.insert(level, rect);
                Outcome::taken()
            }
            Input::AreaLaidOut(rect) => {
                self.laid_out_mut(popup).area = Some(rect);
                Outcome::taken()
            }
        }
    }

    /// A key on the closed trigger: Enter, Space and Down open on the first item, a disabled
    /// one included, as vercel's does, and Up on the last.
    pub fn on_trigger_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
    ) -> Outcome<K, G> {
        if self.disabled || popup.is_open() || press.mods != Mods::default() {
            return Outcome::passed();
        }
        let key = match press.key {
            KeyName::Enter => OpeningKey::Enter,
            KeyName::Space => OpeningKey::Space,
            KeyName::Down => OpeningKey::Down,
            KeyName::Up => OpeningKey::Up,
            _ => return Outcome::passed(),
        };
        if press.repeat {
            return Outcome::taken();
        }
        self.open(rows, popup, Opener::Keyboard(key), None)
    }

    /// A key heard in the open menu's `level`. The arrows wrap over the level's items,
    /// disabled ones included, and pass over group headers and separators. Home, End and
    /// paging jump; typed text finds an item; Enter and Space activate the highlighted one.
    /// Then, with `dir` the layout's direction:
    ///
    /// | Key | In the root | In a submenu |
    /// |---|---|---|
    /// | Right (Left in RTL), Enter or Space on a submenu row | opens it on its first enabled item, or on itself when it has none | same |
    /// | Right (Left in RTL) on any other row | passes through | same |
    /// | Left (Right in RTL) | passes through | closes this level, focus on its row |
    /// | Escape | closes the whole menu | closes this level, focus on its row |
    /// | Tab | closes the whole menu and moves on | same |
    ///
    /// A disabled submenu row takes those keys and opens nothing. Moving the highlight off a
    /// row whose submenu is open closes that submenu. A key for a level that isn't open
    /// passes through. Typed text is consumed even when it matches nothing, so no host
    /// typeahead sees it. While a typeahead query is live, Space adds a space to it, as
    /// vercel's does, and activates only when no item matches the longer query.
    pub fn on_popup_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        level: &Level<K>,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
        dir: LayoutDirection,
    ) -> Outcome<K, G> {
        let open = self.prune_stale_levels(rows, popup);
        let Some(depth) = self
            .depth_of(popup, level)
            .filter(|depth| *depth < open.len())
        else {
            return Outcome::passed();
        };
        let rows = open[depth];
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let plain = !shift && !primary && !alt && !secondary;
        let Some(state) = self.tree(popup).level_mut(depth) else {
            return Outcome::passed();
        };
        let at = state
            .cursor()
            .and_then(|cursor| cursor.index_in(rows, Policy::MENU.disabled));
        let (into, out_of) = match dir {
            LayoutDirection::LeftToRight => (KeyName::Right, KeyName::Left),
            LayoutDirection::RightToLeft => (KeyName::Left, KeyName::Right),
        };
        if press.key == KeyName::Space && plain && !state.typeahead.query(press.now).is_empty() {
            let query = state.typeahead.push(" ", press.now);
            if let Some(to) = find(rows, query, at, Policy::MENU.disabled) {
                return Outcome {
                    effects: self.move_to(rows, popup, depth, Some(to), true),
                    ..Outcome::taken()
                };
            }
            state.typeahead.clear();
        }
        match press.key {
            KeyName::Escape if !primary && !alt && !secondary && depth == 0 => Outcome {
                consume: true,
                ..self.close(popup, CloseReason::Escape)
            },
            KeyName::Escape if !primary && !alt && !secondary => self.close_level(popup, depth),
            KeyName::Tab if !primary && !alt && !secondary => self.close(
                popup,
                CloseReason::Tab(if shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                }),
            ),
            KeyName::Enter | KeyName::Space if plain => match at {
                Some(i) if !press.repeat => self.activate(&open, popup, depth, i, Activated::Key),
                _ => Outcome::taken(),
            },
            key if plain && key == into => match at {
                Some(i) if rows.kind(i) == ItemKind::Submenu && !press.repeat => {
                    self.activate(&open, popup, depth, i, Activated::Key)
                }
                Some(i) if rows.kind(i) == ItemKind::Submenu => Outcome::taken(),
                _ => Outcome::passed(),
            },
            key if plain && key == out_of && depth > 0 => self.close_level(popup, depth),
            KeyName::Text(_) => {
                let Some(text) = press.typed() else {
                    return Outcome::passed();
                };
                let query = state.typeahead.push(text, press.now);
                let to = find(rows, query, at, Policy::MENU.disabled);
                Outcome {
                    effects: self.move_to(rows, popup, depth, to, true),
                    ..Outcome::taken()
                }
            }
            key if plain => match navigation(key, page) {
                Some(to) => {
                    state.typeahead.clear();
                    let to = Policy::MENU.land(rows, at, &to);
                    Outcome {
                        effects: self.move_to(rows, popup, depth, to, true),
                        ..Outcome::taken()
                    }
                }
                None => Outcome::passed(),
            },
            _ => Outcome::passed(),
        }
    }

    /// Real focus is on the item of `level` holding `key`, or on `level`'s own surface for
    /// `None`, however it got there: the level's highlight follows. Call it before each key in
    /// the open menu. It keeps the typeahead query and an open submenu's trigger, and ignores
    /// a key no row of the level holds.
    pub fn observe_focus<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        level: &Level<K>,
        key: Option<&K>,
    ) {
        let open = self.prune_stale_levels(rows, popup);
        let Some(depth) = self
            .depth_of(popup, level)
            .filter(|depth| *depth < open.len())
        else {
            return;
        };
        let Some(state) = self.tree(popup).level_mut(depth) else {
            return;
        };
        match key {
            None => {
                if let Highlight::Row(_) = state.highlight {
                    state.highlight = Highlight::NoRowYet;
                }
            }
            Some(key) => {
                let highlighted = state.cursor().is_some_and(|cursor| cursor.key() == key);
                if let Some(cursor) =
                    Cursor::at(open[depth], key, Policy::MENU.disabled).filter(|_| !highlighted)
                {
                    state.highlight(cursor);
                }
            }
        }
    }

    /// What the pointer did over the open menu, at `now`.
    ///
    /// - **Move over a row.** The row takes its level's highlight. Real focus follows, with
    ///   no ring, when the pointer came onto the row with this move or the row wasn't the
    ///   highlight. A submenu open from another row of the level closes. A submenu row
    ///   starts its open delay, and each further move over it starts the delay again, so
    ///   the submenu opens once the pointer has rested on the row that long. Moving over
    ///   the row of the open submenu keeps that submenu.
    /// - **Leave a row.** Its pending open is dropped. Leaving the row of an open submenu
    ///   starts a crossing at the last point reported, unless the pointer is already in the
    ///   submenu. So does moving from that row straight onto a sibling. A crossing needs the
    ///   submenu's layout ([`Input::LaidOut`]), and there is none before the host reported it.
    /// - **While a crossing holds,** a move over a sibling of the open submenu's row changes
    ///   nothing, and each one that holds re-arms the rest timer. Only those moves judge the
    ///   crossing. One outside the triangle, or one that backs off, ends it and the sibling
    ///   takes over. A move over a gap or off the menus never ends it, so a pointer that
    ///   slips off the menus and comes back closer still holds. A point inside the submenu
    ///   ends it: the pointer arrived.
    /// - **A row that reports the pointer where it reported it last** changes nothing: the
    ///   pointer rests there, and takes nothing back from the keyboard.
    /// - **Secondary press.** See [`PointerInput::Secondary`].
    ///
    /// Every change the view shows comes with a focus effect or a popup change, and
    /// [`Outcome::changed`] says there was one.
    pub fn pointer<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: PointerInput<K>,
        now: f64,
    ) -> Outcome<K, G> {
        let open = self.prune_stale_levels(rows, popup);
        if open.is_empty() {
            return Outcome::passed();
        }
        let timing = self.timing;
        let laid_out = self.laid_out.get(&popup.session().popup());
        let submenu_of = |trigger: &K| {
            let rect = laid_out?.levels.get(&Level::Sub(trigger.clone()))?;
            Some(*rect)
        };
        let tree = self.open.get_or_insert_with(popup.session(), Tree::default);
        let mut effects = Vec::new();
        match input {
            PointerInput::Secondary(at) => return self.secondary_press(rows, popup, at),
            PointerInput::Moved(at) => tree.record_pointer(at, submenu_of),
            PointerInput::Over { row, at } => {
                tree.record_pointer(at, submenu_of);
                let found = find_in_open_levels(&open, &row);
                if found
                    .is_some_and(|(depth, i)| !nav::takes(Policy::MENU.disabled, open[depth], i))
                {
                    return Outcome::passed();
                }
                let over = OverRow {
                    row: row.clone(),
                    at,
                };
                if tree.pointer.over.as_ref() == Some(&over) {
                    return Outcome::passed();
                }
                let came_from = tree.pointer.over.replace(over).map(|over| over.row);
                let Some((depth, i)) = found else {
                    return Outcome::passed();
                };
                for above in 0..depth {
                    if let Some(opened) = tree.level_mut(above).and_then(LevelState::opened_mut) {
                        opened.crossing = None;
                    }
                }
                let Some(state) = tree.level_mut(depth) else {
                    return Outcome::passed();
                };
                if let Some(opened) = state.opened_mut() {
                    if *opened.cursor.key() == row {
                        opened.crossing = None;
                    } else if came_from.as_ref() == Some(opened.cursor.key()) {
                        let submenu = submenu_of(opened.cursor.key());
                        opened.try_start_crossing(Some(at), submenu, now, timing.rest);
                    } else {
                        let submenu = submenu_of(opened.cursor.key());
                        opened.judge_crossing_over_a_sibling(at, submenu, now, timing.rest);
                    }
                }
                let arrived = came_from.as_ref() != Some(&row);
                let opens_at = now + timing.open_delay;
                effects.extend(hover_row(state, open[depth], i, arrived, opens_at));
            }
            PointerInput::Left(row) => {
                if tree
                    .pointer
                    .over
                    .as_ref()
                    .is_some_and(|over| over.row == row)
                {
                    tree.pointer.over = None;
                }
                let at = tree.pointer.at;
                let level =
                    find_in_open_levels(&open, &row).and_then(|(depth, _)| tree.level_mut(depth));
                match level.map(|level| &mut level.highlight) {
                    Some(Highlight::Row(pending)) if *pending.cursor.key() == row => {
                        pending.opens_at = None;
                    }
                    Some(Highlight::Open(opened)) if *opened.cursor.key() == row => {
                        opened.try_start_crossing(at, submenu_of(&row), now, timing.rest);
                    }
                    _ => {}
                }
            }
        }
        Outcome {
            changed: !effects.is_empty(),
            effects,
            ..Outcome::passed()
        }
    }

    /// The menu's timers at `now`. A submenu row whose open delay ran out opens, with focus
    /// staying where it is. A crossing that rested past its timer ends, and the row under the
    /// pointer takes over. Repeatable: a second call at the same `now` changes nothing.
    pub fn tick<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        now: f64,
    ) -> Outcome<K, G> {
        let open = self.prune_stale_levels(rows, popup);
        let timing = self.timing;
        let mut effects = Vec::new();
        let mut opened_one = false;
        for (depth, rows) in open.iter().enumerate() {
            let tree = self.tree(popup);
            let under_pointer = tree.pointer.over.as_ref();
            let under_pointer = under_pointer
                .and_then(|over| rows.index_of(&over.row))
                .filter(|&i| nav::takes(Policy::MENU.disabled, *rows, i));
            let Some(state) = tree.level_mut(depth) else {
                break;
            };
            match &mut state.highlight {
                Highlight::Open(opened)
                    if opened.crossing.is_some_and(|safe| safe.expired(now)) =>
                {
                    opened.crossing = None;
                    if let Some(i) = under_pointer {
                        let opens_at = now + timing.open_delay;
                        effects.extend(hover_row(state, *rows, i, false, opens_at));
                    }
                }
                Highlight::Row(pending) if pending.opens_at.is_some_and(|due| now >= due) => {
                    pending.opens_at = None;
                    let cursor = pending.cursor.clone();
                    if rows
                        .index_of(cursor.key())
                        .is_some_and(|i| opens_submenu(*rows, i))
                    {
                        state.open_child(cursor);
                        opened_one = true;
                    }
                }
                Highlight::NoRowYet | Highlight::Row(_) | Highlight::Open(_) => {}
            }
        }
        Outcome {
            changed: opened_one || !effects.is_empty(),
            effects,
            ..Outcome::passed()
        }
    }

    pub(crate) fn open_child_of_root<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        i: usize,
        focus: InitialFocus,
        visible: bool,
    ) -> Vec<Effect<Target<K>>> {
        let key = rows.key(i);
        let Some(child) = child_rows(rows, &key) else {
            return Vec::new();
        };
        let root = &mut self.tree(popup).root;
        root.close_child();
        root.open_child(Cursor::from_trusted_index(rows, i));
        let to = match focus {
            InitialFocus::First => Policy::MENU.land(child, None, &Navigation::First),
            InitialFocus::Last => Policy::MENU.land(child, None, &Navigation::Last),
            _ => None,
        };
        match to {
            Some(_) => self.move_to(child, popup, 1, to, visible),
            None => vec![Effect::Focus {
                target: Target::Submenu(key),
                visible,
            }],
        }
    }

    pub(crate) fn laid_out(&self, popup: &Popup, level: &Level<K>) -> Option<Rect> {
        let laid_out = self.laid_out.get(&popup.session().popup())?;
        laid_out.levels.get(level).copied()
    }

    pub(crate) fn pointer_over_a_row(&self, popup: &Popup) -> bool {
        self.tree_of(popup)
            .is_some_and(|tree| tree.pointer.over.is_some())
    }

    fn secondary_press<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        at: Point,
    ) -> Outcome<K, G> {
        let laid_out = self.laid_out.get(&popup.session().popup());
        let holds = |rect: Option<&Rect>| rect.is_some_and(|rect| rect.contains(at));
        let over_the_menu = self
            .levels(rows, popup)
            .iter()
            .any(|open| holds(laid_out.and_then(|laid_out| laid_out.levels.get(&open.level))));
        let in_the_area = holds(laid_out.and_then(|laid_out| laid_out.area.as_ref()));
        if over_the_menu {
            Outcome {
                consume: true,
                ..Outcome::passed()
            }
        } else if in_the_area {
            self.apply(rows, popup, Input::OpenAt(Opener::Press, at))
        } else {
            Outcome {
                consume: true,
                ..self.close(popup, CloseReason::OutsidePress(OutsideTarget::Blocked))
            }
        }
    }

    fn open_afresh<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        by: Opener,
        on: Anchor,
    ) -> Outcome<K, G> {
        if self.disabled {
            return Outcome::passed();
        }
        let _ = popup.apply(popup::Input::Close(CloseReason::Takeover));
        self.open(rows, popup, by, Some(on))
    }

    fn open<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        by: Opener,
        on: Option<Anchor>,
    ) -> Outcome<K, G> {
        if self.disabled {
            return Outcome::passed();
        }
        let Some(change @ Change::Opened { focus, visible, .. }) =
            popup.apply(popup::Input::Open(by))
        else {
            return Outcome::passed();
        };
        self.tree(popup).anchor = on;
        let to = match focus {
            InitialFocus::First => Policy::MENU.land(rows, None, &Navigation::First),
            InitialFocus::Last => Policy::MENU.land(rows, None, &Navigation::Last),
            _ => None,
        };
        let effects = match to {
            Some(_) => self.move_to(rows, popup, 0, to, visible),
            None => vec![Effect::Focus {
                target: Target::Surface,
                visible,
            }],
        };
        Outcome {
            popup: Some(change),
            effects,
            ..Outcome::taken()
        }
    }

    fn close(&mut self, popup: &mut Popup, reason: CloseReason) -> Outcome<K, G> {
        let change = popup.apply(popup::Input::Close(reason));
        Outcome {
            popup: change,
            ..Outcome::taken_if(change.is_some())
        }
    }

    fn close_level(&mut self, popup: &Popup, depth: usize) -> Outcome<K, G> {
        let parent = depth
            .checked_sub(1)
            .and_then(|above| self.tree(popup).level_mut(above));
        let Some((parent, trigger)) = parent.and_then(|parent| {
            let trigger = parent.opened()?.cursor.key().clone();
            Some((parent, trigger))
        }) else {
            return Outcome::passed();
        };
        parent.close_child();
        let target = Target::Item(trigger);
        Outcome {
            effects: vec![
                Effect::Focus {
                    target: target.clone(),
                    visible: true,
                },
                Effect::Reveal { target },
            ],
            ..Outcome::taken()
        }
    }

    fn activate<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        open: &[&C],
        popup: &mut Popup,
        depth: usize,
        i: usize,
        how: Activated,
    ) -> Outcome<K, G> {
        let rows = open[depth];
        if !nav::pickable(rows, i) {
            return Outcome::taken();
        }
        let key = rows.key(i);
        let kind = rows.kind(i);
        let closes = match rows.close_on_select(i) {
            CloseOnSelect::ByKind => kind == ItemKind::Action,
            CloseOnSelect::Close => true,
            CloseOnSelect::KeepOpen => false,
        };
        let Some(state) = self.tree(popup).level_mut(depth) else {
            return Outcome::passed();
        };
        let moved = state
            .cursor()
            .and_then(|cursor| cursor.index_in(rows, Policy::MENU.disabled))
            != Some(i);
        let (invocation, checks_changed) = match kind {
            ItemKind::Submenu => {
                let Some(child) = rows.submenu(i) else {
                    return Outcome::taken();
                };
                state.open_child(Cursor::from_trusted_index(rows, i));
                let effects = match how {
                    Activated::Key => {
                        self.focus_first_enabled_row_or_surface(child, popup, depth + 1, key)
                    }
                    Activated::Press if moved => vec![Effect::Focus {
                        target: Target::Item(key),
                        visible: false,
                    }],
                    Activated::Press => Vec::new(),
                };
                return Outcome {
                    effects,
                    ..Outcome::taken()
                };
            }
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
            ..Outcome::taken()
        };
        if closes {
            out.popup = self.close(popup, CloseReason::Selection).popup;
        } else if moved {
            out.effects = self.move_to(rows, popup, depth, Some(i), false);
        }
        out
    }

    fn focus_first_enabled_row_or_surface<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        depth: usize,
        trigger: K,
    ) -> Vec<Effect<Target<K>>> {
        let first = (0..rows.len()).find(|&i| nav::pickable(rows, i));
        if first.is_some() {
            return self.move_to(rows, popup, depth, first, true);
        }
        if let Some(state) = self.tree(popup).level_mut(depth) {
            state.highlight = Highlight::NoRowYet;
        }
        vec![Effect::Focus {
            target: Target::Submenu(trigger),
            visible: true,
        }]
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

    fn laid_out_mut(&mut self, popup: &Popup) -> &mut LaidOut<K> {
        self.laid_out.entry(popup.session().popup()).or_default()
    }

    fn tree_of(&self, popup: &Popup) -> Option<&Tree<K>> {
        self.open.get(popup.session()).filter(|_| popup.is_open())
    }

    fn tree(&mut self, popup: &Popup) -> &mut Tree<K> {
        self.open.get_or_insert_with(popup.session(), Tree::default)
    }

    fn depth_of(&self, popup: &Popup, level: &Level<K>) -> Option<usize> {
        match level {
            Level::Root => Some(0),
            Level::Sub(trigger) => self.tree_of(popup)?.submenu_depth(trigger),
        }
    }

    fn prune_stale_levels<'a, C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &'a C,
        popup: &Popup,
    ) -> Vec<&'a C> {
        let mut open = Vec::new();
        if popup.is_open() {
            prune_stale_below(&mut self.tree(popup).root, rows, &mut open);
        }
        open
    }

    fn move_to<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        depth: usize,
        to: Option<usize>,
        visible: bool,
    ) -> Vec<Effect<Target<K>>> {
        let Some((at, state)) = to.zip(self.tree(popup).level_mut(depth)) else {
            return Vec::new();
        };
        let cursor = Cursor::from_trusted_index(rows, at);
        let target = Target::Item(cursor.key().clone());
        state.highlight(cursor);
        vec![
            Effect::Focus {
                target: target.clone(),
                visible,
            },
            Effect::Reveal { target },
        ]
    }
}

fn prune_stale_below<'a, C: MenuCollection + ?Sized>(
    state: &mut LevelState<C::Key>,
    rows: &'a C,
    open: &mut Vec<&'a C>,
) {
    open.push(rows);
    let child = state
        .opened()
        .map(|opened| child_rows(rows, opened.cursor.key()));
    match (child, &mut state.highlight) {
        (Some(Some(child)), Highlight::Open(opened)) => {
            prune_stale_below(&mut opened.child, child, open)
        }
        (Some(None), _) => state.close_child(),
        _ => {}
    }
}

fn hover_row<C: MenuCollection + ?Sized>(
    level: &mut LevelState<C::Key>,
    rows: &C,
    i: usize,
    arrived: bool,
    opens_at: f64,
) -> Option<Effect<Target<C::Key>>> {
    let key = rows.key(i);
    let guarded =
        |opened: &Opened<C::Key>| opened.crossing.is_some() && *opened.cursor.key() != key;
    if level.opened().is_some_and(guarded) {
        return None;
    }
    let highlighted = level
        .cursor()
        .and_then(|cursor| cursor.index_in(rows, Policy::MENU.disabled))
        == Some(i);
    level.highlight(Cursor::from_trusted_index(rows, i));
    if opens_submenu(rows, i) {
        level.restart_open_delay(opens_at);
    }
    (arrived || !highlighted).then_some(Effect::Focus {
        target: Target::Item(key),
        visible: false,
    })
}

fn opens_submenu<C: MenuCollection + ?Sized>(rows: &C, i: usize) -> bool {
    nav::pickable(rows, i) && rows.kind(i) == ItemKind::Submenu && rows.submenu(i).is_some()
}

fn child_rows<'a, C: MenuCollection + ?Sized>(rows: &'a C, trigger: &C::Key) -> Option<&'a C> {
    let i = rows.index_of(trigger)?;
    (nav::takes(Policy::MENU.disabled, rows, i) && rows.kind(i) == ItemKind::Submenu)
        .then(|| rows.submenu(i))
        .flatten()
}

fn find_in_open_levels<C: MenuCollection + ?Sized>(
    open: &[&C],
    key: &C::Key,
) -> Option<(usize, usize)> {
    open.iter()
        .enumerate()
        .find_map(|(depth, rows)| Some((depth, rows.index_of(key)?)))
}

fn find_in_whole_tree<'a, C: MenuCollection + ?Sized>(
    rows: &'a C,
    key: &C::Key,
) -> Option<(&'a C, usize)> {
    if let Some(i) = rows.index_of(key) {
        return Some((rows, i));
    }
    (0..rows.len())
        .filter(|i| rows.kind(*i) == ItemKind::Submenu)
        .filter_map(|i| rows.submenu(i))
        .find_map(|submenu| find_in_whole_tree(submenu, key))
}

fn navigation<K>(key: KeyName<'_>, page: NonZeroUsize) -> Option<Navigation<K>> {
    let page = |direction| Navigation::Page {
        direction,
        stride: page,
    };
    Some(match key {
        KeyName::Up => Navigation::Previous,
        KeyName::Down => Navigation::Next,
        KeyName::Home => Navigation::First,
        KeyName::End => Navigation::Last,
        KeyName::PageUp => page(Direction::Backward),
        KeyName::PageDown => page(Direction::Forward),
        _ => return None,
    })
}
