use ui_behaviors::Direction;
use ui_behaviors::popup::{
    Change, CloseReason, DismissPolicy, Escape, FocusOnOpen, FocusReturn, InitialFocus, Input,
    ModalDismissPolicy, ModalOutsidePress, ModalTab, NonModalTab, Opener, OpeningKey, OutsidePress,
    OutsideTarget, Phase, Popup, PopupKind, PopupPolicy, ReturnPlan, ReturnTarget, Session,
    TabMode,
};

const KEYS: [OpeningKey; 7] = [
    OpeningKey::Enter,
    OpeningKey::Space,
    OpeningKey::Down,
    OpeningKey::Up,
    OpeningKey::Home,
    OpeningKey::End,
    OpeningKey::AltDown,
];
const ENTER: Opener = Opener::Keyboard(OpeningKey::Enter);
const UP: Opener = Opener::Keyboard(OpeningKey::Up);
const FORWARD: CloseReason = CloseReason::Tab(Direction::Forward);
const BACKWARD: CloseReason = CloseReason::Tab(Direction::Backward);
const BLOCKED: CloseReason = CloseReason::OutsidePress(OutsideTarget::Blocked);

fn plan(target: ReturnTarget, visible: bool) -> ReturnPlan {
    ReturnPlan { target, visible }
}

#[test]
fn presets_take_vercel_tab_modes() {
    let cases = [
        (PopupKind::Menu, TabMode::Close),
        (PopupKind::Select, TabMode::Close),
        (PopupKind::Combobox, TabMode::Native),
        (PopupKind::Popover, TabMode::Flow),
        (PopupKind::Dialog, TabMode::Trap),
        (PopupKind::AlertDialog, TabMode::Trap),
        (PopupKind::Tooltip, TabMode::Native),
    ];
    for (kind, tab) in cases {
        assert_eq!(PopupPolicy::preset(kind).tab_mode(), tab, "{kind:?}");
    }
    assert_eq!(PopupPolicy::modal_popover().tab_mode(), TabMode::Trap);
}

#[test]
fn presets_block_or_pass_the_outside_press() {
    let cases = [
        (PopupKind::Menu, true, OutsidePress::DismissAndConsume),
        (PopupKind::Select, true, OutsidePress::DismissAndConsume),
        (PopupKind::Dialog, true, OutsidePress::DismissAndConsume),
        (PopupKind::AlertDialog, true, OutsidePress::Ignore),
        (
            PopupKind::Combobox,
            false,
            OutsidePress::DismissAndPassThrough,
        ),
        (
            PopupKind::Popover,
            false,
            OutsidePress::DismissAndPassThrough,
        ),
        (
            PopupKind::Tooltip,
            false,
            OutsidePress::DismissAndPassThrough,
        ),
    ];
    for (kind, modal, outside) in cases {
        let policy = PopupPolicy::preset(kind);
        assert_eq!(policy.is_modal(), modal, "{kind:?}");
        assert_eq!(policy.outside_press(), outside, "{kind:?}");
    }
    let popover = PopupPolicy::modal_popover();
    assert!(popover.is_modal());
    assert_eq!(popover.outside_press(), OutsidePress::DismissAndConsume);
}

#[test]
fn initial_focus_depends_on_what_opened_the_popup() {
    let menu = |by| match by {
        Opener::Press => InitialFocus::Surface,
        Opener::Keyboard(OpeningKey::Up) => InitialFocus::Last,
        _ => InitialFocus::First,
    };
    let select = |by| match by {
        Opener::Keyboard(OpeningKey::Home) => InitialFocus::First,
        Opener::Keyboard(OpeningKey::End) => InitialFocus::Last,
        _ => InitialFocus::SelectedOrFirst,
    };
    let fixed = |focus| move |_| focus;
    let cases: [(PopupKind, &dyn Fn(Opener) -> InitialFocus); 7] = [
        (PopupKind::Menu, &menu),
        (PopupKind::Select, &select),
        (PopupKind::Combobox, &fixed(InitialFocus::Keep)),
        (PopupKind::Tooltip, &fixed(InitialFocus::Keep)),
        (PopupKind::Popover, &fixed(InitialFocus::First)),
        (PopupKind::Dialog, &fixed(InitialFocus::Auto)),
        (PopupKind::AlertDialog, &fixed(InitialFocus::Auto)),
    ];
    let openers = KEYS
        .map(Opener::Keyboard)
        .into_iter()
        .chain([Opener::Press, Opener::Programmatic]);
    for by in openers {
        for (kind, want) in cases {
            assert_eq!(
                PopupPolicy::preset(kind).initial_focus(by),
                want(by),
                "{kind:?} opened by {by:?}"
            );
        }
    }
}

