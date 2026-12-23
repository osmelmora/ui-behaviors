use std::collections::HashMap;
use std::fmt::Display;

use rune::{Cx, El, ElementInfo, KeyEvent, Tx};
use ui_behaviors::spatial::SpatialStep;
use ui_behaviors::{Collection, Effect, Rect, RowKind, SpatialFocus as State};

use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::toolbar::focus_and_reveal;

/// Arrow keys that go to the nearest item on screen, over the rows `C` in the app's root state
/// `S`, its state a [`ui_behaviors::SpatialFocus`] the app stores. For items placed anywhere: cards
/// on a board, a ring of actions, a dashboard, rows that wrap. A cheap descriptor: build it where
/// needed, in `view` and in a handler that focuses the group.
///
/// The items are the app's own controls, such as buttons it draws and places. Pass each one
/// through [`SpatialFocus::item`], lay them out in any elements, and pass the element around
/// them all through [`SpatialFocus::group`]:
///
/// - The group is one Tab stop. Tab goes to the item focused last, else to the first enabled
///   one. An item focused by the pointer, the app or assistive technology holds the stop too.
///   While the view doesn't draw that item, as when the app filters it out or a virtual list
///   scrolls away from it, every item drawn is a Tab stop until one takes focus.
/// - An arrow goes to the nearest item in its direction, as
///   [`nearest_in_direction`](ui_behaviors::spatial::nearest_in_direction) finds it: one within
///   45 degrees of the direction first, with distance to the side counted double. Left is left in
///   either reading direction.
/// - Home and End go to the first and last item in the app's order.
/// - The item a key lands on scrolls into view, in the nearest scrolling element around it on each
///   axis. Give that element an `El::scroll_margin`, or its edge cuts the item's focus ring.
/// - An arrow, Home or End that has nowhere to go does nothing, and no other handler hears it.
/// - Every other key is the app's: Enter, Space, typed text, Page Up and Page Down, and an arrow,
///   Home or End with Alt, Control or Command, such as Alt with an arrow to nudge a card. Shift
///   with an arrow moves as the arrow alone does.
/// - A disabled item, as [`Collection::disabled`] says, takes focus and reads as disabled, as in a
///   [`Toolbar`](crate::Toolbar). A state that skips disabled items passes over it.
///
/// # Where the items are
///
/// Each key reads where Rune draws the items at that moment, through `Tx::read_elements`, so a
/// layout that wraps, scrolls or moves needs nothing from the app. `El::offset` and `El::scale`
/// count. An item in motion is where it's drawn, not where it will land.
///
/// An item scrolled out of view counts, and a key can land on it. An item that isn't mounted
/// doesn't, such as a row a virtual list hasn't built, or one Rune can't focus, such as one in a
/// hidden or inert element: no key lands on it, and Home and End go to the first and last item
/// that is there.
///
/// Rune scrolls sideways by the layout and not by `El::offset`. In an element that does, place the
/// items by layout, as `El::absolute` does, or a key can land on one that stays out of view.
///
/// Leave an item the app doesn't show out of the view. One in an inert element still counts as
/// drawn for Tab, so Tab can't enter the group while that item holds the stop.
///
/// # What a screen reader hears
///
/// A `group` with the app's name, and in it each item as the app's own control, with its role, name
/// and state: "Notes, group. Call Hollis, button." The APG has no pattern for items in no rows,
/// and a `grid` or a `toolbar` would promise one. So nothing tells the reader that the arrows move
/// between the items, and the items Tab doesn't stop at are found with the reader's own keys. Say it
/// with [`El::description`] on the group, such as "Arrow keys move between notes."
///
/// Rune reads a `group` that scrolls itself as a scroll view, with the same name. Put the scrolling
/// element around the group, or inside it around the items, and the group reads as one.
///
/// # What it sets
///
/// On an item: its `key`, `focusable`, `tab_index`, `aria_disabled` (`disabled` on an item the
/// state skips) and `focus_return`, so focus stays on an item the app moves to another parent. It
/// chains onto `on_key` and `on_focus_change`. The app's key handler on an item hears every key
/// first, and the arrow moves nothing when that handler consumes it. One that opens a dialog or
/// moves focus on an arrow has to consume it, or the arrow moves focus too. The role, the name, the
/// press and the place are the app's. [`Collection::label`] isn't read. On the group it sets its
/// `key`, `role` and `label`.
///
/// Call [`El::press_on_return`] on an item Enter should press. Rune runs no press on a disabled
/// item, and Enter there goes nowhere. With no press handler on the item, Enter goes on to the
/// window's default button, as it does from any item that doesn't press on it.
///
/// Each item's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Keys must display uniquely.
///
/// A [`Tooltip`](crate::Tooltip) shows for keyboard focus on the element that has its trigger's
/// key, and an item has a key of its own. So put the item inside the trigger, as
/// `tooltip.view_without_press(s, layer, "hint", el().child(item))`. The tooltip then shows on
/// hover, and not on keyboard focus. Say what every user needs in the item's name or its
/// `El::description`.
///
/// # Controls in an item
///
/// Only a key pressed on the item itself moves focus. One pressed in a control inside the item,
/// such as a slider or a text field on a card, stays that control's. Such a control is a Tab stop of
/// its own unless the app gives it `tab_index(-1)`. A slider that is itself an item loses its arrows
/// to the group, and a text field that is itself an item keeps all its keys, so wrap either in an
/// element.
///
/// # Where this differs from vercel
///
/// - An arrow with nothing in its direction is consumed. vercel's `spatialMove` leaves it to the
///   browser, which scrolls the page, and its docs show how to keep the page still. Rune tells a
///   handler where the items are only once the handler has answered whether it took the key, and
///   Rune scrolls nothing for an arrow on a button.
/// - Only a key on the item itself moves focus. In vercel, one that a control inside the item
///   didn't prevent does too.
/// - An item that isn't mounted can't take focus, where vercel's `reveal` shows it first.
/// - There is no `rect` option and no rule of the app's own. An app with its own places or rules
///   drives [`ui_behaviors::SpatialFocus::step`] itself.
/// - Whether a disabled item takes focus is one choice for the whole group, on the state.
///
/// Rune's own `El::directional_focus` also moves by geometry. It keeps every control a Tab
/// stop, measures between edges rather than centers, and scrolls nothing into view.
///
/// # Example
///
/// ```
/// use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, el};
/// use rune_ui_behaviors::ui_behaviors::{self, Item};
/// use rune_ui_behaviors::{SpatialFocus, lens};
///
/// struct Note {
///     text: &'static str,
///     at: (f32, f32),
/// }
///
/// impl Item for Note {
///     type Key = &'static str;
///     fn key(&self) -> &'static str {
///         self.text
///     }
///     fn label(&self) -> &str {
///         self.text
///     }
/// }
///
/// struct App {
///     notes: Vec<Note>,
///     focus: ui_behaviors::SpatialFocus<&'static str>,
///     opened: Vec<&'static str>,
/// }
///
/// fn view(s: &App, cx: &mut Cx<App>) -> El {
///     let notes = SpatialFocus::new("notes", lens!(App => notes, focus));
///     let cards = s.notes.iter().map(|note| {
///         let text = note.text;
///         let card = el()
///             .absolute(note.at.0, note.at.1)
///             .size(80.0, 40.0)
///             .role("button")
///             .label(text)
///             .press_on_return()
///             .on_press(move |s: &mut App| s.opened.push(text));
///         notes.item(s, &note.text, card)
///     });
///     let board = el().size(400.0, 240.0).children(cards);
///     notes
///         .group(cx, "Notes", board)
///         .description("Arrow keys move between notes.")
/// }
///
/// let app = App {
///     notes: vec![
///         Note { text: "Call Hollis", at: (30.0, 20.0) },
///         Note { text: "Ship docs", at: (250.0, 10.0) },
///         Note { text: "Review", at: (20.0, 170.0) },
///     ],
///     focus: ui_behaviors::SpatialFocus::new(),
///     opened: Vec::new(),
/// };
/// let mut rt = Runtime::new(app, view, (400.0, 240.0), Env::default());
/// rt.frame(0.0);
/// for key in [Key::Tab, Key::Down, Key::Enter] {
///     rt.key(KeyEvent { key, mods: Mods::default() });
///     rt.frame(1.0 / 60.0);
/// }
/// assert_eq!(rt.state.opened, ["Review"]);
/// ```
pub struct SpatialFocus<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for SpatialFocus<S, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, C: Collection + ?Sized> Copy for SpatialFocus<S, C> {}

