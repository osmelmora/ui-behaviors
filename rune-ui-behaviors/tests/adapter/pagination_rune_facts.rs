use crate::common;

use common::drive::{SHIFT, center, click, focus, focused, has, key, node, plain, space, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Current, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, row};

/// What "next" is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Next {
    /// A button with a press handler.
    #[default]
    Button,
    /// The button reading disabled, its handler kept.
    Disabled,
    /// The button reading disabled with no handler.
    DisabledWithoutHandler,
    /// A link to the URL.
    Link(&'static str),
    /// A link with no URL, out of the Tab order, with a handler.
    LinkWithoutUrl,
}

#[derive(Default)]
struct S {
    pages: Vec<usize>,
    keyed_items: bool,
    current: usize,
    next: Next,
    /// What `next` becomes when its button is pressed.
    then: Option<Next>,
    /// How many presses the view each press came from had seen.
    pressed_from: Vec<usize>,
    default_presses: usize,
}

fn next(s: &S) -> El {
    let next = row()
        .key("next")
        .label("Next page")
        .size(40.0, 24.0)
        .center()
        .child(rune::text("›").size(40.0, 24.0))
        .focusable(true)
        .press_on_return();
    let built_at = s.pressed_from.len();
    let press = move |s: &mut S, _: &mut Tx| {
        s.pressed_from.push(built_at);
        s.next = s.then.unwrap_or(s.next);
    };
    match s.next {
        Next::Button => next.role("button").on_press(press),
        Next::Disabled => next.role("button").aria_disabled(true).on_press(press),
        Next::DisabledWithoutHandler => next.role("button").aria_disabled(true),
        Next::Link(url) => next.href(url),
        Next::LinkWithoutUrl => next
            .role("link")
            .aria_disabled(true)
            .tab_index(-1)
            .on_press(press),
    }
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let pages = s.pages.iter().map(|page| {
        let button = el()
            .key(format!("page/{page}"))
            .role("button")
            .label(format!("Page {page}"))
            .size(24.0, 24.0)
            .child(rune::text(page.to_string()))
            .focusable(true)
            .on_press(|_: &mut S, _: &mut Tx| {});
        let button = match s.current == *page {
            true => button.current(Current::Page),
            false => button,
        };
        let item = el().role("listitem").child(button);
        match s.keyed_items {
            true => item.key(format!("item/{page}")),
            false => item,
        }
    });
    let gap = el()
        .key("gap")
        .role("listitem")
        .a11y_hidden()
        .child(rune::text("…"));
    let stop = |key: &str| {
        el().key(key)
            .role("button")
            .label(key)
            .size(40.0, 24.0)
            .focusable(true)
    };
    let default = stop("default")
        .focusable(false)
        .default_button()
        .on_press(|s: &mut S| s.default_presses += 1);
    col()
        .instant_changes()
        .child(stop("before"))
        .child(row().key("list").role("list").children(pages).child(gap))
        .child(next(s))
        .child(stop("after"))
        .child(default)
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (640.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.frame(common::FRAME);
    rt
}

fn set(rt: &mut Runtime<S>, change: impl FnOnce(&mut S) + 'static) {
    rt.update(move |s, _| change(s));
    rt.frame(common::FRAME);
    rt.frame(common::FRAME);
}

#[test]
fn a_focused_page_keeps_focus_when_its_neighbors_change_if_its_item_is_keyed() {
    for keyed_items in [true, false] {
        let mut rt = runtime(S {
            pages: vec![1, 2, 3, 4, 5, 10],
            keyed_items,
            ..S::default()
        });
        focus(&mut rt, "page/5");
        set(&mut rt, |s| s.pages = vec![1, 4, 5, 6, 10]);
        let kept = focused(&rt) == "page/5(ring)";
        assert_eq!(kept, keyed_items, "{}", focused(&rt));
    }
}

#[test]
fn current_page_reads_on_a_button_and_a_hidden_item_adds_no_node() {
    let mut rt = runtime(S {
        pages: vec![1, 2],
        current: 1,
        ..S::default()
    });
    assert_eq!(node(&rt, "page/1")["current"], "page");
    assert!(node(&rt, "page/2")["current"].is_null());
    set(&mut rt, |s| s.current = 2);
    assert!(node(&rt, "page/1")["current"].is_null());
    assert_eq!(node(&rt, "page/2")["current"], "page");

    let list = node(&rt, "list");
    let items = list["children"].as_array().expect("items");
    let roles: Vec<_> = items.iter().map(|item| item["role"].clone()).collect();
    assert_eq!(roles, ["list-item", "list-item"]);
    assert!(!has(&rt, "gap"));
}

#[test]
fn a_button_that_turns_disabled_under_its_own_press_keeps_focus_and_its_tab_stop() {
    let mut rt = runtime(S {
        then: Some(Next::Disabled),
        ..S::default()
    });
    focus(&mut rt, "next");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.next, Next::Disabled);
    assert_eq!(focused(&rt), "next(ring)");
    let button = node(&rt, "next");
    assert!(states(&button).contains(&"disabled"));
    assert_eq!(button["actions"].to_string(), "[\"focus\"]");

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "next(ring)");
}

