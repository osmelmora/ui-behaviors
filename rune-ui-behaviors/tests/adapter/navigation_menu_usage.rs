use crate::common;

use common::drive::*;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Pick, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::{
    Dialog, HoverCard, Layer, NavItem, NavLink, NavPanel, NavTrigger, NavigationMenu, Placement,
    Popover, Tooltip, Window, window,
};
use ui_behaviors::navigation_menu::NavigationMenuPolicy;
use ui_behaviors::popup::{Input, Opener};
use ui_behaviors::{Orientation, Overlays};

const WINDOW: Window<App> = window!(App => overlays);
const DELAY: f64 = 0.4;
const CLOSE_DELAY: f64 = 0.4;

struct App {
    overlays: Overlays,
    followed: &'static str,
    /// The key of the link to the page the app shows.
    page: &'static str,
    outside: usize,
    orientation: Orientation,
    rtl: bool,
    nested: bool,
    through_popover: bool,
    keep_open: bool,
    resources_disabled: bool,
    resources_empty: bool,
    blog_hidden: bool,
    resources_last: bool,
    products_grow: bool,
    above: Above,
}

/// Another popup of the window, open over the panel: [`view_under`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Above {
    Dialog,
    Popover,
    HoverCard,
    Tooltip,
}

impl Default for App {
    fn default() -> Self {
        App {
            overlays: Overlays::new(),
            followed: "",
            page: "pricing",
            outside: 0,
            orientation: Orientation::Horizontal,
            rtl: false,
            nested: false,
            through_popover: false,
            keep_open: false,
            resources_disabled: false,
            resources_empty: false,
            blog_hidden: false,
            resources_last: false,
            products_grow: false,
            above: Above::Dialog,
        }
    }
}

fn menu(name: &'static str, orientation: Orientation) -> NavigationMenu<App> {
    let policy = NavigationMenuPolicy {
        delay: DELAY,
        close_delay: CLOSE_DELAY,
        open_on_hover: true,
    };
    NavigationMenu::new(name, WINDOW)
        .orientation(orientation)
        .policy(policy)
        .transition(Transition::none())
        .list(|_, orientation| match orientation {
            Orientation::Horizontal => row().gap(16.0),
            Orientation::Vertical => col().gap(8.0),
        })
        .trigger(|_, item| text(item.label.to_owned()).size(90.0, 24.0))
        .link(|_, item| text(item.label.to_owned()).size(90.0, 24.0))
        .surface(|_| col().size(400.0, 120.0))
        .on_follow(|s: &mut App, key, _: &mut Tx| s.followed = key)
}

fn links(s: &App, panel: &mut NavPanel<'_, App>, links: &[(&'static str, &'static str)]) -> El {
    let mut body = col();
    for (key, label) in links {
        let link = NavLink::new(key, label).current(s.page == *key);
        body = body.child(panel.link(s, link));
    }
    body
}

fn learn<'a>() -> Vec<NavItem<'a, App>> {
    vec![
        NavTrigger::new("courses", "Courses", |s: &App, _, panel| {
            links(s, panel, &[("intro", "Intro"), ("advanced", "Advanced")])
        })
        .into(),
        NavLink::new("tutorials", "Tutorials").into(),
    ]
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let (nested, through_popover) = (s.nested, s.through_popover);
    let items: Vec<NavItem<'_, App>> = vec![
        NavTrigger::new("products", "Products", |s: &App, _, panel| {
            let products = [
                ("analytics", "Analytics"),
                ("engagement", "Engagement"),
                ("security", "Security"),
            ];
            let body = links(s, panel, &products);
            match s.products_grow {
                true => body.key("products-body").grow(1.0),
                false => body,
            }
        })
        .into(),
        NavTrigger::new("resources", "Resources", move |s: &App, cx, panel| {
            if s.resources_empty {
                return text("No links");
            }
            let body = links(s, panel, &[("blog", "Blog"), ("guides", "Guides")]);
            let inner = menu("learn", Orientation::Horizontal);
            if nested {
                return body.child(inner.view(s, cx, panel.layer(), "Learn", learn()));
            }
            if !through_popover {
                return body;
            }
            let more = Popover::new("more", WINDOW)
                .transition(Transition::none())
                .surface(|_| col().size(300.0, 170.0));
            body.child(
                more.view(s, cx, "More", panel.layer(), |s, cx, inner_level| {
                    inner.view(s, cx, inner_level, "Learn", learn())
                }),
            )
        })
        .disabled(s.resources_disabled)
        .into(),
        NavLink::new("blog-top", "Blog")
            .hidden(s.blog_hidden || s.resources_last)
            .into(),
        NavLink::new("pricing", "Pricing")
            .current(s.page == "pricing")
            .close_on_select(!s.keep_open)
            .hidden(s.resources_last)
            .into(),
    ];
    let bar = menu("site", s.orientation).view(s, cx, &mut layer, "Main", items);
    let page = col()
        .gap(20.0)
        .pl(60.0)
        .pt(20.0)
        .child(button("before"))
        .child(bar)
        .child(el().size(10.0, 200.0))
        .child(button("after"))
        .child(button("outside").on_press(|s: &mut App| s.outside += 1))
        .child(el().key("away").size(120.0, 40.0));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

