use ui_behaviors::Direction;
use ui_behaviors::hover_card::{CardTrigger, HoverCardPolicy};
use ui_behaviors::overlay::{
    Closed, Edge, Escaped, FocusAt, FocusMove, HeardTab, Landing, Overlay, Overlays, Part, Polled,
    PopupId, Site, Within,
};
use ui_behaviors::popup::{
    CloseReason, InitialFocus, Input, Opener, OutsideTarget, Phase, PopupKind, PopupPolicy,
    ReturnPlan, ReturnTarget, TabMode,
};
use ui_behaviors::tooltip::TipPart;

const PAGE: Within = Within::PAGE;
const NO_MOVE: ReturnPlan = ReturnPlan {
    target: ReturnTarget::None,
    visible: false,
};
const DELAY: f64 = 0.6;
const CLOSE_DELAY: f64 = 0.3;
const PROFILE: CardTrigger = CardTrigger {
    card: "profile",
    policy: HoverCardPolicy {
        delay: DELAY,
        close_delay: CLOSE_DELAY,
    },
};
const TEAM: CardTrigger = CardTrigger {
    card: "team",
    ..PROFILE
};

fn window() -> Overlays {
    let mut overlays = Overlays::new();
    let site = Site {
        within: PAGE,
        tooltip: false,
    };
    let sites = [("ada", site), ("grace", site), ("payments", site)];
    let _ = overlays.set_sites(sites, 0.0);
    let triggers = [("ada", PROFILE), ("grace", PROFILE), ("payments", TEAM)];
    assert!(!overlays.set_card_triggers(triggers, 0.0));
    overlays
}

fn card_of(trigger: &str) -> CardTrigger {
    match trigger {
        "payments" => TEAM,
        _ => PROFILE,
    }
}

fn hover(overlays: &mut Overlays, trigger: &'static str, part: TipPart, inside: bool, now: f64) {
    let card = card_of(trigger);
    let _ = overlays.card_hover(trigger, card, PAGE, part, inside, now);
}

fn enter(overlays: &mut Overlays, trigger: &'static str, now: f64) -> bool {
    let card = card_of(trigger);
    overlays.card_hover(trigger, card, PAGE, TipPart::Trigger, true, now)
}

fn leave(overlays: &mut Overlays, trigger: &'static str, now: f64) {
    hover(overlays, trigger, TipPart::Trigger, false, now);
}

fn el(key: &str) -> FocusAt<'_> {
    FocusAt::Element {
        key,
        part: Part::Other,
    }
}

fn in_card<'a>(trigger: &'a str, key: &'a str) -> FocusAt<'a> {
    FocusAt::Element {
        key,
        part: Part::Content(trigger),
    }
}

fn poll_unfocused(overlays: &mut Overlays, now: f64) -> Polled {
    overlays.poll(now, FocusAt::Nothing, false)
}

fn edge(trigger: &str, edge: Edge) -> FocusAt<'_> {
    FocusAt::Element {
        key: "edge",
        part: Part::Edge(trigger, edge),
    }
}

fn end_edge(trigger: &str) -> FocusAt<'_> {
    FocusAt::Element {
        key: "end",
        part: Part::Edge(trigger, Edge::End),
    }
}

const TAB_ON_FROM_ADA: [FocusMove; 2] = [
    FocusMove::Trigger {
        id: PopupId("ada"),
        ring: true,
    },
    FocusMove::Tab,
];

fn opened_by_focus(trigger: &'static str) -> Overlays {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el(trigger), true);
    let _ = overlays.poll(1.0 + DELAY, el(trigger), true);
    assert_eq!(overlays.hover_card("profile"), Some(trigger));
    overlays
}

fn close_from_its_widget(overlays: &mut Overlays, trigger: &'static str, reason: CloseReason) {
    let policy = PopupPolicy::preset(PopupKind::HoverCard);
    let mut popup = overlays.popup(PopupId(trigger), policy);
    popup.apply(Input::Close(reason));
    let _ = overlays.commit(PopupId(trigger), PAGE, popup, 2.1);
}

fn closed(trigger: &'static str, opened_by: Opener, reason: CloseReason) -> Closed {
    Closed {
        overlay: Overlay::Popup(PopupId(trigger)),
        opened_by,
        reason,
        plan: NO_MOVE,
    }
}

fn shown_by_hover(trigger: &'static str) -> Overlays {
    let mut overlays = window();
    let _ = enter(&mut overlays, trigger, 1.0);
    let polled = poll_unfocused(&mut overlays, 1.0 + DELAY);
    assert!(polled.changed);
    assert_eq!(overlays.hover_card(card_of(trigger).card), Some(trigger));
    overlays
}

fn opened_by(overlays: &Overlays, trigger: &'static str) -> Option<Opener> {
    let policy = PopupPolicy::preset(PopupKind::HoverCard);
    match overlays.popup(PopupId(trigger), policy).phase() {
        Phase::Open { by } => Some(by),
        Phase::Closed => None,
    }
}

