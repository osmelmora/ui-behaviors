use ui_behaviors::overlay::{
    Cascaded, Closed, Escaped, FocusAt, Overlay, Overlays, Part, PopupId, Shown, Site, Within,
};
use ui_behaviors::popup::{
    CloseReason, Input, Opener, OpeningKey, PopupKind, PopupPolicy, ReturnPlan, ReturnTarget,
};
use ui_behaviors::tooltip::{TipPart, TooltipPolicy};

const PAGE: Within = Within::PAGE;
const ENTER: Opener = Opener::Keyboard(OpeningKey::Enter);

fn hover(overlays: &mut Overlays, trigger: &'static str, part: TipPart, inside: bool, now: f64) {
    let _ = overlays.tooltip_hover(trigger, PAGE, part, inside, now);
}

fn enter(overlays: &mut Overlays, trigger: &'static str, now: f64) -> Option<Shown> {
    overlays
        .tooltip_hover(trigger, PAGE, TipPart::Trigger, true, now)
        .0
}

fn leave(overlays: &mut Overlays, trigger: &'static str, now: f64) {
    hover(overlays, trigger, TipPart::Trigger, false, now);
}

fn tick(overlays: &mut Overlays, now: f64) -> Vec<Closed> {
    overlays.poll(now, el("elsewhere"), false).closed
}

fn el(key: &str) -> FocusAt<'_> {
    FocusAt::Element {
        key,
        part: Part::Other,
    }
}

fn cascaded(closed: Closed) -> Cascaded {
    Cascaded {
        overlay: closed.overlay,
        opened_by: closed.opened_by,
        reason: closed.reason,
    }
}

fn hidden(trigger: &'static str, opened_by: Opener, reason: CloseReason) -> Closed {
    Closed {
        overlay: Overlay::Tooltip(trigger),
        opened_by,
        reason,
        plan: ReturnPlan {
            target: ReturnTarget::None,
            visible: false,
        },
    }
}

fn shown_by_hover() -> Overlays {
    let mut overlays = with_triggers(PAGE);
    assert_eq!(enter(&mut overlays, "save", 1.0), None);
    assert_eq!(tick(&mut overlays, 1.6), []);
    assert_eq!(overlays.tooltip(), Some("save"));
    overlays
}

fn with_triggers(within: Within) -> Overlays {
    let mut overlays = Overlays::new();
    let site = Site {
        within,
        tooltip: true,
    };
    let _ = overlays.set_sites([("save", site), ("open", site)], 0.0);
    overlays
}

fn open_popup(
    overlays: &mut Overlays,
    id: &'static str,
    within: Within,
    kind: PopupKind,
) -> Vec<Cascaded> {
    let mut popup = overlays.popup(PopupId(id), PopupPolicy::preset(kind));
    popup.apply(Input::Open(ENTER));
    overlays.commit(PopupId(id), within, popup, 0.0)
}

#[test]
fn hover_opens_after_the_delay_and_not_before() {
    let mut overlays = with_triggers(PAGE);
    assert_eq!(enter(&mut overlays, "save", 1.0), None);
    assert_eq!(overlays.next_wake(), Some(1.6));

    let early = overlays.poll(1.55, el("elsewhere"), false);
    assert_eq!(
        (early.shown, early.wake, early.changed),
        (None, Some(1.6), false)
    );
    assert_eq!(overlays.tooltip(), None);

    let due = overlays.poll(1.6, el("elsewhere"), false);
    let shown = Shown {
        trigger: "save",
        instant: false,
    };
    assert_eq!(
        (due.shown, due.wake, due.changed),
        (Some(shown), None, true)
    );
    assert_eq!(overlays.tooltip(), Some("save"));
}

#[test]
fn leaving_the_trigger_before_the_delay_opens_nothing() {
    let mut overlays = with_triggers(PAGE);
    enter(&mut overlays, "save", 1.0);
    leave(&mut overlays, "save", 1.3);
    assert_eq!(overlays.next_wake(), None);
    assert_eq!(tick(&mut overlays, 2.0), []);
    assert_eq!(overlays.tooltip(), None);
}

