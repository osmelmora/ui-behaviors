use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;

use behaviors::popup::{
    Change, CloseReason, OutsidePress, OutsideTarget, PopupPolicy, ReturnPlan, ReturnTarget,
};
use behaviors::{Collection, Direction, Effect};
use rune::{Align, Color, El, Key, KeyEvent, Mods, ScrollSpec, Side, Transition, Tx, text};

use crate::keys::Keys;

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

type RenderTrigger<S> = Rc<dyn for<'a> Fn(&S, &TriggerView<'a>) -> El>;

pub(crate) struct Chrome<S> {
    pub(crate) trigger: RenderTrigger<S>,
    pub(crate) surface: Rc<dyn Fn(&S) -> El>,
    pub(crate) placement: Placement,
    pub(crate) transition: Option<Transition>,
    pub(crate) highlight: Option<Color>,
}

impl<S> Default for Chrome<S> {
    fn default() -> Self {
        Chrome {
            trigger: Rc::new(|_, t| text(t.value.as_deref().unwrap_or(t.name).to_owned())),
            surface: Rc::new(|_| rune::col()),
            placement: Placement::default(),
            transition: None,
            highlight: None,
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
        (self.trigger)(s, view)
            .key(keys.owner())
            .role(role)
            .label(view.name)
            .expanded(view.open)
            .focusable(true)
            // After `focusable`: `El::disabled` also takes the trigger out of the Tab order.
            .disabled(view.disabled)
    }

    pub(crate) fn surface(&self, s: &S, keys: Keys, role: &'static str) -> El {
        let Placement { side, align, gap } = self.placement;
        let surface = (self.surface)(s)
            .key(keys.popup())
            .role(role)
            .labelled_by(keys.owner())
            .focus_group()
            .focusable(true)
            .tab_index(-1)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .anchored_fit(keys.owner(), side, align, gap);
        match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        }
    }
}

/// The popup's `on_key` consumes Escape, so core's dismiss is an outside press; it is an Escape
/// only when nothing in the popup held focus to see the key, which `Tx::by_keys` tells apart.
pub(crate) fn modal<S: 'static>(
    surface: El,
    policy: PopupPolicy,
    dismiss: impl Fn(&mut S, CloseReason, &mut Tx) + 'static,
) -> El {
    let click_outside = policy.outside_press() != OutsidePress::Ignore;
    surface.modal_tx(click_outside, move |s: &mut S, tx: &mut Tx| {
        let reason = if tx.by_keys() {
            CloseReason::Escape
        } else {
            CloseReason::OutsidePress(OutsideTarget::Blocked)
        };
        dismiss(s, reason, tx)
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

pub(crate) fn carry_return(tx: &mut Tx, keys: Keys, policy: PopupPolicy, change: Option<Change>) {
    let Some(Change::Closed { opened_by, reason }) = change else {
        return;
    };
    let ReturnPlan { target, visible } = policy.return_plan(opened_by, reason, tx.by_keys());
    match target {
        ReturnTarget::None => {}
        ReturnTarget::Trigger => tx.focus(keys.owner(), visible),
        ReturnTarget::UnlessMoved => tx.return_focus(keys.owner(), visible),
        ReturnTarget::ContinueTab(direction) => {
            tx.return_focus(keys.owner(), visible);
            tx.send_key(KeyEvent {
                key: Key::Tab,
                mods: Mods {
                    shift: direction == Direction::Backward,
                    ..Mods::default()
                },
            });
        }
    }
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
