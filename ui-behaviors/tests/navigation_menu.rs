use std::cell::Cell;

use ui_behaviors::navigation_menu::{
    Bar, BarItem, ItemKind, NavPointer, NavigationMenuPolicy, REST, WARM_FOR,
};
use ui_behaviors::overlay::{
    Closed, Escaped, FocusAt, Landing, Overlay, Overlays, Part, PopupId, Site, Within,
};
use ui_behaviors::popup::{
    Change, CloseReason, Input, Opener, OpeningKey, OutsideTarget, PopupKind, PopupPolicy,
    ReturnPlan, ReturnTarget, TabMode,
};
use ui_behaviors::{Orientation, Point, Rect};

const PAGE: Within = Within::PAGE;
const DELAY: f64 = 0.4;
const CLOSE_DELAY: f64 = 0.4;
const POLICY: NavigationMenuPolicy = NavigationMenuPolicy {
    delay: DELAY,
    close_delay: CLOSE_DELAY,
    open_on_hover: true,
};
const SLACK: f64 = 0.01;
const PRODUCTS: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 80.0,
    h: 20.0,
};
const RESOURCES: Rect = Rect {
    x: 100.0,
    ..PRODUCTS
};
const PANEL: Rect = Rect {
    x: PRODUCTS.x,
    y: PRODUCTS.y + PRODUCTS.h + 4.0,
    w: 1000.0,
    h: 200.0,
};

fn trigger(key: &'static str) -> BarItem {
    BarItem {
        key,
        kind: ItemKind::Trigger { disabled: false },
        hidden: false,
    }
}

fn link(key: &'static str) -> BarItem {
    BarItem {
        key,
        kind: ItemKind::Link,
        hidden: false,
    }
}

fn bar(orientation: Orientation, policy: NavigationMenuPolicy) -> Bar {
    Bar {
        menu: "main",
        items: vec![trigger("products"), trigger("resources"), link("pricing")],
        orientation,
        policy,
    }
}

fn sites(overlays: &mut Overlays, keys: &[(&'static str, Within)]) {
    let sites = keys.iter().map(|(key, within)| {
        let site = Site {
            within: *within,
            tooltip: false,
        };
        (*key, site)
    });
    let _ = overlays.set_sites(sites, 0.0);
}

fn window_with(orientation: Orientation, policy: NavigationMenuPolicy) -> Overlays {
    let mut overlays = Overlays::new();
    sites(&mut overlays, &[("products", PAGE), ("resources", PAGE)]);
    assert!(!overlays.set_navigation_menus([bar(orientation, policy)], 0.0));
    overlays
}

fn window() -> Overlays {
    window_with(Orientation::Horizontal, POLICY)
}

fn inside(rect: Rect, dx: f64, dy: f64) -> (f64, f64) {
    (rect.x + dx, rect.y + dy)
}

fn middle(rect: Rect) -> (f64, f64) {
    inside(rect, rect.w / 2.0, rect.h / 2.0)
}

fn over(overlays: &mut Overlays, item: &'static str, (x, y): (f64, f64), now: f64) -> bool {
    let at = Point::new(x, y);
    overlays.navigation_pointer("main", NavPointer::Over { item, at }, now)
}

fn leave(overlays: &mut Overlays, item: &'static str, now: f64) {
    let _ = overlays.navigation_pointer("main", NavPointer::Left { item }, now);
}

fn in_panel(overlays: &mut Overlays, inside: bool, now: f64) {
    let _ = overlays.navigation_pointer("main", NavPointer::Panel(inside), now);
}

fn laid_out(overlays: &mut Overlays, now: f64) {
    let _ = overlays.navigation_pointer("main", NavPointer::PanelAt(PANEL), now);
}

fn shows(overlays: &Overlays) -> Option<&'static str> {
    overlays.navigation_menu("main")
}

fn el(key: &str) -> FocusAt<'_> {
    FocusAt::Element {
        key,
        part: Part::Other,
    }
}

fn in_content<'a>(trigger: &'a str, key: &'a str) -> FocusAt<'a> {
    FocusAt::Element {
        key,
        part: Part::Content(trigger),
    }
}

fn reasons(closed: &[Closed]) -> Vec<(Overlay, CloseReason)> {
    closed.iter().map(|c| (c.overlay, c.reason)).collect()
}