/// The products panel and `s.above`, whose trigger sits before the bar and whose surface opens
/// over the panel's first link.
fn view_under(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let products = NavTrigger::new("products", "Products", |s: &App, _, panel| {
        links(s, panel, &[("analytics", "Analytics")])
    });
    let bar = menu("site", Orientation::Horizontal).view(
        s,
        cx,
        &mut layer,
        "Main",
        vec![products.into()],
    );
    let surface = || col().size(300.0, 200.0);
    let action = || {
        button("other-action")
            .size(300.0, 200.0)
            .on_press(|s: &mut App| s.followed = "other")
    };
    let other = match s.above {
        Above::Dialog => Dialog::new("other", WINDOW)
            .transition(Transition::none())
            .trigger(|_, _| text("Other").size(120.0, 24.0))
            .surface(|_| col().size(860.0, 660.0))
            .view(s, cx, "Other", &mut layer, |_, _, level| {
                col().child(level.title(text("Other"))).child(action())
            }),
        Above::Popover => Popover::new("other", WINDOW)
            .transition(Transition::none())
            .trigger(|_, _| text("Other").size(120.0, 24.0))
            .surface(move |_| surface())
            .view(s, cx, "Other", &mut layer, move |_, _, _| action()),
        Above::HoverCard => HoverCard::new("card", WINDOW)
            .transition(Transition::none())
            .surface(move |_| surface())
            .view(
                s,
                cx,
                &mut layer,
                "other",
                button("other"),
                move |_, _, _| action(),
            ),
        Above::Tooltip => Tooltip::new(WINDOW)
            .content(|_| text("Other").size(300.0, 200.0))
            .placement(Placement::default())
            .transition(Transition::none())
            .view_without_press(s, &mut layer, "other", button("other")),
    };
    let page = row().gap(40.0).pl(20.0).pt(20.0).child(other).child(bar);
    layer.mount(page).expect("the layer mounts")
}

/// [`view_under`] with `above` open, and the panel opened after it.
fn runtime_under(above: Above) -> Runtime<App> {
    let mut rt = runtime_viewing(
        App {
            above,
            ..App::default()
        },
        view_under,
    );
    match above {
        Above::Dialog => rt.update(|s, tx| {
            let open = Input::Open(Opener::Programmatic);
            Dialog::new("other", WINDOW).dispatch(s, open, tx)
        }),
        Above::Popover => rt.update(|s, tx| {
            let open = Input::Open(Opener::Programmatic);
            Popover::new("other", WINDOW).dispatch(s, open, tx)
        }),
        Above::HoverCard => rt.update(|s, tx| HoverCard::new("card", WINDOW).open(s, "other", tx)),
        Above::Tooltip => focus(&mut rt, "other"),
    }
    settle(&mut rt);
    let site = menu("site", Orientation::Horizontal);
    rt.update(|s, tx| site.open(s, "products", tx));
    settle(&mut rt);
    assert_eq!(open_panel(&rt), Some("products"));
    rt
}

/// The middle of where the panel's first link and the element keyed `other` overlap.
fn overlap(rt: &Runtime<App>, other: &str) -> (f32, f32) {
    let [lx, ly, lw, lh] = rect(rt, "products/analytics");
    let [ox, oy, ow, oh] = rect(rt, other);
    let (left, right) = (lx.max(ox), (lx + lw).min(ox + ow));
    let (top, bottom) = (ly.max(oy), (ly + lh).min(oy + oh));
    assert!(
        left < right && top < bottom,
        "{other} covers part of the link"
    );
    ((left + right) / 2.0, (top + bottom) / 2.0)
}