#[test]
fn the_leave_grace_bridges_the_gap_and_ends_exactly_when_it_runs_out() {
    let grace = TooltipPolicy::default().leave_grace;
    let cases = [
        ("still within the grace", 2.0 + grace - 0.001, Some("save")),
        ("the grace ran out", 2.0 + grace, None),
    ];
    for (name, at, tooltip) in cases {
        let mut overlays = shown_by_hover();
        leave(&mut overlays, "save", 2.0);
        assert_eq!(overlays.next_wake(), Some(2.0 + grace), "{name}");
        let closed = tick(&mut overlays, at);
        assert_eq!(overlays.tooltip(), tooltip, "{name}");
        let expected: &[Closed] = match tooltip {
            Some(_) => &[],
            None => &[hidden("save", Opener::Hover, CloseReason::HoverLeave)],
        };
        assert_eq!(closed, expected, "{name}");
    }
}

#[test]
fn the_content_holds_the_tooltip_across_the_gap_and_leaving_both_hides_it() {
    let mut overlays = shown_by_hover();
    leave(&mut overlays, "save", 2.0);
    hover(&mut overlays, "save", TipPart::Content, true, 2.05);
    assert_eq!(overlays.next_wake(), None);
    assert_eq!(tick(&mut overlays, 5.0), []);
    assert_eq!(overlays.tooltip(), Some("save"));

    hover(&mut overlays, "save", TipPart::Content, false, 6.0);
    hover(&mut overlays, "save", TipPart::Trigger, true, 6.05);
    assert_eq!(tick(&mut overlays, 7.0), [], "back on the trigger in time");

    leave(&mut overlays, "save", 8.0);
    assert_eq!(
        tick(&mut overlays, 8.1),
        [hidden("save", Opener::Hover, CloseReason::HoverLeave)]
    );
}

#[test]
fn a_warm_group_opens_the_next_tooltip_at_once_and_cools_after_its_window() {
    let warm = TooltipPolicy::default().warm_for;
    let mut overlays = shown_by_hover();
    leave(&mut overlays, "save", 2.0);
    tick(&mut overlays, 2.1);
    assert_eq!(overlays.tooltip(), None);

    let instant = Shown {
        trigger: "open",
        instant: true,
    };
    assert_eq!(
        enter(&mut overlays, "open", 2.1 + warm - 0.01),
        Some(instant)
    );
    assert_eq!(overlays.tooltip(), Some("open"));

    leave(&mut overlays, "open", 3.0);
    tick(&mut overlays, 3.1);
    assert_eq!(enter(&mut overlays, "save", 3.1 + warm), None, "cooled");
    assert_eq!(overlays.next_wake(), Some(3.1 + warm + 0.6));
}

#[test]
fn only_one_tooltip_shows_and_the_next_takes_over_at_once() {
    let mut overlays = shown_by_hover();
    let (shown, changed) = overlays.tooltip_hover("open", PAGE, TipPart::Trigger, true, 2.0);
    let instant = Shown {
        trigger: "open",
        instant: true,
    };
    assert_eq!((shown, changed), (Some(instant), true));
    assert_eq!(overlays.tooltip(), Some("open"));
}

#[test]
fn keyboard_focus_opens_at_once_and_focus_leaving_hides_it() {
    let mut overlays = with_triggers(PAGE);
    let polled = overlays.poll(1.0, el("save"), true);
    let instant = Shown {
        trigger: "save",
        instant: true,
    };
    assert_eq!((polled.shown, polled.changed), (Some(instant), true));
    assert_eq!(overlays.poll(1.5, el("save"), true).closed, []);

    let left = overlays.poll(2.0, el("elsewhere"), true);
    assert_eq!(
        left.closed,
        [hidden("save", Opener::Focus, CloseReason::FocusOut)]
    );
}

#[test]
fn focus_moving_between_triggers_swaps_the_tooltip() {
    let mut overlays = with_triggers(PAGE);
    let _ = overlays.poll(1.0, el("save"), true);
    let polled = overlays.poll(1.1, el("open"), true);
    assert_eq!(
        polled.closed,
        [hidden("save", Opener::Focus, CloseReason::FocusOut)]
    );
    assert_eq!(polled.shown.map(|shown| shown.trigger), Some("open"));
}

