use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;

use rune::{
    Align, Color, El, HasPopup, Key, KeyEvent, Mods, ScrollSpec, Side, Transition, Tx, el, text,
};
use ui_behaviors::overlay::{Closed, Edge, Escaped, FocusMove, Overlay, Polled, PopupId, Within};
use ui_behaviors::popup::{
    Change, CloseReason, OutsidePress, OutsideTarget, Popup, PopupPolicy, ReturnPlan, ReturnTarget,
};
use ui_behaviors::{Collection, Direction, Effect};

use crate::keys::{self, Keys};
use crate::layer::Window;
use crate::tooltip::Tooltip;

/// Where a popup sits against its trigger (`El::anchored_fit`: it flips, shifts, and is bounded
/// by the window).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The side of the trigger it opens on. It flips to the other side when it doesn't fit.
    pub side: Side,
    /// How it lines up along that side.
    pub align: Align,
    /// Its distance from the trigger, in points.
    pub gap: f32,
}

impl Default for Placement {
    fn default() -> Self {
        Placement {
            side: Side::Bottom,
            align: Align::Start,
            gap: 4.0,
        }
    }
}

/// The trigger, for the kit's trigger renderer. The kit returns its visuals; the adapter adds
/// key, role, name, value, `expanded`, focus and handlers to that element.
#[non_exhaustive]
pub struct TriggerView<'a> {
    /// The name given to the widget's `view`. The adapter sets it as the trigger's accessible name.
    pub name: &'a str,
    /// A select's value label, a disabled option's too. A multiple select's is every value's
    /// label in order, joined as [`Select::max_labels`](crate::Select::max_labels) says, and a
    /// value whose label the select never saw shows its key's text. `None` for a menu button, a
    /// select with no value, or a single select whose value's row is gone.
    pub value: Option<Cow<'a, str>>,
    /// The popup is open.
    pub open: bool,
    /// The widget is disabled, and the adapter takes the trigger out of the Tab order. Always
    /// `false` for a dialog's or a popover's trigger.
    pub disabled: bool,
}

pub(crate) type RenderTrigger<S> = Rc<dyn for<'a> Fn(&S, &TriggerView<'a>) -> El>;

pub(crate) struct Chrome<S> {
    pub(crate) trigger: RenderTrigger<S>,
    pub(crate) surface: Rc<dyn Fn(&S) -> El>,
    pub(crate) placement: Placement,
    pub(crate) transition: Option<Transition>,
    pub(crate) highlight: Option<Color>,
    pub(crate) tooltip: Option<Tooltip<S>>,
}

impl<S> Default for Chrome<S> {
    fn default() -> Self {
        Chrome {
            trigger: Rc::new(|_, t| text(t.value.as_deref().unwrap_or(t.name).to_owned())),
            surface: Rc::new(|_| rune::col()),
            placement: Placement::default(),
            transition: None,
            highlight: None,
            tooltip: None,
        }
    }
}

impl<S> Chrome<S> {
    pub(crate) fn trigger(
        &self,
        s: &S,
        keys: Keys,
        role: &'static str,
        view: &TriggerView<'_>,
        popup: HasPopup,
    ) -> El {
        trigger(&self.trigger, s, keys, role, view, popup)
    }

    pub(crate) fn surface(&self, s: &S, keys: Keys, role: &'static str) -> El {
        list_surface(
            (self.surface)(s).labelled_by(keys.owner()),
            keys.popup(),
            role,
            keys.owner(),
            self.placement,
            self.transition,
        )
    }
}

/// A trigger names the popup it opens: its kind always, and the popup itself while it shows.
/// Rune leaves out a `controls` whose element isn't there.
pub(crate) fn trigger<S>(
    render: &RenderTrigger<S>,
    s: &S,
    keys: Keys,
    role: &'static str,
    view: &TriggerView<'_>,
    popup: HasPopup,
) -> El {
    render(s, view)
        .key(keys.owner())
        .role(role)
        .label(view.name)
        .expanded(view.open)
        .has_popup(popup)
        .controls(keys.popup())
        .focusable(true)
        // `El::disabled` also takes the trigger out of the Tab order.
        .disabled(view.disabled)
}

