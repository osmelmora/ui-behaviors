use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::el::VisualFlags;
use rune::{
    Direction, El, Key, KeyEvent, Pick, Picked, PointerButton, PointerEvent, Transition, Tx, el,
};
use ui_behaviors::LayoutDirection;
use ui_behaviors::hover_card::CardTrigger;
use ui_behaviors::navigation_menu::{Bar, ItemKind};
use ui_behaviors::overlay::{Escaped, HeardTab, Landing, Overlays, PopupId, Site, Within};

use crate::keys::{self, Keys};
use crate::popup;

/// Where the app keeps its window's [`Overlays`]: two paths into the root state, as a
/// [`Lens`](crate::Lens) is. Build it with [`window!`](crate::window!), once per app, and hand
/// it to [`Layer::new`] and to each popup widget.
pub struct Window<S> {
    pub(crate) read: for<'a> fn(&'a S) -> &'a Overlays,
    pub(crate) write: for<'a> fn(&'a mut S) -> &'a mut Overlays,
}

/// A poll the library judged: its clock, and the commits Rune had started by then
/// ([`rune::commit_generation`]).
pub(crate) type Judged = (f64, u64);

pub(crate) fn judged(now: f64) -> Judged {
    (now, rune::commit_generation())
}

/// Whether a poll at `now` is one Rune runs again in the frame of `last`, the last poll judged.
/// Rune polls again after a frame's handlers, at the frame's clock, before the commit that lands
/// the focus they asked for and the rows they changed: judged, such a poll sees focus where it
/// was and counts the frame twice. A poll at `last`'s clock is one when Rune started no commit
/// since, and in a frame with input even when it did, since Rune commits at a key before the
/// key's handlers run. A host that holds its clock across frames has a frame judged once a
/// commit and no input came between.
pub(crate) fn follows_up(last: Option<Judged>, now: f64, tx: &Tx) -> bool {
    last.is_some_and(|(clock, commits)| {
        clock == now && (commits == rune::commit_generation() || tx.input_waiting())
    })
}

/// A poll of the app's or of another widget's, as Rune's `poll` hook takes it: the state, the
/// clock and a [`Tx`], returning whether state changed. See [`Window::poll_with`].
pub type Poll<S> = dyn Fn(&mut S, f64, &mut Tx) -> bool;

impl<S> Clone for Window<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Window<S> {}

/// `window!(App => overlays)`: a [`Window`] over the field `overlays` of `App`.
#[macro_export]
macro_rules! window {
    ($S:ty => $($field:ident).+) => {
        $crate::Window::<$S>::new(|s: &$S| &s.$($field).+, |s: &mut $S| &mut s.$($field).+)
    };
}