#[test]
fn a_tooltip_the_pointer_holds_survives_focus_leaving_and_the_reverse() {
    let mut overlays = shown_by_hover();
    let _ = overlays.poll(2.0, el("save"), true);
    assert_eq!(overlays.poll(2.5, el("elsewhere"), true).closed, []);
    assert_eq!(overlays.tooltip(), Some("save"), "the pointer holds it");

    let mut overlays = with_triggers(PAGE);
    let _ = overlays.poll(1.0, el("save"), true);
    enter(&mut overlays, "save", 1.2);
    leave(&mut overlays, "save", 1.4);
    assert_eq!(overlays.poll(3.0, el("save"), true).closed, []);
    assert_eq!(overlays.tooltip(), Some("save"), "focus holds it");
}

fn assert_a_press_on_hovered_save_at_2_holds_hover_off_until_the_pointer_leaves(
    name: &str,
    press: impl FnOnce(&mut Overlays),
) {
    let mut overlays = shown_by_hover();
    press(&mut overlays);
    assert_eq!(overlays.tooltip(), None, "{name}");
    assert_eq!(enter(&mut overlays, "save", 2.1), None, "{name}");
    assert_eq!(overlays.next_wake(), None, "{name}: hover is held off");

    leave(&mut overlays, "save", 3.0);
    assert_eq!(enter(&mut overlays, "save", 4.0), None, "{name}");
    assert_eq!(overlays.next_wake(), Some(4.6), "{name}: it waits again");
}

#[test]
fn focus_without_the_ring_on_a_trigger_is_a_press_that_hides_its_tooltip() {
    type Press = fn(&mut Overlays) -> Vec<Closed>;
    let presses: [(&str, Press); 2] = [
        ("pointer focus arriving", |o| {
            o.poll(2.0, el("save"), false).closed
        }),
        ("the ring dropping on the focused trigger", |o| {
            let _ = o.poll(1.9, el("save"), true);
            o.poll(2.0, el("save"), false).closed
        }),
    ];
    for (name, press) in presses {
        assert_a_press_on_hovered_save_at_2_holds_hover_off_until_the_pointer_leaves(
            name,
            |overlays| {
                assert_eq!(
                    press(overlays),
                    [hidden("save", Opener::Hover, CloseReason::TriggerPress)],
                    "{name}"
                );
            },
        );
    }
}

#[test]
fn a_press_the_trigger_reports_hides_its_tooltip() {
    assert_a_press_on_hovered_save_at_2_holds_hover_off_until_the_pointer_leaves(
        "reported press",
        |overlays| assert!(overlays.tooltip_pressed("save", 2.0)),
    );
}

#[test]
fn a_press_while_waiting_cancels_the_wait() {
    let mut overlays = with_triggers(PAGE);
    enter(&mut overlays, "save", 1.0);
    assert!(!overlays.tooltip_pressed("save", 1.2));
    assert_eq!(overlays.next_wake(), None);
    assert_eq!(tick(&mut overlays, 2.0), []);
    assert_eq!(overlays.tooltip(), None);
}

#[test]
fn a_keyboard_press_with_the_pointer_elsewhere_holds_no_hover_off() {
    let mut overlays = with_triggers(PAGE);
    let _ = overlays.poll(1.0, el("save"), true);
    assert!(overlays.tooltip_pressed("save", 1.5));
    assert_eq!(overlays.tooltip(), None);
    assert_eq!(overlays.poll(1.6, el("save"), true).shown, None);

    assert_eq!(enter(&mut overlays, "save", 5.0), None);
    assert_eq!(overlays.next_wake(), Some(5.6));
}

#[test]
fn escape_closes_the_tooltip_before_any_popup_in_the_level() {
    let mut overlays = shown_by_hover();
    open_popup(&mut overlays, "filters", PAGE, PopupKind::Popover);
    assert_eq!(
        overlays.escape(Within::popup(PopupId("filters")), 2.0),
        Escaped::Own,
        "the tooltip is not inside the popover"
    );
    assert_eq!(
        overlays.escape(PAGE, 2.0),
        Escaped::Closed(vec![hidden("save", Opener::Hover, CloseReason::Escape)])
    );
    assert!(overlays.is_open(PopupId("filters")));
    assert_eq!(overlays.tooltip(), None);
}