/// The key of what draws at (`x`, `y`) on top, or with `interactive`, of what a press there
/// goes to.
fn top_at(rt: &Runtime<App>, x: f32, y: f32, interactive: bool) -> String {
    let pick = Pick::new().interactive(interactive);
    let top = rt.element_at_with(x, y, pick);
    top.map_or_else(String::new, |top| {
        top.key().unwrap_or(top.path()).to_owned()
    })
}

fn runtime_with(app: App) -> Runtime<App> {
    runtime_viewing(app, view)
}

fn runtime_viewing(app: App, view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (900.0, 700.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

fn runtime() -> Runtime<App> {
    runtime_with(App::default())
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..4 {
        rt.frame(FRAME);
    }
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    settle(rt);
}

fn shows(rt: &Runtime<App>, name: &str) -> bool {
    !named(&rt.accessibility_json(), name).is_empty()
}

fn open_panel(rt: &Runtime<App>) -> Option<&'static str> {
    rt.state.overlays.navigation_menu("site")
}

fn roles(node: &Value) -> Vec<String> {
    let children = node["children"].as_array().into_iter().flatten();
    children
        .map(|child| child["role"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn controls(rt: &Runtime<App>, key: &str) -> Vec<String> {
    let node = node(rt, key);
    let named = node["controls"].as_array().into_iter().flatten();
    named
        .filter_map(|k| k.as_str().map(str::to_owned))
        .collect()
}

fn expanded(rt: &Runtime<App>, key: &str) -> bool {
    states(&node(rt, key)).contains(&"expanded")
}

/// Each node that says it is current, with its key and how.
fn currents(node: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Some(how) = node["current"].as_str() {
        let key = node["key"].as_str().unwrap_or_default();
        found.push((key.to_owned(), how.to_owned()));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        found.extend(currents(child));
    }
    found
}

fn hover_open(rt: &mut Runtime<App>, key: &str) {
    hover(rt, key);
    wait(rt, DELAY + 0.05);
}

#[test]
fn the_bar_is_a_named_navigation_landmark_holding_a_list_of_its_items() {
    let rt = runtime();
    let bar = node(&rt, "site");
    assert_eq!(bar["role"], "navigation");
    assert_eq!(bar["name"], "Main");
    assert_eq!(roles(&bar), ["list"]);
    let list = &bar["children"][0];
    assert_eq!(roles(list), ["list-item"; 4]);
    let held: Vec<Vec<String>> = (list["children"].as_array().into_iter().flatten())
        .map(roles)
        .collect();
    assert_eq!(held, [["button"], ["button"], ["link"], ["link"]]);
    assert_eq!(node(&rt, "products")["name"], "Products");
    assert_eq!(node(&rt, "products")["hasPopup"], Value::Null);
    assert!(states(&node(&rt, "products")).contains(&"collapsed"));
    assert_eq!(controls(&rt, "products"), Vec::<String>::new());
}

#[test]
fn the_pointer_resting_on_a_trigger_opens_its_panel_below_it_and_the_trigger_controls_it() {
    let mut rt = runtime();
    hover(&mut rt, "products");
    wait(&mut rt, DELAY - 0.1);
    assert!(!shows(&rt, "Analytics"));
    wait(&mut rt, 0.15);
    assert!(shows(&rt, "Analytics"));
    assert!(expanded(&rt, "products"));
    let [panel] = controls(&rt, "products").try_into().expect("one panel");
    let [px, py, _, _] = rect(&rt, &panel);
    let [tx, ty, _, th] = rect(&rt, "products");
    assert_eq!(
        (px, py),
        (tx, ty + th + 4.0),
        "below the trigger, lined up with its start"
    );
    let panel_links = named(&node(&rt, &panel), "Analytics").len();
    assert_eq!(panel_links, 1);
}

#[test]
fn the_pointer_moving_to_another_trigger_switches_panels_at_once() {
    let mut rt = runtime();
    hover_open(&mut rt, "products");
    hover(&mut rt, "resources");
    rt.frame(FRAME);
    assert!(shows(&rt, "Blog"));
    assert!(!shows(&rt, "Analytics"));
    assert!(expanded(&rt, "resources") && !expanded(&rt, "products"));
}

#[test]
fn the_pointer_leaving_closes_a_panel_it_opened_after_the_close_delay() {
    let mut rt = runtime();
    hover_open(&mut rt, "products");
    hover(&mut rt, "away");
    wait(&mut rt, CLOSE_DELAY - 0.1);
    assert!(shows(&rt, "Analytics"));
    wait(&mut rt, 0.15);
    assert!(!shows(&rt, "Analytics"));
}

#[test]
fn a_press_toggles_a_panel_and_enter_opens_one_with_focus_staying_on_the_trigger() {
    let mut rt = runtime();
    click(&mut rt, "products");
    assert_eq!(open_panel(&rt), Some("products"));
    assert_eq!(focused(&rt), "products");
    click(&mut rt, "products");
    assert_eq!(open_panel(&rt), None);

    focus(&mut rt, "resources");
    plain(&mut rt, Key::Enter);
    assert_eq!(open_panel(&rt), Some("resources"));
    assert_eq!(focused(&rt), "resources(ring)");
    space(&mut rt);
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn tab_runs_from_the_open_trigger_through_its_panel_and_on_to_the_next_item() {
    let mut rt = runtime();
    focus(&mut rt, "products");
    plain(&mut rt, Key::Enter);
    let mut path = Vec::new();
    for _ in 0..4 {
        plain(&mut rt, Key::Tab);
        settle(&mut rt);
        path.push(focused(&rt));
    }
    assert_eq!(
        path,
        [
            "products/analytics(ring)",
            "products/engagement(ring)",
            "products/security(ring)",
            "resources(ring)",
        ]
    );
    assert_eq!(open_panel(&rt), Some("products"));
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(
        focused(&rt),
        "products/security(ring)",
        "Shift-Tab goes back in"
    );
    key(&mut rt, Key::Tab, SHIFT);
    key(&mut rt, Key::Tab, SHIFT);
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "products(ring)");
    assert_eq!(open_panel(&rt), Some("products"));
}

#[test]
fn tab_from_the_last_item_past_an_open_panel_leaves_the_bar_and_closes_the_panel() {
    let mut rt = runtime();
    focus(&mut rt, "resources");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "pricing");
    assert_eq!(open_panel(&rt), Some("resources"));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "after(ring)");
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn down_opens_a_panel_into_its_first_link_and_the_arrows_move_between_its_links() {
    let mut rt = runtime();
    focus(&mut rt, "products");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "products/analytics(ring)");
    let mut path = Vec::new();
    for k in [
        Key::Down,
        Key::Down,
        Key::Down,
        Key::Up,
        Key::Home,
        Key::End,
    ] {
        plain(&mut rt, k);
        path.push(focused(&rt));
    }
    assert_eq!(
        path,
        [
            "products/engagement(ring)",
            "products/security(ring)",
            "products/security(ring)",
            "products/engagement(ring)",
            "products/analytics(ring)",
            "products/security(ring)",
        ]
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(open_panel(&rt), None);
    assert_eq!(focused(&rt), "products(ring)", "Escape gives focus back");
}

#[test]
fn the_arrows_move_along_the_bar_mirrored_right_to_left_and_stop_at_its_ends() {
    for (orientation, rtl, next, previous) in [
        (Orientation::Horizontal, false, Key::Right, Key::Left),
        (Orientation::Horizontal, true, Key::Left, Key::Right),
        (Orientation::Vertical, false, Key::Down, Key::Up),
    ] {
        let mut rt = runtime_with(App {
            orientation,
            rtl,
            ..App::default()
        });
        focus(&mut rt, "products");
        let mut path = Vec::new();
        for k in [
            next.clone(),
            next.clone(),
            next.clone(),
            next.clone(),
            previous.clone(),
        ] {
            plain(&mut rt, k);
            path.push(focused(&rt));
        }
        plain(&mut rt, Key::Home);
        path.push(focused(&rt));
        assert_eq!(
            path,
            [
                "resources(ring)",
                "blog-top(ring)",
                "pricing(ring)",
                "pricing(ring)",
                "blog-top(ring)",
                "products(ring)",
            ],
            "{orientation:?}, rtl {rtl}"
        );
        assert_eq!(open_panel(&rt), None);
    }
}

#[test]
fn a_disabled_trigger_and_a_hidden_link_are_passed_over() {
    let mut rt = runtime_with(App {
        resources_disabled: true,
        blog_hidden: true,
        ..App::default()
    });
    assert!(node(&rt, "site").to_string().contains("Resources"));
    assert!(!has(&rt, "blog-top"));
    focus(&mut rt, "products");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "pricing(ring)");
    hover(&mut rt, "resources");
    wait(&mut rt, DELAY * 2.0);
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn following_a_link_tells_the_app_and_closes_the_panel_with_focus_back_on_its_trigger() {
    let mut rt = runtime();
    click(&mut rt, "products");
    click(&mut rt, "products/engagement");
    assert_eq!(rt.state.followed, "engagement");
    assert_eq!(open_panel(&rt), None);
    assert_eq!(focused(&rt), "products");

    focus(&mut rt, "products");
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.followed, "analytics");
    assert_eq!(open_panel(&rt), None);
    assert_eq!(focused(&rt), "products(ring)");
}

#[test]
fn the_link_to_the_page_the_app_shows_is_the_current_page_while_a_panel_shows_too() {
    let mut rt = runtime();
    let page = |key: &str| vec![(key.to_owned(), "page".to_owned())];
    assert_eq!(currents(&rt.accessibility_json()), page("pricing"));
    click(&mut rt, "products");
    assert_eq!(currents(&rt.accessibility_json()), page("pricing"));

    rt.update(|s, _| s.page = "engagement");
    settle(&mut rt);
    assert_eq!(open_panel(&rt), Some("products"));
    assert_eq!(
        currents(&rt.accessibility_json()),
        page("products/engagement")
    );
    assert_eq!(node(&rt, "products/engagement")["role"], "link");

    rt.update(|s, _| s.page = "");
    settle(&mut rt);
    assert_eq!(open_panel(&rt), Some("products"));
    assert_eq!(currents(&rt.accessibility_json()), []);
}

#[test]
fn a_link_of_the_bar_closes_the_open_panel_unless_it_keeps_the_menu_open() {
    let mut rt = runtime();
    click(&mut rt, "products");
    click(&mut rt, "pricing");
    assert_eq!(rt.state.followed, "pricing");
    assert_eq!(open_panel(&rt), None);
    assert_eq!(focused(&rt), "pricing");

    let mut rt = runtime_with(App {
        keep_open: true,
        ..App::default()
    });
    click(&mut rt, "products");
    click(&mut rt, "pricing");
    assert_eq!(rt.state.followed, "pricing");
    assert_eq!(open_panel(&rt), Some("products"));
}

#[test]
fn a_press_outside_closes_the_panel_and_reaches_what_it_landed_on() {
    let mut rt = runtime();
    click(&mut rt, "products");
    click(&mut rt, "outside");
    assert_eq!(rt.state.outside, 1);
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn a_menu_nested_in_a_panel_has_no_landmark_closes_first_on_escape_and_with_its_links() {
    let mut rt = runtime_with(App {
        nested: true,
        ..App::default()
    });
    click(&mut rt, "resources");
    click(&mut rt, "courses");
    assert!(shows(&rt, "Intro"));
    let landmarks = (named(&rt.accessibility_json(), "Learn").iter())
        .filter(|n| n["role"] == "navigation")
        .count();
    assert_eq!(landmarks, 0);
    plain(&mut rt, Key::Escape);
    assert!(!shows(&rt, "Intro"));
    assert!(shows(&rt, "Blog"));

    click(&mut rt, "courses");
    click(&mut rt, "courses/advanced");
    assert_eq!(rt.state.followed, "advanced");
    assert_eq!(rt.state.overlays.navigation_menu("learn"), None);
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn the_window_losing_focus_leaves_the_panel_open() {
    let mut rt = runtime();
    click(&mut rt, "products");
    rt.window_focus(false);
    rt.frame(FRAME);
    assert_eq!(open_panel(&rt), Some("products"));
}

#[test]
fn the_open_panel_and_its_links_read_inside_its_triggers_list_item() {
    let mut rt = runtime();
    click(&mut rt, "products");
    let bar = node(&rt, "site");
    let item = &bar["children"][0]["children"][0];
    assert_eq!(roles(item), ["button", "group"]);
    assert_eq!(named(item, "Analytics").len(), 1);
    assert_eq!(named(&rt.accessibility_json(), "Analytics").len(), 1);
}

#[test]
fn shift_tab_from_the_stop_after_the_bar_enters_the_panel_of_its_last_trigger() {
    let mut rt = runtime_with(App {
        resources_last: true,
        ..App::default()
    });
    focus(&mut rt, "after");
    hover_open(&mut rt, "resources");
    assert_eq!(open_panel(&rt), Some("resources"));
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "resources/guides(ring)");
}

#[test]
fn escape_on_another_item_of_the_bar_closes_the_panel_and_gives_focus_back_to_its_trigger() {
    let mut rt = runtime();
    focus(&mut rt, "products");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "pricing");
    plain(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(open_panel(&rt), None);
    assert_eq!(focused(&rt), "products(ring)");
}

#[test]
fn down_on_a_trigger_whose_panel_has_no_stops_opens_it_and_leaves_focus_on_the_trigger() {
    let mut rt = runtime_with(App {
        resources_empty: true,
        ..App::default()
    });
    focus(&mut rt, "resources");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(open_panel(&rt), Some("resources"));
    assert_eq!(focused(&rt), "resources(ring)");
}

#[test]
fn a_panel_whose_links_all_leave_stays_open_with_focus_on_its_trigger() {
    let mut rt = runtime();
    focus(&mut rt, "resources");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "resources/blog(ring)");
    rt.update(|s, _| s.resources_empty = true);
    settle(&mut rt);
    assert_eq!(open_panel(&rt), Some("resources"));
    assert_eq!(focused(&rt), "resources(ring)");
}

#[test]
fn focus_moving_between_two_controls_outside_closes_a_panel_the_pointer_opened() {
    let mut rt = runtime();
    focus(&mut rt, "after");
    hover_open(&mut rt, "products");
    assert_eq!(open_panel(&rt), Some("products"));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "outside(ring)");
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn focus_in_a_nested_panel_holds_both_panels_when_the_pointer_leaves() {
    let mut rt = runtime_with(App {
        nested: true,
        ..App::default()
    });
    hover_open(&mut rt, "resources");
    hover(&mut rt, "courses");
    focus(&mut rt, "courses");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "courses/intro(ring)");
    hover(&mut rt, "away");
    wait(&mut rt, CLOSE_DELAY + 0.1);
    assert_eq!(open_panel(&rt), Some("resources"));
    assert_eq!(rt.state.overlays.navigation_menu("learn"), Some("courses"));
    assert_eq!(focused(&rt), "courses/intro(ring)");
}

#[test]
fn a_menu_in_a_popover_in_a_panel_is_nested_and_its_links_close_every_menu_around_it() {
    let mut rt = runtime_with(App {
        through_popover: true,
        ..App::default()
    });
    click(&mut rt, "resources");
    click(&mut rt, "more");
    settle(&mut rt);
    let landmarks = (named(&rt.accessibility_json(), "Learn").iter())
        .filter(|n| n["role"] == "navigation")
        .count();
    assert_eq!(landmarks, 0);
    focus(&mut rt, "courses");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "courses/intro(ring)");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.followed, "intro");
    assert_eq!(rt.state.overlays.navigation_menu("learn"), None);
    assert_eq!(open_panel(&rt), None);
}