#[test]
fn the_preset_is_vercels_hover_card_behavior() {
    let policy = PopupPolicy::preset(PopupKind::HoverCard);
    assert!(!policy.is_modal());
    assert_eq!(
        policy.tab_mode(),
        TabMode::Flow,
        "Tab flows from the link into it"
    );
    assert!(policy.watches_focus(), "focus leaving closes it");
    assert!(
        policy.window_blur(),
        "a passing preview, so leaving the window closes it"
    );
    assert_eq!(
        policy.initial_focus(Opener::Hover),
        InitialFocus::Keep,
        "hover content takes no focus"
    );
    assert_eq!(policy.initial_focus(Opener::Focus), InitialFocus::Keep);
    let escape = policy.return_plan(Opener::Focus, CloseReason::Escape, true);
    assert_eq!(
        escape.target,
        ReturnTarget::Trigger,
        "Escape returns focus to the link"
    );
    for reason in [
        CloseReason::FocusOut,
        CloseReason::WindowBlur,
        CloseReason::HoverLeave,
    ] {
        let plan = policy.return_plan(Opener::Hover, reason, false);
        assert_eq!(plan.target, ReturnTarget::None, "{reason:?}");
    }
}

#[test]
fn hover_opens_the_card_after_its_delay_and_not_before() {
    let mut overlays = window();
    assert!(!enter(&mut overlays, "ada", 1.0));
    assert_eq!(overlays.next_wake(), Some(1.0 + DELAY));

    let early = poll_unfocused(&mut overlays, 1.0 + DELAY - 0.01);
    assert_eq!((early.changed, early.closed), (false, vec![]));
    assert_eq!(overlays.hover_card("profile"), None);

    let due = poll_unfocused(&mut overlays, 1.0 + DELAY);
    assert!(due.changed);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert!(overlays.is_open(PopupId("ada")));
    assert_eq!(opened_by(&overlays, "ada"), Some(Opener::Hover));
    assert_eq!(
        due.moves,
        vec![],
        "opening on hover leaves focus where it was"
    );
}

#[test]
fn leaving_the_trigger_before_the_delay_opens_nothing() {
    let mut overlays = window();
    let _ = enter(&mut overlays, "ada", 1.0);
    leave(&mut overlays, "ada", 1.3);
    assert_eq!(overlays.next_wake(), None);
    let _ = poll_unfocused(&mut overlays, 3.0);
    assert_eq!(overlays.hover_card("profile"), None);
}

#[test]
fn leaving_trigger_and_card_closes_after_the_close_delay_exactly() {
    let cases = [
        ("within the close delay", 2.0 + CLOSE_DELAY - 0.001, true),
        ("the close delay ran out", 2.0 + CLOSE_DELAY, false),
    ];
    for (name, at, open) in cases {
        let mut overlays = shown_by_hover("ada");
        leave(&mut overlays, "ada", 2.0);
        assert_eq!(overlays.next_wake(), Some(2.0 + CLOSE_DELAY), "{name}");
        let polled = poll_unfocused(&mut overlays, at);
        assert_eq!(overlays.is_open(PopupId("ada")), open, "{name}");
        let expected = match open {
            true => vec![],
            false => vec![closed("ada", Opener::Hover, CloseReason::HoverLeave)],
        };
        assert_eq!(polled.closed, expected, "{name}");
    }
}

#[test]
fn the_pointer_crossing_to_the_card_within_the_close_delay_keeps_it() {
    let mut overlays = shown_by_hover("ada");
    leave(&mut overlays, "ada", 2.0);
    hover(
        &mut overlays,
        "ada",
        TipPart::Content,
        true,
        2.0 + CLOSE_DELAY / 2.0,
    );
    assert_eq!(overlays.next_wake(), None);
    let _ = poll_unfocused(&mut overlays, 9.0);
    assert!(overlays.is_open(PopupId("ada")));

    hover(&mut overlays, "ada", TipPart::Content, false, 10.0);
    let _ = enter(&mut overlays, "ada", 10.1);
    let _ = poll_unfocused(&mut overlays, 10.0 + CLOSE_DELAY);
    assert!(overlays.is_open(PopupId("ada")), "back on the trigger");
}

#[test]
fn keyboard_focus_opens_the_card_after_the_delay_and_a_press_opens_nothing() {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el("before"), true);
    let tab = overlays.poll(2.0, el("ada"), true);
    assert!(!tab.changed);
    assert_eq!(overlays.next_wake(), Some(2.0 + DELAY));
    let _ = overlays.poll(2.0 + DELAY - 0.01, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), None);
    let due = overlays.poll(2.0 + DELAY, el("ada"), true);
    assert!(due.changed);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(opened_by(&overlays, "ada"), Some(Opener::Focus));

    let mut pressed = window();
    let _ = pressed.poll(1.0, el("before"), true);
    let _ = pressed.poll(2.0, el("ada"), false);
    assert_eq!(pressed.next_wake(), None, "focus a press gave the link");
    let _ = pressed.poll(5.0, el("ada"), false);
    assert_eq!(pressed.hover_card("profile"), None);
}

#[test]
fn keyboard_focus_leaving_before_the_delay_opens_nothing_later() {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el("before"), true);
    let _ = overlays.poll(2.0, el("ada"), true);
    let _ = overlays.poll(2.1, el("after"), true);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(2.0 + DELAY, el("after"), true);
    assert_eq!(overlays.hover_card("profile"), None);
}

#[test]
fn keyboard_focus_on_a_link_the_pointer_opened_keeps_the_card_when_the_pointer_leaves() {
    let mut overlays = window();
    let _ = overlays.poll(0.5, el("before"), true);
    let _ = enter(&mut overlays, "ada", 1.0);
    let _ = overlays.poll(1.0 + DELAY, el("before"), true);
    assert_eq!(opened_by(&overlays, "ada"), Some(Opener::Hover));
    let tab = overlays.poll(2.1, el("ada"), true);
    assert_eq!(tab.closed, vec![]);
    assert_eq!(opened_by(&overlays, "ada"), Some(Opener::Focus));
    leave(&mut overlays, "ada", 2.2);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(4.0, el("ada"), true);
    assert!(overlays.is_open(PopupId("ada")));
}

