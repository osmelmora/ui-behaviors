use std::rc::Rc;

use rune::{Cx, El, HasPopup, Key, KeyEvent, Transition, Tx};
use ui_behaviors::Direction;
use ui_behaviors::overlay::{Edge, Within};
use ui_behaviors::popup::{Change, CloseReason, Input, Opener, OpeningKey, PopupKind, PopupPolicy};

use crate::keys::Keys;
use crate::layer::{self, EscapeAt, Layer, OnKey, Window};
use crate::popup::{self, Placement, RenderTrigger, ReturnTo, Spot, TriggerView};
use crate::tooltip::{self, Tooltip};

/// A popover: a trigger button and, while open, a `dialog` anchored to it. A cheap descriptor.
///
/// Non-modal by default:
/// - A press, Space or Return on the trigger toggles it.
/// - Focus opens on its first Tab stop, else on the popover itself, unless
///   [`Popover::initial_focus`] names where it goes.
/// - Tab runs trigger, popover, then what follows the trigger, and closes it on the way out.
///   Shift-Tab from its first stop returns to the trigger, and Shift-Tab from the trigger
///   closes it and moves to what comes before the trigger.
/// - Escape closes it and returns focus to the trigger.
/// - Focus leaving it closes it on the next frame: Tab out, or a press elsewhere, which goes
///   through to what was pressed. A press elsewhere that moves no focus (on a
///   `preserve_focus_on_press` control) closes it too, and focus goes back to the trigger.
/// - Window blur leaves it open.
///
/// **When its content changes.** When the control with focus leaves or turns disabled, focus goes
/// to the next Tab stop left in the popover, else to the popover itself, which stays open. From
/// the popover itself, Tab goes on past the trigger and closes it, and Shift-Tab goes back to the
/// trigger, as vercel's do. Where this reads wrong:
///
/// - A key handler in the content, on a control or on the content itself, that takes Tab and
///   removes the control with focus closes the popover: the library hears that Tab before the
///   handler, and reads the move it makes as Tab leaving, since Rune can't tell what moved
///   focus. The app's key preview on the surface ([`Popover::surface`]) may take it, and the
///   popover stays open.
/// - Rune drops focus, and the popover closes, when the control is made hidden or inert, or with
///   [`Cx::no_focus_rescue`](rune::Cx::no_focus_rescue) in the view.
/// - A Tab that begins a key sequence of the app's keymap, such as `tab x`, waits in Rune's keymap.
///   When the sequence runs out, Rune replays it past every key preview, and the library hears it
///   only as it bubbles to the surface. Replayed from a text field, which keeps Tab from its
///   ancestors, it moves focus to the popover itself, which stays open.
///
/// **What counts as inside.** Rune tells the library when focus is anywhere in the popover's
/// surface, keyed or not. That is inside, and so are its trigger and any popup open inside it
/// (a Select's list). Focus anywhere else is outside, however the element is keyed. These cases
/// still reads wrong: a text field should be wrapped with [`Layer::field`]. A raw field's
/// Escape goes past the popover. At the page level it only blurs the field, and the popover
/// then closes without taking focus back. Inside a modal it reaches the modal's own dismissal,
/// which closes the topmost popup open above the modal first: this popover, with focus back on
/// its trigger.
///
/// A press counts as inside when it goes to the surface or the trigger, or to a popup open
/// inside it, as Rune's hit test finds it on the frame the user saw. So a control drawn over
/// the trigger takes the press, and it is outside. Rune sees only a button that goes down
/// while none is held: a second button pressed during a press or a drag closes nothing.
///
/// [`Popover::modal`] makes it Rune's modal instead: Tab is trapped, the page is inert, and an
/// outside press closes it and reaches nothing.
///
/// The library sets the surface's `on_key`, `on_hover_change`, focus-within callback and
/// `on_any_press`, and a data value on the surface and the trigger that its hit test reads.
pub struct Popover<S> {
    keys: Keys,
    window: Window<S>,
    modal: bool,
    trigger: RenderTrigger<S>,
    surface: Rc<dyn Fn(&S) -> El>,
    placement: Placement,
    transition: Option<Transition>,
    tooltip: Option<Tooltip<S>>,
    initial_focus: Option<InitialFocus<S>>,
    label: Option<Label<S>>,
}