impl<S: 'static> Window<S> {
    /// Prefer [`window!`](crate::window!).
    pub const fn new(
        read: for<'a> fn(&'a S) -> &'a Overlays,
        write: for<'a> fn(&'a mut S) -> &'a mut Overlays,
    ) -> Self {
        Window { read, write }
    }

    /// Call from the app's one `poll` (Rune allows one), every frame. It closes non-modal
    /// popups that focus left, runs a flow popover's Tab edges and the tooltips' focus rule
    /// and timers, and re-arms `wake_at` for the next timer. Returns whether state changed.
    ///
    /// An app with other polls (a [`VirtualListbox`](crate::VirtualListbox), its own timers)
    /// calls [`Window::poll_with`] instead, which runs them all. Combining polls by hand
    /// with `a || b` skips the second whenever the first reports a change.
    ///
    /// An app that skips it is caught by the first frame without it. Any popup or tooltip
    /// input in such a frame, any pointer move over the page, and any key that reaches the
    /// layer's root marks the window, and the next [`Layer::mount`] returns
    /// [`LayerError::PollMissing`] (debug builds panic there). The frame a resting window's
    /// timer asks for runs no poll, but its inputs carry that timer's poll's clock, so it counts
    /// as polled. One case goes unseen: while a modal is open Rune sends the root no pointer moves, so only
    /// inputs the library's own widgets take are checked.
    ///
    /// Rune runs `poll` again after a frame's handlers, at the frame's clock, before the focus
    /// they asked for lands, and the window judges only the poll that starts a frame. A host that
    /// holds its clock across frames, as `Runtime::frame(0.0)` does, has each frame judged that
    /// comes after a commit. A frame with the user's input at that held clock is judged a frame
    /// late, and its inputs count as polled.
    pub fn poll(self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        self.starts_frame(s, now, tx) && self.judge(s, now, tx)
    }

    fn judge(self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let tab_owed = (self.read)(s).tab_asked();
        let ring = tx.focus_visible();
        let at = keys::focus_at(tx.focused());
        // Rune says whether focus is anywhere in a popup's surface, keyed or not.
        let in_surface = |id: PopupId| tx.focus_within(&Keys::new(id.0).popup());
        let polled = (self.write)(s).poll_within(now, at, ring, in_surface);
        let changed = popup::carry_polled(tx, polled);
        if tab_owed {
            popup::send_tab(tx, ui_behaviors::Direction::Forward);
        }
        changed
    }

    /// [`Window::poll`], then every poll in `others`, each run whatever the ones before it
    /// returned. Returns whether any of them changed state. For an app's `rt.poll`:
    /// `WINDOW.poll_with(s, now, tx, &[&|s, now, tx| list().poll(s, now, tx)])`.
    ///
    /// `others` run only in the polls the window judges. When Rune commits between two polls at
    /// one clock, as when the window gains focus before its first commit or a handler drives
    /// another `Runtime` on the same thread, the window judges both, since that commit landed
    /// what the second one sees, and `others` run twice in that frame, as the app's `poll` does.
    pub fn poll_with(self, s: &mut S, now: f64, tx: &mut Tx, others: &[&Poll<S>]) -> bool {
        // The widgets' polls settle what the window's poll closed, so they skip the polls
        // it skips.
        if !self.starts_frame(s, now, tx) {
            return false;
        }
        let mut changed = self.judge(s, now, tx);
        for other in others {
            changed |= other(s, now, tx);
        }
        changed
    }

    /// Whether the library's polls judge a poll at `now`: whether it isn't one Rune runs again
    /// in the frame of the last one they judged ([`follows_up`]).
    fn starts_frame(self, s: &mut S, now: f64, tx: &Tx) -> bool {
        let mark = (self.write)(s).poll_mark();
        if follows_up(*mark, now, tx) {
            return false;
        }
        *mark = Some(judged(now));
        true
    }

    /// For the app's `rt.on_key`, the only key handler Rune runs when nothing is focused:
    /// Escape closes the topmost page-level tooltip or non-modal popup. Returns whether it
    /// took the key.
    pub fn on_key(self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        escape_at(self, Within::PAGE, s, ev, tx) == EscapeAt::ClosedAbove
    }
}

pub(crate) fn is_plain_tab(ev: &KeyEvent) -> bool {
    ev.key == Key::Tab && ev.mods == rune::Mods::default()
}

/// What a key did at a level before the level's own popup saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EscapeAt {
    /// Escape closed a tooltip or a popup open above the level: the key is taken.
    ClosedAbove,
    /// Not Escape, or the level's own popup is on top: the key is the level's.
    LeftToLevel,
}

pub(crate) fn escape_at<S: 'static>(
    window: Window<S>,
    from: Within,
    s: &mut S,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> EscapeAt {
    if ev.key != Key::Escape {
        return EscapeAt::LeftToLevel;
    }
    match (window.write)(s).escape(from, tx.clock()) {
        Escaped::Closed(closed) => {
            popup::carry_closed(tx, &closed);
            EscapeAt::ClosedAbove
        }
        Escaped::Own | Escaped::Nothing => EscapeAt::LeftToLevel,
    }
}

/// One modal opened from a level, then everything that modal's own level mounts.
struct ModalChain(Vec<El>);

impl ModalChain {
    fn leaf(modal: El) -> Self {
        ModalChain(vec![modal])
    }

    fn level(modal: El, nonmodal: Vec<El>, inner: Option<ModalChain>) -> Self {
        let mut chain = vec![modal];
        chain.extend(nonmodal);
        chain.extend(inner.into_iter().flat_map(|inner| inner.0));
        ModalChain(chain)
    }
}

/// An empty element that runs `report` on the frame after the view first builds it under
/// `key`. Rune's `poll` is one fn pointer the app owns (`runtime.rs:481`) and no element has a
/// timer, so a mounted element's layout report is the one event that runs code the view
/// built. A new key mounts a new element, which reports. Rune reports again when the element
/// moves, so `report` is repeatable. With no transition the old element leaves at once: one
/// still exiting would be reused under its old key and report nothing.
pub(crate) fn report_on_the_next_frame<S: 'static>(
    key: String,
    report: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .size(0.0, 0.0)
        .a11y_hidden()
        .transition(Transition::none())
        .on_layout_tx(move |s: &mut S, _, tx: &mut Tx| report(s, tx))
}

