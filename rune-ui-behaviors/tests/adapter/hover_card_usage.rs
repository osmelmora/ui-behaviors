use crate::common;

use common::drive::*;
use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::{HoverCard, Layer, Popover, Window, window};
use ui_behaviors::Overlays;
use ui_behaviors::hover_card::HoverCardPolicy;
use ui_behaviors::overlay::PopupId;

const WINDOW: Window<App> = window!(App => overlays);

struct App {
    overlays: Overlays,
    with_card: bool,
    grace_card: &'static str,
    motion: Transition,
    followed: usize,
}

fn delay() -> f64 {
    HoverCardPolicy::default().delay
}

fn close_delay() -> f64 {
    HoverCardPolicy::default().close_delay
}

fn card() -> HoverCard<App> {
    named_card("profile", Transition::none())
}

fn named_card(name: &'static str, motion: Transition) -> HoverCard<App> {
    HoverCard::new(name, WINDOW)
        .transition(motion)
        .surface(|_| col().size(200.0, 80.0))
}

fn link(name: &str) -> El {
    el().role("link")
        .label(name)
        .size(80.0, 20.0)
        .on_press(|s: &mut App| s.followed += 1)
}

fn profile(inner: &Layer<App>, words: &'static str) -> El {
    col()
        .child(text(words))
        .child(button(&inner.key("profile")))
}

fn profile_with_posts(inner: &Layer<App>, words: &'static str) -> El {
    let posts = button(&inner.key("posts"))
        .on_press(|s: &mut App, tx: &mut Tx| card().open(s, "grace", tx))
        .press_on_return();
    profile(inner, words).child(posts)
}

fn people() -> Popover<App> {
    Popover::new("people", WINDOW)
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
        .surface(|_| col().size(160.0, 80.0))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let profile_card = || named_card("profile", s.motion);
    let ada = match s.with_card {
        true => profile_card().view(s, cx, &mut layer, "ada", link("@ada"), |_, _, inner| {
            profile_with_posts(inner, "Ada Lovelace")
        }),
        false => link("@ada").key("ada").focusable(true),
    };
    let grace_card = named_card(s.grace_card, s.motion);
    let grace = grace_card.view(s, cx, &mut layer, "grace", link("@grace"), |_, _, inner| {
        profile(inner, "Grace Hopper").child(button(&inner.key("page")))
    });
    let katherine = profile_card().view(
        s,
        cx,
        &mut layer,
        "katherine",
        link("@katherine"),
        |_, _, i| profile(i, "Katherine Johnson"),
    );
    let team = people().view(s, cx, "People", &mut layer, |s, cx, inner| {
        col().child(button(&inner.key("first"))).child(card().view(
            s,
            cx,
            inner,
            "lin",
            link("@lin"),
            |_, _, inner| profile(inner, "Lin Chen"),
        ))
    });
    let page = col()
        .gap(30.0)
        .pl(120.0)
        .child(button("before"))
        .child(ada)
        .child(el().size(10.0, 80.0))
        .child(grace)
        .child(el().size(10.0, 35.0))
        .child(katherine)
        .child(button("after"))
        .child(team)
        .child(el().size(10.0, 120.0))
        .child(el().key("away").size(120.0, 40.0))
        .child(button("ada/page").on_press(|s: &mut App, tx: &mut Tx| card().open(s, "ada", tx)));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime() -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        with_card: true,
        grace_card: "profile",
        motion: Transition::none(),
        followed: 0,
    };
    let mut rt = Runtime::new(app, view, (520.0, 860.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

fn shows(rt: &Runtime<App>, words: &str) -> bool {
    !named(&rt.accessibility_json(), words).is_empty()
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    settle(rt);
}

fn open_by_tab(rt: &mut Runtime<App>) {
    focus(rt, "before");
    plain(rt, Key::Tab);
    assert_eq!(focused(rt), "ada(ring)");
    wait(rt, delay() + 0.05);
    assert!(shows(rt, "Ada Lovelace"));
}

#[test]
fn the_app_opens_the_card_with_focus_where_it_is_and_the_pointer_never_closes_it() {
    let mut rt = runtime();
    focus(&mut rt, "before");
    rt.update(|s: &mut App, tx| card().open(s, "ada", tx));
    settle(&mut rt);
    assert!(shows(&rt, "Ada Lovelace"));
    assert_eq!(focused(&rt), "before(ring)");

    hover(&mut rt, "ada");
    hover(&mut rt, "away");
    wait(&mut rt, close_delay() * 3.0);
    assert!(shows(&rt, "Ada Lovelace"), "the app opened it");

    rt.update(|s: &mut App, tx| card().close(s, tx));
    settle(&mut rt);
    assert!(!shows(&rt, "Ada Lovelace"));
    assert_eq!(focused(&rt), "before(ring)", "focus outside the card stays");
}

#[test]
fn the_app_closing_the_card_with_focus_inside_gives_focus_back_to_its_link() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/profile(ring)");
    rt.update(|s: &mut App, tx| card().close(s, tx));
    settle(&mut rt);
    assert!(!shows(&rt, "Ada Lovelace"));
    assert_eq!(focused(&rt), "ada(ring)");
}

#[test]
fn shift_tab_from_the_link_of_an_open_card_closes_it_and_goes_back() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "before(ring)");
    assert!(!shows(&rt, "Ada Lovelace"));
}