#[test]
fn a_card_the_keyboard_opened_ignores_the_pointer() {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el("ada"), true);
    let _ = overlays.poll(1.0 + DELAY, el("ada"), true);
    let _ = enter(&mut overlays, "ada", 2.0);
    leave(&mut overlays, "ada", 2.1);
    hover(&mut overlays, "ada", TipPart::Content, true, 2.2);
    hover(&mut overlays, "ada", TipPart::Content, false, 2.3);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(5.0, el("ada"), true);
    assert!(overlays.is_open(PopupId("ada")));
}

#[test]
fn focus_moving_outside_closes_the_card() {
    let mut overlays = shown_by_hover("ada");
    let _ = overlays.poll(2.0, el("ada"), true);
    let into = overlays.poll(2.1, in_card("ada", "ada/profile-link"), true);
    assert_eq!(into.closed, vec![]);
    let out = overlays.poll(2.3, el("after"), true);
    assert_eq!(
        out.closed,
        vec![closed("ada", Opener::Focus, CloseReason::FocusOut)]
    );

    let mut emptied = shown_by_hover("ada");
    let _ = emptied.poll(2.0, in_card("ada", "ada/profile-link"), false);
    let blurred = emptied.poll(2.1, FocusAt::Nothing, false);
    assert_eq!(
        blurred.closed,
        vec![closed("ada", Opener::Hover, CloseReason::FocusOut)],
        "focus that was inside going to nothing, as a popover's"
    );

    let mut hovered = shown_by_hover("ada");
    let elsewhere = hovered.poll(2.0, el("elsewhere"), false);
    assert_eq!(
        elsewhere.closed,
        vec![closed("ada", Opener::Hover, CloseReason::FocusOut)],
        "focus moving anywhere outside closes a card the pointer opened too"
    );
}

#[test]
fn focus_in_the_card_when_the_close_delay_runs_out_keeps_it() {
    let mut overlays = shown_by_hover("ada");
    let link = in_card("ada", "ada/profile-link");
    let _ = overlays.poll(2.0, link, false);
    leave(&mut overlays, "ada", 2.1);
    let ran_out = overlays.poll(2.1 + CLOSE_DELAY, link, false);
    assert_eq!(ran_out.closed, vec![]);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(9.0, link, false);
    assert!(overlays.is_open(PopupId("ada")));

    let mut on_trigger = shown_by_hover("ada");
    let _ = on_trigger.poll(2.0, el("ada"), false);
    leave(&mut on_trigger, "ada", 2.1);
    let ran_out = on_trigger.poll(2.1 + CLOSE_DELAY, el("ada"), false);
    assert_eq!(
        ran_out.closed,
        vec![closed("ada", Opener::Hover, CloseReason::HoverLeave)],
        "focus on the trigger is not focus in the card"
    );
}

#[test]
fn the_pointer_on_another_trigger_of_an_open_card_moves_it_there_at_once() {
    let mut overlays = shown_by_hover("ada");
    leave(&mut overlays, "ada", 2.0);
    assert!(enter(&mut overlays, "grace", 2.05), "the card moved");
    assert_eq!(overlays.hover_card("profile"), Some("grace"));
    assert!(!overlays.is_open(PopupId("ada")));
    assert_eq!(opened_by(&overlays, "grace"), Some(Opener::Hover));
    assert_eq!(overlays.next_wake(), None, "the pointer holds it on grace");
    let polled = poll_unfocused(&mut overlays, 5.0);
    assert_eq!((polled.closed, polled.changed), (vec![], false));
    assert_eq!(overlays.opened().count(), 1);

    leave(&mut overlays, "grace", 6.0);
    let polled = poll_unfocused(&mut overlays, 6.0 + CLOSE_DELAY);
    assert_eq!(
        polled.closed,
        vec![closed("grace", Opener::Hover, CloseReason::HoverLeave)]
    );
}

#[test]
fn keyboard_focus_on_another_trigger_of_an_open_card_moves_it_there_at_once() {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el("ada"), true);
    let _ = overlays.poll(1.0 + DELAY, el("ada"), true);
    let tab = overlays.poll(2.0, el("grace"), true);
    assert_eq!(tab.closed, vec![], "it moves instead of closing");
    assert!(tab.changed);
    assert_eq!(overlays.hover_card("profile"), Some("grace"));
    assert_eq!(opened_by(&overlays, "grace"), Some(Opener::Focus));
    assert_eq!(overlays.next_wake(), None, "no delay to wait out");
}

#[test]
fn moving_the_card_closes_the_popups_open_inside_it() {
    let mut overlays = shown_by_hover("ada");
    let menu = PopupPolicy::preset(PopupKind::Popover);
    let mut popup = overlays.popup(PopupId("more"), menu);
    popup.apply(Input::Open(Opener::Press));
    let _ = overlays.commit(PopupId("more"), Within::popup(PopupId("ada")), popup, 2.0);
    assert_eq!(overlays.opened().count(), 2);
    let _ = enter(&mut overlays, "grace", 2.5);
    let open: Vec<_> = overlays
        .opened()
        .map(|(id, within)| (id.0, within))
        .collect();
    assert_eq!(open, vec![("grace", PAGE)]);
}

