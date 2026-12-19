use rune::{Current, Cx, El, Env, HasPopup, KeyEvent, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedNavItem, ExpectedNavLink, ExpectedNavTrigger, ExpectedOrientation,
    NavigationMenuPattern, Pattern, PatternError, PatternReport, check_pattern,
};
use rune_ui_behaviors::{
    Layer, NavItem, NavLink, NavPanel, NavTrigger, NavigationMenu, Window, window,
};
use ui_behaviors::navigation_menu::NavigationMenuPolicy;
use ui_behaviors::popup::Opener;
use ui_behaviors::{Orientation, Overlays};

const WINDOW: Window<App> = window!(App => overlays);
const DELAY: f64 = 0.4;
const CLOSE_DELAY: f64 = 0.4;
const PRODUCTS: [(&str, &str); 3] = [
    ("analytics", "Analytics"),
    ("engagement", "Engagement"),
    ("security", "Security"),
];
const RESOURCES: [(&str, &str); 2] = [("blog", "Blog"), ("guides", "Guides")];

#[derive(Clone, Copy, PartialEq)]
enum Break {
    Nothing,
    TriggerSaysItOpensAMenu,
    PanelReadsAsAMenu,
    LinksKeepTheMenuOpen,
    NoCurrentPage,
    BlogIsCurrentToo,
    /// No link is current, and the Products panel holds a progress list whose item is the
    /// current step.
    StepInAPanel,
    /// No link is current, and the Resources panel holds a group keyed as its Guides link that
    /// says it is the current page.
    GroupKeyedAsGuidesIsCurrent,
    /// No link is current, and the Products trigger says it is the current page.
    TriggerIsCurrent,
    /// The pointer resting on a trigger it crossed on its way to Products' panel switches to it
    /// after 60 ms, not 100.
    CrossingRestsSixtyMs,
}

struct App {
    overlays: Overlays,
    outside: usize,
    followed: &'static str,
    /// The key of the link to the page the app shows.
    page: &'static str,
    /// Following a link shows its page.
    routes: bool,
    orientation: Orientation,
    rtl: bool,
    breaks: Break,
    /// Seconds into the crossing at which [`Break::CrossingRestsSixtyMs`] switched.
    switched_after: Option<f64>,
}

fn name_of(key: &str) -> &'static str {
    let names = PRODUCTS
        .iter()
        .chain(&RESOURCES)
        .chain(&[("pricing", "Pricing")]);
    names
        .clone()
        .find(|(k, _)| *k == key)
        .map_or("", |(_, name)| name)
}

fn menu(s: &App) -> NavigationMenu<App> {
    let policy = NavigationMenuPolicy {
        delay: DELAY,
        close_delay: CLOSE_DELAY,
        open_on_hover: true,
    };
    let breaks = s.breaks;
    NavigationMenu::new("site", WINDOW)
        .orientation(s.orientation)
        .policy(policy)
        .transition(Transition::none())
        .close_on_select(breaks != Break::LinksKeepTheMenuOpen)
        .list(|_, orientation| match orientation {
            Orientation::Horizontal => row().gap(16.0),
            Orientation::Vertical => col().gap(8.0),
        })
        .trigger(move |_, item| {
            let trigger = text(item.label.to_owned()).size(90.0, 24.0);
            match breaks {
                Break::TriggerSaysItOpensAMenu => trigger.has_popup(HasPopup::Menu),
                Break::TriggerIsCurrent if item.key == "products" => trigger.current(Current::Page),
                _ => trigger,
            }
        })
        .link(|_, item| text(item.label.to_owned()).size(90.0, 24.0))
        .surface(move |_| match breaks {
            Break::PanelReadsAsAMenu => col().size(400.0, 200.0).role("menu"),
            _ => col().size(400.0, 200.0),
        })
        .on_follow(|s: &mut App, key, _: &mut Tx| {
            s.followed = name_of(key);
            if s.routes {
                s.page = key;
            }
        })
}

