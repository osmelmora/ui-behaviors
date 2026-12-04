use std::fmt::Display;
use std::rc::Rc;

use rune::{Align, Cx, El, Side, Transition, Tx, el};
use ui_behaviors::menu::{Anchor, Input, Invocation};
use ui_behaviors::popup::{Opener, OpeningKey};
use ui_behaviors::{Menu as State, MenuCollection, Point, Rect};

use crate::keys;
use crate::layer::{Layer, WINDOW_FILLING_ROOT, Window};
use crate::lens::Lens;
use crate::menu::{ItemRenderer, MenuItemView, MenuPopup, OpenedFrom};
use crate::popup::{Placement, ReturnTo};

/// A context menu over an area of the app's. It is the menu a [`MenuButton`](crate::MenuButton)
/// opens (items, submenus, keys, hover, checked state, `on_invoke`), opened from the area
/// instead of from a trigger. A cheap descriptor: build it where needed.
///
/// - **Opening.** A right-click in the area opens it at the pointer, with focus on the menu
///   itself. The Menu key or Shift+F10, with focus anywhere in the area, opens it under the
///   focused element, on its first item.
/// - **Closing.** Escape, a press outside, activating an action, Tab and a window blur close
///   it. Focus goes back to whatever held it before the open. A right-click doesn't focus the
///   area, so after one that is wherever focus was, or nowhere. Tab moves on from there.
/// - **A right-click while open.** Over the menu it does nothing. Anywhere else Rune follows
///   the platform, as Chrome does: on macOS, Linux and the web it closes the menu and goes no
///   further, and on Windows it closes the menu and reaches what is under the pointer, so a
///   right-click in an area opens that area's menu there.
/// - **Placement.** Below the point and starting at it, flipped and kept in the window by
///   Rune. A point outside the window moves onto the window's nearest edge first. Under
///   [`Layer::rtl`] it opens toward the point's left. A keyboard open is placed the same way
///   against the focused element itself: under it with their left edges aligned, or their
///   right edges under [`Layer::rtl`]. A focused element with no key of its own can't be
///   anchored to, and the menu opens at its bottom left corner.
///
/// **The area** keeps its own children and handlers, except three the menu sets: its key,
/// which is the scope, its `on_secondary_press` and its `on_drawn_layout`. The menu follows
/// where the area shows, so it works in a scrolled page. Make the area the element that
/// shows: a scroll view, not content taller than the scroll view around it. Long press on
/// touch is not supported.
///
/// At most one menu is open in a window, so opening this one closes an open menu button's.
pub struct ContextMenu<S, C: MenuCollection + ?Sized> {
    menu: MenuPopup<S, C>,
}

const AT_THE_POINT: Placement = Placement {
    side: Side::Bottom,
    align: Align::Start,
    gap: 0.0,
};

impl<S: 'static, C> ContextMenu<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    /// `scope` keys the area and prefixes the menu's and items' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, State<C::Key, C::Group>>,
    ) -> Self {
        ContextMenu {
            menu: MenuPopup::new(scope, window, lens, AT_THE_POINT, ReturnTo::ModalRestores),
        }
    }

    /// The kit's box for the menu and for each submenu; see
    /// [`MenuButton::surface`](crate::MenuButton::surface).
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.menu.look.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item; see [`MenuButton::item`](crate::MenuButton::item).
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.menu.look.item = ItemRenderer::Kit(Rc::new(render));
        self
    }

    /// Which side of the point, or of the focused element for a keyboard open, the menu
    /// opens on and how it aligns to it. The gap is always zero: the menu starts at the
    /// pointer.
    pub fn placement(mut self, side: Side, align: Align) -> Self {
        self.menu.root_placement = Placement {
            side,
            align,
            ..AT_THE_POINT
        };
        self
    }

    /// The menu's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.menu.look.transition = Some(transition);
        self
    }

    /// See [`MenuButton::on_invoke`](crate::MenuButton::on_invoke). Focus the callback asks
    /// for wins over the return to what held focus before.
    pub fn on_invoke(
        mut self,
        invoke: impl Fn(&mut S, Invocation<C::Key, C::Group>, &mut Tx) + 'static,
    ) -> Self {
        self.menu.wiring.invoke = Some(Rc::new(invoke));
        self
    }

    /// `area`, wired as the menu's area: keyed by the scope, with the secondary press that
    /// opens the menu and the report of where it shows. While open, the menu, named `name`,
    /// goes into `layer`.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, area: El, layer: &mut Layer<S>) -> El {
        let wiring = &self.menu.wiring;
        let keys = wiring.keys;
        let within = layer.within();
        let popup = layer
            .overlays(s)
            .popup(keys.id(), State::<C::Key, C::Group>::policy());
        layer.site(keys.owner(), false);
        if popup.is_open() {
            let (_, menu) = (wiring.lens.read)(s);
            let point = keys.point_anchor();
            let anchor = match menu.anchor(&popup) {
                Some(Anchor::Element(focused)) => focused.as_str(),
                on_a_point => {
                    let at = match (on_a_point, menu.area(&popup)) {
                        (Some(Anchor::Point(at)), _) => *at,
                        (_, Some(area)) => Point::new(area.x, area.y),
                        (_, None) => Point::default(),
                    };
                    let window = cx.layout_size(WINDOW_FILLING_ROOT).unwrap_or_default();
                    // Rune positions an anchored element only against one mounted before
                    // it, and the layer mounts a level's overlays before its modal.
                    layer.overlay(point_anchor(point.clone(), at, window));
                    point.as_str()
                }
            };
            let opened_from = OpenedFrom::Area { name, anchor };
            self.menu.push(s, cx, &popup, within, opened_from, layer);
        }
        let (on_secondary, on_drawn) = (wiring.clone(), wiring.clone());
        area.key(keys.owner())
            .on_drawn_layout_tx(move |s: &mut S, rect: [f32; 4], tx: &mut Tx| {
                let input = Input::AreaLaidOut(Rect::from_xywh_f32(rect));
                on_drawn.apply(s, within, input, tx);
                tx.live_only();
            })
            .on_secondary_press(move |s: &mut S, press, tx: &mut Tx| {
                let at = Point::from_f32([press.x, press.y]);
                let by_keys = Opener::Keyboard(OpeningKey::ContextMenu);
                let focused = tx.focused().filter(|focused| !keys::is_unkeyed(focused));
                let input = match (tx.by_keys(), focused) {
                    (true, Some(focused)) => Input::OpenOn(by_keys, focused.to_owned()),
                    (true, None) => Input::OpenAt(by_keys, at),
                    (false, _) => Input::OpenAt(Opener::Press, at),
                };
                on_secondary.apply(s, within, input, tx);
            })
    }

    /// For a Rune handler of the app's: open it at a point with [`Input::OpenAt`], close it,
    /// set checked state, disable it. An [`Input::Open`] names no point and opens it at the
    /// corner the area shows at. Carries out the focus the transition asks for, and calls
    /// `on_invoke` only for a user's activation.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        self.menu.dispatch(s, input, tx)
    }
}

fn point_anchor(key: String, at: Point, window: [f32; 2]) -> El {
    let [x, y] = into_window(at, window);
    el().key(key)
        .absolute(x, y)
        .unmirrored()
        .size(0.0, 0.0)
        .a11y_hidden()
        .transition(Transition::none())
}

fn into_window(at: Point, [w, h]: [f32; 2]) -> [f32; 2] {
    let within = |v: f64, extent: f32| match v.is_nan() {
        true => 0.0,
        false => v.clamp(0.0, f64::from(extent.max(0.0))) as f32,
    };
    [within(at.x, w), within(at.y, h)]
}
