//! [`Popup::apply`] returns one [`Change`] per transition that happened, and `None` for an
//! open while open, a close while closed, or a dismissal the policy ignores. So a host can
//! send every event it sees and act only on what comes back.
//!
//! Every transition starts a new [`Session`], so state a widget keeps for one open (a cursor,
//! a typeahead query) can be stamped with it and read as stale once the popup has closed or
//! reopened, whoever closed it.

use crate::Direction;
use crate::overlay::PopupId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PopupKind {
    Menu,
    Select,
    Combobox,
    Popover,
    Dialog,
    /// A dialog that asks for a decision: an outside press never closes it, and it opens on the
    /// least destructive action, which the caller names.
    AlertDialog,
    Tooltip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Escape {
    Ignore,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutsidePress {
    Ignore,
    /// Dismiss and stop the press, so layers beneath stay as they are.
    DismissAndConsume,
    /// Dismiss and let the press reach whatever is under it.
    DismissAndPassThrough,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModalOutsidePress {
    Ignore,
    Dismiss,
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModalTab {
    Close,
    Trap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NonModalTab {
    Close,
    Flow,
    Native,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpeningKey {
    Enter,
    Space,
    Down,
    Up,
    Home,
    End,
    AltDown,
    /// The Menu key or Shift+F10 on a context menu's area.
    ContextMenu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Opener {
    /// The user changed a combobox's text: typing, a paste, an input method's commit, an
    /// assistive technology's set value.
    Input,
    Keyboard(OpeningKey),
    Press,
    /// The pointer rested on the trigger (a tooltip's open delay ran out, or the group was warm).
    Hover,
    /// The trigger took keyboard focus (a tooltip).
    Focus,
    Programmatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InitialFocus {
    /// Focus stays where it is (a combobox's input, a tooltip's trigger).
    Keep,
    /// The popup itself, with no item highlighted.
    Surface,
    First,
    Last,
    SelectedOrFirst,
    /// The host's own order: the element the caller marked (`autofocus`, an alert dialog's
    /// least destructive action), else the first Tab stop, else the popup itself.
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FocusOnOpen {
    /// A press focuses the popup itself, Up the last item, anything else the first.
    Menu,
    /// Home the first option, End the last, anything else the value's option.
    Select,
    Fixed(InitialFocus),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FocusReturn {
    Never,
    Always,
    /// By why it closed: see [`PopupPolicy::return_plan`].
    ByReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DismissPolicy {
    pub escape: Escape,
    pub outside_press: OutsidePress,
    pub focus_out: bool,
    pub window_blur: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModalDismissPolicy {
    pub escape: Escape,
    pub outside_press: ModalOutsidePress,
    pub window_blur: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPolicy {
    Modal {
        dismiss: ModalDismissPolicy,
        tab: ModalTab,
        focus_on_open: FocusOnOpen,
        focus_return: FocusReturn,
    },
    NonModal {
        dismiss: DismissPolicy,
        tab: NonModalTab,
        focus_on_open: FocusOnOpen,
        focus_return: FocusReturn,
    },
}

/// What an outside press landed on. A renderer that blocks the press reports `Blocked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutsideTarget {
    Blocked,
    Focusable,
    NonFocusable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseReason {
    Escape,
    Tab(Direction),
    OutsidePress(OutsideTarget),
    Selection,
    TriggerPress,
    FocusOut,
    WindowBlur,
    /// The pointer left both the trigger and the popup (a hover-opened tooltip).
    HoverLeave,
    /// Another popup took its place: a tooltip opening while this one shows, a modal opening
    /// beside this one.
    Takeover,
    /// Its parent popup closed; children close first, so their focus returns inside the parent.
    ParentClose,
    /// The view stopped building its trigger, and with it the popup: it closes and no focus
    /// moves.
    TriggerGone,
    Programmatic,
    Disabled,
}

impl CloseReason {
    /// A user's attempt to dismiss, which the app may refuse ([`Input::Dismiss`]): Escape and an
    /// outside press. Every other reason is the widget's or the app's own close.
    pub fn is_dismissal(self) -> bool {
        matches!(self, CloseReason::Escape | CloseReason::OutsidePress(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnTarget {
    /// Leave focus where it is.
    None,
    Trigger,
    /// The trigger, unless the closing change already moved focus (a pick that focused a field).
    UnlessMoved,
    /// The trigger, then the host's own Tab from it in this direction.
    ContinueTab(Direction),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnPlan {
    pub target: ReturnTarget,
    /// Show the focus ring: a key closed the popup, and Tab closed it or the keyboard opened it.
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Closed,
    Open { by: Opener },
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input {
    Open(Opener),
    /// The widget or the app closes it, whenever the policy allows `reason`.
    Close(CloseReason),
    /// The user asks to dismiss it while the app may say no: with `dismissible` false a
    /// dismissal ([`CloseReason::is_dismissal`]) the policy allows comes back
    /// [`Change::Refused`] and the popup stays open. Read `dismissible` from the app's state at
    /// the moment of the attempt; nothing stores it. `Dismiss { dismissible: true, .. }` is
    /// `Close`.
    Dismiss {
        reason: CloseReason,
        dismissible: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    Opened {
        by: Opener,
        focus: InitialFocus,
        /// Show the focus ring: the keyboard opened it.
        visible: bool,
    },
    Closed {
        opened_by: Opener,
        reason: CloseReason,
    },
    /// The app refused a dismissal: still open. The host consumes the event that asked (an
    /// Escape in the popup's `on_key`, never in a modal's dismiss callback, which runs after
    /// the runtime already moved focus) and may tell the app.
    Refused { reason: CloseReason },
}

impl PopupPolicy {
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

    pub fn is_modal(self) -> bool {
        matches!(self, PopupPolicy::Modal { .. })
    }

    pub fn window_blur(self) -> bool {
        match self {
            PopupPolicy::Modal { dismiss, .. } => dismiss.window_blur,
            PopupPolicy::NonModal { dismiss, .. } => dismiss.window_blur,
        }
    }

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

    pub fn outside_press(self) -> OutsidePress {
        match self {
            PopupPolicy::Modal { dismiss, .. } => match dismiss.outside_press {
                ModalOutsidePress::Ignore => OutsidePress::Ignore,
                ModalOutsidePress::Dismiss => OutsidePress::DismissAndConsume,
            },
            PopupPolicy::NonModal { dismiss, .. } => dismiss.outside_press,
        }
    }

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
    /// `reason`, by a key when `closed_by_key`.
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
                matches!(opened_by, Opener::Keyboard(_))
            }
        };
        ReturnPlan {
            target,
            visible: closed_by_key && ring,
        }
    }

    fn allows(self, reason: CloseReason) -> bool {
        match reason {
            CloseReason::Escape => {
                let (PopupPolicy::Modal {
                    dismiss: ModalDismissPolicy { escape, .. },
                    ..
                }
                | PopupPolicy::NonModal {
                    dismiss: DismissPolicy { escape, .. },
                    ..
                }) = self;
                escape == Escape::Dismiss
            }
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
            | CloseReason::Disabled => true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Popup {
    policy: PopupPolicy,
    phase: Phase,
    session: Session,
}

impl Popup {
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

    pub fn policy(&self) -> PopupPolicy {
        self.policy
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open { .. })
    }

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
