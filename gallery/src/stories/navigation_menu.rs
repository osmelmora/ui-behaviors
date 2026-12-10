use rune::{Cx, El, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedNavItem, ExpectedNavLink, ExpectedNavTrigger, ExpectedOrientation,
    NavigationMenuPattern, Pattern,
};
use rune_ui_behaviors::{
    Layer, NavItem, NavLink, NavPanel, NavTrigger, NavigationMenu, Window, window,
};
use ui_behaviors::navigation_menu::NavigationMenuPolicy;
use ui_behaviors::{Orientation, Overlays};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct NavigationMenuStory {
    overlays: Overlays,
    outside: usize,
    page: &'static str,
    orientation: Orientation,
    slot: Slot,
}

staged!(NavigationMenuStory);

const WINDOW: Window<NavigationMenuStory> = window!(NavigationMenuStory => overlays);

const POLICY: NavigationMenuPolicy = NavigationMenuPolicy {
    delay: 0.4,
    close_delay: 0.4,
    open_on_hover: true,
};
const _: () = assert!(
    POLICY.delay >= NavigationMenuPattern::SHORTEST_DELAY
        && POLICY.close_delay >= NavigationMenuPattern::SHORTEST_DELAY
);

const PRODUCTS: [(&str, &str); 3] = [
    ("analytics", "Analytics"),
    ("engagement", "Engagement"),
    ("security", "Security"),
];
const RESOURCES: [(&str, &str); 2] = [("blog", "Blog"), ("guides", "Guides")];

fn name_of(key: &str) -> &'static str {
    let mut links = PRODUCTS
        .iter()
        .chain(&RESOURCES)
        .chain(&[("pricing", "Pricing")]);
    links.find(|(k, _)| *k == key).map_or("", |(_, name)| name)
}

fn menu(p: Pal, orientation: Orientation) -> NavigationMenu<NavigationMenuStory> {
    NavigationMenu::new("site", WINDOW)
        .orientation(orientation)
        .policy(POLICY)
        .list(|_, orientation| match orientation {
            Orientation::Horizontal => row().gap(8.0).center_y(),
            Orientation::Vertical => col().gap(6.0),
        })
        .trigger(move |_, item| look::trigger(p, item.label, item.open, 130.0))
        .link(move |_, item| {
            let weight = if item.current {
                look::STRONG
            } else {
                look::BODY
            };
            row()
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(4.0)
                .hover(p.hover)
                .focus_ring(2.0, 1.0, p.accent)
                .child(text(item.label.to_owned()).font(weight).color(p.accent))
        })
        .surface(move |_| look::surface(p).w(360.0).padding(10.0))
        .on_follow(|s: &mut NavigationMenuStory, key, _: &mut Tx| s.page = name_of(key))
}

fn links(
    s: &NavigationMenuStory,
    panel: &mut NavPanel<'_, NavigationMenuStory>,
    links: &[(&'static str, &'static str)],
) -> El {
    let mut body = col().gap(2.0);
    for (key, name) in links {
        let link = NavLink::new(key, name).current(s.page == *name);
        body = body.child(panel.link(s, link));
    }
    body
}

