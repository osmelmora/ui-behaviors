use std::rc::Rc;

use rune::{Align, Cx, El, Key, KeyEvent, Side, Transition, Tx, el};
use ui_behaviors::hover_card::{CardTrigger, HoverCardPolicy};
use ui_behaviors::overlay::{HeardTab, Within};
use ui_behaviors::popup::{CloseReason, Input, PopupKind, PopupPolicy};
use ui_behaviors::tooltip::TipPart;

use crate::keys::{self, Keys};
use crate::layer::{self, EscapeAt, Layer, OnKey, Window};
use crate::popup::{self, Placement, ReturnTo, Spot};

/// A hover card: a preview beside a trigger, such as the profile behind an author link, that
/// the pointer or keyboard focus resting on the trigger opens. Its content can hold links and
/// buttons that Tab reaches. A cheap descriptor, which the module docs of
/// [`ui_behaviors::hover_card`] describe in full.
///
/// - The pointer resting on the trigger opens it after the card's delay (600 ms), and so does
///   keyboard focus staying on it. A press that focuses the trigger opens nothing.
/// - Opening moves no focus. Tab from the trigger moves into the open card, and Shift-Tab from
///   its first stop goes back to the trigger. Tab past its last stop goes on to what follows the
///   trigger by way of the trigger, where focus rests for a frame, and the card closes as focus
///   lands. Escape, the card closing or moving, a press, or the app moving focus in that frame
///   drops that Tab, and focus stays where they leave it (see below).
/// - Shift-Tab from the trigger, or Tab past the card's last stop, onto another trigger of the
///   same card moves the card there at once, with no frame closed.
/// - A card the pointer opened closes 300 ms after the pointer leaves both the trigger and the
///   card, so the pointer can cross the gap between them. Focus in the card keeps it.
/// - Keyboard focus on the trigger makes the card the keyboard's: the pointer no longer closes
///   it.
/// - Focus leaving the card and its trigger closes it, and so do Escape, a press outside it and
///   the window losing focus. Focus is in the card where Rune's tree puts it, inside the
///   element that holds the card: a page control keyed like its content is the page's. Escape
///   from inside the card gives focus back to the trigger.
/// - A press on the trigger runs the trigger's own press handler, and the card stays as it is.
/// - When the control with focus leaves or turns disabled, focus goes to the next Tab stop left
///   in the card, else to the card itself, which stays open. From there Tab goes on past the
///   trigger. This reads wrong in the cases a [`Popover`](crate::Popover)'s does, under "When its
///   content changes".
///
/// One card serves every trigger whose [`HoverCard::view`] goes through descriptors of the same
/// name, as a feed's author links share one profile card. The pointer or keyboard focus
/// arriving on another of those triggers moves the open card there at once. The content is
/// built for the trigger the card shows from, so the content closure of each trigger's `view`
/// is that trigger's payload. Focus inside a card that moves stays inside: on the control
/// whose key ([`Layer::key`]) the new content has too, else on the card. That holds through
/// any number of moves before the next frame. Focus anywhere else stays where it is. The new
/// content replaces the old at once, whatever the card's motion and whatever moved the card.
///
/// Rune puts no mark on a key sent with `Tx::send_key`, so nothing tells the Tab sent on past
/// the card's last stop from a Tab the user pressed, and Rune routes it from wherever focus is
/// as it arrives. The trigger drops it once Escape, a press, or the card closing or moving
/// cancelled it, and the layer's root wherever it hears it, but Rune hands them a key only
/// after the control with focus passes it on. So a cancelled Tab still moves focus on, as
/// Rune's Tab does, where neither hears it: at a control that takes Tab itself, such as the
/// trigger of an open popover, which takes it into the popover; at a focused text field, whose
/// keys reach no `on_key`; with focus cleared, when only the app's `on_key` hears keys; and
/// inside a modal, past which Rune runs no handler. A [`Popover`](crate::Popover) sends Tab on
/// the same way, into it past its start edge and on from its trigger as Tab leaves it, and
/// nothing drops a stale one there either.
///
/// The trigger stays what the app built, a link say, and is described, named and expanded by
/// nothing of the card's. The card has no role, and Rune reads its keyed surface as an unnamed
/// `group`, where vercel's card is a plain element. The surface is focusable, out of the Tab
/// order, and gives focus back to the trigger when it closes with focus inside.
///
/// To turn a card off, build the trigger without [`HoverCard::view`]: an open card closes, and
/// the trigger keeps working.
pub struct HoverCard<S> {
    card: CardTrigger,
    window: Window<S>,
    surface: Rc<dyn Fn(&S) -> El>,
    placement: Placement,
    transition: Option<Transition>,
}

