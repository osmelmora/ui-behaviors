use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cx, El, KeyEvent, Tx, col, el, row, text};
use ui_behaviors::{Collection, Effect, LayoutDirection, Orientation, RowKind, Toolbar as State};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// One row of the toolbar, for the kit's renderer. The kit returns the row's `El` with its
/// visuals. On an item the adapter then adds the key, role, label, disabled state, Tab stop,
/// focus and handlers, so the kit sets none of those. Rune paints the focus ring.
#[non_exhaustive]
pub struct ToolbarRowView<'a, K> {
    /// The row's place among the toolbar's rows, from 0.
    pub index: usize,
    /// The row's key.
    pub key: &'a K,
    /// Its label. On an item the adapter sets it as the accessible name, and on a group header
    /// as its group's name.
    pub label: Cow<'a, str>,
    /// What the row is: an item, a group header or a separator.
    pub kind: RowKind,
    /// The item reads as disabled and does nothing when pressed.
    pub disabled: bool,
    /// The axis the toolbar's items run along. A separator's line runs across it.
    pub orientation: Orientation,
}

type RowRender<S, K> = Rc<dyn for<'a> Fn(&S, &ToolbarRowView<'a, K>) -> El>;
type OnPress<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx)>;

/// A toolbar over the rows `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Toolbar`] the app stores. A cheap descriptor: build it where needed, in
/// `view` and in a handler that focuses the toolbar.
///
/// Every item is a `button` and takes real focus. One item is the toolbar's Tab stop, and the
/// rest take focus from the arrows, the pointer and assistive technology. Each item handles its
/// own keys. An enabled item presses on Space, Enter, a pointer press and an assistive Click,
/// which call [`Toolbar::on_press`]. A disabled item takes focus and reads as disabled, unless
/// the state skips disabled items. Then it takes no focus. A key move and [`Toolbar::focus`]
/// scroll the item they focus into view in the nearest scrolling element around it on each
/// axis: the toolbar when it scrolls on that axis, else the page. Focus stays on an item the app
/// moves to another group.
///
/// Each row's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Keys must display uniquely. Two keys that display alike share one
/// element, so focus and presses can reach the wrong row.
///
/// A group header row becomes a `group` named by its label, around the items after it up to
/// the next header or separator. Rune reads a keyed separator as a splitter, so the toolbar
/// leaves its separators out of the accessibility tree: a separator is only drawn.
///
/// An arrow across the axis, typed text and a key with a modifier reach the app's own key
/// handler around the toolbar. Enter and Space on an enabled item reach it too, before the item
/// presses, as a page's keydown listener sees a key before a button's click. A handler that
/// consumes one stops the press.
///
/// An item can't be the trigger of a [`Tooltip`](crate::Tooltip): the tooltip finds its trigger by
/// the trigger's own key, and the toolbar gives each item its key. Say what every user needs in
/// the item's label.
///
/// # A group of toggles
///
/// Toggles are items like any other. The app keeps the pressed ones in a
/// [`Selection`](ui_behaviors::Selection), flips one from [`Toolbar::on_press`], and calls
/// `.checked(on)` on each look, which makes the item read as pressed or not. An arrow moves focus
/// and presses nothing. With `Selection::single` one toggle at most is pressed, and a second
/// press on it clears it. With `Selection::multi` any number are.
///
/// Read the state with `stored_contains`, so that a pressed toggle still reads as pressed once it
/// is disabled. `Selection::set` skips a disabled item, so set one that starts pressed and
/// disabled before you disable it. The group reads as a `toolbar`. An app that needs a `group` can
/// use `Segmented::as_toggle` from Rune's `rune-headless` crate.
///
/// ```
/// use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, text};
/// use rune_ui_behaviors::ui_behaviors::{self, Item, LayoutDirection, Selection};
/// use rune_ui_behaviors::{Toolbar, lens};
///
/// struct Style(&'static str);
///
/// impl Item for Style {
///     type Key = &'static str;
///     fn key(&self) -> &'static str {
///         self.0
///     }
///     fn label(&self) -> &str {
///         self.0
///     }
/// }
///
/// struct App {
///     styles: Vec<Style>,
///     bar: ui_behaviors::Toolbar<&'static str>,
///     on: Selection<&'static str>,
/// }
///
/// fn view(s: &App, cx: &mut Cx<App>) -> El {
///     Toolbar::new("style", lens!(App => styles, bar))
///         .row(|s: &App, row| {
///             text(row.label.to_string()).checked(s.on.stored_contains(row.key))
///         })
///         .on_press(|s: &mut App, style, _: &mut Tx| {
///             s.on.toggle(&s.styles, &style);
///         })
///         .view(s, cx, "Text style", LayoutDirection::LeftToRight)
/// }
///
/// let app = App {
///     styles: vec![Style("Bold"), Style("Italic")],
///     bar: ui_behaviors::Toolbar::new(),
///     on: Selection::multi(false),
/// };
/// let mut rt = Runtime::new(app, view, (480.0, 320.0), Env::default());
/// rt.frame(0.0);
/// for key in [Key::Tab, Key::Right, Key::Enter] {
///     rt.key(KeyEvent { key, mods: Mods::default() });
///     rt.frame(1.0 / 60.0);
/// }
/// assert_eq!(rt.state.on.selected_keys(&rt.state.styles), ["Italic"]);
/// ```
pub struct Toolbar<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: RowRender<S, C::Key>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
    press: Option<OnPress<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            press: self.press.clone(),
        }
    }
}

