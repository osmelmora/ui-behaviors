//! The window's tooltips, as one delay group: at most one shows, hover opens it after a delay
//! that a recent close skips (the group is warm), keyboard focus opens it at once, and the
//! content is hoverable. The group lives inside the app's
//! [`Overlays`](crate::overlay::Overlays), so there are no globals.
//!
//! The host reports the pointer entering and leaving the trigger and the content separately.
//! The tooltip stays while either holds it or the trigger has keyboard focus, and a short leave
//! grace covers the gap between trigger and content. A press on the trigger hides it and holds
//! hover off until the pointer leaves.

use crate::overlay::Within;
use crate::popup::{Change, CloseReason, Input, Opener, Popup, PopupKind, PopupPolicy};

/// Seconds, on the host's clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipPolicy {
    /// Hover this long on a trigger to open its tooltip.
    pub delay: f64,
    /// After a tooltip hides, the next one opens with no delay for this long.
    pub warm_for: f64,
    /// The tooltip outlives the pointer leaving both trigger and content by this long, so
    /// crossing the gap between them keeps it. A crossing slower than this closes it.
    pub leave_grace: f64,
}

impl Default for TooltipPolicy {
    fn default() -> Self {
        TooltipPolicy {
            delay: 0.6,
            warm_for: 0.4,
            leave_grace: 0.1,
        }
    }
}

