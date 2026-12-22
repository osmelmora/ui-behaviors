use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{AccessibilityLink, Cx, El, Env, Key, KeyEvent, LiveRegion, Mods, Runtime, Tx, col, el};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct App {
    modal: bool,
    dismissed: usize,
    toast_presses: usize,
    hovers: Vec<bool>,
    /// What each [`Entry`] into the region and out of it found.
    entries: Vec<Entry>,
    toasts: Vec<&'static str>,
    labelled: bool,
    seen_visible: Vec<bool>,
    without_focus_return: bool,
    with_a_default_button: bool,
    with_no_key: bool,
    pressed: Vec<&'static str>,
    read_focus: Option<String>,
    poll_says: Option<&'static str>,
    poll_changes: bool,
    commits_in_poll: Vec<u64>,
}

/// What the region's `on_focus_within_change` reads as focus crosses its boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    inside: bool,
    ring: bool,
}

fn button(key: &str) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(key.to_owned())
        .focusable(true)
        .size(80.0, 20.0)
}

fn pressed(key: &'static str) -> El {
    button(key).on_press(move |s: &mut App| s.pressed.push(key))
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let mut page = col().key("page").w_full().h_full().child(button("before"));
    if s.with_no_key {
        page = page.child(
            el().role("button")
                .label("no key")
                .focusable(true)
                .size(80.0, 20.0),
        );
    }
    page = page.child(pressed("page-button"));
    if s.with_a_default_button {
        page = page
            .child(pressed("submit").default_button())
            .child(pressed("takes-return").press_on_return());
    }
    let toasts = s.toasts.iter().map(|&key| {
        let toast = el()
            .key(key)
            .role("listitem")
            .label(key)
            .focusable(true)
            .size(100.0, 30.0)
            .child(
                button(&format!("{key}-button"))
                    .on_press(|s: &mut App| s.toast_presses += 1)
                    .size(60.0, 20.0),
            );
        match s.without_focus_return {
            true => toast,
            false => toast.focus_return("before"),
        }
    });
    let mut region = col()
        .key("region")
        .pin(Some(10.0), Some(200.0), None, None)
        .raise()
        .on_hover_change(|s: &mut App, inside, _| s.hovers.push(inside))
        .on_focus_within_change(|s: &mut App, inside, tx: &mut Tx| {
            let ring = tx.focus_visible();
            s.entries.push(Entry { inside, ring });
        })
        .child(
            col()
                .key("list")
                .role("list")
                .children(toasts.collect::<Vec<_>>()),
        );
    if s.labelled {
        region = region
            .role("region")
            .label("Notifications")
            .shortcut_hint("F6");
    }
    let mut root = col().w_full().h_full().child(page).child(region);
    if s.modal {
        let dialog = col()
            .key("dialog")
            .role("dialog")
            .label("Settings")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .modal(true, |s: &mut App| {
                s.dismissed += 1;
                s.modal = false;
            })
            .child(button("inside"));
        root = root.child(dialog);
    }
    root
}

fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn with_a_toast(modal: bool) -> Runtime<App> {
    runtime(App {
        modal,
        labelled: true,
        toasts: vec!["toast"],
        ..App::default()
    })
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn center(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    let r = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect;
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn press_key(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn announcer(tree: &Value) -> (String, Vec<String>) {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        if v["role"] == "status" && v.get("key").is_none() {
            out.push(v);
        }
        for c in v["children"].as_array().into_iter().flatten() {
            walk(c, out);
        }
    }
    let mut found = Vec::new();
    walk(tree, &mut found);
    assert_eq!(found.len(), 1, "one announcer");
    let states = found[0]["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    (found[0]["name"].as_str().unwrap_or("").to_owned(), states)
}

#[test]
fn a_raised_sibling_paints_over_an_open_modal_and_a_press_on_it_is_swallowed() {
    let mut rt = with_a_toast(true);
    let (x, y) = center(&rt, "toast-button");
    let top = rt
        .element_at(x, y)
        .and_then(|picked| picked.key().map(str::to_owned));
    assert_eq!(
        top.as_deref(),
        Some("toast-button"),
        "raised over the modal"
    );
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.toast_presses, 0, "the press runs nothing");
    assert_eq!(
        rt.state.dismissed, 0,
        "and doesn't count as outside the modal"
    );
    assert!(rt.state.modal);
}

#[test]
fn the_pointer_over_a_raised_sibling_of_an_open_modal_is_not_heard() {
    let mut rt = with_a_toast(true);
    let (x, y) = center(&rt, "toast");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.hovers, Vec::<bool>::new());
    rt.update(|s, _| s.modal = false);
    rt.frame(FRAME);
    rt.pointer_move(x + 1.0, y);
    rt.frame(FRAME);
    assert_eq!(rt.state.hovers, [true], "heard once the modal closes");
}

#[test]
fn an_announcement_made_while_a_modal_is_open_reaches_the_announcer() {
    let mut rt = with_a_toast(true);
    rt.update(|_, tx: &mut Tx| tx.announce("Couldn't upload photo.", LiveRegion::Assertive));
    rt.frame(FRAME);
    let tree = rt.accessibility_json();
    let (words, states) = announcer(&tree);
    assert_eq!(words, "Couldn't upload photo.");
    assert!(states.contains(&"live-assertive".to_owned()), "{states:?}");
    assert!(find(&tree, "dialog").is_some());
    assert!(find(&tree, "toast").is_none(), "the dialog hides the toast");
    assert!(find(&tree, "region").is_none());
}

/// Rune sends a listening reader one announcement per tree update, assertive ones first, then
/// polite ones in the order they were made. With no reader listening, the tree holds the first.
/// Rune `272a23c` kept only the last announcement a frame made.
#[test]
fn every_announcement_in_a_frame_is_read_in_turn_assertive_ones_first() {
    let mut rt = with_a_toast(false);
    let mut link = AccessibilityLink::new();
    link.activate();
    assert!(link.service(&mut rt, "Toasts").is_some());
    rt.update(|_, tx: &mut Tx| {
        tx.announce("Saved", LiveRegion::Polite);
        tx.announce("Couldn't upload photo.", LiveRegion::Assertive);
        tx.announce("Synced", LiveRegion::Polite);
    });
    rt.frame(FRAME);
    let heard: Vec<_> = std::iter::from_fn(|| published(&mut rt, &mut link)).collect();
    assert_eq!(heard, ["Couldn't upload photo.", "Saved", "Synced"]);

    let mut rt = with_a_toast(false);
    rt.update(|_, tx: &mut Tx| {
        tx.announce("Saved", LiveRegion::Polite);
        tx.announce("Synced", LiveRegion::Polite);
    });
    rt.frame(FRAME);
    let (words, states) = announcer(&rt.accessibility_json());
    assert_eq!(words, "Saved");
    assert!(states.contains(&"live-polite".to_owned()), "{states:?}");
}

#[test]
fn an_open_modal_keeps_tab_f6_and_assistive_clicks_off_the_toast() {
    let mut rt = with_a_toast(true);
    rt.update(|_, tx| tx.focus("inside", true));
    rt.frame(FRAME);
    for _ in 0..4 {
        press_key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt).as_deref(), Some("inside"));
    }
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt).as_deref(), Some("inside"));
    rt.accessibility_action("toast-button", Ak::Click, None);
    rt.frame(FRAME);
    assert_eq!(rt.state.toast_presses, 0);
    rt.update(|_, tx| tx.focus("toast-button", true));
    rt.frame(FRAME);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("inside"),
        "focus can't be put there"
    );
}

