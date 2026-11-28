//! The window's open popups: which are open, how they nest, and what the window's `poll`
//! watches for them. The app owns one [`Overlays`] per window, and every popup widget reads and
//! writes its phase here. So a parent closes its open descendants first, as state, and one
//! `poll` runs every focus rule and timer.
//!
//! The nesting is a tree whose root is the page: each open popup names the popup it opened from
//! ([`Within`]). Modals form a single path through it, because opening a modal beside an open
//! one closes that one first. Non-modal popups hang off any node.
//!
//! Everything here is plain data. Keys are strings the host chose, time is seconds on the
//! host's clock, and focus comes in as a [`FocusAt`] the host parsed.

use std::collections::HashMap;

use crate::Direction;
use crate::popup::{
    Change, CloseReason, Input, Opener, OutsidePress, OutsideTarget, Phase, Popup, PopupPolicy,
    ReturnPlan, ReturnTarget, Session, TabMode,
};
use crate::tooltip::{TipChange, TipPart, TooltipGroup, TooltipPolicy};

/// One popup widget in a window, by its scope, which is also its trigger's key. Unique per
/// window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PopupId(pub &'static str);

/// Where a popup opens from: the page, or the open popup whose content holds its trigger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Within(Option<PopupId>);

impl Within {
    /// The page, outside every popup.
    pub const PAGE: Within = Within(None);

    /// Popup `id`, whose content holds the trigger.
    pub const fn popup(id: PopupId) -> Self {
        Within(Some(id))
    }

    /// The popup it opens from, `None` for the page.
    pub fn parent(self) -> Option<PopupId> {
        self.0
    }
}

/// Where a mouse button went down, for [`Overlays::press_seen`]: on popup `popup`'s trigger or
/// surface, the nearest one when they nest. The host's hit test finds the element the press
/// goes to, and the nearest trigger or surface holding it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Landing {
    /// The popup whose trigger or surface the press landed on.
    pub popup: PopupId,
    /// Where `popup` opens from, which is where its trigger is laid out.
    pub within: Within,
}

/// Something open in the window: a popup widget, or the one tooltip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Overlay {
    /// A popup widget, by its id.
    Popup(PopupId),
    /// The tooltip of the trigger with this key.
    Tooltip(&'static str),
}

/// Which of a flow popup's two edge stops ([`Part::Edge`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The stop mounted before the content: the way in, and Shift-Tab's way back to the trigger.
    Start,
    /// The stop mounted after the content: Tab past the last stop lands there and closes the popup.
    End,
}

/// What a focused element is to the popup whose scope its key carries, as the host reads the
/// key. The scope is checked against the open popups here, so a key that only looks like a
/// part belongs to nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Part<'a> {
    /// One of the two stops a flow popup mounts first and last in its surface. Focus lands on
    /// one only by Tab, so it tells which way Tab left.
    Edge(&'a str, Edge),
    /// The surface of the popup with this scope: the popup itself, not an element in it.
    Surface(&'a str),
    /// An element the host keyed under the popup's scope: a row, a title, app content.
    Content(&'a str),
    /// Anything else: a trigger (its key is its popup's id) or an element of the app's.
    Other,
}

/// What holds keyboard focus as `poll` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FocusAt<'a> {
    /// Nothing has keyboard focus.
    Nothing,
    /// An element the host has no name for, or names by position only. Nothing tells it from
    /// another such element, so it is inside no popup.
    Unkeyed,
    /// An element the host names by key.
    Element {
        /// The host's name for the element, compared only for equality.
        key: &'a str,
        /// Which popup part the key names, if any.
        part: Part<'a>,
    },
}

impl<'a> FocusAt<'a> {
    fn key(self) -> Option<&'a str> {
        match self {
            FocusAt::Nothing | FocusAt::Unkeyed => None,
            FocusAt::Element { key, .. } => Some(key),
        }
    }
}

/// Where the view last built a library trigger. The host reports every trigger of a frame
/// together ([`Overlays::set_sites`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// The level the view built it in: the page, or the popup whose content holds it.
    pub within: Within,
    /// It has a tooltip: keyboard focus on it opens that tooltip at once.
    pub tooltip: bool,
}

/// A popup or tooltip the window closed, and where focus goes: the host carries out `plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    /// The popup or tooltip that closed.
    pub overlay: Overlay,
    /// What opened it.
    pub opened_by: Opener,
    /// Why it closed.
    pub reason: CloseReason,
    /// `ReturnTarget::None` unless focus was inside it and has to go somewhere: a flow popup
    /// that Tab left, or a popup closed by an Escape that cost it its focus
    /// ([`Overlays::escape_unfocused`]).
    pub plan: ReturnPlan,
}

/// A popup or tooltip that closed with another popup's commit: a descendant of the one that
/// closed, or what an opening modal took over. It asks for no focus move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cascaded {
    /// The popup or tooltip that closed.
    pub overlay: Overlay,
    /// What opened it.
    pub opened_by: Opener,
    /// Why it closed: `ParentClose` for a descendant, `Takeover` for what a modal took over.
    pub reason: CloseReason,
}

/// A focus move `poll` asks of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMove {
    /// Replay Tab from where focus is: a flow popup's start edge on to its first stop.
    Tab,
    /// Focus the popup's trigger: Shift-Tab left a flow popup's first stop for its start edge.
    Trigger {
        /// The popup whose trigger takes focus.
        id: PopupId,
        /// Whether focus shows its ring.
        ring: bool,
    },
    /// The popup's own surface: a flow popup with no Tab stops.
    Surface {
        /// The popup whose surface takes focus.
        id: PopupId,
        /// Whether focus shows its ring, as it does when the keyboard opened the popup.
        ring: bool,
    },
    /// Keep focus where it is and hide its ring: the replayed Tab showed one after a press
    /// opened the popup.
    HideRing,
}