impl<S: 'static> HoverCard<S> {
    /// The card named `card`, whose state lives in `window`. Descriptors with the same name
    /// share one card. Its surface is an empty column until [`HoverCard::surface`] sets it.
    pub fn new(card: &'static str, window: Window<S>) -> Self {
        HoverCard {
            card: CardTrigger {
                card,
                policy: HoverCardPolicy::default(),
            },
            window,
            surface: Rc::new(|_| rune::col()),
            placement: Placement {
                side: Side::Bottom,
                align: Align::Center,
                gap: 4.0,
            },
            transition: None,
        }
    }

    /// The card's open and close delays. Default: [`HoverCardPolicy::default`], vercel's 0.6 s
    /// and 0.3 s. Give every descriptor of one card the same policy.
    pub fn policy(mut self, policy: HoverCardPolicy) -> Self {
        self.card.policy = policy;
        self
    }

    /// The kit's card box; the content goes inside it. Give it some area of its own: Rune can't
    /// focus an element with no area.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// Where the card sits against its trigger. Default: below it, centered, 4 points away, as
    /// vercel's.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The card's motion as it opens and closes; see
    /// [`Select::transition`](crate::Select::transition). Moving to another trigger swaps the
    /// content with no motion.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Makes `element` a trigger of the card, keyed `trigger`, one key path segment unique in
    /// the window, and returns it to place in `layer`'s level. While the card shows from this
    /// trigger it goes into `layer`, its content built by `content` with the card's own level.
    ///
    /// The card sets the element's key, `focusable`, `on_hover_change` and `on_key`, which
    /// takes Tab while the card is open and lets every other key through. An element that needs
    /// its own `on_hover_change` or `on_key` must be wrapped. Its press handler stays the
    /// element's, and a link follows on Return only with its own `press_on_return`.
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &mut Layer<S>,
        trigger: &'static str,
        element: El,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> El {
        let within = layer.within();
        let keys = Keys::new(trigger);
        layer.card_trigger(trigger, self.card);
        let wiring = Rc::new(Wiring {
            keys,
            card: self.card,
            spot: Spot {
                window: self.window,
                id: keys.id(),
                policy: PopupPolicy::preset(PopupKind::HoverCard),
                within,
            },
        });
        let shows = layer.overlays(s).hover_card(self.card.card) == Some(trigger);
        if shows {
            let on_key = wiring.clone().card_key();
            let mut inner = layer.nest(keys.id(), on_key.clone());
            let body = content(s, cx, &mut inner);
            let card = self.card(s, body, on_key, &wiring);
            layer.push_nonmodal(card, inner);
        }
        let (on_hover, on_key) = (wiring.clone(), wiring.clone());
        let trigger = element
            .key(trigger)
            .focusable(true)
            .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| {
                on_hover.hover(s, TipPart::Trigger, inside, tx)
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.trigger_key(s, ev, tx));
        let trigger = layer::polls_when_focus_moves(trigger);
        layer::press_zone(trigger, keys.id(), within)
    }

    /// For a Rune handler of the app's: shows the card from `trigger`, a key the last frame
    /// built with [`HoverCard::view`], moving it there when it shows from another trigger. The
    /// pointer never closes a card the app opened. Focus stays where it is, inside the card
    /// when it was in the card, through any number of moves before the next frame, unless the
    /// handler asks for focus elsewhere ([`Tx::focus`]) or closes the card. A move lands the
    /// handler's commit at once ([`Tx::instant`]), so the new content shows whole.
    pub fn open(&self, s: &mut S, trigger: &'static str, tx: &mut Tx) {
        let from = (self.window.read)(s).hover_card(self.card.card);
        let overlays = (self.window.write)(s);
        let changed = overlays.open_card(trigger, tx.clock());
        if let Some(due) = overlays.next_wake() {
            tx.wake_at(due);
        }
        if changed {
            moved(tx, self.card.card, from, trigger);
        }
    }

    /// For a Rune handler of the app's: closes the card (`Programmatic`). Focus in it goes back
    /// to the trigger it shows from now, as the card leaves the view, unless something asked
    /// for focus first: [`Tx::focus`] in any handler before the next frame wins, as it does over
    /// Rune's `focus_return`. Focus anywhere else stays.
    ///
    /// After a move since the last frame, the card the view last built is the content of the
    /// trigger it left, whose `focus_return` names that trigger. The close then asks for the
    /// new trigger itself ([`Tx::return_focus`]), so of the focus asked before it only what
    /// this handler asked with [`Tx::focus`] wins: Rune shows a handler no focus another handler
    /// asked. A move in the same handler asks with [`Tx::return_focus`] too, so the close's ask
    /// replaces it.
    pub fn close(&self, s: &mut S, tx: &mut Tx) {
        let Some(trigger) = (self.window.read)(s).hover_card(self.card.card) else {
            return;
        };
        let keys = Keys::new(trigger);
        let spot = Spot {
            window: self.window,
            id: keys.id(),
            policy: PopupPolicy::preset(PopupKind::HoverCard),
            within: Within::PAGE,
        };
        let close = Input::Close(CloseReason::Programmatic);
        let change = popup::transact(s, tx.clock(), spot, |_, popup| popup.apply(close));
        let built_for_another =
            tx.focus_within(&keys::hover_card(self.card.card)) && !tx.focus_within(&keys.popup());
        if change.is_some() && built_for_another {
            let ring = tx.focus_visible();
            tx.return_focus(trigger, ring);
        }
    }

    fn card(&self, s: &S, body: El, on_key: OnKey<S>, wiring: &Rc<Wiring<S>>) -> El {
        let keys = wiring.keys;
        let Spot {
            window, id, within, ..
        } = wiring.spot;
        let Placement { side, align, gap } = self.placement;
        let on_hover = wiring.clone();
        let holder = keys::hover_card(self.card.card);
        // The holder enters and leaves with the card's motion. The surface inside it changes
        // as the card moves, and Rune would fade each surface by its own default.
        let surface = (self.surface)(s)
            .key(keys.popup())
            .transition(Transition::none())
            .focusable(true)
            .tab_index(-1)
            .anchored_fit(keys.owner(), side, align, gap)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx))
            .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| {
                on_hover.hover(s, TipPart::Content, inside, tx)
            });
        let surface = popup::flow_surface(surface, window, keys, body, &holder);
        let surface = layer::polls_when_focus_moves(surface);
        let surface = layer::press_zone(surface, id, within);
        let surface = layer::sees_presses(surface, window, id);
        let card = el().key(holder).focus_return(keys.owner()).child(surface);
        match self.transition {
            Some(transition) => card.transition(transition),
            None => card,
        }
    }
}

