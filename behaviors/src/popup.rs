#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupKind {
    Menu,
    Select,
    Combobox,
    Popover,
    Dialog,
    Tooltip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escape {
    Ignore,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutsidePress {
    Ignore,
    /// Dismiss and stop the press, so layers beneath stay as they are.
    DismissAndConsume,
    /// Dismiss and let the press reach whatever is under it.
    DismissAndPassThrough,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
pub enum FocusOnOpen {
    /// Focus stays where it is (a combobox's input, a tooltip's trigger).
    Keep,
    First,
    Selected,
    /// The popup names the element.
    Explicit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusReturn {
    Never,
    /// Back to the trigger unless the user already moved focus elsewhere.
    IfFocusStillInside,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DismissPolicy {
    pub escape: Escape,
    pub outside_press: OutsidePress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPolicy {
    Modal {
        dismiss: DismissPolicy,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonModalTab {
    Close,
    Flow,
    Native,
}

impl PopupPolicy {
    pub fn preset(kind: PopupKind) -> Self {
        let dismiss = DismissPolicy {
            escape: Escape::Dismiss,
            outside_press: OutsidePress::DismissAndPassThrough,
        };
        let non_modal = |tab, focus_on_open, focus_return| PopupPolicy::NonModal {
            dismiss,
            tab,
            focus_on_open,
            focus_return,
        };
        match kind {
            PopupKind::Menu => non_modal(
                NonModalTab::Close,
                FocusOnOpen::First,
                FocusReturn::IfFocusStillInside,
            ),
            PopupKind::Select => non_modal(
                NonModalTab::Close,
                FocusOnOpen::Selected,
                FocusReturn::IfFocusStillInside,
            ),
            PopupKind::Combobox => {
                non_modal(NonModalTab::Native, FocusOnOpen::Keep, FocusReturn::Never)
            }
            PopupKind::Popover => non_modal(
                NonModalTab::Flow,
                FocusOnOpen::First,
                FocusReturn::IfFocusStillInside,
            ),
            PopupKind::Tooltip => {
                non_modal(NonModalTab::Native, FocusOnOpen::Keep, FocusReturn::Never)
            }
            PopupKind::Dialog => PopupPolicy::Modal {
                dismiss: DismissPolicy {
                    escape: Escape::Dismiss,
                    outside_press: OutsidePress::DismissAndConsume,
                },
                focus_on_open: FocusOnOpen::First,
                focus_return: FocusReturn::Always,
            },
        }
    }

    pub fn tab_mode(self) -> TabMode {
        match self {
            PopupPolicy::Modal { .. } => TabMode::Trap,
            PopupPolicy::NonModal { tab, .. } => match tab {
                NonModalTab::Close => TabMode::Close,
                NonModalTab::Flow => TabMode::Flow,
                NonModalTab::Native => TabMode::Native,
            },
        }
    }
}