#[test]
fn a_link_built_without_its_card_closes_the_open_card_and_still_follows() {
    let mut rt = runtime();
    hover(&mut rt, "ada");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Ada Lovelace"));

    rt.update(|s: &mut App, _| s.with_card = false);
    settle(&mut rt);
    assert!(!shows(&rt, "Ada Lovelace"));
    click(&mut rt, "ada");
    assert_eq!(rt.state.followed, 1);
    hover(&mut rt, "away");
    hover(&mut rt, "ada");
    wait(&mut rt, delay() * 2.0);
    assert!(!shows(&rt, "Ada Lovelace"));
}

#[test]
fn a_card_whose_link_sits_in_a_popover_nests_in_it_and_escape_closes_the_card_first() {
    let mut rt = runtime();
    focus(&mut rt, "people");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(focused(&rt), "people/first(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "lin(ring)");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Lin Chen"));
    assert!(
        has(&rt, "people-popup"),
        "focus on the link keeps the popover"
    );

    plain(&mut rt, Key::Escape);
    assert!(!shows(&rt, "Lin Chen"));
    assert!(has(&rt, "people-popup"));
    assert_eq!(focused(&rt), "lin(ring)");
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "people-popup"));
    assert_eq!(focused(&rt), "people(ring)");
}

#[test]
fn closing_the_popover_closes_the_card_open_inside_it() {
    let mut rt = runtime();
    click(&mut rt, "people");
    hover(&mut rt, "lin");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Lin Chen"));
    click(&mut rt, "people");
    assert!(!has(&rt, "people-popup"));
    assert!(!shows(&rt, "Lin Chen"));
}

#[test]
fn escape_keeps_the_card_closed_when_a_pointer_delay_was_running() {
    let mut rt = runtime();
    focus(&mut rt, "ada");
    wait(&mut rt, delay() / 2.0);
    hover(&mut rt, "ada");
    wait(&mut rt, delay() * 0.75);
    assert!(shows(&rt, "Ada Lovelace"));
    plain(&mut rt, Key::Escape);
    assert!(!shows(&rt, "Ada Lovelace"));
    wait(&mut rt, delay());
    assert!(
        !shows(&rt, "Ada Lovelace"),
        "the open the pointer waited for is gone"
    );
}

#[test]
fn escape_inside_the_card_leaves_it_closed_until_focus_leaves_the_link_and_comes_back() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/profile(ring)");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "ada(ring)");
    wait(&mut rt, delay() * 2.0);
    assert!(!shows(&rt, "Ada Lovelace"));

    key(&mut rt, Key::Tab, SHIFT);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada(ring)");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Ada Lovelace"));
}

#[test]
fn tab_between_two_links_of_the_card_moves_it_there_at_once_both_ways() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "grace(ring)");
    assert!(shows(&rt, "Grace Hopper"));
    assert!(!shows(&rt, "Ada Lovelace"));

    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "ada(ring)");
    assert!(shows(&rt, "Ada Lovelace"));
    assert!(!shows(&rt, "Grace Hopper"));
}