#[test]
fn escape_heard_by_a_dialog_closes_a_tooltip_inside_it_first() {
    let mut overlays = Overlays::new();
    open_popup(&mut overlays, "settings", PAGE, PopupKind::Dialog);
    let inside = Within::popup(PopupId("settings"));
    let _ = overlays.tooltip_hover("save", inside, TipPart::Trigger, true, 1.0);
    tick(&mut overlays, 1.6);
    assert_eq!(
        overlays.escape(inside, 2.0),
        Escaped::Closed(vec![hidden("save", Opener::Hover, CloseReason::Escape)])
    );
    assert_eq!(overlays.escape(inside, 2.0), Escaped::Own);
}

#[test]
fn window_blur_hides_the_tooltip_and_drops_a_wait() {
    let mut overlays = shown_by_hover();
    assert_eq!(
        overlays.window_blur(2.0),
        [hidden("save", Opener::Hover, CloseReason::WindowBlur)]
    );

    let mut overlays = with_triggers(PAGE);
    enter(&mut overlays, "save", 1.0);
    assert_eq!(overlays.window_blur(1.2), []);
    assert_eq!(overlays.next_wake(), None);
}

#[test]
fn a_modal_opening_hides_the_tooltip_and_a_popover_does_not() {
    let mut overlays = shown_by_hover();
    assert_eq!(
        open_popup(&mut overlays, "filters", PAGE, PopupKind::Popover),
        []
    );
    assert_eq!(overlays.tooltip(), Some("save"));
    assert_eq!(
        open_popup(&mut overlays, "fruit", PAGE, PopupKind::Select),
        [cascaded(hidden(
            "save",
            Opener::Hover,
            CloseReason::Takeover
        ))]
    );
    assert_eq!(overlays.tooltip(), None);
}

#[test]
fn a_tooltip_inside_a_closing_popup_hides_with_it() {
    let mut overlays = Overlays::new();
    open_popup(&mut overlays, "settings", PAGE, PopupKind::Dialog);
    let inside = Within::popup(PopupId("settings"));
    let _ = overlays.tooltip_hover("save", inside, TipPart::Trigger, true, 1.0);
    tick(&mut overlays, 1.6);

    let mut popup = overlays.popup(PopupId("settings"), PopupPolicy::preset(PopupKind::Dialog));
    popup.apply(Input::Close(CloseReason::Escape));
    assert_eq!(
        overlays.commit(PopupId("settings"), PAGE, popup, 2.0),
        [cascaded(hidden(
            "save",
            Opener::Hover,
            CloseReason::ParentClose
        ))]
    );
    assert_eq!(overlays.tooltip(), None);
}

#[test]
fn the_group_takes_its_timing_from_its_policy() {
    let policy = TooltipPolicy {
        delay: 0.2,
        warm_for: 1.0,
        leave_grace: 0.5,
    };
    let mut overlays = Overlays::with_tooltips(policy);
    enter(&mut overlays, "save", 1.0);
    assert_eq!(overlays.next_wake(), Some(1.2));
    tick(&mut overlays, 1.2);
    leave(&mut overlays, "save", 2.0);
    assert_eq!(overlays.next_wake(), Some(2.5));
    tick(&mut overlays, 2.5);
    assert!(enter(&mut overlays, "open", 3.4).is_some(), "still warm");
}

#[test]
fn a_press_and_the_pointer_arriving_in_one_frame_hold_hover_off() {
    let mut overlays = with_triggers(PAGE);
    let _ = overlays.poll(1.0, el("elsewhere"), false);
    assert_eq!(overlays.poll(2.0, el("save"), false).closed, []);
    assert_eq!(enter(&mut overlays, "save", 2.0), None);
    assert_eq!(
        overlays.next_wake(),
        None,
        "focus came back from a closed modal as the pointer was uncovered"
    );

    leave(&mut overlays, "save", 3.0);
    assert_eq!(enter(&mut overlays, "save", 4.0), None);
    assert_eq!(overlays.next_wake(), Some(4.6));
}