#[test]
fn a_card_the_pointer_opens_closes_another_card_the_pointer_opened() {
    let mut overlays = shown_by_hover("ada");
    leave(&mut overlays, "ada", 2.0);
    let _ = enter(&mut overlays, "payments", 2.1);
    let polled = poll_unfocused(&mut overlays, 2.1 + DELAY);
    assert_eq!(
        polled.closed,
        vec![closed("ada", Opener::Hover, CloseReason::Takeover)]
    );
    assert_eq!(overlays.hover_card("team"), Some("payments"));
}

#[test]
fn a_card_the_pointer_opens_keeps_a_card_the_keyboard_opened_or_one_it_sits_in() {
    let mut overlays = window();
    let _ = overlays.poll(1.0, el("ada"), true);
    let _ = overlays.poll(1.0 + DELAY, el("ada"), true);
    let _ = enter(&mut overlays, "payments", 2.0);
    let polled = overlays.poll(2.0 + DELAY, el("ada"), true);
    assert_eq!(polled.closed, vec![]);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(overlays.hover_card("team"), Some("payments"));

    let mut nested = shown_by_hover("ada");
    let inside = Site {
        within: Within::popup(PopupId("ada")),
        tooltip: false,
    };
    let page = Site {
        within: PAGE,
        tooltip: false,
    };
    let _ = nested.set_sites([("ada", page), ("grace", page), ("payments", inside)], 2.0);
    let triggers = [("ada", PROFILE), ("grace", PROFILE), ("payments", TEAM)];
    let _ = nested.set_card_triggers(triggers, 2.0);
    let team = nested.card_hover("payments", TEAM, inside.within, TipPart::Trigger, true, 2.1);
    assert!(!team);
    let polled = poll_unfocused(&mut nested, 2.1 + DELAY);
    assert_eq!(
        polled.closed,
        vec![],
        "its trigger sits in the profile card"
    );
    let open: Vec<_> = nested.opened().map(|(id, within)| (id.0, within)).collect();
    assert_eq!(open, vec![("ada", PAGE), ("payments", inside.within)]);
}

#[test]
fn escape_closes_the_card_and_from_inside_it_is_the_cards_own() {
    let mut overlays = shown_by_hover("ada");
    let page = overlays.escape(PAGE, 2.0);
    assert_eq!(
        page,
        Escaped::Closed(vec![closed("ada", Opener::Hover, CloseReason::Escape)]),
        "focus stays where it is"
    );

    let mut overlays = shown_by_hover("ada");
    let inside = overlays.escape(Within::popup(PopupId("ada")), 2.0);
    assert_eq!(inside, Escaped::Own, "the card's widget closes it");
}

#[test]
fn a_press_outside_closes_the_card_and_a_press_on_its_trigger_does_not() {
    let mut overlays = shown_by_hover("ada");
    let on_trigger = Landing {
        popup: PopupId("ada"),
        within: PAGE,
    };
    overlays.press_seen(PopupId("ada"), Some(on_trigger), 2.0);
    let polled = overlays.poll(2.0, el("ada"), false);
    assert_eq!(polled.closed, vec![]);

    overlays.press_seen(PopupId("ada"), None, 3.0);
    let polled = overlays.poll(3.0, el("ada"), false);
    let reason = CloseReason::OutsidePress(OutsideTarget::NonFocusable);
    let plan = ReturnPlan {
        target: ReturnTarget::Trigger,
        visible: false,
    };
    let expected = Closed {
        plan,
        ..closed("ada", Opener::Hover, reason)
    };
    assert_eq!(polled.closed, vec![expected]);
}

#[test]
fn the_window_losing_focus_closes_the_card() {
    let mut overlays = shown_by_hover("ada");
    let blurred = overlays.window_blur(2.0);
    assert_eq!(
        blurred,
        vec![closed("ada", Opener::Hover, CloseReason::WindowBlur)]
    );
}

#[test]
fn a_trigger_built_without_its_card_or_not_built_closes_the_card() {
    let mut overlays = shown_by_hover("ada");
    let changed = overlays.set_card_triggers([("grace", PROFILE), ("payments", TEAM)], 2.0);
    assert!(changed);
    assert_eq!(overlays.hover_card("profile"), None);

    let mut overlays = shown_by_hover("ada");
    let site = Site {
        within: PAGE,
        tooltip: false,
    };
    let (_, changed) = overlays.set_sites([("grace", site), ("payments", site)], 2.0);
    assert!(changed);
    assert_eq!(overlays.hover_card("profile"), None);
}

#[test]
fn tab_from_the_trigger_of_a_card_with_no_stops_goes_on_from_the_trigger_and_closes_it_there() {
    let mut overlays = shown_by_hover("ada");
    let _ = overlays.poll(2.0, el("ada"), true);
    overlays.entering(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, edge("ada", Edge::Start), true);
    let polled = overlays.poll(2.2, end_edge("ada"), true);
    assert_eq!(polled.closed, []);
    assert_eq!(polled.moves, TAB_ON_FROM_ADA);
    let _ = overlays.poll(2.25, el("ada"), true);
    let landed = overlays.poll(2.3, el("after"), true);
    let focus_out = closed("ada", Opener::Focus, CloseReason::FocusOut);
    assert_eq!(landed.closed, vec![focus_out]);
}