#[test]
fn the_toast_is_pressable_once_the_modal_closes() {
    let mut rt = with_a_toast(true);
    rt.update(|s, _| s.modal = false);
    rt.frame(FRAME);
    let (x, y) = center(&rt, "toast-button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(rt.state.toast_presses, 1);
}

#[test]
fn f6_moves_focus_to_a_named_region_and_reads_its_parts() {
    let mut rt = with_a_toast(false);
    rt.update(|_, tx| tx.focus("page-button", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt).as_deref(), Some("toast"), "its first Tab stop");
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt).as_deref(), Some("toast"), "the only landmark");
    let tree = rt.accessibility_json();
    let region = find(&tree, "region").expect("the region");
    assert_eq!(region["role"], "region");
    assert_eq!(region["name"], "Notifications");
    assert_eq!(region["shortcut"], "F6");
    assert_eq!(find(&tree, "list").expect("the list")["role"], "list");
    assert_eq!(
        find(&tree, "toast").expect("the toast")["role"],
        "list-item"
    );
}

/// What the region heard as `enters` brought focus into it from the page.
fn entry(enters: impl FnOnce(&mut Runtime<App>)) -> Vec<Entry> {
    let mut rt = with_a_toast(false);
    press(&mut rt, "page-button");
    enters(&mut rt);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.state.entries
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn focus_a_press_brings_into_the_region_shows_no_ring() {
    let pressed = Entry {
        inside: true,
        ring: false,
    };
    assert_eq!(entry(|rt| press(rt, "toast")), [pressed]);
    assert_eq!(entry(|rt| press(rt, "toast-button")), [pressed]);
}

#[test]
fn focus_the_keyboard_or_a_screen_reader_brings_into_the_region_shows_its_ring() {
    let ringed = Entry {
        inside: true,
        ring: true,
    };
    assert_eq!(entry(|rt| press_key(rt, Key::Tab)), [ringed], "Tab");
    assert_eq!(entry(|rt| press_key(rt, Key::Function(6))), [ringed], "F6");
    let assistive = |key: &'static str, action| {
        entry(move |rt| assert!(rt.accessibility_action(key, action, None)))
    };
    assert_eq!(assistive("toast", Ak::Focus), [ringed]);
    assert_eq!(assistive("toast-button", Ak::Focus), [ringed]);
}

/// A screen reader's Click presses the control and moves no focus, so the region hears nothing.
#[test]
fn a_screen_readers_click_in_the_region_moves_no_focus() {
    let heard = entry(|rt| assert!(rt.accessibility_action("toast-button", Ak::Click, None)));
    assert_eq!(heard, []);
}

#[test]
fn f6_passes_over_a_region_with_no_name() {
    let mut rt = runtime(App {
        toasts: vec!["toast"],
        ..App::default()
    });
    rt.update(|_, tx| tx.focus("page-button", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt).as_deref(), Some("page-button"));
}

#[test]
fn a_focused_element_that_leaves_hands_focus_to_its_focus_return() {
    let mut rt = runtime(App {
        labelled: true,
        toasts: vec!["first", "second"],
        ..App::default()
    });
    rt.update(|_, tx| tx.focus("second", true));
    rt.frame(FRAME);
    rt.update(|s, _| s.toasts.retain(|&t| t != "second"));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("before"));
}

#[test]
fn poll_hears_the_window_hide_and_show() {
    let mut rt = with_a_toast(false);
    rt.poll = Some(|s: &mut App, _, tx: &mut Tx| {
        s.seen_visible.push(tx.window_visible());
        false
    });
    rt.frame(FRAME);
    rt.set_live_visible(false);
    rt.frame(FRAME);
    rt.set_live_visible(true);
    rt.frame(FRAME);
    let seen = &rt.state.seen_visible;
    assert_eq!(seen.first(), Some(&true));
    assert!(seen.contains(&false), "{seen:?}");
    assert_eq!(seen.last(), Some(&true));
}

