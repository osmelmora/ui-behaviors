//! [`Popup::apply`] returns one [`Change`] per transition that happened, and `None` for an
//! open while open, a close while closed, or a dismissal the policy ignores. So a host can
//! send every event it sees and act only on what comes back.
//!
//! Every transition starts a new [`Session`], so state a widget keeps for one open (a cursor,
//! a typeahead query) can be stamped with it and read as stale once the popup has closed or
//! reopened, whoever closed it.

use crate::Direction;
use crate::overlay::PopupId;

/// A kind of popup the library has a policy for ([`PopupPolicy::preset`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PopupKind {
    /// A menu of actions. Modal; Tab or the window losing focus closes it.
    Menu,
    /// A select's list of options. It closes as a menu does, and opens on the selected option.
    Select,
    /// A combobox's list of options. Focus stays in the field, and leaving the field closes the
    /// list.
    Combobox,
    /// A non-modal panel that Tab flows into and out of. Focus leaving it closes it.
    Popover,
    /// A modal dialog. Tab stays inside, and focus goes back to the trigger however it closes.
    Dialog,
    /// A dialog that asks for a decision: an outside press never closes it, and it opens on the
    /// least destructive action, which the caller names.
    AlertDialog,
    /// A tooltip. Focus never moves into it or back.
    Tooltip,
    /// A hover card: a preview the pointer or keyboard focus resting on its trigger opens
    /// ([`hover_card`](crate::hover_card)). Non-modal, and it opens with focus where it is. Tab
    /// flows from its trigger into it and out to what follows the trigger. Focus leaving it,
    /// Escape, a press outside and the window losing focus close it.
    HoverCard,
    /// A navigation menu's panel ([`navigation_menu`](crate::navigation_menu)). Non-modal, and it
    /// opens with focus where it is. Tab is the host's, which places the panel right after its
    /// trigger. Focus leaving the menu, Escape and a press outside it close it, and the window
    /// losing focus leaves it open.
    NavigationMenu,
}

/// What the Escape key does to an open popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Escape {
    /// Escape leaves it open.
    Ignore,
    /// Escape dismisses it, which the app may refuse ([`Input::Dismiss`]).
    Dismiss,
    /// Escape dismisses it, which the app may refuse, when its own level hears the key: focus
    /// is inside it. An Escape the page or a popup beneath it hears leaves it open. Past a
    /// non-modal one, such as a drawer ([`drawer::policy`](crate::drawer::policy)), the key goes
    /// to the next popup. A modal one stops it.
    DismissFromInside,
}

/// What a press outside an open popup does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutsidePress {
    /// The popup stays open.
    Ignore,
    /// Dismiss and stop the press, so layers beneath stay as they are.
    DismissAndConsume,
    /// Dismiss and let the press reach whatever is under it.
    DismissAndPassThrough,
}

/// What a press outside an open modal does. There is no pass-through: a press that dismisses
/// stops there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModalOutsidePress {
    /// The modal stays open.
    Ignore,
    /// Dismiss and stop the press ([`OutsidePress::DismissAndConsume`]).
    Dismiss,
}

/// What Tab does while a popup is open, read from either kind of policy
/// ([`PopupPolicy::tab_mode`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabMode {
    /// Tab closes the popup and focus moves on from the trigger.
    Close,
    /// Tab moves from the trigger into the popup and on; focus leaving closes it.
    Flow,
    /// Tab wraps inside the popup.
    Trap,
    /// The host moves focus and nothing closes.
    Native,
}

/// What Tab does in an open modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModalTab {
    /// Tab closes the popup and focus moves on from the trigger.
    Close,
    /// Tab wraps inside the popup.
    Trap,
}

/// What Tab does in an open non-modal popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NonModalTab {
    /// Tab closes the popup and focus moves on from the trigger.
    Close,
    /// Tab moves from the trigger into the popup and on; focus leaving closes it.
    Flow,
    /// The host moves focus and nothing closes.
    Native,
}

