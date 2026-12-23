use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cx, El, Key, KeyEvent, Mods, Tx, text};
use ui_behaviors::{Collection, Effect, LayoutDirection, Orientation, RadioGroup as State};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// One radio, for the kit's renderer. The kit returns the radio's `El` with its visuals. The
/// adapter then adds the key, role, label, checked and disabled state, position, focus and
/// handlers, so the kit sets none of those. Rune paints the focus ring.
#[non_exhaustive]
pub struct RadioView<'a, K> {
    /// The radio's place in the group, from 0.
    pub index: usize,
    /// The radio's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the radio's accessible name.
    pub label: Cow<'a, str>,
    /// It is the group's checked radio. A disabled radio can be.
    pub checked: bool,
    /// It takes no focus and nothing checks it.
    pub disabled: bool,
}

type RadioRender<S, K> = Rc<dyn for<'a> Fn(&S, &RadioView<'a, K>) -> El>;
type OnChange<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx)>;

/// A radio group over the rows `C` in the app's root state `S`, its state a
/// [`ui_behaviors::RadioGroup`] the app stores. It is a cheap descriptor, so build it where
/// needed, in `view` and in a handler.
///
/// Every row is a `radio` in a `radiogroup`. A radio reads its label, `checked` or `unchecked`,
/// `disabled`, and its position. The group reads its name and the count of radios, `required`
/// when [`RadioGroup::required`] says so, and an orientation when [`RadioGroup::orientation`]
/// gives one.
///
/// Every enabled radio takes real focus, and the group is one Tab stop. While focus is outside
/// the group, the stop is [`ui_behaviors::RadioGroup::tab_stop`], the checked radio or else the
/// first enabled one. While focus is on a radio, Rune keeps the stop there, so Tab and
/// Shift+Tab leave the group from it. When the app removes the focused radio, focus moves to
/// the group's new stop. A disabled radio takes no focus and offers no action. A pointer press
/// on it checks nothing, and Rune takes it as a press on plain content. Focus moves to the
/// nearest focusable ancestor that scrolls or has its own key handler, or leaves when there is
/// none.
///
/// `ui-behaviors` owns the arrows and Space, through a handler on each radio. A pointer press
/// checks a radio and focuses it, and an assistive Click checks it and moves no focus. Enter
/// checks nothing. It reaches the app's handlers around the group, then the window's default
/// button, as the source's Enter submits the form around the group. Under [`Cx::web_focus`],
/// Rune presses the focused radio on Enter in place of the default button, and that press
/// checks nothing. Home and End do nothing. The pattern gives them no meaning, and Rune's group
/// would move to the first or last radio and check it, so the adapter stops them at the radio,
/// where the source lets the page have them. Every other key, and every key with a modifier,
/// reaches the app's own handlers around the group.
///
/// A segmented control is this group drawn as segments, with [`RadioGroup::orientation`]. The
/// source's segmented control is its radio group with an orientation that a screen reader reads.
///
/// Each radio's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Keys must display uniquely. Two keys that display alike share one
/// element, so focus and presses can reach the wrong radio.
pub struct RadioGroup<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: RadioRender<S, C::Key>,
    required: bool,
    orientation: Option<Orientation>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
    change: Option<OnChange<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
        }
    }
}

impl<S: 'static, C> RadioGroup<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the group and prefixes its radios' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, State<C::Key>>) -> Self {
        RadioGroup {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
            },
            render: Rc::new(|_, radio| text(radio.label.to_string())),
            required: false,
            orientation: None,
        }
    }

    /// The kit's visuals for one radio. It paints [`RadioView::checked`] and
    /// [`RadioView::disabled`]. The default draws the label as text.
    pub fn radio(mut self, render: impl Fn(&S, &RadioView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Called with the newly checked radio's key when the user checks one: an arrow, Space, a
    /// pointer press or an assistive Click, after the state changed. Not called when the app
    /// checks a radio through its state, so checking from the callback can't echo.
    pub fn on_change(mut self, change: impl Fn(&mut S, C::Key, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// The group reads as `required`, which says the app wants a radio checked before it goes
    /// on. It changes no key. The source's form also refuses to submit until a radio is checked,
    /// and the app does that check itself.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// The group reads this orientation, as a segmented control does. It changes no key. The
    /// arrows of both axes move either way. A plain radio group reads none.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = Some(orientation);
        self
    }

    /// The group named `name`, holding its radios in order. `group` is the kit's container, a
    /// `row` or a `col` with its own look. `dir` is the window's layout direction,
    /// [`Layer::direction`](crate::Layer::direction) where there is a layer. The group is laid
    /// out in it and its arrows read by it, so the two can't disagree. `cx` pins `S` to the
    /// view's root state.
    pub fn view(&self, s: &S, _cx: &Cx<S>, group: El, name: &str, dir: LayoutDirection) -> El {
        let (rows, state) = (self.wiring.lens.read)(s);
        let stop = state.tab_stop(rows);
        let group = group
            .key(self.wiring.keys.owner())
            .role("radiogroup")
            .label(name)
            .required(self.required)
            .dir(rune_dir(dir))
            .focus_group();
        let group = match self.orientation {
            Some(Orientation::Horizontal) => group.orientation(rune::Orientation::Horizontal),
            Some(Orientation::Vertical) => group.orientation(rune::Orientation::Vertical),
            None => group,
        };
        group.children((0..rows.len()).map(|i| self.radio_element(s, rows, i, stop, dir)))
    }

    fn radio_element(
        &self,
        s: &S,
        rows: &C,
        index: usize,
        stop: Option<usize>,
        dir: LayoutDirection,
    ) -> El {
        let (_, state) = (self.wiring.lens.read)(s);
        let key = rows.key(index);
        let view = RadioView {
            index,
            key: &key,
            label: rows.label(index),
            checked: state.is_checked(rows, index),
            disabled: rows.disabled(index),
        };
        let radio = (self.render)(s, &view)
            .key(self.wiring.keys.row(&key))
            .role("radio")
            .label(view.label.to_string())
            .checked(view.checked)
            .position_in_set(index + 1, rows.len());
        if view.disabled {
            return radio.disabled(true);
        }
        let (on_key, on) = (self.wiring.clone(), key.clone());
        let on_press = self.wiring.clone();
        radio
            .focusable(true)
            .focus_selected(stop == Some(index))
            .focus_return(self.wiring.keys.owner())
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx, dir),
            ))
            .on_press(move |s: &mut S, tx: &mut Tx| on_press.press(s, &key, tx))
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
            match effect {
                Effect::Focus { target, visible } => tx.focus(self.keys.row(&target), visible),
                Effect::Reveal { target } => tx.scroll_into_view(self.keys.row(&target)),
                _ => {}
            }
        }
        if let (Some(change), Some(key)) = (&self.change, out.changed) {
            change(s, key, tx);
        }
        let group_moves = ev.mods == Mods::default() && matches!(ev.key, Key::Home | Key::End);
        out.handled || group_moves
    }

    fn press(&self, s: &mut S, on: &C::Key, tx: &mut Tx) {
        // `key` consumes Space, so the only key that presses a radio is Enter under web focus.
        if tx.by_keys() {
            return;
        }
        let (rows, state) = (self.lens.split)(s);
        if !state.check(rows, on) {
            return;
        }
        if let Some(change) = &self.change {
            change(s, on.clone(), tx);
        }
    }
}
