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

use std::collections::{HashMap, HashSet};

use crate::Direction;
use crate::hover::Held;
use crate::hover_card::{CardTrigger, Due, Gone, HandOver, HoverCards, Left};
use crate::navigation_menu::{Act, Bar, NavMenus, NavPointer};
use crate::popup::{
    Change, CloseReason, Input, Opener, OutsidePress, OutsideTarget, Phase, Popup, PopupKind,
    PopupPolicy, ReturnPlan, ReturnTarget, Session, TabMode,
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
    /// A popup widget, by its id. An open hover card's id is the key of the trigger it shows
    /// from.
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
    /// one by Tab, so it tells which way Tab left. A host may also move focus to the last one
    /// when the content's only Tab stop leaves or turns disabled, which
    /// [`Overlays::heard_tab_inside`] tells from a Tab.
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
    /// Replay Tab from where focus is: a flow popup's start edge on to its first stop, or,
    /// after [`FocusMove::Trigger`], a hover card's trigger on to what follows it, which
    /// [`Overlays::heard_tab`] tells from the user's Tab.
    Tab,
    /// Focus the popup's trigger: Shift-Tab left a flow popup's first stop for its start edge,
    /// or Tab left a hover card's last stop and goes on from the trigger ([`FocusMove::Tab`]).
    Trigger {
        /// The popup whose trigger takes focus.
        id: PopupId,
        /// Whether focus shows its ring.
        ring: bool,
    },
    /// The popup's own surface: a flow popup with no Tab stops, as it opens or once its last
    /// one left.
    Surface {
        /// The popup whose surface takes focus.
        id: PopupId,
        /// Whether focus shows its ring, as it does when a key opened the popup.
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
    /// A hover card moved to another of its triggers in this poll, as keyboard focus arrived
    /// there or its wait ran out. The host shows the new content whole at once, as it does for
    /// a move the pointer or the app makes: the card's motion is for its open and its close.
    pub card_moved: bool,
    /// When to run `poll` again for a timer, on the same clock as `now`.
    pub wake: Option<f64>,
    /// Focus left this popup for an element the host can't name ([`FocusAt::Unkeyed`]) on an
    /// input the popup saw, so the element is likely in its content. The popup closes all the
    /// same. Reported once per window, for the host to tell the developer to key the control.
    pub unkeyed_focus: Option<PopupId>,
    /// A popup's own timer rang ([`Overlays::tick_at`], [`Overlays::tick_on_focus_moves`]),
    /// which its widget's view answers. A host whose views run only when woken wakes for that
    /// answer.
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
    cards: HoverCards,
    navs: NavMenus,
    tab_on: Option<TabOn>,
    at_last_poll: FocusAtLastPoll,
    health: Health,
    owed_polls: HashMap<PopupId, Owed>,
    reported_unkeyed_focus: bool,
    poll_mark: Option<(f64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owed {
    NoWindowPollYet,
    ThroughOneWindowPoll,
    PollMissing,
}

/// The open popups, a parent before its children, else in the order they opened as far as the
/// levels allow. Each knows when it opened ([`Open::seq`]), wherever its subtree moved since.
/// Finding one by its id is O(1), and every change that reorders them is O(open popups).
#[derive(Clone, Debug, Default)]
struct OpenTree {
    opens: Vec<Open>,
    at: HashMap<PopupId, usize>,
    opened: u64,
}

impl OpenTree {
    fn parents_first(&self) -> impl Iterator<Item = &Open> {
        self.opens.iter()
    }

    fn parents_first_mut(&mut self) -> impl Iterator<Item = &mut Open> {
        self.opens.iter_mut()
    }

    fn children_first(&self) -> impl Iterator<Item = &Open> {
        self.opens.iter().rev()
    }

    fn get(&self, id: PopupId) -> Option<&Open> {
        self.at.get(&id).map(|&at| &self.opens[at])
    }

    fn get_mut(&mut self, id: PopupId) -> Option<&mut Open> {
        let at = *self.at.get(&id)?;
        Some(&mut self.opens[at])
    }

    fn join(&mut self, mut open: Open) {
        self.opened += 1;
        open.seq = self.opened;
        self.at.insert(open.id, self.opens.len());
        self.opens.push(open);
    }

    /// The topmost popup at level `from` (`None`: the page): from there down, the child whose
    /// subtree holds the most recently opened popup, until one with no open children. A popup's
    /// open descendants sit above it, so they come first however its subtree moved. A non-modal
    /// popup that only an Escape from inside closes is passed over with the popups open in it,
    /// unless one of those takes the key. `None` when nothing that takes it is open at the page,
    /// and `from`'s own popup when nothing that takes it is open above. O(open popups).
    fn top(&self, from: Option<PopupId>) -> Option<&Open> {
        let parents: Vec<Option<usize>> = (self.opens.iter())
            .map(|open| open.parent.and_then(|parent| self.at.get(&parent).copied()))
            .collect();
        // 0, below every popup's, for one that lets the key through.
        let mut latest: Vec<u64> = (self.opens.iter())
            .map(|open| match open.policy.passes_escape_from_beneath() {
                true => 0,
                false => open.seq,
            })
            .collect();
        for at in (0..parents.len()).rev() {
            if let Some(parent) = parents[at] {
                latest[parent] = latest[parent].max(latest[at]);
            }
        }
        let mut on_top: Vec<Option<usize>> = vec![None; parents.len()];
        let mut on_top_of_page = None;
        for (at, parent) in parents.iter().enumerate() {
            let best = match parent {
                Some(parent) => &mut on_top[*parent],
                None => &mut on_top_of_page,
            };
            if latest[at] > best.map_or(0, |best| latest[best]) {
                *best = Some(at);
            }
        }
        let mut top = match from {
            Some(from) => *self.at.get(&from)?,
            None => on_top_of_page?,
        };
        while let Some(above) = on_top[top] {
            top = above;
        }
        Some(&self.opens[top])
    }

    fn leave(&mut self, id: PopupId) {
        if self.at.remove(&id).is_some() {
            self.opens.retain(|open| open.id != id);
            self.index();
        }
    }

    fn leave_all(&mut self, ids: &HashSet<PopupId>) {
        if !ids.is_empty() {
            self.opens.retain(|open| !ids.contains(&open.id));
            self.index();
        }
    }

    fn rename(&mut self, from: PopupId, to: PopupId) {
        if let Some(at) = self.at.remove(&from) {
            self.opens[at].id = to;
            self.at.insert(to, at);
        }
    }

    /// `id`'s open descendants, in open order.
    fn descendants(&self, id: PopupId) -> Vec<PopupId> {
        let Some(&at) = self.at.get(&id) else {
            return Vec::new();
        };
        let mut under = HashSet::from([id]);
        let mut found = Vec::new();
        for open in &self.opens[at + 1..] {
            if open.parent.is_some_and(|parent| under.contains(&parent)) {
                under.insert(open.id);
                found.push(open.id);
            }
        }
        found
    }

    /// Hangs each popup of `moves` under its new parent (`None`: the page), all in one step, so
    /// a parent that moves in the same step counts where it goes, and a close takes the subtree
    /// along. Where the new levels close a loop, the loop's earliest opened popup whose level
    /// changed hangs off the page instead. A popup whose parent comes after it moves to just
    /// after that parent, with its subtree. Returns whether a parent changed. O(open popups).
    fn reparent(&mut self, moves: &[(PopupId, Option<PopupId>)]) -> bool {
        if moves.is_empty() {
            return false;
        }
        let place = |id: &PopupId| self.at.get(id).copied();
        let was: Vec<Option<usize>> = (self.opens.iter())
            .map(|open| open.parent.as_ref().and_then(place))
            .collect();
        let mut parents = was.clone();
        let mut changed = vec![false; parents.len()];
        for (id, parent) in moves {
            if let Some(at) = place(id) {
                parents[at] = parent.as_ref().and_then(place);
                changed[at] = true;
            }
        }
        self.break_loops(&mut parents, &changed);
        if parents == was {
            return false;
        }
        let order = parents_first(&parents);
        let ids: Vec<PopupId> = self.opens.iter().map(|open| open.id).collect();
        let mut opens: Vec<Option<Open>> = std::mem::take(&mut self.opens)
            .into_iter()
            .map(Some)
            .collect();
        for at in order {
            if let Some(mut open) = opens[at].take() {
                open.parent = parents[at].map(|parent| ids[parent]);
                self.opens.push(open);
            }
        }
        self.index();
        true
    }

    /// Cuts every loop in `parents` (indexes into the list), each at its earliest opened popup
    /// whose level changed. One walk up from each popup, so each popup is passed once.
    fn break_loops(&self, parents: &mut [Option<usize>], changed: &[bool]) {
        #[derive(Clone, Copy, PartialEq)]
        enum Seen {
            Not,
            OnThisWalk,
            Done,
        }
        let mut seen = vec![Seen::Not; parents.len()];
        let mut walk = Vec::new();
        for start in 0..parents.len() {
            let mut at = Some(start);
            while let Some(here) = at.filter(|&here| seen[here] == Seen::Not) {
                seen[here] = Seen::OnThisWalk;
                walk.push(here);
                at = parents[here];
            }
            if let Some(closes) = at.filter(|&here| seen[here] == Seen::OnThisWalk) {
                let from = walk.iter().position(|&here| here == closes).unwrap_or(0);
                let in_loop = walk[from..].iter().copied();
                let cut = (in_loop.filter(|&here| changed[here]))
                    .min_by_key(|&here| self.opens[here].seq)
                    .unwrap_or(closes);
                parents[cut] = None;
            }
            for here in walk.drain(..) {
                seen[here] = Seen::Done;
            }
        }
    }

    fn index(&mut self) {
        let ids = self.opens.iter().enumerate();
        self.at = ids.map(|(at, open)| (open.id, at)).collect();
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
    /// When it opened, counted across the window: Escape closes the highest.
    seq: u64,
    /// The triggers a hover card moved from since the last poll. Until the host's view builds
    /// the new trigger's content, its surface can still be the one it had at any of them.
    moved_from: Vec<PopupId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tick {
    due: Option<f64>,
    rung: u64,
    on_focus_moves: bool,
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
    /// Its surface heard Tab since the last poll ([`Overlays::heard_tab_inside`]).
    tabbed: bool,
    /// A poll has judged it since it opened.
    polled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flow {
    #[default]
    EdgesLeave,
    TabFromStart,
    TabInFlight(NoStops),
    /// A hover card's end edge sent focus to its trigger to Tab on from there, and the card
    /// stays until that Tab lands.
    TabbingOnFromTrigger,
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

/// What showing a hover card did: kept it where it shows, moved it there from another of its
/// triggers, or opened it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardShown {
    Kept,
    Moved,
    Opened,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CardSpot {
    trigger: &'static str,
    within: Within,
    card: CardTrigger,
}

#[derive(Clone, Copy)]
enum FocusSeen<'a> {
    ThisPoll(FocusAt<'a>, &'a Inside<'a>),
    NotPolled,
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
    unkeyed: bool,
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

    /// The window's focus can come before the first poll: Rune's Playground makes a story while
    /// it draws a frame, after that frame's poll, and hands it the focus the frame brought.
    fn window_focus(&mut self, now: f64) {
        if self.polled.is_some() {
            self.input(now);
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

/// The Tab `poll` asked the host to send on from a hover card's trigger
/// ([`FocusMove::Trigger`], then [`FocusMove::Tab`]), until a handler hears it or the second
/// poll after the ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TabOn {
    trigger: PopupId,
    cancelled: bool,
    polls_since: u8,
}

/// What a Tab the host hears is while a Tab that `poll` asked for ([`FocusMove::Tab`]) is on
/// its way from a hover card's trigger ([`Overlays::heard_tab`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeardTab {
    /// No such Tab is on its way: the handler acts on it as on any Tab.
    Own,
    /// It is that Tab, at the trigger it goes on from: the trigger lets it pass, past the
    /// open card, to what follows the trigger.
    PassOn,
    /// It is that Tab, but a close, a move or an input since the ask ended its purpose, or it
    /// reached another trigger: the handler takes it and does nothing, so focus stays where the
    /// close, the input or the app left it.
    Drop,
}

/// Whether focus `at` is in the surface popup `ids` has or had, by the host's answers, else by
/// a part keyed under one of them.
fn in_any_surface(at: FocusAt<'_>, judged: &Inside<'_>, ids: &[PopupId]) -> bool {
    match judged {
        Inside::Told(in_surface) => ids.iter().any(|id| in_surface(*id)),
        Inside::Guessed => match at {
            FocusAt::Element {
                part: Part::Edge(scope, _) | Part::Surface(scope) | Part::Content(scope),
                ..
            } => ids.iter().any(|id| id.0 == scope),
            _ => false,
        },
    }
}

/// The indexes of `parents` (each a parent's index, `None` for the page, with no loops) in an
/// order where each comes after its parent and otherwise keeps its place: each sits at the
/// later of its own place and its parent's, those that meet at one place by depth, then by
/// place. So a subtree whose new parent comes later moves just after it, in its own order.
/// O(popups).
fn parents_first(parents: &[Option<usize>]) -> Vec<usize> {
    let n = parents.len();
    let (mut place, mut depth) = (vec![None; n], vec![0; n]);
    let mut walk = Vec::new();
    for start in 0..n {
        let mut at = Some(start);
        while let Some(here) = at.filter(|&here| place[here].is_none()) {
            walk.push(here);
            at = parents[here];
        }
        while let Some(here) = walk.pop() {
            let parent = parents[here].and_then(|parent| Some((place[parent]?, depth[parent])));
            (place[here], depth[here]) = match parent {
                Some((at, above)) => (Some(here.max(at)), above + 1),
                None => (Some(here), 0),
            };
        }
    }
    let by_depth = sorted_by(0..n, n, |at| depth[at]);
    sorted_by(by_depth, n, |at| place[at].unwrap_or(at))
}

/// `items`, each below `n`, stably sorted by `key`, which is below `n` too. O(n).
fn sorted_by(
    items: impl IntoIterator<Item = usize>,
    n: usize,
    key: impl Fn(usize) -> usize,
) -> Vec<usize> {
    let items: Vec<usize> = items.into_iter().collect();
    let mut starts = vec![0; n + 1];
    for &item in &items {
        starts[key(item) + 1] += 1;
    }
    for at in 1..=n {
        starts[at] += starts[at - 1];
    }
    let mut sorted = vec![0; items.len()];
    for &item in &items {
        let at = &mut starts[key(item)];
        sorted[*at] = item;
        *at += 1;
    }
    sorted
}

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

    /// The open popups, each with the level it opened from: a parent before its children, and
    /// otherwise in the order they opened, as far as their levels allow.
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

    /// The earliest timer due, on the clock `poll` gets: the tooltips', the hover cards', the
    /// navigation menus', and each open popup's own ([`Overlays::tick_at`]).
    pub fn next_wake(&self) -> Option<f64> {
        let ticks = self.open.parents_first().filter_map(|open| open.tick.due);
        ticks
            .chain(self.tooltips.next_wake())
            .chain(self.cards.next_wake())
            .chain(self.navs.next_wake())
            .min_by(f64::total_cmp)
    }

    /// The key of the trigger that hover card `card` shows from, `None` while it is closed.
    /// O(open cards).
    pub fn hover_card(&self, card: &str) -> Option<&'static str> {
        self.cards.showing(card).map(|id| id.0)
    }

    /// A plain Tab reached a key handler: hover card trigger `trigger`'s (`Some`), or the
    /// window's root, which hears the keys a focused element passes on (`None`). Tells whether it
    /// is the Tab `poll` asked the host to send on from a card's trigger as Tab left the card's
    /// last stop ([`FocusMove::Trigger`], then [`FocusMove::Tab`]). That Tab is the first plain
    /// Tab a handler hears after the ask, and only the first: this call takes it.
    ///
    /// - At the trigger it goes on from, it passes ([`HeardTab::PassOn`]): the trigger lets it
    ///   go on past the open card, where Tab would otherwise go into the card.
    /// - It drops ([`HeardTab::Drop`]) after the card closed for any reason or moved to another
    ///   trigger, Escape, or a press since the ask, and anywhere but at that trigger, where only
    ///   a focus move since the ask can have put it. Focus stays where the close or the input
    ///   left it.
    ///
    /// The ask lapses at the second poll after it, by which the host has sent the Tab.
    pub fn heard_tab(&mut self, trigger: Option<PopupId>) -> HeardTab {
        let Some(tab) = self.tab_on.take() else {
            return HeardTab::Own;
        };
        match !tab.cancelled && trigger == Some(tab.trigger) {
            true => HeardTab::PassOn,
            false => HeardTab::Drop,
        }
    }

    /// The view built these hover card triggers, and no others: the frame's whole table, which
    /// replaces the last one. The host reports each one as a [`Site`] too
    /// ([`Overlays::set_sites`]), which gives its level, and reports both tables in that order.
    ///
    /// - A card open from a trigger that is no longer in the table closes (`Disabled`).
    /// - A card open from a trigger that now names another card closes (`TriggerGone`): the
    ///   view builds no trigger of it there.
    /// - An open waiting on a trigger that is gone or names another card is dropped.
    ///
    /// Returns whether state the view reads changed. O(triggers + cards that close × open
    /// popups).
    pub fn set_card_triggers(
        &mut self,
        triggers: impl IntoIterator<Item = (&'static str, CardTrigger)>,
        now: f64,
    ) -> bool {
        self.health.input(now);
        let gone = self.cards.set_triggers(triggers);
        let mut closed = Vec::new();
        for (id, reason) in gone {
            self.close_subtree(id, reason, now, &mut closed);
        }
        !closed.is_empty()
    }

    /// The pointer entered or left a hover card's trigger keyed `trigger`, built at level
    /// `within`, or the card that shows from it ([`TipPart::Content`]). The host reports the two
    /// separately, and the card stays while either holds it.
    ///
    /// - Entering a trigger of a closed card starts its open delay, and leaving it first drops
    ///   the open. Entering a trigger the last [`Overlays::set_card_triggers`] didn't list for
    ///   `card` does nothing.
    /// - Entering another trigger of an open card moves the card there at once, and the popups
    ///   open inside it close (`ParentClose`). Keyboard focus inside the card stays inside: the
    ///   host moves it to the element of the new content that has the focused element's key,
    ///   else to the card's surface. Focus anywhere else stays where it is. Focus on the trigger
    ///   the card left would move it back.
    /// - Leaving both the trigger and the card of a card the pointer opened starts its close
    ///   delay. Entering either again within it keeps the card.
    ///
    /// The card's surface counts as under the pointer for `poll`'s focus rule, as
    /// [`Overlays::pointer_over`] says. Returns whether state the view reads changed; re-arm the
    /// wake from [`Overlays::next_wake`]. O(open cards + open popups), however many popups the
    /// move closes.
    pub fn card_hover(
        &mut self,
        trigger: &'static str,
        card: CardTrigger,
        within: Within,
        part: TipPart,
        inside: bool,
        now: f64,
    ) -> bool {
        self.health.input(now);
        if part == TipPart::Content
            && let Some(open) = self.open.get_mut(PopupId(trigger))
        {
            open.watch.pointer_over = inside;
        }
        let Some(HandOver { from, to, within }) =
            self.cards.pointer(trigger, card, within, part, inside, now)
        else {
            return false;
        };
        let held = Held {
            pointer_on_trigger: true,
            pointer_on_content: false,
            focus: self.cards.held(from).focus,
        };
        let to = CardSpot {
            trigger: to,
            within,
            card,
        };
        let mut closed = Vec::new();
        self.move_card(from, to, Opener::Hover, held, now, &mut closed);
        true
    }

    /// Opens hover card trigger `trigger`'s card from the app's code (`Programmatic`), at the
    /// level of the trigger's [`Site`]. An open card of the same name moves there instead, and
    /// keyboard focus inside it stays inside, as [`Overlays::card_hover`] says. Either way every
    /// open waiting for the card is dropped, the pointer's and keyboard focus's. The pointer
    /// never closes a card the app opened. Ignored for a key the last
    /// [`Overlays::set_card_triggers`] didn't have. Returns whether state the view reads
    /// changed. O(open cards + open popups).
    pub fn open_card(&mut self, trigger: &'static str, now: f64) -> bool {
        self.health.input(now);
        let Some((trigger, card)) = self.cards.trigger(Some(trigger)) else {
            return false;
        };
        let within = self.site(trigger).map_or(Within::PAGE, |site| site.within);
        let spot = CardSpot {
            trigger,
            within,
            card,
        };
        let mut closed = Vec::new();
        let by = Opener::Programmatic;
        self.show_card(spot, by, FocusSeen::NotPolled, now, &mut closed) != CardShown::Kept
    }

    /// The view built these navigation menus' bars, and no others: the frame's whole table,
    /// which replaces the last one. The host reports each trigger as a [`Site`] too
    /// ([`Overlays::set_sites`]), which gives its level, and reports both tables in that order.
    ///
    /// - A panel open from a trigger that no bar holds now closes (`TriggerGone`), and one open
    ///   from a trigger now disabled closes (`Disabled`).
    /// - A bar that holds more than one open panel, as when the app moved an open trigger to
    ///   another bar, keeps the one that opened last. The others close (`Takeover`).
    /// - The pointer's wait on a trigger that no longer opens is dropped.
    ///
    /// Returns whether state the view reads changed. O(items + panels that close × open
    /// popups).
    pub fn set_navigation_menus(&mut self, bars: impl IntoIterator<Item = Bar>, now: f64) -> bool {
        self.health.input(now);
        let gone = self.navs.set_bars(bars);
        let mut closed = Vec::new();
        for (id, reason) in gone {
            self.close_subtree(id, reason, now, &mut closed);
        }
        for id in self.older_panels_per_bar() {
            self.close_subtree(id, CloseReason::Takeover, now, &mut closed);
        }
        !closed.is_empty()
    }

    /// The key of the trigger whose panel shows in navigation menu `menu`, `None` while every
    /// panel of it is closed. O(items).
    pub fn navigation_menu(&self, menu: &str) -> Option<&'static str> {
        self.nav_open(menu).map(|(trigger, _)| trigger)
    }

    /// The navigation menu whose bar holds the trigger keyed `trigger`, as the last
    /// [`Overlays::set_navigation_menus`] has it. O(1).
    pub fn navigation_menu_of(&self, trigger: &str) -> Option<&'static str> {
        self.navs.menu_of(trigger)
    }

    /// The pointer's input over navigation menu `menu` ([`NavPointer`]), as
    /// [`navigation_menu`](crate::navigation_menu) says:
    ///
    /// - Arriving on a trigger while every panel is closed starts its open delay, which leaving
    ///   it drops. Within [`WARM_FOR`](crate::navigation_menu::WARM_FOR) of a close it opens
    ///   the panel at once.
    /// - Arriving on another trigger while a panel shows switches to its panel at once: the
    ///   panel that showed closes (`Takeover`) with the popups open in it (`ParentClose`), and
    ///   the next opens. A pointer crossing it on its way to the panel switches nothing while
    ///   the safe area holds it, nor while it rests on it short of
    ///   [`REST`](crate::navigation_menu::REST), unless it moves along the bar.
    /// - Leaving the triggers and the panel of a panel the pointer opened starts its close
    ///   delay. Arriving on a trigger or entering the panel again keeps the panel.
    ///
    /// The panel counts as under the pointer for `poll`'s focus rule, as
    /// [`Overlays::pointer_over`] says. Returns whether state the view reads changed; re-arm
    /// the wake from [`Overlays::next_wake`]. O(items + open popups), however many popups the
    /// switch closes.
    pub fn navigation_pointer(&mut self, menu: &str, input: NavPointer, now: f64) -> bool {
        self.health.input(now);
        let open = self.nav_open(menu);
        if let (NavPointer::Panel(inside), Some((trigger, _))) = (input, open)
            && let Some(open) = self.open.get_mut(PopupId(trigger))
        {
            open.watch.pointer_over = inside;
        }
        let within = match input {
            NavPointer::Over { item, .. } => self.site(item).map_or(Within::PAGE, |s| s.within),
            _ => Within::PAGE,
        };
        let open = open.map(|(trigger, _)| trigger);
        let act = self.navs.pointer(menu, input, within, open, now);
        let mut closed = Vec::new();
        act.is_some_and(|act| self.nav_act(act, now, &mut closed))
    }

    /// A press on navigation menu trigger `trigger`, by the pointer ([`Opener::Press`]) or by
    /// Enter or Space ([`Opener::Keyboard`]).
    ///
    /// - On a closed trigger it opens the panel at the level of the trigger's [`Site`],
    ///   switching from another panel of its menu at once (`Takeover`).
    /// - On the open trigger it closes the panel (`TriggerPress`), its open descendants first
    ///   (`ParentClose`). A pointer press on a panel the pointer opened keeps it instead, and
    ///   the pointer no longer closes it.
    ///
    /// Returns the change of `trigger`'s panel, for the host to carry out its focus: `None`
    /// when it stays, or when the trigger opens nothing (disabled, hidden, or in no bar).
    /// O(items + open popups).
    pub fn press_navigation(
        &mut self,
        trigger: &'static str,
        by: Opener,
        now: f64,
    ) -> Option<Change> {
        self.health.input(now);
        let menu = self.navs.menu_of(trigger)?;
        let id = PopupId(trigger);
        match self.nav_open(menu) {
            Some((open, Opener::Hover)) if open == trigger && by == Opener::Press => {
                self.take_from_pointer(trigger, by);
                None
            }
            Some((open, _)) if open == trigger => {
                let policy = PopupPolicy::preset(PopupKind::NavigationMenu);
                let mut popup = self.popup(id, policy);
                let change = popup.apply(Input::Close(CloseReason::TriggerPress));
                let _ = self.commit(id, Within::PAGE, popup, now);
                change
            }
            _ => self.show_nav(trigger, by, now, &mut Vec::new()),
        }
    }

    /// Opens navigation menu trigger `trigger`'s panel by `by`, a key's open
    /// ([`Opener::Keyboard`]) or the app's ([`Opener::Programmatic`]), at the level of the
    /// trigger's [`Site`], switching from another panel of its menu at once (`Takeover`). The
    /// panel of the trigger already open stays, and the pointer no longer closes it. Ignored for
    /// a trigger that opens nothing. Returns whether a panel opened. O(items + open popups).
    pub fn open_navigation(&mut self, trigger: &'static str, by: Opener, now: f64) -> bool {
        self.health.input(now);
        if self.is_open(PopupId(trigger)) {
            self.take_from_pointer(trigger, by);
            return false;
        }
        self.show_nav(trigger, by, now, &mut Vec::new()).is_some()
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

    /// Open popup `id`'s widget hears focus come to rest on another element inside its
    /// surface, as rings of its own timer ([`Overlays::ticks`]). Until `id` closes, each `poll`
    /// that finds focus inside it on another key than the poll before found rings it once and
    /// reports a change. Unkeyed elements all read alike, so a move between two goes unheard.
    /// Ignored while `id` is closed.
    pub fn tick_on_focus_moves(&mut self, id: PopupId) {
        if let Some(open) = self.open.get_mut(id) {
            open.tick.on_focus_moves = true;
        }
    }

    /// How many times open popup `id`'s own timer has rung since it opened, focus moves
    /// included ([`Overlays::tick_on_focus_moves`]): 0 while closed. A view that keys an element
    /// by it hears each ring once.
    pub fn ticks(&self, id: PopupId) -> u64 {
        self.open.get(id).map_or(0, |open| open.tick.rung)
    }

    /// An input reached the window in a frame whose `poll` never ran: the app's `poll` doesn't
    /// call the window's, so focus-out and timers don't run. Cleared by the next `poll`.
    ///
    /// A frame is one value of the host's clock. The host runs `poll` first in a frame and hands
    /// that frame's inputs the `now` it gave `poll`. The frame a timer's poll asks for polls no
    /// more, and its inputs get that poll's `now`. So an input at any other `now` than the last
    /// poll's arrived in a frame without one, as does any input before the first poll but the
    /// window gaining focus.
    pub fn poll_missing(&self) -> bool {
        self.health.missed
    }

    /// The host's mark of the last poll it judged, for a host that runs `poll` again later in a
    /// frame and judges only some of those polls: the poll's clock and a count of the host's
    /// own, say. Kept here, it moves with these overlays and starts empty with new ones. The
    /// overlays never read it.
    pub fn poll_mark(&mut self) -> &mut Option<(f64, u64)> {
        &mut self.poll_mark
    }

    /// The last poll asked the host to send Tab on from a hover card's trigger
    /// ([`FocusMove::Trigger`], then [`FocusMove::Tab`]), and no handler has heard a plain Tab
    /// since ([`Overlays::heard_tab`]). A host that would deliver a key sent from `poll` before
    /// the focus move asked with it checks it at the next poll and sends that Tab then, from the
    /// trigger.
    pub fn tab_asked(&self) -> bool {
        self.tab_on.is_some_and(|tab| tab.polls_since == 0)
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
                    seq: 0,
                    moved_from: Vec::new(),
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
                self.leave(id, None, now);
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
    ///   that popup's close takes it along. The table moves them all at once, so a popup and
    ///   its new parent can both move. Where the new levels close a loop, the loop's earliest
    ///   opened popup whose level changed hangs off the page instead. A popup opened with no
    ///   trigger in the view keeps the level it was committed with. O(open popups).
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
        self.cancel_tab_on(None);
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

    /// Popup `id`'s surface heard Tab or Shift-Tab, so focus on its end edge by the next poll
    /// is that Tab's. Focus there without one is the host moving it off a control that left or
    /// turned disabled with no other Tab stop in the popup, and `poll` asks for it on the popup
    /// itself ([`FocusMove::Surface`]) in place of closing it. Report only a Tab the host goes on
    /// to move focus for: one an app's handler takes, and that handler then removes the control
    /// with focus, reads as Tab leaving the popup, which closes it.
    ///
    /// A host that drops focus with the control in place of moving it to the end edge never
    /// gets here: focus gone from the popup closes it. Rune does that for a view that calls
    /// `Cx::no_focus_rescue`, and for a control made hidden or inert.
    pub fn heard_tab_inside(&mut self, id: PopupId, now: f64) {
        self.health.input(now);
        if let Some(open) = self.open.get_mut(id) {
            open.watch.tabbed = true;
        }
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
    /// then the most recently opened popup, a popup's open descendants above it however its
    /// subtree moved. A non-modal popup that Escape closes only from inside
    /// ([`Escape::DismissFromInside`](crate::popup::Escape::DismissFromInside)) lets the key
    /// through to the next one, and stays open. O(open popups).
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
        self.cancel_tab_on(None);
        let mut closed = Vec::new();
        if let Some((_, level)) = self.tooltips.shown()
            && self.in_subtree(level, from)
        {
            self.close_tooltip(CloseReason::Escape, now, &mut closed);
            if !closed.is_empty() {
                return Escaped::Closed(closed);
            }
        }
        match self.open.top(from.parent()) {
            Some(top) if from.parent() == Some(top.id) => Escaped::Own,
            Some(top) if !top.policy.is_modal() && top.policy.escapes_from_beneath() => {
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
        self.health.window_focus(now);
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
    /// and the tooltip hides. No focus moves. A hover card waiting for keyboard focus to rest on
    /// its trigger opens no more.
    pub fn window_blur(&mut self, now: f64) -> Vec<Closed> {
        self.window_blurred = true;
        self.health.input(now);
        self.cards.focus_moved(None);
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
    ///    that entered it found no stops, rests on its surface. Focus that went straight from
    ///    the trigger to the end edge is Shift-Tab wrapping around the first stop of its level:
    ///    it closes with `Tab(Backward)` (plan: the trigger, then Shift-Tab on). A hover card
    ///    stays open as Tab reaches its end edge, and focus goes to its trigger to Tab on from
    ///    there ([`FocusMove::Trigger`], then [`FocusMove::Tab`]). Rules 2 and 5 then judge
    ///    where that Tab lands, so a card whose next stop is another of its triggers moves there
    ///    with no frame closed. A Tab on that wraps around into the card closes it with
    ///    `Tab(Forward)` (plan: the trigger, then Tab on). The card closing or moving to another
    ///    trigger, Escape or a press before that Tab arrives cancels it, and the host drops it
    ///    ([`Overlays::heard_tab`]).
    /// 2. **Focus out.** A non-modal popup with a focus rule closes (`FocusOut`, no focus
    ///    move) when focus was inside it at the last poll and isn't now. So a popup opened
    ///    without focus moving in stays until focus has been inside once. Inside is:
    ///    - **owned:** its trigger, surface, edges and content keyed under it, a library
    ///      trigger built within it ([`Overlays::set_sites`]), the top-level items of a
    ///      navigation menu's bar for the panel of one of its triggers
    ///      ([`Overlays::set_navigation_menus`]), or anything inside an open descendant, which
    ///      is everything while a modal descendant is open. With the host's
    ///      answers ([`Overlays::poll_within`]), a hover card owns no part by its key, only its
    ///      triggers. A hover card that moved to another trigger since the last poll still
    ///      holds the focus that poll found in it while focus stays there, or with the host's
    ///      answers focus in the surface it had at a trigger it left: the host's view builds
    ///      the new trigger's content after the move;
    ///    - **observed:** focus moved since the last poll, onto an element the host can name,
    ///      and the popup saw the input that moved it. Either its surface heard a key
    ///      ([`Overlays::heard_key`]), or a popup open inside it heard one or was closed by
    ///      its widget ([`Overlays::commit`]), or the pointer was over its surface
    ///      ([`Overlays::pointer_over`]) and focus arrived without the ring, unless its
    ///      observer saw a press land outside it ([`Overlays::press_seen`]). The verdict holds
    ///      while focus stays on that element.
    ///
    ///    Anything else is outside, no focus at all included. So is an element the host
    ///    can't name ([`FocusAt::Unkeyed`]), wherever it is: nothing tells it from the same
    ///    name elsewhere, and a verdict kept for it would hold on the page too.
    ///
    ///    A navigation menu's panel also closes when focus moves to an element outside it after
    ///    a poll found it open, though focus was never inside, as vercel's does.
    ///
    ///    A hover card or a navigation menu's panel whose observer saw a press land outside it is
    ///    left to rule 3, so it closes for the press, as vercel's does, whatever the press did to
    ///    focus.
    /// 3. **Outside press.** A non-modal popup that dismisses on an outside press closes
    ///    (`OutsidePress`) when its observer saw a press land outside it since the last poll
    ///    ([`Overlays::press_seen`]), and focus leaving it didn't close it first. That
    ///    catches a press that moves no focus. When focus is still inside, the press took
    ///    none (`NonFocusable`), and focus goes back by the popup's policy; otherwise it stays
    ///    where it is (`Focusable`). Without the host's answers ([`Overlays::poll`]), that
    ///    press is no sign that focus came from inside, so focus on an element of the content
    ///    that the host doesn't key under the popup reads as a focusable spot outside, and no
    ///    focus goes back.
    /// 4. **Tooltip focus.** Keyboard focus resting on a tooltip trigger shows its tooltip at
    ///    once, whenever the trigger's site is known. Once that tooltip hides for any reason
    ///    (Escape, a press, a takeover), it stays hidden until focus moves. Focus arriving
    ///    there without the ring, or the ring dropping, is a press: the tooltip hides. A
    ///    tooltip hides when focus leaves its trigger, unless the pointer holds it. The ring
    ///    is judged as this poll leaves it: a ring that [`FocusMove::HideRing`] takes away
    ///    in the same poll is no ring.
    /// 5. **Hover card focus.** Focus moving to an element outside an open hover card closes
    ///    it (`FocusOut`); its triggers count as inside. Keyboard focus arriving on a card
    ///    trigger moves an open card of its name there at once, and makes a card the pointer
    ///    opened the keyboard's, which the pointer no longer closes. With no card of its name
    ///    open, the card opens after its delay unless focus leaves first, and at once on another
    ///    of its triggers when Tab just closed that card (`Tab(_)`) and went on from its
    ///    trigger. Focus arriving without the ring opens nothing. Nor does focus that a card's
    ///    close sent back to its trigger, until focus leaves the trigger and comes back: focus
    ///    the card's close found in its content goes back there. Polls may still find focus
    ///    where the close found it or in that content, when the close came after the host's
    ///    view last ran. Focus resting anywhere else first ends that, [`FocusAt::Unkeyed`] and
    ///    [`FocusAt::Nothing`] too, so focus arriving on the trigger later opens the card after
    ///    its delay.
    /// 6. **Timers.** A tooltip's open delay and leave grace, a hover card's open delay and
    ///    close delay, and each open popup's own timer ([`Overlays::tick_at`]), which rings
    ///    once it is due. A popup that rule 2 or 3 closed rings none. A hover card the pointer
    ///    opens closes the other cards the pointer opened, unless its trigger or keyboard focus
    ///    is inside them (`Takeover`). A card whose close delay runs out while focus is in it
    ///    stays, held by focus from then on. A card that opens, moves or closes drops the
    ///    pointer's wait for it, and one that closes or that the app opens or moves
    ///    ([`Overlays::open_card`]) drops keyboard focus's too. A focus wait the pointer's open
    ///    or move left running moves the card to its trigger once it runs out, as vercel's does.
    ///    A navigation menu's open delay, its close delay and its crossing's rest
    ///    ([`Overlays::navigation_pointer`]). A close delay that runs out with focus in the
    ///    panel's surface, or in a popup open inside it, keeps the panel.
    ///
    /// Outermost popups are judged first, so a parent's close takes its children with it.
    /// O(open popups² × nesting depth): rules 2, 3 and 5 ask of each open popup whether focus is
    /// inside it, which looks through the open popups.
    pub fn poll(&mut self, now: f64, at: FocusAt<'_>, ring: bool) -> Polled {
        self.poll_judged(now, at, ring, &Inside::Guessed)
    }

    /// [`Overlays::poll`] for a host that can tell whether focus is in a popup's own surface,
    /// its content included, whatever the focused element's name. `in_surface` answers that
    /// for each open popup, and replaces the **observed** guess: focus on an element inside a
    /// popup's surface is inside, keyed or not, and focus anywhere else is inside only as
    /// **owned** says, on its trigger or in an open descendant.
    ///
    /// A hover card has no part outside its surface, so the answer alone tells focus in it,
    /// and a page control keyed like its content is the page's. For a card that moved to
    /// another trigger since the last poll, `in_surface` is asked of each trigger it left since
    /// then too: until the host's view builds the new content, the surface the card had there
    /// is the one that shows. After a card closed with focus in it, `in_surface` is asked of
    /// the triggers whose surface it could show then, until focus lands on its trigger or
    /// rests outside them (rule 5).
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
        self.tab_on = (self.tab_on)
            .filter(|tab| tab.polls_since == 0)
            .map(|tab| TabOn {
                polls_since: 1,
                ..tab
            });
        let moved = at.key() != self.at_last_poll.key.as_deref();
        // Unkeyed focus and no focus share no key, yet focus going from one to the other
        // rested somewhere new.
        let shifted = moved || (at == FocusAt::Unkeyed) != self.at_last_poll.unkeyed;
        let left = (self.cards).take_left(at.key(), shifted, |shown_at| {
            in_any_surface(at, inside, shown_at)
        });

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
            let due = open.tick.due.is_some_and(|due| due <= now);
            let focus_came =
                open.tick.on_focus_moves && shifted && in_any_surface(at, inside, &[open.id]);
            if due {
                open.tick.due = None;
            }
            if due || focus_came {
                open.tick.rung += 1;
                out.ticked = true;
            }
        }

        let ring_this_poll_leaves = ring && !out.moves.contains(&FocusMove::HideRing);
        let mut cards = Vec::new();
        if moved {
            let ring = ring_this_poll_leaves;
            cards.extend(self.card_focus(at, ring, left.as_ref(), now, inside, &mut out));
        }
        cards.extend(self.card_timers(at, now, inside, &mut out));
        out.card_moved = cards.contains(&CardShown::Moved);
        let navs = self.nav_timers(at, now, inside, &mut out);
        let mut tips = Vec::new();
        self.tooltip_focus(at, ring_this_poll_leaves, moved, now, &mut tips);
        self.tooltips.tick(now, &mut tips);
        out.shown = shown(&tips);
        out.closed.extend(tips.into_iter().filter_map(hidden));

        let guessed = matches!(inside, Inside::Guessed);
        for open in self.open.parents_first_mut() {
            // A moved card that still holds the focus the poll before found in it holds it on
            // while focus stays there, as an observed verdict does.
            if guessed && !moved && open.watch.had_focus && !open.moved_from.is_empty() {
                open.watch.observed = at.key().map(str::to_owned);
            }
            open.moved_from.clear();
        }
        self.at_last_poll = FocusAtLastPoll {
            key: at.key().map(str::to_owned),
            unkeyed: at == FocusAt::Unkeyed,
            ring: ring_this_poll_leaves,
        };
        for owed in self.owed_polls.values_mut() {
            if *owed == Owed::NoWindowPollYet {
                *owed = Owed::ThroughOneWindowPoll;
            }
        }
        out.wake = self.next_wake();
        out.changed = !out.closed.is_empty()
            || out.shown.is_some()
            || out.ticked
            || out.poll_went_missing
            || navs
            || cards.iter().any(|shown| *shown != CardShown::Kept);
        out
    }

    fn card_focus(
        &mut self,
        at: FocusAt<'_>,
        ring: bool,
        left: Option<&Left>,
        now: f64,
        judged: &Inside<'_>,
        out: &mut Polled,
    ) -> Option<CardShown> {
        self.cards.focus_moved(at.key());
        if matches!(at, FocusAt::Element { .. } | FocusAt::Unkeyed) {
            for id in self.cards.open_cards() {
                if self.is_open(id) && !self.focus_is_inside(id, at, judged) {
                    self.close_subtree(id, CloseReason::FocusOut, now, &mut out.closed);
                }
            }
        }
        let (trigger, card) = self.cards.trigger(at.key()).filter(|_| ring)?;
        let within = self.site(trigger).map_or(Within::PAGE, |site| site.within);
        if !self.cards.focus_arrived(trigger, card, within, left, now) {
            return None;
        }
        let spot = CardSpot {
            trigger,
            within,
            card,
        };
        let focus = FocusSeen::ThisPoll(at, judged);
        Some(self.show_card(spot, Opener::Focus, focus, now, &mut out.closed))
    }

    fn card_timers(
        &mut self,
        at: FocusAt<'_>,
        now: f64,
        judged: &Inside<'_>,
        out: &mut Polled,
    ) -> Vec<CardShown> {
        let mut shown = Vec::new();
        let Due { focus, pointer } = self.cards.due(now);
        for (due, by) in [(focus, Opener::Focus), (pointer, Opener::Hover)] {
            if let Some(due) = due {
                let spot = CardSpot {
                    trigger: due.waiting.trigger,
                    within: due.waiting.within,
                    card: due.card,
                };
                let focus = FocusSeen::ThisPoll(at, judged);
                shown.push(self.show_card(spot, by, focus, now, &mut out.closed));
            }
        }
        for id in self.cards.rested_out(now) {
            let on_a_trigger = at
                .key()
                .is_some_and(|key| key == id.0 || self.cards.is_trigger_of(key, id));
            if self.focus_is_inside(id, at, judged) && !on_a_trigger {
                self.cards.hold(id, |held| held.focus = true, now);
            } else {
                self.close_subtree(id, CloseReason::HoverLeave, now, &mut out.closed);
            }
        }
        shown
    }

    fn show_card(
        &mut self,
        spot: CardSpot,
        by: Opener,
        focus: FocusSeen<'_>,
        now: f64,
        out: &mut Vec<Closed>,
    ) -> CardShown {
        let CardSpot {
            trigger,
            within,
            card,
        } = spot;
        let id = PopupId(trigger);
        let by_pointer = by == Opener::Hover;
        if let Some(open) = self.cards.showing(card.card) {
            let moves = open != id;
            if moves {
                let held = Held {
                    pointer_on_trigger: by_pointer,
                    pointer_on_content: false,
                    focus: !by_pointer || self.cards.held(open).focus,
                };
                self.move_card(open, spot, by, held, now, out);
            } else {
                let held = |held: &mut Held| match by_pointer {
                    true => held.pointer_on_trigger = true,
                    false => held.focus = true,
                };
                self.cards.hold(id, held, now);
                self.cards.shown_by(card.card, by);
            }
            if let Some(open) = self.open.get_mut(id)
                && open.opened_by == Opener::Hover
                && !by_pointer
            {
                open.opened_by = by;
            }
            return match moves {
                true => CardShown::Moved,
                false => CardShown::Kept,
            };
        }
        if by_pointer {
            self.close_other_hovered(within, focus, now, out);
        }
        let mut popup = self.popup(id, PopupPolicy::preset(PopupKind::HoverCard));
        popup.apply(Input::Open(by));
        let _ = self.commit(id, within, popup, now);
        let held = Held {
            pointer_on_trigger: by_pointer,
            pointer_on_content: false,
            focus: !by_pointer,
        };
        self.cards.opened(id, card, held, by);
        CardShown::Opened
    }

    fn close_other_hovered(
        &mut self,
        within: Within,
        focus: FocusSeen<'_>,
        now: f64,
        out: &mut Vec<Closed>,
    ) {
        let others = self.cards.open_cards().into_iter().filter(|other| {
            let opened_by = self.open.get(*other).map(|open| open.opened_by);
            let focus_in = match focus {
                FocusSeen::ThisPoll(at, judged) => self.focus_is_inside(*other, at, judged),
                FocusSeen::NotPolled => false,
            };
            opened_by == Some(Opener::Hover)
                && !self.in_subtree(within, Within::popup(*other))
                && !focus_in
        });
        for other in others.collect::<Vec<_>>() {
            self.close_subtree(other, CloseReason::Takeover, now, out);
        }
    }

    fn move_card(
        &mut self,
        from: PopupId,
        to: CardSpot,
        by: Opener,
        held: Held,
        now: f64,
        out: &mut Vec<Closed>,
    ) {
        self.cancel_tab_on(Some(from));
        self.close_descendants(from, now, out);
        let id = PopupId(to.trigger);
        let parent = to.within.parent().filter(|parent| self.is_open(*parent));
        self.open.rename(from, id);
        if let Some(open) = self.open.get_mut(id) {
            open.session = open.session.for_popup(id);
            open.moved_from.push(from);
            if open.watch.flow == Flow::TabbingOnFromTrigger {
                open.watch.flow = Flow::EdgesLeave;
            }
            self.sessions.insert(id, open.session);
        }
        self.open.reparent(&[(id, parent)]);
        self.cards.moved(from, id, held, by);
    }

    fn nav_open(&self, menu: &str) -> Option<(&'static str, Opener)> {
        let bar = self.navs.bar(menu)?;
        (bar.items.iter()).find_map(|item| {
            self.open
                .get(PopupId(item.key))
                .map(|open| (item.key, open.opened_by))
        })
    }

    fn show_nav(
        &mut self,
        trigger: &'static str,
        by: Opener,
        now: f64,
        out: &mut Vec<Closed>,
    ) -> Option<Change> {
        let menu = self
            .navs
            .menu_of(trigger)
            .filter(|_| self.navs.opens(trigger))?;
        if let Some((open, _)) = self.nav_open(menu) {
            if open == trigger {
                return None;
            }
            self.close_subtree(PopupId(open), CloseReason::Takeover, now, out);
        }
        let id = PopupId(trigger);
        let within = self.site(trigger).map_or(Within::PAGE, |site| site.within);
        let mut popup = self.popup(id, PopupPolicy::preset(PopupKind::NavigationMenu));
        let change = popup.apply(Input::Open(by));
        let _ = self.commit(id, within, popup, now);
        self.navs.opened(trigger, by, now);
        change
    }

    fn take_from_pointer(&mut self, trigger: &'static str, by: Opener) {
        if by == Opener::Hover {
            return;
        }
        if let Some(open) = self.open.get_mut(PopupId(trigger))
            && open.opened_by == Opener::Hover
        {
            open.opened_by = by;
            self.navs.taken_from_pointer(trigger);
        }
    }

    fn older_panels_per_bar(&self) -> Vec<PopupId> {
        let mut extra = Vec::new();
        for bar in self.navs.bars() {
            let mut open: Vec<(u64, PopupId)> = (bar.items.iter())
                .filter_map(|item| self.open.get(PopupId(item.key)))
                .map(|open| (open.seq, open.id))
                .collect();
            open.sort_unstable_by_key(|(seq, _)| *seq);
            open.pop();
            extra.extend(open.into_iter().map(|(_, id)| id));
        }
        extra
    }

    fn nav_act(&mut self, act: Act, now: f64, out: &mut Vec<Closed>) -> bool {
        match act {
            Act::Open(trigger) => self.show_nav(trigger, Opener::Hover, now, out).is_some(),
            Act::Close(trigger) => {
                let from = out.len();
                self.close_subtree(PopupId(trigger), CloseReason::HoverLeave, now, out);
                out.len() > from
            }
        }
    }

    fn nav_timers(
        &mut self,
        at: FocusAt<'_>,
        now: f64,
        judged: &Inside<'_>,
        out: &mut Polled,
    ) -> bool {
        let open = &self.open;
        let showing = |bar: &Bar| {
            (bar.items.iter())
                .find_map(|item| open.get(PopupId(item.key)).map(|o| (item.key, o.opened_by)))
        };
        let focus_in_panel = |trigger: &'static str| {
            let mut panels = open.descendants(PopupId(trigger));
            panels.push(PopupId(trigger));
            in_any_surface(at, judged, &panels)
        };
        let acts = self.navs.due(now, showing, focus_in_panel);
        let mut changed = false;
        for act in acts {
            changed |= self.nav_act(act, now, &mut out.closed);
        }
        changed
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
        let last_key = self.at_last_poll.key.as_deref();
        let from_trigger =
            last_key.is_some_and(|key| key == id.0 || self.cards.is_trigger_of(key, id));
        let landed = at.key() != last_key;
        let card = self.cards.is_card(id);
        let nav = self.navs.menu_of(id.0).is_some();
        let Some(open) = self.open.get_mut(id) else {
            return;
        };
        let policy = open.policy;
        let by_keys = matches!(open.opened_by, Opener::Keyboard(_));
        let watch = &mut open.watch;
        let polled = std::mem::replace(&mut watch.polled, true);
        let tabbed = std::mem::take(&mut watch.tabbed);
        let edge = match at {
            FocusAt::Element {
                part: Part::Edge(scope, edge),
                ..
            } if scope == id.0 => Some(edge),
            _ => None,
        };
        let arrived_on_trigger = landed && at.key() == Some(id.0);
        let mut tabs_on = false;
        if watch.flow == Flow::TabbingOnFromTrigger && edge.is_none() && !arrived_on_trigger {
            watch.flow = Flow::EdgesLeave;
        }
        let close = match (watch.flow, edge) {
            // The Tab on from the trigger wrapped around into the card: it closes, and the
            // trigger sends Tab on again past it.
            (Flow::TabbingOnFromTrigger, Some(_)) if landed => {
                Some(CloseReason::Tab(Direction::Forward))
            }
            (Flow::TabbingOnFromTrigger, _) => None,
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
            (Flow::TabFromStart | Flow::EdgesLeave, Some(Edge::End)) if from_trigger => {
                Some(CloseReason::Tab(Direction::Backward))
            }
            (Flow::EdgesLeave, Some(Edge::End)) if watch.had_focus && !tabbed => {
                out.moves.push(FocusMove::Surface { id, ring });
                None
            }
            (
                Flow::TabFromStart | Flow::TabInFlight(NoStops::TabPastTrigger) | Flow::EdgesLeave,
                Some(Edge::End),
            ) if card => {
                watch.flow = Flow::TabbingOnFromTrigger;
                watch.had_focus = true;
                out.moves.push(FocusMove::Trigger { id, ring: true });
                out.moves.push(FocusMove::Tab);
                tabs_on = true;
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
                let landed_outside = nav && polled && landed && at != FocusAt::Nothing;
                let pressed = (card || nav) && watch.pressed_outside;
                let left = (watch.had_focus || landed_outside) && !inside && !pressed;
                watch.had_focus = inside;
                left.then_some(CloseReason::FocusOut)
            }
        };
        if tabs_on {
            self.tab_on = Some(TabOn {
                trigger: id,
                cancelled: false,
                polls_since: 0,
            });
        }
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
        let unmoved = at.key() == self.at_last_poll.key.as_deref();
        let in_surface = |open: &Open| match judged {
            Inside::Told(in_surface) => {
                in_surface(open.id) || open.moved_from.iter().any(|from| in_surface(*from))
            }
            // A card that moved since the last poll still holds the focus that poll found in
            // it, while focus stays there.
            Inside::Guessed => unmoved && open.watch.had_focus && !open.moved_from.is_empty(),
        };
        let FocusAt::Element { key, part } = at else {
            return subtree
                .any(|open| in_surface(open) || (open.id != id && open.policy.is_modal()));
        };
        let observed = |open: &Open| match judged {
            Inside::Told(_) => false,
            Inside::Guessed => open.watch.observed.as_deref() == Some(key),
        };
        // The host's answer covers all of a card, which has no part outside its surface: a key
        // that only looks like one of its parts is the page's.
        let parts_count = |open: &Open| match judged {
            Inside::Told(_) => !self.cards.is_card(open.id),
            Inside::Guessed => true,
        };
        subtree.any(|open| {
            in_surface(open)
                || open.owns(key, part, parts_count(open))
                || observed(open)
                || (open.id != id && open.policy.is_modal())
        }) || self
            .sites
            .get(key)
            .is_some_and(|site| self.in_subtree(site.within, level))
            || self.cards.is_trigger_of(key, id)
            || self.navs.is_item_of(key, id.0)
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
        let moves: Vec<(PopupId, Option<PopupId>)> = self
            .open
            .parents_first()
            .filter_map(|open| {
                let site = self.sites.get(open.id.0)?;
                let parent = site.within.parent().filter(|parent| self.is_open(*parent));
                (parent != open.parent).then_some((open.id, parent))
            })
            .collect();
        self.open.reparent(&moves)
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
        let closes = self.open.get(id).is_some_and(|open| {
            let close = open.popup().apply(Input::Close(reason));
            matches!(close, Some(Change::Closed { .. }))
        });
        if !closes {
            return;
        }
        self.close_descendants(id, now, out);
        if self.retire(id, reason, now, out) {
            self.open.leave(id);
        }
    }

    /// Closes open popup `id` for `reason` once its descendants have closed, and reports it,
    /// but leaves it in the tree for the caller to remove. Returns whether it closed.
    fn retire(
        &mut self,
        id: PopupId,
        reason: CloseReason,
        now: f64,
        out: &mut Vec<Closed>,
    ) -> bool {
        let Some(open) = self.open.get(id) else {
            return false;
        };
        let mut popup = open.popup();
        let Some(Change::Closed { opened_by, .. }) = popup.apply(Input::Close(reason)) else {
            return false;
        };
        self.sessions.insert(id, popup.session());
        self.forget(id, Some(reason), now);
        out.push(Closed {
            overlay: Overlay::Popup(id),
            opened_by,
            reason,
            plan: NO_MOVE,
        });
        true
    }

    fn leave(&mut self, id: PopupId, reason: Option<CloseReason>, now: f64) {
        self.forget(id, reason, now);
        self.open.leave(id);
    }

    fn forget(&mut self, id: PopupId, reason: Option<CloseReason>, now: f64) {
        self.cancel_tab_on(Some(id));
        self.navs.closed(id.0, now);
        let Some(open) = self.open.get(id) else {
            return;
        };
        if open.settled_by_poll {
            self.owed_polls.entry(id).or_insert(Owed::NoWindowPollYet);
        }
        // A widget closes its own popup for a key or its app's code, which hands focus back.
        let target = reason.map_or(ReturnTarget::Trigger, |reason| {
            open.policy
                .return_plan(open.opened_by, reason, false)
                .target
        });
        let on_trigger = (self.at_last_poll.key.as_deref())
            .is_some_and(|key| key == id.0 || self.cards.is_trigger_of(key, id));
        let gone = match (target, open.watch.had_focus) {
            (ReturnTarget::ContinueTab(_), _) => Gone::TabbedOut,
            (ReturnTarget::Trigger | ReturnTarget::UnlessMoved, true) => Gone::UnderFocus,
            // Focus in the content of a card that closes with no plan goes to the trigger
            // where the host's view hands it back as the content goes.
            (ReturnTarget::None, true) if !on_trigger => Gone::UnderFocus,
            (ReturnTarget::Trigger | ReturnTarget::UnlessMoved | ReturnTarget::None, _) => {
                Gone::Unfocused
            }
        };
        self.cards.closed(id, gone, &open.moved_from);
    }

    /// Cancels the Tab on its way from a hover card's trigger ([`Overlays::heard_tab`]): any
    /// for `None`, else only one from `trigger`.
    fn cancel_tab_on(&mut self, trigger: Option<PopupId>) {
        if let Some(tab) = &mut self.tab_on
            && trigger.is_none_or(|trigger| trigger == tab.trigger)
        {
            tab.cancelled = true;
        }
    }

    /// Closes `id`'s open descendants, deepest first (`ParentClose`), with a tooltip inside
    /// it. One pass over the open popups, however many close.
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
        let descendants = self.open.descendants(id);
        for &child in descendants.iter().rev() {
            self.retire(child, CloseReason::ParentClose, now, out);
        }
        self.open.leave_all(&descendants.into_iter().collect());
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
    /// Whether focus on `key` is on this popup's trigger, or, where `parts` count, on a part
    /// keyed under its scope.
    fn owns(&self, key: &str, part: Part<'_>, parts: bool) -> bool {
        match part {
            Part::Edge(scope, _) | Part::Surface(scope) | Part::Content(scope) => {
                parts && scope == self.id.0
            }
            Part::Other => key == self.id.0,
        }
    }
}

impl Watch {
    fn observe(&mut self, at: FocusAt<'_>, ring: bool, moved: bool) -> bool {
        // Focus arriving without the ring while the pointer is over the surface came from a
        // press there, unless the observer saw the press land outside.
        let pressed_here = self.pointer_over && !ring && !self.pressed_outside;
        let saw = moved && (self.saw_input || pressed_here);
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