/// The key that opened a popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpeningKey {
    /// Enter on the trigger.
    Enter,
    /// Space on the trigger.
    Space,
    /// Down on the trigger.
    Down,
    /// Up on the trigger. A menu opens on its last item.
    Up,
    /// Home on a select's trigger, which opens on the first option.
    Home,
    /// End on a select's trigger, which opens on the last option.
    End,
    /// Alt+Down on a select's or a combobox's trigger.
    AltDown,
    /// The Menu key or Shift+F10 on a context menu's area.
    ContextMenu,
}

/// What opened a popup. It decides whether focus shows its ring, on the way in and on the way
/// back to the trigger ([`PopupPolicy::return_plan`]), and for a menu or a select
/// where focus lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Opener {
    /// The user changed a combobox's text: typing, a paste, an input method's commit, an
    /// assistive technology's set value.
    Input,
    /// A key opened it, and focus shows its ring.
    Keyboard(OpeningKey),
    /// A pointer press on the trigger, or on a context menu's area.
    Press,
    /// The pointer rested on the trigger (a tooltip's or a hover card's open delay ran out, or
    /// the tooltip group was warm).
    Hover,
    /// The trigger took keyboard focus (a tooltip, a hover card). Like a key's open, it shows
    /// the ring on focus a key's close gives back, where the popup's policy gives focus back
    /// ([`PopupPolicy::return_plan`]): a tooltip and a combobox give none back.
    Focus,
    /// The app opened it from its own code, such as a menu item that opens a dialog.
    Programmatic,
}

/// Where focus goes as a popup opens, as [`Change::Opened`] reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InitialFocus {
    /// Focus stays where it is (a combobox's input, a tooltip's trigger).
    Keep,
    /// The popup itself, with no item highlighted.
    Surface,
    /// The first item.
    First,
    /// The last item.
    Last,
    /// The selected option, unless it is gone or disabled, else the first.
    SelectedOrFirst,
    /// The host's own order: the element the caller marked (`autofocus`, an alert dialog's
    /// least destructive action), else the first Tab stop, else the popup itself.
    Auto,
}

/// How a policy picks a popup's [`InitialFocus`] from its [`Opener`]
/// ([`PopupPolicy::initial_focus`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FocusOnOpen {
    /// A press focuses the popup itself, Up the last item, anything else the first.
    Menu,
    /// Home the first option, End the last, anything else the value's option.
    Select,
    /// This focus, whatever opened the popup.
    Fixed(InitialFocus),
}

/// Where focus goes as a popup closes, for [`PopupPolicy::return_plan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FocusReturn {
    /// Focus stays where it is, unless Tab closed the popup.
    Never,
    /// Focus goes back to the trigger, whatever closed the popup.
    Always,
    /// By why it closed: see [`PopupPolicy::return_plan`].
    ByReason,
}

/// What closes an open non-modal popup. Its widget and the app can always close it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DismissPolicy {
    /// What Escape does.
    pub escape: Escape,
    /// What a press outside it does.
    pub outside_press: OutsidePress,
    /// Whether focus leaving it closes it. The window's `poll` watches focus only for a popup
    /// that sets this.
    pub focus_out: bool,
    /// Whether the window losing focus closes it.
    pub window_blur: bool,
}

/// What closes an open modal. Its widget and the app can always close it, and focus leaving
/// never does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModalDismissPolicy {
    /// What Escape does.
    pub escape: Escape,
    /// What a press outside it does.
    pub outside_press: ModalOutsidePress,
    /// Whether the window losing focus closes it.
    pub window_blur: bool,
}

