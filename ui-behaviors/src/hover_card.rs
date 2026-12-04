//! A hover card: a preview of what a trigger leads to, such as the profile behind an author
//! link, which opens beside the trigger when the pointer rests on it or keyboard focus stays on
//! it. A tooltip's words only describe their trigger. A card's content is part of the page: it
//! can hold links and buttons that Tab reaches.
//!
//! The window's [`Overlays`](crate::overlay::Overlays) runs every card. An open card is an
//! open popup there, under [`PopupKind::HoverCard`](crate::popup::PopupKind::HoverCard), whose
//! id is the key of the trigger it shows from. So it nests, closes and gives focus back as
//! every popup does. The host reports each card trigger it built
//! ([`Overlays::set_card_triggers`](crate::overlay::Overlays::set_card_triggers)) and the
//! pointer entering and leaving a trigger and its card
//! ([`Overlays::card_hover`](crate::overlay::Overlays::card_hover)). The window's `poll` reads
//! keyboard focus and runs the timers. The open delay, the close delay and what holds an open
//! card are the tooltip's own code, with the card's timing.
//!
//! Ported from vercel-labs/ui's `hoverCard` at commit 35162ea, with its `hoverCardPreset` and
//! its `hoverCard` popup behavior:
//!
//! - The pointer resting on a trigger for [`HoverCardPolicy::delay`] opens its card, and the
//!   pointer leaving the trigger first opens nothing. Keyboard focus arriving on a trigger
//!   opens the card after the same delay, and focus leaving first opens nothing. Focus that a
//!   press gave the trigger opens nothing.
//! - A wait for the pointer ends as the card opens, moves or closes. A wait for keyboard focus
//!   ends as the card closes or the app opens or moves it, and outlives an open or a move by the
//!   pointer or focus, as vercel's focus timer does: focus that rested on another trigger before
//!   the pointer opened the card moves the card there once its delay runs out.
//! - Opening moves no focus. Tab from the trigger of an open card moves into the card, and
//!   Shift-Tab from its first stop goes back to the trigger. Tab past its last stop moves focus
//!   on to what follows the trigger. The card closes as focus lands there (`FocusOut`), or moves
//!   there when that is another of its triggers.
//! - A card the pointer opened closes [`HoverCardPolicy::close_delay`] after the pointer leaves
//!   both the trigger and the card. Entering either again within that time keeps it. Focus in
//!   the card when that time runs out keeps it too.
//! - Keyboard focus arriving on the trigger of a card the pointer opened makes the card the
//!   keyboard's, and the pointer leaving no longer closes it. A card the keyboard or the app
//!   opened never closes for the pointer.
//! - Triggers that name the same card ([`CardTrigger::card`]) share it, as vercel's controller
//!   connects them. At most one of them shows it. The pointer or keyboard focus arriving on
//!   another trigger of an open card moves the card there at once, with no close and no delay.
//!   That is vercel's changeset `hover-card-focus-takeover`. Keyboard focus inside a card that
//!   moves stays inside it: the host puts it on the element of the new content with the same
//!   key, else on the card.
//! - A card the pointer opens closes every other card the pointer opened, unless its trigger
//!   is inside that card or keyboard focus is.
//! - Focus moving to an element outside the card closes it (`FocusOut`). The card's own
//!   triggers and the popups open inside it count as inside. With the host's answers
//!   ([`Overlays::poll_within`](crate::overlay::Overlays::poll_within)) focus is in the card
//!   only where the host's tree puts it, so a page control keyed like the card's content is
//!   the page's. Escape, a press outside the card and its trigger, and the window losing focus
//!   close it too. A press outside closes it as one even when it took focus.
//! - Escape and the app's close while focus is in the card give focus back to the trigger it
//!   shows from. No other close moves focus, though the host may hand focus in the content
//!   back to the trigger as the content goes. Focus that a close gives back to the trigger
//!   opens nothing until focus leaves it and comes back. Focus that rests anywhere else first,
//!   where the app put it, ends that, on an unkeyed element or nowhere too: focus arriving on
//!   the trigger later opens the card after its delay.
//! - A press on the trigger neither opens nor closes the card. The trigger keeps its own
//!   action, as a link follows its link.
//! - The trigger keeps its own role and gains no `hasPopup`, `expanded`, `controls` or
//!   description, and the card has no role. vercel tests both, so no APG guidance fills a gap.
//!
//! Where this differs from vercel:
//!
//! - The safe path from trigger to card is the close delay alone. vercel also keeps the card
//!   while the pointer stays inside the convex hull of the trigger and the card, however slow
//!   the crossing. The tooltip here has no such hull either.
//! - A trigger's payload is its key. The host builds the card's content for the trigger it
//!   shows from. vercel hands the content an app value and calls `onPayloadChange`.
//! - The popups open inside a card close as the card moves to another trigger
//!   (`ParentClose`), since they belong to the content of the trigger it left.
//! - A card the pointer opens closes another card with `Takeover`, where vercel reports
//!   `trigger-hover`. A card that moves to another of its triggers closes no other card.
//! - vercel's `close-press` belongs to a close part, which a hover card has none of. The host
//!   closes a card from its own code with `Programmatic`. vercel's `anchor-hidden` fires when
//!   the trigger scrolls out of view. Here `TriggerGone` fires when the view stops building
//!   the trigger or builds it for another card, and `Disabled` when it builds the trigger with
//!   no card.
//! - Tab past the card's last stop gets to what follows the trigger by way of the trigger: the
//!   host focuses the trigger and sends Tab on from there, since the card it mounts apart from
//!   the page has no place in the page's Tab order. So focus rests on the trigger for a frame
//!   before it lands, and the card stays open until it does. vercel's focus lands there at once.
//!   The card closing or moving to another trigger, Escape, a press or focus moving off the
//!   trigger in that frame cancels the Tab, and focus stays where they leave it wherever the
//!   host asks about that Tab ([`Overlays::heard_tab`](crate::overlay::Overlays::heard_tab))
//!   before acting on it.
//! - Focus that was inside the card or on its trigger moving to nothing closes the card, as
//!   it closes a popover here. vercel keeps the card open when that focus was in the card.
//! - The window losing focus drops a wait for keyboard focus on a trigger
//!   ([`Overlays::window_blur`](crate::overlay::Overlays::window_blur)). vercel's focus timer
//!   runs on through the blur and opens the card. A wait for the pointer runs on in both.
//! - vercel ignores a touch pointer. Here the host reports only a pointer that hovers.