#[test]
fn a_card_the_app_opens_moves_to_its_trigger_and_ignores_the_pointer() {
    let mut overlays = window();
    assert!(overlays.open_card("ada", 1.0));
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(opened_by(&overlays, "ada"), Some(Opener::Programmatic));
    let _ = enter(&mut overlays, "ada", 1.1);
    leave(&mut overlays, "ada", 1.2);
    assert_eq!(overlays.next_wake(), None);

    assert!(overlays.open_card("grace", 2.0));
    assert_eq!(overlays.hover_card("profile"), Some("grace"));
    assert!(!overlays.open_card("nobody", 2.0));
    assert!(!overlays.is_open(PopupId("nobody")));
}

#[test]
fn a_hover_delay_that_runs_out_after_keyboard_focus_opened_the_card_moves_nothing() {
    let mut overlays = window();
    let _ = overlays.poll(0.0, el("ada"), true);
    let _ = enter(&mut overlays, "grace", 0.3);
    let _ = overlays.poll(DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(
        overlays.next_wake(),
        None,
        "the card opening ended the wait"
    );
    let _ = overlays.poll(0.3 + DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
}

#[test]
fn escape_on_a_card_whose_trigger_the_pointer_rests_on_keeps_it_closed() {
    let mut overlays = window();
    let _ = overlays.poll(0.0, el("ada"), true);
    let _ = enter(&mut overlays, "ada", 0.3);
    let _ = overlays.poll(DELAY, el("ada"), true);
    let escaped = overlays.escape(PAGE, DELAY + 0.02);
    let closed_by_escape = closed("ada", Opener::Focus, CloseReason::Escape);
    assert_eq!(escaped, Escaped::Closed(vec![closed_by_escape]));
    let _ = overlays.poll(0.3 + DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), None);
}

#[test]
fn a_card_the_pointer_closed_stays_closed_when_an_older_focus_delay_runs_out() {
    let mut overlays = window();
    let _ = enter(&mut overlays, "grace", 0.0);
    let _ = overlays.poll(0.4, el("ada"), true);
    let _ = overlays.poll(DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), Some("grace"));
    leave(&mut overlays, "grace", DELAY + 0.01);
    let polled = overlays.poll(DELAY + 0.01 + CLOSE_DELAY, el("ada"), true);
    let pointer_left = closed("grace", Opener::Hover, CloseReason::HoverLeave);
    assert_eq!(polled.closed, vec![pointer_left]);
    assert_eq!(overlays.next_wake(), None, "the close ended the wait");
    let _ = overlays.poll(0.4 + DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), None);
}

#[test]
fn focus_escape_sends_back_to_the_trigger_opens_nothing_until_it_leaves_and_comes_back() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/profile"), true);
    let escape = overlays.escape(Within::popup(PopupId("ada")), 2.1);
    assert_eq!(escape, Escaped::Own, "the card's widget closes it");
    close_from_its_widget(&mut overlays, "ada", CloseReason::Escape);
    let _ = overlays.poll(2.2, el("ada"), true);
    assert_eq!(overlays.next_wake(), None, "focus came back from the card");
    let _ = overlays.poll(2.2 + DELAY * 2.0, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), None);

    let _ = overlays.poll(4.0, el("after"), true);
    let _ = overlays.poll(4.1, el("ada"), true);
    let _ = overlays.poll(4.1 + DELAY, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
}

#[test]
fn tab_out_of_the_card_onto_another_of_its_triggers_moves_it_there_with_no_close() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let out = overlays.poll(2.1, end_edge("ada"), true);
    assert_eq!(out.closed, [], "the card waits for the Tab on to land");
    assert_eq!(out.moves, TAB_ON_FROM_ADA);

    let on_trigger = overlays.poll(2.15, el("ada"), true);
    assert_eq!(on_trigger.closed, []);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(
        overlays.heard_tab(Some(PopupId("ada"))),
        HeardTab::PassOn,
        "the Tab is on its way"
    );

    let landed = overlays.poll(2.2, el("grace"), true);
    assert_eq!(landed.closed, []);
    assert!(landed.changed);
    assert!(landed.card_moved);
    assert_eq!(overlays.hover_card("profile"), Some("grace"));
    assert_eq!(opened_by(&overlays, "grace"), Some(Opener::Focus));
    assert_eq!(overlays.heard_tab(Some(PopupId("grace"))), HeardTab::Own);
    assert_eq!(overlays.next_wake(), None, "no delay to wait out");
}

#[test]
fn the_ask_to_tab_on_lasts_until_the_next_poll_or_a_tab() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    assert!(!overlays.tab_asked());
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, end_edge("ada"), true);
    assert!(overlays.tab_asked(), "the poll that saw the end edge asked");
    let _ = overlays.poll(2.15, el("ada"), true);
    assert!(!overlays.tab_asked(), "the next poll has asked nothing");

    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, end_edge("ada"), true);
    let _ = overlays.heard_tab(Some(PopupId("ada")));
    assert!(!overlays.tab_asked(), "a handler heard the Tab");
}

#[test]
fn tab_out_of_the_card_onto_anything_else_closes_it_where_focus_lands() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, end_edge("ada"), true);
    let _ = overlays.poll(2.15, el("ada"), true);
    let landed = overlays.poll(2.2, el("after"), true);
    let focus_out = closed("ada", Opener::Focus, CloseReason::FocusOut);
    assert_eq!(landed.closed, vec![focus_out], "no focus moves");
    assert!(landed.moves.is_empty());
    let _ = overlays.poll(4.0, el("grace"), true);
    assert_eq!(overlays.hover_card("profile"), None, "a later Tab waits");
}

