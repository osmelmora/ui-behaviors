use std::rc::Rc;

use rune::{Align, El, Side, Transition, Tx};
use ui_behaviors::overlay::Within;
use ui_behaviors::tooltip::TipPart;

use crate::keys::Keys;
use crate::layer::{Layer, Window};
use crate::popup::Placement;

/// A tooltip: our own non-modal `tooltip` overlay beside its trigger, not `El::help`, which
/// never shows on keyboard focus. A cheap descriptor.
///
/// - Hover opens it after the window's delay (600 ms), or at once while the group is warm
///   (400 ms after a tooltip hid). Keyboard focus resting on the trigger opens it at once,
///   and once it has hidden there it stays hidden until focus moves.
/// - One shows at a time.
/// - Its content is hoverable. Leaving both trigger and content hides it after a 100 ms
///   grace, so crossing the gap between them keeps it. A crossing slower than the grace hides
///   it.
/// - A press on the trigger hides it and holds hover off until the pointer leaves.
/// - Escape hides it, wherever focus is in its level, and so does window blur. A modal opening
///   hides it.
///
/// The trigger is described by it. Whether a screen reader then reads the words twice, once
/// as the description and once as the tooltip element, is not known.
///
/// Give it to a library widget with its `.tooltip(..)`: [`Select`](crate::Select),
/// [`MenuButton`](crate::MenuButton), [`Popover`](crate::Popover) and
/// [`Dialog`](crate::Dialog) own their trigger's handlers, so their press hides it exactly.
///
/// For any other element, the tooltip has to hear the element's press to hide on it, and
/// Rune runs one press handler per element. So the press goes through the tooltip:
/// - [`Tooltip::view`] takes what a press on the element does and installs the one handler
///   that hides the tooltip and then runs it. A pointer press, a second press and Space on
///   the focused element all hide the tooltip.
/// - [`Tooltip::view_without_press`] is for an element with no press handler at all (a
///   label, an icon). The tooltip then reads a press from focus arriving without its ring,
///   a frame later. A press handler set on such an element yourself runs, but a press that
///   moves no focus leaves the tooltip showing.
pub struct Tooltip<S> {
    window: Window<S>,
    content: Rc<dyn Fn(&S) -> El>,
    placement: Placement,
    transition: Option<Transition>,
}

impl<S: 'static> Tooltip<S> {
    /// A tooltip whose state lives in `window`. Its content is empty until [`Tooltip::content`]
    /// sets it.
    pub fn new(window: Window<S>) -> Self {
        Tooltip {
            window,
            content: Rc::new(|_| rune::col()),
            placement: Placement {
                side: Side::Top,
                align: Align::Center,
                gap: 4.0,
            },
            transition: None,
        }
    }

    /// The kit's tooltip box with its words. Its text is the trigger's description.
    pub fn content(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.content = Rc::new(render);
        self
    }

    /// Where the tooltip sits against its trigger. Default: above it, centered, 4 points away.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The tooltip's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Gives the pressable `element` this tooltip, keyed `trigger`, and while the tooltip
    /// shows, puts it into `layer`. `on_press` is what a press on the element does. The
    /// tooltip sets the element's key, its `on_hover_change`, and its press handler, which
    /// hides the tooltip and then runs `on_press`: an element that needs its own
    /// `on_hover_change` must be wrapped.
    pub fn view(
        &self,
        s: &S,
        layer: &mut Layer<S>,
        trigger: &'static str,
        element: El,
        on_press: impl Fn(&mut S, &mut Tx) + 'static,
    ) -> El {
        let window = self.window;
        self.view_without_press(s, layer, trigger, element)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                hide_and_hold_hover_off(window, trigger, s, tx);
                on_press(s, tx);
            })
    }

    /// [`Tooltip::view`] for an element that nothing presses. It sets the element's key and
    /// `on_hover_change` and no press handler.
    pub fn view_without_press(
        &self,
        s: &S,
        layer: &mut Layer<S>,
        trigger: &'static str,
        element: El,
    ) -> El {
        let keys = Keys::new(trigger);
        place_trigger(element.key(trigger), s, layer, keys, Some(self))
    }

    fn attach(&self, s: &S, layer: &mut Layer<S>, keys: Keys, trigger: El) -> El {
        let (window, within) = (self.window, layer.within());
        if layer.overlays(s).tooltip() == Some(keys.owner()) {
            let Placement { side, align, gap } = self.placement;
            let tip = (self.content)(s)
                .key(keys.tooltip())
                .role("tooltip")
                .anchored_fit(keys.owner(), side, align, gap)
                .on_hover_change(hover(window, keys, within, TipPart::Content));
            layer.overlay(match self.transition {
                Some(transition) => tip.transition(transition),
                None => tip,
            });
        }
        trigger.described_by(keys.tooltip()).on_hover_change(hover(
            window,
            keys,
            within,
            TipPart::Trigger,
        ))
    }
}

pub(crate) fn place_trigger<S: 'static>(
    trigger: El,
    s: &S,
    layer: &mut Layer<S>,
    keys: Keys,
    tooltip: Option<&Tooltip<S>>,
) -> El {
    layer.site(keys.owner(), tooltip.is_some());
    let trigger = crate::layer::polls_when_focus_moves(trigger);
    match tooltip {
        Some(tooltip) => tooltip.attach(s, layer, keys, trigger),
        None => trigger,
    }
}

pub(crate) fn hide_and_hold_hover_off<S>(
    window: Window<S>,
    trigger: &'static str,
    s: &mut S,
    tx: &Tx,
) {
    (window.write)(s).tooltip_pressed(trigger, tx.clock());
}

fn hover<S: 'static>(
    window: Window<S>,
    keys: Keys,
    within: Within,
    part: TipPart,
) -> impl Fn(&mut S, bool, &mut Tx) + 'static {
    move |s: &mut S, inside: bool, tx: &mut Tx| {
        let overlays = (window.write)(s);
        let (shown, changed) =
            overlays.tooltip_hover(keys.owner(), within, part, inside, tx.clock());
        if let Some(due) = overlays.next_wake() {
            tx.wake_at(due);
        }
        if shown.is_some_and(|shown| shown.instant) {
            tx.instant();
        }
        if !changed {
            tx.live_only();
        }
    }
}
