//! Menubar: a row of menus' items with one Tab stop, as a desktop app's menu bar works.
//!
//! A port of `menubar.ts` in vercel-labs/ui, which follows the WAI-ARIA APG menubar pattern, and
//! of the menu it opens. The bar's rows are a [`MenuCollection`]: each row is a bar item, an
//! [`ItemKind::Submenu`] row whose [`MenuCollection::submenu`] rows are its menu. The whole bar
//! is one menu tree whose root level is the bar, so keys are unique across the bar and every
//! menu in it, and one [`Menu`] holds the checked state of all of them. The open menu is one
//! popup of the window's [`Overlays`](crate::overlay::Overlays), the bar's, and its submenus
//! are levels of that popup's session, as in a [`Menu`].
//!
//! What it keeps from the source:
//!
//! - One Tab stop. Tab lands on the first enabled item, then on the item used last. A disabled
//!   item takes focus, reads as disabled and opens nothing. In a disabled bar every item reads
//!   as disabled, the first takes the Tab stop, and nothing opens.
//! - The arrows along the bar move focus between items, Left and Right swapped right to left in
//!   a horizontal bar, and Up and Down in a vertical one. Home and End go to the first and last
//!   item. The arrows wrap unless the bar clamps ([`Menubar::with_edge`]). Typed text moves to
//!   the next item whose label starts with it, by the typeahead rules every list in this crate
//!   shares.
//! - On an enabled item, Enter, Space and Down open its menu on the first item and Up on the
//!   last. In a vertical bar, Enter, Space and the arrow toward the menu (Right, or Left right to
//!   left) open it on the first item, and Up and Down move along the bar.
//! - In an open menu every key of a [`Menu`] works, submenus to any depth included. In a
//!   horizontal bar, the arrow back toward the bar in the menu's own level, and the arrow away
//!   from it on an item that opens no submenu at any level, close the menu and open the
//!   previous or next item's menu on its first item. An item with no menu to open, such as a
//!   disabled one, takes focus instead. In a vertical bar the arrow back toward the bar closes
//!   the menu, as Escape does, and the arrow away from it does nothing more than in a menu.
//! - An arrow or typed text that moves along the bar from an item whose menu is open opens the
//!   next item's menu.
//! - Escape closes the open menu and focus goes back to its item. Tab and Shift+Tab close it
//!   and move on past the bar. Activating an action closes it and focus goes back to its item.
//! - A press on an item opens its menu as the pointer's button goes down, with focus on the
//!   menu itself. Held down at least 0.2 s and released over an enabled item of the menu that
//!   opens no submenu, it activates that item, as a native menu does. A press on the item whose
//!   menu is open closes it, unless the pointer opened it by moving onto the item: then the
//!   menu stays open and focus goes back into it. Assistive technology's click opens the menu
//!   on its first item, as Enter does, or closes it when it is open. A disabled first item
//!   takes that focus, as in vercel.
//! - While a menu is open, the pointer moving onto another enabled item opens that item's menu
//!   at once, with focus on the menu itself. Moving onto a disabled item closes the menu and
//!   focuses the item, and the bar then stays in menu mode while that item keeps focus, so the
//!   next enabled item the pointer moves onto opens its menu. Escape on the item and focus
//!   leaving it end menu mode. With no menu open and no menu mode, the pointer opens nothing.
//! - A pointer that leaves the open menu's item and heads for the menu crosses other items
//!   without switching to them ([`crate::safe_area`], down to a horizontal bar's menu and
//!   sideways to a vertical bar's). Resting on one gives the crossing up and switches to it.
//!
//! Where it differs from the source:
//!
//! - Typed text on the bar follows the typeahead rules every list in this crate shares, which
//!   differ from vercel's: an accent counts, so `e` doesn't find `Édit`; a repeated letter
//!   cycles through the items it starts, even when a label starts with the repeat (`ll` and
//!   `Llama`); and Home, End and the arrows end a pending search.
//! - A held press released outside the bar and its menus leaves the menu open, where vercel
//!   closes it.
//! - Vercel's menubar has no mnemonics, so neither has this. Vercel's `shortcut` on a menu's
//!   trigger, a key that opens the menu from anywhere, is a feature of its menu, which the
//!   [`Menu`] here doesn't port, so the bar doesn't have it either.
//! - The bar's rows are one collection. Vercel composes a bar of separate menus, each with its
//!   own options. So a menu here can't set its own `loop`, `modal` or close delay, and the
//!   [`MenuTiming`] is one for the bar and all its menus.
//! - The menu machine's own rules hold where they differ from vercel's menu: the arrow toward
//!   a disabled submenu item's submenu stops on it, where vercel moves to the next bar item,
//!   and Escape with a submenu the pointer opened closes the whole menu.
//! - It has no `modal` option. The host makes the page inert to the pointer while a menu is
//!   open, and an outside press closes the menu and reaches nothing, as vercel's default
//!   `"pointer"` does.
//! - A key with Shift, the primary modifier, Alt or the secondary modifier opens nothing.
//!   Vercel opens on Shift with Down.
//! - A held arrow on an item opens no menu, as on a [`Menu`]'s trigger. It still moves along
//!   the bar.
//! - The keys that open a menu are consumed on a disabled item, where vercel lets them go on to
//!   the button, which then does nothing.
//! - It can't tell a touch from a mouse. Vercel ignores a touch's hover.
//! - It has no controller. The host focuses the item [`Menubar::stop`] names, and closes the
//!   menu with [`Input::Close`].
//!
//! Every method takes the rows as they are now. An open menu whose item left the rows, or no
//! longer opens a menu, closes at the next call that changes state.

