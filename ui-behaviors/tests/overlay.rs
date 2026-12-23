use ui_behaviors::Direction;
use ui_behaviors::drawer;
use ui_behaviors::overlay::{
    Cascaded, Closed, Edge, Escaped, FocusAt, FocusMove, Landing, Overlay, Overlays, Part, Polled,
    PopupId, Site, Within,
};
use ui_behaviors::popup::{
    CloseReason, Escape, Input, Opener, OpeningKey, OutsideTarget, PopupKind, PopupPolicy,
    ReturnPlan, ReturnTarget, Scoped,
};

const PAGE: Within = Within::PAGE;
const ENTER: Opener = Opener::Keyboard(OpeningKey::Enter);
const NO_MOVE: ReturnPlan = ReturnPlan {
    target: ReturnTarget::None,
    visible: false,
};

fn dialog() -> PopupPolicy {
    PopupPolicy::preset(PopupKind::Dialog)
}

fn select() -> PopupPolicy {
    PopupPolicy::preset(PopupKind::Select)
}

fn popover() -> PopupPolicy {
    PopupPolicy::preset(PopupKind::Popover)
}

fn within(id: &'static str) -> Within {
    Within::popup(PopupId(id))
}

fn open(
    overlays: &mut Overlays,
    id: &'static str,
    within: Within,
    policy: PopupPolicy,
    by: Opener,
) -> Vec<Cascaded> {
    let mut popup = overlays.popup(PopupId(id), policy);
    assert!(popup.apply(Input::Open(by)).is_some(), "{id} was open");
    overlays.commit(PopupId(id), within, popup, 0.0)
}

fn close(
    overlays: &mut Overlays,
    id: &'static str,
    policy: PopupPolicy,
    reason: CloseReason,
) -> Vec<Cascaded> {
    let mut popup = overlays.popup(PopupId(id), policy);
    assert!(popup.apply(Input::Close(reason)).is_some(), "{id} stayed");
    overlays.commit(PopupId(id), PAGE, popup, 0.0)
}

fn tree(overlays: &Overlays) -> Vec<(&'static str, Option<&'static str>)> {
    overlays
        .opened()
        .map(|(id, within)| (id.0, within.parent().map(|parent| parent.0)))
        .collect()
}

fn cascaded(closed: Closed) -> Cascaded {
    Cascaded {
        overlay: closed.overlay,
        opened_by: closed.opened_by,
        reason: closed.reason,
    }
}

fn gone(id: &'static str, opened_by: Opener, reason: CloseReason) -> Closed {
    Closed {
        overlay: Overlay::Popup(PopupId(id)),
        opened_by,
        reason,
        plan: NO_MOVE,
    }
}

fn el(key: &str) -> FocusAt<'_> {
    FocusAt::Element {
        key,
        part: Part::Other,
    }
}

fn content<'a>(scope: &'a str, key: &'a str) -> FocusAt<'a> {
    FocusAt::Element {
        key,
        part: Part::Content(scope),
    }
}

fn edge<'a>(scope: &'a str, key: &'a str, edge: Edge) -> FocusAt<'a> {
    FocusAt::Element {
        key,
        part: Part::Edge(scope, edge),
    }
}

const START: FocusAt<'static> = FocusAt::Element {
    key: "pop-start",
    part: Part::Edge("pop", Edge::Start),
};
const END: FocusAt<'static> = FocusAt::Element {
    key: "pop-end",
    part: Part::Edge("pop", Edge::End),
};
const FIRST: FocusAt<'static> = FocusAt::Element {
    key: "pop/first",
    part: Part::Content("pop"),
};

fn focused_popover() -> Overlays {
    let mut overlays = Overlays::new();
    open(&mut overlays, "pop", PAGE, popover(), ENTER);
    let _ = overlays.poll(0.0, START, true);
    let _ = overlays.poll(0.0, FIRST, true);
    overlays
}

#[test]
fn closing_a_parent_closes_its_children_first_and_moves_no_focus() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(&mut overlays, "fruit", within("settings"), select(), ENTER);
    open(
        &mut overlays,
        "filters",
        within("settings"),
        popover(),
        Opener::Press,
    );
    open(
        &mut overlays,
        "ripe",
        within("filters"),
        popover(),
        Opener::Press,
    );
    assert_eq!(
        tree(&overlays),
        [
            ("settings", None),
            ("fruit", Some("settings")),
            ("filters", Some("settings")),
            ("ripe", Some("filters")),
        ]
    );

    let closed = close(
        &mut overlays,
        "settings",
        dialog(),
        CloseReason::Programmatic,
    );
    assert_eq!(
        closed,
        [
            gone("ripe", Opener::Press, CloseReason::ParentClose),
            gone("filters", Opener::Press, CloseReason::ParentClose),
            gone("fruit", ENTER, CloseReason::ParentClose),
        ]
        .map(cascaded)
    );
    assert_eq!(tree(&overlays), []);
    assert!(!overlays.popup(PopupId("fruit"), select()).is_open());
}

#[test]
fn committing_the_same_phase_twice_changes_nothing() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    let popup = overlays.popup(PopupId("settings"), dialog());
    assert_eq!(overlays.commit(PopupId("settings"), PAGE, popup, 0.0), []);
    assert_eq!(tree(&overlays), [("settings", None)]);

    close(&mut overlays, "settings", dialog(), CloseReason::Escape);
    let popup = overlays.popup(PopupId("settings"), dialog());
    assert_eq!(overlays.commit(PopupId("settings"), PAGE, popup, 0.0), []);
    assert_eq!(tree(&overlays), []);
}

#[test]
fn a_popup_whose_parent_is_not_open_opens_at_the_page() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "fruit", within("settings"), select(), ENTER);
    assert_eq!(tree(&overlays), [("fruit", None)]);
}

#[test]
fn a_modal_takes_over_every_modal_that_is_not_above_it() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    assert_eq!(
        open(
            &mut overlays,
            "confirm",
            within("settings"),
            dialog(),
            ENTER
        ),
        [],
        "a modal opened inside a modal joins it"
    );
    open(&mut overlays, "fruit", within("confirm"), select(), ENTER);

    let closed = open(&mut overlays, "about", within("settings"), dialog(), ENTER);
    assert_eq!(
        closed,
        [
            cascaded(gone("fruit", ENTER, CloseReason::ParentClose)),
            cascaded(gone("confirm", ENTER, CloseReason::Takeover)),
        ]
    );
    assert_eq!(
        tree(&overlays),
        [
            ("filters", None),
            ("settings", None),
            ("about", Some("settings")),
        ],
        "its ancestor and the non-modal popover stay"
    );

    let closed = open(&mut overlays, "menu", PAGE, select(), Opener::Press);
    assert_eq!(
        closed,
        [
            cascaded(gone("about", ENTER, CloseReason::ParentClose)),
            cascaded(gone("settings", ENTER, CloseReason::Takeover)),
        ]
    );
    assert_eq!(tree(&overlays), [("filters", None), ("menu", None)]);
}