#[test]
fn the_return_plan_depends_on_why_and_how_it_closed() {
    use CloseReason::*;
    use ReturnTarget::{ContinueTab, None, Trigger, UnlessMoved};
    const KEY: bool = true;
    const NO_KEY: bool = false;
    let press = Opener::Press;
    let outside = |target| OutsidePress(target);
    let cases = [
        (PopupKind::Menu, ENTER, Escape, KEY, plan(Trigger, true)),
        (PopupKind::Menu, press, Escape, KEY, plan(Trigger, false)),
        (
            PopupKind::Menu,
            Opener::Programmatic,
            Escape,
            KEY,
            plan(Trigger, false),
        ),
        (
            PopupKind::Select,
            UP,
            TriggerPress,
            NO_KEY,
            plan(Trigger, false),
        ),
        (PopupKind::Select, UP, BLOCKED, NO_KEY, plan(Trigger, false)),
        (
            PopupKind::Popover,
            ENTER,
            outside(OutsideTarget::NonFocusable),
            NO_KEY,
            plan(Trigger, false),
        ),
        (
            PopupKind::Popover,
            ENTER,
            outside(OutsideTarget::Focusable),
            NO_KEY,
            plan(None, false),
        ),
        (
            PopupKind::Menu,
            ENTER,
            Selection,
            KEY,
            plan(UnlessMoved, true),
        ),
        (
            PopupKind::Menu,
            ENTER,
            Selection,
            NO_KEY,
            plan(UnlessMoved, false),
        ),
        (
            PopupKind::Menu,
            press,
            Selection,
            KEY,
            plan(UnlessMoved, false),
        ),
        (
            PopupKind::Select,
            ENTER,
            Programmatic,
            KEY,
            plan(UnlessMoved, true),
        ),
        (
            PopupKind::Select,
            ENTER,
            Programmatic,
            NO_KEY,
            plan(UnlessMoved, false),
        ),
        (
            PopupKind::Popover,
            ENTER,
            FocusOut,
            NO_KEY,
            plan(None, false),
        ),
        (
            PopupKind::Menu,
            ENTER,
            WindowBlur,
            NO_KEY,
            plan(None, false),
        ),
        (PopupKind::Select, ENTER, Disabled, KEY, plan(None, false)),
        (
            PopupKind::Menu,
            press,
            FORWARD,
            KEY,
            plan(ContinueTab(Direction::Forward), true),
        ),
        (
            PopupKind::Select,
            ENTER,
            BACKWARD,
            KEY,
            plan(ContinueTab(Direction::Backward), true),
        ),
        (
            PopupKind::Select,
            ENTER,
            FORWARD,
            NO_KEY,
            plan(ContinueTab(Direction::Forward), false),
        ),
        (PopupKind::Combobox, ENTER, Escape, KEY, plan(None, false)),
        (
            PopupKind::Tooltip,
            ENTER,
            Programmatic,
            KEY,
            plan(None, false),
        ),
        (
            PopupKind::Dialog,
            ENTER,
            Selection,
            KEY,
            plan(Trigger, true),
        ),
        (
            PopupKind::Dialog,
            press,
            Programmatic,
            KEY,
            plan(Trigger, false),
        ),
    ];
    for (kind, by, reason, closed_by_key, want) in cases {
        assert_eq!(
            PopupPolicy::preset(kind).return_plan(by, reason, closed_by_key),
            want,
            "{kind:?} opened by {by:?}, closed by {reason:?}, by a key: {closed_by_key}"
        );
    }
}