pub(crate) fn list_surface(
    el: El,
    key: String,
    role: &'static str,
    anchor: &str,
    Placement { side, align, gap }: Placement,
    transition: Option<Transition>,
) -> El {
    let surface = el
        .key(key)
        .role(role)
        .focus_group()
        .focusable(true)
        .tab_index(-1)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .anchored_fit(anchor, side, align, gap);
    match transition {
        Some(transition) => surface.transition(transition),
        None => surface,
    }
}

/// The popup's `on_key` consumes Escape, so core's dismiss is an outside press; it is an Escape
/// only when nothing in the popup held focus to see the key, which `Tx::by_keys` tells apart.
/// That Escape goes where the surface's `on_key` would send it: to a tooltip or a non-modal
/// popup open above this modal first, and only then to `dismiss`.
pub(crate) fn modal<S: 'static>(
    surface: El,
    spot: Spot<S>,
    dismiss: impl Fn(&mut S, CloseReason, &mut Tx) + 'static,
) -> El {
    let click_outside = spot.policy.outside_press() != OutsidePress::Ignore;
    surface.modal_tx(click_outside, move |s: &mut S, tx: &mut Tx| {
        if !tx.by_keys() {
            return dismiss(s, CloseReason::OutsidePress(OutsideTarget::Blocked), tx);
        }
        let level = Within::popup(spot.id);
        match (spot.window.write)(s).escape_unfocused(level, tx.clock()) {
            Escaped::Closed(closed) => carry_closed(tx, &closed),
            Escaped::Own | Escaped::Nothing => dismiss(s, CloseReason::Escape, tx),
        }
    })
}

