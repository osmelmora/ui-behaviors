use std::rc::Rc;

use rune::{Cx, Drag, El, ElementInfo, KeyEvent, Phase, Transition, Tx, el};
use ui_behaviors::LayoutDirection;
use ui_behaviors::drawer::{
    self as model, Layout, PhysicalSide, Pointer, Release, SnapPoint, SnapReason, Step,
};
use ui_behaviors::geometry::Point;
use ui_behaviors::popup::{CloseReason, Input};

use crate::dialog::{self, Dialog, Surface};
use crate::keys::{self, Keys};
use crate::layer::{self, Layer, Window};
use crate::lens::Lens;
use crate::popup::TriggerView;
use crate::tooltip::Tooltip;

type OnSnap<S> = Rc<dyn Fn(&mut S, SnapPoint, SnapReason, &mut Tx)>;

/// A drawer's state in the app: the [`model::Drawer`] and the sizes the view last measured.
pub struct DrawerState {
    model: model::Drawer,
    room: Option<[f32; 2]>,
    size: Option<[f32; 2]>,
}

impl DrawerState {
    /// Wraps `model`, with nothing measured yet.
    pub fn new(model: model::Drawer) -> Self {
        DrawerState {
            model,
            room: None,
            size: None,
        }
    }

    /// The model, read-only. Move it with [`Drawer::set_snap_point`].
    pub fn model(&self) -> &model::Drawer {
        &self.model
    }

    fn layout(&self, dir: LayoutDirection) -> Option<Layout> {
        let side = self.model.side().physical(dir);
        let along = |[w, h]: [f32; 2]| f64::from(if side.is_vertical() { h } else { w });
        Some(Layout {
            side,
            room: along(self.room?),
            size: along(self.size?),
        })
    }
}

/// A drawer: a [`Dialog`] that comes in from an edge of the window, rests on snap points, and
/// follows a drag along its axis. A cheap descriptor: build it where needed.
///
/// While open it is a `dialog` against its edge ([`model::Side`], with start and end following
/// [`Layer::rtl`]), stretched along that edge and as deep as the kit's surface. It shows as
/// much of itself as its snap point says, and the rest sits past the window's edge. Its content
/// is built with its own [`Layer`] level, as a dialog's is: [`Layer::title`] names it
/// (required) and [`Layer::description`] describes it. Everything a [`Dialog`] does with focus,
/// Escape, an outside press and its trigger, a modal drawer does. A drawer made
/// [non-modal](Drawer::modal) leaves the page usable: focus opens on the drawer itself, Tab
/// runs on into the page, an outside press leaves it open, Escape closes it only while focus
/// is inside, and focus returns to the trigger.
///
/// A mouse drag on the drawer moves it once the pointer travels 4 points along its axis, by
/// vercel's rules ([`ui_behaviors::drawer`]): a release on a snap point's side settles there,
/// a release past the smallest one or a fling toward the edge dismisses it, and a fling may
/// pass snap points. Each new resting snap point goes to
/// [`on_snap_change`](Drawer::on_snap_change). A swipe is a dismissal the app can refuse
/// ([`dismissible`](Drawer::dismissible)): the drawer then holds back as the pointer pulls and
/// comes back to its smallest snap point, and
/// [`on_dismiss_refused`](Drawer::on_dismiss_refused) hears [`CloseReason::Swipe`]. A drag
/// Rune cancels (Escape, the window losing focus) puts it back, and that Escape goes no
/// further, so the drawer stays open. A press on a control in the
/// content is the control's: Rune gives it no drag. The [handle](Drawer::handle) moves it
/// between snap points without a drag.
///
/// Focus that comes to rest with its ring on another control in it, moved by a key, by
/// assistive technology or by the app's code, moves it to the smallest snap point that shows
/// the control when its snap point leaves the control unshown, else to its largest
/// ([`model::Drawer::reveal`]), with [`SnapReason::Focus`]. Rune tells no element of focus
/// moving between two of its descendants, so the window's poll finds the move and the drawer
/// moves on the frame after. A key the drawer hears asks for that poll's frame. A move by
/// assistive technology or the app's code asks for none, so it waits for the window's next
/// frame. A key that moves no focus moves nothing, and a snap point the app
/// set stands. Nor does focus with no ring: a pointer's press brings focus without one, as does
/// the app's `Tx::focus` with `ring: false`. Nor does a move while a press or a drag holds the
/// drawer. Rune names a control with no key only by its place among its siblings, so a move
/// between two such controls goes unseen.
///
/// Popups built in its content nest in it, another drawer too: Escape closes the topmost.
///
/// The library sets the surface's `on_key`, `on_drag` and `on_layout`, and its position, and
/// the handle's `on_press`, `on_key` and `on_drag`.
///
/// Where this differs from vercel, beyond [`ui_behaviors::drawer`]: Rune doesn't say whether a
/// drag is a mouse's or a finger's, so every drag waits for a mouse's 4 points, and a finger
/// drags only where Rune hands its drag to the surface. The drawer moves to where it rests on
/// Rune's own spring, not vercel's. The drawer tells the machine of no scroll area, so a scroll
/// area in its content doesn't take a drag first: Rune reports a scroll viewport's offset only
/// to a callback that can't change the app's state.
pub struct Drawer<S> {
    dialog: Dialog<S>,
    window: Window<S>,
    lens: Lens<S, (), DrawerState>,
    snapped: Option<OnSnap<S>>,
}

