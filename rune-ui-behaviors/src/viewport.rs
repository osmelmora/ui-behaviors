use std::rc::Rc;

use rune::{
    Cursor, Cx, Drag, El, ElementInfo, KeyEvent, LiveRegion, MagnifyEvent, PointerButton, Tx,
    WheelEvent, el,
};
use ui_behaviors::viewport::Padding;
use ui_behaviors::{Point, Rect, Viewport as Model};

use crate::js;
use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::placed::holds;

type MessageWords<S> = Rc<dyn Fn(&S, f64) -> String>;

/// A pane onto a canvas larger than itself, such as a whiteboard or a node editor, that the user
/// pans and zooms. The app's root state `S` stores its [`ui_behaviors::Viewport`]. A cheap
/// descriptor: build it where needed, in `view` and in a handler.
///
/// The pane is a `group` named by the app and a Tab stop. It clips the plane, the app's element
/// that holds the items at their places on the canvas, and draws it moved and scaled by the
/// viewport. `ui-behaviors` owns the keys ([`ui_behaviors::viewport`]), and every other key
/// reaches the app, Enter and Space among them.
///
/// | Input | What it does |
/// | --- | --- |
/// | A drag on the pane or on what takes no press of its own | Pans |
/// | A drag with the middle button, over what doesn't handle it | Pans, and presses nothing |
/// | A wheel or a trackpad scroll, and two fingers | Pans |
/// | ⌘ or Control with the wheel, and a pinch | Zooms at the pointer |
/// | `+` or `=`, `-` or `_`, `0` | Zooms in, out and to 100% about the pane's center |
/// | Keyboard focus reaching a [`Viewport::item`] | Pans the least that shows it |
///
/// The middle button goes first to what handles it on the plane: a link, a control with a middle
/// press, and on Linux a text field, which pastes. A wheel's step and a trackpad's pinch are
/// Rune's on each platform, not vercel's 16 points a line.
///
/// A reader hears the new zoom, "Zoom 150%", politely, when a key or [`Viewport::zoom_by`]
/// changed it. [`Viewport::message`] replaces the words. A wheel and a pinch say nothing.
///
/// # What goes on the plane
///
/// Wrap what the keyboard can focus in [`Viewport::item`]. Rune scrolls a focused element into
/// view in a scroll area, and a pane isn't one, so focus on anything else can land out of sight.
/// Focus that moves between two controls of one item pans nothing, so give each control that may
/// not fit beside the others its own `item`. A press that focuses an item leaves the canvas where
/// it is, under the pointer. So does a key that moves the item that has focus, such as
/// [`Move`](crate::Move)'s Alt with an arrow: to follow it, call [`ui_behaviors::Viewport::reveal`]
/// in `on_move`.
///
/// This crate's pointer widgets work on the plane at any zoom:
///
/// - [`Move`](crate::Move) and [`Resize`](crate::Resize) take the zoom:
///   `.scale(|s| s.view.zoom())`. A wheel that pans during their drag leaves the item behind, and
///   the pointer's next move brings it back under the pointer. A zoom during it doesn't end as
///   well: the next move takes the item away from the pointer, the further the press was from the
///   canvas's origin the more, and a release drops it there. Escape puts it back.
/// - A drag held at the pane's edge pans nothing, since the pane isn't a scroll area. A scroll area
///   around the pane still [scrolls while dragging](crate#scrolling-while-dragging), with the item
///   under the pointer.
/// - [`Lasso`](crate::Lasso), [`Area`](crate::Area) and [`Spans`](crate::Spans) take nothing. A
///   lasso's surface goes on the plane, where the primary button selects and the middle one pans.
/// - To show an item the keyboard focuses, return `viewport.item(key, look)` from the widget's
///   look, with the key the widget gives the item, such as `board/row/` and its key's text.
///
/// The pane takes every wheel over it, as vercel's does. Give a scroll area on the plane an
/// `on_wheel` that forwards the wheel to its own key, and leaves it to the pane with ⌘ or Control:
///
/// ```ignore
/// .on_wheel(|_: &mut App, ev: WheelEvent, tx: &mut Tx| {
///     if !(ev.mods.cmd || ev.mods.ctrl) {
///         tx.forward_wheel_to("list");
///     }
///     false
/// })
/// ```
///
/// Draw the pane itself unscaled, and give an item no scale of its own: the reveal measures it
/// unscaled. Rune draws with `f32`, so a canvas millions of points from its origin loses
/// precision. An app that large moves its origin. Every pan rebuilds the view, as any change of
/// state does.
///
/// # Slots
///
/// The pane takes `key` (the scope), `role`, `label`, `focusable`, `clip_soft`, `cursor`,
/// `pointer_buttons`, `on_drag`, touch drags at once, `on_wheel`, `on_magnify` and `on_key`. Add a
/// key handler with [`El::chain_on_key`], which keeps the pane's. The plane sits in an element
/// keyed `scope/plane`, which takes its absolute place, `unmirrored`, `origin`, `scale` and
/// [`El::instant_changes`]. So everything on the plane changes at once, and what should glide or
/// fade there takes [`El::animated_changes`]. An item takes its key and
/// [`El::chain_on_focus_within_change`], which keeps a handler the app set first.
///
/// # Differences from vercel
///
/// - A primary drag that starts on an item with no press of its own pans too. Vercel's examples
///   pan from the surface alone.
/// - Holding Space doesn't turn a drag on an item into a pan. The middle button, the wheel and two
///   fingers pan over items.
/// - An item reveals itself for the keyboard alone. Vercel's examples reveal on every focus, a
///   press's too.
/// - The grab cursor shows over the pane at rest. Vercel sets `data-panning` while it pans, for
///   the app to style.
/// - Left out, as in [`ui_behaviors::viewport`]: the reason for a change and its refusal, and the
///   browser's find in page.
pub struct Viewport<S> {
    wiring: Wiring<S>,
    padding: Option<Padding>,
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), Model>,
    message: MessageWords<S>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            message: self.message.clone(),
        }
    }
}