fn view(s: &NavigationMenuStory, cx: &mut Cx<NavigationMenuStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let items: Vec<NavItem<'_, NavigationMenuStory>> = vec![
        NavTrigger::new(
            "products",
            "Products",
            |s: &NavigationMenuStory, _, panel| links(s, panel, &PRODUCTS),
        )
        .into(),
        NavTrigger::new(
            "resources",
            "Resources",
            |s: &NavigationMenuStory, _, panel| links(s, panel, &RESOURCES),
        )
        .into(),
        NavLink::new("pricing", "Pricing")
            .current(s.page == "Pricing")
            .into(),
    ];
    let bar = menu(p, s.orientation).view(s, cx, &mut layer, "Main", items);
    let page = look::page(p, "Navigation menu", "Resting the pointer on a trigger 0.4 s opens its panel, and moving to the other trigger switches at once. Enter, Space and a press toggle a panel, Down opens it into its first link, and Tab runs through the bar and the open panel.")
        .child(
            row()
                .gap(14.0)
                .center_y()
                .child(look::outside(p, s.outside, |s: &mut NavigationMenuStory| s.outside += 1).focusable(true))
                .child(look::readout(p, "followed", "Page", s.page))
                .child(el().key("away").w(120.0).h(30.0)),
        )
        .child(row().child(look::stop::<NavigationMenuStory>(p, "before", "Before")))
        .child(bar)
        .child(el().h(130.0))
        .child(row().child(look::stop::<NavigationMenuStory>(p, "after", "After")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut NavigationMenuStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn expected_trigger(key: &str, name: &str, links: &[(&str, &str)]) -> ExpectedNavItem {
    let links = (links.iter())
        .map(|(link, name)| ExpectedNavLink {
            key: format!("{key}/{link}"),
            name: (*name).into(),
            current: false,
        })
        .collect();
    ExpectedNavItem::Trigger(ExpectedNavTrigger {
        key: key.into(),
        name: name.into(),
        links,
    })
}

fn pattern(s: &NavigationMenuStory) -> Pattern {
    let orientation = match s.orientation {
        Orientation::Horizontal => ExpectedOrientation::Horizontal,
        Orientation::Vertical => ExpectedOrientation::Vertical,
    };
    Pattern::RoutedNavigationMenu(Box::new(NavigationMenuPattern {
        nav_key: "site".into(),
        name: "Main".into(),
        items: vec![
            expected_trigger("products", "Products", &PRODUCTS),
            expected_trigger("resources", "Resources", &RESOURCES),
            ExpectedNavItem::Link(ExpectedNavLink {
                key: "pricing".into(),
                name: "Pricing".into(),
                current: true,
            }),
        ],
        before_key: "before".into(),
        after_key: "after".into(),
        away_key: "away".into(),
        outside_key: "outside".into(),
        followed_key: "followed".into(),
        delay: POLICY.delay,
        close_delay: POLICY.close_delay,
        orientation,
        rtl: false,
    }))
}

const SITE: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Products"),
    Step::key(Press::Enter, "Enter opens its panel, focus stays"),
    Step::key(Press::Tab, "Tab moves into the panel"),
    Step::key(Press::Down, "Down moves to the next link"),
    Step::key(Press::Escape, "Escape closes it, focus back on Products"),
    Step::key(Press::Right, "Right moves to Resources"),
    Step::key(Press::Down, "Down opens its panel on Blog"),
    Step::key(Press::Tab, "Tab onto Guides"),
    Step::key(Press::Tab, "Tab past the panel onto Pricing"),
    Step::key(Press::Tab, "Shift Tab goes back into the panel").shift(),
];

const VERTICAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Products"),
    Step::key(Press::Down, "Down moves to Resources"),
    Step::key(Press::Right, "Right opens its panel on Blog"),
    Step::key(Press::Down, "Down moves to Guides"),
    Step::key(Press::Escape, "Escape closes it, focus back on Resources"),
    Step::key(Press::End, "End moves to Pricing"),
];

pub static DEF: Def<NavigationMenuStory> = Def {
    path: "Navigation/Navigation menu",
    init: || NavigationMenuStory {
        overlays: Overlays::new(),
        outside: 0,
        page: "Pricing",
        orientation: Orientation::Horizontal,
        slot: Slot::default(),
    },
    view,
    poll: Some(poll),
    size: (760.0, 620.0),
    widget: "site",
    variants: &[
        Variant {
            name: "Site",
            apply: |_| {},
            start: "before",
            script: SITE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| s.orientation = Orientation::Vertical,
            start: "before",
            script: VERTICAL,
            pattern: Some(pattern),
        },
    ],
};