#[test]
fn return_presses_the_default_button_unless_the_focused_button_takes_return() {
    let mut rt = runtime(App {
        with_a_default_button: true,
        ..App::default()
    });
    rt.update(|_, tx| tx.focus("page-button", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Enter);
    press_key(&mut rt, Key::Text(" ".into()));
    rt.update(|_, tx| tx.focus("takes-return", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Enter);
    press_key(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        rt.state.pressed,
        ["submit", "page-button", "takes-return", "takes-return"]
    );
}

#[test]
fn a_focused_element_that_leaves_with_no_focus_return_hands_focus_to_the_control_before_it() {
    let mut rt = runtime(App {
        labelled: true,
        toasts: vec!["toast"],
        without_focus_return: true,
        ..App::default()
    });
    rt.update(|_, tx| tx.focus("toast", true));
    rt.frame(FRAME);
    rt.update(|s, _| s.toasts.clear());
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("page-button"));
}

#[test]
fn an_element_with_no_key_is_named_by_its_place_which_focus_can_not_be_given_back_to() {
    let mut rt = runtime(App {
        with_no_key: true,
        ..App::default()
    });
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Tab);
    rt.update(|s, tx| s.read_focus = tx.focused().map(str::to_owned));
    let name = rt
        .state
        .read_focus
        .clone()
        .expect("focus on the control with no key");
    assert!(name.starts_with('#'), "{name}");
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    rt.update(move |_, tx| tx.focus(name, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("before"));
}

fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    s.commits_in_poll.push(rune::commit_generation());
    if let Some(words) = s.poll_says.take() {
        tx.announce(words, LiveRegion::Polite);
    }
    s.poll_changes
}

/// What the announcer says in the tree update a client is sent now, if one goes out.
fn published(rt: &mut Runtime<App>, link: &mut AccessibilityLink) -> Option<String> {
    let update = link.service(rt, "Toasts")?;
    let (_, node) = update
        .nodes
        .iter()
        .find(|(_, node)| node.role() == rune::rune_a11y::Role::Status)?;
    Some(
        node.label()
            .unwrap_or("")
            .trim_end_matches('\u{200B}')
            .to_owned(),
    )
}

/// Rune `272a23c` kept only the next frame's, unless it published the tree between them.
#[test]
fn an_update_s_announcement_and_the_next_frame_s_are_both_read_in_turn() {
    let mut rt = with_a_toast(false);
    rt.poll = Some(poll);
    let mut link = AccessibilityLink::new();
    link.activate();
    assert!(link.service(&mut rt, "Toasts").is_some());
    rt.update(|s, tx| {
        tx.announce("Said by an update", LiveRegion::Polite);
        s.poll_says = Some("Said by the next frame's poll");
    });
    rt.frame(FRAME);
    let heard: Vec<_> = std::iter::from_fn(|| published(&mut rt, &mut link)).collect();
    assert_eq!(
        heard,
        ["Said by an update", "Said by the next frame's poll"]
    );

    rt.update(|s, tx| {
        tx.announce("Published before the frame", LiveRegion::Polite);
        s.poll_says = Some("Published after it");
    });
    let heard = published(&mut rt, &mut link);
    assert_eq!(heard.as_deref(), Some("Published before the frame"));
    rt.frame(FRAME);
    let heard = published(&mut rt, &mut link);
    assert_eq!(heard.as_deref(), Some("Published after it"));
}

#[test]
fn a_frame_polls_before_its_view_runs_and_only_a_view_that_runs_counts_a_commit() {
    let mut rt = with_a_toast(false);
    rt.poll = Some(poll);
    rt.frame(FRAME);
    let start = rune::commit_generation();
    rt.update(|s, _| s.toast_presses += 1);
    assert_eq!(rune::commit_generation(), start, "an update runs no view");
    rt.frame(FRAME);
    let next = rune::commit_generation();
    assert!(next > start, "the next frame runs it");
    assert_eq!(
        rt.state.commits_in_poll.last(),
        Some(&start),
        "after its poll"
    );
    rt.frame(FRAME);
    assert_eq!(
        rune::commit_generation(),
        next,
        "a frame whose poll changes nothing runs no view"
    );
    rt.state.poll_changes = true;
    rt.frame(FRAME);
    assert!(
        rune::commit_generation() > next,
        "one whose poll changes state runs it"
    );
    assert_eq!(
        rt.state.commits_in_poll.last(),
        Some(&next),
        "after its poll"
    );
}