const PLANE: &str = "plane";

impl<S: 'static> Viewport<S> {
    /// `scope` keys the pane, unique in the window. Build `lens` with `lens!(App => view)`. A debug
    /// build panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or
    /// `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, (), Model>) -> Self {
        Viewport {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                message: Rc::new(|_, zoom| words(zoom)),
            },
            padding: None,
        }
    }

    /// The words a reader hears for a new zoom, where 1.5 is 150%. Default: vercel's English,
    /// "Zoom 150%". Empty words say nothing.
    pub fn message(mut self, words: impl Fn(&S, f64) -> String + 'static) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// What [`Viewport::item`] and [`Viewport::fit`] keep clear inside the pane's edges. Give a
    /// side more where the app draws something over it, such as a toolbar, so that a focused item
    /// doesn't end up behind it. Default: vercel's, [`Padding::REVEAL`] for an item and
    /// [`Padding::FIT`] for a fit.
    pub fn padding(mut self, padding: Padding) -> Self {
        self.padding = Some(padding);
        self
    }

    /// The pane named `label`, showing `plane`. The app sizes the pane, and places each item in
    /// `plane` at its own place on the canvas. `cx` pins `S` to the view's root state.
    pub fn view(&self, s: &S, _cx: &Cx<S>, label: &str, plane: El) -> El {
        let keys = self.wiring.keys;
        let (_, view) = (self.wiring.lens.read)(s);
        let at = view.to_pane(Point::default());
        let plane = el()
            .key(keys.part(PLANE))
            .absolute(at.x as f32, at.y as f32)
            .unmirrored()
            .origin(0.0, 0.0)
            .scale(view.zoom() as f32)
            .instant_changes()
            .child(plane);
        let (drag, wheel) = (self.wiring.clone(), self.wiring.clone());
        let (pinch, key) = (self.wiring.clone(), self.wiring.clone());
        el().key(keys.owner())
            .role("group")
            .label(label)
            .focusable(true)
            .clip_soft(0.0)
            .cursor(Cursor::Grab)
            .pointer_buttons([PointerButton::Middle])
            .touch_drags_at_once()
            .on_drag(move |s: &mut S, d: &mut Drag, _: &mut Tx| drag.drag(s, d))
            .on_wheel(move |s: &mut S, ev: WheelEvent, _: &mut Tx| wheel.wheel(s, &ev))
            .on_magnify(move |s: &mut S, ev: MagnifyEvent, _: &mut Tx| pinch.magnify(s, &ev))
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, ev, tx))
            .child(plane)
    }

    /// Keys an item on the plane, or a control in one, so that keyboard focus in it brings it into
    /// view. An item larger than the pane shows its middle, and then what has focus in it. `key` is
    /// unique in the window, and an element a widget keyed keeps the widget's.
    pub fn item(&self, key: &str, el: El) -> El {
        let (wiring, item) = (self.wiring.clone(), key.to_owned());
        let padding = self.padding.unwrap_or(Padding::REVEAL);
        el.key(key)
            .chain_on_focus_within_change(move |_: &mut S, focused, tx: &mut Tx| {
                if focused && tx.focus_visible() {
                    wiring.reveal(item.clone(), padding, None, tx);
                }
            })
    }

    /// Shows `content`, a rect on the canvas, whole and centered, no larger than 100%. It runs
    /// after the handler that calls it, once Rune gives the pane's size, so `S` still holds the
    /// viewport as it was until then. A pane that isn't laid out yet changes nothing.
    pub fn fit(&self, content: Rect, tx: &mut Tx) {
        let padding = self.padding.unwrap_or(Padding::FIT);
        let lens = self.wiring.lens;
        self.wiring.read_pane(tx, move |s, pane, _| {
            (lens.split)(s).1.fit(content, pane, padding, 1.0);
        });
    }

    /// Multiplies the zoom by `factor` about the pane's center, for the app's buttons: 1.25 and
    /// 0.8 match the keys. A reader hears the new zoom. It runs after the handler that calls it,
    /// as [`Viewport::fit`] does.
    pub fn zoom_by(&self, factor: f64, tx: &mut Tx) {
        self.wiring.zoom(move |view| view.zoom() * factor, tx);
    }
}