#[test]
fn every_way_a_popup_closes_starts_a_new_session() {
    type Closer = fn(&mut Overlays);
    let closers: [(&str, Closer); 7] = [
        ("its own close", |o| {
            close(o, "pop", popover(), CloseReason::Escape);
        }),
        ("its parent closing", |o| {
            close(o, "settings", dialog(), CloseReason::Programmatic);
        }),
        ("focus leaving", |o| {
            let _ = o.poll(0.0, el("elsewhere"), true);
        }),
        ("Tab leaving its last stop", |o| {
            o.heard_tab_inside(PopupId("pop"), 0.0);
            let _ = o.poll(0.0, END, true);
        }),
        ("Escape heard by its parent", |o| {
            let _ = o.escape(within("settings"), 0.0);
        }),
        ("a modal taking over its parent", |o| {
            open(o, "other", PAGE, dialog(), ENTER);
        }),
        ("window blur", |o| {
            let _ = o.window_blur(0.0);
        }),
    ];
    for (name, closer) in closers {
        let mut overlays = Overlays::new();
        open(&mut overlays, "settings", PAGE, dialog(), ENTER);
        let policy = match name {
            "window blur" => select(),
            _ => popover(),
        };
        open(&mut overlays, "pop", within("settings"), policy, ENTER);
        let _ = overlays.poll(0.0, START, true);
        let _ = overlays.poll(0.0, FIRST, true);
        let session = overlays.popup(PopupId("pop"), policy).session();
        let query = Scoped::new(session, "b");
        assert_eq!(query.get(session), Some(&"b"), "{name}");

        closer(&mut overlays);
        let closed = overlays.popup(PopupId("pop"), policy);
        assert!(!closed.is_open(), "{name}");
        assert_eq!(query.get(closed.session()), None, "{name}");

        let typed_while_closed = Scoped::new(closed.session(), "c");
        open(&mut overlays, "pop", PAGE, policy, ENTER);
        let reopened = overlays.popup(PopupId("pop"), policy).session();
        assert_eq!(query.get(reopened), None, "{name}");
        assert_eq!(typed_while_closed.get(reopened), None, "{name}");
    }
}

#[test]
fn scoped_state_starts_fresh_in_a_new_session_and_persists_within_one() {
    let mut overlays = Overlays::new();
    let mut cursor = Scoped::<u32>::default();
    open(&mut overlays, "menu", PAGE, select(), ENTER);
    let first = overlays.popup(PopupId("menu"), select()).session();
    *cursor.get_or_insert_with(first, || 0) = 3;
    assert_eq!(*cursor.get_or_insert_with(first, || 0), 3);

    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(&mut overlays, "menu", PAGE, select(), ENTER);
    let second = overlays.popup(PopupId("menu"), select()).session();
    assert_eq!(*cursor.get_or_insert_with(second, || 0), 0);
}

#[test]
fn a_popover_closes_only_after_focus_was_inside_it() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "pop", PAGE, popover(), Opener::Programmatic);
    assert_eq!(overlays.poll(0.0, el("before"), true).closed, []);
    assert_eq!(overlays.poll(0.0, FocusAt::Nothing, false).closed, []);
    assert_eq!(overlays.poll(0.0, FIRST, true).closed, []);

    let polled = overlays.poll(0.0, el("before"), true);
    assert_eq!(
        polled.closed,
        [gone("pop", Opener::Programmatic, CloseReason::FocusOut)]
    );
    assert!(polled.changed);
    assert_eq!(tree(&overlays), []);
}