fn links(s: &App, panel: &mut NavPanel<'_, App>, links: &[(&'static str, &'static str)]) -> El {
    let mut body = col();
    let extra = |key: &str, role: &'static str, label: &str, current: Current| {
        let extra = el().key(key).role(role).label(label).size(90.0, 16.0);
        col().child(extra.current(current))
    };
    if s.breaks == Break::StepInAPanel && links == PRODUCTS {
        let step = extra("setup-profile", "listitem", "Set up profile", Current::Step);
        body = body.child(step.role("list").label("Setup progress"));
    }
    if s.breaks == Break::GroupKeyedAsGuidesIsCurrent && links == RESOURCES {
        body = body.child(extra("resources/guides", "group", "Guides", Current::Page));
    }
    for (key, label) in links {
        let current = s.page == *key || (s.breaks == Break::BlogIsCurrentToo && *key == "blog");
        body = body.child(panel.link(s, NavLink::new(key, label).current(current)));
    }
    body
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let no_current_link = matches!(
        s.breaks,
        Break::NoCurrentPage | Break::StepInAPanel | Break::TriggerIsCurrent
    );
    let items: Vec<NavItem<'_, App>> = vec![
        NavTrigger::new("products", "Products", |s: &App, _, panel| {
            links(s, panel, &PRODUCTS)
        })
        .into(),
        NavTrigger::new("resources", "Resources", |s: &App, _, panel| {
            links(s, panel, &RESOURCES)
        })
        .into(),
        NavLink::new("pricing", "Pricing")
            .current(s.page == "pricing" && !no_current_link)
            .into(),
    ];
    let bar = menu(s).view(s, cx, &mut layer, "Main", items);
    let button = |key: &str| {
        el().key(key)
            .role("button")
            .label(key)
            .focusable(true)
            .size(120.0, 24.0)
    };
    let page = col()
        .gap(20.0)
        .pl(60.0)
        .pr(60.0)
        .pt(20.0)
        .child(button("before"))
        .child(bar)
        .child(el().size(10.0, 260.0))
        .child(button("after"))
        .child(
            button("outside")
                .label(s.outside.to_string())
                .on_press(|s: &mut App| s.outside += 1),
        )
        .child(el().key("followed").role("status").label(s.followed))
        .child(el().key("away").size(120.0, 40.0));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime(orientation: Orientation, rtl: bool, breaks: Break) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        outside: 0,
        followed: "",
        page: "pricing",
        routes: false,
        orientation,
        rtl,
        breaks,
        switched_after: None,
    };
    let mut rt = Runtime::new(app, view, (900.0, 760.0), Env::default());
    rt.poll = Some(poll);
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let changed = WINDOW.poll(s, now, tx);
    let crossing = s.breaks == Break::CrossingRestsSixtyMs
        && s.switched_after.is_none()
        && s.overlays.navigation_menu("site") == Some("products");
    // The first wake due within 100 ms while Products shows is its crossing's rest.
    let Some(due) = (s.overlays.next_wake()).filter(|due| crossing && due - now <= 0.101) else {
        return changed;
    };
    let early = due - 0.04;
    if now < early {
        tx.wake_at(early);
        return changed;
    }
    if s.overlays.open_navigation("resources", Opener::Hover, now) {
        s.switched_after = Some(now - (due - 0.1));
        return true;
    }
    changed
}

fn link(key: &str, name: &str) -> ExpectedNavLink {
    ExpectedNavLink {
        key: key.into(),
        name: name.into(),
        current: false,
    }
}

fn trigger(key: &str, name: &str, links: &[(&str, &str)]) -> ExpectedNavItem {
    let links = links
        .iter()
        .map(|(link_key, name)| link(&format!("{key}/{link_key}"), name))
        .collect();
    ExpectedNavItem::Trigger(ExpectedNavTrigger {
        key: key.into(),
        name: name.into(),
        links,
    })
}

fn pattern(orientation: ExpectedOrientation, rtl: bool) -> Pattern {
    pattern_routing(orientation, rtl, false)
}

fn pattern_routing(orientation: ExpectedOrientation, rtl: bool, routes: bool) -> Pattern {
    let fixture = Box::new(NavigationMenuPattern {
        nav_key: "site".into(),
        name: "Main".into(),
        items: vec![
            trigger("products", "Products", &PRODUCTS),
            trigger("resources", "Resources", &RESOURCES),
            ExpectedNavItem::Link(ExpectedNavLink {
                current: true,
                ..link("pricing", "Pricing")
            }),
        ],
        before_key: "before".into(),
        after_key: "after".into(),
        away_key: "away".into(),
        outside_key: "outside".into(),
        followed_key: "followed".into(),
        delay: DELAY,
        close_delay: CLOSE_DELAY,
        orientation,
        rtl,
    });
    match routes {
        true => Pattern::RoutedNavigationMenu(fixture),
        false => Pattern::NavigationMenu(fixture),
    }
}