/// A tooltip that started showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The key of the trigger whose tooltip shows.
    pub trigger: &'static str,
    /// It skipped its delay (keyboard focus, a warm group, a takeover): the host may cut its
    /// entrance motion.
    pub instant: bool,
}

/// What [`Overlays::poll`] found, for the host to carry out.
#[must_use = "carry out each close's plan and each focus move, then re-arm the wake"]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Polled {
    /// Every popup and tooltip the poll closed, each with the focus plan the host carries out.
    pub closed: Vec<Closed>,
    /// The focus moves the host carries out, in order.
    pub moves: Vec<FocusMove>,
    /// The tooltip that started showing in this poll.
    pub shown: Option<Shown>,
    /// When to run `poll` again for a timer, on the same clock as `now`.
    pub wake: Option<f64>,
    /// Focus left this popup for an element the host can't name ([`FocusAt::Unkeyed`]) on an
    /// input the popup saw, so the element is likely in its content. The popup closes all the
    /// same. Reported once per window, for the host to tell the developer to key the control.
    pub unkeyed_focus: Option<PopupId>,
    /// A popup's own timer rang ([`Overlays::tick_at`]), which its widget's view answers. A
    /// host whose views run only when woken wakes for that answer.
    pub ticked: bool,
    /// A widget's own poll just went missing ([`Overlays::widget_poll_missing`]): the view
    /// has to run to report it.
    pub poll_went_missing: bool,
    /// State the view reads changed.
    pub changed: bool,
}

/// What an Escape heard by a level's key handler should do.
#[derive(Clone, Debug, PartialEq)]
pub enum Escaped {
    /// The handler's own popup is the topmost thing open in its subtree: it runs its own
    /// dismissal, which the app may refuse.
    Own,
    /// Something above it closed instead (a tooltip, a popover inside a dialog): consume the
    /// key. Focus stays where it is, unless a plan says otherwise
    /// ([`Overlays::escape_unfocused`]).
    Closed(Vec<Closed>),
    /// Nothing for this handler to close: let the key go on. A modal on top takes the key
    /// through the host's own dismissal.
    Nothing,
}

/// The window's open popups. See the module docs.
#[derive(Clone, Debug, Default)]
pub struct Overlays {
    window_blurred: bool,
    open: OpenTree,
    sessions: HashMap<PopupId, Session>,
    sites: HashMap<&'static str, Site>,
    tooltips: TooltipGroup,
    at_last_poll: FocusAtLastPoll,
    health: Health,
    owed_polls: HashMap<PopupId, Owed>,
    reported_unkeyed_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owed {
    NoWindowPollYet,
    ThroughOneWindowPoll,
    PollMissing,
}

/// The open popups in open order: a popup joins after its parent.
#[derive(Clone, Debug, Default)]
struct OpenTree(Vec<Open>);

impl OpenTree {
    fn parents_first(&self) -> impl Iterator<Item = &Open> {
        self.0.iter()
    }

    fn parents_first_mut(&mut self) -> impl Iterator<Item = &mut Open> {
        self.0.iter_mut()
    }

    fn children_first(&self) -> impl Iterator<Item = &Open> {
        self.0.iter().rev()
    }

    fn get(&self, id: PopupId) -> Option<&Open> {
        self.0.iter().find(|open| open.id == id)
    }

    fn get_mut(&mut self, id: PopupId) -> Option<&mut Open> {
        self.0.iter_mut().find(|open| open.id == id)
    }

    fn join(&mut self, open: Open) {
        self.0.push(open);
    }

    fn leave(&mut self, id: PopupId) {
        self.0.retain(|open| open.id != id);
    }