#[test]
fn focus_on_what_a_popover_owns_keeps_it_open() {
    type Setup = fn(&mut Overlays);
    let nothing: Setup = |_| {};
    let cases: [(&str, Setup, FocusAt<'_>); 8] = [
        ("its trigger", nothing, el("pop")),
        (
            "its surface",
            nothing,
            FocusAt::Element {
                key: "pop-popup",
                part: Part::Surface("pop"),
            },
        ),
        (
            "content keyed under it",
            nothing,
            content("pop", "pop/more"),
        ),
        (
            "a library trigger built within it",
            |o| {
                let _ = o.set_sites(
                    [(
                        "fruit",
                        Site {
                            within: within("pop"),
                            tooltip: false,
                        },
                    )],
                    0.0,
                );
            },
            el("fruit"),
        ),
        (
            "a row of a select open inside it",
            |o| {
                open(o, "fruit", within("pop"), select(), ENTER);
            },
            content("fruit", "fruit/row/apple"),
        ),
        (
            "an app element of a dialog open inside it",
            |o| {
                open(o, "confirm", within("pop"), dialog(), ENTER);
            },
            el("yes"),
        ),
        (
            "nothing, while a dialog is open inside it",
            |o| {
                open(o, "confirm", within("pop"), dialog(), ENTER);
            },
            FocusAt::Nothing,
        ),
        (
            "a trigger within a popover open inside it",
            |o| {
                open(o, "nested", within("pop"), popover(), Opener::Press);
                let _ = o.set_sites(
                    [(
                        "fruit",
                        Site {
                            within: within("nested"),
                            tooltip: false,
                        },
                    )],
                    0.0,
                );
            },
            el("fruit"),
        ),
    ];
    for (name, setup, at) in cases {
        let mut overlays = focused_popover();
        setup(&mut overlays);
        assert_eq!(overlays.poll(0.0, at, true).closed, [], "{name}");
        assert!(overlays.is_open(PopupId("pop")), "{name}");
    }
}

#[test]
fn focus_on_anything_a_popover_neither_owns_nor_saw_arrive_closes_it() {
    type Setup = fn(&mut Overlays);
    let nothing: Setup = |_| {};
    let cases: [(&str, Setup, FocusAt<'_>); 7] = [
        ("an app element", nothing, el("email")),
        ("nothing", nothing, FocusAt::Nothing),
        ("an element the host can't name", nothing, FocusAt::Unkeyed),
        (
            "content keyed under another scope",
            nothing,
            content("other", "other/x"),
        ),
        (
            "another popup's edge",
            nothing,
            edge("other", "other-end", Edge::End),
        ),
        (
            "a library trigger built at the page",
            |o| {
                let _ = o.set_sites(
                    [(
                        "fruit",
                        Site {
                            within: PAGE,
                            tooltip: false,
                        },
                    )],
                    0.0,
                );
            },
            el("fruit"),
        ),
        (
            "a trigger that moved out of it to the page",
            |o| {
                let site = |within| Site {
                    within,
                    tooltip: false,
                };
                let _ = o.set_sites([("fruit", site(within("pop")))], 0.0);
                let _ = o.set_sites([("fruit", site(PAGE))], 0.0);
            },
            el("fruit"),
        ),
    ];
    for (name, setup, at) in cases {
        let mut overlays = focused_popover();
        setup(&mut overlays);
        let closed = overlays.poll(0.0, at, false).closed;
        assert_eq!(
            closed,
            [gone("pop", ENTER, CloseReason::FocusOut)],
            "{name}"
        );
    }
}

#[test]
fn a_focus_move_the_popover_saw_the_input_for_counts_as_inside() {
    struct Case {
        name: &'static str,
        heard_key: bool,
        pointer_over: bool,
        ring: bool,
        at: FocusAt<'static>,
        open: bool,
    }
    let cases = [
        Case {
            name: "a press on an app-keyed button under the pointer",
            heard_key: false,
            pointer_over: true,
            ring: false,
            at: el("apply"),
            open: true,
        },
        Case {
            name: "Tab between app-keyed fields",
            heard_key: true,
            pointer_over: false,
            ring: true,
            at: el("email"),
            open: true,
        },
        Case {
            name: "a press on an unkeyed page control",
            heard_key: false,
            pointer_over: false,
            ring: false,
            at: FocusAt::Unkeyed,
            open: false,
        },
        Case {
            name: "limitation: an app shortcut heard inside that moved focus out",
            heard_key: true,
            pointer_over: true,
            ring: true,
            at: el("search"),
            open: true,
        },
        Case {
            name: "keyboard focus moving on the page while the pointer rests inside",
            heard_key: false,
            pointer_over: true,
            ring: true,
            at: el("before"),
            open: false,
        },
        Case {
            name: "a press on an unkeyed control under the pointer",
            heard_key: false,
            pointer_over: true,
            ring: false,
            at: FocusAt::Unkeyed,
            open: false,
        },
        Case {
            name: "Tab onto an unkeyed control",
            heard_key: true,
            pointer_over: false,
            ring: true,
            at: FocusAt::Unkeyed,
            open: false,
        },
    ];
    for case in cases {
        let mut overlays = focused_popover();
        overlays.pointer_over(PopupId("pop"), case.pointer_over, 0.0);
        if case.heard_key {
            overlays.heard_key(PopupId("pop"), 0.0);
        }
        let _ = overlays.poll(0.0, case.at, case.ring);
        assert_eq!(overlays.is_open(PopupId("pop")), case.open, "{}", case.name);
    }
}

#[test]
fn a_host_that_tells_the_surface_replaces_the_observed_guess() {
    struct Case {
        name: &'static str,
        heard_key: bool,
        at: FocusAt<'static>,
        in_surface: bool,
        open: bool,
    }
    let cases = [
        Case {
            name: "an unkeyed control inside the surface",
            heard_key: true,
            at: FocusAt::Unkeyed,
            in_surface: true,
            open: true,
        },
        Case {
            name: "an app-keyed control inside the surface, with no input seen",
            heard_key: false,
            at: el("email"),
            in_surface: true,
            open: true,
        },
        Case {
            name: "an app shortcut heard inside that moved focus out",
            heard_key: true,
            at: el("search"),
            in_surface: false,
            open: false,
        },
        Case {
            name: "an unkeyed control on the page",
            heard_key: false,
            at: FocusAt::Unkeyed,
            in_surface: false,
            open: false,
        },
    ];
    for case in cases {
        let mut overlays = focused_popover();
        if case.heard_key {
            overlays.heard_key(PopupId("pop"), 0.0);
        }
        let polled = overlays.poll_within(0.0, case.at, true, |id| {
            id == PopupId("pop") && case.in_surface
        });
        assert_eq!(overlays.is_open(PopupId("pop")), case.open, "{}", case.name);
        assert_eq!(
            polled.unkeyed_focus, None,
            "{}: nothing to warn of",
            case.name
        );
    }
}

#[test]
fn a_host_that_tells_the_surface_still_counts_the_trigger_inside() {
    let mut overlays = focused_popover();
    let _ = overlays.poll_within(0.0, el("pop"), false, |_| false);
    assert!(overlays.is_open(PopupId("pop")));
    let _ = overlays.poll_within(0.0, el("before"), false, |_| false);
    assert!(!overlays.is_open(PopupId("pop")));
}

#[test]
fn an_observed_verdict_holds_while_focus_stays_and_no_longer() {
    let mut overlays = focused_popover();
    overlays.heard_key(PopupId("pop"), 0.0);
    let _ = overlays.poll(0.0, el("email"), true);
    let _ = overlays.poll(0.0, el("email"), true);
    let _ = overlays.poll(0.0, el("email"), false);
    assert!(overlays.is_open(PopupId("pop")), "focus stayed on it");

    let closed = overlays.poll(0.0, el("name"), true).closed;
    assert_eq!(
        closed,
        [gone("pop", ENTER, CloseReason::FocusOut)],
        "the key heard before the last poll says nothing about this move"
    );
}

#[test]
fn a_nested_popover_that_saw_the_input_keeps_its_parent_open() {
    let mut overlays = focused_popover();
    open(
        &mut overlays,
        "nested",
        within("pop"),
        popover(),
        Opener::Press,
    );
    overlays.pointer_over(PopupId("nested"), true, 0.0);
    let _ = overlays.poll(0.0, el("apply"), false);
    assert_eq!(tree(&overlays), [("pop", None), ("nested", Some("pop"))]);
}

#[test]
fn a_parent_closed_by_focus_out_takes_its_child_with_it() {
    let mut overlays = focused_popover();
    open(
        &mut overlays,
        "nested",
        within("pop"),
        popover(),
        Opener::Press,
    );
    let closed = overlays.poll(0.0, el("elsewhere"), true).closed;
    assert_eq!(
        closed,
        [
            gone("nested", Opener::Press, CloseReason::ParentClose),
            gone("pop", ENTER, CloseReason::FocusOut),
        ]
    );
}

#[test]
fn a_flow_popover_replays_tab_from_its_start_edge_once_after_opening() {
    for (by, hides_ring) in [(ENTER, false), (Opener::Press, true)] {
        let mut overlays = Overlays::new();
        open(&mut overlays, "pop", PAGE, popover(), by);
        assert_eq!(overlays.poll(0.0, el("pop"), true).moves, [], "{by:?}");
        assert_eq!(overlays.poll(0.0, START, true).moves, [FocusMove::Tab]);
        assert_eq!(
            overlays.poll(0.0, START, true).moves,
            [],
            "the replayed Tab is in flight"
        );
        let landed = overlays.poll(0.0, FIRST, true);
        let expected: &[FocusMove] = match hides_ring {
            true => &[FocusMove::HideRing],
            false => &[],
        };
        assert_eq!(landed.moves, expected, "{by:?}");
        assert_eq!(overlays.poll(0.0, FIRST, false).moves, [], "{by:?}");
        assert!(overlays.is_open(PopupId("pop")));
    }
}

#[test]
fn a_flow_popover_with_no_stops_rests_focus_on_its_surface() {
    for (by, ring) in [(ENTER, true), (Opener::Press, false)] {
        let mut overlays = Overlays::new();
        open(&mut overlays, "pop", PAGE, popover(), by);
        let _ = overlays.poll(0.0, START, true);
        let polled = overlays.poll(0.0, END, true);
        let surface = FocusMove::Surface {
            id: PopupId("pop"),
            ring,
        };
        assert_eq!((polled.moves, polled.closed), (vec![surface], vec![]));
    }
}

#[test]
fn tab_past_the_last_stop_closes_a_flow_popover_and_continues_from_its_trigger() {
    let mut overlays = focused_popover();
    overlays.heard_tab_inside(PopupId("pop"), 0.0);
    let polled = overlays.poll(0.0, END, true);
    assert_eq!(
        polled.closed,
        [Closed {
            overlay: Overlay::Popup(PopupId("pop")),
            opened_by: ENTER,
            reason: CloseReason::Tab(Direction::Forward),
            plan: ReturnPlan {
                target: ReturnTarget::ContinueTab(Direction::Forward),
                visible: true,
            },
        }]
    );
    assert_eq!(polled.moves, []);
}

#[test]
fn focus_on_the_end_edge_with_no_tab_heard_goes_to_the_popover_and_keeps_it_open() {
    let mut overlays = focused_popover();
    let polled = overlays.poll(0.0, END, true);
    let surface = FocusMove::Surface {
        id: PopupId("pop"),
        ring: true,
    };
    assert_eq!((polled.moves, polled.closed), (vec![surface], vec![]));

    overlays.heard_tab_inside(PopupId("pop"), 0.0);
    let _ = overlays.poll(0.0, FIRST, true);
    let polled = overlays.poll(0.0, END, true);
    assert_eq!(polled.closed, [], "a Tab counts until the next poll");
}

#[test]
fn shift_tab_before_the_first_stop_goes_back_to_the_trigger_and_keeps_it_open() {
    let mut overlays = focused_popover();
    let polled = overlays.poll(0.0, START, true);
    let trigger = FocusMove::Trigger {
        id: PopupId("pop"),
        ring: true,
    };
    assert_eq!((polled.moves, polled.closed), (vec![trigger], vec![]));
    assert_eq!(overlays.poll(0.0, el("pop"), true).closed, []);
}

#[test]
fn tab_from_the_trigger_into_a_popover_with_no_stops_continues_past_the_trigger() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(0.0, el("pop"), true);
    overlays.entering(PopupId("pop"), 0.0);
    let closed = overlays.poll(0.0, END, true).closed;
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason, CloseReason::Tab(Direction::Forward));
    assert_eq!(
        closed[0].plan.target,
        ReturnTarget::ContinueTab(Direction::Forward)
    );

    let mut overlays = focused_popover();
    overlays.entering(PopupId("pop"), 0.0);
    let polled = overlays.poll(0.0, FIRST, true);
    assert_eq!((polled.moves, polled.closed), (vec![], vec![]));
}

#[test]
fn a_host_keeps_its_poll_mark_with_the_overlays() {
    let mut overlays = Overlays::new();
    assert_eq!(*overlays.poll_mark(), None, "new overlays start with none");
    *overlays.poll_mark() = Some((0.5, 7));
    let _ = overlays.poll(0.5, FIRST, true);
    assert_eq!(
        *overlays.poll_mark(),
        Some((0.5, 7)),
        "polls leave it alone"
    );
    let mut moved = Box::new(overlays);
    assert_eq!(*moved.poll_mark(), Some((0.5, 7)), "it moves with them");
}

