use std::rc::Rc;

use behaviors::overlay::{Site, Within};
use behaviors::tooltip::TipPart;
use rune::{Align, El, Side, Transition, Tx};

use crate::keys::Keys;
use crate::layer::{Layer, Window};
use crate::popup::{self, Placement};

type OnPress<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// A tooltip: our own non-modal `tooltip` overlay beside its trigger, not `El::help`, which
/// never shows on keyboard focus. A cheap descriptor.
///
/// - Hover opens it after the window's delay (600 ms), or at once while the group is warm
///   (400 ms after a tooltip hid). Keyboard focus on the trigger opens it at once.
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
/// For any other element use [`Tooltip::view`].
pub struct Tooltip<S> {
    window: Window<S>,
    content: Rc<dyn Fn(&S) -> El>,
    placement: Placement,
    transition: Option<Transition>,
    press: Option<OnPress<S>>,
}

impl<S: 'static> Tooltip<S> {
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
            press: None,
        }
    }

    /// The kit's tooltip box with its words. Its text is the trigger's description.
    pub fn content(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.content = Rc::new(render);
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// What a press on the element given to [`Tooltip::view`] does. The tooltip installs the
    /// element's press handler, hides itself, then runs this. Without it the tooltip installs
    /// no press handler and reads a press from focus arriving without its ring, a frame later.
    pub fn on_press(mut self, press: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Gives `element` this tooltip, keyed `trigger`, and while the tooltip shows, puts it
    /// into `layer`. It sets the element's key, `on_hover_change` and `on_layout`, and with
    /// [`Tooltip::on_press`] its press handler: an element that needs its own of those must
    /// be wrapped.
    pub fn view(&self, s: &S, layer: &mut Layer<S>, trigger: &'static str, element: El) -> El {
        let keys = Keys::new(trigger);
        let element = place_trigger(
            element.key(trigger),
            s,
            layer,
            self.window,
            keys,
            Some(self),
        );
        let Some(press) = self.press.clone() else {
            return element;
        };
        let window = self.window;
        element.on_press_tx(move |s: &mut S, tx: &mut Tx| {
            hide_and_hold_hover_off(window, trigger, s, tx);
            press(s, tx);
        })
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
    window: Window<S>,
    keys: Keys,
    tooltip: Option<&Tooltip<S>>,
) -> El {
    let site = Site {
        within: layer.within(),
        tooltip: tooltip.is_some(),
    };
    let trigger = popup::placed(trigger, window, keys.owner(), site);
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
