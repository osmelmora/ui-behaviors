use std::fmt::Display;
use std::rc::Rc;

use behaviors::menu::{Input, Invocation};
use behaviors::popup::{Opener, OpeningKey};
use behaviors::safe_area::{Point, Rect};
use behaviors::{Menu as State, MenuCollection};
use rune::{Align, Cx, El, Side, Transition, Tx, el};

use crate::layer::{Layer, Window};
use crate::lens::Lens;
use crate::menu::{Host, MenuItemView, MenuPopup};
use crate::popup::{Placement, ReturnTo};

/// A context menu over an area of the app's. It is the menu a [`MenuButton`](crate::MenuButton)
/// opens (items, submenus, keys, hover, checked state, `on_invoke`), opened from the area
/// instead of from a trigger. A cheap descriptor: build it where needed.
///
/// - **Opening.** A right-click in the area opens it at the pointer, with focus on the menu
///   itself. The Menu key or Shift+F10, with focus anywhere in the area, opens it at the
///   focused element's bottom left, on its first item.
/// - **Closing.** Escape, a press outside, activating an action, Tab and a window blur close
///   it. Focus goes back to whatever held it before the open. A right-click doesn't focus the
///   area, so after one that is wherever focus was, or nowhere. Tab moves on from there.
/// - **A right-click while open.** Inside the area the menu opens afresh at the new point in
///   that frame: its submenus close and focus is on the menu itself. Over the menu it does
///   nothing. Anywhere else it closes the menu, and opens no other: Rune leaves the page
///   inert under a modal, so nothing tells which area the pointer is over.
/// - **Placement.** Below the point and starting at it, flipped and kept in the window by
///   Rune. Under [`Layer::rtl`] it opens toward the point's left.
///
/// The area keeps its own children and handlers, except two the menu sets: its key, which is
/// the scope, and its `on_secondary_press`. Long press on touch is not supported.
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
            menu: MenuPopup::new(scope, window, lens, AT_THE_POINT, ReturnTo::Restored),
        }
    }

    /// The kit's box for the menu and for each submenu; see
    /// [`MenuButton::surface`](crate::MenuButton::surface).
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.menu.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item; see [`MenuButton::item`](crate::MenuButton::item).
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.menu.render = Some(Rc::new(render));
        self
    }

    /// Which side of the point the menu opens on and how it aligns to it. The gap is always
    /// zero: the menu starts at the pointer.
    pub fn placement(mut self, side: Side, align: Align) -> Self {
        self.menu.placement = Placement {
            side,
            align,
            ..AT_THE_POINT
        };
        self
    }

    /// The menu's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.menu.transition = Some(transition);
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
    /// opens the menu. While open, the menu, named `name`, goes into `layer`.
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
            let laid_out = cx.layout(keys.owner()).map(Rect::from_xywh);
            let corner = laid_out.map(|area| Point {
                x: area.x,
                y: area.y,
            });
            let at = menu.point(&popup).or(corner).unwrap_or_default();
            // Rune positions an anchored element only against one mounted before it, and
            // the layer mounts a level's overlays before its modal.
            layer.overlay(point_anchor(keys.point(), at));
            let host = Host::Area {
                name,
                area: laid_out,
            };
            self.menu.push(s, cx, &popup, within, host, layer);
        }
        let on_secondary = wiring.clone();
        area.key(keys.owner())
            .on_secondary_press(move |s: &mut S, press, tx: &mut Tx| {
                let by = match tx.by_keys() {
                    true => Opener::Keyboard(OpeningKey::ContextMenu),
                    false => Opener::Press,
                };
                let at = Point {
                    x: press.x,
                    y: press.y,
                };
                on_secondary.apply(s, within, Input::OpenAt(by, at), tx);
            })
    }

    /// For a Rune handler of the app's: open it at a point with [`Input::OpenAt`], close it,
    /// set checked state, disable it. An [`Input::Open`] names no point and opens it at the
    /// area's corner. Carries out the focus the transition asks for, and calls `on_invoke`
    /// only for a user's activation.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        self.menu.dispatch(s, input, tx)
    }
}

/// The zero-size element the menu is anchored to. The point is in window points, which a
/// right to left root would mirror to the other side of the window, so the anchor is
/// unmirrored. The menu itself still mirrors, and opens toward the point's left there.
fn point_anchor(key: String, at: Point) -> El {
    el().key(key)
        .absolute(at.x, at.y)
        .unmirrored()
        .size(0.0, 0.0)
        .a11y_hidden()
        .transition(Transition::none())
}