use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::geometry::{Point, Rect};
use crate::menu::{
    Input as MenuInput, Invocation, ItemKind, Level, MenuTiming, OpenLevel, Outcome as MenuOutcome,
    PointerInput, Target,
};
use crate::nav::{self, Disabled, Policy};
use crate::popup::{
    self, Change, CloseReason, InitialFocus, Opener, OpeningKey, Popup, PopupPolicy, Scoped,
};
use crate::safe_area::{SafeArea, Verdict};
use crate::typeahead::{Typeahead, find};
use crate::{
    Direction, Edge, Effect, KeyName, KeyPress, LayoutDirection, Menu, MenuCollection, Mods,
    Orientation, Step,
};

/// What the app or the host's layout does to the bar, for [`Menubar::apply`]. Keys go to
/// [`Menubar::on_bar_key`] and [`Menubar::on_menu_key`], a press on an item to
/// [`Menubar::press`], and the pointer to [`Menubar::pointer`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Input<K> {
    /// Open the menu of the bar item holding `item`, closing another that is open. A press
    /// focuses the menu itself, Up the last item, and any other opener the first. An item that
    /// is disabled or opens no menu opens nothing.
    Open {
        /// The bar item's key.
        item: K,
        /// What opens it.
        by: Opener,
    },
    /// Open as [`Input::Open`] does, noting the element that held focus as the app asked, by
    /// the host's own name for it. Closing the menu gives focus back to that element where it
    /// would give it to the item ([`Outcome::opened_from`]).
    OpenFrom {
        /// The bar item's key.
        item: K,
        /// What opens it.
        by: Opener,
        /// The element that held focus.
        element: String,
    },
    /// Close the open menu, its submenus with it.
    Close(CloseReason),
    /// The user pressed the menu item holding this key, at any open level. A bar item's key
    /// does nothing here: a press on a bar item is [`Menubar::press`].
    Activate(K),
    /// The app sets a checkbox item's state. Invokes nothing.
    SetChecked {
        /// The item's key, in any menu of the bar.
        key: K,
        /// Whether it is checked now.
        checked: bool,
    },
    /// The app checks a radio item, in the group its row names now. Invokes nothing.
    SetRadio {
        /// The item's key, in any menu of the bar.
        key: K,
    },
    /// The app disables or enables the whole bar. Disabling closes the open menu.
    SetDisabled(bool),
    /// The host laid `level`'s surface out at `rect`, in window points: `Level::Sub(item)` is
    /// the menu of the bar item holding `item`. The rect stands until the next report.
    LaidOut {
        /// The level whose surface it is.
        level: Level<K>,
        /// The surface's bounds.
        rect: Rect,
    },
}

/// How a press reached a bar item, for [`Menubar::press`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Press {
    /// The pointer's button went down on the item, reported as it goes down rather than on
    /// release.
    Pointer {
        /// When, on the clock the bar's inputs come on.
        now: f64,
    },
    /// A press with no pointer: assistive technology's click or expand.
    Assistive,
}

/// What one input did to the bar. Carry out `effects`, then the popup's return plan on
/// `trigger`, then hand `invocation` to the app.
#[must_use = "carry out the effects and the popup's return plan, and deliver the invocation"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K, G> {
    /// The input was the bar's: consume the event that carried it. A pointer move, a leave and
    /// a tick carry none.
    pub consume: bool,
    /// `false` promises that nothing the view shows changed, so the host can skip drawing.
    pub changed: bool,
    /// The checked state changed: a checkbox flipped, a radio group's checked item moved, or a
    /// `Set…` input changed one.
    pub checks_changed: bool,
    /// The item the user activated, for the app to act on.
    pub invocation: Option<Invocation<K, G>>,
    /// The popup opened or closed. An open's focus is already in `effects`. A close's return
    /// plan is the host's, from [`PopupPolicy::return_plan`], and it focuses `trigger`.
    pub popup: Option<Change>,
    /// The bar item whose menu `popup` closed, where a close's return plan sends focus. `None`
    /// when nothing closed.
    pub trigger: Option<K>,
    /// The element [`Input::OpenFrom`] named for the menu `popup` closed. The return plan sends
    /// focus there instead of to `trigger` while it can take focus, but for Tab, which moves on
    /// from `trigger`. The bar keeps no track of the host's elements: one that left, a row of a
    /// menu that closed since included, is the host's to skip.
    pub opened_from: Option<String>,
    /// Where real focus goes and what scrolls into view. [`Target::Item`] names a bar item or a
    /// menu item, and [`Target::Submenu`] the menu of the item holding its key.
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
            trigger: None,
            opened_from: None,
            effects: Vec::new(),
        }
    }

    fn from_menu(out: MenuOutcome<K, G>, open: Option<K>) -> Self {
        let closed = matches!(out.popup, Some(Change::Closed { .. }));
        Outcome {
            consume: out.consume,
            changed: out.changed,
            checks_changed: out.checks_changed,
            invocation: out.invocation,
            popup: out.popup,
            trigger: open.filter(|_| closed),
            opened_from: None,
            effects: out.effects,
        }
    }

    fn then(mut self, next: Self) -> Self {
        self.consume |= next.consume;
        self.changed |= next.changed;
        self.checks_changed |= next.checks_changed;
        self.invocation = self.invocation.or(next.invocation);
        self.popup = self.popup.or(next.popup);
        self.trigger = self.trigger.or(next.trigger);
        self.opened_from = self.opened_from.or(next.opened_from);
        self.effects.extend(next.effects);
        self
    }
}