impl<S: 'static> Wiring<S> {
    fn drag(&self, s: &mut S, d: &mut Drag) {
        let [x, y] = d.data_xy();
        let (dx, dy) = (d.dx - x, d.dy - y);
        d.set_data_xy([d.dx, d.dy]);
        let (_, view) = (self.lens.split)(s);
        view.pan_by(f64::from(dx), f64::from(dy));
    }

    /// Vercel's wheel: a turn away from the user zooms in, by at most `exp(0.5)` per event.
    fn wheel(&self, s: &mut S, ev: &WheelEvent) -> bool {
        let (_, view) = (self.lens.split)(s);
        if ev.mods.cmd || ev.mods.ctrl {
            let factor = (f64::from(ev.dy).clamp(-50.0, 50.0) * 0.01).exp();
            view.zoom_to(view.zoom() * factor, Point::from_f32([ev.x, ev.y]));
        } else {
            view.pan_by(f64::from(ev.dx), f64::from(ev.dy));
        }
        true
    }

    fn magnify(&self, s: &mut S, ev: &MagnifyEvent) -> bool {
        let (_, view) = (self.lens.split)(s);
        let zoom = view.zoom() * (1.0 + f64::from(ev.delta));
        view.zoom_to(zoom, Point::from_f32([ev.x, ev.y]));
        true
    }

    /// The key's answer can't wait for the pane's size, so a copy tells whether the key is the
    /// viewport's and the zoom it asks for.
    fn key(&self, s: &S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let mut view = *(self.lens.read)(s).1;
        if !view.on_key(&press, Rect::default()) {
            return false;
        }
        let zoom = view.zoom();
        self.zoom(move |_| zoom, tx);
        true
    }

    fn zoom(&self, to: impl FnOnce(&Model) -> f64 + 'static, tx: &mut Tx) {
        let wiring = self.clone();
        self.read_pane(tx, move |s, pane, tx| {
            let (_, view) = (wiring.lens.split)(s);
            if !view.zoom_to(to(view), pane.center()) {
                return;
            }
            let zoom = view.zoom();
            tx.announce((wiring.message)(s, zoom), LiveRegion::Polite);
        });
    }

    /// Hands `f` the pane in its own points, after the handler and before the next input's.
    fn read_pane(&self, tx: &mut Tx, f: impl FnOnce(&mut S, Rect, &mut Tx) + 'static) {
        tx.read_layout(self.keys.owner(), move |s: &mut S, pane, tx: &mut Tx| {
            if let Some([_, _, w, h]) = pane {
                f(s, Rect::from_xywh_f32([0.0, 0.0, w, h]), tx);
            }
        });
    }

    /// A read gives the last frame's places. So the first look, without `left`, asks for one more
    /// in the next frame, for an item the focus's own commit mounted or moved, and for focus that
    /// Rune scrolls to inside the item. That one gives way to whatever changed the viewport since
    /// the first left it.
    fn reveal(&self, item: String, padding: Padding, left: Option<Model>, tx: &mut Tx) {
        let wiring = self.clone();
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
            let (_, view) = (wiring.lens.split)(s);
            if left.is_some_and(|left| left != *view) {
                return;
            }
            wiring.show(view, elements, &item, padding);
            if left.is_none() {
                wiring.reveal(item, padding, Some(*view), tx);
            }
        });
    }

    /// Brings the item into view, and then what has focus in it. Without focus in it, nothing.
    fn show(&self, view: &mut Model, elements: &[ElementInfo], item: &str, padding: Padding) {
        let keyed =
            |key: &str| (elements.iter()).find(|e| !e.exiting && e.key.as_deref() == Some(key));
        let plane = self.keys.part(PLANE);
        let found = (keyed(self.keys.owner()), keyed(&plane), keyed(item));
        let (Some(pane), Some(plane), Some(item)) = found else {
            return;
        };
        let within = |e: &&ElementInfo| e.path == item.path || holds(&item.path, &e.path);
        let Some(focused) = elements.iter().filter(within).find(|e| e.focused) else {
            return;
        };
        let [_, _, w, h] = pane.target;
        let pane = Rect::from_xywh_f32([0.0, 0.0, w, h]);
        let (shown, focused) = (on_canvas(item, plane), on_canvas(focused, plane));
        view.reveal(shown, pane, padding);
        // Focus outside the item's box is in a scroll area there, which Rune scrolls next.
        if focused.intersects(shown) {
            view.reveal(focused, pane, padding);
        }
    }
}

/// Where `e` is on the canvas, from where layout puts it in `plane`. `target` leaves out every
/// scale and scroll, and is where an element that glides will land. `scrolled` counts a scroll in
/// the plane as drawn, at the plane's scale.
fn on_canvas(e: &ElementInfo, plane: &ElementInfo) -> Rect {
    let [x, y, w, h] = e.target;
    let [left, top, _, _] = plane.target;
    let scrolled = |axis: usize| (e.scrolled[axis] - plane.scrolled[axis]) / plane.scale;
    Rect::from_xywh_f32([x - left - scrolled(0), y - top - scrolled(1), w, h])
}

fn words(zoom: f64) -> String {
    format!("Zoom {}%", js::number((zoom * 100.0).round()))
}