/// How a popup closes, and where focus goes as it opens and closes. [`PopupPolicy::preset`]
/// gives the one for each [`PopupKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPolicy {
    /// A modal. Opening it closes every open modal that isn't its ancestor.
    Modal {
        /// What closes it.
        dismiss: ModalDismissPolicy,
        /// What Tab does while it is open.
        tab: ModalTab,
        /// Where focus goes as it opens.
        focus_on_open: FocusOnOpen,
        /// Where focus goes as it closes.
        focus_return: FocusReturn,
    },
    /// A non-modal popup. The window's `poll` closes it when focus leaves or a press lands
    /// outside, as its [`DismissPolicy`] allows.
    NonModal {
        /// What closes it.
        dismiss: DismissPolicy,
        /// What Tab does while it is open.
        tab: NonModalTab,
        /// Where focus goes as it opens.
        focus_on_open: FocusOnOpen,
        /// Where focus goes as it closes.
        focus_return: FocusReturn,
    },
}

/// What an outside press landed on. A renderer that blocks the press reports `Blocked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutsideTarget {
    /// The press was stopped, as a modal stops one, and reached nothing beneath.
    Blocked,
    /// The press landed on something that took focus.
    Focusable,
    /// The press landed on something that took no focus.
    NonFocusable,
}

/// Why a popup closes. The policy decides which reasons close it, and
/// [`PopupPolicy::return_plan`] where focus goes after each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseReason {
    /// The Escape key closed it.
    Escape,
    /// Tab left it in this direction. Focus goes to the trigger, then on from it.
    Tab(Direction),
    /// A press landed outside it, on this target.
    OutsidePress(OutsideTarget),
    /// The user picked an item or an option in it.
    Selection,
    /// A press on its trigger closed it.
    TriggerPress,
    /// Focus left it, or left the element that keeps focus while it shows (a combobox's field,
    /// a tooltip's trigger).
    FocusOut,
    /// The window lost focus.
    WindowBlur,
    /// The pointer left both the trigger and the popup (a hover-opened tooltip or hover card).
    HoverLeave,
    /// Another popup took its place: a tooltip opening while this one shows, a modal opening
    /// beside this one, a hover card the pointer opened while this one, which the pointer
    /// opened too, shows.
    Takeover,
    /// Its parent popup closed; children close first, so their focus returns inside the parent.
    ParentClose,
    /// The view stopped building its trigger, and with it the popup: it closes and no focus
    /// moves. A hover card closes for it too when the view builds its trigger for another card.
    TriggerGone,
    /// The app closed it from its own code, such as a dialog's Close button.
    Programmatic,
    /// A drag dismissed it: a drawer released past its smallest snap point, or flung toward
    /// its edge ([`drawer`](crate::drawer)).
    Swipe,
    /// Its widget was disabled. A tooltip also hides for it when its trigger is gone or lost its
    /// tooltip, and a hover card closes for it when the view builds its trigger with no card.
    Disabled,
}

impl CloseReason {
    /// A user's attempt to dismiss, which the app may refuse ([`Input::Dismiss`]): Escape, an
    /// outside press and a swipe. Every other reason is the widget's or the app's own close.
    pub fn is_dismissal(self) -> bool {
        matches!(
            self,
            CloseReason::Escape | CloseReason::OutsidePress(_) | CloseReason::Swipe
        )
    }
}

/// Where focus goes as a popup closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnTarget {
    /// Leave focus where it is.
    None,
    /// The trigger.
    Trigger,
    /// The trigger, unless the closing change already moved focus (a pick that focused a field).
    UnlessMoved,
    /// The trigger, then the host's own Tab from it in this direction.
    ContinueTab(Direction),
}

/// Where focus goes as a popup closes, and whether it shows its ring
/// ([`PopupPolicy::return_plan`]). The host carries it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnPlan {
    /// Where focus goes.
    pub target: ReturnTarget,
    /// Show the focus ring: a key closed the popup, and Tab closed it or the keyboard opened it,
    /// with a key ([`Opener::Keyboard`]) or by focusing the trigger ([`Opener::Focus`]).
    pub visible: bool,
}

/// Whether a popup is open, and what opened it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// It isn't showing, as every popup starts.
    Closed,
    /// It is showing.
    Open {
        /// What opened it. An open while it is open keeps the first opener.
        by: Opener,
    },
}