#[test]
fn escape_goes_to_the_topmost_non_modal_popup_in_the_levels_subtree() {
    let mut overlays = Overlays::new();
    assert_eq!(overlays.escape(PAGE, 0.0), Escaped::Nothing);

    open(&mut overlays, "pop", PAGE, popover(), Opener::Press);
    assert_eq!(overlays.escape(within("pop"), 0.0), Escaped::Own);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Closed(vec![gone("pop", Opener::Press, CloseReason::Escape)])
    );
    assert_eq!(tree(&overlays), []);

    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Nothing,
        "a modal on top takes the key through its own dismissal"
    );
    assert_eq!(overlays.escape(within("settings"), 0.0), Escaped::Own);

    open(
        &mut overlays,
        "filters",
        within("settings"),
        popover(),
        ENTER,
    );
    open(&mut overlays, "ripe", within("filters"), popover(), ENTER);
    assert_eq!(
        overlays.escape(within("settings"), 0.0),
        Escaped::Closed(vec![gone("ripe", ENTER, CloseReason::Escape)])
    );
    assert_eq!(
        overlays.escape(within("settings"), 0.0),
        Escaped::Closed(vec![gone("filters", ENTER, CloseReason::Escape)])
    );
    assert_eq!(overlays.escape(within("settings"), 0.0), Escaped::Own);
    assert_eq!(tree(&overlays), [("settings", None)]);
}

#[test]
fn escape_beneath_a_non_modal_drawer_leaves_it_open_and_from_inside_is_its_own() {
    let mut overlays = Overlays::new();
    open(
        &mut overlays,
        "sheet",
        PAGE,
        drawer::policy(false),
        Opener::Press,
    );
    assert_eq!(overlays.escape(PAGE, 0.0), Escaped::Nothing);
    assert_eq!(overlays.escape(within("sheet"), 0.0), Escaped::Own);
    assert_eq!(tree(&overlays), [("sheet", None)]);

    open(&mut overlays, "filters", within("sheet"), popover(), ENTER);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Closed(vec![gone("filters", ENTER, CloseReason::Escape)]),
        "a popover open above it still closes"
    );
    assert_eq!(tree(&overlays), [("sheet", None)]);
}

#[test]
fn escape_passes_a_non_modal_drawer_on_top_and_closes_the_popup_opened_before_it() {
    let mut overlays = Overlays::new();
    let sheet = drawer::policy(false);
    open(&mut overlays, "card", PAGE, popover(), Opener::Press);
    open(&mut overlays, "sheet", PAGE, sheet, Opener::Programmatic);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Closed(vec![gone("card", Opener::Press, CloseReason::Escape)])
    );
    assert_eq!(overlays.escape(PAGE, 0.0), Escaped::Nothing);
    assert_eq!(tree(&overlays), [("sheet", None)]);

    open(&mut overlays, "card", PAGE, popover(), Opener::Press);
    open(&mut overlays, "filters", within("sheet"), popover(), ENTER);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Closed(vec![gone("filters", ENTER, CloseReason::Escape)]),
        "a popover in the drawer opened last"
    );
    assert_eq!(
        overlays.escape(within("sheet"), 0.0),
        Escaped::Own,
        "the drawer's own, from inside it"
    );

    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    assert_eq!(
        overlays.escape(PAGE, 0.0),
        Escaped::Nothing,
        "a modal on top keeps the key"
    );
}

#[test]
fn a_modal_that_escape_closes_only_from_inside_keeps_the_key_from_what_is_under_it() {
    let mut policy = dialog();
    let PopupPolicy::Modal { dismiss, .. } = &mut policy else {
        panic!("a dialog is modal");
    };
    dismiss.escape = Escape::DismissFromInside;
    let mut overlays = Overlays::new();
    open(&mut overlays, "card", PAGE, popover(), Opener::Press);
    open(&mut overlays, "settings", PAGE, policy, ENTER);
    assert_eq!(overlays.escape(PAGE, 0.0), Escaped::Nothing);
    assert!(overlays.is_open(PopupId("card")));
    assert_eq!(overlays.escape(within("settings"), 0.0), Escaped::Own);
}

#[test]
fn escape_on_the_page_passes_two_drawers_and_takes_the_popover_in_one_before_the_one_beneath() {
    let mut overlays = Overlays::new();
    let sheet = drawer::policy(false);
    open(&mut overlays, "card", PAGE, popover(), Opener::Press);
    open(&mut overlays, "left", PAGE, sheet, Opener::Programmatic);
    open(&mut overlays, "filters", within("left"), popover(), ENTER);
    open(&mut overlays, "right", PAGE, sheet, Opener::Programmatic);
    for (id, by) in [("filters", ENTER), ("card", Opener::Press)] {
        let closed = Escaped::Closed(vec![gone(id, by, CloseReason::Escape)]);
        assert_eq!(overlays.escape(PAGE, 0.0), closed);
    }
    assert_eq!(overlays.escape(PAGE, 0.0), Escaped::Nothing);
    assert_eq!(tree(&overlays), [("left", None), ("right", None)]);
}

#[test]
fn window_blur_closes_what_the_presets_say_children_first() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(&mut overlays, "fruit", within("settings"), select(), ENTER);
    assert_eq!(
        overlays.window_blur(0.0),
        [gone("fruit", ENTER, CloseReason::WindowBlur)]
    );
    assert_eq!(tree(&overlays), [("filters", None), ("settings", None)]);

    let menu = PopupPolicy::preset(PopupKind::Menu);
    open(&mut overlays, "menu", PAGE, menu, Opener::Press);
    open(
        &mut overlays,
        "hint",
        within("menu"),
        popover(),
        Opener::Press,
    );
    assert_eq!(
        overlays.window_blur(0.0),
        [
            gone("hint", Opener::Press, CloseReason::ParentClose),
            gone("menu", Opener::Press, CloseReason::WindowBlur),
        ]
    );
    assert_eq!(tree(&overlays), [("filters", None)]);
}

#[test]
fn an_input_in_a_frame_with_no_poll_reports_the_poll_missing() {
    let mut overlays = Overlays::new();
    let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    assert!(!overlays.poll_missing(), "the first frame's poll ran first");

    let _ = overlays.poll(1.0, FocusAt::Nothing, false);
    let popup = overlays.popup(PopupId("settings"), dialog());
    overlays.commit(PopupId("settings"), PAGE, popup.clone(), 1.0);
    assert!(!overlays.poll_missing(), "the frame's poll ran first");

    overlays.commit(PopupId("settings"), PAGE, popup, 1.016);
    assert!(overlays.poll_missing(), "a frame with no poll");
    let _ = overlays.poll(1.032, FocusAt::Nothing, false);
    assert!(!overlays.poll_missing(), "polling again clears it");

    let mut never_polled = Overlays::new();
    open(&mut never_polled, "settings", PAGE, dialog(), ENTER);
    let popup = never_polled.popup(PopupId("settings"), dialog());
    never_polled.commit(PopupId("settings"), PAGE, popup, 0.5);
    assert!(never_polled.poll_missing());
}

#[test]
fn the_window_can_gain_focus_before_the_first_poll() {
    let mut overlays = Overlays::new();
    assert_eq!(overlays.window_focus(true, 0.0), []);
    assert!(!overlays.poll_missing(), "nothing polled it yet");

    let _ = overlays.poll(1.0, FocusAt::Nothing, false);
    assert_eq!(overlays.window_focus(true, 1.0), []);
    assert!(!overlays.poll_missing(), "the frame's poll ran first");
    assert_eq!(overlays.window_focus(true, 2.0), []);
    assert!(overlays.poll_missing(), "a frame with no poll");
}