#[test]
fn a_pressed_trigger_that_went_away_with_its_popup_holds_no_hover_off_when_it_returns() {
    let mut overlays = Overlays::new();
    open_popup(&mut overlays, "settings", PAGE, PopupKind::Dialog);
    let inside = Within::popup(PopupId("settings"));
    let _ = overlays.tooltip_hover("done", inside, TipPart::Trigger, true, 1.0);
    overlays.tooltip_pressed("done", 1.2);
    let mut popup = overlays.popup(PopupId("settings"), PopupPolicy::preset(PopupKind::Dialog));
    popup.apply(Input::Close(CloseReason::Programmatic));
    overlays.commit(PopupId("settings"), PAGE, popup, 1.2);

    open_popup(&mut overlays, "settings", PAGE, PopupKind::Dialog);
    let _ = overlays.tooltip_hover("done", inside, TipPart::Trigger, true, 5.0);
    assert_eq!(overlays.next_wake(), Some(5.6));
}

#[test]
fn keyboard_focus_resting_on_a_trigger_shows_its_tooltip_once_its_site_arrives() {
    let mut overlays = Overlays::new();
    assert_eq!(overlays.poll(1.0, el("save"), true).shown, None);
    let site = Site {
        within: PAGE,
        tooltip: true,
    };
    let shown = Some(Shown {
        trigger: "save",
        instant: true,
    });
    assert_eq!(overlays.set_sites([("save", site)], 1.0), (shown, true));
    assert_eq!(overlays.tooltip(), Some("save"));
    assert_eq!(overlays.set_sites([("save", site)], 1.0), (None, false));

    let mut overlays = Overlays::new();
    let _ = overlays.poll(1.0, el("save"), false);
    assert_eq!(overlays.set_sites([("save", site)], 1.0), (None, false));
    assert_eq!(overlays.poll(1.1, el("save"), false).shown, None);
    assert_eq!(
        overlays.tooltip(),
        None,
        "focus without the ring shows nothing"
    );
}

#[test]
fn a_tooltip_that_hid_under_resting_focus_stays_hidden_until_focus_moves() {
    type Hide = fn(&mut Overlays);
    let hides: [(&str, Hide); 4] = [
        ("Escape", |o| {
            assert!(matches!(o.escape(PAGE, 1.1), Escaped::Closed(_)));
        }),
        ("a reported press", |o| {
            assert!(o.tooltip_pressed("save", 1.1));
        }),
        ("window blur", |o| {
            assert_eq!(o.window_blur(1.1).len(), 1);
        }),
        ("another trigger's hover taking over, then leaving", |o| {
            assert!(enter(o, "open", 1.1).is_some());
            leave(o, "open", 1.15);
            assert_eq!(o.poll(1.3, el("save"), true).closed.len(), 1);
        }),
    ];
    for (name, hide) in hides {
        let mut overlays = with_triggers(PAGE);
        assert!(
            overlays.poll(1.0, el("save"), true).shown.is_some(),
            "{name}"
        );
        hide(&mut overlays);
        assert_eq!(overlays.poll(1.4, el("save"), true).shown, None, "{name}");
        assert_eq!(overlays.tooltip(), None, "{name}: focus still rests there");

        let _ = overlays.poll(1.5, el("elsewhere"), true);
        assert!(
            overlays.poll(1.6, el("save"), true).shown.is_some(),
            "{name}"
        );
    }
}

#[test]
fn a_trigger_that_loses_its_tooltip_or_leaves_the_view_hides_it() {
    let with_tooltip = |tooltip| Site {
        within: PAGE,
        tooltip,
    };
    type Table = Vec<(&'static str, Site)>;
    let tables: [(&str, Table); 2] = [
        (
            "built without its tooltip",
            vec![("save", with_tooltip(false))],
        ),
        ("not built", vec![("open", with_tooltip(true))]),
    ];
    for (name, table) in tables {
        let mut overlays = shown_by_hover();
        assert_eq!(overlays.set_sites(table, 2.0), (None, true), "{name}");
        assert_eq!(overlays.tooltip(), None, "{name}");
        assert_eq!(overlays.next_wake(), None, "{name}");
    }
}
