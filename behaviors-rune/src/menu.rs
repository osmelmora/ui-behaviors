use std::borrow::Cow;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use behaviors::menu::{Input, Invocation, ItemKind, Level, Outcome, Target};
use behaviors::overlay::Within;
use behaviors::popup::{Opener, Popup};
use behaviors::{LayoutDirection, Menu as State, MenuCollection};
use rune::{Color, Cx, El, KeyEvent, Transition, Tx, text};

use crate::keys::{self, Keys};
use crate::layer::{Layer, Window};
use crate::lens::Lens;
use crate::popup::{self, Chrome, Placement, Spot, TriggerView};
use crate::tooltip::{self, Tooltip};

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

/// One item, for the kit's item renderer. The kit returns the item's `El` with its visuals
/// (label, check mark, shortcut hint); the adapter adds key, role, name, checked state,
/// disabled, position, focus and handlers to that element.
pub struct MenuItemView<'a, K, G> {
    pub index: usize,
    pub key: &'a K,
    pub label: Cow<'a, str>,
    pub kind: ItemKind<G>,
    /// `None` for an action.
    pub checked: Option<bool>,
    /// The item the keyboard last landed on. The adapter already paints the item that has
    /// focus with `focus_highlight`, which also follows the pointer.
    pub active: bool,
    pub disabled: bool,
}

type Render<S, K, G> = Rc<dyn for<'a> Fn(&S, &MenuItemView<'a, K, G>) -> El>;
type OnInvoke<S, K, G> = Rc<dyn Fn(&mut S, Invocation<K, G>, &mut Tx)>;

/// A menu button over the items `C` in the app's root state `S`, its state a
/// [`behaviors::Menu`] the app stores. A cheap descriptor: build it where needed.
///
/// The trigger is a `button` with `expanded`. While open, the menu is a modal `menu` named by
/// the trigger, anchored to it and mounted through the [`Layer`], with real focus on the
/// highlighted item, or on the menu itself after a press opened it. The pure machine owns
/// every key: on the trigger Enter, Space and Down open on the first item and Up on the last;
/// in the menu the arrows wrap over every item, disabled ones included, Home, End and
/// typeahead move, Enter and Space activate, Escape closes and Tab closes and moves on. A
/// press outside, the open trigger included, closes and reaches nothing.
///
/// Checked state lives in the [`behaviors::Menu`]; read it there. `on_invoke` gets each
/// activation once.
pub struct MenuButton<S, C: MenuCollection + ?Sized> {
    wiring: Wiring<S, C>,
    chrome: Chrome<S>,
    render: Render<S, C::Key, C::Group>,
}

struct Wiring<S, C: MenuCollection + ?Sized> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, C, State<C::Key, C::Group>>,
    invoke: Option<OnInvoke<S, C::Key, C::Group>>,
}

impl<S, C: MenuCollection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            invoke: self.invoke.clone(),
        }
    }
}