/// The fixture with the link keyed `current` as the current page, or none.
fn pattern_marking(current: Option<&str>) -> Pattern {
    let mut pattern = pattern(ExpectedOrientation::Horizontal, false);
    let Pattern::NavigationMenu(fixture) = &mut pattern else {
        unreachable!("the fixture doesn't route")
    };
    for item in &mut fixture.items {
        let links = match item {
            ExpectedNavItem::Trigger(trigger) => trigger.links.iter_mut().collect(),
            ExpectedNavItem::Link(link) => vec![link],
        };
        for link in links {
            link.current = current == Some(link.key.as_str());
        }
    }
    pattern
}

fn passes(result: Result<PatternReport, PatternError>) {
    let report = result.unwrap_or_else(|error| panic!("expected every check to pass: {error:?}"));
    assert!(report.assertions > 3000, "{} assertions", report.assertions);
}

fn failed_step(result: Result<PatternReport, PatternError>) -> String {
    match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected an assertion to fail: {other:?}"),
    }
}

#[test]
fn a_horizontal_bar_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::Nothing);
    let result = check_pattern(&mut rt, pattern(ExpectedOrientation::Horizontal, false));
    passes(result);
}

#[test]
fn a_bar_right_to_left_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Horizontal, true, Break::Nothing);
    let result = check_pattern(&mut rt, pattern(ExpectedOrientation::Horizontal, true));
    passes(result);
}

#[test]
fn a_vertical_bar_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Vertical, false, Break::Nothing);
    let result = check_pattern(&mut rt, pattern(ExpectedOrientation::Vertical, false));
    passes(result);
}

#[test]
fn a_bar_whose_links_show_their_pages_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::Nothing);
    rt.state.routes = true;
    let pattern = pattern_routing(ExpectedOrientation::Horizontal, false, true);
    passes(check_pattern(&mut rt, pattern));
}

#[test]
fn a_crossing_that_switches_after_60_ms_fails_just_short_of_the_rest() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::CrossingRestsSixtyMs);
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    let after = rt.state.switched_after.expect("the fixture switched early");
    assert!((0.06..0.09).contains(&after), "switched after {after} s");
    assert_eq!(
        step,
        "crossing, just short of a rest: products's expanded state"
    );
}

#[test]
fn a_bar_without_the_current_page_fails_at_rest() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::NoCurrentPage);
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert_eq!(
        step,
        "at rest on the stop before: what reads as the current page"
    );
}

#[test]
fn a_second_current_page_fails_once_its_panel_opens() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::BlogIsCurrentToo);
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert_eq!(
        step,
        "onto the second trigger: what reads as the current page"
    );
}

#[test]
fn a_current_step_inside_a_panel_passes() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::StepInAPanel);
    passes(check_pattern(&mut rt, pattern_marking(None)));
}

#[test]
fn a_page_marker_on_a_group_keyed_as_the_current_link_fails_once_its_panel_opens() {
    let mut rt = runtime(
        Orientation::Horizontal,
        false,
        Break::GroupKeyedAsGuidesIsCurrent,
    );
    rt.update(|s, _| s.page = "");
    rt.frame(1.0 / 60.0);
    let pattern = pattern_marking(Some("resources/guides"));
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert_eq!(
        step,
        "onto the second trigger: what reads as the current page"
    );
}

#[test]
fn a_trigger_that_says_it_is_the_current_page_fails_at_rest() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::TriggerIsCurrent);
    let step = failed_step(check_pattern(&mut rt, pattern_marking(None)));
    assert_eq!(
        step,
        "at rest on the stop before: what reads as the current page"
    );
}

#[test]
fn a_trigger_that_says_it_opens_a_menu_fails_at_rest() {
    let mut rt = runtime(
        Orientation::Horizontal,
        false,
        Break::TriggerSaysItOpensAMenu,
    );
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert_eq!(step, "at rest on the stop before: products's hasPopup");
}

#[test]
fn a_panel_that_reads_as_a_menu_fails_once_it_opens() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::PanelReadsAsAMenu);
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert_eq!(
        step,
        "after the delay, focus stays: nodes that read as a menu"
    );
}

#[test]
fn links_that_leave_the_menu_open_fail_to_close_it() {
    let mut rt = runtime(Orientation::Horizontal, false, Break::LinksKeepTheMenuOpen);
    let pattern = pattern(ExpectedOrientation::Horizontal, false);
    let step = failed_step(check_pattern(&mut rt, pattern));
    assert!(step.starts_with("Enter follows the link"), "{step}");
}
