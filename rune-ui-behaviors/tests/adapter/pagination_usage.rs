use crate::common;

use common::drive::{SHIFT, click, focus, focused, key, named, node, plain, rect, space, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, row, text};
use rune_ui_behaviors::Pagination;
use ui_behaviors::pagination::{GapSide, PageRange, PageStep};

struct App {
    page: usize,
    pages: usize,
    range: PageRange,
    disabled: bool,
    links: bool,
    /// The app keeps its page whatever the user presses.
    refuses: bool,
    /// The app shows only First, Previous, Next and Last when this is set.
    steps: bool,
    /// After a press the app has this many pages, as when a press loads fewer results.
    shrinks_to: Option<usize>,
    /// The end gap draws a focusable button.
    focusable_gap: bool,
    heard: Vec<usize>,
}

const APP: App = App {
    page: 1,
    pages: 10,
    range: PageRange {
        siblings: 1,
        boundaries: 1,
    },
    disabled: false,
    links: false,
    refuses: false,
    steps: true,
    shrinks_to: None,
    focusable_gap: false,
    heard: Vec::new(),
};

const SPARSE: PageRange = PageRange {
    siblings: 0,
    boundaries: 0,
};

const STEPS: [(PageStep, &str); 4] = [
    (PageStep::Last, "Last page"),
    (PageStep::First, "First page"),
    (PageStep::Next, "Next page"),
    (PageStep::Previous, "Previous page"),
];

fn cell(words: String) -> El {
    row().size(32.0, 24.0).center().child(text(words))
}

fn pagination(s: &App) -> Pagination<App> {
    let mut pagination = Pagination::new("results")
        .range(s.range)
        .list(|_| row().gap(4.0))
        .page(
            |_, page| format!("Page {page}"),
            |_, view| {
                cell(format!(
                    "{}{}{}",
                    view.page,
                    if view.current { " current" } else { "" },
                    if view.disabled { " off" } else { "" },
                ))
            },
        )
        .gap(|s: &App, side| {
            let gap = cell(match side {
                GapSide::Start => "start gap".to_owned(),
                GapSide::End => "end gap".to_owned(),
            });
            match s.focusable_gap && side == GapSide::End {
                true => gap.child(common::drive::button("gap-look").size(8.0, 24.0)),
                false => gap,
            }
        })
        .disabled(s.disabled)
        .on_change(|s: &mut App, page, _: &mut Tx| {
            s.heard.push(page);
            if !s.refuses {
                s.page = page;
            }
            if let Some(pages) = s.shrinks_to {
                s.pages = pages;
            }
        });
    let steps = STEPS.into_iter().filter(|_| s.steps);
    for (step, name) in steps {
        pagination = pagination.step(step, name, |_, view| {
            let off = if view.disabled { " off" } else { "" };
            cell(format!("{:?} to {}{off}", view.step, view.page))
        });
    }
    match s.links {
        true => pagination.href(|_, page| format!("https://example.com/?page={page}")),
        false => pagination,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col()
        .child(common::drive::button("before"))
        .child(pagination(s).view(s, cx, "Results pages", s.page, s.pages))
        .child(common::drive::button("after"))
}

fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (640.0, 320.0), Env::default());
    rt.frame(0.0);
    rt
}

/// What a reader finds in the list, one control to an item, such as "1" or "5 current".
fn read(rt: &Runtime<App>) -> Vec<String> {
    let nav = node(rt, "results");
    assert_eq!(
        (&nav["role"], &nav["name"]),
        (&"navigation".into(), &"Results pages".into())
    );
    let children = |node: &Value| {
        node["children"]
            .as_array()
            .map(<[_]>::to_vec)
            .unwrap_or_default()
    };
    let lists = children(&nav);
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0]["role"], "list");
    let items = children(&lists[0]).into_iter().map(|item| {
        assert_eq!(item["role"], "list-item");
        let controls = children(&item);
        assert_eq!(controls.len(), 1, "{item}");
        let control = &controls[0];
        let name = control["name"].as_str().expect("a name");
        let mut words = name.trim_start_matches("Page ").to_owned();
        if control["current"] == "page" {
            words += " current";
        }
        if states(control).contains(&"disabled") {
            words += " disabled";
        }
        words
    });
    items.collect()
}

/// What the list draws, gaps included.
fn drawn(rt: &Runtime<App>) -> Vec<String> {
    let elements = rt.elements().into_iter();
    elements.filter_map(|e| e.text).collect()
}

#[test]
fn it_reads_a_named_landmark_with_a_list_the_current_page_and_no_gap() {
    let rt = runtime(App { page: 5, ..APP });
    assert_eq!(
        read(&rt),
        [
            "First page",
            "Previous page",
            "1",
            "4",
            "5 current",
            "6",
            "10",
            "Next page",
            "Last page"
        ]
    );
    assert!(named(&rt.accessibility_json(), "start gap").is_empty());
}