use std::collections::HashMap;

use crate::hover::{Held, Hold, Waiting};
use crate::overlay::{PopupId, Within};
use crate::popup::{CloseReason, Opener};
use crate::tooltip::TipPart;

/// Seconds, on the host's clock. The default is vercel's: 0.6 and 0.3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoverCardPolicy {
    /// The pointer rests on a trigger this long, or keyboard focus stays on it, before its card
    /// opens.
    pub delay: f64,
    /// A card the pointer opened outlives the pointer leaving both its trigger and the card by
    /// this long. The pointer entering either again within it keeps the card.
    pub close_delay: f64,
}

impl Default for HoverCardPolicy {
    fn default() -> Self {
        HoverCardPolicy {
            delay: 0.6,
            close_delay: 0.3,
        }
    }
}

/// A hover card's trigger as the view built it, for
/// [`Overlays::set_card_triggers`](crate::overlay::Overlays::set_card_triggers).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardTrigger {
    /// The card's name. Triggers that give the same name share one card.
    pub card: &'static str,
    /// The card's timing.
    pub policy: HoverCardPolicy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pending {
    pub(crate) waiting: Waiting,
    pub(crate) card: CardTrigger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HandOver {
    pub(crate) from: PopupId,
    pub(crate) to: &'static str,
    pub(crate) within: Within,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Due {
    pub(crate) focus: Option<Pending>,
    pub(crate) pointer: Option<Pending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gone {
    Unfocused,
    UnderFocus,
    TabbedOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Left {
    FocusReturns {
        trigger: &'static str,
        /// The triggers whose content the card could show as it closed: the one it showed
        /// from, and those it moved from since the poll before.
        shown_at: Vec<PopupId>,
    },
    TabbedOut {
        from: &'static str,
        card: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    card: CardTrigger,
    hold: Hold,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HoverCards {
    triggers: HashMap<&'static str, CardTrigger>,
    pointer: Option<Pending>,
    focus: Option<Pending>,
    shown: HashMap<PopupId, Shown>,
    left: Option<Left>,
}

impl HoverCards {
    pub(crate) fn set_triggers(
        &mut self,
        triggers: impl IntoIterator<Item = (&'static str, CardTrigger)>,
    ) -> Vec<(PopupId, CloseReason)> {
        self.triggers = triggers.into_iter().collect();
        let triggers = &self.triggers;
        let still_its = |pending: Option<Pending>| {
            pending.filter(|p| {
                let now = triggers.get(p.waiting.trigger);
                now.is_some_and(|now| now.card == p.card.card)
            })
        };
        (self.pointer, self.focus) = (still_its(self.pointer), still_its(self.focus));
        let mut gone: Vec<(PopupId, CloseReason)> = (self.shown.iter())
            .filter_map(|(id, shown)| match triggers.get(id.0) {
                None => Some((*id, CloseReason::Disabled)),
                Some(now) if now.card != shown.card.card => Some((*id, CloseReason::TriggerGone)),
                Some(_) => None,
            })
            .collect();
        gone.sort_unstable_by_key(|(id, _)| id.0);
        gone
    }

    pub(crate) fn trigger(&self, key: Option<&str>) -> Option<(&'static str, CardTrigger)> {
        self.triggers
            .get_key_value(key?)
            .map(|(key, card)| (*key, *card))
    }

    pub(crate) fn is_trigger_of(&self, key: &str, id: PopupId) -> bool {
        let card = self.shown.get(&id).map(|shown| shown.card.card);
        card.is_some_and(|card| self.triggers.get(key).is_some_and(|t| t.card == card))
    }

    pub(crate) fn is_card(&self, id: PopupId) -> bool {
        self.shown.contains_key(&id)
    }

    pub(crate) fn showing(&self, card: &str) -> Option<PopupId> {
        self.shown
            .iter()
            .find(|(_, shown)| shown.card.card == card)
            .map(|(id, _)| *id)
    }

    pub(crate) fn open_cards(&self) -> Vec<PopupId> {
        let mut open: Vec<PopupId> = self.shown.keys().copied().collect();
        open.sort_unstable_by_key(|id| id.0);
        open
    }

    pub(crate) fn held(&self, id: PopupId) -> Held {
        self.shown
            .get(&id)
            .map_or_else(Held::default, |shown| shown.hold.held())
    }

    pub(crate) fn opened(&mut self, id: PopupId, card: CardTrigger, held: Held, by: Opener) {
        let hold = Hold::new(held);
        self.shown.insert(id, Shown { card, hold });
        self.shown_by(card.card, by);
    }

    pub(crate) fn moved(&mut self, from: PopupId, to: PopupId, held: Held, by: Opener) {
        if let Some(shown) = self.shown.remove(&from) {
            let hold = Hold::new(held);
            self.shown.insert(to, Shown { hold, ..shown });
            self.shown_by(shown.card.card, by);
        }
    }

    /// Card `card` shows where `by` put it. The pointer's wait for it ends, and keyboard
    /// focus's ends too when the app put it there.
    pub(crate) fn shown_by(&mut self, card: &str, by: Opener) {
        self.drop_pointer(card);
        if by == Opener::Programmatic {
            self.drop_focus(card);
        }
    }

    /// Card `id` closed, as `gone` says, having moved from `moved_from` since the last poll.
    pub(crate) fn closed(&mut self, id: PopupId, gone: Gone, moved_from: &[PopupId]) {
        let Some(shown) = self.shown.remove(&id) else {
            return;
        };
        let card = shown.card.card;
        self.drop_pointer(card);
        self.drop_focus(card);
        match gone {
            Gone::Unfocused => {}
            Gone::UnderFocus => {
                let shown_at = std::iter::once(id).chain(moved_from.iter().copied());
                let (trigger, shown_at) = (id.0, shown_at.collect());
                self.left = Some(Left::FocusReturns { trigger, shown_at });
            }
            Gone::TabbedOut => self.left = Some(Left::TabbedOut { from: id.0, card }),
        }
    }

    fn drop_pointer(&mut self, card: &str) {
        if self.pointer.is_some_and(|p| p.card.card == card) {
            self.pointer = None;
        }
    }

    fn drop_focus(&mut self, card: &str) {
        if self.focus.is_some_and(|p| p.card.card == card) {
            self.focus = None;
        }
    }

    pub(crate) fn hold(&mut self, id: PopupId, change: impl FnOnce(&mut Held), now: f64) {
        if let Some(shown) = self.shown.get_mut(&id) {
            let grace = shown.card.policy.close_delay;
            shown.hold.set(change, now, grace);
        }
    }

    pub(crate) fn pointer(
        &mut self,
        trigger: &'static str,
        card: CardTrigger,
        within: Within,
        part: TipPart,
        inside: bool,
        now: f64,
    ) -> Option<HandOver> {
        let id = PopupId(trigger);
        match (part, inside) {
            (TipPart::Trigger, true) => {
                let listed = self.triggers.get(trigger).map(|listed| listed.card);
                if listed != Some(card.card) {
                    return None;
                }
                match self.showing(card.card) {
                    Some(open) if open == id => {
                        self.hold(id, |held| held.pointer_on_trigger = true, now);
                        None
                    }
                    Some(from) => Some(HandOver {
                        from,
                        to: trigger,
                        within,
                    }),
                    None => {
                        let waiting = Waiting::new(trigger, within, now, card.policy.delay);
                        self.pointer = Some(Pending { waiting, card });
                        None
                    }
                }
            }
            (TipPart::Trigger, false) => {
                if self.pointer.is_some_and(|p| p.waiting.trigger == trigger) {
                    self.pointer = None;
                }
                self.hold(id, |held| held.pointer_on_trigger = false, now);
                None
            }
            (TipPart::Content, inside) => {
                self.hold(id, |held| held.pointer_on_content = inside, now);
                None
            }
        }
    }

    /// What the last card to close left for this poll's focus, focus on `key` having `moved`
    /// since the last poll or not: to another key, or between unkeyed focus and none. A Tab out
    /// waits for focus to move off the trigger it went on from. Focus going back to the trigger
    /// waits for focus to land there, while focus stays where the close found it or in the
    /// content the card showed (`in_content`, asked of [`Left::FocusReturns`]'s `shown_at`): a
    /// close made after the host's view last ran gives focus back only once the view runs
    /// again. Focus resting anywhere else, keyed, unkeyed or nowhere, ends it.
    pub(crate) fn take_left(
        &mut self,
        key: Option<&str>,
        moved: bool,
        in_content: impl FnOnce(&[PopupId]) -> bool,
    ) -> Option<Left> {
        let keep = match self.left.as_ref()? {
            Left::TabbedOut { from, .. } => !moved || key == Some(*from),
            Left::FocusReturns { trigger, .. } if key == Some(*trigger) => !moved,
            Left::FocusReturns { shown_at, .. } => !moved || in_content(shown_at),
        };
        match keep {
            true => None,
            false => self.left.take().filter(|_| moved),
        }
    }

    pub(crate) fn focus_arrived(
        &mut self,
        trigger: &'static str,
        card: CardTrigger,
        within: Within,
        left: Option<&Left>,
        now: f64,
    ) -> bool {
        let tabbed_on = matches!(left, Some(Left::TabbedOut { card: c, .. }) if *c == card.card);
        if self.showing(card.card).is_some() || tabbed_on {
            return true;
        }
        // Focus a close sent back to the trigger came from the card, as vercel's
        // `isFocusFromKeyboard` tells, so it opens nothing.
        let returned = matches!(left, Some(Left::FocusReturns { trigger: t, .. }) if *t == trigger);
        if !returned {
            let waiting = Waiting::new(trigger, within, now, card.policy.delay);
            self.focus = Some(Pending { waiting, card });
        }
        false
    }

    pub(crate) fn focus_moved(&mut self, key: Option<&str>) {
        if self.focus.is_some_and(|p| Some(p.waiting.trigger) != key) {
            self.focus = None;
        }
    }

    pub(crate) fn due(&mut self, now: f64) -> Due {
        let take = |pending: &mut Option<Pending>| {
            pending
                .filter(|p| p.waiting.is_due(now))
                .inspect(|_| *pending = None)
        };
        let focus = take(&mut self.focus);
        if let Some(focus) = focus {
            self.drop_pointer(focus.card.card);
        }
        let pointer = take(&mut self.pointer);
        Due { focus, pointer }
    }

    pub(crate) fn rested_out(&self, now: f64) -> Vec<PopupId> {
        let mut due: Vec<PopupId> = (self.shown.iter())
            .filter(|(_, shown)| shown.hold.is_due(now))
            .map(|(id, _)| *id)
            .collect();
        due.sort_unstable_by_key(|id| id.0);
        due
    }

    pub(crate) fn next_wake(&self) -> Option<f64> {
        let waits = [self.pointer, self.focus].into_iter().flatten();
        let waits = waits.map(|pending| pending.waiting.due);
        let holds = self
            .shown
            .values()
            .filter_map(|shown| shown.hold.hides_at());
        waits.chain(holds).min_by(f64::total_cmp)
    }
}