#[test]
fn the_pointer_moving_the_card_keeps_focus_inside_it() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/profile(ring)");
    hover(&mut rt, "grace");
    settle(&mut rt);
    assert!(shows(&rt, "Grace Hopper"));
    assert_eq!(focused(&rt), "grace/profile(ring)");
    wait(&mut rt, delay() * 2.0);
    assert!(shows(&rt, "Grace Hopper"), "focus never went back to ada");

    hover(&mut rt, "ada");
    settle(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    hover(&mut rt, "grace");
    settle(&mut rt);
    assert!(shows(&rt, "Grace Hopper"));
    assert_eq!(
        focused(&rt),
        "grace-popup(ring)",
        "grace's content has no posts"
    );
}

#[test]
fn a_link_built_for_another_card_closes_the_card_it_showed() {
    let mut rt = runtime();
    hover(&mut rt, "grace");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Grace Hopper"));
    rt.update(|s: &mut App, _| s.grace_card = "reviewer");
    settle(&mut rt);
    assert!(!shows(&rt, "Grace Hopper"));
    assert_eq!(rt.state.overlays.hover_card("profile"), None);
    assert!(!rt.state.overlays.is_open(PopupId("grace")));
}

const CARDS: [&str; 3] = ["ada-popup", "grace-popup", "katherine-popup"];

/// The card the overlays show, focus, and the card surfaces that draw and that the
/// accessibility tree holds.
fn frame_seen(rt: &Runtime<App>) -> (&'static str, String, Vec<String>, Vec<&'static str>) {
    let shown = rt.state.overlays.hover_card("profile").unwrap_or("-");
    let drawn = rt
        .elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(|key| CARDS.contains(&key)));
    let drawn = drawn
        .map(|e| format!("{}:{}:{}", e.key.unwrap(), e.exiting, e.opacity))
        .collect();
    let tree = rt.accessibility_json();
    let in_tree = CARDS
        .into_iter()
        .filter(|key| find(&tree, key).is_some())
        .collect();
    (shown, focused(rt), drawn, in_tree)
}

fn tab_frames(
    rt: &mut Runtime<App>,
) -> Vec<(&'static str, String, Vec<String>, Vec<&'static str>)> {
    rt.key(KeyEvent::from(Key::Tab));
    (0..5)
        .map(|_| {
            rt.frame(FRAME);
            frame_seen(rt)
        })
        .collect()
}

#[test]
fn tab_out_of_the_card_onto_another_of_its_links_keeps_the_card_in_every_frame() {
    let mut rt = runtime();
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    let to_grace = tab_frames(&mut rt);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "grace/page(ring)");
    let to_katherine = tab_frames(&mut rt);

    for (frames, from, to) in [
        (&to_grace, "ada", "grace"),
        (&to_katherine, "grace", "katherine"),
    ] {
        let focus: Vec<&str> = frames.iter().map(|frame| frame.1.as_str()).collect();
        let (edge, left, landed) = (
            format!("{from}-end(ring)"),
            format!("{from}(ring)"),
            format!("{to}(ring)"),
        );
        assert_eq!(
            focus,
            [&edge, &left, &landed, &landed, &landed],
            "Tab goes on from the link, a frame each, and lands once"
        );
        for (shown, _, drawn, in_tree) in frames {
            assert_ne!(*shown, "-", "no frame without the card: {frames:?}");
            assert_eq!(drawn.len(), 1, "{frames:?}");
            assert_eq!(in_tree.len(), 1, "{frames:?}");
        }
        assert_eq!(frames[4].0, to);
    }
    assert!(shows(&rt, "Katherine Johnson"));

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "katherine/profile(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(
        !shows(&rt, "Katherine Johnson"),
        "a plain control past it closes it"
    );
}

#[test]
fn the_pointer_moving_the_card_leaves_focus_on_a_page_control_keyed_like_its_content() {
    let mut rt = runtime();
    focus(&mut rt, "ada/page");
    hover(&mut rt, "ada");
    wait(&mut rt, delay() + 0.05);
    assert!(shows(&rt, "Ada Lovelace"));
    hover(&mut rt, "grace");
    settle(&mut rt);
    assert!(shows(&rt, "Grace Hopper"));
    assert_eq!(focused(&rt), "ada/page(ring)", "focus wasn't in the card");
}

