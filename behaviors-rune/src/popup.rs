use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;

use behaviors::overlay::{Closed, Edge, Escaped, FocusMove, Overlay, Polled, PopupId, Within};
use behaviors::popup::{
    Change, CloseReason, OutsidePress, OutsideTarget, Popup, PopupPolicy, ReturnPlan, ReturnTarget,
};
use behaviors::{Collection, Direction, Effect};
use rune::{Align, Color, El, Key, KeyEvent, Mods, ScrollSpec, Side, Transition, Tx, el, text};

use crate::keys::{self, Keys};
use crate::layer::Window;
use crate::tooltip::Tooltip;

/// Where a popup sits against its trigger (`El::anchored_fit`: it flips, shifts, and is bounded
/// by the window).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub side: Side,
    pub align: Align,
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
pub struct TriggerView<'a> {
    pub name: &'a str,
    /// A select's value label, a disabled option's too. `None` for a menu button, or a select
    /// with no value or one whose row is gone.
    pub value: Option<Cow<'a, str>>,
    pub open: bool,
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
    ) -> El {
        trigger(&self.trigger, s, keys, role, view)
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

pub(crate) fn trigger<S>(
    render: &RenderTrigger<S>,
    s: &S,
    keys: Keys,
    role: &'static str,
    view: &TriggerView<'_>,
) -> El {
    render(s, view)
        .key(keys.owner())
        .role(role)
        .label(view.name)
        .expanded(view.open)
        .focusable(true)
        // After `focusable`: `El::disabled` also takes the trigger out of the Tab order.
        .disabled(view.disabled)
}

/// A popup list's box: keyed, a focus group that takes focus itself only when asked, a
/// scroller, and anchored to `anchor`, where Rune flips it, shifts it and keeps it in the
/// window.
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

/// Where a closing popup's focus goes back to. The pure plan says when focus returns and
/// with what ring, and this says to what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReturnTo {
    /// The element with this key: the popup's trigger.
    Key(&'static str),
    /// Whatever held focus before the popup opened, which Rune's modal puts back as it
    /// unmounts. A context menu has no trigger, and a right-click never focuses its area. A
    /// Tab sent in the closing handler arrives after that restore and moves on from there.
    Restored,
}

pub(crate) fn carry_return(tx: &mut Tx, to: ReturnTo, policy: PopupPolicy, change: Option<Change>) {
    let Some(Change::Closed { opened_by, reason }) = change else {
        return;
    };
    carry_plan(tx, to, policy.return_plan(opened_by, reason, tx.by_keys()));
}

fn carry_plan(tx: &mut Tx, to: ReturnTo, ReturnPlan { target, visible }: ReturnPlan) {
    match (target, to) {
        (ReturnTarget::None, _)
        | (ReturnTarget::Trigger | ReturnTarget::UnlessMoved, ReturnTo::Restored) => {}
        (ReturnTarget::Trigger, ReturnTo::Key(trigger)) => tx.focus(trigger, visible),
        (ReturnTarget::UnlessMoved, ReturnTo::Key(trigger)) => tx.return_focus(trigger, visible),
        (ReturnTarget::ContinueTab(direction), ReturnTo::Key(trigger)) => {
            tx.return_focus(trigger, visible);
            send_tab(tx, direction);
        }
        (ReturnTarget::ContinueTab(direction), ReturnTo::Restored) => send_tab(tx, direction),
    }
}

fn send_tab(tx: &mut Tx, direction: Direction) {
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
            carry_plan(tx, ReturnTo::Key(trigger), closed.plan);
        }
    }
}

pub(crate) fn carry_polled(tx: &mut Tx, polled: Polled) -> bool {
    carry_closed(tx, &polled.closed);
    for movement in polled.moves {
        match movement {
            FocusMove::Tab => send_tab(tx, Direction::Forward),
            FocusMove::Trigger {
                id: PopupId(trigger),
                ring,
            } => tx.focus(trigger, ring),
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
    if cfg!(debug_assertions)
        && let Some(PopupId(popup)) = polled.unkeyed_focus
    {
        eprintln!(
            "behaviors: focus left popup {popup:?} for an unkeyed element, which Rune names by \
             position, so the popup can't tell it from the page and closes. If the element is \
             in the popup's content, key it with Layer::key."
        );
    }
    if polled.shown.is_some_and(|shown| shown.instant) {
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

/// How soon after a popup's own timer rang Rune is woken again. The widget's view answers a
/// ring with a freshly keyed element, whose layout report runs in the frame after the one
/// that mounted it. Nothing else asks for that frame, so in a long idle stretch the answer
/// would wait for the next input. Rune floors the wake to one timer frame after the poll.
const TICK_ANSWER: f64 = 0.001;

pub(crate) fn button_trigger<S>(
    render: &RenderTrigger<S>,
    s: &S,
    keys: Keys,
    name: &str,
    open: bool,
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
        .focusable(true)
}

/// A flow popover's edge stop: focusable, out of the accessibility tree, and one point square,
/// since Rune can't focus an element with no area.
pub(crate) fn edge(keys: Keys, edge: Edge) -> El {
    el().key(keys.edge(edge))
        .focusable(true)
        .size(1.0, 1.0)
        .a11y_hidden()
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