/// One stretch of one popup's life: one open, or the closed time between two opens. Every
/// transition starts the next one, so two sessions of a popup are equal only when nothing
/// opened or closed between them.
///
/// A session the window's [`Overlays`](crate::overlay::Overlays) hands out also names its
/// popup, so the sessions of two popups are never equal, however many times each has opened.
/// Two widgets that share one state (two menus over one [`Menu`](crate::Menu)) therefore
/// never read what the other left in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Session {
    popup: Option<PopupId>,
    turn: u64,
}

impl Session {
    pub(crate) fn for_popup(self, id: PopupId) -> Self {
        Session {
            popup: Some(id),
            ..self
        }
    }

    pub(crate) fn popup(self) -> Option<PopupId> {
        self.popup
    }
}

/// State a widget keeps for one [`Session`] of its popup: a cursor, a typeahead query. It reads
/// as absent in any other session. So a popup closed by something other than its widget (a
/// parent's cascade, a takeover, window blur) leaks nothing into the next open, and the widget
/// has no reset to forget.
#[derive(Clone, Debug, Default)]
pub struct Scoped<T> {
    session: Session,
    value: T,
}

impl<T> Scoped<T> {
    /// `value`, written in `session`.
    pub fn new(session: Session, value: T) -> Self {
        Scoped { session, value }
    }

    /// The value, if it was written in `session`.
    pub fn get(&self, session: Session) -> Option<&T> {
        (self.session == session).then_some(&self.value)
    }

    /// The value for `session`: the one written in it, else `fresh()`, which replaces whatever
    /// an earlier session left.
    pub fn get_or_insert_with(&mut self, session: Session, fresh: impl FnOnce() -> T) -> &mut T {
        if self.session != session {
            *self = Scoped::new(session, fresh());
        }
        &mut self.value
    }
}

/// What a popup is asked to do, for [`Popup::apply`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input {
    /// Open it. Ignored while it is open.
    Open(Opener),
    /// The widget or the app closes it, whenever the policy allows `reason`.
    Close(CloseReason),
    /// The user asks to dismiss it while the app may say no: with `dismissible` false a
    /// dismissal ([`CloseReason::is_dismissal`]) the policy allows comes back
    /// [`Change::Refused`] and the popup stays open. Read `dismissible` from the app's state at
    /// the moment of the attempt; nothing stores it. `Dismiss { dismissible: true, .. }` is
    /// `Close`.
    Dismiss {
        /// Why it would close. Only a dismissal can be refused; any other reason closes it as
        /// `Close` does.
        reason: CloseReason,
        /// Whether the app lets it close now.
        dismissible: bool,
    },
}

/// A transition [`Popup::apply`] made, for the host to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    /// It opened.
    Opened {
        /// What opened it.
        by: Opener,
        /// Where focus goes, by the policy and `by`.
        focus: InitialFocus,
        /// Show the focus ring: a key opened it ([`Opener::Keyboard`]).
        visible: bool,
    },
    /// It closed. [`PopupPolicy::return_plan`] says where focus goes.
    Closed {
        /// What had opened it.
        opened_by: Opener,
        /// Why it closed.
        reason: CloseReason,
    },
    /// The app refused a dismissal: still open. The host consumes the event that asked (an
    /// Escape in the popup's `on_key`, never in a modal's dismiss callback, which runs after
    /// the runtime already moved focus) and may tell the app.
    Refused {
        /// The dismissal the app refused.
        reason: CloseReason,
    },
}