type InitialFocus<S> = Rc<dyn Fn(&mut S, &mut Tx) -> Option<String>>;
type Label<S> = Rc<dyn Fn(&S) -> String>;

impl<S: 'static> Popover<S> {
    /// `scope` keys the trigger and prefixes the popover's keys; unique in the window.
    pub fn new(scope: &'static str, window: Window<S>) -> Self {
        Popover {
            keys: Keys::new(scope),
            window,
            modal: false,
            trigger: Rc::new(|_, t| rune::text(t.name.to_owned())),
            surface: Rc::new(|_| rune::col()),
            placement: Placement::default(),
            transition: None,
            tooltip: None,
            initial_focus: None,
            label: None,
        }
    }

    /// `true` opens it as Rune's modal: Tab is trapped, the page is inert, and an outside press
    /// closes it and reaches nothing. Default: `false`.
    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    /// The kit's trigger. Default: the name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's popover box; the content goes inside it. Give it some area of its own: Rune
    /// can't focus an element with no area, and an empty popover rests focus on its box.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// Where the popover sits against its trigger. Default: below it, start-aligned, 4 points away.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The popover's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Where focus goes as it opens, as vercel's `initialFocus`: the key `target` returns, once
    /// that element shows, in place of the first Tab stop. `target` runs in the transaction that
    /// opens it, so it may change the state the content shows, as a date picker turns its
    /// calendar. `None` keeps the default. Tab, Shift-Tab and the edges work as without it.
    pub fn initial_focus(
        mut self,
        target: impl Fn(&mut S, &mut Tx) -> Option<String> + 'static,
    ) -> Self {
        self.initial_focus = Some(Rc::new(target));
        self
    }

    /// The popover's accessible name, in place of the trigger's: for a trigger whose name
    /// carries a value, as a date picker's does.
    pub fn label(mut self, label: impl Fn(&S) -> String + 'static) -> Self {
        self.label = Some(Rc::new(label));
        self
    }

    /// The trigger, to place in the page or a popup's content. While open the popover goes
    /// into `layer`, its content built by `content` with the popover's own level.
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        name: &str,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> El {
        let within = layer.within();
        let open = layer.overlays(s).is_open(self.keys.id());
        let trigger =
            popup::button_trigger(&self.trigger, s, self.keys, name, open, HasPopup::Dialog);
        let tooltip = self.tooltip.as_ref();
        let trigger = tooltip::place_trigger(trigger, s, layer, self.keys, tooltip);
        let trigger = layer::press_zone(trigger, self.keys.id(), within);
        let wiring = self.wiring(within);
        if open {
            let on_key = wiring.clone().on_key();
            let mut inner = layer.nest(self.keys.id(), on_key.clone());
            let body = content(s, cx, &mut inner);
            let surface = self.popover(s, body, on_key, &wiring);
            let surface = layer::press_zone(surface, self.keys.id(), within);
            if self.modal {
                layer.push_modal(surface, inner);
            } else {
                // A press on neither the surface nor the trigger closes it, even one that
                // moves no focus.
                let surface = layer::sees_presses(surface, self.window, self.keys.id());
                layer.push_nonmodal(surface, inner);
            }
        }
        let on_press = wiring.clone();
        trigger
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let by = if tx.by_keys() {
                    Opener::Keyboard(OpeningKey::Space)
                } else {
                    Opener::Press
                };
                on_press.toggle(s, by, tx)
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.trigger_key(s, ev, tx))
    }

    /// For a Rune handler of the app's: open or close it. An open nests where the trigger was
    /// last laid out, else at the page.
    pub fn dispatch(&self, s: &mut S, input: Input, tx: &mut Tx) {
        let within = (self.window.read)(s)
            .site(self.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.wiring(within).apply(s, input, tx);
    }

    fn policy(&self) -> PopupPolicy {
        if self.modal {
            PopupPolicy::modal_popover()
        } else {
            PopupPolicy::preset(PopupKind::Popover)
        }
    }

    fn wiring(&self, within: Within) -> Rc<Wiring<S>> {
        Rc::new(Wiring {
            keys: self.keys,
            modal: self.modal,
            initial_focus: self.initial_focus.clone(),
            spot: Spot {
                window: self.window,
                id: self.keys.id(),
                policy: self.policy(),
                within,
            },
        })
    }

    fn popover(&self, s: &S, body: El, on_key: OnKey<S>, wiring: &Rc<Wiring<S>>) -> El {
        let keys = self.keys;
        let Placement { side, align, gap } = self.placement;
        let surface = (self.surface)(s).key(keys.popup()).role("dialog");
        let surface = match &self.label {
            Some(label) => surface.label(label(s)),
            None => surface.labelled_by(keys.owner()),
        };
        let surface = surface
            .focusable(true)
            .tab_index(-1)
            .anchored_fit(keys.owner(), side, align, gap)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx));
        let surface = crate::layer::polls_when_focus_moves(surface);
        let surface = match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        };
        if self.modal {
            let on_dismiss = wiring.clone();
            return popup::modal(surface.child(body), wiring.spot, move |s, reason, tx| {
                on_dismiss.apply(s, Input::Close(reason), tx)
            });
        }
        let Spot { window, id, .. } = wiring.spot;
        let surface = surface.on_hover_change(move |s: &mut S, over: bool, tx: &mut Tx| {
            (window.write)(s).pointer_over(id, over, tx.clock());
            tx.live_only();
        });
        popup::flow_surface(surface, window, keys, body, keys.owner())
    }
}