#[test]
fn every_library_input_checks_for_the_poll() {
    type InputAt = fn(&mut Overlays, f64);
    let site = Site {
        within: PAGE,
        tooltip: true,
    };
    let inputs: [(&str, InputAt); 10] = [
        ("set sites", |o, now| {
            let _ = o.set_sites(
                [(
                    "save",
                    Site {
                        within: PAGE,
                        tooltip: true,
                    },
                )],
                now,
            );
        }),
        ("tooltip hover", |o, now| {
            let _ = o.tooltip_hover(
                "save",
                PAGE,
                ui_behaviors::tooltip::TipPart::Trigger,
                true,
                now,
            );
        }),
        ("tooltip press", |o, now| {
            o.tooltip_pressed("save", now);
        }),
        ("escape", |o, now| {
            let _ = o.escape(PAGE, now);
        }),
        ("window blur", |o, now| {
            let _ = o.window_blur(now);
        }),
        ("pointer over", |o, now| {
            o.pointer_over(PopupId("pop"), true, now)
        }),
        ("heard key", |o, now| o.heard_key(PopupId("pop"), now)),
        ("press seen", |o, now| {
            o.press_seen(PopupId("pop"), None, now)
        }),
        ("entering", |o, now| o.entering(PopupId("pop"), now)),
        ("tick at", |o, now| o.tick_at(PopupId("pop"), None, now)),
    ];
    for (name, input) in inputs {
        let mut overlays = Overlays::new();
        let _ = overlays.set_sites([("save", site)], 0.0);
        let _ = overlays.poll(1.0, FocusAt::Nothing, false);
        input(&mut overlays, 1.0);
        assert!(!overlays.poll_missing(), "{name} in the poll's frame");
        input(&mut overlays, 2.0);
        assert!(overlays.poll_missing(), "{name} in a frame with no poll");
    }
}

fn built_in(level: Within) -> Site {
    Site {
        within: level,
        tooltip: false,
    }
}

#[test]
fn an_open_popup_follows_its_trigger_to_another_level() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    open(
        &mut overlays,
        "ripe",
        within("filters"),
        popover(),
        Opener::Press,
    );
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);

    let moved = overlays.set_sites(
        [
            ("filters", built_in(within("settings"))),
            ("ripe", built_in(within("filters"))),
            ("settings", built_in(PAGE)),
        ],
        0.0,
    );
    assert_eq!(moved, (None, true));
    assert_eq!(
        tree(&overlays),
        [
            ("settings", None),
            ("filters", Some("settings")),
            ("ripe", Some("filters")),
        ],
        "every parent still comes before its children"
    );
    assert_eq!(
        close(&mut overlays, "settings", dialog(), CloseReason::Escape),
        [
            gone("ripe", Opener::Press, CloseReason::ParentClose),
            gone("filters", Opener::Press, CloseReason::ParentClose),
        ]
        .map(cascaded),
        "the dialog's close takes the popover that moved into it"
    );
}

#[test]
fn a_subtree_that_moves_under_a_later_popup_keeps_escape_on_its_most_recent_popup() {
    let mut overlays = Overlays::new();
    let _ = overlays.set_sites([("moving", built_in(PAGE))], 0.0);
    open(&mut overlays, "moving", PAGE, popover(), Opener::Press);
    open(
        &mut overlays,
        "older",
        within("moving"),
        popover(),
        Opener::Press,
    );
    open(
        &mut overlays,
        "middle",
        within("moving"),
        popover(),
        Opener::Press,
    );
    open(
        &mut overlays,
        "newest",
        within("older"),
        popover(),
        Opener::Press,
    );
    open(&mut overlays, "destination", PAGE, popover(), Opener::Press);

    let _ = overlays.set_sites([("moving", built_in(within("destination")))], 1.0);
    assert_eq!(
        tree(&overlays),
        [
            ("destination", None),
            ("moving", Some("destination")),
            ("older", Some("moving")),
            ("middle", Some("moving")),
            ("newest", Some("older")),
        ],
        "the subtree keeps its open order after its new parent"
    );
    assert_eq!(
        overlays.escape(within("destination"), 1.0),
        Escaped::Closed(vec![gone("newest", Opener::Press, CloseReason::Escape)]),
        "Escape still closes the popup opened last"
    );
    open(
        &mut overlays,
        "latest",
        within("older"),
        popover(),
        Opener::Press,
    );
    let closed = close(&mut overlays, "destination", popover(), CloseReason::Escape);
    let parent_closed = |id| cascaded(gone(id, Opener::Press, CloseReason::ParentClose));
    assert_eq!(
        closed,
        ["latest", "middle", "older", "moving"].map(parent_closed),
        "the most recent first, each before its parent"
    );
    assert_eq!(tree(&overlays), []);
}

#[test]
fn a_popup_whose_trigger_moves_into_its_own_subtree_hangs_off_the_page() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "outer", PAGE, popover(), Opener::Press);
    open(
        &mut overlays,
        "inner",
        within("outer"),
        popover(),
        Opener::Press,
    );
    let _ = overlays.set_sites([("outer", built_in(within("inner")))], 0.0);
    assert_eq!(tree(&overlays), [("outer", None), ("inner", Some("outer"))]);
}

#[test]
fn a_subtree_moved_under_a_later_popup_and_back_leaves_escape_on_the_popup_opened_last() {
    let mut overlays = Overlays::new();
    let _ = overlays.set_sites([("moving", built_in(PAGE))], 0.0);
    open(&mut overlays, "outer", PAGE, popover(), Opener::Press);
    let moving = within("outer");
    open(&mut overlays, "moving", moving, popover(), Opener::Press);
    open(
        &mut overlays,
        "leaf",
        within("moving"),
        popover(),
        Opener::Press,
    );
    open(&mut overlays, "newer", PAGE, popover(), Opener::Press);
    let _ = overlays.set_sites([("moving", built_in(within("newer")))], 1.0);
    let _ = overlays.set_sites([("moving", built_in(PAGE))], 1.1);
    assert_eq!(
        overlays.escape(PAGE, 2.0),
        Escaped::Closed(vec![gone("newer", Opener::Press, CloseReason::Escape)]),
        "newer opened last, wherever moving went"
    );
}

#[test]
fn one_site_table_moves_a_parent_and_its_new_child_at_once() {
    let mut overlays = Overlays::new();
    let _ = overlays.set_sites([("a", built_in(PAGE)), ("b", built_in(within("a")))], 0.0);
    open(&mut overlays, "a", PAGE, popover(), Opener::Press);
    open(&mut overlays, "b", within("a"), popover(), Opener::Press);
    open(&mut overlays, "leaf", within("a"), popover(), Opener::Press);
    let swapped = [("a", built_in(within("b"))), ("b", built_in(PAGE))];
    let _ = overlays.set_sites(swapped, 1.0);
    assert_eq!(
        tree(&overlays),
        [("b", None), ("a", Some("b")), ("leaf", Some("a"))]
    );
    let closed = close(&mut overlays, "b", popover(), CloseReason::Escape);
    let parent_closed = |id| cascaded(gone(id, Opener::Press, CloseReason::ParentClose));
    assert_eq!(
        closed,
        ["leaf", "a"].map(parent_closed),
        "b took its subtree"
    );
    assert_eq!(tree(&overlays), []);

    open(&mut overlays, "a", PAGE, popover(), Opener::Press);
    open(&mut overlays, "b", PAGE, popover(), Opener::Press);
    let looped = [("a", built_in(within("b"))), ("b", built_in(within("a")))];
    let _ = overlays.set_sites(looped, 2.0);
    assert_eq!(
        tree(&overlays),
        [("a", None), ("b", Some("a"))],
        "a loop hangs its earliest opened popup off the page"
    );
}

#[test]
fn a_popup_whose_trigger_leaves_the_site_table_closes_with_its_children_once() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    open(
        &mut overlays,
        "ripe",
        within("filters"),
        popover(),
        Opener::Press,
    );
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    let both = [
        ("filters", built_in(PAGE)),
        ("ripe", built_in(within("filters"))),
    ];
    assert_eq!(overlays.set_sites(both, 0.0), (None, false));

    assert_eq!(overlays.set_sites([], 0.0), (None, true));
    assert_eq!(
        tree(&overlays),
        [("settings", None)],
        "the popover and the one open inside it closed, and a dialog never sited stays"
    );
    assert_eq!(
        overlays.set_sites([], 0.0),
        (None, false),
        "a repeat closes nothing"
    );

    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    assert_eq!(overlays.set_sites([], 0.0), (None, false));
    assert!(
        overlays.is_open(PopupId("filters")),
        "a popup opened while its trigger is out of the view keeps its level and stays"
    );
}