#[test]
fn open_and_close_are_idempotent() {
    let mut popup = Popup::new(PopupPolicy::preset(PopupKind::Menu));
    assert_eq!(popup.phase(), Phase::Closed);
    assert_eq!(popup.apply(Input::Close(CloseReason::Escape)), None);

    let opened = Change::Opened {
        by: Opener::Press,
        focus: InitialFocus::Surface,
        visible: false,
    };
    assert_eq!(popup.apply(Input::Open(Opener::Press)), Some(opened));
    assert_eq!(
        popup.apply(Input::Open(UP)),
        None,
        "a second open changes nothing"
    );
    assert_eq!(
        popup.phase(),
        Phase::Open { by: Opener::Press },
        "and keeps the first opener"
    );

    let closed = Change::Closed {
        opened_by: Opener::Press,
        reason: CloseReason::Escape,
    };
    assert_eq!(popup.apply(Input::Close(CloseReason::Escape)), Some(closed));
    assert_eq!(popup.apply(Input::Close(CloseReason::Escape)), None);
    assert!(!popup.is_open());

    let reopened = Change::Opened {
        by: UP,
        focus: InitialFocus::Last,
        visible: true,
    };
    assert_eq!(popup.apply(Input::Open(UP)), Some(reopened));
}

#[test]
fn a_dismissal_the_policy_refuses_changes_nothing() {
    let stubborn = PopupPolicy::NonModal {
        dismiss: DismissPolicy {
            escape: Escape::Ignore,
            outside_press: OutsidePress::Ignore,
            focus_out: false,
            window_blur: false,
        },
        tab: NonModalTab::Native,
        focus_on_open: FocusOnOpen::Fixed(InitialFocus::First),
        focus_return: FocusReturn::Always,
    };
    let trapped = PopupPolicy::Modal {
        dismiss: ModalDismissPolicy {
            escape: Escape::Ignore,
            outside_press: ModalOutsidePress::Ignore,
            window_blur: false,
        },
        tab: ModalTab::Trap,
        focus_on_open: FocusOnOpen::Fixed(InitialFocus::First),
        focus_return: FocusReturn::Always,
    };
    let refused = [
        (stubborn, CloseReason::Escape),
        (stubborn, BLOCKED),
        (stubborn, CloseReason::FocusOut),
        (stubborn, CloseReason::WindowBlur),
        (stubborn, FORWARD),
        (trapped, CloseReason::Escape),
        (trapped, BLOCKED),
        (trapped, BACKWARD),
        (PopupPolicy::preset(PopupKind::Menu), CloseReason::FocusOut),
        (PopupPolicy::preset(PopupKind::Dialog), FORWARD),
        (
            PopupPolicy::preset(PopupKind::Dialog),
            CloseReason::WindowBlur,
        ),
        (PopupPolicy::preset(PopupKind::AlertDialog), BLOCKED),
        (PopupPolicy::preset(PopupKind::Tooltip), FORWARD),
        (PopupPolicy::modal_popover(), FORWARD),
        (PopupPolicy::modal_popover(), CloseReason::HoverLeave),
        (
            PopupPolicy::preset(PopupKind::Dialog),
            CloseReason::HoverLeave,
        ),
    ];
    for (policy, reason) in refused {
        let mut popup = Popup::new(policy);
        assert!(popup.apply(Input::Open(ENTER)).is_some());
        assert_eq!(popup.apply(Input::Close(reason)), None, "{reason:?}");
        assert!(popup.is_open(), "{reason:?}");
    }
    let always = [
        CloseReason::Selection,
        CloseReason::TriggerPress,
        CloseReason::Programmatic,
        CloseReason::Disabled,
        CloseReason::Takeover,
        CloseReason::ParentClose,
    ];
    for reason in always {
        let mut popup = Popup::new(trapped);
        assert!(popup.apply(Input::Open(ENTER)).is_some());
        assert!(popup.apply(Input::Close(reason)).is_some(), "{reason:?}");
        assert!(!popup.is_open(), "{reason:?}");
    }
}