impl<S: 'static, C> Toolbar<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the toolbar and prefixes its rows' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, State<C::Key>>) -> Self {
        Toolbar {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                press: None,
            },
            render: Rc::new(|_, row| default_look(row)),
        }
    }

    /// The kit's visuals for one row: an item, a group header's caption or a separator's line.
    /// It paints [`ToolbarRowView::disabled`]. Default: an item's label as text, no caption for
    /// a header, and a one-point line for a separator.
    pub fn row(mut self, render: impl Fn(&S, &ToolbarRowView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Called with an enabled item's key when the user presses it: Space, Enter, the pointer or
    /// an assistive Click. Never called for a disabled item.
    pub fn on_press(mut self, press: impl Fn(&mut S, C::Key, &mut Tx) + 'static) -> Self {
        self.wiring.press = Some(Rc::new(press));
        self
    }

    /// The toolbar named `name`, holding its rows in order. `dir` is the window's layout
    /// direction, [`Layer::direction`](crate::Layer::direction) where there is a layer: the
    /// toolbar is laid out in it and its arrows read by it, so the two can't disagree. `cx` pins
    /// `S` to the view's root state.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str, dir: LayoutDirection) -> El {
        let (rows, state) = (self.wiring.lens.read)(s);
        let orientation = state.orientation();
        let stop = state.stop(rows);
        let mut parts = Vec::new();
        let mut group: Option<El> = None;
        for i in 0..rows.len() {
            let id = self.wiring.keys.row(&rows.key(i));
            let kind = rows.row_kind(i);
            let part = self.row_element(s, rows, i, id.clone(), stop, dir);
            match kind {
                RowKind::Choice => match group.take() {
                    Some(open) => group = Some(open.child(part)),
                    None => parts.push(part),
                },
                RowKind::GroupHeader => {
                    parts.extend(group.take());
                    group = Some(
                        axis(orientation)
                            .key(id)
                            .role("group")
                            .label(rows.label(i).to_string())
                            .child(part),
                    );
                }
                RowKind::Separator => {
                    parts.extend(group.take());
                    parts.push(part);
                }
            }
        }
        parts.extend(group);
        axis(orientation)
            .key(self.wiring.keys.owner())
            .role("toolbar")
            .label(name)
            .orientation(rune_orientation(orientation))
            .dir(rune_dir(dir))
            .children(parts)
    }

    /// Moves focus to the item that holds the toolbar's Tab stop, as a shortcut such as Alt+F10
    /// does in an editor. Call it from a handler. Returns `false`, moving nothing, when no item
    /// takes focus.
    pub fn focus(&self, s: &S, tx: &mut Tx) -> bool {
        let (rows, state) = (self.wiring.lens.read)(s);
        let Some(stop) = state.stop(rows) else {
            return false;
        };
        focus_and_reveal(tx, self.wiring.keys.row(&rows.key(stop)), true);
        true
    }

    fn row_element(
        &self,
        s: &S,
        rows: &C,
        index: usize,
        id: String,
        stop: Option<usize>,
        dir: LayoutDirection,
    ) -> El {
        let (_, state) = (self.wiring.lens.read)(s);
        let key = rows.key(index);
        let view = ToolbarRowView {
            index,
            key: &key,
            label: rows.label(index),
            kind: rows.row_kind(index),
            disabled: rows.disabled(index),
            orientation: state.orientation(),
        };
        let look = (self.render)(s, &view);
        match view.kind {
            RowKind::GroupHeader => return look,
            RowKind::Separator => {
                let across = match view.orientation {
                    Orientation::Horizontal => Orientation::Vertical,
                    Orientation::Vertical => Orientation::Horizontal,
                };
                return look
                    .key(id)
                    .role("separator")
                    .orientation(rune_orientation(across))
                    .a11y_hidden();
            }
            RowKind::Choice => {}
        }
        let item = look
            .key(id.clone())
            .role("button")
            .label(view.label.to_string());
        if !state.takes_focus(rows, index) {
            return item.disabled(true);
        }
        let (on_key, on_focus) = (self.wiring.clone(), self.wiring.clone());
        let (on, focused) = (key.clone(), key.clone());
        // An item moved to another group is a new element, and Rune hands focus to it by key.
        let item = item
            .focus_return(id)
            .focusable(true)
            .aria_disabled(view.disabled)
            .tab_index(if stop == Some(index) { 0 } else { -1 })
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx, dir),
            ))
            .on_focus_change(move |s: &mut S, now: bool, _: &mut Tx| {
                if now {
                    let (rows, state) = (on_focus.lens.split)(s);
                    state.focused(rows, &focused);
                }
            });
        if view.disabled {
            return item;
        }
        let wiring = self.wiring.clone();
        item.press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| wiring.press(s, &key, tx))
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn key(
        &self,
        s: &mut S,
        on: &C::Key,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let (rows, state) = (self.lens.split)(s);
        let out = state.on_key(rows, on, &press, dir);
        for effect in out.effects {
            if let Effect::Focus { target, visible } = effect {
                focus_and_reveal(tx, self.keys.row(&target), visible);
            }
        }
        out.handled
    }

    fn press(&self, s: &mut S, on: &C::Key, tx: &mut Tx) {
        if let Some(press) = &self.press {
            press(s, on.clone(), tx);
        }
    }
}

/// Rune's focus doesn't scroll, and a browser's `focus()`, which the source calls, scrolls the
/// item into view.
pub(crate) fn focus_and_reveal(tx: &mut Tx, item: String, visible: bool) {
    tx.focus(item.clone(), visible);
    tx.scroll_into_view(item);
}

fn axis(orientation: Orientation) -> El {
    match orientation {
        Orientation::Horizontal => row(),
        Orientation::Vertical => col(),
    }
}

fn rune_orientation(orientation: Orientation) -> rune::Orientation {
    match orientation {
        Orientation::Horizontal => rune::Orientation::Horizontal,
        Orientation::Vertical => rune::Orientation::Vertical,
    }
}

fn default_look<K>(row: &ToolbarRowView<'_, K>) -> El {
    match (row.kind, row.orientation) {
        (RowKind::Choice, _) => text(row.label.to_string()),
        (RowKind::GroupHeader, _) => el(),
        (RowKind::Separator, Orientation::Horizontal) => el().size(1.0, 16.0),
        (RowKind::Separator, Orientation::Vertical) => el().size(16.0, 1.0),
    }
}