impl PopupPolicy {
    /// The policy the library uses for `kind`.
    pub fn preset(kind: PopupKind) -> Self {
        let dialog = |outside_press| PopupPolicy::Modal {
            dismiss: ModalDismissPolicy {
                escape: Escape::Dismiss,
                outside_press,
                window_blur: false,
            },
            tab: ModalTab::Trap,
            focus_on_open: FocusOnOpen::Fixed(InitialFocus::Auto),
            focus_return: FocusReturn::Always,
        };
        let dismiss = |focus_out, window_blur| DismissPolicy {
            escape: Escape::Dismiss,
            outside_press: OutsidePress::DismissAndPassThrough,
            focus_out,
            window_blur,
        };
        let list = |focus_on_open| PopupPolicy::Modal {
            dismiss: ModalDismissPolicy {
                escape: Escape::Dismiss,
                outside_press: ModalOutsidePress::Dismiss,
                window_blur: true,
            },
            tab: ModalTab::Close,
            focus_on_open,
            focus_return: FocusReturn::ByReason,
        };
        let hint = PopupPolicy::NonModal {
            dismiss: dismiss(true, true),
            tab: NonModalTab::Native,
            focus_on_open: FocusOnOpen::Fixed(InitialFocus::Keep),
            focus_return: FocusReturn::Never,
        };
        match kind {
            PopupKind::Menu => list(FocusOnOpen::Menu),
            PopupKind::Select => list(FocusOnOpen::Select),
            PopupKind::Combobox | PopupKind::Tooltip => hint,
            PopupKind::HoverCard => PopupPolicy::NonModal {
                dismiss: dismiss(true, true),
                tab: NonModalTab::Flow,
                focus_on_open: FocusOnOpen::Fixed(InitialFocus::Keep),
                focus_return: FocusReturn::ByReason,
            },
            PopupKind::NavigationMenu => PopupPolicy::NonModal {
                dismiss: dismiss(true, false),
                tab: NonModalTab::Native,
                focus_on_open: FocusOnOpen::Fixed(InitialFocus::Keep),
                focus_return: FocusReturn::ByReason,
            },
            PopupKind::Popover => PopupPolicy::NonModal {
                dismiss: dismiss(true, false),
                tab: NonModalTab::Flow,
                focus_on_open: FocusOnOpen::Fixed(InitialFocus::First),
                focus_return: FocusReturn::ByReason,
            },
            PopupKind::Dialog => dialog(ModalOutsidePress::Dismiss),
            PopupKind::AlertDialog => dialog(ModalOutsidePress::Ignore),
        }
    }

    /// A popover that traps focus and makes the page inert: Rune's `modal`. Escape and an
    /// outside press close it; focus opens on the host's own order and returns by reason.
    pub fn modal_popover() -> Self {
        PopupPolicy::Modal {
            dismiss: ModalDismissPolicy {
                escape: Escape::Dismiss,
                outside_press: ModalOutsidePress::Dismiss,
                window_blur: false,
            },
            tab: ModalTab::Trap,
            focus_on_open: FocusOnOpen::Fixed(InitialFocus::Auto),
            focus_return: FocusReturn::ByReason,
        }
    }

    /// Whether the window's `poll` watches focus for this popup: a non-modal popup that closes
    /// when focus leaves it.
    pub fn watches_focus(self) -> bool {
        matches!(
            self,
            PopupPolicy::NonModal {
                dismiss: DismissPolicy {
                    focus_out: true,
                    ..
                },
                ..
            }
        )
    }

    /// Whether it is a [`PopupPolicy::Modal`].
    pub fn is_modal(self) -> bool {
        matches!(self, PopupPolicy::Modal { .. })
    }

    /// Whether the window losing focus closes the popup.
    pub fn window_blur(self) -> bool {
        match self {
            PopupPolicy::Modal { dismiss, .. } => dismiss.window_blur,
            PopupPolicy::NonModal { dismiss, .. } => dismiss.window_blur,
        }
    }

    /// What Tab does while the popup is open.
    pub fn tab_mode(self) -> TabMode {
        match self {
            PopupPolicy::Modal { tab, .. } => match tab {
                ModalTab::Close => TabMode::Close,
                ModalTab::Trap => TabMode::Trap,
            },
            PopupPolicy::NonModal { tab, .. } => match tab {
                NonModalTab::Close => TabMode::Close,
                NonModalTab::Flow => TabMode::Flow,
                NonModalTab::Native => TabMode::Native,
            },
        }
    }