    /// Hangs `id` under `parent`, then moves whatever now comes before its parent to just
    /// after it. A popup left with no open parent hangs off the page.
    fn move_under(&mut self, id: PopupId, parent: Option<PopupId>) {
        let mut waiting = std::mem::take(&mut self.0);
        for open in waiting.iter_mut().filter(|open| open.id == id) {
            open.parent = parent;
        }
        while let Some(next) = waiting
            .iter()
            .position(|open| open.parent.is_none_or(|parent| self.get(parent).is_some()))
        {
            self.0.push(waiting.remove(next));
        }
        for mut open in waiting {
            open.parent = None;
            self.0.push(open);
        }
    }
}

#[derive(Clone, Debug)]
struct Open {
    id: PopupId,
    parent: Option<PopupId>,
    policy: PopupPolicy,
    opened_by: Opener,
    session: Session,
    watch: Watch,
    tick: Tick,
    settled_by_poll: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tick {
    due: Option<f64>,
    rung: u64,
}

impl Open {
    fn popup(&self) -> Popup {
        Popup::opened_in(self.policy, self.opened_by, self.session)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Watch {
    had_focus: bool,
    flow: Flow,
    pointer_over: bool,
    /// Since the last poll its surface heard a key, or a popup open inside it heard one or
    /// was closed by its widget, which only an input it took does.
    saw_input: bool,
    observed: Option<String>,
    /// Its observer saw a press land outside it since the last poll.
    pressed_outside: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flow {
    #[default]
    EdgesLeave,
    TabFromStart,
    TabInFlight(NoStops),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoStops {
    RestOnSurface,
    TabPastTrigger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusAsHeard {
    Kept,
    Cleared,
}

/// How [`Overlays::poll`] tells focus inside a popup's surface: from the host, or by the
/// observed guess.
enum Inside<'a> {
    Told(&'a dyn Fn(PopupId) -> bool),
    Guessed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FocusAtLastPoll {
    key: Option<String>,
    ring: bool,
}

/// Whether every frame that brought an input ran the window's poll. A frame is one value of the
/// host's clock, and its inputs carry the clock its poll got. That holds for the frame a resting
/// window's timer asks for too, which runs no poll of its own: its inputs carry the clock of
/// the timer's poll (anomalyco/rune#2072). So an input at any other clock came in a frame
/// without a poll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Health {
    polled: Option<f64>,
    missed: bool,
}

impl Health {
    fn input(&mut self, now: f64) {
        if self.polled != Some(now) {
            self.missed = true;
        }
    }

    fn poll(&mut self, now: f64) {
        *self = Health {
            polled: Some(now),
            missed: false,
        };
    }
}

const NO_MOVE: ReturnPlan = ReturnPlan {
    target: ReturnTarget::None,
    visible: false,
};

impl Overlays {
    /// A window with nothing open and the default [`TooltipPolicy`].
    pub fn new() -> Self {
        Overlays::default()
    }

    /// A window with nothing open whose tooltips follow `policy`.
    pub fn with_tooltips(policy: TooltipPolicy) -> Self {
        Overlays {
            tooltips: TooltipGroup::new(policy),
            ..Overlays::default()
        }
    }

    /// Popup `id` as it stands: its stored phase while open, else closed under `policy`, in the
    /// session it reached last. Widgets copy it out, drive it, and hand it back with
    /// [`Overlays::commit`].
    pub fn popup(&self, id: PopupId, policy: PopupPolicy) -> Popup {
        match self.open.get(id) {
            Some(open) => open.popup(),
            None => {
                let session = self.sessions.get(&id).copied().unwrap_or_default();
                Popup::closed_in(policy, session.for_popup(id))
            }
        }
    }

    /// Whether popup `id` is open.
    pub fn is_open(&self, id: PopupId) -> bool {
        self.open.get(id).is_some()
    }

    /// The open popups in open order, each with the level it opened from. A parent comes
    /// before its children.
    pub fn opened(&self) -> impl Iterator<Item = (PopupId, Within)> + '_ {
        self.open
            .parents_first()
            .map(|open| (open.id, Within(open.parent)))
    }

    /// The tooltip that shows now, by its trigger's key.
    pub fn tooltip(&self) -> Option<&'static str> {
        self.tooltips.shown().map(|(trigger, _)| trigger)
    }

    /// Where the view last built the trigger keyed `key`.
    pub fn site(&self, key: &str) -> Option<Site> {
        self.sites.get(key).copied()
    }

    /// The earliest timer due, on the clock `poll` gets: the tooltips', and each open popup's
    /// own ([`Overlays::tick_at`]).
    pub fn next_wake(&self) -> Option<f64> {
        let ticks = self.open.parents_first().filter_map(|open| open.tick.due);
        ticks
            .chain(self.tooltips.next_wake())
            .min_by(f64::total_cmp)
    }

    /// Open popup `id`'s widget has a timer of its own due at `due`, or none. `poll` wakes
    /// for it and, once it is due, rings it: [`Overlays::ticks`] goes up by one, `poll`
    /// reports a change, and the widget's view answers. The last call wins, so a widget
    /// states its next timer after every input it takes. Ignored while `id` is closed.
    pub fn tick_at(&mut self, id: PopupId, due: Option<f64>, now: f64) {
        self.health.input(now);
        if let Some(open) = self.open.get_mut(id) {
            open.tick.due = due;
        }
    }

    /// How many times open popup `id`'s own timer has rung since it opened: 0 while closed.
    /// A view that keys an element by it hears each ring once.
    pub fn ticks(&self, id: PopupId) -> u64 {
        self.open.get(id).map_or(0, |open| open.tick.rung)
    }

    /// An input reached the window in a frame whose `poll` never ran: the app's `poll` doesn't
    /// call the window's, so focus-out and timers don't run. Cleared by the next `poll`.
    ///
    /// A frame is one value of the host's clock. The host runs `poll` first in a frame and hands
    /// that frame's inputs the `now` it gave `poll`. The frame a timer's poll asks for polls no
    /// more, and its inputs get that poll's `now`. So an input at any other `now` than the last
    /// poll's arrived in a frame without one, as does any input before the first poll.
    pub fn poll_missing(&self) -> bool {
        self.health.missed
    }

    /// An input reached the window that no popup or tooltip took: the pointer moved over the
    /// page, a key reached the root. It changes nothing, and is checked against the frame's
    /// poll like every other input ([`Overlays::poll_missing`]), so an app whose popups see
    /// no input of their own still learns that its `poll` skips the window's.
    pub fn frame_input(&mut self, now: f64) {
        self.health.input(now);
    }

    /// Hands back the popup a widget drove (from [`Overlays::popup`]) and applies the
    /// difference. Committing the same phase twice changes nothing.
    ///
    /// - Closed to open: it joins the tree under `within`'s popup (the page when that isn't
    ///   open). A modal first closes every open modal that isn't its ancestor, with their
    ///   subtrees (`Takeover`), and the tooltip.
    /// - Open to closed: its open descendants close first, deepest first (`ParentClose`), with
    ///   a tooltip inside it. Then it leaves the tree.
    ///
    /// Returns what closed besides it. None of it moves focus: the host's modal stack unwinds
    /// focus when several levels close in one commit.
    pub fn commit(&mut self, id: PopupId, within: Within, popup: Popup, now: f64) -> Vec<Cascaded> {
        self.health.input(now);
        let session = popup.session().for_popup(id);
        self.sessions.insert(id, session);
        let mut closed = Vec::new();
        match (self.open.get_mut(id), popup.phase()) {
            (None, Phase::Open { by }) => {
                let parent = within.parent().filter(|parent| self.is_open(*parent));
                let policy = popup.policy();
                if policy.is_modal() {
                    for modal in self.modals_taken_over_under(parent) {
                        self.close_subtree(modal, CloseReason::Takeover, now, &mut closed);
                    }
                    self.close_tooltip(CloseReason::Takeover, now, &mut closed);
                }
                let flow = match policy.tab_mode() {
                    TabMode::Flow => Flow::TabFromStart,
                    TabMode::Close | TabMode::Trap | TabMode::Native => Flow::EdgesLeave,
                };
                self.open.join(Open {
                    id,
                    parent,
                    policy,
                    opened_by: by,
                    session,
                    watch: Watch {
                        flow,
                        ..Watch::default()
                    },
                    tick: Tick::default(),
                    settled_by_poll: false,
                });
            }
            (Some(open), Phase::Open { by }) => {
                open.policy = popup.policy();
                open.opened_by = by;
                open.session = session;
            }
            (Some(_), Phase::Closed) => {
                self.note_input(Within::popup(id));
                self.close_descendants(id, now, &mut closed);
                self.leave(id);
            }
            (None, Phase::Closed) => {}
        }
        closed
            .into_iter()
            .map(|closed| Cascaded {
                overlay: closed.overlay,
                opened_by: closed.opened_by,
                reason: closed.reason,
            })
            .collect()
    }

    /// The view built these library triggers, and no others: the frame's whole table, which
    /// replaces the last one. Repeatable.
    ///
    /// - A trigger the view no longer builds, or builds without its tooltip, loses its site,
    ///   and a tooltip showing for it hides.
    /// - An open popup whose trigger was in the last table and isn't in this one closes
    ///   (`TriggerGone`), its open descendants first (`ParentClose`). No focus moves: the view
    ///   builds the popup only where it builds the trigger, so the popup left the view too.
    /// - An open popup whose trigger moved to another level moves under that level's popup, so
    ///   that popup's close takes it along. A popup opened with no trigger in the view keeps
    ///   the level it was committed with.
    /// - Keyboard focus resting on a trigger that now has a tooltip shows it, as `poll` would.
    ///
    /// Returns the tooltip that started showing and whether state the view reads changed.
    pub fn set_sites(
        &mut self,
        sites: impl IntoIterator<Item = (&'static str, Site)>,
        now: f64,
    ) -> (Option<Shown>, bool) {
        self.health.input(now);
        let sites: HashMap<_, _> = sites.into_iter().collect();
        let gone: Vec<PopupId> = self
            .open
            .parents_first()
            .map(|open| open.id)
            .filter(|id| self.sites.contains_key(id.0) && !sites.contains_key(id.0))
            .collect();
        self.sites = sites;
        let mut closed = Vec::new();
        for id in gone {
            self.close_subtree(id, CloseReason::TriggerGone, now, &mut closed);
        }
        let moved = self.follow_triggers();
        let mut tips = Vec::new();
        let sites = &self.sites;
        self.tooltips.resite(
            |trigger| {
                let site = sites.get(trigger).filter(|site| site.tooltip)?;
                Some(site.within)
            },
            now,
            &mut tips,
        );
        if self.at_last_poll.ring
            && let Some((trigger, within)) = self.tooltip_trigger(self.at_last_poll.key.as_deref())
        {
            self.tooltips.focus(trigger, within, now, &mut tips);
        }
        (
            shown(&tips),
            !closed.is_empty() || moved || !tips.is_empty(),
        )
    }

    /// A flow popup's trigger sent Tab into it: the next end-edge landing means it has no
    /// stops.
    pub fn entering(&mut self, id: PopupId, now: f64) {
        self.health.input(now);
        if let Some(open) = self.open.get_mut(id) {
            open.watch.flow = Flow::TabInFlight(NoStops::TabPastTrigger);
        }
    }

    /// The pointer entered or left popup `id`'s surface.
    pub fn pointer_over(&mut self, id: PopupId, over: bool, now: f64) {
        self.health.input(now);
        if let Some(open) = self.open.get_mut(id) {
            open.watch.pointer_over = over;
        }
    }

    /// A mouse button went down somewhere in the window, and popup `id`'s observer saw it.
    /// `landed` is where it went ([`Landing`]), and `None` is anywhere off every trigger and
    /// surface. It is inside `id` on `id`'s own trigger or surface, or on one laid out within
    /// `id`: a popup open inside it, or a trigger in its content. That is judged now, against
    /// what is open as the button goes down. Each press counts, however many go down before
    /// the next [`Overlays::poll`], which closes `id` for one outside (rule 3). An observer
    /// that reports one press twice changes nothing.
    pub fn press_seen(&mut self, id: PopupId, landed: Option<Landing>, now: f64) {
        self.health.input(now);
        let inside = landed
            .is_some_and(|at| at.popup == id || self.in_subtree(at.within, Within::popup(id)));
        if let Some(open) = self.open.get_mut(id) {
            open.watch.pressed_outside |= !inside;
        }
    }

    /// Popup `id`'s surface heard a key, which it does only while focus is inside it. The
    /// popups it is open in saw that key too.
    pub fn heard_key(&mut self, id: PopupId, now: f64) {
        self.health.input(now);
        self.note_input(Within::popup(id));
    }

    /// The pointer entered or left a tooltip's trigger or its content. The host reports the
    /// two separately, and the tooltip stays while either holds it. Returns the tooltip that
    /// started showing and whether state the view reads changed; re-arm the wake from
    /// [`Overlays::next_wake`].
    pub fn tooltip_hover(
        &mut self,
        trigger: &'static str,
        within: Within,
        part: TipPart,
        inside: bool,
        now: f64,
    ) -> (Option<Shown>, bool) {
        self.health.input(now);
        let mut changes = Vec::new();
        self.tooltips
            .hover(trigger, within, part, inside, now, &mut changes);
        (shown(&changes), !changes.is_empty())
    }

    /// The tooltip trigger keyed `trigger` was pressed: its tooltip hides, and hover stays off
    /// while the pointer rests on it. Returns whether state the view reads changed.
    pub fn tooltip_pressed(&mut self, trigger: &'static str, now: f64) -> bool {
        self.health.input(now);
        let mut changes = Vec::new();
        self.tooltips.pressed(trigger, now, &mut changes);
        !changes.is_empty()
    }

    /// Escape, heard by the key handler of level `from` (the page's root, or a popup's
    /// surface). It goes to the topmost thing open in that level's subtree: the tooltip first,
    /// then the most recently opened popup.
    pub fn escape(&mut self, from: Within, now: f64) -> Escaped {
        self.escape_heard(from, FocusAsHeard::Kept, now)
    }

    /// [`Overlays::escape`] for an Escape that reached level `from` through the host's own
    /// dismissal of that level's modal, which took focus away before it reported the key. No
    /// key handler heard it, so focus was in something that keeps its keys, inside the popup
    /// that closes now. That popup asks for focus back by its policy.
    pub fn escape_unfocused(&mut self, from: Within, now: f64) -> Escaped {
        self.escape_heard(from, FocusAsHeard::Cleared, now)
    }

    fn escape_heard(&mut self, from: Within, focus: FocusAsHeard, now: f64) -> Escaped {
        self.health.input(now);
        let mut closed = Vec::new();
        if let Some((_, level)) = self.tooltips.shown()
            && self.in_subtree(level, from)
        {
            self.close_tooltip(CloseReason::Escape, now, &mut closed);
            if !closed.is_empty() {
                return Escaped::Closed(closed);
            }
        }
        let top = self
            .open
            .children_first()
            .find(|open| self.in_subtree(Within::popup(open.id), from));
        match top {
            Some(top) if from.parent() == Some(top.id) => Escaped::Own,
            Some(top) if !top.policy.is_modal() => {
                let (id, policy) = (top.id, top.policy);
                self.close_subtree(id, CloseReason::Escape, now, &mut closed);
                if let (FocusAsHeard::Cleared, Some(own)) = (focus, closed.last_mut()) {
                    own.plan = policy.return_plan(own.opened_by, CloseReason::Escape, true);
                }
                match closed.is_empty() {
                    true => Escaped::Nothing,
                    false => Escaped::Closed(closed),
                }
            }
            Some(_) | None => Escaped::Nothing,
        }
    }

    /// The window gained focus, or lost it ([`Overlays::window_blur`]).
    pub fn window_focus(&mut self, focused: bool, now: f64) -> Vec<Closed> {
        if !focused {
            return self.window_blur(now);
        }
        self.health.input(now);
        self.window_blurred = false;
        Vec::new()
    }

    /// Whether the window has focus, as last reported.
    pub fn window_focused(&self) -> bool {
        !self.window_blurred
    }

    /// Open popup `id`'s widget settles each close from a poll of its own, which the app runs
    /// right after the window's. From now on a close of `id`, whoever makes it, owes that
    /// poll ([`Overlays::owes_poll`]). Ignored while `id` is closed.
    pub fn settled_by_poll(&mut self, id: PopupId) {
        if let Some(open) = self.open.get_mut(id) {
            open.settled_by_poll = true;
        }
    }

    /// Popup `id`'s widget has work that only its own poll finishes: a close to settle, a
    /// typed edit to act on. [`Overlays::polled`] pays it.
    pub fn owes_poll(&mut self, id: PopupId, now: f64) {
        self.health.input(now);
        self.owed_polls.entry(id).or_insert(Owed::NoWindowPollYet);
    }

    /// Popup `id`'s widget ran its own poll.
    pub fn polled(&mut self, id: PopupId) {
        self.owed_polls.remove(&id);
    }

    /// A widget whose own poll was owed through two window polls and never ran: the app's
    /// `poll` doesn't run it. The first by name when there are several.
    pub fn widget_poll_missing(&self) -> Option<PopupId> {
        let overdue = self
            .owed_polls
            .iter()
            .filter(|(_, owed)| **owed == Owed::PollMissing);
        overdue.map(|(id, _)| *id).min_by_key(|id| id.0)
    }

    /// The window lost focus: every open popup whose policy says so closes, children first,
    /// and the tooltip hides. No focus moves.
    pub fn window_blur(&mut self, now: f64) -> Vec<Closed> {
        self.window_blurred = true;
        self.health.input(now);
        let mut closed = Vec::new();
        let blurred: Vec<PopupId> = self
            .open
            .children_first()
            .filter(|open| open.policy.window_blur())
            .map(|open| open.id)
            .collect();
        for id in blurred {
            self.close_subtree(id, CloseReason::WindowBlur, now, &mut closed);
        }
        self.close_tooltip(CloseReason::WindowBlur, now, &mut closed);
        closed
    }

    /// The window's per-frame rules, run from the app's one `poll` before the frame's input,
    /// with the `now` every input of that frame will carry ([`Overlays::poll_missing`]). `ring`
    /// is whether focus shows its ring, which the keyboard gives it and a press takes away.
    ///
    /// 1. **Flow edges.** Focus on a flow popup's start edge replays Tab into it after an open,
    ///    or goes back to the trigger after Shift-Tab left its first stop. Focus on its end
    ///    edge closes it with `Tab(Forward)` (plan: the trigger, then Tab on), or, when the Tab
    ///    that entered it found no stops, rests on its surface.
    /// 2. **Focus out.** A non-modal popup with a focus rule closes (`FocusOut`, no focus
    ///    move) when focus was inside it at the last poll and isn't now. So a popup opened
    ///    without focus moving in stays until focus has been inside once. Inside is:
    ///    - **owned:** its trigger, surface, edges and content keyed under it, a library
    ///      trigger built within it ([`Overlays::set_sites`]), or anything inside an open
    ///      descendant, which is everything while a modal descendant is open;
    ///    - **observed:** focus moved since the last poll, onto an element the host can name,
    ///      and the popup saw the input that moved it. Either its surface heard a key
    ///      ([`Overlays::heard_key`]), or a popup open inside it heard one or was closed by
    ///      its widget ([`Overlays::commit`]), or the pointer was over its surface
    ///      ([`Overlays::pointer_over`]) and focus arrived without the ring. The verdict
    ///      holds while focus stays on that element.
    ///
    ///    Anything else is outside, no focus at all included. So is an element the host
    ///    can't name ([`FocusAt::Unkeyed`]), wherever it is: nothing tells it from the same
    ///    name elsewhere, and a verdict kept for it would hold on the page too.
    /// 3. **Outside press.** A non-modal popup that dismisses on an outside press closes
    ///    (`OutsidePress`) when its observer saw a press land outside it since the last poll
    ///    ([`Overlays::press_seen`]), and focus leaving it didn't close it first. That
    ///    catches a press that moves no focus. When focus is still inside, the press took
    ///    none (`NonFocusable`), and focus goes back by the popup's policy; otherwise it stays
    ///    where it is (`Focusable`).
    /// 4. **Tooltip focus.** Keyboard focus resting on a tooltip trigger shows its tooltip at
    ///    once, whenever the trigger's site is known. Once that tooltip hides for any reason
    ///    (Escape, a press, a takeover), it stays hidden until focus moves. Focus arriving
    ///    there without the ring, or the ring dropping, is a press: the tooltip hides. A
    ///    tooltip hides when focus leaves its trigger, unless the pointer holds it. The ring
    ///    is judged as this poll leaves it: a ring that [`FocusMove::HideRing`] takes away
    ///    in the same poll is no ring.
    /// 5. **Timers.** A tooltip's open delay and leave grace, and each open popup's own timer
    ///    ([`Overlays::tick_at`]), which rings once it is due. A popup that rule 2 or 3 closed
    ///    rings none.
    ///
    /// Outermost popups are judged first, so a parent's close takes its children with it.
    pub fn poll(&mut self, now: f64, at: FocusAt<'_>, ring: bool) -> Polled {
        self.poll_judged(now, at, ring, &Inside::Guessed)
    }

    /// [`Overlays::poll`] for a host that can tell whether focus is in a popup's own surface,
    /// its content included, whatever the focused element's name. `in_surface` answers that
    /// for each open popup, and replaces the **observed** guess: focus on an element inside a
    /// popup's surface is inside, keyed or not, and focus anywhere else is inside only as
    /// **owned** says, on its trigger or in an open descendant.
    pub fn poll_within(
        &mut self,
        now: f64,
        at: FocusAt<'_>,
        ring: bool,
        in_surface: impl Fn(PopupId) -> bool,
    ) -> Polled {
        self.poll_judged(now, at, ring, &Inside::Told(&in_surface))
    }

    fn poll_judged(
        &mut self,
        now: f64,
        at: FocusAt<'_>,
        ring: bool,
        inside: &Inside<'_>,
    ) -> Polled {
        self.health.poll(now);
        let mut out = Polled::default();
        for owed in self.owed_polls.values_mut() {
            if *owed == Owed::ThroughOneWindowPoll {
                *owed = Owed::PollMissing;
                out.poll_went_missing = true;
            }
        }
        let moved = at.key() != self.at_last_poll.key.as_deref();

        for open in self.open.parents_first_mut() {
            let saw = open.watch.observe(at, ring, moved);
            let left_for_unkeyed = saw
                && at == FocusAt::Unkeyed
                && open.watch.had_focus
                && open.policy.watches_focus()
                && matches!(inside, Inside::Guessed);
            if left_for_unkeyed && !self.reported_unkeyed_focus {
                self.reported_unkeyed_focus = true;
                out.unkeyed_focus = Some(open.id);
            }
        }
        let watched: Vec<PopupId> = self
            .open
            .parents_first()
            .filter(|open| open.policy.watches_focus())
            .map(|open| open.id)
            .collect();
        for id in watched {
            if self.is_open(id) {
                self.watch(id, at, ring, now, inside, &mut out);
            }
        }

        self.outside_presses(at, now, inside, &mut out);

        for open in self.open.parents_first_mut() {
            if open.tick.due.is_some_and(|due| due <= now) {
                open.tick = Tick {
                    due: None,
                    rung: open.tick.rung + 1,
                };
                out.ticked = true;
            }
        }

        let ring_this_poll_leaves = ring && !out.moves.contains(&FocusMove::HideRing);
        let mut tips = Vec::new();
        self.tooltip_focus(at, ring_this_poll_leaves, moved, now, &mut tips);
        self.tooltips.tick(now, &mut tips);
        out.shown = shown(&tips);
        out.closed.extend(tips.into_iter().filter_map(hidden));

        self.at_last_poll = FocusAtLastPoll {
            key: at.key().map(str::to_owned),
            ring: ring_this_poll_leaves,
        };
        for owed in self.owed_polls.values_mut() {
            if *owed == Owed::NoWindowPollYet {
                *owed = Owed::ThroughOneWindowPoll;
            }
        }
        out.wake = self.next_wake();
        out.changed =
            !out.closed.is_empty() || out.shown.is_some() || out.ticked || out.poll_went_missing;
        out
    }

    fn outside_presses(
        &mut self,
        at: FocusAt<'_>,
        now: f64,
        judged: &Inside<'_>,
        out: &mut Polled,
    ) {
        let pressed: Vec<PopupId> = self
            .open
            .parents_first()
            .filter(|open| {
                open.watch.pressed_outside
                    && !open.policy.is_modal()
                    && open.policy.outside_press() != OutsidePress::Ignore
            })
            .map(|open| open.id)
            .collect();
        for id in pressed {
            if !self.is_open(id) {
                continue;
            }
            let target = match self.focus_is_inside(id, at, judged) {
                true => OutsideTarget::NonFocusable,
                false => OutsideTarget::Focusable,
            };
            let reason = CloseReason::OutsidePress(target);
            let policy = self.open.get(id).map(|open| open.policy);
            let from = out.closed.len();
            self.close_subtree(id, reason, now, &mut out.closed);
            if let (Some(policy), Some(own)) = (policy, out.closed[from..].last_mut()) {
                own.plan = policy.return_plan(own.opened_by, reason, false);
            }
        }
        for open in self.open.parents_first_mut() {
            open.watch.pressed_outside = false;
        }
    }

    fn watch(
        &mut self,
        id: PopupId,
        at: FocusAt<'_>,
        ring: bool,
        now: f64,
        judged: &Inside<'_>,
        out: &mut Polled,
    ) {
        let inside = self.focus_is_inside(id, at, judged);
        let Some(open) = self.open.get_mut(id) else {
            return;
        };
        let policy = open.policy;
        let by_keys = matches!(open.opened_by, Opener::Keyboard(_));
        let watch = &mut open.watch;
        let edge = match at {
            FocusAt::Element {
                part: Part::Edge(scope, edge),
                ..
            } if scope == id.0 => Some(edge),
            _ => None,
        };
        let close = match (watch.flow, edge) {
            (Flow::TabFromStart, Some(Edge::Start)) => {
                watch.flow = Flow::TabInFlight(NoStops::RestOnSurface);
                watch.had_focus = true;
                out.moves.push(FocusMove::Tab);
                None
            }
            (Flow::TabInFlight(_), Some(Edge::Start)) => None,
            (Flow::TabInFlight(NoStops::RestOnSurface), Some(Edge::End)) => {
                watch.flow = Flow::EdgesLeave;
                watch.had_focus = true;
                out.moves.push(FocusMove::Surface { id, ring: by_keys });
                None
            }
            (Flow::EdgesLeave, Some(Edge::Start)) => {
                out.moves.push(FocusMove::Trigger { id, ring: true });
                None
            }
            (
                Flow::TabFromStart | Flow::TabInFlight(NoStops::TabPastTrigger) | Flow::EdgesLeave,
                Some(Edge::End),
            ) => Some(CloseReason::Tab(Direction::Forward)),
            (flow, None) => {
                let in_content = inside && at.key() != Some(id.0);
                if in_content && flow != Flow::EdgesLeave {
                    watch.flow = Flow::EdgesLeave;
                    if flow == Flow::TabInFlight(NoStops::RestOnSurface) && !by_keys && ring {
                        out.moves.push(FocusMove::HideRing);
                    }
                }
                let left = watch.had_focus && !inside;
                watch.had_focus = inside;
                left.then_some(CloseReason::FocusOut)
            }
        };
        if let Some(reason) = close {
            let from = out.closed.len();
            self.close_subtree(id, reason, now, &mut out.closed);
            if let (CloseReason::Tab(_), Some(own)) = (reason, out.closed[from..].last_mut()) {
                own.plan = policy.return_plan(own.opened_by, reason, true);
            }
        }
    }

    fn focus_is_inside(&self, id: PopupId, at: FocusAt<'_>, judged: &Inside<'_>) -> bool {
        let level = Within::popup(id);
        let mut subtree = self
            .open
            .parents_first()
            .filter(|open| self.in_subtree(Within::popup(open.id), level));
        let in_surface = |open: &Open| match judged {
            Inside::Told(in_surface) => in_surface(open.id),
            Inside::Guessed => false,
        };
        let FocusAt::Element { key, part } = at else {
            return subtree
                .any(|open| in_surface(open) || (open.id != id && open.policy.is_modal()));
        };
        let observed = |open: &Open| match judged {
            Inside::Told(_) => false,
            Inside::Guessed => open.watch.observed.as_deref() == Some(key),
        };
        subtree.any(|open| {
            in_surface(open)
                || open.owns(key, part)
                || observed(open)
                || (open.id != id && open.policy.is_modal())
        }) || self
            .sites
            .get(key)
            .is_some_and(|site| self.in_subtree(site.within, level))
    }

    fn note_input(&mut self, level: Within) {
        let mut level = level;
        while let Some(open) = level.parent().and_then(|id| self.open.get_mut(id)) {
            open.watch.saw_input = true;
            level = Within(open.parent);
        }
    }

    fn tooltip_focus(
        &mut self,
        at: FocusAt<'_>,
        ring: bool,
        moved: bool,
        now: f64,
        out: &mut Vec<TipChange>,
    ) {
        if moved {
            self.tooltips.focus_moved(now, out);
        }
        let Some((trigger, within)) = self.tooltip_trigger(at.key()) else {
            return;
        };
        if ring {
            self.tooltips.focus(trigger, within, now, out);
        } else if moved || self.at_last_poll.ring {
            self.tooltips.pressed(trigger, now, out);
        }
    }

    fn tooltip_trigger(&self, key: Option<&str>) -> Option<(&'static str, Within)> {
        let (key, site) = self.sites.get_key_value(key?)?;
        site.tooltip.then_some((*key, site.within))
    }

    fn follow_triggers(&mut self) -> bool {
        let moved: Vec<(PopupId, Option<PopupId>)> = self
            .open
            .parents_first()
            .filter_map(|open| {
                let site = self.sites.get(open.id.0)?;
                let parent = site.within.parent().filter(|parent| self.is_open(*parent));
                (parent != open.parent).then_some((open.id, parent))
            })
            .collect();
        for (id, parent) in &moved {
            self.open.move_under(*id, *parent);
        }
        !moved.is_empty()
    }

    fn modals_taken_over_under(&self, parent: Option<PopupId>) -> Vec<PopupId> {
        let level = parent.map_or(Within::PAGE, Within::popup);
        self.open
            .parents_first()
            .filter(|open| open.policy.is_modal())
            .filter(|open| !self.in_subtree(level, Within::popup(open.id)))
            .map(|open| open.id)
            .collect()
    }

    fn close_subtree(&mut self, id: PopupId, reason: CloseReason, now: f64, out: &mut Vec<Closed>) {
        let Some(open) = self.open.get(id) else {
            return;
        };
        let mut popup = open.popup();
        let Some(Change::Closed { opened_by, .. }) = popup.apply(Input::Close(reason)) else {
            return;
        };
        self.close_descendants(id, now, out);
        self.sessions.insert(id, popup.session());
        self.leave(id);
        out.push(Closed {
            overlay: Overlay::Popup(id),
            opened_by,
            reason,
            plan: NO_MOVE,
        });
    }

    fn leave(&mut self, id: PopupId) {
        if self.open.get(id).is_some_and(|open| open.settled_by_poll) {
            self.owed_polls.entry(id).or_insert(Owed::NoWindowPollYet);
        }
        self.open.leave(id);
    }

    fn close_descendants(&mut self, id: PopupId, now: f64, out: &mut Vec<Closed>) {
        let level = Within::popup(id);
        if self
            .tooltips
            .level()
            .is_some_and(|tip| self.in_subtree(tip, level))
        {
            self.close_tooltip(CloseReason::ParentClose, now, out);
        }
        if self
            .tooltips
            .pointer_level()
            .is_some_and(|pointer| self.in_subtree(pointer, level))
        {
            self.tooltips.forget_pointer();
        }
        let descendants: Vec<PopupId> = self
            .open
            .children_first()
            .filter(|open| open.id != id && self.in_subtree(Within::popup(open.id), level))
            .map(|open| open.id)
            .collect();
        for child in descendants {
            self.close_subtree(child, CloseReason::ParentClose, now, out);
        }
    }

    fn close_tooltip(&mut self, reason: CloseReason, now: f64, out: &mut Vec<Closed>) {
        let mut changes = Vec::new();
        self.tooltips.close(reason, now, &mut changes);
        out.extend(changes.into_iter().filter_map(hidden));
    }

    fn in_subtree(&self, at: Within, from: Within) -> bool {
        let mut level = at;
        loop {
            if level == from {
                return true;
            }
            match level.parent().and_then(|id| self.open.get(id)) {
                Some(open) => level = Within(open.parent),
                None => return from == Within::PAGE,
            }
        }
    }
}

impl Open {
    fn owns(&self, key: &str, part: Part<'_>) -> bool {
        match part {
            Part::Edge(scope, _) | Part::Surface(scope) | Part::Content(scope) => {
                scope == self.id.0
            }
            Part::Other => key == self.id.0,
        }
    }
}

impl Watch {
    fn observe(&mut self, at: FocusAt<'_>, ring: bool, moved: bool) -> bool {
        let saw = moved && (self.saw_input || (self.pointer_over && !ring));
        if moved {
            self.observed = at.key().filter(|_| saw).map(str::to_owned);
        }
        self.saw_input = false;
        saw
    }
}

fn shown(changes: &[TipChange]) -> Option<Shown> {
    changes.iter().rev().find_map(|change| match *change {
        TipChange::Shown { trigger, instant } => Some(Shown { trigger, instant }),
        TipChange::Hidden { .. } => None,
    })
}

fn hidden(change: TipChange) -> Option<Closed> {
    match change {
        TipChange::Hidden {
            trigger,
            opened_by,
            reason,
        } => Some(Closed {
            overlay: Overlay::Tooltip(trigger),
            opened_by,
            reason,
            plan: NO_MOVE,
        }),
        TipChange::Shown { .. } => None,
    }
}