/// Which part of a tooltip the pointer entered or left, for
/// [`Overlays::tooltip_hover`](crate::overlay::Overlays::tooltip_hover).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipPart {
    /// The element the tooltip describes. Hovering it opens the tooltip.
    Trigger,
    /// The tooltip itself, while it shows. The pointer on it keeps the tooltip open.
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TipChange {
    Shown {
        trigger: &'static str,
        instant: bool,
    },
    Hidden {
        trigger: &'static str,
        opened_by: Opener,
        reason: CloseReason,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct TooltipGroup {
    policy: TooltipPolicy,
    warm_until: Option<f64>,
    stage: Stage,
    pointer: Option<Pointer>,
    last_press: Option<Press>,
    /// The trigger whose tooltip hid while keyboard focus held it, or that was pressed: focus
    /// resting there shows nothing more until it moves.
    focus_spent_on: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    trigger: &'static str,
    at: f64,
}

#[derive(Clone, Debug)]
enum Stage {
    Idle,
    Waiting(Waiting),
    Shown(Shown),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Waiting {
    trigger: &'static str,
    within: Within,
    due: f64,
}

#[derive(Clone, Debug)]
struct Shown {
    trigger: &'static str,
    within: Within,
    popup: Popup,
    held: Held,
    hides_at: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    trigger: bool,
    content: bool,
    focus: bool,
}

impl Held {
    fn any(self) -> bool {
        self.trigger || self.content || self.focus
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pointer {
    trigger: &'static str,
    within: Within,
    suppressed: bool,
}

impl Default for TooltipGroup {
    fn default() -> Self {
        TooltipGroup::new(TooltipPolicy::default())
    }
}

impl TooltipGroup {
    pub(crate) fn new(policy: TooltipPolicy) -> Self {
        TooltipGroup {
            policy,
            warm_until: None,
            stage: Stage::Idle,
            pointer: None,
            last_press: None,
            focus_spent_on: None,
        }
    }

    pub(crate) fn shown(&self) -> Option<(&'static str, Within)> {
        match &self.stage {
            Stage::Shown(shown) => Some((shown.trigger, shown.within)),
            Stage::Idle | Stage::Waiting(_) => None,
        }
    }

    pub(crate) fn next_wake(&self) -> Option<f64> {
        match &self.stage {
            Stage::Idle => None,
            Stage::Waiting(waiting) => Some(waiting.due),
            Stage::Shown(shown) => shown.hides_at,
        }
    }

    pub(crate) fn hover(
        &mut self,
        trigger: &'static str,
        within: Within,
        part: TipPart,
        inside: bool,
        now: f64,
        out: &mut Vec<TipChange>,
    ) {
        match (part, inside) {
            (TipPart::Trigger, true) => self.enter(trigger, within, now, out),
            (TipPart::Trigger, false) => {
                if self
                    .pointer
                    .is_some_and(|pointer| pointer.trigger == trigger)
                {
                    self.pointer = None;
                }
                if matches!(&self.stage, Stage::Waiting(waiting) if waiting.trigger == trigger) {
                    self.stage = Stage::Idle;
                }
                self.hold(trigger, now, |held| held.trigger = false);
            }
            (TipPart::Content, inside) => self.hold(trigger, now, |held| held.content = inside),
        }
    }

    /// Keyboard focus rests on `trigger`. Repeatable: it shows the tooltip once per stay.
    pub(crate) fn focus(
        &mut self,
        trigger: &'static str,
        within: Within,
        now: f64,
        out: &mut Vec<TipChange>,
    ) {
        if self.focus_spent_on != Some(trigger) {
            self.show(trigger, within, Opener::Focus, now, out);
        }
    }

    pub(crate) fn focus_moved(&mut self, now: f64, out: &mut Vec<TipChange>) {
        if let Stage::Shown(shown) = &mut self.stage
            && shown.held.focus
        {
            shown.held.focus = false;
            if !shown.held.any() {
                self.hide(CloseReason::FocusOut, now, out);
            }
        }
        self.focus_spent_on = None;
    }

    /// The view rebuilt its triggers. `level` says where each tooltip trigger sits now, and
    /// `None` for one that is gone or lost its tooltip, which drops what the group kept for it.
    pub(crate) fn resite(
        &mut self,
        level: impl Fn(&str) -> Option<Within>,
        now: f64,
        out: &mut Vec<TipChange>,
    ) {
        self.pointer = self.pointer.and_then(|pointer| {
            Some(Pointer {
                within: level(pointer.trigger)?,
                ..pointer
            })
        });
        let gone = match &mut self.stage {
            Stage::Idle => false,
            Stage::Waiting(waiting) => match level(waiting.trigger) {
                Some(within) => {
                    waiting.within = within;
                    false
                }
                None => true,
            },
            Stage::Shown(shown) => match level(shown.trigger) {
                Some(within) => {
                    shown.within = within;
                    false
                }
                None => true,
            },
        };
        if gone {
            self.close(CloseReason::Disabled, now, out);
        }
    }

    pub(crate) fn pressed(&mut self, trigger: &'static str, now: f64, out: &mut Vec<TipChange>) {
        self.last_press = Some(Press { trigger, at: now });
        self.focus_spent_on = Some(trigger);
        if let Some(pointer) = &mut self.pointer
            && pointer.trigger == trigger
        {
            pointer.suppressed = true;
        }
        match &self.stage {
            Stage::Waiting(waiting) if waiting.trigger == trigger => self.stage = Stage::Idle,
            Stage::Shown(shown) if shown.trigger == trigger => {
                self.hide(CloseReason::TriggerPress, now, out)
            }
            _ => {}
        }
    }

    pub(crate) fn tick(&mut self, now: f64, out: &mut Vec<TipChange>) {
        match &self.stage {
            Stage::Waiting(waiting) if now >= waiting.due => {
                let Waiting {
                    trigger, within, ..
                } = *waiting;
                self.show(trigger, within, Opener::Hover, now, out);
            }
            Stage::Shown(shown) if shown.hides_at.is_some_and(|due| now >= due) => {
                self.hide(CloseReason::HoverLeave, now, out)
            }
            _ => {}
        }
    }

    pub(crate) fn close(&mut self, reason: CloseReason, now: f64, out: &mut Vec<TipChange>) {
        match &self.stage {
            Stage::Idle => {}
            Stage::Waiting(_) => self.stage = Stage::Idle,
            Stage::Shown(_) => self.hide(reason, now, out),
        }
    }

    pub(crate) fn pointer_level(&self) -> Option<Within> {
        self.pointer.map(|pointer| pointer.within)
    }

    pub(crate) fn forget_pointer(&mut self) {
        self.pointer = None;
    }

    pub(crate) fn level(&self) -> Option<Within> {
        match &self.stage {
            Stage::Idle => None,
            Stage::Waiting(waiting) => Some(waiting.within),
            Stage::Shown(shown) => Some(shown.within),
        }
    }

    fn enter(&mut self, trigger: &'static str, within: Within, now: f64, out: &mut Vec<TipChange>) {
        let pressed_under_it = self.was_under_the_pointer_when_pressed(trigger, now);
        match &mut self.pointer {
            Some(pointer) if pointer.trigger == trigger => {
                if pointer.suppressed {
                    return;
                }
            }
            pointer => {
                let suppressed = pressed_under_it;
                *pointer = Some(Pointer {
                    trigger,
                    within,
                    suppressed,
                });
                if suppressed {
                    return;
                }
            }
        }
        let warm = self.warm(now);
        match &mut self.stage {
            Stage::Shown(shown) if shown.trigger == trigger => {
                shown.held.trigger = true;
                shown.hides_at = None;
            }
            Stage::Shown(_) => self.show(trigger, within, Opener::Hover, now, out),
            Stage::Idle | Stage::Waiting(_) if warm => {
                self.show(trigger, within, Opener::Hover, now, out)
            }
            Stage::Idle | Stage::Waiting(_) => {
                self.stage = Stage::Waiting(Waiting {
                    trigger,
                    within,
                    due: now + self.policy.delay,
                });
            }
        }
    }

    fn hold(&mut self, trigger: &'static str, now: f64, change: impl FnOnce(&mut Held)) {
        let Stage::Shown(shown) = &mut self.stage else {
            return;
        };
        if shown.trigger != trigger {
            return;
        }
        change(&mut shown.held);
        shown.hides_at = match (shown.held.any(), shown.hides_at) {
            (true, _) => None,
            (false, None) => Some(now + self.policy.leave_grace),
            (false, hides_at) => hides_at,
        };
    }

    fn show(
        &mut self,
        trigger: &'static str,
        within: Within,
        by: Opener,
        now: f64,
        out: &mut Vec<TipChange>,
    ) {
        let by_focus = by == Opener::Focus;
        if let Stage::Shown(shown) = &mut self.stage
            && shown.trigger == trigger
        {
            shown.held.focus |= by_focus;
            shown.held.trigger |= !by_focus;
            shown.hides_at = None;
            return;
        }
        let instant = by_focus || self.warm(now) || matches!(self.stage, Stage::Shown(_));
        self.hide(CloseReason::Takeover, now, out);
        let mut popup = Popup::new(PopupPolicy::preset(PopupKind::Tooltip));
        popup.apply(Input::Open(by));
        self.stage = Stage::Shown(Shown {
            trigger,
            within,
            popup,
            held: Held {
                trigger: !by_focus,
                content: false,
                focus: by_focus,
            },
            hides_at: None,
        });
        out.push(TipChange::Shown { trigger, instant });
    }

    fn hide(&mut self, reason: CloseReason, now: f64, out: &mut Vec<TipChange>) {
        let Stage::Shown(shown) = &mut self.stage else {
            return;
        };
        let Some(Change::Closed { opened_by, .. }) = shown.popup.apply(Input::Close(reason)) else {
            return;
        };
        if shown.held.focus {
            self.focus_spent_on = Some(shown.trigger);
        }
        out.push(TipChange::Hidden {
            trigger: shown.trigger,
            opened_by,
            reason,
        });
        self.stage = Stage::Idle;
        self.warm_until = Some(now + self.policy.warm_for);
    }

    fn was_under_the_pointer_when_pressed(&self, trigger: &'static str, now: f64) -> bool {
        self.last_press == Some(Press { trigger, at: now })
    }

    fn warm(&self, now: f64) -> bool {
        self.warm_until.is_some_and(|until| now < until)
    }
}