    /// What a press outside the open popup does. A modal that dismisses on one stops the press.
    pub fn outside_press(self) -> OutsidePress {
        match self {
            PopupPolicy::Modal { dismiss, .. } => match dismiss.outside_press {
                ModalOutsidePress::Ignore => OutsidePress::Ignore,
                ModalOutsidePress::Dismiss => OutsidePress::DismissAndConsume,
            },
            PopupPolicy::NonModal { dismiss, .. } => dismiss.outside_press,
        }
    }

    /// Where focus goes as `by` opens the popup, by its [`FocusOnOpen`].
    pub fn initial_focus(self, by: Opener) -> InitialFocus {
        let (PopupPolicy::Modal { focus_on_open, .. }
        | PopupPolicy::NonModal { focus_on_open, .. }) = self;
        match (focus_on_open, by) {
            (FocusOnOpen::Fixed(focus), _) => focus,
            (FocusOnOpen::Menu, Opener::Press) => InitialFocus::Surface,
            (FocusOnOpen::Menu, Opener::Keyboard(OpeningKey::Up)) => InitialFocus::Last,
            (FocusOnOpen::Menu, _) => InitialFocus::First,
            (FocusOnOpen::Select, Opener::Keyboard(OpeningKey::Home)) => InitialFocus::First,
            (FocusOnOpen::Select, Opener::Keyboard(OpeningKey::End)) => InitialFocus::Last,
            (FocusOnOpen::Select, _) => InitialFocus::SelectedOrFirst,
        }
    }

    /// Where focus goes, and with what ring, as a popup opened by `opened_by` closes for
    /// `reason`, by a key when `closed_by_key`. Focus going back to the trigger after a key
    /// closed it shows its ring when the keyboard opened the popup: a key's open
    /// ([`Opener::Keyboard`]) or keyboard focus on its trigger ([`Opener::Focus`]), for every
    /// kind of popup.
    ///
    /// Tab always restores the trigger and continues from it, whatever `focus_return` says.
    /// For the other reasons `Never` and `Always` are flat, and `ByReason` returns to the trigger after Escape, a
    /// trigger press or an outside press that reached nothing focusable; yields to focus the
    /// closing change moved after a selection or a programmatic close; and leaves focus alone
    /// when it already went elsewhere (focus out, window blur, a press on something focusable)
    /// or the trigger can't take it (disabled).
    pub fn return_plan(
        self,
        opened_by: Opener,
        reason: CloseReason,
        closed_by_key: bool,
    ) -> ReturnPlan {
        let (PopupPolicy::Modal { focus_return, .. } | PopupPolicy::NonModal { focus_return, .. }) =
            self;
        let target = match (reason, focus_return) {
            (CloseReason::Tab(direction), _) => ReturnTarget::ContinueTab(direction),
            (_, FocusReturn::Never) => ReturnTarget::None,
            (_, FocusReturn::Always) => ReturnTarget::Trigger,
            (
                CloseReason::Escape
                | CloseReason::Swipe
                | CloseReason::TriggerPress
                | CloseReason::OutsidePress(OutsideTarget::Blocked | OutsideTarget::NonFocusable),
                FocusReturn::ByReason,
            ) => ReturnTarget::Trigger,
            (CloseReason::Selection | CloseReason::Programmatic, FocusReturn::ByReason) => {
                ReturnTarget::UnlessMoved
            }
            (
                CloseReason::OutsidePress(OutsideTarget::Focusable)
                | CloseReason::FocusOut
                | CloseReason::WindowBlur
                | CloseReason::HoverLeave
                | CloseReason::Takeover
                | CloseReason::ParentClose
                | CloseReason::TriggerGone
                | CloseReason::Disabled,
                FocusReturn::ByReason,
            ) => ReturnTarget::None,
        };
        let ring = match target {
            ReturnTarget::None => false,
            ReturnTarget::ContinueTab(_) => true,
            ReturnTarget::Trigger | ReturnTarget::UnlessMoved => {
                matches!(opened_by, Opener::Keyboard(_) | Opener::Focus)
            }
        };
        ReturnPlan {
            target,
            visible: closed_by_key && ring,
        }
    }