impl<S: 'static, C> SpatialFocus<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the group and prefixes its items' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, State<C::Key>>) -> Self {
        SpatialFocus {
            keys: Keys::new(scope),
            lens,
        }
    }

    /// `el`, the element around the items, as the `group` named `name`. `cx` pins `S` to the
    /// view's root state.
    pub fn group(&self, _cx: &Cx<S>, name: &str, el: El) -> El {
        el.key(self.keys.owner()).role("group").label(name)
    }

    /// `el`, the app's control for the item holding `key`, as an item of the group. The type's
    /// docs say what is set on it. An `el` whose `key` no row holds, or whose row is a group
    /// header or a separator, comes back as it was. It takes no `Cx`, so the row builder of
    /// `El::virtual_rows` can call it. Put the item inside the row it builds, since Rune gives the
    /// row a key of its own. O(n) in the rows.
    pub fn item(&self, s: &S, key: &C::Key, el: El) -> El {
        let (rows, state) = (self.lens.read)(s);
        let Some(index) =
            (rows.index_of(key)).filter(|&index| rows.row_kind(index) == RowKind::Choice)
        else {
            return el;
        };
        let id = self.keys.row(key);
        let el = el.key(id.clone());
        if !state.takes_focus(rows, index) {
            return el.disabled(true);
        }
        let (on_key, on_focus) = (*self, *self);
        let (on, focused) = (key.clone(), key.clone());
        let tab_stop = state
            .stop(rows)
            .is_none_or(|stop| stop == index || !is_laid_out(&self.keys.row(&rows.key(stop))));
        el.focusable(true)
            .tab_index(if tab_stop { 0 } else { -1 })
            .aria_disabled(rows.disabled(index))
            // An item moved to another parent is a new element, and Rune hands focus to it by key.
            .focus_return(id)
            .chain_on_key(keys::shows_ring(
                move |_: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(&on, ev, tx),
            ))
            .chain_on_focus_change(move |s: &mut S, now: bool, _: &mut Tx| {
                if now {
                    let (rows, state) = (on_focus.lens.split)(s);
                    state.focused(rows, &focused);
                }
            })
    }

    /// Moves focus to the item that holds the group's Tab stop and scrolls it into view, for the
    /// app's own code such as a shortcut. Call it from a handler. When that item isn't drawn and
    /// others are, it goes to the first one drawn. Returns `false`, moving nothing, when no item
    /// takes focus. Rune can't tell a handler what is drawn, so it returns `true`, and focus stays
    /// where it was, when items take focus and the view draws none of them.
    pub fn focus(&self, s: &S, tx: &mut Tx) -> bool {
        let (rows, state) = (self.lens.read)(s);
        let Some(stop) = state.stop(rows) else {
            return false;
        };
        focus_and_reveal(tx, self.keys.row(&rows.key(stop)), true);
        let group = *self;
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
            let drawn = drawn_at(elements);
            let (rows, state) = (group.lens.read)(s);
            let takes = (0..rows.len()).filter(|&index| state.takes_focus(rows, index));
            let mut there = (state.stop(rows).into_iter().chain(takes))
                .map(|index| group.keys.row(&rows.key(index)))
                .filter(|row| drawn.contains_key(row.as_str()));
            if let Some(row) = there.next() {
                focus_and_reveal(tx, row, true);
            }
        });
        true
    }

    fn key(self, on: &C::Key, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if tx.focused() != Some(self.keys.row(on).as_str()) {
            return false;
        }
        let Some(step) = keys::press(ev, tx).and_then(|press| SpatialStep::from_key(&press)) else {
            return false;
        };
        let on = on.clone();
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
            let drawn = drawn_at(elements);
            let (rows, state) = (self.lens.read)(s);
            let place = |key: &C::Key| drawn.get(self.keys.row(key).as_str()).copied();
            // The app may have removed the target in this key, so the item focus reaches records
            // the Tab stop itself.
            let step = state.clone().step(rows, &on, step, place);
            if let Some(Effect::Focus { target, visible }) = step {
                focus_and_reveal(tx, self.keys.row(&target), visible);
            }
        });
        true
    }
}

/// Whether the last layout drew the element keyed `key`, for a view or a virtual list's row
/// builder. The view runs again when that changes. A hidden element has no size.
fn is_laid_out(key: &str) -> bool {
    rune::memo::layout_with(key, |[_, _, w, h]| w > 0.0 || h > 0.0) == Some(true)
}

/// Where each keyed element Rune can focus is drawn, in the window.
///
/// The drag widgets read an element's layout through [`crate::placed`], which leaves out
/// `El::offset`. A person reads the screen, so what's drawn is what counts here.
fn drawn_at(elements: &[ElementInfo]) -> HashMap<&str, Rect> {
    (elements.iter())
        .filter(|e| e.focusable && !e.exiting)
        .filter_map(|e| Some((e.key.as_deref()?, Rect::from_xywh_f32(e.rect))))
        .collect()
}