#[test]
fn the_app_moving_the_card_keeps_it_open_with_focus_inside_from_an_update_or_a_handler() {
    for from_update in [true, false] {
        let mut rt = runtime();
        open_by_tab(&mut rt);
        plain(&mut rt, Key::Tab);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ada/posts(ring)");
        match from_update {
            true => rt.update(|s: &mut App, tx| card().open(s, "grace", tx)),
            false => rt.key(KeyEvent::from(Key::Enter)),
        }
        for _ in 0..5 {
            rt.frame(FRAME);
            let (shown, focus, ..) = frame_seen(&rt);
            assert_eq!(shown, "grace", "from_update={from_update}");
            assert_eq!(focus, "grace-popup(ring)", "grace's content has no posts");
        }
    }
}

#[test]
fn moving_the_card_swaps_its_content_at_once_with_or_without_motion() {
    let mut rt = runtime();
    rt.update(|s: &mut App, _| s.motion = Transition::opacity());
    focus(&mut rt, "ada/page");
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.overlays.hover_card("profile"), Some("ada"));
    let card = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("ada-popup"));
    let opacity = card.map(|e| e.opacity);
    assert!(
        opacity.is_some_and(|o| o < 1.0),
        "opening fades in: {opacity:?}"
    );

    for motion in [Transition::none(), Transition::opacity()] {
        let mut rt = runtime();
        rt.update(|s: &mut App, _| s.motion = motion);
        hover(&mut rt, "ada");
        wait(&mut rt, delay() + 0.6);
        assert!(shows(&rt, "Ada Lovelace"));
        hover(&mut rt, "grace");
        let (shown, _, drawn, in_tree) = frame_seen(&rt);
        assert_eq!(shown, "grace");
        assert_eq!(drawn, ["grace-popup:false:1"], "{motion:?}");
        assert_eq!(in_tree, ["grace-popup"]);
        let words = rt.elements().into_iter().filter(|e| e.text.is_some());
        let mut bios = words.filter(|e| e.text.as_deref().is_some_and(|t| t.ends_with("Hopper")));
        assert!(bios.all(|e| e.opacity == 1.0), "{motion:?}");
    }
}

/// A runtime over `view`, a page with links of the profile card and plain controls.
fn page_runtime(view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        with_card: true,
        grace_card: "profile",
        motion: Transition::none(),
        followed: 0,
    };
    let mut rt = Runtime::new(app, view, (520.0, 640.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

fn open_inside_ada(rt: &mut Runtime<App>) {
    open_by_tab(rt);
    plain(rt, Key::Tab);
    assert_eq!(focused(rt), "ada/profile(ring)");
}

#[test]
fn tab_either_way_onto_a_page_control_keyed_like_the_cards_content_closes_it() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = card().view(s, cx, &mut layer, "ada", link("@ada"), |_, _, inner| {
            profile(inner, "Ada Lovelace")
        });
        let page = col()
            .pl(120.0)
            .gap(100.0)
            .child(button("ada/back"))
            .child(ada)
            .child(button("ada/page"));
        layer.mount(page).unwrap()
    }
    let open = |rt: &mut Runtime<App>| {
        focus(rt, "ada");
        wait(rt, delay() + 0.05);
        assert!(shows(rt, "Ada Lovelace"));
    };

    let mut rt = page_runtime(view);
    open(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/profile(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "ada/page(ring)");
    assert!(!shows(&rt, "Ada Lovelace"), "Tab past the card");

    let mut rt = page_runtime(view);
    open(&mut rt);
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "ada/back(ring)");
    assert!(!shows(&rt, "Ada Lovelace"), "Shift-Tab from the link");
}