#[test]
fn a_tab_on_from_the_trigger_that_wraps_into_the_card_closes_it_and_goes_on() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, end_edge("ada"), true);
    let _ = overlays.poll(2.15, el("ada"), true);
    let wrapped = overlays.poll(2.2, edge("ada", Edge::Start), true);
    let plan = ReturnPlan {
        target: ReturnTarget::ContinueTab(Direction::Forward),
        visible: true,
    };
    let tabbed = Closed {
        plan,
        ..closed("ada", Opener::Focus, CloseReason::Tab(Direction::Forward))
    };
    assert_eq!(wrapped.closed, vec![tabbed]);
}

#[test]
fn a_tab_on_that_leaves_focus_on_the_trigger_lets_the_next_tab_into_the_card() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let _ = overlays.poll(2.1, end_edge("ada"), true);
    let _ = overlays.poll(2.15, el("ada"), true);
    let stayed = overlays.poll(2.2, el("ada"), true);
    assert_eq!(stayed.closed, []);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(
        overlays.heard_tab(Some(PopupId("ada"))),
        HeardTab::Own,
        "the ask lapsed at the second poll after it"
    );
}

#[test]
fn shift_tab_wrapping_from_the_trigger_onto_the_end_edge_closes_the_card_and_goes_on_back() {
    let mut overlays = opened_by_focus("ada");
    let wrapped = overlays.poll(2.0, edge("ada", Edge::End), true);
    let plan = ReturnPlan {
        target: ReturnTarget::ContinueTab(Direction::Backward),
        visible: true,
    };
    let back = Closed {
        plan,
        ..closed("ada", Opener::Focus, CloseReason::Tab(Direction::Backward))
    };
    assert_eq!(wrapped.closed, vec![back]);
}

#[test]
fn a_trigger_built_for_another_card_closes_the_card_and_drops_its_wait() {
    let renamed = [("ada", TEAM), ("grace", PROFILE), ("payments", TEAM)];
    let mut overlays = shown_by_hover("ada");
    assert!(overlays.set_card_triggers(renamed, 2.0));
    assert!(!overlays.is_open(PopupId("ada")));
    assert_eq!(overlays.hover_card("profile"), None);

    let mut overlays = window();
    let _ = enter(&mut overlays, "ada", 1.0);
    let _ = overlays.set_card_triggers(renamed, 1.2);
    assert_eq!(overlays.next_wake(), None);
    let _ = poll_unfocused(&mut overlays, 1.0 + DELAY);
    let shown = (overlays.hover_card("profile"), overlays.hover_card("team"));
    assert_eq!(shown, (None, None));

    let mut overlays = window();
    let stranger = overlays.card_hover("stranger", PROFILE, PAGE, TipPart::Trigger, true, 1.0);
    assert!(!stranger);
    assert_eq!(
        overlays.next_wake(),
        None,
        "a trigger the table doesn't list"
    );
}

#[test]
fn a_press_outside_that_takes_focus_closes_the_card_as_an_outside_press() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, el("ada"), true);
    overlays.press_seen(PopupId("ada"), None, 3.0);
    let polled = overlays.poll(3.0, el("outside"), false);
    let reason = CloseReason::OutsidePress(OutsideTarget::Focusable);
    assert_eq!(polled.closed, vec![closed("ada", Opener::Focus, reason)]);
}

#[test]
fn a_wait_for_keyboard_focus_outlives_the_pointers_open_and_ends_with_the_apps_move() {
    let mut overlays = window();
    let _ = enter(&mut overlays, "ada", 0.0);
    let _ = overlays.poll(0.2, el("grace"), true);
    let _ = overlays.poll(DELAY + 0.01, el("grace"), true);
    assert_eq!(overlays.hover_card("profile"), Some("ada"));
    assert_eq!(
        overlays.next_wake(),
        Some(0.2 + DELAY),
        "focus still waits on grace"
    );
    let _ = overlays.poll(0.2 + DELAY, el("grace"), true);
    assert_eq!(
        overlays.hover_card("profile"),
        Some("grace"),
        "as vercel's does"
    );

    let mut overlays = window();
    let site = Site {
        within: PAGE,
        tooltip: false,
    };
    let _ = overlays.set_sites([("ada", site), ("grace", site), ("lin", site)], 0.0);
    let triggers = [("ada", PROFILE), ("grace", PROFILE), ("lin", PROFILE)];
    let _ = overlays.set_card_triggers(triggers, 0.0);
    let _ = overlays.poll(0.0, el("ada"), true);
    assert!(overlays.open_card("grace", 0.1));
    assert!(overlays.open_card("lin", 0.2));
    assert_eq!(overlays.next_wake(), None, "the app's move ended the wait");
    let _ = overlays.poll(DELAY + 0.01, el("ada"), true);
    assert_eq!(overlays.hover_card("profile"), Some("lin"));
}

#[test]
fn a_moved_card_keeps_focus_still_in_the_content_of_the_trigger_it_left() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    assert!(overlays.open_card("grace", 2.05));
    let stale = overlays.poll(2.1, in_card("ada", "ada/posts"), true);
    assert_eq!(
        stale.closed,
        [],
        "the view hasn't built grace's content yet"
    );
    assert_eq!(overlays.hover_card("profile"), Some("grace"));

    let rebuilt = FocusAt::Element {
        key: "grace-popup",
        part: Part::Surface("grace"),
    };
    let _ = overlays.poll(2.2, rebuilt, true);
    let back = overlays.poll(2.3, in_card("ada", "ada/posts"), true);
    let focus_out = closed("grace", Opener::Focus, CloseReason::FocusOut);
    assert_eq!(
        back.closed,
        vec![focus_out],
        "ada's content is no longer the card's"
    );
}