#[test]
fn a_site_table_replaces_the_last_one_and_the_same_table_changes_nothing() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(&mut overlays, "about", within("settings"), dialog(), ENTER);
    let table = [
        ("settings", built_in(PAGE)),
        ("fruit", built_in(within("settings"))),
    ];
    assert_eq!(overlays.set_sites(table, 0.0), (None, false));
    assert_eq!(overlays.set_sites(table, 0.0), (None, false));
    assert_eq!(overlays.site("fruit"), Some(built_in(within("settings"))));
    assert_eq!(
        tree(&overlays),
        [("settings", None), ("about", Some("settings"))],
        "a popup whose trigger the view doesn't build keeps its level"
    );

    assert_eq!(
        overlays.set_sites([("settings", built_in(PAGE))], 0.0),
        (None, false)
    );
    assert_eq!(overlays.site("fruit"), None, "a trigger left out is gone");
}

#[test]
fn a_trigger_built_in_a_popup_that_is_not_open_hangs_its_popup_off_the_page() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(
        &mut overlays,
        "filters",
        within("settings"),
        popover(),
        Opener::Press,
    );
    let _ = overlays.set_sites([("filters", built_in(within("closed")))], 0.0);
    assert_eq!(tree(&overlays), [("settings", None), ("filters", None)]);
}

#[test]
fn an_input_a_popup_inside_took_counts_for_the_popups_it_is_open_in() {
    type Input = fn(&mut Overlays);
    let inputs: [(&str, Input); 3] = [
        ("a pick that closed a list", |o| {
            close(o, "inner", select(), CloseReason::Selection);
        }),
        ("a key a popover's surface heard", |o| {
            close(o, "inner", select(), CloseReason::Escape);
            open(o, "inner", within("pop"), popover(), ENTER);
            let _ = o.poll(0.0, content("inner", "inner/first"), true);
            o.heard_key(PopupId("inner"), 0.0)
        }),
        ("a key heard two levels down, before both closed", |o| {
            open(o, "sub", within("inner"), select(), ENTER);
            let _ = o.poll(0.0, content("sub", "sub/row/1"), true);
            o.heard_key(PopupId("sub"), 0.0);
            let _ = o.window_blur(0.0);
        }),
    ];
    for (name, input) in inputs {
        let mut overlays = focused_popover();
        open(&mut overlays, "inner", within("pop"), select(), ENTER);
        let _ = overlays.poll(0.0, content("inner", "inner/row/1"), true);
        input(&mut overlays);
        let _ = overlays.poll(0.0, el("apply"), true);
        assert!(overlays.is_open(PopupId("pop")), "{name}");

        let _ = overlays.poll(0.0, el("after"), true);
        assert!(
            !overlays.is_open(PopupId("pop")),
            "{name}: the next move is judged afresh"
        );
    }
}

#[test]
fn focus_leaving_for_an_unkeyed_element_on_an_input_the_popup_saw_is_reported_once() {
    let mut overlays = focused_popover();
    overlays.heard_key(PopupId("pop"), 0.0);
    let polled = overlays.poll(0.0, FocusAt::Unkeyed, true);
    assert_eq!(polled.closed, [gone("pop", ENTER, CloseReason::FocusOut)]);
    assert_eq!(polled.unkeyed_focus, Some(PopupId("pop")));

    open(&mut overlays, "pop", PAGE, popover(), ENTER);
    let _ = overlays.poll(0.0, content("pop", "pop/first"), true);
    overlays.heard_key(PopupId("pop"), 0.0);
    let polled = overlays.poll(0.0, FocusAt::Unkeyed, true);
    assert_eq!(polled.closed.len(), 1);
    assert_eq!(polled.unkeyed_focus, None, "once per window");

    let mut overlays = focused_popover();
    let polled = overlays.poll(0.0, FocusAt::Unkeyed, false);
    assert_eq!(polled.closed.len(), 1);
    assert_eq!(polled.unkeyed_focus, None, "an input it never saw");
}

#[test]
fn a_ring_the_poll_takes_away_shows_no_tooltip_on_a_popovers_first_stop() {
    let first_stop_has_a_tooltip = [(
        "pop/first",
        Site {
            within: within("pop"),
            tooltip: true,
        },
    )];
    let mut overlays = Overlays::new();
    let _ = overlays.set_sites(first_stop_has_a_tooltip, 0.0);
    open(&mut overlays, "pop", PAGE, popover(), Opener::Press);
    let _ = overlays.poll(0.0, START, false);
    let landed = overlays.poll(0.0, FIRST, true);
    assert_eq!(landed.moves, [FocusMove::HideRing]);
    assert_eq!(landed.shown, None, "the replayed Tab's ring is about to go");
    let rested = overlays.poll(0.0, FIRST, false);
    assert_eq!((rested.shown, rested.closed.len()), (None, 0));
    assert_eq!(overlays.tooltip(), None);

    let mut overlays = Overlays::new();
    let _ = overlays.set_sites(first_stop_has_a_tooltip, 0.0);
    open(&mut overlays, "pop", PAGE, popover(), ENTER);
    let _ = overlays.poll(0.0, START, true);
    let landed = overlays.poll(0.0, FIRST, true);
    assert_eq!(landed.moves, []);
    assert!(landed.shown.is_some(), "a keyboard open keeps its ring");
}

#[test]
fn an_escape_that_cost_the_popup_its_focus_asks_for_focus_back_on_its_trigger() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    open(
        &mut overlays,
        "filters",
        within("settings"),
        popover(),
        ENTER,
    );

    let Escaped::Closed(closed) = overlays.escape_unfocused(within("settings"), 0.0) else {
        panic!("the popover above the dialog takes the Escape");
    };
    assert_eq!(
        closed,
        [Closed {
            plan: ReturnPlan {
                target: ReturnTarget::Trigger,
                visible: true,
            },
            ..gone("filters", ENTER, CloseReason::Escape)
        }]
    );
    assert_eq!(tree(&overlays), [("settings", None)]);
    assert_eq!(
        overlays.escape_unfocused(within("settings"), 0.0),
        Escaped::Own,
        "with nothing above it the dialog's own dismissal runs"
    );

    open(
        &mut overlays,
        "filters",
        within("settings"),
        popover(),
        ENTER,
    );
    assert_eq!(
        overlays.escape(within("settings"), 0.0),
        Escaped::Closed(vec![gone("filters", ENTER, CloseReason::Escape)]),
        "heard by a key handler, focus stays where it is"
    );
}

const EDIT: PopupId = PopupId("edit");

fn menu() -> PopupPolicy {
    PopupPolicy::preset(PopupKind::Menu)
}

fn poll(overlays: &mut Overlays, now: f64) -> Polled {
    overlays.poll(now, FocusAt::Nothing, false)
}

#[test]
fn a_popups_own_timer_rings_once_in_the_first_poll_at_or_after_it_is_due() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "edit", PAGE, menu(), ENTER);
    assert_eq!(overlays.ticks(EDIT), 0);
    assert_eq!(overlays.next_wake(), None);

    overlays.tick_at(EDIT, Some(1.1), 1.0);
    assert_eq!(overlays.next_wake(), Some(1.1));

    let early = poll(&mut overlays, 1.099);
    assert!(!early.ticked && !early.changed, "not at 99 ms");
    assert_eq!(early.wake, Some(1.1));
    assert_eq!(overlays.ticks(EDIT), 0);

    let due = poll(&mut overlays, 1.1);
    assert!(due.ticked && due.changed, "at 100 ms");
    assert_eq!(due.wake, None, "a rung timer is spent");
    assert_eq!(overlays.ticks(EDIT), 1);

    let after = poll(&mut overlays, 1.2);
    assert!(!after.ticked && !after.changed);
    assert_eq!(overlays.ticks(EDIT), 1);

    overlays.tick_at(EDIT, Some(1.5), 1.2);
    let late = poll(&mut overlays, 9.0);
    assert!(late.ticked, "a poll that comes late still rings it");
    assert_eq!(overlays.ticks(EDIT), 2);
}