#[test]
fn a_card_whose_one_control_leaves_stays_open_with_focus_on_itself() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = card().view(s, cx, &mut layer, "ada", link("@ada"), |s, _, inner| {
            let follow = button(&inner.key("follow")).on_press(|s: &mut App| s.followed += 1);
            let follow = match s.followed {
                0 => follow,
                _ => text("Following"),
            };
            col().child(text("Ada Lovelace")).child(follow)
        });
        let page = col().pl(120.0).gap(100.0);
        let page = page.child(button("before")).child(ada);
        layer.mount(page.child(button("after"))).unwrap()
    }
    let mut rt = page_runtime(view);
    open_by_tab(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/follow(ring)");
    space(&mut rt);
    settle(&mut rt);
    assert!(shows(&rt, "Following"));
    assert_eq!(focused(&rt), "ada-popup(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(!shows(&rt, "Ada Lovelace"), "Tab from the card closes it");
    assert_eq!(focused(&rt), "after(ring)", "and goes on past its trigger");
}

#[test]
fn focus_the_app_moves_to_a_page_control_keyed_like_the_old_content_closes_the_moved_card() {
    let mut rt = runtime();
    open_inside_ada(&mut rt);
    rt.update(|s: &mut App, tx| {
        card().open(s, "grace", tx);
        tx.focus("ada/page", true);
    });
    settle(&mut rt);
    assert_eq!(focused(&rt), "ada/page(ring)");
    assert_eq!(rt.state.overlays.hover_card("profile"), None);
}

#[test]
fn two_app_moves_before_a_frame_keep_the_card_and_focus_inside() {
    for one_update in [true, false] {
        let mut rt = runtime();
        open_inside_ada(&mut rt);
        match one_update {
            true => rt.update(|s: &mut App, tx| {
                card().open(s, "grace", tx);
                card().open(s, "katherine", tx);
            }),
            false => {
                rt.update(|s: &mut App, tx| card().open(s, "grace", tx));
                rt.update(|s: &mut App, tx| card().open(s, "katherine", tx));
            }
        }
        for _ in 0..5 {
            rt.frame(FRAME);
            let (shown, focus, ..) = frame_seen(&rt);
            assert_eq!(shown, "katherine", "one_update={one_update}");
            assert_eq!(focus, "katherine/profile(ring)", "one_update={one_update}");
        }
    }
}

#[test]
fn an_app_move_from_a_control_the_card_holds_under_another_key_keeps_focus_in_the_card() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = card().view(s, cx, &mut layer, "ada", link("@ada"), |_, _, _| {
            col()
                .child(text("Ada Lovelace"))
                .child(button("app/primary-action"))
        });
        let grace = card().view(s, cx, &mut layer, "grace", link("@grace"), |_, _, inner| {
            profile(inner, "Grace Hopper")
        });
        layer
            .mount(col().pl(120.0).gap(100.0).child(ada).child(grace))
            .unwrap()
    }
    let mut rt = page_runtime(view);
    focus(&mut rt, "ada");
    wait(&mut rt, delay() + 0.05);
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "app/primary-action(ring)");
    rt.update(|s: &mut App, tx| card().open(s, "grace", tx));
    for _ in 0..5 {
        rt.frame(FRAME);
        assert_eq!(rt.state.overlays.hover_card("profile"), Some("grace"));
        assert_eq!(focused(&rt), "grace-popup(ring)");
    }
}

#[test]
fn the_app_closing_the_card_before_a_frame_gives_focus_to_the_link_it_shows_from_for_good() {
    type Close = fn(&mut Runtime<App>);
    let cases: [(&str, Close, &str); 3] = [
        (
            "no move",
            |rt| rt.update(|s: &mut App, tx| card().close(s, tx)),
            "ada(ring)",
        ),
        (
            "a move in an earlier handler",
            |rt| {
                rt.update(|s: &mut App, tx| card().open(s, "grace", tx));
                rt.update(|s: &mut App, tx| card().close(s, tx));
            },
            "grace(ring)",
        ),
        (
            "a move in the same handler",
            |rt| {
                rt.update(|s: &mut App, tx| {
                    card().open(s, "grace", tx);
                    card().close(s, tx);
                });
            },
            "grace(ring)",
        ),
    ];
    for (moved, close, link) in cases {
        let mut rt = runtime();
        open_inside_ada(&mut rt);
        close(&mut rt);
        settle(&mut rt);
        assert_eq!(focused(&rt), link, "{moved}");
        assert_eq!(rt.state.overlays.hover_card("profile"), None);
        wait(&mut rt, delay() + 0.1);
        assert_eq!(
            rt.state.overlays.hover_card("profile"),
            None,
            "focus the close gave back opens nothing, {moved}"
        );
    }
}