impl<S: 'static, C> MenuButton<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    /// `scope` keys the trigger and prefixes the menu's and items' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, State<C::Key, C::Group>>,
    ) -> Self {
        MenuButton {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                invoke: None,
            },
            chrome: Chrome::default(),
            render: Rc::new(|_, item| text(item.label.to_string())),
        }
    }

    /// The kit's trigger (`TriggerView::value` is always `None`). Default: the name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.chrome.trigger = Rc::new(render);
        self
    }

    /// The kit's menu box; the items go inside it. Default: a plain column. Give it some area
    /// of its own, as for [`Select::surface`](crate::Select::surface).
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.chrome.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item. Default: the label as text.
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.render = Rc::new(render);
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.chrome.placement = placement;
        self
    }

    /// The menu's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.chrome.transition = Some(transition);
        self
    }

    /// The fill Rune paints on the item that has focus; see
    /// [`Select::highlight`](crate::Select::highlight).
    pub fn highlight(mut self, color: Color) -> Self {
        self.chrome.highlight = Some(color);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.chrome.tooltip = Some(tooltip);
        self
    }

    /// Called once for each item the user activates, after the menu's own state changed and
    /// before focus returns: focus the callback asks for (a rename field) wins over the
    /// trigger. Not called for the `Set…` inputs.
    pub fn on_invoke(
        mut self,
        invoke: impl Fn(&mut S, Invocation<C::Key, C::Group>, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.invoke = Some(Rc::new(invoke));
        self
    }

    /// The trigger element, to place in the page; while open, the menu goes into `layer`.
    /// `cx` pins `S` to the view's root state.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, layer: &mut Layer<S>) -> El {
        let (_, menu) = (self.wiring.lens.read)(s);
        let keys = self.wiring.keys;
        let within = layer.within();
        let popup = layer
            .overlays(s)
            .popup(keys.id(), State::<C::Key, C::Group>::policy());
        let view = TriggerView {
            name,
            value: None,
            open: popup.is_open(),
            disabled: menu.disabled(),
        };
        let trigger = self.chrome.trigger(s, keys, "button", &view);
        let tooltip = self.chrome.tooltip.as_ref();
        let trigger = tooltip::place_trigger(trigger, s, layer, keys, tooltip);
        if view.open {
            layer.push_leaf_modal(self.menu(s, cx, &popup, within));
        }
        if view.disabled {
            return trigger;
        }
        let (on_key, on_press) = (self.wiring.clone(), self.wiring.clone());
        trigger
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                on_key.run(s, tx, within, |rows, menu, popup| {
                    menu.on_trigger_key(rows, popup, &press)
                })
            })
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                tooltip::hide_and_hold_hover_off(on_press.window, on_press.keys.owner(), s, tx);
                on_press.apply(s, within, Input::Open(Opener::Press), tx)
            })
    }

    /// For a Rune handler of the app's: open, close, set checked state, disable. Carries out
    /// the focus the transition asks for, and calls `on_invoke` only for a user's activation.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        let within = (self.wiring.window.read)(s)
            .site(self.wiring.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.wiring.apply(s, within, input, tx)
    }

    fn menu(&self, s: &S, cx: &Cx<S>, popup: &Popup, within: Within) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, menu) = (wiring.lens.read)(s);
        let highlight = self.chrome.highlight.unwrap_or_else(|| cx.focus_color());
        let (active, len) = (menu.active(rows, popup), rows.len());
        let row_of = popup::row_of_element(rows, keys);
        let items = (0..len).map(|i| {
            let key = rows.key(i);
            let view = MenuItemView {
                index: i,
                key: &key,
                label: rows.label(i),
                kind: rows.kind(i),
                checked: menu.checked(rows, i),
                active: active == Some(i),
                disabled: rows.disabled(i),
            };
            let item = item((self.render)(s, &view), keys, &view, len).focus_highlight(highlight);
            if view.disabled {
                return item;
            }
            let wiring = wiring.clone();
            item.on_press_tx(move |s: &mut S, tx: &mut Tx| {
                wiring.apply(s, within, Input::Activate(key.clone()), tx)
            })
        });
        let (on_key, on_dismiss) = (wiring.clone(), wiring.clone());
        let surface = self.chrome.surface(s, keys, "menu").children(items).on_key(
            move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                let focused = tx.focused();
                let observed = if focused == Some(keys.popup().as_str()) {
                    Some(None)
                } else {
                    focused
                        .and_then(|element| row_of.get(element))
                        .map(|row| Some(row.clone()))
                };
                on_key.run(s, tx, within, |rows, menu, popup| {
                    if let Some(row) = &observed {
                        menu.observe_focus(rows, popup, &Level::Root, row.as_ref());
                    }
                    menu.on_popup_key(
                        rows,
                        popup,
                        &Level::Root,
                        &press,
                        PAGE,
                        LayoutDirection::LeftToRight,
                    )
                })
            },
        );
        popup::modal(
            surface,
            wiring.spot(within),
            move |s: &mut S, reason, tx: &mut Tx| {
                on_dismiss.apply(s, within, Input::Close(reason), tx)
            },
        )
    }
}

/// The order is load-bearing: `El::disabled(true)` also clears focusability, and only a
/// `focusable(true)` after it restores it, so a disabled item still takes focus and reads as
/// disabled.
fn item<K: Display, G>(el: El, keys: Keys, view: &MenuItemView<'_, K, G>, len: usize) -> El {
    let role = match view.kind {
        ItemKind::Action | ItemKind::Submenu => "menuitem",
        ItemKind::Checkbox => "menuitemcheckbox",
        ItemKind::Radio { .. } => "menuitemradio",
    };
    let el = el
        .key(keys.row(view.key))
        .role(role)
        .label(view.label.to_string())
        .position_in_set(view.index + 1, len);
    let el = match view.checked {
        Some(checked) => el.checked(checked),
        None => el,
    };
    el.disabled(view.disabled).focusable(true)
}

impl<S: 'static, C> Wiring<S, C>
where
    C: MenuCollection + ?Sized,
    C::Key: Display,
{
    fn apply(&self, s: &mut S, within: Within, input: Input<C::Key>, tx: &mut Tx) {
        self.run(s, tx, within, |rows, menu, popup| {
            menu.apply(rows, popup, input)
        });
    }

    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: State::<C::Key, C::Group>::policy(),
            within,
        }
    }

    fn run<F>(&self, s: &mut S, tx: &mut Tx, within: Within, drive: F) -> bool
    where
        F: FnOnce(&C, &mut State<C::Key, C::Group>, &mut Popup) -> Outcome<C::Key, C::Group>,
    {
        let out = popup::transact(s, tx.clock(), self.spot(within), |s, popup| {
            let (rows, menu) = (self.lens.split)(s);
            drive(rows, menu, popup)
        });
        self.deliver(s, tx, out)
    }

    fn deliver(&self, s: &mut S, tx: &mut Tx, out: Outcome<C::Key, C::Group>) -> bool {
        popup::carry_effects(tx, self.keys, out.effects, |target| match target {
            Target::Item(key) => Some(self.keys.row(key)),
            Target::Surface | Target::Submenu(_) => None,
        });
        popup::carry_return(
            tx,
            self.keys,
            State::<C::Key, C::Group>::policy(),
            out.popup,
        );
        if let (Some(invocation), Some(invoke)) = (out.invocation, &self.invoke) {
            invoke(s, invocation, tx);
        }
        out.handled
    }
}