#[test]
fn a_flow_popover_closes_when_tab_leaves_it_and_a_hint_when_the_pointer_does() {
    let closes = [
        (PopupKind::Popover, FORWARD),
        (PopupKind::Popover, BACKWARD),
        (PopupKind::Popover, CloseReason::FocusOut),
        (PopupKind::Tooltip, CloseReason::HoverLeave),
        (PopupKind::Tooltip, CloseReason::WindowBlur),
        (PopupKind::Tooltip, CloseReason::Escape),
        (PopupKind::Combobox, CloseReason::HoverLeave),
    ];
    for (kind, reason) in closes {
        let mut popup = Popup::new(PopupPolicy::preset(kind));
        assert!(popup.apply(Input::Open(Opener::Hover)).is_some());
        let closed = Change::Closed {
            opened_by: Opener::Hover,
            reason,
        };
        assert_eq!(
            popup.apply(Input::Close(reason)),
            Some(closed),
            "{kind:?} {reason:?}"
        );
    }
}

#[test]
fn window_blur_and_the_focus_watch_follow_the_preset() {
    let cases = [
        (PopupKind::Menu, true, false),
        (PopupKind::Select, true, false),
        (PopupKind::Combobox, true, true),
        (PopupKind::Tooltip, true, true),
        (PopupKind::Popover, false, true),
        (PopupKind::Dialog, false, false),
        (PopupKind::AlertDialog, false, false),
    ];
    for (kind, blur, watches) in cases {
        let policy = PopupPolicy::preset(kind);
        assert_eq!(policy.window_blur(), blur, "{kind:?}");
        assert_eq!(policy.watches_focus(), watches, "{kind:?}");
    }
    assert!(!PopupPolicy::modal_popover().window_blur());
    assert!(!PopupPolicy::modal_popover().watches_focus());
}

#[test]
fn a_dialog_returns_focus_always_and_a_modal_popover_by_reason() {
    let moved_on = [
        CloseReason::HoverLeave,
        CloseReason::Takeover,
        CloseReason::ParentClose,
        CloseReason::FocusOut,
    ];
    for reason in moved_on {
        for kind in [PopupKind::Dialog, PopupKind::AlertDialog] {
            assert_eq!(
                PopupPolicy::preset(kind).return_plan(ENTER, reason, false),
                plan(ReturnTarget::Trigger, false),
                "{kind:?} {reason:?}"
            );
        }
        for policy in [
            PopupPolicy::modal_popover(),
            PopupPolicy::preset(PopupKind::Popover),
            PopupPolicy::preset(PopupKind::Select),
        ] {
            assert_eq!(
                policy.return_plan(ENTER, reason, true),
                plan(ReturnTarget::None, false),
                "{reason:?}"
            );
        }
    }
    assert_eq!(
        PopupPolicy::modal_popover().return_plan(ENTER, CloseReason::Escape, true),
        plan(ReturnTarget::Trigger, true)
    );
    assert_eq!(
        PopupPolicy::preset(PopupKind::Popover).return_plan(ENTER, FORWARD, true),
        plan(ReturnTarget::ContinueTab(Direction::Forward), true)
    );
}

#[test]
fn hover_and_focus_openers_show_no_ring() {
    for by in [Opener::Hover, Opener::Focus] {
        let mut popup = Popup::new(PopupPolicy::preset(PopupKind::Tooltip));
        let opened = Change::Opened {
            by,
            focus: InitialFocus::Keep,
            visible: false,
        };
        assert_eq!(popup.apply(Input::Open(by)), Some(opened));
    }
}