#[test]
fn escape_while_the_tab_past_the_card_is_on_its_way_leaves_focus_on_the_link() {
    let mut rt = runtime();
    open_inside_ada(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    rt.key(KeyEvent::from(Key::Tab));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "ada-end(ring)");
    rt.key(KeyEvent::from(Key::Escape));
    for _ in 0..5 {
        rt.frame(FRAME);
        assert_eq!(rt.state.overlays.hover_card("profile"), None);
        assert_eq!(focused(&rt), "ada(ring)", "the Tab on is dropped");
    }
}

#[test]
fn keyboard_focus_moving_the_card_shows_the_new_content_at_once() {
    let mut rt = runtime();
    rt.update(|s: &mut App, _| s.motion = Transition::opacity());
    open_inside_ada(&mut rt);
    wait(&mut rt, 0.6);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    rt.key(KeyEvent::from(Key::Tab));
    let mut moved = false;
    for _ in 0..5 {
        rt.frame(FRAME);
        if frame_seen(&rt).0 != "grace" {
            continue;
        }
        moved = true;
        let words = rt.elements().into_iter().filter(|e| e.text.is_some());
        let bios: Vec<_> = words
            .filter(|e| e.text.as_deref().is_some_and(|t| t.ends_with("Hopper")))
            .map(|e| e.opacity)
            .collect();
        assert_eq!(bios, [1.0], "no fade in the content the card moved to");
    }
    assert!(moved);
    assert_eq!(focused(&rt), "grace(ring)");
}

#[test]
fn focus_the_app_asks_for_before_its_close_wins_and_tab_back_to_the_link_opens_the_card() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = named_card("profile", s.motion).view(
            s,
            cx,
            &mut layer,
            "ada",
            link("@ada"),
            |_, _, inner| profile(inner, "Ada Lovelace"),
        );
        let page = col()
            .pl(120.0)
            .gap(100.0)
            .child(button("ada/page"))
            .child(ada);
        layer.mount(page).unwrap()
    }
    for motion in [Transition::none(), Transition::opacity()] {
        let mut rt = page_runtime(view);
        rt.update(|s: &mut App, _| s.motion = motion);
        focus(&mut rt, "ada");
        wait(&mut rt, delay() + 0.05);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ada/profile(ring)");

        rt.update(|_, tx| tx.focus("ada/page", true));
        rt.update(|s: &mut App, tx| card().close(s, tx));
        settle(&mut rt);
        assert_eq!(focused(&rt), "ada/page(ring)", "motion={motion:?}");
        assert_eq!(rt.state.overlays.hover_card("profile"), None);

        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ada(ring)");
        wait(&mut rt, delay() + 0.1);
        assert_eq!(
            rt.state.overlays.hover_card("profile"),
            Some("ada"),
            "Tab back to the link opens it after its delay, motion={motion:?}"
        );
    }
}

/// Focus on ada's card's last stop, a Tab that reached its end edge, and the two frames that
/// put focus on the link with the Tab on from it still to come.
fn tab_past_ada_on_its_way(rt: &mut Runtime<App>) {
    rt.key(KeyEvent::from(Key::Tab));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(rt), "ada(ring)", "the Tab on is on its way");
}