/// Card `card` moved from trigger `from` to `to` in this handler's commit. Rune would fade each
/// element of the new content in, so the commit lands at once.
///
/// Focus inside the card, as Rune's tree has it in the element that holds the card, goes to
/// the control of the new content keyed with the same [`Layer::key`] name, else to the new
/// surface. The holder holds whichever surface the last frame built, however many moves
/// came since. It asks as a return ([`Tx::return_focus`]): focus this handler asked for with
/// [`Tx::focus`] wins over it, and a later move or [`HoverCard::close`] replaces it.
fn moved(tx: &mut Tx, card: &str, from: Option<&'static str>, to: &'static str) {
    if from.is_none_or(|from| from == to) {
        return;
    }
    tx.instant();
    if !tx.focus_within(&keys::hover_card(card)) {
        return;
    }
    let to = Keys::new(to);
    let named = (tx.focused())
        .and_then(|focused| focused.split_once('/'))
        .filter(|(scope, _)| tx.focus_within(&keys::surface_of(scope)))
        .map(|(_, name)| to.part(name));
    let ring = tx.focus_visible();
    tx.return_focus(named.unwrap_or_else(|| to.popup()), ring);
}

struct Wiring<S> {
    keys: Keys,
    card: CardTrigger,
    spot: Spot<S>,
}

impl<S: 'static> Wiring<S> {
    fn hover(&self, s: &mut S, part: TipPart, inside: bool, tx: &mut Tx) {
        let Spot { window, within, .. } = self.spot;
        let from = (window.read)(s).hover_card(self.card.card);
        let overlays = (window.write)(s);
        let trigger = self.keys.owner();
        let changed = overlays.card_hover(trigger, self.card, within, part, inside, tx.clock());
        if let Some(due) = overlays.next_wake() {
            tx.wake_at(due);
        }
        match changed {
            true => moved(tx, self.card.card, from, trigger),
            false => tx.live_only(),
        }
    }

    fn card_key(self: Rc<Self>) -> OnKey<S> {
        Rc::new(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Spot { window, id, .. } = self.spot;
            (window.write)(s).heard_key(id, tx.clock());
            if ev.key != Key::Escape {
                return false;
            }
            if layer::escape_at(window, Within::popup(id), s, ev, tx) == EscapeAt::LeftToLevel {
                self.close(s, CloseReason::Escape, tx);
            }
            true
        })
    }

    fn close(&self, s: &mut S, reason: CloseReason, tx: &mut Tx) {
        let close = Input::Close(reason);
        let change = popup::transact(s, tx.clock(), self.spot, |_, popup| popup.apply(close));
        let to = ReturnTo::Trigger(self.keys.owner());
        popup::carry_return(tx, to, self.spot.policy, change);
    }

    fn trigger_key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Spot { window, id, .. } = self.spot;
        if layer::is_plain_tab(ev) {
            match (window.write)(s).heard_tab(Some(id)) {
                HeardTab::PassOn => return false,
                HeardTab::Drop => return true,
                HeardTab::Own => {}
            }
        }
        popup::flow_trigger_tab(self.spot, self.keys, s, ev, tx, |_, _| false)
    }
}