#[test]
fn a_disabled_button_takes_focus_from_a_press_and_without_a_press_handler_leaves_return() {
    for (next, default_presses) in [(Next::Disabled, 0), (Next::DisabledWithoutHandler, 1)] {
        let mut rt = runtime(S {
            next,
            ..S::default()
        });
        focus(&mut rt, "before");
        click(&mut rt, "next");
        assert_eq!(focused(&rt), "next", "{next:?}");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.default_presses, default_presses, "{next:?}");
    }
}

#[test]
fn a_link_that_loses_its_url_and_tab_stop_keeps_focus() {
    let mut rt = runtime(S {
        next: Next::Link("https://example.com/?page=10"),
        ..S::default()
    });
    focus(&mut rt, "next");
    set(&mut rt, |s| s.next = Next::LinkWithoutUrl);
    assert_eq!(focused(&rt), "next(ring)");
    assert_eq!(node(&rt, "next")["role"], "link");

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "before(ring)", "Tab passes it over");
}

#[test]
fn a_press_on_a_link_asks_for_its_url_which_no_reader_gets_and_for_no_relative_one() {
    for (url, opens) in [("https://example.com/?page=2", true), ("?page=2", false)] {
        let mut rt = runtime(S {
            next: Next::Link(url),
            ..S::default()
        });
        let link = node(&rt, "next");
        assert_eq!(
            (&link["role"], &link["url"]),
            (&"link".into(), &Value::Null)
        );
        let asked: &[&str] = if opens { &[url] } else { &[] };
        focus(&mut rt, "next");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.take_url_requests(), asked, "Enter: {url}");
        space(&mut rt);
        assert_eq!(rt.take_url_requests(), asked, "Space: {url}");
        click(&mut rt, "next");
        assert_eq!(rt.take_url_requests(), asked, "a pointer press: {url}");
        rt.accessibility_action("next", Ak::Click, None);
        rt.frame(common::FRAME);
        assert_eq!(rt.take_url_requests(), asked, "an assistive Click: {url}");
    }
}

#[test]
fn of_two_presses_before_a_draw_the_second_key_sees_the_first_and_the_second_pointer_press_not() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "next");
    for _ in 0..2 {
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
    }
    rt.frame(common::FRAME);
    assert_eq!(rt.state.pressed_from, [0, 1]);

    let mut rt = runtime(S::default());
    let (x, y) = center(&rt, "next");
    rt.pointer_move(x, y);
    rt.frame(common::FRAME);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    rt.frame(common::FRAME);
    assert_eq!(rt.state.pressed_from, [0, 0]);
}

#[test]
fn a_named_button_reads_no_words_it_draws_and_a_link_reads_those_its_name_lacks() {
    let read = |next: Next| {
        let rt = runtime(S {
            next,
            ..S::default()
        });
        node(&rt, "next")["children"][0]["name"].clone()
    };
    assert!(read(Next::Button).is_null());
    assert_eq!(read(Next::Link("https://example.com")), "›");
}