#[test]
fn the_kit_draws_each_part_from_what_it_is_and_the_steps_go_around_the_pages() {
    let rt = runtime(App { page: 5, ..APP });
    assert_eq!(
        drawn(&rt),
        [
            "First to 1",
            "Previous to 4",
            "1",
            "start gap",
            "4",
            "5 current",
            "6",
            "end gap",
            "10",
            "Next to 6",
            "Last to 10"
        ]
    );
    let rt = runtime(App {
        page: 3,
        pages: 3,
        disabled: true,
        ..APP
    });
    assert_eq!(
        drawn(&rt),
        [
            "First to 1 off",
            "Previous to 2 off",
            "1 off",
            "2 off",
            "3 current off",
            "Next to 3 off",
            "Last to 3 off"
        ]
    );
}

#[test]
fn a_press_enter_space_and_an_assistive_click_go_to_the_page_and_focus_stays() {
    let mut rt = runtime(APP);
    click(&mut rt, "results/page/5");
    assert_eq!((rt.state.page, focused(&rt)), (5, "results/page/5".into()));
    focus(&mut rt, "results/page/4");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        (rt.state.page, focused(&rt)),
        (4, "results/page/4(ring)".into())
    );
    focus(&mut rt, "results/next");
    space(&mut rt);
    assert_eq!(
        (rt.state.page, focused(&rt)),
        (5, "results/next(ring)".into())
    );
    rt.accessibility_action("results/last", Ak::Click, None);
    rt.frame(common::FRAME);
    assert_eq!(rt.state.heard, [5, 4, 5, 10]);
}

#[test]
fn a_press_on_the_current_page_does_nothing() {
    let mut rt = runtime(App { page: 5, ..APP });
    click(&mut rt, "results/page/5");
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "results/page/5");
    assert!(rt.state.heard.is_empty());
}

#[test]
fn next_to_the_last_page_stays_focused_and_a_tab_stop_and_then_does_nothing() {
    let mut rt = runtime(App { page: 8, ..APP });
    focus(&mut rt, "results/next");
    for _ in 0..4 {
        plain(&mut rt, Key::Enter);
        assert_eq!(focused(&rt), "results/next(ring)");
    }
    assert_eq!(rt.state.heard, [9, 10]);
    assert_eq!(
        read(&rt),
        [
            "First page",
            "Previous page",
            "1",
            "6",
            "7",
            "8",
            "9",
            "10 current",
            "Next page disabled",
            "Last page disabled"
        ]
    );
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "results/last(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "results/next(ring)");
    click(&mut rt, "results/last");
    assert_eq!(focused(&rt), "results/last");
    assert_eq!(rt.state.heard, [9, 10]);
}

#[test]
fn without_full_keyboard_access_tab_passes_it_over_as_any_button() {
    for (full_keyboard_access, first_stop) in [(true, "before(ring)"), (false, "")] {
        let mut rt = runtime(APP);
        rt.set_full_keyboard_access(full_keyboard_access);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), first_stop);
        plain(&mut rt, Key::Tab);
        let reached = focused(&rt) == "results/first(ring)";
        assert_eq!(reached, full_keyboard_access, "{}", focused(&rt));
    }
}

#[test]
fn focus_on_a_page_that_a_press_takes_away_goes_to_the_current_page() {
    let mut rt = runtime(App {
        page: 7,
        range: PageRange {
            siblings: 1,
            boundaries: 0,
        },
        steps: false,
        shrinks_to: Some(4),
        ..APP
    });
    focus(&mut rt, "results/page/8");
    plain(&mut rt, Key::Enter);
    assert_eq!((rt.state.heard.as_slice(), rt.state.pages), (&[8][..], 4));
    assert!(read(&rt).contains(&"4 current".to_owned()));
    assert_eq!(focused(&rt), "results/page/4(ring)");
}

#[test]
fn focus_on_a_page_the_app_takes_away_goes_to_the_current_page() {
    let mut rt = runtime(App {
        page: 4,
        range: SPARSE,
        steps: false,
        ..APP
    });
    focus(&mut rt, "results/page/4");
    rt.update(|s, _| s.page = 7);
    rt.frame(common::FRAME);
    rt.frame(common::FRAME);
    assert_eq!(read(&rt), ["7 current"]);
    assert_eq!(focused(&rt), "results/page/7(ring)");
}

#[test]
fn a_gap_takes_no_focus_whatever_it_draws() {
    let mut rt = runtime(App {
        focusable_gap: true,
        ..APP
    });
    assert!(named(&rt.accessibility_json(), "gap-look").is_empty());
    focus(&mut rt, "results/page/5");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "results/page/10(ring)");
}