fn hovered_open(now: f64) -> Overlays {
    let mut overlays = window();
    assert!(!over(&mut overlays, "products", middle(PRODUCTS), now));
    let _ = overlays.poll(now + DELAY, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
    laid_out(&mut overlays, now + DELAY);
    overlays
}

fn pressed_open() -> Overlays {
    let mut overlays = window();
    let change = overlays.press_navigation("products", Opener::Press, 1.0);
    assert!(matches!(change, Some(Change::Opened { .. })), "{change:?}");
    overlays
}

#[test]
fn the_default_policy_is_vercels() {
    let policy = NavigationMenuPolicy::default();
    assert_eq!(policy.delay, 0.05);
    assert_eq!(policy.close_delay, 0.05);
    assert!(policy.open_on_hover);
    assert_eq!(WARM_FOR, 0.3);
    assert_eq!(REST, 0.3);
}

#[test]
fn resting_the_pointer_on_a_trigger_opens_its_panel_after_its_delay() {
    let mut overlays = window();
    assert!(!over(&mut overlays, "products", middle(PRODUCTS), 1.0));
    assert_eq!(overlays.next_wake(), Some(1.0 + DELAY));
    let polled = overlays.poll(1.0 + DELAY - SLACK, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
    assert!(!polled.changed);
    let polled = overlays.poll(1.0 + DELAY, el("before"), true);
    assert_eq!(shows(&overlays), Some("products"));
    assert!(polled.changed);
    assert_eq!(
        polled.moves,
        [],
        "opening on hover leaves focus where it was"
    );
    let policy = PopupPolicy::preset(PopupKind::NavigationMenu);
    let popup = overlays.popup(PopupId("products"), policy);
    assert!(matches!(
        popup.phase(),
        ui_behaviors::popup::Phase::Open { by: Opener::Hover }
    ));
}

#[test]
fn the_pointer_leaving_before_the_delay_opens_nothing() {
    let mut overlays = window();
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 1.0);
    leave(&mut overlays, "products", 1.2);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(1.0 + DELAY * 2.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
}

#[test]
fn moving_to_another_trigger_while_a_panel_is_open_switches_at_once() {
    let mut overlays = hovered_open(1.0);
    let now = 1.0 + DELAY + 0.1;
    leave(&mut overlays, "products", now);
    assert!(over(&mut overlays, "resources", middle(RESOURCES), now));
    assert_eq!(shows(&overlays), Some("resources"));
    assert!(!overlays.is_open(PopupId("products")));
}

#[test]
fn moving_along_the_bar_switches_where_the_safe_area_would_hold() {
    let mut overlays = hovered_open(1.0);
    let now = 1.0 + DELAY + 0.1;
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 70.0, 10.0), now);
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 78.0, 10.0), now);
    leave(&mut overlays, "products", now);
    assert!(over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 2.0, 12.0),
        now
    ));
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn crossing_another_trigger_on_the_way_down_keeps_the_panel_until_the_pointer_rests() {
    let mut overlays = hovered_open(1.0);
    let now = 1.0 + DELAY + 0.1;
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 78.0, 2.0), now);
    leave(&mut overlays, "products", now);
    assert!(!over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 10.0, 15.0),
        now
    ));
    assert_eq!(shows(&overlays), Some("products"));
    assert_eq!(overlays.next_wake(), Some(now + REST));
    let _ = overlays.poll(now + REST - SLACK, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
    let polled = overlays.poll(now + REST, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("resources"));
    assert!(polled.changed);
}