#[test]
fn with_the_hosts_answers_a_control_keyed_like_the_cards_content_is_the_pages() {
    let mut overlays = opened_by_focus("ada");
    let in_ada = |id: PopupId| id == PopupId("ada");
    let _ = overlays.poll_within(2.0, in_card("ada", "ada/profile"), true, in_ada);
    let page_control = in_card("ada", "ada/page");
    let out = overlays.poll_within(2.1, page_control, true, |_| false);
    assert_eq!(
        out.closed,
        vec![closed("ada", Opener::Focus, CloseReason::FocusOut)],
        "the host says focus left the card's surface"
    );
}

#[test]
fn a_card_moved_twice_before_the_view_ran_keeps_focus_in_the_content_it_still_shows() {
    let mut overlays = Overlays::new();
    let site = Site {
        within: PAGE,
        tooltip: false,
    };
    let _ = overlays.set_sites([("ada", site), ("grace", site), ("lin", site)], 0.0);
    let triggers = [("ada", PROFILE), ("grace", PROFILE), ("lin", PROFILE)];
    let _ = overlays.set_card_triggers(triggers, 0.0);
    let _ = overlays.poll(1.0, el("ada"), true);
    let _ = overlays.poll(1.0 + DELAY, el("ada"), true);
    let in_ada = |id: PopupId| id == PopupId("ada");
    let _ = overlays.poll_within(2.0, edge("ada", Edge::Start), true, in_ada);
    assert!(overlays.open_card("grace", 2.05));
    assert!(overlays.open_card("lin", 2.1));

    let stale = overlays.poll_within(2.2, in_card("ada", "ada/profile"), true, in_ada);
    assert_eq!(
        stale.closed,
        [],
        "focus moved on inside ada's content, which still shows"
    );
    assert_eq!(overlays.hover_card("profile"), Some("lin"));

    let in_lin = |id: PopupId| id == PopupId("lin");
    let built = overlays.poll_within(2.3, in_card("lin", "lin/profile"), true, in_lin);
    assert_eq!(built.closed, []);
    let gone = overlays.poll_within(2.4, in_card("ada", "ada/profile"), true, |_| false);
    assert_eq!(
        gone.closed,
        vec![closed("lin", Opener::Focus, CloseReason::FocusOut)],
        "ada's content is gone"
    );
}

#[test]
fn focus_the_apps_close_sends_back_after_a_move_the_view_missed_opens_nothing() {
    let mut overlays = opened_by_focus("ada");
    let in_ada = |id: PopupId| id == PopupId("ada");
    let _ = overlays.poll_within(2.0, edge("ada", Edge::Start), true, in_ada);
    assert!(overlays.open_card("grace", 2.05));
    close_from_its_widget(&mut overlays, "grace", CloseReason::Programmatic);
    let stale = overlays.poll_within(2.2, in_card("ada", "ada/profile"), true, in_ada);
    assert_eq!(stale.closed, []);
    let back = overlays.poll(2.3, el("grace"), true);
    assert_eq!(back.wake, None, "no delay runs");
    let _ = overlays.poll(2.3 + DELAY, el("grace"), true);
    assert_eq!(overlays.hover_card("profile"), None);

    let _ = overlays.poll(3.0, el("after"), true);
    let _ = overlays.poll(3.1, el("grace"), true);
    let _ = overlays.poll(3.1 + DELAY, el("grace"), true);
    assert_eq!(
        overlays.hover_card("profile"),
        Some("grace"),
        "focus that left and came back opens it"
    );
}

/// Focus in ada's card reached its end edge at 2.1, and the poll asked the host to Tab on from
/// ada.
fn tab_on_from_ada() -> Overlays {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/posts"), true);
    overlays.heard_tab_inside(PopupId("ada"), 2.1);
    let out = overlays.poll(2.1, end_edge("ada"), true);
    assert_eq!(out.moves, TAB_ON_FROM_ADA);
    overlays
}

#[test]
fn a_close_escape_or_press_before_the_tab_on_arrives_drops_it() {
    let ada = Some(PopupId("ada"));

    let mut overlays = tab_on_from_ada();
    assert!(matches!(overlays.escape(PAGE, 2.12), Escaped::Closed(_)));
    let _ = overlays.poll(2.15, el("ada"), true);
    assert_eq!(overlays.heard_tab(ada), HeardTab::Drop, "Escape");
    assert_eq!(overlays.heard_tab(ada), HeardTab::Own, "only that Tab");

    let mut overlays = tab_on_from_ada();
    overlays.press_seen(PopupId("ada"), None, 2.12);
    let _ = overlays.poll(2.15, el("ada"), false);
    assert_eq!(overlays.heard_tab(ada), HeardTab::Drop, "a press");

    let mut overlays = tab_on_from_ada();
    close_from_its_widget(&mut overlays, "ada", CloseReason::Programmatic);
    let _ = overlays.poll(2.15, el("ada"), true);
    assert_eq!(overlays.heard_tab(ada), HeardTab::Drop, "the app's close");

    let mut overlays = tab_on_from_ada();
    let _ = overlays.poll(2.15, el("away"), true);
    assert_eq!(overlays.heard_tab(None), HeardTab::Drop, "off the trigger");
}