#[derive(Clone, Debug, Default)]
struct PerOpen {
    crossing: Option<SafeArea>,
    opened_by_hover: bool,
    pressed: Option<Pressed>,
}

#[derive(Clone, Copy, Debug)]
struct Pressed {
    since: f64,
    /// The pointer left the items of the bar and its menus since it was last over one.
    lost: bool,
}

/// Vercel's hold: a press released sooner is a click, which activates nothing in the menu.
const HOLD: f64 = 0.2;

/// The bar's behavior state: the item used last, the open menu's tree and checked state, and
/// what the pointer is doing. It stores keys, never rows: every method takes the rows as they
/// are now.
#[derive(Clone, Debug)]
pub struct Menubar<K, G> {
    menu: Menu<K, G>,
    last: Option<K>,
    orientation: Orientation,
    edge: Edge,
    rest: f64,
    disabled: bool,
    typeahead: Typeahead,
    per_open: Scoped<PerOpen>,
    opened_from: Option<String>,
    pointer_on: Option<(K, Point)>,
    held: Option<K>,
}

impl<K, G> Default for Menubar<K, G>
where
    K: Clone + Eq + Hash + Debug,
    G: Clone + Eq + Hash + Debug,
{
    fn default() -> Self {
        Menubar::new()
    }
}