#[test]
fn moving_then_closing_the_card_drops_the_tab_past_it_and_leaves_focus_on_the_link() {
    let mut rt = runtime();
    open_inside_ada(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    tab_past_ada_on_its_way(&mut rt);
    rt.update(|s: &mut App, tx| {
        card().open(s, "grace", tx);
        card().close(s, tx);
    });
    for _ in 0..5 {
        rt.frame(FRAME);
        assert_eq!(rt.state.overlays.hover_card("profile"), None);
        assert_eq!(focused(&rt), "ada(ring)");
    }
}

#[test]
fn a_cancelled_tab_past_the_card_moves_focus_on_only_where_no_handler_of_the_card_hears_it() {
    use ui_behaviors::popup::{Input, Opener};

    fn settings() -> Popover<App> {
        Popover::new("settings", WINDOW)
            .modal(true)
            .transition(Transition::none())
            .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
            .surface(|_| col().size(160.0, 80.0))
    }
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = card().view(s, cx, &mut layer, "ada", link("@ada"), |_, _, inner| {
            profile(inner, "Ada Lovelace")
        });
        let team = people().view(s, cx, "People", &mut layer, |_, _, inner| {
            col()
                .child(button(&inner.key("first")))
                .child(button(&inner.key("second")))
        });
        let modal = settings().view(s, cx, "Settings", &mut layer, |_, _, inner| {
            col()
                .child(button(&inner.key("first")))
                .child(button(&inner.key("second")))
        });
        let page = col()
            .pl(120.0)
            .gap(60.0)
            .child(button("before"))
            .child(ada)
            .child(team)
            .child(modal)
            .child(button("after"));
        layer.mount(page).unwrap()
    }
    fn open(s: &mut App, tx: &mut Tx, popover: Popover<App>) {
        popover.dispatch(s, Input::Open(Opener::Programmatic), tx);
    }
    type MoveFocus = fn(&mut App, &mut Tx);
    let cases: [(&str, MoveFocus, &str); 4] = [
        (
            "a control that passes Tab on to the layer's root, which drops it",
            |_, tx| tx.focus("before", true),
            "before(ring)",
        ),
        (
            "an open popover's trigger, which takes Tab into the popover",
            |s, tx| {
                open(s, tx, people());
                tx.focus("people", true);
            },
            "people/first(ring)",
        ),
        ("focus cleared", |_, tx| tx.blur(), "before(ring)"),
        (
            "a control in a modal, past which Rune runs no handler",
            |s, tx| {
                open(s, tx, settings());
                tx.focus("settings/first", true);
            },
            "settings/second(ring)",
        ),
    ];
    for (place, move_focus, lands) in cases {
        let mut rt = page_runtime(view);
        focus(&mut rt, "ada");
        wait(&mut rt, delay() + 0.05);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ada/profile(ring)");
        tab_past_ada_on_its_way(&mut rt);
        rt.update(move_focus);
        for _ in 0..5 {
            rt.frame(FRAME);
        }
        assert_eq!(focused(&rt), lands, "{place}");
    }
}

#[test]
fn focus_the_app_asks_for_in_the_handler_that_moves_and_closes_the_card_wins() {
    type MoveAndClose = fn(&mut App, &mut Tx);
    let orders: [MoveAndClose; 2] = [
        |s, tx| {
            tx.focus("before", true);
            card().open(s, "grace", tx);
            card().close(s, tx);
        },
        |s, tx| {
            card().open(s, "grace", tx);
            tx.focus("before", true);
            card().close(s, tx);
        },
    ];
    for move_and_close in orders {
        let mut rt = runtime();
        open_inside_ada(&mut rt);
        rt.update(move_and_close);
        settle(&mut rt);
        assert_eq!(focused(&rt), "before(ring)");
        assert_eq!(rt.state.overlays.hover_card("profile"), None);
    }
}

#[test]
fn focus_the_app_clears_from_unkeyed_content_after_a_close_lets_tab_back_open_the_card() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = card().view(s, cx, &mut layer, "ada", link("@ada"), |_, _, _| {
            col().child(el().focusable(true).size(120.0, 24.0))
        });
        let page = col().pl(120.0).gap(80.0).child(ada).child(button("after"));
        layer.mount(page).unwrap()
    }
    let mut rt = page_runtime(view);
    focus(&mut rt, "ada");
    wait(&mut rt, delay() + 0.1);
    assert_eq!(rt.state.overlays.hover_card("profile"), Some("ada"));
    plain(&mut rt, Key::Tab);
    rt.update(|_, tx| {
        let unkeyed = tx.focused().is_some_and(|key| key.starts_with('#'));
        assert!(unkeyed, "focus is on the card's unkeyed control");
    });
    rt.update(|s: &mut App, tx| card().close(s, tx));
    rt.update(|_, tx| tx.blur());
    settle(&mut rt);
    assert_eq!(focused(&rt), "");
    assert_eq!(rt.state.overlays.hover_card("profile"), None);

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada(ring)");
    wait(&mut rt, delay() + 0.1);
    assert_eq!(
        rt.state.overlays.hover_card("profile"),
        Some("ada"),
        "Tab back to the link opens it after its delay"
    );
}