fn triggers_report<S: 'static>(
    window: Window<S>,
    mut sites: Vec<(&'static str, Site)>,
    mut cards: Vec<(&'static str, CardTrigger)>,
    mut bars: Vec<Bar>,
) -> El {
    sites.sort_unstable_by_key(|(key, _)| *key);
    cards.sort_unstable_by_key(|(key, _)| *key);
    bars.sort_unstable_by_key(|bar| bar.menu);
    let mut digest = DefaultHasher::new();
    for (key, site) in &sites {
        (key, site.within, site.tooltip).hash(&mut digest);
    }
    for (key, trigger) in &cards {
        let timing = [trigger.policy.delay, trigger.policy.close_delay].map(f64::to_bits);
        (key, trigger.card, timing).hash(&mut digest);
    }
    for bar in &bars {
        let policy = bar.policy;
        let timing = [policy.delay, policy.close_delay].map(f64::to_bits);
        let horizontal = bar.orientation == ui_behaviors::Orientation::Horizontal;
        (
            bar.menu,
            &bar.items,
            horizontal,
            timing,
            policy.open_on_hover,
        )
            .hash(&mut digest);
    }
    let key = format!("ui-behaviors/sites/{:016x}", digest.finish());
    report_on_the_next_frame(key, move |s: &mut S, tx: &mut Tx| {
        let overlays = (window.write)(s);
        let (shown, sites_changed) = overlays.set_sites(sites.iter().copied(), tx.clock());
        let cards_changed = overlays.set_card_triggers(cards.iter().copied(), tx.clock());
        let bars_changed = overlays.set_navigation_menus(bars.iter().cloned(), tx.clock());
        if shown.is_some_and(|shown| shown.instant) {
            tx.instant();
        }
        if !(sites_changed || cards_changed || bars_changed) {
            tx.live_only();
        }
    })
}

/// Answers each ring of open popup `keys`' own timer ([`Overlays::tick_at`]), keyed by how
/// many times it has rung. `None` before the first ring.
pub(crate) fn ticker<S: 'static>(
    window: Window<S>,
    s: &S,
    keys: Keys,
    answer: impl Fn(&mut S, &mut Tx) + 'static,
) -> Option<El> {
    let rung = (window.read)(s).ticks(keys.id());
    (rung > 0).then(|| report_on_the_next_frame(keys.tick(rung), answer))
}

pub(crate) const WINDOW_FILLING_ROOT: &str = "ui-behaviors/root";

const POPUPS: &str = "ui-behaviors/popups";

/// Puts `popups` in the root in order, over every raised element of the page. Rune stacks
/// raised elements by the storage slot each was given
/// (`rune-runtime/src/runtime/paint/state/layer_order.rs:200`), so raising each popup would
/// leave their order to chance. It lifts a portal over its owner in tree order, so one raised
/// owner lifts them all.
///
/// Mount it before another child of the root. Rune drops a paint order that equals the tree's
/// (`layer_order.rs:354`), and then takes the modal in the highest slot for the top one
/// (`rune-runtime/src/runtime/input/focus/mod.rs:698`). An owner raised over a later sibling
/// keeps the two orders apart.
fn over_the_page(popups: impl Iterator<Item = El>) -> El {
    let owner = el().key(POPUPS).size(0.0, 0.0).a11y_hidden().raise();
    popups.fold(owner, |owner, popup| owner.portal(POPUPS, unraised(popup)))
}

/// A popup's surface the kit raised itself would leave the order of [`over_the_page`], and take
/// focus from a dialog opened in it. The owner there already lifts it, so its own raise goes. Rune
/// has no builder that takes one back.
pub(crate) fn unraised(mut surface: El) -> El {
    surface.vis_flags.set(VisualFlags::RAISE, false);
    surface
}