#[test]
fn a_crossing_holds_whether_the_host_reports_the_leave_or_the_arrival_first() {
    let mut overlays = hovered_open(1.0);
    let now = 1.0 + DELAY + 0.1;
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 78.0, 2.0), now);
    assert!(!over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 10.0, 15.0),
        now
    ));
    leave(&mut overlays, "products", now);
    assert_eq!(shows(&overlays), Some("products"));
    let _ = overlays.poll(now + REST, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn leaving_a_trigger_after_arriving_on_the_next_keeps_the_next_ones_wait() {
    let mut overlays = window();
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 1.0);
    let _ = over(&mut overlays, "resources", middle(RESOURCES), 1.1);
    leave(&mut overlays, "products", 1.1);
    let _ = overlays.poll(1.1 + DELAY, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn a_move_that_heads_away_from_the_panel_ends_the_crossing_and_switches() {
    let mut overlays = hovered_open(1.0);
    let now = 1.0 + DELAY + 0.1;
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 78.0, 2.0), now);
    leave(&mut overlays, "products", now);
    assert!(!over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 10.0, 15.0),
        now
    ));
    assert!(over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 30.0, 6.0),
        now + 0.01
    ));
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn the_pointer_leaving_a_panel_it_opened_closes_it_after_the_close_delay() {
    let mut overlays = hovered_open(1.0);
    let now = 2.0;
    leave(&mut overlays, "products", now);
    assert_eq!(overlays.next_wake(), Some(now + CLOSE_DELAY));
    let _ = overlays.poll(now + CLOSE_DELAY - SLACK, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
    let polled = overlays.poll(now + CLOSE_DELAY, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
    assert_eq!(
        reasons(&polled.closed),
        [(Overlay::Popup(PopupId("products")), CloseReason::HoverLeave)]
    );
}

#[test]
fn moving_the_pointer_into_the_panel_keeps_it() {
    let mut overlays = hovered_open(1.0);
    leave(&mut overlays, "products", 2.0);
    in_panel(&mut overlays, true, 2.1);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(2.0 + CLOSE_DELAY * 3.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
    in_panel(&mut overlays, false, 4.0);
    let _ = overlays.poll(4.0 + CLOSE_DELAY, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
}

#[test]
fn focus_in_the_panel_keeps_it_when_the_close_delay_runs_out() {
    let mut overlays = hovered_open(1.0);
    let link = in_content("products", "products/analytics");
    let _ = overlays.poll(1.9, link, true);
    leave(&mut overlays, "products", 2.0);
    let polled = overlays.poll(2.0 + CLOSE_DELAY, link, true);
    assert_eq!(shows(&overlays), Some("products"));
    assert_eq!(polled.closed, []);
    let _ = overlays.poll(4.0, link, true);
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn the_pointer_opens_at_once_within_the_warm_time_after_a_close() {
    let mut overlays = hovered_open(1.0);
    let closed_at = 2.0 + CLOSE_DELAY;
    leave(&mut overlays, "products", 2.0);
    let _ = overlays.poll(closed_at, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
    let early = closed_at + WARM_FOR - SLACK;
    assert!(over(&mut overlays, "resources", middle(RESOURCES), early));
    assert_eq!(shows(&overlays), Some("resources"));

    let mut cold = hovered_open(1.0);
    leave(&mut cold, "products", 2.0);
    let _ = cold.poll(closed_at, FocusAt::Nothing, false);
    let late = closed_at + WARM_FOR + SLACK;
    assert!(!over(&mut cold, "resources", middle(RESOURCES), late));
    assert_eq!(shows(&cold), None);
}

#[test]
fn with_hover_opening_off_the_pointer_opens_nothing_and_a_press_still_does() {
    let policy = NavigationMenuPolicy {
        open_on_hover: false,
        ..POLICY
    };
    let mut overlays = window_with(Orientation::Horizontal, policy);
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 1.0);
    assert_eq!(overlays.next_wake(), None);
    let _ = overlays.poll(3.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
    let change = overlays.press_navigation("products", Opener::Press, 3.0);
    assert!(matches!(change, Some(Change::Opened { .. })));
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn a_press_opens_a_panel_and_another_closes_it() {
    let mut overlays = pressed_open();
    let change = overlays.press_navigation("products", Opener::Press, 2.0);
    assert_eq!(
        change,
        Some(Change::Closed {
            opened_by: Opener::Press,
            reason: CloseReason::TriggerPress,
        })
    );
    assert_eq!(shows(&overlays), None);
}

#[test]
fn a_press_on_another_trigger_switches_panels() {
    let mut overlays = pressed_open();
    let change = overlays.press_navigation("resources", Opener::Keyboard(OpeningKey::Enter), 2.0);
    assert!(matches!(change, Some(Change::Opened { visible: true, .. })));
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn a_pointer_press_on_a_panel_the_pointer_opened_keeps_it_and_the_pointer_no_longer_closes_it() {
    let mut overlays = hovered_open(1.0);
    assert_eq!(
        overlays.press_navigation("products", Opener::Press, 1.5),
        None
    );
    assert_eq!(shows(&overlays), Some("products"));
    leave(&mut overlays, "products", 2.0);
    let _ = overlays.poll(2.0 + CLOSE_DELAY * 3.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn enter_on_a_trigger_the_pointer_opened_closes_it() {
    let mut overlays = hovered_open(1.0);
    let change = overlays.press_navigation("products", Opener::Keyboard(OpeningKey::Enter), 1.5);
    assert!(matches!(change, Some(Change::Closed { .. })));
    assert_eq!(shows(&overlays), None);
}

#[test]
fn a_key_or_the_app_opening_the_open_panel_keeps_it_from_the_pointer() {
    let mut overlays = hovered_open(1.0);
    let down = Opener::Keyboard(OpeningKey::Down);
    assert!(!overlays.open_navigation("products", down, 1.5));
    leave(&mut overlays, "products", 2.0);
    let _ = overlays.poll(2.0 + CLOSE_DELAY * 3.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));
    assert!(overlays.open_navigation("resources", Opener::Programmatic, 3.0));
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn a_press_outside_closes_the_panel_and_a_press_on_the_bar_does_not() {
    let mut overlays = pressed_open();
    let _ = overlays.poll(1.1, el("products"), false);
    let bar = Landing {
        popup: PopupId("products"),
        within: PAGE,
    };
    overlays.press_seen(PopupId("products"), Some(bar), 1.2);
    let polled = overlays.poll(1.2, el("pricing"), false);
    assert_eq!(shows(&overlays), Some("products"));
    assert_eq!(polled.closed, []);
    overlays.press_seen(PopupId("products"), None, 1.3);
    let polled = overlays.poll(1.3, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
    assert_eq!(
        reasons(&polled.closed),
        [(
            Overlay::Popup(PopupId("products")),
            CloseReason::OutsidePress(OutsideTarget::Focusable)
        )]
    );
}

#[test]
fn escape_closes_a_panel_the_pointer_opened_which_stays_closed_while_the_pointer_rests() {
    let mut overlays = hovered_open(1.0);
    let Escaped::Closed(closed) = overlays.escape(PAGE, 1.5) else {
        panic!("Escape closed nothing");
    };
    assert_eq!(
        reasons(&closed),
        [(Overlay::Popup(PopupId("products")), CloseReason::Escape)]
    );
    assert!(!over(
        &mut overlays,
        "products",
        inside(PRODUCTS, 43.0, 10.0),
        1.6
    ));
    let _ = overlays.poll(2.5, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
}

#[test]
fn escape_inside_a_panel_gives_focus_back_to_its_trigger() {
    let policy = PopupPolicy::preset(PopupKind::NavigationMenu);
    let plan = policy.return_plan(
        Opener::Keyboard(OpeningKey::Enter),
        CloseReason::Escape,
        true,
    );
    assert_eq!(
        plan,
        ReturnPlan {
            target: ReturnTarget::Trigger,
            visible: true,
        }
    );
    let link_press = policy.return_plan(Opener::Press, CloseReason::Selection, false);
    assert_eq!(link_press.target, ReturnTarget::UnlessMoved);
}

#[test]
fn focus_moving_between_the_bars_items_keeps_the_panel_and_leaving_the_menu_closes_it() {
    let mut overlays = pressed_open();
    let _ = overlays.poll(1.1, el("products"), true);
    let _ = overlays.poll(1.2, el("resources"), true);
    let polled = overlays.poll(1.3, el("pricing"), true);
    assert_eq!(polled.closed, []);
    assert_eq!(shows(&overlays), Some("products"));
    let polled = overlays.poll(1.4, el("before"), true);
    assert_eq!(shows(&overlays), None);
    assert_eq!(
        reasons(&polled.closed),
        [(Overlay::Popup(PopupId("products")), CloseReason::FocusOut)]
    );
}

#[test]
fn the_window_losing_focus_leaves_the_panel_open() {
    let mut overlays = pressed_open();
    assert_eq!(overlays.window_blur(1.5), []);
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn tab_is_the_hosts_and_focus_moving_through_the_panel_and_along_the_bar_keeps_it() {
    let policy = PopupPolicy::preset(PopupKind::NavigationMenu);
    assert_eq!(policy.tab_mode(), TabMode::Native);
    let mut overlays = window();
    let down = Opener::Keyboard(OpeningKey::Down);
    let _ = overlays.poll(1.0, el("products"), true);
    assert!(overlays.open_navigation("products", down, 1.0));
    for (now, at) in [
        (1.1, in_content("products", "products/analytics")),
        (1.2, in_content("products", "products/security")),
        (1.3, el("resources")),
        (1.4, in_content("products", "products/security")),
        (1.5, el("products")),
    ] {
        let polled = overlays.poll(now, at, true);
        assert_eq!(polled.moves, [], "{at:?}");
        assert_eq!(polled.closed, [], "{at:?}");
    }
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn focus_moving_to_another_control_outside_closes_a_panel_it_was_never_in() {
    let mut overlays = window();
    let _ = overlays.poll(0.5, el("after"), true);
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 1.0);
    let _ = overlays.poll(1.0 + DELAY, el("after"), true);
    assert_eq!(shows(&overlays), Some("products"));
    let polled = overlays.poll(1.5, el("after"), true);
    assert_eq!(polled.closed, [], "focus that stays keeps it");
    let polled = overlays.poll(1.6, el("outside"), true);
    assert_eq!(
        reasons(&polled.closed),
        [(Overlay::Popup(PopupId("products")), CloseReason::FocusOut)]
    );

    let mut overlays = window();
    let _ = overlays.poll(2.0, el("before"), true);
    assert!(overlays.open_navigation("products", Opener::Programmatic, 2.0));
    let polled = overlays.poll(2.1, el("menu-button"), false);
    assert_eq!(polled.closed, [], "focus moved as the app opened it");
    let polled = overlays.poll(2.2, FocusAt::Nothing, false);
    assert_eq!(polled.closed, [], "focus that goes nowhere lands nowhere");
    let polled = overlays.poll(2.3, el("outside"), true);
    assert_eq!(polled.closed.len(), 1);
}

/// The courses trigger of a menu nested in the resources panel, which the pointer opened at
/// 1.4, open by a press, with focus on one of its links. The pointer leaves at 2.0.
fn nested_and_focused() -> Overlays {
    let mut overlays = window();
    let learn = Within::popup(PopupId("resources"));
    sites(
        &mut overlays,
        &[("products", PAGE), ("resources", PAGE), ("courses", learn)],
    );
    let nested = Bar {
        menu: "learn",
        items: vec![trigger("courses"), link("tutorials")],
        orientation: Orientation::Horizontal,
        policy: POLICY,
    };
    let bars = [bar(Orientation::Horizontal, POLICY), nested];
    assert!(!overlays.set_navigation_menus(bars, 0.0));
    let _ = over(&mut overlays, "resources", middle(RESOURCES), 1.0);
    let _ = overlays.poll(1.0 + DELAY, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("resources"));
    let _ = overlays.press_navigation("courses", Opener::Press, 1.5);
    let _ = overlays.poll(1.6, in_content("courses", "courses/intro"), true);
    leave(&mut overlays, "resources", 2.0);
    overlays
}

#[test]
fn focus_in_a_nested_panel_holds_every_panel_around_it_when_the_close_delay_runs_out() {
    let mut overlays = nested_and_focused();
    let at = in_content("courses", "courses/intro");
    let polled = overlays.poll(2.0 + CLOSE_DELAY, at, true);
    assert_eq!(polled.closed, []);
    assert_eq!(shows(&overlays), Some("resources"));
    assert_eq!(overlays.navigation_menu("learn"), Some("courses"));

    let mut overlays = nested_and_focused();
    let in_courses = |id: PopupId| id == PopupId("courses");
    let polled = overlays.poll_within(2.0 + CLOSE_DELAY, at, true, in_courses);
    assert_eq!(
        polled.closed,
        [],
        "a host whose outer surface holds no nested one"
    );
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn moving_an_open_trigger_to_another_bar_keeps_the_panel_that_opened_last() {
    let mut overlays = Overlays::new();
    sites(&mut overlays, &[("products", PAGE), ("resources", PAGE)]);
    let bar_of = |menu, items| Bar {
        menu,
        items,
        orientation: Orientation::Horizontal,
        policy: POLICY,
    };
    let bars = [
        bar_of("main", vec![trigger("products")]),
        bar_of("second", vec![trigger("resources")]),
    ];
    assert!(!overlays.set_navigation_menus(bars, 0.0));
    assert!(overlays.open_navigation("products", Opener::Programmatic, 1.0));
    assert!(overlays.open_navigation("resources", Opener::Programmatic, 1.1));
    let moved = bar_of("second", vec![trigger("products"), trigger("resources")]);
    assert!(overlays.set_navigation_menus([moved], 2.0));
    let opened: Vec<PopupId> = overlays.opened().map(|(id, _)| id).collect();
    assert_eq!(opened, [PopupId("resources")]);
}

#[test]
fn the_delays_run_out_at_their_exact_length_counted_in_whole_milliseconds() {
    let mut overlays = window();
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 0.2);
    assert_eq!(
        overlays.next_wake(),
        Some(0.6),
        "0.2 + 0.4 in seconds is past 0.6"
    );
    let _ = overlays.poll(0.6, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("products"));

    let policy = NavigationMenuPolicy {
        delay: 0.1,
        ..POLICY
    };
    let mut overlays = window_with(Orientation::Horizontal, policy);
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 0.1);
    let _ = overlays.poll(0.2, FocusAt::Nothing, false);
    laid_out(&mut overlays, 0.2);
    leave(&mut overlays, "products", 0.2);
    let _ = overlays.poll(0.6, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None, "the close delay too");

    let mut overlays = hovered_open(0.0);
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 78.0, 2.0), 1.1);
    leave(&mut overlays, "products", 1.1);
    assert!(!over(
        &mut overlays,
        "resources",
        inside(RESOURCES, 10.0, 15.0),
        1.1
    ));
    let _ = overlays.poll(1.4, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), Some("resources"), "and the rest");
}

#[test]
fn the_warm_time_ends_at_exactly_warm_for_and_the_clock_going_back_is_never_warm() {
    for (reopen, opens_at) in [(2.0 + WARM_FOR, 2.7), (1.0, 1.4)] {
        let mut overlays = hovered_open(1.0);
        leave(&mut overlays, "products", 1.6);
        let _ = overlays.poll(2.0, FocusAt::Nothing, false);
        assert_eq!(shows(&overlays), None);
        assert!(!over(&mut overlays, "resources", middle(RESOURCES), reopen));
        assert_eq!(shows(&overlays), None, "{reopen}");
        assert_eq!(overlays.next_wake(), Some(opens_at));
    }
}

#[test]
fn a_poll_with_no_navigation_menu_asks_the_host_once_about_each_open_popup() {
    for popovers in [1, 4] {
        let mut overlays = Overlays::new();
        let keys = ["one", "two", "three", "four"];
        sites(&mut overlays, &keys.map(|key| (key, PAGE)));
        for key in &keys[..popovers] {
            let id = PopupId(key);
            let mut popup = overlays.popup(id, PopupPolicy::preset(PopupKind::Popover));
            let _ = popup.apply(Input::Open(Opener::Programmatic));
            let _ = overlays.commit(id, PAGE, popup, 0.0);
        }
        let asked = Cell::new(0);
        let _ = overlays.poll_within(1.0, el("outside"), false, |_| {
            asked.set(asked.get() + 1);
            false
        });
        assert_eq!(asked.get(), popovers);
    }
}

#[test]
fn a_disabled_trigger_opens_nothing_and_one_disabled_while_open_closes() {
    let mut overlays = pressed_open();
    let mut menu = bar(Orientation::Horizontal, POLICY);
    menu.items[0].kind = ItemKind::Trigger { disabled: true };
    assert!(overlays.set_navigation_menus([menu.clone()], 2.0));
    assert_eq!(shows(&overlays), None);
    assert_eq!(
        overlays.press_navigation("products", Opener::Press, 2.1),
        None
    );
    assert!(!overlays.open_navigation("products", Opener::Programmatic, 2.1));
    let _ = over(&mut overlays, "products", middle(PRODUCTS), 2.2);
    let _ = overlays.poll(3.0, FocusAt::Nothing, false);
    assert_eq!(shows(&overlays), None);
}

#[test]
fn a_trigger_that_leaves_the_bar_closes_its_panel() {
    let mut overlays = pressed_open();
    let mut menu = bar(Orientation::Horizontal, POLICY);
    menu.items[0].kind = ItemKind::Link;
    assert!(overlays.set_navigation_menus([menu], 2.0));
    assert!(!overlays.is_open(PopupId("products")));
}

#[test]
fn a_menu_in_a_panel_nests_closes_with_the_panel_it_is_in_and_takes_escape_first() {
    let mut overlays = window();
    let learn = Within::popup(PopupId("resources"));
    sites(
        &mut overlays,
        &[("products", PAGE), ("resources", PAGE), ("courses", learn)],
    );
    let nested = Bar {
        menu: "learn",
        items: vec![trigger("courses"), link("tutorials")],
        orientation: Orientation::Horizontal,
        policy: POLICY,
    };
    let bars = [bar(Orientation::Horizontal, POLICY), nested];
    assert!(!overlays.set_navigation_menus(bars, 0.0));
    let _ = overlays.press_navigation("resources", Opener::Press, 1.0);
    let _ = overlays.press_navigation("courses", Opener::Press, 1.1);
    assert_eq!(overlays.navigation_menu("learn"), Some("courses"));
    assert_eq!(overlays.navigation_menu_of("courses"), Some("learn"));
    let Escaped::Closed(closed) = overlays.escape(learn, 1.2) else {
        panic!("Escape closed nothing");
    };
    assert_eq!(
        reasons(&closed),
        [(Overlay::Popup(PopupId("courses")), CloseReason::Escape)]
    );
    assert_eq!(shows(&overlays), Some("resources"));

    let _ = overlays.press_navigation("courses", Opener::Press, 1.3);
    let _ = overlays.press_navigation("products", Opener::Press, 1.4);
    assert_eq!(overlays.navigation_menu("learn"), None);
    assert_eq!(shows(&overlays), Some("products"));
}

#[test]
fn a_vertical_bar_aims_beside_it_and_moves_along_it_up_and_down() {
    let mut overlays = window_with(Orientation::Vertical, POLICY);
    let resources = Rect {
        y: PRODUCTS.y + PRODUCTS.h + 10.0,
        ..PRODUCTS
    };
    let beside = Rect {
        x: PRODUCTS.x + PRODUCTS.w + 4.0,
        y: PRODUCTS.y,
        w: 200.0,
        h: 400.0,
    };
    let _ = overlays.press_navigation("products", Opener::Press, 1.0);
    let _ = overlays.navigation_pointer("main", NavPointer::PanelAt(beside), 1.0);
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 60.0, 19.0), 1.1);
    leave(&mut overlays, "products", 1.1);
    assert!(!over(
        &mut overlays,
        "resources",
        inside(resources, 75.0, 1.0),
        1.1
    ));
    assert_eq!(shows(&overlays), Some("products"));

    let mut overlays = window_with(Orientation::Vertical, POLICY);
    let _ = overlays.press_navigation("products", Opener::Press, 1.0);
    let _ = overlays.navigation_pointer("main", NavPointer::PanelAt(beside), 1.0);
    let _ = over(&mut overlays, "products", inside(PRODUCTS, 40.0, 18.0), 1.1);
    leave(&mut overlays, "products", 1.1);
    assert!(over(
        &mut overlays,
        "resources",
        inside(resources, 42.0, 2.0),
        1.1
    ));
    assert_eq!(shows(&overlays), Some("resources"));
}

#[test]
fn the_app_closing_a_panel_from_its_widget_goes_through_the_popup() {
    let mut overlays = pressed_open();
    let policy = PopupPolicy::preset(PopupKind::NavigationMenu);
    let mut popup = overlays.popup(PopupId("products"), policy);
    let change = popup.apply(Input::Close(CloseReason::Selection));
    assert!(matches!(change, Some(Change::Closed { .. })));
    let _ = overlays.commit(PopupId("products"), PAGE, popup, 2.0);
    assert_eq!(shows(&overlays), None);
    let _ = over(
        &mut overlays,
        "resources",
        (140.0, 10.0),
        2.0 + WARM_FOR - SLACK,
    );
    assert_eq!(shows(&overlays), Some("resources"), "a close warms the bar");
}