struct Wiring<S> {
    keys: Keys,
    modal: bool,
    initial_focus: Option<InitialFocus<S>>,
    spot: Spot<S>,
}

impl<S: 'static> Wiring<S> {
    fn on_key(self: Rc<Self>) -> OnKey<S> {
        Rc::new(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Spot { window, id, .. } = self.spot;
            (window.write)(s).heard_key(id, tx.clock());
            if ev.key != Key::Escape {
                return false;
            }
            if layer::escape_at(window, Within::popup(id), s, ev, tx) == EscapeAt::LeftToLevel {
                self.apply(s, Input::Close(CloseReason::Escape), tx);
            }
            true
        })
    }

    fn apply(&self, s: &mut S, input: Input, tx: &mut Tx) {
        let change = popup::transact(s, tx.clock(), self.spot, |_, popup| popup.apply(input));
        if let Some(Change::Opened { visible, .. }) = change
            && let Some(target) = self.initial_focus.as_ref().and_then(|target| target(s, tx))
        {
            return tx.focus_when_shown(target, visible);
        }
        match change {
            Some(Change::Opened { visible, .. }) if !self.modal => {
                self.enter_through_start_edge(tx, visible)
            }
            change => {
                let to = ReturnTo::Trigger(self.keys.owner());
                popup::carry_return(tx, to, self.spot.policy, change)
            }
        }
    }

    fn enter_through_start_edge(&self, tx: &mut Tx, visible: bool) {
        tx.focus_when_shown(self.keys.edge(Edge::Start), visible);
    }

    fn toggle(&self, s: &mut S, by: Opener, tx: &mut Tx) {
        tooltip::hide_and_hold_hover_off(self.spot.window, self.keys.owner(), s, tx);
        let input = match (self.spot.window.read)(s).is_open(self.spot.id) {
            true => Input::Close(CloseReason::TriggerPress),
            false => Input::Open(by),
        };
        self.apply(s, input, tx);
    }

    fn trigger_key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if popup::is_return(ev, tx) {
            self.toggle(s, Opener::Keyboard(OpeningKey::Enter), tx);
            return true;
        }
        if self.modal {
            return false;
        }
        popup::flow_trigger_tab(self.spot, self.keys, s, ev, tx, |s, tx| {
            self.apply(s, Input::Close(CloseReason::Tab(Direction::Backward)), tx);
            true
        })
    }
}