#[test]
fn the_last_timer_a_popup_states_wins_and_none_cancels_it() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "edit", PAGE, menu(), ENTER);

    overlays.tick_at(EDIT, Some(1.1), 1.0);
    overlays.tick_at(EDIT, Some(1.4), 1.05);
    assert_eq!(overlays.next_wake(), Some(1.4));
    assert!(!poll(&mut overlays, 1.1).ticked);

    overlays.tick_at(EDIT, None, 1.2);
    assert_eq!(overlays.next_wake(), None);
    assert!(!poll(&mut overlays, 2.0).ticked);
    assert_eq!(overlays.ticks(EDIT), 0);
}

#[test]
fn a_popups_timer_and_its_count_die_with_the_open() {
    for takeover in [false, true] {
        let mut overlays = Overlays::new();
        open(&mut overlays, "edit", PAGE, menu(), ENTER);
        overlays.tick_at(EDIT, Some(1.1), 1.0);
        let _ = poll(&mut overlays, 1.1);
        overlays.tick_at(EDIT, Some(1.5), 1.1);
        assert_eq!(overlays.ticks(EDIT), 1);

        if takeover {
            open(&mut overlays, "settings", PAGE, dialog(), ENTER);
        } else {
            close(&mut overlays, "edit", menu(), CloseReason::Escape);
        }
        assert_eq!(overlays.ticks(EDIT), 0, "takeover {takeover}");
        assert_eq!(overlays.next_wake(), None);
        assert!(!poll(&mut overlays, 2.0).ticked);

        overlays.tick_at(EDIT, Some(2.5), 2.0);
        assert_eq!(overlays.next_wake(), None, "a closed popup keeps no timer");

        if takeover {
            close(&mut overlays, "settings", dialog(), CloseReason::Escape);
        }
        open(&mut overlays, "edit", PAGE, menu(), ENTER);
        assert_eq!(overlays.ticks(EDIT), 0, "the next open counts from nothing");
        assert!(!poll(&mut overlays, 3.0).ticked);
    }
}

#[test]
fn a_popup_that_hears_focus_moves_rings_once_for_each_new_rest_inside_its_surface() {
    const SHEET: PopupId = PopupId("sheet");
    let mut overlays = Overlays::new();
    open(&mut overlays, "sheet", PAGE, drawer::policy(true), ENTER);
    let ring = |overlays: &mut Overlays, now: f64, at: FocusAt<'_>, inside: bool| {
        let polled = overlays.poll_within(now, at, true, |id| inside && id == SHEET);
        (polled.ticked, polled.changed, overlays.ticks(SHEET))
    };
    let handle = content("sheet", "sheet/handle");
    let submit = content("sheet", "sheet/submit");

    assert_eq!(
        ring(&mut overlays, 0.1, handle, true),
        (false, false, 0),
        "not asked yet"
    );
    overlays.tick_on_focus_moves(SHEET);
    assert_eq!(
        ring(&mut overlays, 0.2, handle, true),
        (false, false, 0),
        "focus stayed"
    );
    assert_eq!(ring(&mut overlays, 0.3, submit, true), (true, true, 1));
    assert_eq!(ring(&mut overlays, 0.4, submit, true), (false, false, 1));
    assert_eq!(
        ring(&mut overlays, 0.5, el("page"), false),
        (false, false, 1),
        "outside"
    );
    assert_eq!(
        ring(&mut overlays, 0.6, submit, true),
        (true, true, 2),
        "back inside"
    );
    assert_eq!(
        ring(&mut overlays, 0.7, FocusAt::Unkeyed, true),
        (true, true, 3)
    );
    let unkeyed = ring(&mut overlays, 0.8, FocusAt::Unkeyed, true);
    assert_eq!(
        unkeyed,
        (false, false, 3),
        "two unkeyed elements read alike"
    );
    assert_eq!(
        ring(&mut overlays, 0.9, FocusAt::Nothing, false),
        (false, false, 3)
    );

    close(
        &mut overlays,
        "sheet",
        drawer::policy(true),
        CloseReason::Escape,
    );
    open(&mut overlays, "sheet", PAGE, drawer::policy(true), ENTER);
    assert_eq!(
        ring(&mut overlays, 1.0, submit, true),
        (false, false, 0),
        "asked per open"
    );
}

#[test]
fn the_next_wake_is_the_earliest_of_the_tooltips_timers_and_every_popups_own() {
    let mut overlays = Overlays::new();
    let site = Site {
        within: PAGE,
        tooltip: true,
    };
    let _ = overlays.set_sites([("save", site)], 0.0);
    open(&mut overlays, "edit", PAGE, popover(), ENTER);
    open(&mut overlays, "more", within("edit"), popover(), ENTER);

    let _ = overlays.tooltip_hover(
        "save",
        PAGE,
        ui_behaviors::tooltip::TipPart::Trigger,
        true,
        1.0,
    );
    let tooltip = overlays.next_wake().expect("the tooltip's open delay");
    assert!(tooltip > 1.0);

    overlays.tick_at(EDIT, Some(tooltip + 1.0), 1.0);
    assert_eq!(overlays.next_wake(), Some(tooltip));
    overlays.tick_at(PopupId("more"), Some(1.05), 1.0);
    assert_eq!(overlays.next_wake(), Some(1.05));

    let polled = poll(&mut overlays, 1.05);
    assert!(polled.ticked);
    assert_eq!(polled.wake, Some(tooltip));
    assert_eq!(overlays.ticks(PopupId("more")), 1);
    assert_eq!(overlays.ticks(EDIT), 0, "each popup rings its own");
}

#[test]
fn the_window_reads_as_focused_until_it_blurs_and_again_once_focus_is_back() {
    let combobox = PopupPolicy::preset(PopupKind::Combobox);
    let mut overlays = Overlays::new();
    assert!(overlays.window_focused());
    open(&mut overlays, "city", PAGE, combobox, Opener::Input);
    assert_eq!(
        overlays.window_focus(false, 0.0),
        [gone("city", Opener::Input, CloseReason::WindowBlur)],
        "losing focus is the window's blur"
    );
    assert!(!overlays.window_focused());
    assert_eq!(overlays.window_focus(true, 0.0), []);
    assert!(overlays.window_focused());
    assert_eq!(tree(&overlays), [], "focus coming back reopens nothing");
    let _ = overlays.window_blur(0.0);
    assert!(
        !overlays.window_focused(),
        "a blur reported on its own counts too"
    );
}