pub(crate) fn carry_effects<T>(
    tx: &mut Tx,
    keys: Keys,
    effects: Vec<Effect<T>>,
    row: impl Fn(&T) -> Option<String>,
) {
    for effect in effects {
        match effect {
            Effect::Focus { target, visible } => {
                tx.focus(row(&target).unwrap_or_else(|| keys.popup()), visible)
            }
            Effect::Reveal { target } => {
                if let Some(row) = row(&target) {
                    tx.scroll_into_view_in(keys.popup(), row)
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReturnTo<'a> {
    Trigger(&'a str),
    ModalRestores,
}

pub(crate) fn carry_return(
    tx: &mut Tx,
    to: ReturnTo<'_>,
    policy: PopupPolicy,
    change: Option<Change>,
) {
    let Some(Change::Closed { opened_by, reason }) = change else {
        return;
    };
    carry_plan(tx, to, policy.return_plan(opened_by, reason, tx.by_keys()));
}

pub(crate) fn carry_plan(
    tx: &mut Tx,
    to: ReturnTo<'_>,
    ReturnPlan { target, visible }: ReturnPlan,
) {
    match (target, to) {
        (ReturnTarget::None, _)
        | (ReturnTarget::Trigger | ReturnTarget::UnlessMoved, ReturnTo::ModalRestores) => {}
        (ReturnTarget::Trigger, ReturnTo::Trigger(trigger)) => tx.focus(trigger, visible),
        (ReturnTarget::UnlessMoved, ReturnTo::Trigger(trigger)) => {
            tx.return_focus(trigger, visible)
        }
        (ReturnTarget::ContinueTab(direction), ReturnTo::Trigger(trigger)) => {
            tx.return_focus(trigger, visible);
            send_tab(tx, direction);
        }
        (ReturnTarget::ContinueTab(direction), ReturnTo::ModalRestores) => send_tab(tx, direction),
    }
}

pub(crate) fn send_tab(tx: &mut Tx, direction: Direction) {
    tx.send_key(KeyEvent {
        key: Key::Tab,
        mods: Mods {
            shift: direction == Direction::Backward,
            ..Mods::default()
        },
    });
}

pub(crate) struct Spot<S> {
    pub(crate) window: Window<S>,
    pub(crate) id: PopupId,
    pub(crate) policy: PopupPolicy,
    pub(crate) within: Within,
}

impl<S> Clone for Spot<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Spot<S> {}

pub(crate) fn transact<S, R>(
    s: &mut S,
    now: f64,
    spot: Spot<S>,
    drive: impl FnOnce(&mut S, &mut Popup) -> R,
) -> R {
    let mut popup = (spot.window.read)(s).popup(spot.id, spot.policy);
    let out = drive(s, &mut popup);
    (spot.window.write)(s).commit(spot.id, spot.within, popup, now);
    out
}

pub(crate) fn carry_closed(tx: &mut Tx, closed: &[Closed]) {
    for closed in closed {
        if let Overlay::Popup(PopupId(trigger)) = closed.overlay {
            carry_plan(tx, ReturnTo::Trigger(trigger), closed.plan);
        }
    }
}

pub(crate) fn carry_polled(tx: &mut Tx, polled: Polled) -> bool {
    carry_closed(tx, &polled.closed);
    let mut from_trigger = false;
    for movement in polled.moves {
        match movement {
            // Rune routes a key sent from `poll` in the same frame, from where focus is before
            // the focus asked here lands. So the Tab on from a trigger waits for the next poll
            // (`Overlays::tab_asked`), with focus on the trigger.
            FocusMove::Tab if from_trigger => tx.wake_at(tx.clock()),
            FocusMove::Tab => send_tab(tx, Direction::Forward),
            FocusMove::Trigger {
                id: PopupId(trigger),
                ring,
            } => {
                from_trigger = true;
                tx.focus(trigger, ring);
            }
            FocusMove::Surface { id, ring } => tx.focus(Keys::new(id.0).popup(), ring),
            FocusMove::HideRing => {
                // Rune names an unkeyed element by its place among its siblings, which
                // `Tx::focus` can't address: its ring stays.
                let named = tx.focused().filter(|key| !keys::is_unkeyed(key));
                if let Some(key) = named.map(str::to_owned) {
                    tx.focus(key, false);
                }
            }
        }
    }
    // Rune would fade each element of a moved card's new content in.
    if polled.card_moved || polled.shown.is_some_and(|shown| shown.instant) {
        tx.instant();
    }
    if let Some(due) = polled.wake {
        tx.wake_at(due);
    }
    if polled.ticked {
        tx.wake_at(tx.clock() + TICK_ANSWER);
    }
    polled.changed
}

const TICK_ANSWER: f64 = 0.001;

pub(crate) fn button_trigger<S>(
    render: &RenderTrigger<S>,
    s: &S,
    keys: Keys,
    name: &str,
    open: bool,
    popup: HasPopup,
) -> El {
    let view = TriggerView {
        name,
        value: None,
        open,
        disabled: false,
    };
    render(s, &view)
        .key(keys.owner())
        .role("button")
        .label(name)
        .expanded(open)
        .has_popup(popup)
        .controls(keys.popup())
        .focusable(true)
}

/// A flow popover's edge stop: focusable, out of the accessibility tree, and one point square,
/// since Rune can't focus an element with no area.
pub(crate) fn edge(keys: Keys, edge: Edge) -> El {
    let stop = el()
        .key(keys.edge(edge))
        .focusable(true)
        .size(1.0, 1.0)
        .a11y_hidden();
    crate::layer::polls_when_focus_moves(stop)
}

pub(crate) fn flow_surface<S: 'static>(
    surface: El,
    window: Window<S>,
    keys: Keys,
    body: El,
    returns_to: &str,
) -> El {
    let id = keys.id();
    let own = keys.popup();
    // On the content, before the control with focus hears the key, since a text field keeps
    // Tab from `on_key`. Below the surface, so a Tab the app's preview there takes marks nothing.
    let body = body.chain_on_key_preview(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        if ev.key == Key::Tab {
            (window.write)(s).heard_tab_inside(id, tx.clock());
        }
        false
    });
    // Rune's own Tab would leave a root-mounted popup for the wrong place, so both ways out
    // pass an edge stop the window's poll knows.
    surface
        .focus_return(returns_to)
        .chain_on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Tab {
                return false;
            }
            // A Tab that bubbles up unheard by the preview is one Rune replays once a key
            // sequence it began runs out (`Keymap::chord_timeout`), which skips every preview.
            if tx.focused() != Some(own.as_str()) {
                (window.write)(s).heard_tab_inside(id, tx.clock());
                return false;
            }
            // Focus rests on the surface itself, as in a popup with no Tab stop. Tab goes on as
            // from the trigger, into the first stop or past the trigger, and Shift-Tab back to
            // the trigger, as vercel's do. Rune's own Tab lands on the start edge, which sends
            // focus back to the trigger, and its Shift-Tab on the page's stop before the popup.
            let shift = Mods {
                shift: true,
                ..Mods::default()
            };
            match ev.mods {
                mods if mods == Mods::default() => tab_in_from_trigger(window, keys, s, ev, tx),
                mods if mods == shift => {
                    tx.focus(keys.owner(), true);
                    true
                }
                _ => false,
            }
        })
        .child(edge(keys, Edge::Start))
        .child(body)
        .child(edge(keys, Edge::End))
}

pub(crate) fn flow_trigger_tab<S>(
    spot: Spot<S>,
    keys: Keys,
    s: &mut S,
    ev: &KeyEvent,
    tx: &mut Tx,
    shift_tab: impl FnOnce(&mut S, &mut Tx) -> bool,
) -> bool {
    let Spot { window, id, .. } = spot;
    if ev.key != Key::Tab || !(window.read)(s).is_open(id) {
        return false;
    }
    if ev.mods.shift {
        // From a level's first stop Rune wraps Shift-Tab to the last one in tree order, the
        // popup's end edge, which reads as Tab leaving it forward. A popup that closes here
        // first lets the replayed key walk a tree without it. One that lets the key through
        // leaves the wrap to the window's poll, which reads focus going straight from the
        // trigger to the end edge as Shift-Tab.
        return shift_tab(s, tx);
    }
    // It takes the Tab the window sends on from a hover card's trigger into its popup too, so
    // that ask is spent here and drops no later Tab.
    if crate::layer::is_plain_tab(ev) {
        let _ = (window.write)(s).heard_tab(Some(id));
    }
    tab_in_from_trigger(window, keys, s, ev, tx)
}

/// Tab from popup `keys`' trigger, or from its surface, which goes on as from the trigger: the
/// key again from the start edge, which lands on the first Tab stop, else on the end edge, which
/// closes the popup and goes on past the trigger.
fn tab_in_from_trigger<S>(
    window: Window<S>,
    keys: Keys,
    s: &mut S,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    (window.write)(s).entering(keys.id(), tx.clock());
    tx.focus(keys.edge(Edge::Start), true);
    tx.send_key(KeyEvent {
        key: Key::Tab,
        mods: ev.mods,
    });
    true
}

/// Whether `ev` is a plain Return, not a repeat. Rune presses a focused button on Space only
/// and sends Return to the window's default button, so a trigger that opens on Return as the
/// library's other triggers do takes it in its own `on_key`.
pub(crate) fn is_return(ev: &KeyEvent, tx: &Tx) -> bool {
    ev.key == Key::Enter && ev.mods == Mods::default() && !tx.key_repeat()
}

pub(crate) fn centered(modal: El) -> El {
    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(modal)
}

pub(crate) fn row_of_element<C>(rows: &C, keys: Keys) -> HashMap<String, C::Key>
where
    C: Collection + ?Sized,
    C::Key: Display,
{
    (0..rows.len())
        .map(|i| {
            let key = rows.key(i);
            (keys.row(&key), key)
        })
        .collect()
}