#[test]
fn a_held_return_goes_one_page() {
    let mut rt = runtime(APP);
    focus(&mut rt, "results/next");
    let enter = KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    };
    rt.key(enter.clone());
    rt.frame(common::FRAME);
    for _ in 0..3 {
        rt.repeat_key(enter.clone());
        rt.frame(common::FRAME);
    }
    assert_eq!(rt.state.heard, [2]);
}

#[test]
fn nothing_moves_as_the_page_does_and_the_new_list_lands_at_once() {
    let mut rt = runtime(APP);
    let around = ["results/list", "results/first", "results/previous"];
    let around = [around.as_slice(), &["results/next", "results/last"]].concat();
    let places = |rt: &Runtime<App>| -> Vec<_> { around.iter().map(|k| rect(rt, k)).collect() };
    let before = places(&rt);
    for page in 1..=10 {
        rt.update(move |s, _| s.page = page);
        rt.frame(common::FRAME);
        let at = places(&rt);
        assert_eq!(at, before, "page {page}");
        let current = rect(&rt, &format!("results/page/{page}"));
        // Each control and gap is 32 points wide with 4 between, after First and Previous.
        let slot = match page {
            1..=4 => page + 1,
            5 | 6 => 5,
            _ => page - 2,
        };
        assert_eq!(current[0], before[0][0] + 36.0 * slot as f32, "page {page}");
    }
}

#[test]
fn an_app_that_refuses_the_page_stays_on_its_own() {
    let mut rt = runtime(App {
        refuses: true,
        ..APP
    });
    click(&mut rt, "results/page/3");
    assert_eq!(rt.state.heard, [3]);
    assert!(read(&rt).contains(&"1 current".to_owned()));
}

#[test]
fn a_page_outside_the_range_shows_as_the_nearest_and_no_pages_as_one() {
    let rt = runtime(App { page: 99, ..APP });
    assert!(read(&rt).contains(&"10 current".to_owned()));
    let rt = runtime(App {
        page: 0,
        pages: 0,
        ..APP
    });
    assert_eq!(
        read(&rt),
        [
            "First page disabled",
            "Previous page disabled",
            "1 current",
            "Next page disabled",
            "Last page disabled"
        ]
    );
}

#[test]
fn a_disabled_pagination_reads_disabled_stays_in_the_tab_order_and_goes_nowhere() {
    let mut rt = runtime(App {
        page: 2,
        pages: 3,
        disabled: true,
        ..APP
    });
    assert_eq!(
        read(&rt),
        [
            "First page disabled",
            "Previous page disabled",
            "1 disabled",
            "2 current disabled",
            "3 disabled",
            "Next page disabled",
            "Last page disabled"
        ]
    );
    focus(&mut rt, "before");
    for part in [
        "first", "previous", "page/1", "page/2", "page/3", "next", "last",
    ] {
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), format!("results/{part}(ring)"));
        plain(&mut rt, Key::Enter);
        space(&mut rt);
    }
    click(&mut rt, "results/page/3");
    assert!(rt.state.heard.is_empty());
}

#[test]
fn with_href_each_control_is_a_link_that_rune_follows() {
    let mut rt = runtime(App {
        page: 9,
        links: true,
        ..APP
    });
    let url = |page: usize| format!("https://example.com/?page={page}");
    for (part, page) in [
        ("page/1", 1),
        ("page/9", 9),
        ("previous", 8),
        ("first", 1),
        ("next", 10),
    ] {
        let part = format!("results/{part}");
        assert_eq!(node(&rt, &part)["role"], "link", "{part}");
        click(&mut rt, &part);
        assert_eq!(rt.take_url_requests(), [url(page)], "{part}");
    }
    assert_eq!(node(&rt, "results/page/9")["current"], "page");
    assert!(rt.state.heard.is_empty(), "the app reads its route");
}

#[test]
fn a_link_at_its_end_has_no_url_keeps_focus_and_leaves_the_tab_order() {
    let mut rt = runtime(App {
        page: 9,
        links: true,
        ..APP
    });
    focus(&mut rt, "results/next");
    rt.update(|s, _| s.page = 10);
    rt.frame(common::FRAME);
    let next = node(&rt, "results/next");
    assert_eq!(next["role"], "link");
    assert!(states(&next).contains(&"disabled"));
    assert_eq!(focused(&rt), "results/next(ring)");
    plain(&mut rt, Key::Enter);
    assert!(rt.take_url_requests().is_empty());

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "results/page/10(ring)");
}

#[test]
fn a_step_added_again_replaces_the_first() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        Pagination::new("results")
            .step(PageStep::Next, "Next page", |_, _| cell("›".to_owned()))
            .step(PageStep::Next, "Older", |_, _| cell("›".to_owned()))
            .view(s, cx, "Results pages", s.page, s.pages)
    }
    let mut rt = Runtime::new(
        App { pages: 2, ..APP },
        view,
        (640.0, 320.0),
        Env::default(),
    );
    rt.frame(0.0);
    assert_eq!(read(&rt), ["1 current", "2", "Older"]);
}
