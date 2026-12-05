use rune::{Cx, El, Env, HasPopup, KeyEvent, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedNavItem, ExpectedNavLink, ExpectedNavTrigger, ExpectedOrientation, MissingSemantics,
    NavigationMenuPattern, Pattern, PatternError, PatternReport, check_pattern,
};
use rune_ui_behaviors::{
    Layer, NavItem, NavLink, NavPanel, NavTrigger, NavigationMenu, Window, window,
};
use ui_behaviors::navigation_menu::NavigationMenuPolicy;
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
}

struct App {
    overlays: Overlays,
    outside: usize,
    followed: &'static str,
    orientation: Orientation,
    rtl: bool,
    breaks: Break,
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
                _ => trigger,
            }
        })
        .link(|_, item| text(item.label.to_owned()).size(90.0, 24.0))
        .surface(move |_| match breaks {
            Break::PanelReadsAsAMenu => col().size(400.0, 200.0).role("menu"),
            _ => col().size(400.0, 200.0),
        })
        .on_follow(|s: &mut App, key, _: &mut Tx| s.followed = name_of(key))
}

fn links(s: &App, panel: &mut NavPanel<'_, App>, links: &[(&'static str, &'static str)]) -> El {
    let mut body = col();
    for (key, label) in links {
        body = body.child(panel.link(s, NavLink::new(key, label)));
    }
    body
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let items: Vec<NavItem<'_, App>> = vec![
        NavTrigger::new("products", "Products", |s: &App, _, panel| {
            links(s, panel, &PRODUCTS)
        })
        .into(),
        NavTrigger::new("resources", "Resources", |s: &App, _, panel| {
            links(s, panel, &RESOURCES)
        })
        .into(),
        NavLink::new("pricing", "Pricing").current(true).into(),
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
        orientation,
        rtl,
        breaks,
    };
    let mut rt = Runtime::new(app, view, (900.0, 760.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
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
    Pattern::NavigationMenu(Box::new(NavigationMenuPattern {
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
    }))
}

fn passes_but_for_the_current_page(result: Result<PatternReport, PatternError>) {
    let report = match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected every check to pass: {other:?}"),
    };
    let missing: Vec<(Option<&str>, MissingSemantics)> = (report.unsupported.iter())
        .map(|u| (u.node_key.as_deref(), u.semantics))
        .collect();
    assert_eq!(missing, [(Some("pricing"), MissingSemantics::CurrentPage)]);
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
    passes_but_for_the_current_page(result);
}

#[test]
fn a_bar_right_to_left_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Horizontal, true, Break::Nothing);
    let result = check_pattern(&mut rt, pattern(ExpectedOrientation::Horizontal, true));
    passes_but_for_the_current_page(result);
}

#[test]
fn a_vertical_bar_passes_the_navigation_menu_pattern() {
    let mut rt = runtime(Orientation::Vertical, false, Break::Nothing);
    let result = check_pattern(&mut rt, pattern(ExpectedOrientation::Vertical, false));
    passes_but_for_the_current_page(result);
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