/// Asks for the next frame whenever focus reaches or leaves `element`. The library's polls run
/// once a frame, at its start, before the frame's input ([`Window::poll`]), and a frame whose
/// input moves focus asks for no other. The focus rules in [`Window::poll`] and a widget's own poll would then wait for the
/// next input. So what they watch asks: a trigger, a popover's surface, an edge stop, a
/// combobox's field.
pub(crate) fn polls_when_focus_moves(element: El) -> El {
    element.on_focus_within_change_any(|_, tx: &mut Tx| tx.wake_at(tx.clock()))
}

/// Marks `element` as popup `popup`'s trigger or surface, the popup opening from `within`. A
/// press that goes to it, or to anything inside it, landed there ([`sees_presses`]).
pub(crate) fn press_zone(element: El, popup: PopupId, within: Within) -> El {
    element.data(PressZone(Landing { popup, within }))
}

struct PressZone(Landing);

/// Tells the window's [`Overlays`] where every mouse button that goes down in the window
/// lands, as Rune's passive observer on popup `id`'s `element` sees it
/// ([`Overlays::press_seen`]). Rune's hit test finds the element the press goes to, on the
/// frame the user saw, and the nearest [`press_zone`] holding it is where it landed. So a
/// control drawn over a trigger takes the press, and so does the page through a clipped part
/// of a surface. The press still reaches what it landed on. The window's next poll judges it,
/// and asks for that frame.
///
/// Rune skips the observer while a modal above it is open. It also runs it only for a button
/// that goes down while none is held, so a second button pressed during a press or a drag
/// goes unseen.
pub(crate) fn sees_presses<S: 'static>(element: El, window: Window<S>, id: PopupId) -> El {
    element.on_any_press(
        move |_: &mut S, _: PointerButton, p: PointerEvent, tx: &mut Tx| {
            hit_test(tx, &p, move |s: &mut S, hit, now| {
                (window.write)(s).press_seen(id, landing(hit), now);
            });
        },
    )
}

/// Runs `f` with what a press at `p` goes to, as Rune dispatches it: the topmost element that
/// takes input there, on the frame the user saw. `f` runs after this handler, in the same
/// frame, with the handler's clock, and the handler asks for the next frame, where a poll
/// judges what `f` noted. The `Tx` Rune hands `f` itself reads 0 and asks for no frame.
pub(crate) fn hit_test<S: 'static>(
    tx: &mut Tx,
    p: &PointerEvent,
    f: impl FnOnce(&mut S, Option<&Picked>, f64) + 'static,
) {
    let (pick, now) = (Pick::new().interactive(true), tx.clock());
    tx.element_at_with(
        p.window_x,
        p.window_y,
        pick,
        move |s: &mut S, hit, _: &mut Tx| f(s, hit.as_ref(), now),
    );
    tx.wake_at(now);
}

pub(crate) fn landed_in(hit: Option<&Picked>, id: PopupId) -> bool {
    landing(hit).is_some_and(|landed| landed.popup == id)
}

/// Where a press that went to `hit` landed: the nearest [`press_zone`] holding it.
fn landing(hit: Option<&Picked>) -> Option<Landing> {
    hit.and_then(|hit| hit.data::<PressZone>())
        .map(|zone| zone.0)
}

type OnWindowFocus<S> = Rc<dyn Fn(&mut S, bool, &mut Tx)>;
pub(crate) type OnKey<S> = Rc<dyn Fn(&mut S, &KeyEvent, &mut Tx) -> bool>;
pub(crate) type OnButtonUp<S> = Rc<dyn Fn(&mut S)>;

/// A named part of a popup's content, which the popup's descriptor and its content both refer
/// to: an alert dialog's cancel action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartKey(pub &'static str);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Parts {
    pub(crate) title: bool,
    pub(crate) description: bool,
    pub(crate) cancels: Vec<PartKey>,
}