#[test]
fn a_tab_the_user_presses_after_the_app_cancels_the_tab_past_the_card_reaches_the_app_once() {
    fn users_tab(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let pressed = ev.key == Key::Tab && tx.physical_key() == Some(rune::PhysicalKeyCode::Tab);
        s.followed += usize::from(pressed);
        pressed
    }
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let trigger = link("@ada").on_key_preview(users_tab);
        let ada = card().view(s, cx, &mut layer, "ada", trigger, |_, _, inner| {
            profile_with_posts(inner, "Ada Lovelace")
        });
        let page = col()
            .pl(120.0)
            .gap(100.0)
            .child(button("before"))
            .child(ada)
            .child(button("after"));
        layer.mount(page).unwrap()
    }
    let mut rt = page_runtime(view);
    rt.poll = Some(|s: &mut App, now, tx: &mut Tx| {
        // The poll that asks for the Tab on past the card's last stop. Rune runs `poll` again
        // later in a frame, with focus on that stop, and the window's poll skips it.
        let changed = WINDOW.poll(s, now, tx);
        let close = s.overlays.tab_asked();
        if close {
            card().close(s, tx);
        }
        changed || close
    });
    open_inside_ada(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "ada/posts(ring)");
    rt.key(KeyEvent::from(Key::Tab));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "ada-end(ring)");
    rt.key_with(KeyEvent::from(Key::Tab), rune::PhysicalKeyCode::Tab, None);
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    assert_eq!(
        rt.state.followed, 1,
        "the app's preview took the user's Tab"
    );
    assert_eq!(
        focused(&rt),
        "ada(ring)",
        "and the cancelled Tab moved nothing"
    );
}

/// The app takes every Tab on the card's start edge: the trigger's Tab reaches it once.
mod tab_taken_on_the_start_edge {
    use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Transition, Tx, col, el, text};
    use rune_ui_behaviors::ui_behaviors::overlay::Overlays;
    use rune_ui_behaviors::{HoverCard, Layer, window};

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        held_at_start: usize,
    }

    const WINDOW: rune_ui_behaviors::Window<App> = window!(App => overlays);
    const FRAME: f64 = 1.0 / 60.0;

    fn button(key: &str) -> El {
        el().key(key.to_owned())
            .label(key.to_owned())
            .role("button")
            .focusable(true)
            .size(60.0, 24.0)
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let ada = HoverCard::new("card", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(130.0, 44.0))
            .view(
                s,
                cx,
                &mut layer,
                "ada",
                text("Ada").role("link").size(90.0, 24.0),
                |_, _, inner| col().child(button(&inner.key("last"))),
            );
        let page = col()
            .pl(120.0)
            .gap(80.0)
            .child(button("before"))
            .child(ada)
            .child(button("after"));
        col().child(layer.mount(page).unwrap()).on_key_preview(
            |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key != Key::Tab || tx.focused() != Some("ada-start") {
                    return false;
                }
                s.held_at_start += 1;
                true
            },
        )
    }

    fn focused(rt: &Runtime<App>) -> String {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
            .unwrap_or_default()
    }

    #[test]
    fn a_tab_the_app_takes_on_the_start_edge_is_not_sent_again() {
        let mut rt = Runtime::new(App::default(), view, (500.0, 350.0), Env::default());
        rt.poll = Some(|s, now, tx| WINDOW.poll(s, now, tx));
        rt.on_key = Some(|s, ev, tx| WINDOW.on_key(s, ev, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(FRAME);
        rt.frame(FRAME);
        rt.update(|_, tx| tx.focus("ada", true));
        for _ in 0..55 {
            rt.frame(FRAME);
        }
        assert_eq!(focused(&rt), "ada");
        assert_eq!(rt.state.overlays.hover_card("card"), Some("ada"));
        rt.key(KeyEvent::from(Key::Tab));
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        assert_eq!(focused(&rt), "ada-start");
        assert_eq!(rt.state.held_at_start, 1);
    }
}