#[test]
fn a_refused_dismissal_stays_open_and_only_a_dismissal_can_be_refused() {
    let dialog = PopupPolicy::preset(PopupKind::Dialog);
    let alert = PopupPolicy::preset(PopupKind::AlertDialog);
    let closed = |reason| {
        Some(Change::Closed {
            opened_by: ENTER,
            reason,
        })
    };
    let refused = |reason| Some(Change::Refused { reason });
    let cases = [
        (
            dialog,
            CloseReason::Escape,
            false,
            refused(CloseReason::Escape),
            true,
        ),
        (dialog, BLOCKED, false, refused(BLOCKED), true),
        (
            dialog,
            CloseReason::Escape,
            true,
            closed(CloseReason::Escape),
            false,
        ),
        (dialog, BLOCKED, true, closed(BLOCKED), false),
        (alert, BLOCKED, false, None, true),
        (alert, BLOCKED, true, None, true),
        (
            alert,
            CloseReason::Escape,
            false,
            refused(CloseReason::Escape),
            true,
        ),
        (dialog, CloseReason::WindowBlur, false, None, true),
        (
            dialog,
            CloseReason::Programmatic,
            false,
            closed(CloseReason::Programmatic),
            false,
        ),
        (
            dialog,
            CloseReason::ParentClose,
            false,
            closed(CloseReason::ParentClose),
            false,
        ),
    ];
    for (policy, reason, dismissible, change, open) in cases {
        let mut popup = Popup::new(policy);
        assert!(popup.apply(Input::Open(ENTER)).is_some());
        let input = Input::Dismiss {
            reason,
            dismissible,
        };
        assert_eq!(popup.apply(input), change, "{reason:?} {dismissible}");
        assert_eq!(popup.is_open(), open, "{reason:?} {dismissible}");
    }
    let mut closed_popup = Popup::new(dialog);
    let dismiss = Input::Dismiss {
        reason: CloseReason::Escape,
        dismissible: false,
    };
    assert_eq!(closed_popup.apply(dismiss), None);
}

#[test]
fn only_escape_an_outside_press_and_a_swipe_are_dismissals() {
    let dismissals = [
        CloseReason::Escape,
        CloseReason::Swipe,
        BLOCKED,
        CloseReason::OutsidePress(OutsideTarget::Focusable),
        CloseReason::OutsidePress(OutsideTarget::NonFocusable),
    ];
    for reason in dismissals {
        assert!(reason.is_dismissal(), "{reason:?}");
    }
    let closes = [
        FORWARD,
        CloseReason::Selection,
        CloseReason::TriggerPress,
        CloseReason::FocusOut,
        CloseReason::WindowBlur,
        CloseReason::HoverLeave,
        CloseReason::Takeover,
        CloseReason::ParentClose,
        CloseReason::Programmatic,
        CloseReason::Disabled,
    ];
    for reason in closes {
        assert!(!reason.is_dismissal(), "{reason:?}");
    }
}

#[test]
fn every_transition_starts_a_new_session_and_nothing_else_does() {
    let mut popup = Popup::new(PopupPolicy::preset(PopupKind::Dialog));
    let closed: Session = popup.session();
    assert_eq!(popup.apply(Input::Close(CloseReason::Escape)), None);
    assert_eq!(popup.session(), closed, "a close while closed");

    assert!(popup.apply(Input::Open(ENTER)).is_some());
    let open = popup.session();
    assert_ne!(open, closed);
    assert_eq!(popup.apply(Input::Open(Opener::Press)), None);
    assert_eq!(popup.apply(Input::Close(FORWARD)), None);
    let refused = Input::Dismiss {
        reason: CloseReason::Escape,
        dismissible: false,
    };
    assert!(popup.apply(refused).is_some());
    assert_eq!(popup.session(), open, "no transition, same session");

    assert!(
        popup
            .apply(Input::Close(CloseReason::ParentClose))
            .is_some()
    );
    let closed_again = popup.session();
    assert!(closed_again != open && closed_again != closed);

    assert!(popup.apply(Input::Open(ENTER)).is_some());
    let reopened = popup.session();
    assert!(reopened != open && reopened != closed_again);
}

#[test]
fn a_popup_keyboard_focus_opened_gives_focus_back_with_the_ring_whatever_its_kind() {
    let kinds = [
        PopupKind::Menu,
        PopupKind::Select,
        PopupKind::Popover,
        PopupKind::Dialog,
        PopupKind::AlertDialog,
    ];
    for kind in kinds {
        let policy = PopupPolicy::preset(kind);
        let by_key = policy.return_plan(Opener::Focus, CloseReason::Escape, true);
        assert_eq!(by_key, plan(ReturnTarget::Trigger, true), "{kind:?}");
        let by_press = policy.return_plan(Opener::Focus, CloseReason::TriggerPress, false);
        assert_eq!(by_press, plan(ReturnTarget::Trigger, false), "{kind:?}");
    }
}