/// One level of the window's overlays while the view builds it: the page, or the content of
/// one open popup. The last modal in tree order is the active one. Its trap holds its own subtree
/// and every overlay anchored inside it, and leaves everything else inert. [`Layer::mount`] emits
///
/// ```text
/// root ─┬─ page
///       ├─ an empty raised element that owns the popups' portals
///       ├─ the frame's trigger sites, an empty element that reports them to the window
///       ├─ page-level non-modal popups, each followed by its own non-modal children
///       ├─ modal 0 (a Dialog)
///       ├─ its non-modal popups (a Popover, a Tooltip)
///       ├─ modal 1 (a Select opened in the Dialog)
///       ├─ …
///       └─ the toaster's region
/// ```
///
/// Every popup mounts through a portal (`El::portal`) into the root, from an owner that is raised
/// (`El::raise`). Rune paints a raised element and gives it the pointer above everything that
/// isn't raised, and a portal above its owner. So the popups stack in the order above, over the
/// page and over every element raised in it: a navigation menu's panel, or one of the app's. The
/// toaster's region comes last, over every popup, modals too. An element the app raises inside a
/// popup draws over that popup and over every other one, unless it is anchored to an element of
/// the popup.
///
/// A popup leaves its ancestors' group compositing, so a `layer_opacity` or a blur on the root or
/// the page doesn't reach the popups: a root faded to 0 still shows an open popover. A popup's
/// own `paint_order` doesn't move it among the others either; they stack in the order above.
///
/// A popup widget's `view` takes the level its trigger is built in and pushes its popup there,
/// only while open. A container popup builds its content with a child level, handed to the
/// content closure. The outer level is borrowed for that call, so a widget built inside can
/// only reach the inner one: nesting follows the code that builds it.
///
/// Each library trigger is noted in the level it is built in, every frame. The window takes
/// that table whole, so a popup follows a trigger that moves to another level, and a trigger
/// the view stops building, or builds without its tooltip, is forgotten. A popup whose trigger
/// the view stops building closes, as it leaves the view with its trigger.
pub struct Layer<S> {
    window: Window<S>,
    within: Within,
    nonmodal: Vec<El>,
    modal: Option<ModalChain>,
    on_top: Vec<El>,
    sites: Vec<(&'static str, Site)>,
    cards: Vec<(&'static str, CardTrigger)>,
    bars: Vec<Bar>,
    parts: Parts,
    field_key: OnKey<S>,
    errors: Vec<LayerError>,
    window_focus: Option<OnWindowFocus<S>>,
    on_key: Option<OnKey<S>>,
    button_up: Vec<OnButtonUp<S>>,
    dir: LayoutDirection,
}

/// Why [`Layer::mount`] returned no root: a widget wired wrong, or two modals at once. Debug builds
/// panic on all but [`TwoModals`](LayerError::TwoModals).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayerError {
    /// A popup or tooltip input arrived in a frame whose [`Window::poll`] never ran: the app's
    /// `poll` doesn't call it, so popovers never close on focus-out and tooltips never open.
    PollMissing,
    /// A combobox closed, or its text was edited, and its own poll never ran: the app's `poll`
    /// doesn't run [`Combobox::poll`](crate::Combobox::poll) for it, so its typed text never
    /// opens its list and a close never puts its text back.
    ComboboxPollMissing {
        /// The combobox's `scope`, the first by name when several miss their poll.
        combobox: &'static str,
    },
    /// Two modals were opened from one level in one view. The window's `Overlays` never keeps
    /// both open, so a view that builds both read state from somewhere else.
    TwoModals {
        /// The `scope` of the popup whose content opened both, `None` at the page level.
        level: Option<&'static str>,
    },
    /// A dialog's content marked no title with [`Layer::title`], so the dialog has no name.
    Untitled {
        /// The dialog's `scope`.
        dialog: &'static str,
    },
    /// An alert dialog's content didn't mark its cancel part exactly once with
    /// [`Layer::cancel`], so focus has no least destructive action to open on.
    CancelPart {
        /// The alert dialog's `scope`.
        dialog: &'static str,
        /// The cancel part's name, as given to [`Dialog::alert`](crate::Dialog::alert).
        cancel: &'static str,
        /// How many times the content marked it.
        marked: usize,
    },
    /// A part of a popup's content was declared at the page level.
    OutsidePopup {
        /// The [`Layer`] method that marked it: `title`, `description` or `cancel`.
        part: &'static str,
    },
    /// Two rows of one menu's open levels have the same key, shown here as its element's.
    /// A menu names its rows by key across the whole tree, submenus included.
    DuplicateMenuRow {
        /// The menu's `scope`.
        menu: &'static str,
        /// The element key the two rows share.
        row: String,
    },
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayerError::PollMissing => write!(f, "the app's poll doesn't call Window::poll"),
            LayerError::ComboboxPollMissing { combobox } => write!(
                f,
                "the app's poll doesn't run Combobox::poll for combobox {combobox:?}: pass it \
                 to Window::poll_with"
            ),
            LayerError::TwoModals { level } => {
                write!(f, "two modals opened from {}", level.unwrap_or("the page"))
            }
            LayerError::Untitled { dialog } => {
                write!(
                    f,
                    "dialog {dialog:?} has no title: mark one with Layer::title"
                )
            }
            LayerError::CancelPart {
                dialog,
                cancel,
                marked,
            } => write!(
                f,
                "alert dialog {dialog:?} marked its cancel part {cancel:?} {marked} times: \
                 mark it once with Layer::cancel"
            ),
            LayerError::OutsidePopup { part } => {
                write!(f, "Layer::{part} names a part of a popup's content")
            }
            LayerError::DuplicateMenuRow { menu, row } => write!(
                f,
                "menu {menu:?} has two rows keyed {row:?}: keys are unique across a menu and \
                 its submenus"
            ),
        }
    }
}