    pub(crate) fn escapes_from_beneath(self) -> bool {
        self.escape() == Escape::Dismiss
    }

    /// An Escape heard beneath it goes to the next popup: only one from inside dismisses it, and
    /// it is no modal, which shields what is under it.
    pub(crate) fn passes_escape_from_beneath(self) -> bool {
        !self.is_modal() && self.escape() == Escape::DismissFromInside
    }

    fn escape(self) -> Escape {
        let (PopupPolicy::Modal {
            dismiss: ModalDismissPolicy { escape, .. },
            ..
        }
        | PopupPolicy::NonModal {
            dismiss: DismissPolicy { escape, .. },
            ..
        }) = self;
        escape
    }

    fn allows(self, reason: CloseReason) -> bool {
        match reason {
            CloseReason::Escape => self.escape() != Escape::Ignore,
            CloseReason::Tab(_) => matches!(self.tab_mode(), TabMode::Close | TabMode::Flow),
            CloseReason::OutsidePress(_) => self.outside_press() != OutsidePress::Ignore,
            CloseReason::FocusOut => match self {
                PopupPolicy::Modal { .. } => false,
                PopupPolicy::NonModal { dismiss, .. } => dismiss.focus_out,
            },
            CloseReason::WindowBlur => self.window_blur(),
            CloseReason::HoverLeave => !self.is_modal(),
            CloseReason::Selection
            | CloseReason::TriggerPress
            | CloseReason::Takeover
            | CloseReason::ParentClose
            | CloseReason::TriggerGone
            | CloseReason::Programmatic
            | CloseReason::Swipe
            | CloseReason::Disabled => true,
        }
    }
}

/// One popup: its policy, its [`Phase`] and its [`Session`]. [`Popup::apply`] drives it.
#[derive(Clone, Debug)]
pub struct Popup {
    policy: PopupPolicy,
    phase: Phase,
    session: Session,
}

impl Popup {
    /// A closed popup under `policy`. A window's popups come from
    /// [`Overlays::popup`](crate::overlay::Overlays::popup) instead.
    pub fn new(policy: PopupPolicy) -> Self {
        Popup {
            policy,
            phase: Phase::Closed,
            session: Session::default(),
        }
    }

    pub(crate) fn closed_in(policy: PopupPolicy, session: Session) -> Self {
        Popup {
            policy,
            phase: Phase::Closed,
            session,
        }
    }

    pub(crate) fn opened_in(policy: PopupPolicy, by: Opener, session: Session) -> Self {
        Popup {
            policy,
            phase: Phase::Open { by },
            session,
        }
    }

    /// The policy it runs under.
    pub fn policy(&self) -> PopupPolicy {
        self.policy
    }

    /// Whether it is open, and what opened it.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether it is open.
    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open { .. })
    }

    /// The session it is in now. Every transition starts a new one.
    pub fn session(&self) -> Session {
        self.session
    }

    /// One transition, or `None` when `input` changes nothing: the host then moves no focus.
    pub fn apply(&mut self, input: Input) -> Option<Change> {
        match (self.phase, input) {
            (Phase::Closed, Input::Open(by)) => {
                self.enter(Phase::Open { by });
                Some(Change::Opened {
                    by,
                    focus: self.policy.initial_focus(by),
                    visible: matches!(by, Opener::Keyboard(_)),
                })
            }
            (Phase::Open { by }, Input::Close(reason)) if self.policy.allows(reason) => {
                self.enter(Phase::Closed);
                Some(Change::Closed {
                    opened_by: by,
                    reason,
                })
            }
            (
                Phase::Open { .. },
                Input::Dismiss {
                    reason,
                    dismissible: false,
                },
            ) if reason.is_dismissal() && self.policy.allows(reason) => {
                Some(Change::Refused { reason })
            }
            (Phase::Open { .. }, Input::Dismiss { reason, .. }) => self.apply(Input::Close(reason)),
            _ => None,
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.session.turn += 1;
    }
}