impl<S: 'static> Drawer<S> {
    /// `scope` keys the trigger and prefixes the drawer's keys; unique in the window. `lens`
    /// reaches the drawer's [`DrawerState`]. Modal unless told otherwise.
    pub fn new(scope: &'static str, window: Window<S>, lens: Lens<S, (), DrawerState>) -> Self {
        let dialog = Dialog::drawer(scope, window, true).on_opened(move |s: &mut S, popup, _| {
            (lens.split)(s).1.model.open(popup);
            (window.write)(s).tick_on_focus_moves(Keys::new(scope).id());
        });
        Drawer {
            dialog,
            window,
            lens,
            snapped: None,
        }
    }

    /// `false` leaves the page usable beside it ([`model::policy`]). Default: `true`.
    pub fn modal(mut self, modal: bool) -> Self {
        self.dialog = self.dialog.drawer_modal(modal);
        self
    }

    /// The kit's trigger. Default: the name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.dialog = self.dialog.trigger(render);
        self
    }

    /// The kit's drawer box (fill, padding, and its depth from the edge); the content goes
    /// inside it.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.dialog = self.dialog.surface(render);
        self
    }

    /// The drawer's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.dialog = self.dialog.transition(transition);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.dialog = self.dialog.tooltip(tooltip);
        self
    }

    /// Whether the user may dismiss it now (Escape, an outside press, a swipe), read from the
    /// app's state at each attempt and at each move of a drag. Default: always.
    pub fn dismissible(mut self, dismissible: impl Fn(&S) -> bool + 'static) -> Self {
        self.dialog = self.dialog.dismissible(dismissible);
        self
    }

    /// Called with each dismissal the app refused, a swipe's too, to say why.
    pub fn on_dismiss_refused(
        mut self,
        refused: impl Fn(&mut S, CloseReason, &mut Tx) + 'static,
    ) -> Self {
        self.dialog = self.dialog.on_dismiss_refused(refused);
        self
    }

    /// Called with each new snap point it rests on, and why: a swipe, the handle, focus, or
    /// [`Drawer::set_snap_point`].
    pub fn on_snap_change(
        mut self,
        snapped: impl Fn(&mut S, SnapPoint, SnapReason, &mut Tx) + 'static,
    ) -> Self {
        self.snapped = Some(Rc::new(snapped));
        self
    }

    /// The trigger, to place in the page or in another popup's content. While open, the drawer
    /// goes into `layer`, its content built by `content` with the drawer's own level.
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        name: &str,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> El {
        let within = layer.within();
        let dir = layer.direction();
        let open = layer.overlays(s).is_open(self.dialog.keys().id());
        let trigger = self.dialog.trigger_view(s, name, layer, open);
        if let Some(Surface {
            el: surface,
            mut level,
        }) = self.dialog.surface_view(s, cx, layer, content)
        {
            let answer = self.wiring(s, dir);
            let ticker = layer::ticker(self.window, s, self.dialog.keys(), move |s, tx| {
                answer.reveal_focus(s, tx);
            });
            if let Some(ticker) = ticker {
                level.overlay(ticker);
            }
            let sheet = self.placed(s, surface, dir);
            let host = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
            let host = measure_without_spring(host, self.lens, |state| &mut state.room);
            match self.dialog.is_modal() {
                true => layer.push_modal(host.child(self.dialog.modal(sheet, within)), level),
                false => layer.push_nonmodal(host.child(sheet), level),
            }
        }
        trigger
    }

    /// The drawer's handle, in its content: a `button` named `name` that controls the drawer.
    /// A press moves to the next larger snap point and from the largest to the smallest.
    /// Return and Space press it. The arrows along the axis step one snap point out from the
    /// edge or back without wrapping, and Home and End go to the smallest and the largest, as
    /// vercel's handle. A drag on it moves the drawer. `look` is the kit's grabber; `layer` is
    /// the drawer's level.
    pub fn handle(&self, s: &S, layer: &Layer<S>, name: &str, look: El) -> El {
        let keys = self.dialog.keys();
        let dir = layer.direction();
        let side = self.state(s).model.side().physical(dir);
        let wiring = self.wiring(s, dir);
        let (press, key, drag) = (wiring.clone(), wiring.clone(), wiring);
        look.key(keys.part(HANDLE))
            .role("button")
            .label(name)
            .focusable(true)
            .controls(keys.popup())
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                press.step(s, Step::Cycle, SnapReason::HandlePress, tx);
            })
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    let step =
                        keys::press(ev, tx).and_then(|press| model::handle_step(&press, side));
                    if let Some(step) = step {
                        key.step(s, step, SnapReason::HandleKey, tx);
                    }
                    step.is_some()
                },
            ))
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag.drag(s, d, tx))
    }

    /// For a Rune handler of the app's: `Input::Close(CloseReason::Programmatic)` from a Close
    /// button in the content, `Input::Open(Opener::Programmatic)` from a menu item. An open
    /// nests where the trigger was last laid out, else at the page.
    ///
    /// [`Opener::Programmatic`]: ui_behaviors::popup::Opener::Programmatic
    pub fn dispatch(&self, s: &mut S, input: Input, tx: &mut Tx) {
        self.dialog.dispatch(s, input, tx);
    }

    /// Moves it to `point` from the app's own code, with [`SnapReason::Programmatic`]. While
    /// closed, it opens there next. Returns whether the selected snap point changed; when it
    /// didn't, nothing is called.
    pub fn set_snap_point(&self, s: &mut S, point: SnapPoint, tx: &mut Tx) -> bool {
        let popup = self.dialog.popup(s);
        let changed = (self.lens.split)(s).1.model.set_snap_point(&popup, point);
        if let (true, Some(snapped)) = (changed, &self.snapped) {
            snapped(s, point, SnapReason::Programmatic, tx);
        }
        changed
    }

    fn state<'s>(&self, s: &'s S) -> &'s DrawerState {
        (self.lens.read)(s).1
    }

    fn wiring(&self, s: &S, dir: LayoutDirection) -> Rc<Wiring<S>> {
        Rc::new(Wiring {
            dialog: self.dialog.wiring(self.dialog.trigger_level(s)),
            keys: self.dialog.keys(),
            lens: self.lens,
            snapped: self.snapped.clone(),
            dir,
        })
    }

    fn placed(&self, s: &S, surface: El, dir: LayoutDirection) -> El {
        let state = self.state(s);
        let side = state.model.side().physical(dir);
        let popup = self.dialog.popup(s);
        let hidden = state
            .layout(dir)
            .and_then(|layout| Some(layout.size - state.model.extent(&popup, &layout)?))
            .unwrap_or(0.0);
        let Point { x, y } = side.shift(hidden);
        let (zero, free) = (Some(0.0), None);
        let (left, top, right, bottom) = match side {
            PhysicalSide::Top => (zero, zero, zero, free),
            PhysicalSide::Bottom => (zero, free, zero, zero),
            PhysicalSide::Left => (zero, zero, free, zero),
            PhysicalSide::Right => (free, zero, zero, zero),
        };
        let drag = self.wiring(s, dir);
        let surface = surface
            .unmirrored()
            .pin(left, top, right, bottom)
            .offset(x as f32, y as f32)
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag.drag(s, d, tx));
        measure_without_spring(surface, self.lens, |state| &mut state.size)
    }
}