impl std::error::Error for LayerError {}

impl LayerError {
    fn is_miswiring(&self) -> bool {
        match self {
            LayerError::PollMissing
            | LayerError::ComboboxPollMissing { .. }
            | LayerError::Untitled { .. }
            | LayerError::CancelPart { .. }
            | LayerError::OutsidePopup { .. }
            | LayerError::DuplicateMenuRow { .. } => true,
            LayerError::TwoModals { .. } => false,
        }
    }
}

impl<S: 'static> Layer<S> {
    /// The page level, for the view's root. `s` is the view's state.
    pub fn new(window: Window<S>, s: &S) -> Self {
        let page_key: OnKey<S> = Rc::new(move |s, ev, tx| {
            escape_at(window, Within::PAGE, s, ev, tx) == EscapeAt::ClosedAbove
        });
        let mut layer = Layer::at(window, Within::PAGE, page_key);
        if (window.read)(s).poll_missing() {
            layer.errors.push(LayerError::PollMissing);
        }
        if let Some(PopupId(combobox)) = (window.read)(s).widget_poll_missing() {
            layer
                .errors
                .push(LayerError::ComboboxPollMissing { combobox });
        }
        layer
    }

    /// Lays the window out right to left. The root takes `El::dir(Rtl)`, so the page and every
    /// popup mirror and a submenu opens to its row's left, and menus swap the arrows that open
    /// and close a submenu. Rune reports no direction to a view or a handler, so this flag is
    /// where the library learns it. Set it on the page level; the levels inside inherit it.
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.dir = match rtl {
            true => LayoutDirection::RightToLeft,
            false => LayoutDirection::LeftToRight,
        };
        self
    }

    /// The window's layout direction ([`Layer::rtl`]).
    pub fn direction(&self) -> LayoutDirection {
        self.dir
    }

    /// This level, for a programmatic open from a handler the content builds.
    pub fn within(&self) -> Within {
        self.within
    }

    /// The window's overlays, for reading in the view.
    pub fn overlays<'s>(&self, s: &'s S) -> &'s Overlays {
        (self.window.read)(s)
    }

    /// A non-modal overlay the kit builds itself (a tooltip), at this level. At a modal popup's
    /// level, it stays live only while it is anchored inside that popup.
    pub fn overlay(&mut self, overlay: El) {
        self.nonmodal.push(overlay);
    }

    /// A non-modal overlay the kit keeps over every popup, modals too: the toaster's region.
    pub(crate) fn overlay_on_top(&mut self, overlay: El) {
        self.on_top.push(overlay);
    }

    /// A key for an element of this popup's content, owned by the popup, so it can't collide
    /// with a key on the page. At the page level it is `name` itself. Focus anywhere in a
    /// popup's surface counts as inside, whatever its key.
    pub fn key(&self, name: &str) -> String {
        match self.within.parent() {
            Some(PopupId(scope)) => Keys::new(scope).part(name),
            None => name.to_owned(),
        }
    }

    /// The dialog's title, in a dialog's content: the dialog is labelled by it. Required.
    pub fn title(&mut self, title: El) -> El {
        self.parts.title = true;
        match self.content_keys_or_fail("title") {
            Some(keys) => title.key(keys.title()),
            None => title,
        }
    }

    /// The dialog's description, in a dialog's content: the dialog is described by it.
    pub fn description(&mut self, description: El) -> El {
        self.parts.description = true;
        match self.content_keys_or_fail("description") {
            Some(keys) => description.key(keys.description()),
            None => description,
        }
    }

    /// An alert dialog's cancel action, the least destructive one: focus opens on it. `part`
    /// is the one given to [`Dialog::alert`](crate::Dialog::alert), and an alert dialog's
    /// content must mark it exactly once. The action is keyed under the dialog and always
    /// enabled, since cancelling has to be possible.
    pub fn cancel(&mut self, part: PartKey, action: El) -> El {
        self.parts.cancels.push(part);
        match self.content_keys_or_fail("cancel") {
            Some(keys) => action.key(keys.part(part.0)).disabled(false).autofocus(),
            None => action,
        }
    }

    pub(crate) fn field_handler(&self) -> OnKey<S> {
        self.field_key.clone()
    }

    /// A text field in this level's content. A focused field runs no `on_key`, so without
    /// this its keys go past the popup's own handling. Its Escape then reaches Rune's
    /// dismissal of the modal it is in, which clears focus first: the topmost popup above
    /// that modal closes, or the modal itself, and a dialog can't refuse it without losing
    /// focus. With no modal open the Escape only blurs the field, and a popover or a tooltip
    /// at the page level misses it. This sets the field's `on_input_key` and lets every key
    /// but a handled Escape through to the editor.
    pub fn field(&self, field: El) -> El {
        let field_key = self.field_key.clone();
        field.on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| field_key(s, ev, tx))
    }

    /// The app's own window-focus handler. Rune delivers window focus to the view's root only,
    /// which the layer owns. It runs after the layer's.
    pub fn on_window_focus(mut self, f: impl Fn(&mut S, bool, &mut Tx) + 'static) -> Self {
        self.window_focus = Some(Rc::new(f));
        self
    }

    /// The app's own root key handler. It runs when the layer leaves a key alone.
    pub fn on_key(mut self, f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static) -> Self {
        self.on_key = Some(Rc::new(f));
        self
    }

    /// The window's root, to return from the view: `page` filling the window, then every
    /// level's popups in the order above. The root tells the window when it gains and loses
    /// focus, which closes the popups whose policy says so, and takes Escape for page-level
    /// popups while focus is elsewhere on the page. It takes the Tab the window sends on from a
    /// hover card's trigger once a close, a move or an input has cancelled it, or focus has left
    /// that trigger, when the control with focus passes it on ([`HoverCard`](crate::HoverCard)).
    /// It also watches the pointer move and the keys that reach it, to check that the frame they
    /// arrive in ran [`Window::poll`], and tells a combobox when a mouse button comes up.
    pub fn mount(self, page: El) -> Result<El, LayerError> {
        if let Some(error) = self.errors.into_iter().next() {
            debug_assert!(!error.is_miswiring(), "{error}");
            return Err(error);
        }
        let window = self.window;
        let (app_focus, app_key) = (self.window_focus, self.on_key);
        let button_up: Rc<[OnButtonUp<S>]> = self.button_up.into();
        let root = match self.dir {
            LayoutDirection::LeftToRight => el(),
            LayoutDirection::RightToLeft => el().dir(Direction::Rtl),
        };
        let modal = self.modal.map(|chain| chain.0).unwrap_or_default();
        let popups = (self.nonmodal.into_iter()).chain(modal).chain(self.on_top);
        Ok(root
            .key(WINDOW_FILLING_ROOT)
            .w_full()
            .h_full()
            .child(page.w_full().h_full())
            .overlay_target(POPUPS)
            .child(over_the_page(popups))
            .child(triggers_report(window, self.sites, self.cards, self.bars))
            .on_window_focus(move |s: &mut S, focused: bool, tx: &mut Tx| {
                let closed = (window.write)(s).window_focus(focused, tx.clock());
                popup::carry_closed(tx, &closed);
                if let Some(f) = &app_focus {
                    f(s, focused, tx);
                }
            })
            .on_pointer_move_local(move |s: &mut S, p: PointerEvent, tx: &mut Tx| {
                if !p.pressing {
                    button_up.iter().for_each(|f| f(s));
                }
                let overlays = (window.write)(s);
                overlays.frame_input(tx.clock());
                if !overlays.poll_missing() {
                    tx.live_only();
                }
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let overlays = (window.write)(s);
                overlays.frame_input(tx.clock());
                // A Tab the window sent on from a hover card's trigger, which a close, a move
                // or an input since then cancelled, or which a focus move took off the trigger.
                if is_plain_tab(ev) && overlays.heard_tab(None) == HeardTab::Drop {
                    return true;
                }
                escape_at(window, Within::PAGE, s, ev, tx) == EscapeAt::ClosedAbove
                    || app_key.as_ref().is_some_and(|f| f(s, ev, tx))
            }))
    }

    /// `f` runs for each move of the pointer in the window with no mouse button held. Rune
    /// reports a press's release as such a move, wherever the pointer is, and a button held
    /// still brings none.
    pub(crate) fn on_button_up(&mut self, f: OnButtonUp<S>) {
        self.button_up.push(f);
    }

    pub(crate) fn nest(&self, id: PopupId, field_key: OnKey<S>) -> Layer<S> {
        Layer {
            dir: self.dir,
            ..Layer::at(self.window, Within::popup(id), field_key)
        }
    }

    pub(crate) fn parts(&self) -> &Parts {
        &self.parts
    }

    pub(crate) fn fail(&mut self, error: LayerError) {
        self.errors.push(error);
    }

    /// The view built the library trigger keyed `key` at this level.
    pub(crate) fn site(&mut self, key: &'static str, tooltip: bool) {
        let site = Site {
            within: self.within,
            tooltip,
        };
        self.sites.push((key, site));
    }

    pub(crate) fn card_trigger(&mut self, key: &'static str, card: CardTrigger) {
        self.site(key, false);
        self.cards.push((key, card));
    }

    pub(crate) fn nav_bar(&mut self, bar: Bar) {
        let shown_triggers = (bar.items.iter()).filter(|item| item.kind != ItemKind::Link);
        for item in shown_triggers.filter(|item| !item.hidden) {
            self.site(item.key, false);
        }
        self.bars.push(bar);
    }

    pub(crate) fn push_nonmodal(&mut self, surface: El, inner: Layer<S>) {
        self.nonmodal.push(surface);
        self.adopt(inner);
    }

    /// Takes in `inner`, the level of a non-modal popup open at this level, whose own surface
    /// is already placed: a navigation menu's panel, which the view builds in its trigger's
    /// list item. What opens in it mounts with this level's popups.
    pub(crate) fn adopt(&mut self, inner: Layer<S>) {
        self.nonmodal.extend(inner.nonmodal);
        self.on_top.extend(inner.on_top);
        self.errors.extend(inner.errors);
        self.sites.extend(inner.sites);
        self.cards.extend(inner.cards);
        self.bars.extend(inner.bars);
        self.button_up.extend(inner.button_up);
        self.hoist_modal_opened_in_nonmodal(inner.modal);
    }

    fn hoist_modal_opened_in_nonmodal(&mut self, modal: Option<ModalChain>) {
        if let Some(chain) = modal {
            self.set_modal(chain);
        }
    }

    pub(crate) fn push_leaf_modal(&mut self, modal: El) {
        self.set_modal(ModalChain::leaf(modal));
    }

    pub(crate) fn push_modal(&mut self, modal: El, inner: Layer<S>) {
        self.on_top.extend(inner.on_top);
        self.errors.extend(inner.errors);
        self.sites.extend(inner.sites);
        self.cards.extend(inner.cards);
        self.bars.extend(inner.bars);
        self.button_up.extend(inner.button_up);
        self.set_modal(ModalChain::level(modal, inner.nonmodal, inner.modal));
    }

    fn set_modal(&mut self, chain: ModalChain) {
        if self.modal.is_some() {
            self.errors.push(LayerError::TwoModals {
                level: self.within.parent().map(|PopupId(scope)| scope),
            });
        }
        self.modal = Some(chain);
    }

    fn at(window: Window<S>, within: Within, field_key: OnKey<S>) -> Self {
        Layer {
            window,
            within,
            nonmodal: Vec::new(),
            modal: None,
            on_top: Vec::new(),
            sites: Vec::new(),
            cards: Vec::new(),
            bars: Vec::new(),
            parts: Parts::default(),
            field_key,
            errors: Vec::new(),
            window_focus: None,
            on_key: None,
            button_up: Vec::new(),
            dir: LayoutDirection::LeftToRight,
        }
    }

    fn content_keys_or_fail(&mut self, part: &'static str) -> Option<Keys> {
        let scope = self.within.parent().map(|PopupId(scope)| scope);
        if scope.is_none() {
            self.errors.push(LayerError::OutsidePopup { part });
        }
        scope.map(Keys::new)
    }
}