#[test]
fn a_widget_poll_that_never_runs_is_missed_at_the_second_window_poll() {
    const CITY: PopupId = PopupId("city");
    let combobox = PopupPolicy::preset(PopupKind::Combobox);
    let window_poll = |overlays: &mut Overlays, at| {
        let _ = overlays.poll(0.0, at, true);
    };
    type Closer = fn(&mut Overlays);
    let in_a_handler: [(&str, Closer); 3] = [
        ("its widget", |o| {
            close(
                o,
                "city",
                PopupPolicy::preset(PopupKind::Combobox),
                CloseReason::Escape,
            );
        }),
        ("window blur", |o| {
            let _ = o.window_blur(0.0);
        }),
        ("an edit while closed", |o| {
            close(
                o,
                "city",
                PopupPolicy::preset(PopupKind::Combobox),
                CloseReason::Escape,
            );
            o.polled(CITY);
            o.owes_poll(CITY, 0.0);
        }),
    ];
    for (name, closer) in in_a_handler {
        for registered in [true, false] {
            let mut overlays = Overlays::new();
            open(&mut overlays, "city", PAGE, combobox, Opener::Input);
            overlays.settled_by_poll(CITY);
            window_poll(&mut overlays, el("city"));
            closer(&mut overlays);
            assert_eq!(overlays.widget_poll_missing(), None, "{name}");
            window_poll(&mut overlays, el("city"));
            assert_eq!(
                overlays.widget_poll_missing(),
                None,
                "{name}: its poll runs after this window poll"
            );
            if registered {
                overlays.polled(CITY);
            }
            window_poll(&mut overlays, el("city"));
            let missing = (!registered).then_some(CITY);
            assert_eq!(overlays.widget_poll_missing(), missing, "{name}");
            overlays.polled(CITY);
            assert_eq!(overlays.widget_poll_missing(), None, "{name}: paid late");
        }
    }

    for registered in [true, false] {
        let mut overlays = Overlays::new();
        open(&mut overlays, "city", PAGE, combobox, Opener::Input);
        overlays.settled_by_poll(CITY);
        window_poll(&mut overlays, el("city"));
        window_poll(&mut overlays, el("elsewhere"));
        assert_eq!(
            tree(&overlays),
            [],
            "the window poll closed it on focus out"
        );
        if registered {
            overlays.polled(CITY);
        }
        window_poll(&mut overlays, el("elsewhere"));
        assert_eq!(
            overlays.widget_poll_missing(),
            (!registered).then_some(CITY),
            "a close the window poll made is owed to the poll right after it"
        );
    }
}

#[test]
fn only_a_popup_settled_by_its_own_poll_owes_one_and_a_repeated_edit_does_not_restart_the_wait() {
    const CITY: PopupId = PopupId("city");
    let mut overlays = Overlays::new();
    open(&mut overlays, "filters", PAGE, popover(), Opener::Press);
    close(&mut overlays, "filters", popover(), CloseReason::Escape);
    for _ in 0..3 {
        let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    }
    assert_eq!(overlays.widget_poll_missing(), None);

    overlays.settled_by_poll(CITY);
    for _ in 0..3 {
        let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    }
    assert_eq!(
        overlays.widget_poll_missing(),
        None,
        "a closed popup is marked for nothing"
    );

    for _ in 0..2 {
        overlays.owes_poll(CITY, 0.0);
        let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    }
    assert_eq!(
        overlays.widget_poll_missing(),
        Some(CITY),
        "an edit every frame is still one debt"
    );
    overlays.owes_poll(PopupId("airport"), 0.0);
    let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    let _ = overlays.poll(0.0, FocusAt::Nothing, false);
    assert_eq!(
        overlays.widget_poll_missing(),
        Some(PopupId("airport")),
        "the first by name of several"
    );
}

/// A press on popup `id`'s trigger or surface, `id` opening from `within`.
fn on(id: &'static str, within: Within) -> Option<Landing> {
    Some(Landing {
        popup: PopupId(id),
        within,
    })
}

fn outside(id: &'static str, opened_by: Opener, target: OutsideTarget, back: bool) -> Closed {
    Closed {
        overlay: Overlay::Popup(PopupId(id)),
        opened_by,
        reason: CloseReason::OutsidePress(target),
        plan: ReturnPlan {
            target: if back {
                ReturnTarget::Trigger
            } else {
                ReturnTarget::None
            },
            visible: false,
        },
    }
}

#[test]
fn a_press_outside_that_moves_no_focus_closes_a_popover_and_focus_goes_back() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), None, 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert_eq!(
        polled.closed,
        [outside("pop", ENTER, OutsideTarget::NonFocusable, true)],
        "focus was inside, so the press took none"
    );
    assert!(polled.changed);
    assert!(!overlays.is_open(PopupId("pop")));
}

#[test]
fn a_press_on_its_trigger_or_surface_keeps_it_open_and_is_judged_once() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), on("pop", PAGE), 1.0);
    overlays.press_seen(PopupId("pop"), on("pop", PAGE), 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert!(polled.closed.is_empty(), "both landed on it");
    let polled = overlays.poll(1.032, FIRST, false);
    assert!(polled.closed.is_empty(), "no press since the last poll");
    assert!(overlays.is_open(PopupId("pop")));
}

#[test]
fn a_press_outside_closes_it_after_one_inside_in_the_same_frame() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), on("pop", PAGE), 1.0);
    overlays.press_seen(PopupId("pop"), None, 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert_eq!(
        polled.closed,
        [outside("pop", ENTER, OutsideTarget::NonFocusable, true)],
        "the second press landed outside"
    );

    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), None, 1.0);
    overlays.press_seen(PopupId("pop"), on("pop", PAGE), 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert_eq!(
        polled.closed,
        [outside("pop", ENTER, OutsideTarget::NonFocusable, true)],
        "a press inside after it takes nothing back"
    );
}

#[test]
fn a_press_on_a_trigger_in_its_content_is_inside_whether_or_not_that_popup_is_open() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), on("menu", within("pop")), 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert!(
        polled.closed.is_empty(),
        "the closed menu's trigger is in its content"
    );
    overlays.press_seen(PopupId("pop"), on("menu", PAGE), 1.016);
    let polled = overlays.poll(1.032, FIRST, false);
    assert_eq!(
        polled.closed,
        [outside("pop", ENTER, OutsideTarget::NonFocusable, true)],
        "a trigger on the page is outside"
    );
}

#[test]
fn a_press_in_a_popover_open_inside_keeps_its_parent_and_one_on_the_parent_closes_the_child() {
    let mut overlays = focused_popover();
    open(
        &mut overlays,
        "sub",
        within("pop"),
        popover(),
        Opener::Press,
    );
    let _ = overlays.poll(1.0, FIRST, false);
    overlays.press_seen(PopupId("pop"), on("sub", within("pop")), 1.0);
    overlays.press_seen(PopupId("sub"), on("sub", within("pop")), 1.0);
    let polled = overlays.poll(1.016, FIRST, false);
    assert!(
        polled.closed.is_empty(),
        "inside the child is inside the parent"
    );
    assert_eq!(tree(&overlays), [("pop", None), ("sub", Some("pop"))]);

    overlays.press_seen(PopupId("sub"), on("pop", PAGE), 1.016);
    overlays.press_seen(PopupId("pop"), on("pop", PAGE), 1.016);
    let polled = overlays.poll(1.032, FIRST, false);
    assert_eq!(
        polled.closed,
        [outside(
            "sub",
            Opener::Press,
            OutsideTarget::Focusable,
            false
        )],
        "focus is in the parent, not the child, so it stays there"
    );
    assert_eq!(tree(&overlays), [("pop", None)]);
}

#[test]
fn focus_leaving_closes_first_and_moves_no_focus() {
    let mut overlays = focused_popover();
    let _ = overlays.poll(1.0, FIRST, true);
    overlays.press_seen(PopupId("pop"), None, 1.0);
    let polled = overlays.poll(1.016, el("page"), false);
    assert_eq!(
        polled.closed,
        [gone("pop", ENTER, CloseReason::FocusOut)],
        "the press went to what it focused"
    );
}

#[test]
fn a_modal_or_a_popup_without_focus_inside_takes_an_outside_press_its_own_way() {
    let mut overlays = Overlays::new();
    open(&mut overlays, "settings", PAGE, dialog(), ENTER);
    let _ = overlays.poll(1.0, el("settings/ok"), true);
    overlays.press_seen(PopupId("settings"), None, 1.0);
    let polled = overlays.poll(1.016, el("settings/ok"), true);
    assert!(
        polled.closed.is_empty(),
        "a modal's own dismissal handles it"
    );

    let mut overlays = Overlays::new();
    open(&mut overlays, "pop", PAGE, popover(), Opener::Press);
    let _ = overlays.poll(1.0, el("page"), false);
    overlays.press_seen(PopupId("pop"), None, 1.0);
    let polled = overlays.poll(1.016, el("page"), false);
    assert_eq!(
        polled.closed,
        [outside(
            "pop",
            Opener::Press,
            OutsideTarget::Focusable,
            false
        )],
        "focus was never inside, so it stays where it is"
    );
}