const HANDLE: &str = "handle";

fn measure_without_spring<S: 'static>(
    el: El,
    lens: Lens<S, (), DrawerState>,
    size: fn(&mut DrawerState) -> &mut Option<[f32; 2]>,
) -> El {
    el.on_layout_tx(move |s: &mut S, [_, _, w, h], tx: &mut Tx| {
        *size((lens.split)(s).1) = Some([w, h]);
        tx.instant();
    })
}

fn reach(side: PhysicalSide, drawer: [f32; 4], control: [f32; 4]) -> f64 {
    let ([dx, dy, dw, dh], [cx, cy, cw, ch]) = (drawer, control);
    f64::from(match side {
        PhysicalSide::Bottom => cy + ch - dy,
        PhysicalSide::Top => dy + dh - cy,
        PhysicalSide::Right => cx + cw - dx,
        PhysicalSide::Left => dx + dw - cx,
    })
}

struct Wiring<S> {
    dialog: Rc<dialog::Wiring<S>>,
    keys: Keys,
    lens: Lens<S, (), DrawerState>,
    snapped: Option<OnSnap<S>>,
    dir: LayoutDirection,
}

impl<S: 'static> Wiring<S> {
    fn drag(&self, s: &mut S, d: &Drag, tx: &mut Tx) {
        let popup = self.dialog.popup(s);
        let dismissible = self.dialog.dismissible_now(s);
        let (now, at) = (tx.clock(), Point::from_f32(d.window_point()));
        let state = (self.lens.split)(s).1;
        let Some(layout) = state.layout(self.dir) else {
            return;
        };
        let model = &mut state.model;
        match d.phase {
            Phase::Down => model.press(&popup, at, now, Pointer::Mouse, &layout),
            Phase::Move => {
                model.drag_to(&popup, at, now, None, &layout, dismissible);
            }
            Phase::Up if d.cancelled() => model.cancel(&popup),
            Phase::Up => {
                let released = model.release(&popup, now, &layout, dismissible);
                self.released(s, released, tx);
            }
        }
    }

    /// The release read whether the app allowed a dismissal, and that answer stands even when
    /// the app changes it as it hears of a new snap point.
    fn released(&self, s: &mut S, released: Release, tx: &mut Tx) {
        let (point, changed, dismissible) = match released {
            Release::Still => return,
            Release::Rest { point, changed } => (point, changed, None),
            Release::Dismiss => return self.dialog.dismiss_as(s, CloseReason::Swipe, true, tx),
            Release::Refused { point, changed } => (point, changed, Some(false)),
        };
        if changed {
            self.snapped(s, point, SnapReason::Swipe, tx);
        }
        if let Some(dismissible) = dismissible {
            self.dialog
                .dismiss_as(s, CloseReason::Swipe, dismissible, tx);
        }
    }

    fn step(&self, s: &mut S, step: Step, reason: SnapReason, tx: &mut Tx) {
        let popup = self.dialog.popup(s);
        let state = (self.lens.split)(s).1;
        let Some(layout) = state.layout(self.dir) else {
            return;
        };
        if let Some(point) = state.model.step(&popup, step, &layout) {
            self.snapped(s, point, reason, tx);
        }
    }

    /// Focus came to rest on another element inside the drawer, as the window's poll found it
    /// ([`Overlays::tick_on_focus_moves`]): moves the drawer to show the control that has it,
    /// when the drawer leaves part of itself unshown.
    ///
    /// [`Overlays::tick_on_focus_moves`]: ui_behaviors::Overlays::tick_on_focus_moves
    fn reveal_focus(self: &Rc<Self>, s: &mut S, tx: &mut Tx) {
        let popup = self.dialog.popup(s);
        let state = (self.lens.read)(s).1;
        let Some(layout) = state.layout(self.dir) else {
            return;
        };
        let shown = state.model.extent(&popup, &layout);
        if shown.is_none_or(|shown| shown >= layout.size) {
            return;
        }
        let wiring = Rc::clone(self);
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
            wiring.reveal(s, elements, tx);
        });
    }

    fn reveal(&self, s: &mut S, elements: &[ElementInfo], tx: &mut Tx) {
        let live = |e: &&ElementInfo| !e.exiting;
        let surface = self.keys.popup();
        let drawer = elements
            .iter()
            .filter(live)
            .find(|e| e.key.as_deref() == Some(&surface));
        // Rune shows no ring on focus a pointer press brings.
        let ringed = elements
            .iter()
            .filter(live)
            .find(|e| e.focused && e.focus_visible);
        let (Some(drawer), Some(focused)) = (drawer, ringed) else {
            return;
        };
        let inside = focused.path.strip_prefix(drawer.path.as_str());
        if !inside.is_some_and(|rest| rest.starts_with('/')) {
            return;
        }
        let popup = self.dialog.popup(s);
        let state = (self.lens.split)(s).1;
        let Some(layout) = state.layout(self.dir) else {
            return;
        };
        let reach = reach(layout.side, drawer.target, focused.target);
        if let Some(point) = state.model.reveal(&popup, reach, &layout) {
            self.snapped(s, point, SnapReason::Focus, tx);
        }
    }

    fn snapped(&self, s: &mut S, point: SnapPoint, reason: SnapReason, tx: &mut Tx) {
        if let Some(snapped) = &self.snapped {
            snapped(s, point, reason, tx);
        }
    }
}