#[test]
fn a_move_to_another_trigger_before_the_tab_on_arrives_drops_it() {
    let ada = Some(PopupId("ada"));

    let mut overlays = tab_on_from_ada();
    let _ = overlays.poll(2.15, el("ada"), true);
    assert!(overlays.open_card("grace", 2.16));
    let policy = PopupPolicy::preset(PopupKind::HoverCard);
    let mut popup = overlays.popup(PopupId("grace"), policy);
    popup.apply(Input::Close(CloseReason::Programmatic));
    let _ = overlays.commit(PopupId("grace"), PAGE, popup, 2.17);
    assert_eq!(overlays.hover_card("profile"), None);
    assert_eq!(
        overlays.heard_tab(ada),
        HeardTab::Drop,
        "the card closed at grace"
    );

    let mut overlays = tab_on_from_ada();
    let moved = overlays.poll(2.15, el("grace"), true);
    assert!(moved.card_moved);
    assert_eq!(
        overlays.heard_tab(ada),
        HeardTab::Drop,
        "focus came back to ada before the Tab"
    );

    let mut overlays = tab_on_from_ada();
    let _ = overlays.poll(2.15, el("ada"), true);
    assert!(enter(&mut overlays, "grace", 2.16));
    assert_eq!(
        overlays.heard_tab(ada),
        HeardTab::Drop,
        "the pointer moved it"
    );
}

#[test]
fn the_tab_on_drops_at_another_trigger_of_the_card_and_only_that_tab() {
    let mut overlays = tab_on_from_ada();
    let grace = Some(PopupId("grace"));
    assert_eq!(overlays.heard_tab(grace), HeardTab::Drop);
    assert_eq!(
        overlays.heard_tab(None),
        HeardTab::Own,
        "the next Tab is the user's"
    );
}

#[test]
fn focus_the_app_rested_elsewhere_before_a_close_opens_the_card_when_tab_brings_it_back() {
    type Close = fn(&mut Overlays);
    let app_close: Close = |overlays| {
        close_from_its_widget(overlays, "ada", CloseReason::Programmatic);
    };
    let link_lost_its_card: Close = |overlays| {
        let off = [("grace", PROFILE), ("payments", TEAM)];
        assert!(overlays.set_card_triggers(off, 2.1));
        let on = [("ada", PROFILE), ("grace", PROFILE), ("payments", TEAM)];
        let _ = overlays.set_card_triggers(on, 2.15);
    };
    let in_profile = in_card("ada", "ada/profile");
    let cases = [
        (in_profile, app_close, el("before")),
        (in_profile, link_lost_its_card, el("before")),
        (FocusAt::Unkeyed, app_close, FocusAt::Nothing),
        (FocusAt::Unkeyed, link_lost_its_card, FocusAt::Nothing),
    ];
    for (inside, close, rest) in cases {
        let mut overlays = opened_by_focus("ada");
        let in_ada = |id: PopupId| id == PopupId("ada");
        let held = overlays.poll_within(2.0, inside, true, in_ada);
        assert_eq!(held.closed, [], "focus at {inside:?} is in the card");
        close(&mut overlays);
        for now in [2.2, 2.25] {
            let _ = overlays.poll_within(now, rest, true, |_| false);
        }
        let back = overlays.poll_within(2.3, el("ada"), true, |_| false);
        assert_eq!(
            back.wake,
            Some(2.3 + DELAY),
            "the open delay runs after {rest:?}"
        );
        let _ = overlays.poll_within(2.3 + DELAY, el("ada"), true, |_| false);
        assert_eq!(
            overlays.hover_card("profile"),
            Some("ada"),
            "after {rest:?}"
        );
    }
}

#[test]
fn without_the_hosts_answers_a_moved_card_holds_focus_that_stays_put_through_later_polls() {
    let mut overlays = opened_by_focus("ada");
    let _ = overlays.poll(2.0, in_card("ada", "ada/profile"), true);
    assert!(overlays.open_card("grace", 2.1));
    for now in [2.2, 2.3, 2.4] {
        let polled = overlays.poll(now, in_card("ada", "ada/profile"), true);
        assert_eq!(
            polled.closed,
            [],
            "the view hasn't built grace's content yet"
        );
    }
    assert_eq!(overlays.hover_card("profile"), Some("grace"));

    let moved_on = overlays.poll(2.5, in_card("ada", "ada/posts"), true);
    assert_eq!(
        moved_on.closed,
        vec![closed("grace", Opener::Focus, CloseReason::FocusOut)],
        "focus moved on from where the poll before the move found it"
    );
}

#[test]
fn without_the_hosts_answers_a_press_outside_that_took_focus_returns_none() {
    let mut overlays = window();
    let _ = enter(&mut overlays, "ada", 0.0);
    let _ = poll_unfocused(&mut overlays, DELAY + 0.01);
    leave(&mut overlays, "ada", 0.62);
    hover(&mut overlays, "ada", TipPart::Content, true, 0.62);
    let _ = overlays.poll(0.63, in_card("ada", "ada/action"), true);
    overlays.press_seen(PopupId("ada"), None, 0.64);
    let polled = overlays.poll(0.64, el("outside"), false);
    let reason = CloseReason::OutsidePress(OutsideTarget::Focusable);
    assert_eq!(
        polled.closed,
        vec![closed("ada", Opener::Hover, reason)],
        "the pointer last seen over the card is no sign that the press landed there"
    );
}