#[test]
fn a_dialog_open_over_the_panel_draws_above_it_and_takes_its_presses() {
    let rt = runtime_under(Above::Dialog);
    let (x, y) = overlap(&rt, "other-popup");
    let drawn = top_at(&rt, x, y, false);
    let pressed = top_at(&rt, x, y, true);
    assert!(!drawn.starts_with("products"), "{drawn}");
    assert!(!pressed.starts_with("products"), "{pressed}");
}

#[test]
fn a_popover_or_a_hover_card_open_over_the_panel_takes_the_press_where_they_overlap() {
    for above in [Above::Popover, Above::HoverCard] {
        let mut rt = runtime_under(above);
        let (x, y) = overlap(&rt, "other-action");
        assert_eq!(top_at(&rt, x, y, true), "other-action", "{above:?}");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.state.followed, "other", "{above:?}");
    }
}

#[test]
fn a_tooltip_over_the_panel_draws_above_it() {
    let rt = runtime_under(Above::Tooltip);
    assert_eq!(rt.state.overlays.tooltip(), Some("other"));
    let (x, y) = overlap(&rt, "other-tooltip");
    assert_eq!(top_at(&rt, x, y, false), "other-tooltip");
}

#[test]
fn content_that_grows_fills_the_panel_surface() {
    let mut rt = runtime_with(App {
        products_grow: true,
        ..App::default()
    });
    focus(&mut rt, "products");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "products/analytics(ring)");
    let [_, _, _, surface] = rect(&rt, "products-popup");
    let [_, _, _, body] = rect(&rt, "products-body");
    assert_eq!(body, surface);
}

#[test]
fn an_arrow_past_the_first_trigger_shows_the_ring_a_press_hid() {
    let mut rt = runtime();
    click(&mut rt, "products");
    assert_eq!(focused(&rt), "products");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "products(ring)");
}