impl<K, G> Menubar<K, G>
where
    K: Clone + Eq + Hash + Debug,
    G: Clone + Eq + Hash + Debug,
{
    /// A horizontal, wrapping, enabled bar with nothing checked, on the default menu timings.
    pub fn new() -> Self {
        Menubar::with_timing(MenuTiming::default())
    }

    /// [`Menubar::new`] on these timings: a submenu item's open delay, and how long a crossing
    /// toward a menu or a submenu may rest.
    pub fn with_timing(timing: MenuTiming) -> Self {
        Menubar {
            menu: Menu::with_timing(timing),
            last: None,
            orientation: Orientation::Horizontal,
            edge: Edge::Wrap,
            rest: timing.rest,
            disabled: false,
            typeahead: Typeahead::default(),
            per_open: Scoped::default(),
            opened_from: None,
            pointer_on: None,
            held: None,
        }
    }

    /// The axis the items run along, which picks the arrows that move along the bar: Left and
    /// Right for [`Orientation::Horizontal`], the default, and Up and Down for
    /// [`Orientation::Vertical`], whose menus open beside their items.
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// `Edge::Clamp` stops the arrows at the first and last item, on the bar and between open
    /// menus; Home and End still jump. Vercel's `loop: false`.
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// The policy the bar's [`Popup`] opens under: a menu's.
    pub fn policy() -> PopupPolicy {
        Menu::<K, G>::policy()
    }

    /// The axis the items run along ([`Menubar::with_orientation`]).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Whether the app disabled the whole bar ([`Input::SetDisabled`]).
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The menu machine, for the checked state: [`Menu::checked`] with a level's rows, and
    /// [`Menu::radio`] with the bar's rows.
    pub fn menu(&self) -> &Menu<K, G> {
        &self.menu
    }

    /// Whether bar item `index` reads as disabled: it is, or the whole bar is. It still takes
    /// focus.
    pub fn item_disabled<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> bool {
        self.disabled || rows.disabled(index)
    }

    /// Whether row `index` of the bar is an item, which takes focus. A group header or a
    /// separator is not.
    pub fn is_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> bool {
        nav::takes(Disabled::Focus, rows, index)
    }

    /// Whether bar row `index` is an item with a menu: a submenu row with rows of its own. Its
    /// menu opens nothing while the item or the bar is disabled.
    pub fn has_menu<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> bool {
        rows.kind(index) == ItemKind::Submenu && rows.submenu(index).is_some()
    }

    /// The item that holds the bar's one Tab stop: the item used last while it is listed and an
    /// item, else the first enabled item, else the first item. In a disabled bar, the item used
    /// last, else the first. `None` when the bar has no item. O(rows).
    pub fn stop<C: MenuCollection<Key = K, Group = G> + ?Sized>(&self, rows: &C) -> Option<usize> {
        let item = |i: &usize| self.is_item(rows, *i);
        let last = self.last.as_ref().and_then(|key| rows.index_of(key));
        let claims = |i: &usize| item(i) && (self.disabled || !rows.disabled(*i));
        last.filter(item)
            .or_else(|| (0..rows.len()).find(claims))
            .or_else(|| (0..rows.len()).find(item))
    }

    /// The bar item whose menu is open. O(depth of the open menus).
    pub fn open_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<usize> {
        let bar = self.menu.levels(rows, popup).into_iter().next()?;
        bar.active.filter(|_| bar.expanded)
    }

    /// The open menu and its open submenus, the menu first, each with its rows and its
    /// highlight. Empty while no menu is open. The menu's level is `Level::Sub` of its bar
    /// item. O(depth of the open menus).
    pub fn levels<'a, C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &'a C,
        popup: &Popup,
    ) -> Vec<OpenLevel<'a, C>> {
        let mut levels = self.menu.levels(rows, popup);
        match levels.first().is_some_and(|bar| bar.expanded) {
            true => levels.split_off(1),
            false => Vec::new(),
        }
    }

    /// Whether a [`Press::Pointer`] that opened the open menu awaits its release
    /// ([`Menubar::release`]), so a host that hears every move with no button held reports
    /// only those that can be one.
    pub fn awaits_release(&self, popup: &Popup) -> bool {
        popup.is_open()
            && (self.per_open.get(popup.session())).is_some_and(|this| this.pressed.is_some())
    }

    /// The bar's next timer, on the clock its inputs come on: a crossing's rest, or a timer of
    /// the open menu. The host wakes then and calls [`Menubar::tick`].
    pub fn next_wake(&self, popup: &Popup) -> Option<f64> {
        let crossing = self
            .per_open
            .get(popup.session())
            .filter(|_| popup.is_open())
            .and_then(|this| this.crossing)
            .and_then(SafeArea::rests_at);
        [crossing, self.menu.next_wake(popup)]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)
    }

    /// Focus landed on the bar item holding `key`, by any means. It holds the Tab stop from now
    /// on. A key that names no item is ignored. O(rows).
    pub fn focused<C: MenuCollection<Key = K, Group = G> + ?Sized>(&mut self, rows: &C, key: &K) {
        if rows.index_of(key).is_some_and(|i| self.is_item(rows, i)) {
            self.last = Some(key.clone());
        }
    }

    /// Focus left the bar item holding `key`. When the pointer had moved onto that disabled item
    /// while a menu was open, menu mode ends.
    pub fn blurred(&mut self, key: &K) {
        if self.held.as_ref() == Some(key) {
            self.held = None;
        }
    }

    /// One input from the app or the host's layout. See [`Input`]. O(rows of the bar and the
    /// open levels).
    pub fn apply<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: Input<K>,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let out = match input {
            Input::Open { item, by } => self.open_for_the_app(rows, popup, &item, by),
            Input::OpenFrom { item, by, element } => {
                let out = self.open_for_the_app(rows, popup, &item, by);
                if self.open_key(rows, popup).as_ref() == Some(&item) {
                    self.opened_from = Some(element);
                }
                out
            }
            Input::Close(reason) => self.close(rows, popup, reason),
            Input::Activate(key) if rows.index_of(&key).is_some() => Outcome::passed(),
            Input::Activate(key) => self.delegate(rows, popup, MenuInput::Activate(key)),
            Input::SetChecked { key, checked } => {
                self.delegate(rows, popup, MenuInput::SetChecked { key, checked })
            }
            Input::SetRadio { key } => self.delegate(rows, popup, MenuInput::SetRadio { key }),
            Input::SetDisabled(disabled) => {
                self.disabled = disabled;
                self.held = None;
                let closed = match disabled {
                    true => self.close(rows, popup, CloseReason::Disabled),
                    false => Outcome::passed(),
                };
                Outcome {
                    consume: true,
                    changed: true,
                    ..closed
                }
            }
            Input::LaidOut { level, rect } => {
                self.delegate(rows, popup, MenuInput::LaidOut { level, rect })
            }
        };
        self.finish(gone.then(out))
    }

    /// A key on the focused bar item holding `on`, in a window laid out in `dir`.
    ///
    /// - An arrow along the bar, Home or End moves focus along it, by the bar's edge, and
    ///   typed text to the next item whose label starts with it. From an item whose menu is open
    ///   the item it lands on opens its menu on the first item, or takes focus when it opens
    ///   none. A move that stays put is consumed with no effect.
    /// - On an enabled item of an enabled bar: Enter, Space and Down open its menu on the first
    ///   item and Up on the last, or in a vertical bar Enter, Space and the arrow toward the
    ///   menu on the first item. A held key opens nothing. On a disabled item, any item of a
    ///   disabled bar and an item with no menu, those keys do nothing and are consumed, so a
    ///   host's default button never sees the Enter.
    /// - Tab while a menu is open closes it and moves on.
    /// - Escape ends the menu mode a pointer left on a disabled item, and passes.
    /// - Anything else passes, a key with a modifier and typed text that matches no item
    ///   among them.
    ///
    /// O(rows of the bar and the open levels).
    pub fn on_bar_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let out = gone.then(self.bar_key(rows, popup, on, press, dir));
        self.finish(out)
    }

    /// A key heard in the open menu's `level`, the menu (`Level::Sub` of its bar item) or one
    /// of its submenus, in a window laid out in `dir`. Every key works as in a [`Menu`]
    /// ([`Menu::on_popup_key`]), but for these:
    ///
    /// | Key | Horizontal bar | Vertical bar |
    /// |---|---|---|
    /// | Escape in the menu's own level | closes the menu | same |
    /// | The arrow back toward the bar (Left, Right right to left) in the menu's own level | opens the previous item's menu | closes the menu |
    /// | The arrow away from the bar on an item that opens no submenu, at any level | opens the next item's menu | does what it does in a menu |
    ///
    /// Moving to an item with no menu to open focuses it and closes the menu. A move that stays
    /// put at a clamped edge is consumed. A key for a level that isn't open passes.
    /// O(rows of the bar and the open levels).
    pub fn on_menu_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        level: &Level<K>,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
        dir: LayoutDirection,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let out = gone.then(self.menu_key(rows, popup, level, press, page, dir));
        self.finish(out)
    }

    /// Real focus is on the item of `level` holding `key`, or on `level`'s own surface for
    /// `None`. Call it before each key in the open menu ([`Menu::observe_focus`]).
    pub fn observe_focus<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        level: &Level<K>,
        key: Option<&K>,
    ) {
        if *level != Level::Root {
            self.menu.observe_focus(rows, popup, level, key);
        }
    }

    /// A press on the bar item holding `item`, closing another menu that is open.
    ///
    /// - [`Press::Pointer`] opens the item's menu with focus on the menu itself. On the item
    ///   whose menu is open, the menu closes, unless the pointer opened it by moving onto the
    ///   item: then it stays open and focus goes back into it.
    /// - [`Press::Assistive`] opens the menu on its first item, as Enter does, a disabled one
    ///   included, or closes it when it is open.
    ///
    /// A disabled item, or any item of a disabled bar, takes nothing. O(rows of the bar and the
    /// open levels).
    pub fn press<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        item: &K,
        how: Press,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let Some(i) = rows.index_of(item).filter(|&i| self.can_open_menu(rows, i)) else {
            return gone;
        };
        let open_here = self.open_item(rows, popup) == Some(i);
        let out = match how {
            Press::Assistive if open_here => self.close(rows, popup, CloseReason::TriggerPress),
            Press::Assistive => {
                let by = Opener::Keyboard(OpeningKey::Enter);
                self.open_menu(rows, popup, i, by, InitialFocus::First)
            }
            Press::Pointer { now } if !open_here => {
                let out = self.open_menu(rows, popup, i, Opener::Press, InitialFocus::Surface);
                let pressed = Pressed {
                    since: now,
                    lost: false,
                };
                self.per_open(popup).pressed = Some(pressed);
                out
            }
            Press::Pointer { .. } => self.press_the_open_item(rows, popup, item),
        };
        self.finish(gone.then(out))
    }

    /// The pointer's button came up at `now` over `over`, the item of an open menu under the
    /// release point as the host finds it there, or `None` over no item. After a
    /// [`Press::Pointer`] that opened a menu, a release at least 0.2 s later over an enabled
    /// item of the menu that opens no submenu activates the item, as [`Input::Activate`] does.
    /// The first release after a press ends that press.
    ///
    /// It activates nothing after [`Menubar::pointer`] reported the pointer leaving the items of
    /// the bar and its menus, until it reports the pointer over one again. A host that hears no
    /// release over the page reports the next move with no button held as the release, and a
    /// cancelled press as one where it next moves: both come after the pointer left the items.
    /// Report that move here, not to [`Menubar::pointer`]. O(rows of the bar and the open
    /// levels).
    pub fn release<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        over: Option<&K>,
        now: f64,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let held = popup.is_open()
            && (self.per_open(popup).pressed.take())
                .is_some_and(|press| !press.lost && now - press.since >= HOLD);
        if !held {
            return gone;
        }
        let Some(key) = over.cloned() else {
            return gone;
        };
        let activates = self.levels(rows, popup).iter().any(|level| {
            level.rows.index_of(&key).is_some_and(|i| {
                nav::pickable(level.rows, i) && level.rows.kind(i) != ItemKind::Submenu
            })
        });
        if !activates {
            return gone;
        }
        let out = gone.then(self.delegate(rows, popup, MenuInput::Activate(key)));
        self.finish(out)
    }

    /// What the pointer did over the bar or the open menu, at `now`. Points are window points.
    ///
    /// - **Onto a bar item.** While a menu is open, or in the menu mode a disabled item left,
    ///   an enabled item other than the open one opens its menu with focus on the menu itself,
    ///   and an item with no menu to open closes the menu and takes focus, with no ring, in
    ///   menu mode. Further moves over the same item do nothing, unless a crossing is under
    ///   way. With no menu open and no menu mode, nothing happens.
    /// - **Off the open menu's item.** A crossing toward the menu starts at the last point
    ///   reported over the item, along the axis across the bar, whether the host reports the
    ///   leave before or after the move onto the next item. It needs the menu's layout
    ///   ([`Input::LaidOut`]). While it holds, moves over other items change nothing, and each
    ///   one that holds re-arms its rest timer. One outside it, or one that backs off, ends it
    ///   and that item takes over. A point in the menu ends it.
    /// - **Over the open menu.** As [`Menu::pointer`] says.
    ///
    /// O(rows of the bar and the open levels).
    pub fn pointer<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: PointerInput<K>,
        now: f64,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let crosses_an_item = matches!(input, PointerInput::Over { .. } | PointerInput::Left(_));
        let out = match input {
            PointerInput::Over { row, at } => match rows.index_of(&row) {
                Some(i) => self.over_item(rows, popup, i, at, now),
                None => {
                    self.arrived(popup);
                    self.delegate_pointer(rows, popup, PointerInput::Over { row, at }, now)
                }
            },
            PointerInput::Left(row) if rows.index_of(&row).is_some() => {
                self.left_item(rows, popup, row, now)
            }
            PointerInput::Moved(at) => {
                if self.in_open_menu(rows, popup, at) {
                    self.arrived(popup);
                }
                self.delegate_pointer(rows, popup, PointerInput::Moved(at), now)
            }
            input => self.delegate_pointer(rows, popup, input, now),
        };
        if crosses_an_item {
            self.follow_the_press(popup);
        }
        self.finish(gone.then(out))
    }

    /// The bar's timers at `now`. A crossing that rested past its timer ends, and the bar item
    /// under the pointer takes over. Then the open menu's timers run ([`Menu::tick`]).
    /// Repeatable: a second call at the same `now` changes nothing. O(rows of the bar and the
    /// open levels).
    pub fn tick<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        now: f64,
    ) -> Outcome<K, G> {
        let gone = self.close_if_its_item_left(rows, popup);
        let rested = popup.is_open()
            && self
                .per_open
                .get(popup.session())
                .and_then(|this| this.crossing)
                .is_some_and(|crossing| crossing.expired(now));
        let mut out = Outcome::passed();
        if rested {
            self.arrived(popup);
            let under = self
                .pointer_on
                .as_ref()
                .and_then(|(key, _)| rows.index_of(key));
            if let Some(i) = under.filter(|&i| Some(i) != self.open_item(rows, popup)) {
                out = self.take_over(rows, popup, i);
            }
        }
        let open = self.open_key(rows, popup);
        let menu = self.menu.tick(rows, popup, now);
        let out = gone.then(out).then(Outcome::from_menu(menu, open));
        self.finish(out)
    }

    fn bar_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K, G> {
        let Some(at) = rows.index_of(on).filter(|&i| self.is_item(rows, i)) else {
            return Outcome::passed();
        };
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let plain = !shift && !primary && !alt && !secondary;
        let open_here = self.open_item(rows, popup) == Some(at);
        if press.key == KeyName::Escape {
            self.held = None;
            return Outcome::passed();
        }
        if press.key == KeyName::Tab && !primary && !alt && !secondary && popup.is_open() {
            let direction = match shift {
                true => Direction::Backward,
                false => Direction::Forward,
            };
            return self.close(rows, popup, CloseReason::Tab(direction));
        }
        if let Some(step) = Step::from_key(press.key, self.orientation, dir).filter(|_| plain) {
            self.typeahead.clear();
            let to = Policy::roving(self.edge).land(rows, Some(at), &step.navigation());
            return match to.filter(|&to| to != at) {
                Some(to) if open_here => self.open_or_focus(rows, popup, to),
                Some(to) => self.focus_item(rows, popup, to, true),
                None => Outcome::taken(),
            };
        }
        if let Some(text) = press.typed() {
            let query = self.typeahead.push(text, press.now);
            return match find(rows, query, Some(at), Disabled::Focus) {
                Some(to) if to == at => Outcome::taken(),
                Some(to) if open_here => self.open_or_focus(rows, popup, to),
                Some(to) => self.focus_item(rows, popup, to, true),
                None => Outcome::passed(),
            };
        }
        if !plain {
            return Outcome::passed();
        }
        let into = into_key(dir);
        let (key, focus) = match (press.key, self.orientation) {
            (KeyName::Enter, _) => (OpeningKey::Enter, InitialFocus::First),
            (KeyName::Space, _) => (OpeningKey::Space, InitialFocus::First),
            (KeyName::Down, Orientation::Horizontal) => (OpeningKey::Down, InitialFocus::First),
            (KeyName::Up, Orientation::Horizontal) => (OpeningKey::Up, InitialFocus::Last),
            (key, Orientation::Vertical) if key == into => (OpeningKey::Down, InitialFocus::First),
            _ => return Outcome::passed(),
        };
        if press.repeat || !self.can_open_menu(rows, at) {
            return Outcome::taken();
        }
        self.open_menu(rows, popup, at, Opener::Keyboard(key), focus)
    }

    fn menu_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        level: &Level<K>,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
        dir: LayoutDirection,
    ) -> Outcome<K, G> {
        let levels = self.menu.levels(rows, popup);
        let depth = levels.iter().position(|open| open.level == *level);
        let (Some(depth @ 1..), Some(open)) = (depth, self.open_item(rows, popup)) else {
            return Outcome::passed();
        };
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let plain = !shift && !primary && !alt && !secondary;
        let (into, out_of) = (into_key(dir), out_of_key(dir));
        let horizontal = self.orientation == Orientation::Horizontal;
        let escape = press.key == KeyName::Escape && !primary && !alt && !secondary;
        if depth == 1 && (escape || (plain && press.key == out_of && !horizontal)) {
            return self.close(rows, popup, CloseReason::Escape);
        }
        if depth == 1 && plain && press.key == out_of {
            return self.step_from_open(rows, popup, open, Step::Previous);
        }
        let key = rows.key(open);
        let out = self.menu.on_popup_key(rows, popup, level, press, page, dir);
        let out = Outcome::from_menu(out, Some(key));
        if !out.consume && plain && press.key == into && horizontal {
            return self.step_from_open(rows, popup, open, Step::Next);
        }
        out
    }

    fn step_from_open<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        open: usize,
        step: Step,
    ) -> Outcome<K, G> {
        let to = Policy::roving(self.edge).land(rows, Some(open), &step.navigation());
        match to.filter(|&to| to != open) {
            Some(to) => self.open_or_focus(rows, popup, to),
            None => Outcome::taken(),
        }
    }

    fn open_or_focus<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        to: usize,
    ) -> Outcome<K, G> {
        match self.can_open_menu(rows, to) {
            true => {
                let by = Opener::Keyboard(OpeningKey::Down);
                self.open_menu(rows, popup, to, by, InitialFocus::First)
            }
            false => self.focus_item(rows, popup, to, true),
        }
    }

    fn focus_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        to: usize,
        ring: bool,
    ) -> Outcome<K, G> {
        let trigger = self.open_key(rows, popup);
        let closed = popup.apply(popup::Input::Close(CloseReason::Takeover));
        let key = rows.key(to);
        self.last = Some(key.clone());
        let target = Target::Item(key);
        Outcome {
            popup: closed,
            trigger: trigger.filter(|_| closed.is_some()),
            effects: vec![
                Effect::Focus {
                    target: target.clone(),
                    visible: ring,
                },
                Effect::Reveal { target },
            ],
            ..Outcome::taken()
        }
    }

    fn open_menu<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        i: usize,
        by: Opener,
        focus: InitialFocus,
    ) -> Outcome<K, G> {
        if !self.can_open_menu(rows, i) {
            return Outcome::passed();
        }
        if popup.is_open() && self.open_item(rows, popup) != Some(i) {
            let _ = popup.apply(popup::Input::Close(CloseReason::Takeover));
        }
        let change = popup.apply(popup::Input::Open(by));
        let visible = match change {
            Some(Change::Opened { visible, .. }) => visible,
            _ => matches!(by, Opener::Keyboard(_)),
        };
        let key = rows.key(i);
        self.held = None;
        self.typeahead.clear();
        self.last = Some(key);
        self.opened_from = None;
        *self.per_open(popup) = PerOpen {
            opened_by_hover: by == Opener::Hover,
            ..PerOpen::default()
        };
        let effects = self.menu.open_child_of_root(rows, popup, i, focus, visible);
        Outcome {
            popup: change,
            effects,
            ..Outcome::taken()
        }
    }

    fn close<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        reason: CloseReason,
    ) -> Outcome<K, G> {
        let open = self.open_key(rows, popup);
        let out = self.menu.apply(rows, popup, MenuInput::Close(reason));
        Outcome::from_menu(out, open)
    }

    fn delegate<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: MenuInput<K>,
    ) -> Outcome<K, G> {
        let open = self.open_key(rows, popup);
        let out = self.menu.apply(rows, popup, input);
        Outcome::from_menu(out, open)
    }

    fn delegate_pointer<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: PointerInput<K>,
        now: f64,
    ) -> Outcome<K, G> {
        if self.open_item(rows, popup).is_none() {
            return Outcome::passed();
        }
        let open = self.open_key(rows, popup);
        let out = self.menu.pointer(rows, popup, input, now);
        Outcome::from_menu(out, open)
    }

    fn over_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        i: usize,
        at: Point,
        now: f64,
    ) -> Outcome<K, G> {
        let key = rows.key(i);
        let came_from = self.pointer_on.replace((key.clone(), at));
        let entered = came_from.as_ref().is_none_or(|(from, _)| *from != key);
        let open = self.open_item(rows, popup);
        let held = self.held.as_ref().and_then(|held| rows.index_of(held));
        if (open.is_none() && held.is_none()) || open == Some(i) || held == Some(i) {
            return Outcome::passed();
        }
        if let (Some(open), Some((from, apex))) = (open, came_from)
            && from == rows.key(open)
        {
            self.start_crossing(popup, from, apex, now);
        }
        let menu = open.and_then(|open| self.menu.laid_out(popup, &Level::Sub(rows.key(open))));
        let rest = self.rest;
        let this = self.per_open(popup);
        match (&mut this.crossing, menu) {
            (Some(crossing), Some(menu)) => {
                if crossing.track(at, menu, now, rest) == Verdict::Holds {
                    return Outcome::passed();
                }
                this.crossing = None;
            }
            (Some(_), None) => this.crossing = None,
            (None, _) if !entered => return Outcome::passed(),
            (None, _) => {}
        }
        self.take_over(rows, popup, i)
    }

    fn take_over<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        i: usize,
    ) -> Outcome<K, G> {
        if self.can_open_menu(rows, i) {
            return self.open_menu(rows, popup, i, Opener::Hover, InitialFocus::Surface);
        }
        let out = self.focus_item(rows, popup, i, false);
        if !popup.is_open() {
            self.held = Some(rows.key(i));
        }
        out
    }

    fn left_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        row: K,
        now: f64,
    ) -> Outcome<K, G> {
        let Some((_, apex)) = self.pointer_on.take_if(|(on, _)| *on == row) else {
            return Outcome::passed();
        };
        if self.open_key(rows, popup).as_ref() == Some(&row) {
            self.start_crossing(popup, row, apex, now);
        }
        Outcome::passed()
    }

    fn start_crossing(&mut self, popup: &Popup, item: K, apex: Point, now: f64) {
        let Some(menu) = self.menu.laid_out(popup, &Level::Sub(item)) else {
            return;
        };
        let along = match self.orientation {
            Orientation::Horizontal => Orientation::Vertical,
            Orientation::Vertical => Orientation::Horizontal,
        };
        let rest = self.rest;
        let this = self.per_open(popup);
        if this.crossing.is_some() {
            return;
        }
        let mut crossing = SafeArea::start_along(apex, along);
        if crossing.track(apex, menu, now, rest) == Verdict::Holds {
            this.crossing = Some(crossing);
        }
    }

    fn follow_the_press(&mut self, popup: &Popup) {
        let pressed = popup.is_open()
            && (self.per_open.get(popup.session())).is_some_and(|this| this.pressed.is_some());
        if !pressed {
            return;
        }
        let lost = self.pointer_on.is_none() && !self.menu.pointer_over_a_row(popup);
        if let Some(pressed) = &mut self.per_open(popup).pressed {
            pressed.lost = lost;
        }
    }

    fn arrived(&mut self, popup: &Popup) {
        if popup.is_open() {
            self.per_open(popup).crossing = None;
        }
    }

    fn in_open_menu<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
        at: Point,
    ) -> bool {
        let open = self.open_key(rows, popup);
        open.and_then(|key| self.menu.laid_out(popup, &Level::Sub(key)))
            .is_some_and(|menu| menu.contains(at))
    }

    fn can_open_menu<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        i: usize,
    ) -> bool {
        !self.disabled && nav::pickable(rows, i) && self.has_menu(rows, i)
    }

    fn per_open(&mut self, popup: &Popup) -> &mut PerOpen {
        self.per_open
            .get_or_insert_with(popup.session(), PerOpen::default)
    }

    fn finish(&mut self, mut out: Outcome<K, G>) -> Outcome<K, G> {
        if matches!(out.popup, Some(Change::Closed { .. })) {
            out.opened_from = self.opened_from.take();
        }
        out
    }

    fn open_for_the_app<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        item: &K,
        by: Opener,
    ) -> Outcome<K, G> {
        match rows.index_of(item) {
            Some(i) => self.open_menu(rows, popup, i, by, Self::policy().initial_focus(by)),
            None => Outcome::passed(),
        }
    }

    fn press_the_open_item<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        item: &K,
    ) -> Outcome<K, G> {
        if !std::mem::take(&mut self.per_open(popup).opened_by_hover) {
            return self.close(rows, popup, CloseReason::TriggerPress);
        }
        let menu = self.levels(rows, popup).into_iter().next();
        let target = match menu.and_then(|menu| Some(menu.rows.key(menu.active?))) {
            Some(key) => Target::Item(key),
            None => Target::Submenu(item.clone()),
        };
        Outcome {
            effects: vec![Effect::Focus {
                target,
                visible: false,
            }],
            ..Outcome::taken()
        }
    }

    fn open_key<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<K> {
        self.open_item(rows, popup).map(|i| rows.key(i))
    }

    fn close_if_its_item_left<C: MenuCollection<Key = K, Group = G> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
    ) -> Outcome<K, G> {
        if !popup.is_open() || self.open_item(rows, popup).is_some() {
            return Outcome::passed();
        }
        let closed = popup.apply(popup::Input::Close(CloseReason::TriggerGone));
        Outcome {
            popup: closed,
            changed: closed.is_some(),
            ..Outcome::passed()
        }
    }
}

fn into_key(dir: LayoutDirection) -> KeyName<'static> {
    match dir {
        LayoutDirection::LeftToRight => KeyName::Right,
        LayoutDirection::RightToLeft => KeyName::Left,
    }
}

fn out_of_key(dir: LayoutDirection) -> KeyName<'static> {
    match dir {
        LayoutDirection::LeftToRight => KeyName::Left,
        LayoutDirection::RightToLeft => KeyName::Right,
    }
}
