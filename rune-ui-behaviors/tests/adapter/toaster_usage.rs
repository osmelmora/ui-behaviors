use crate::common;

use std::time::Duration;

use common::drive::FRAME;
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{
    AccessibilityLink, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Transition, Tx, col, el, row,
    text,
};
use rune_ui_behaviors::{Dialog, Layer, Toaster, ToasterState, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::toast::{Action, Config, Kind, Lifetime, Options, Reason};

struct App {
    overlays: Overlays,
    toasts: ToasterState<u32>,
    actions: Vec<u32>,
    closed: Vec<(u32, Reason)>,
    submitted: usize,
}

#[derive(Debug, PartialEq)]
struct Heard {
    words: String,
    assertive: bool,
}

fn polite(words: &str) -> Heard {
    Heard {
        words: words.into(),
        assertive: false,
    }
}

fn assertive(words: &str) -> Heard {
    Heard {
        words: words.into(),
        assertive: true,
    }
}

const WINDOW: Window<App> = window!(App => overlays);

fn toaster() -> Toaster<App, u32> {
    Toaster::new("toasts", WINDOW, lens!(App => toasts))
        .region(|_, _| {
            col()
                .pin(None, None, Some(10.0), Some(10.0))
                .w(240.0)
                .gap(8.0)
        })
        .toast(|_, _, parts| {
            col()
                .w(220.0)
                .padding(4.0)
                .child(parts.title)
                .children(parts.description)
                .child(row().gap(4.0).children(parts.action).children(parts.close))
        })
        .button(|_, _, label| text(label.to_owned()).px(4.0).h(20.0))
        .on_action(|s: &mut App, key: &u32, _: &mut Tx| s.actions.push(*key))
        .on_dismiss(|s: &mut App, key, reason, _: &mut Tx| s.closed.push((key, reason)))
}

fn button(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 20.0)
}

fn in_the_background() -> Options {
    Options::new("Saved in the background")
        .lifetime(Lifetime::UntilDismissed)
        .action(Action::new("Undo"))
        .cancel("Dismiss")
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let dialog = Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(80.0, 20.0))
        .surface(|_| col().w(200.0).padding(10.0))
        .view(s, cx, "Settings", &mut layer, |_, _, inner| {
            col()
                .child(inner.title(text("Settings")))
                .child(button("notify").on_press(|s: &mut App, tx: &mut Tx| {
                    toaster().add(s, 9, in_the_background(), tx)
                }))
                .child(button("done"))
        });
    let page = col()
        .gap(10.0)
        .child(button("before"))
        .child(dialog)
        .child(button("away"));
    toaster().view(s, &mut layer);
    layer.mount(page).expect("the layer mounts")
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(s, now, tx, &[&|s, now, tx| toaster().poll(s, now, tx)])
}

fn app() -> Runtime<App> {
    app_with(view)
}

fn app_with(view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        toasts: ToasterState::new(Config::default()),
        actions: Vec::new(),
        closed: Vec::new(),
        submitted: 0,
    };
    let mut rt = Runtime::new(app, view, (640.0, 480.0), Env::default());
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn add(rt: &mut Runtime<App>, key: u32, options: Options) {
    rt.update(move |s, tx| toaster().add(s, key, options, tx));
    rt.frame(FRAME);
}

fn toast_key(key: u32) -> String {
    format!("toasts/toast/{key}")
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn listed(rt: &Runtime<App>) -> Vec<String> {
    let tree = rt.accessibility_json();
    let Some(list) = find(&tree, "toasts/list") else {
        return Vec::new();
    };
    list["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["role"] == "list-item")
        .filter_map(|c| c["key"].as_str().map(str::to_owned))
        .collect()
}

fn announcer(rt: &Runtime<App>) -> Heard {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        if v["role"] == "status" && v.get("key").is_none() {
            out.push(v);
        }
        for c in v["children"].as_array().into_iter().flatten() {
            walk(c, out);
        }
    }
    let tree = rt.accessibility_json();
    let mut found = Vec::new();
    walk(&tree, &mut found);
    let node = found[0];
    let assertive = node["states"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| s == "live-assertive");
    let words = node["name"].as_str().unwrap_or("");
    Heard {
        words: words.trim_end_matches('\u{200B}').to_owned(),
        assertive,
    }
}

fn heard_over(rt: &mut Runtime<App>, seconds: f64) -> Vec<Heard> {
    let mut heard = Vec::new();
    let mut last = rt.accessibility_json();
    let frames = (seconds / FRAME).round() as usize;
    for _ in 0..frames {
        rt.frame(FRAME);
        let tree = rt.accessibility_json();
        if announcer_node(&tree) != announcer_node(&last) {
            heard.push(announcer(rt));
        }
        last = tree;
    }
    heard
}

/// A reader that listens from now on.
fn listening(rt: &mut Runtime<App>) -> AccessibilityLink {
    let mut link = AccessibilityLink::new();
    link.activate();
    assert!(link.service(rt, "Toasts").is_some());
    link
}

/// What the window's announcer reads the listening `link`, in turn, until it has nothing new.
fn read_out(rt: &mut Runtime<App>, link: &mut AccessibilityLink) -> Vec<Heard> {
    use rune::rune_a11y::{Live, Role};
    std::iter::from_fn(|| {
        let update = link.service(rt, "Toasts")?;
        let mut nodes = update.nodes.iter().map(|(_, node)| node);
        let node = nodes.find(|node| node.role() == Role::Status && node.author_id().is_none())?;
        Some(Heard {
            words: node
                .label()
                .unwrap_or("")
                .trim_end_matches('\u{200B}')
                .to_owned(),
            assertive: node.live() == Some(Live::Assertive),
        })
    })
    .collect()
}

fn announcer_node(tree: &Value) -> Value {
    tree["children"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["role"] == "status" && c.get("key").is_none())
        .cloned()
        .unwrap_or_default()
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    rt.frame(FRAME);
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn press_key(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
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

fn hover(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn a_toast_is_listed_read_once_and_closes_after_its_lifetime() {
    let mut rt = app();
    let empty = rt.accessibility_json();
    assert_eq!(find(&empty, "toasts").and_then(|r| r.get("name")), None);
    add(&mut rt, 1, Options::new("Saved").description("Just now"));

    let tree = rt.accessibility_json();
    let region = find(&tree, "toasts").expect("the region");
    assert_eq!(
        (&region["role"], &region["name"], &region["shortcut"]),
        (&"region".into(), &"Notifications".into(), &"F6".into())
    );
    let toast = find(&tree, &toast_key(1)).expect("the toast");
    assert_eq!(toast["role"], "list-item");
    assert_eq!(toast["name"], "Saved");
    assert_eq!(toast["description"], "Just now");

    let heard = heard_over(&mut rt, 4.5);
    assert_eq!(heard, [polite("Saved. Just now")]);
    assert_eq!(listed(&rt), [toast_key(1)]);
    wait(&mut rt, 0.6);
    assert_eq!(listed(&rt), Vec::<String>::new());
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
    let tree = rt.accessibility_json();
    assert_eq!(find(&tree, "toasts").and_then(|r| r.get("name")), None);
}

#[test]
fn the_pointer_over_the_toasts_holds_their_time_and_leaving_goes_on_from_it() {
    let mut rt = app();
    add(&mut rt, 1, Options::new("Saved"));
    wait(&mut rt, 1.0);
    hover(&mut rt, &toast_key(1));
    wait(&mut rt, 10.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    hover(&mut rt, "away");
    wait(&mut rt, 3.8);
    assert_eq!(listed(&rt), [toast_key(1)], "about 4 s were left");
    wait(&mut rt, 0.4);
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
}

#[test]
fn focus_in_the_toasts_holds_their_time_and_escape_gives_focus_back() {
    let mut rt = app();
    focus(&mut rt, "before");
    add(&mut rt, 1, Options::new("Saved"));
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt), Some(toast_key(1)));
    wait(&mut rt, 10.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.closed, [(1, Reason::Escape)]);
    assert_eq!(focused(&rt).as_deref(), Some("before"));
}

#[test]
fn a_click_in_the_toasts_holds_their_time_only_while_the_pointer_is_over_them() {
    let mut rt = app();
    for key in [1, 2] {
        add(&mut rt, key, Options::new(format!("Toast {key}")));
    }
    wait(&mut rt, 1.0);
    click(&mut rt, &toast_key(1));
    assert_eq!(focused(&rt), Some(toast_key(1)), "a press takes focus");
    wait(&mut rt, 10.0);
    assert_eq!(listed(&rt).len(), 2, "the pointer is over them");
    hover(&mut rt, "away");
    wait(&mut rt, 5.1);
    assert_eq!(listed(&rt), Vec::<String>::new());
    assert!(
        rt.state
            .closed
            .iter()
            .all(|(_, why)| *why == Reason::Timeout)
    );
}

#[test]
fn pressing_close_on_one_toast_leaves_the_others_timers_running() {
    let mut rt = app();
    for key in [1, 2] {
        add(
            &mut rt,
            key,
            Options::new(format!("Toast {key}")).cancel("Dismiss"),
        );
    }
    wait(&mut rt, 1.0);
    click(&mut rt, "toasts/toast/2/close");
    assert_eq!(listed(&rt), [toast_key(1)]);
    hover(&mut rt, "away");
    wait(&mut rt, 5.1);
    assert_eq!(listed(&rt), Vec::<String>::new());
}

#[test]
fn focus_from_the_keyboard_or_a_screen_reader_holds_the_toasts_time() {
    type Enters = fn(&mut Runtime<App>);
    let entries: [(&str, Enters); 3] = [
        ("Tab", |rt| {
            focus(rt, "away");
            press_key(rt, Key::Tab);
        }),
        ("F6", |rt| press_key(rt, Key::Function(6))),
        ("a screen reader", |rt| {
            assert!(rt.accessibility_action(&toast_key(1), Ak::Focus, None));
            rt.frame(FRAME);
        }),
    ];
    for (entry, enters) in entries {
        let mut rt = app();
        click(&mut rt, "away");
        add(&mut rt, 1, Options::new("Saved"));
        enters(&mut rt);
        assert_eq!(focused(&rt), Some(toast_key(1)), "{entry}");
        wait(&mut rt, 10.0);
        assert_eq!(listed(&rt), [toast_key(1)], "{entry} holds it");
        focus(&mut rt, "before");
        wait(&mut rt, 5.1);
        assert_eq!(listed(&rt), Vec::<String>::new(), "{entry} let go");
    }
}

#[test]
fn a_toast_closing_with_focus_hands_it_to_the_next_toast_else_the_one_before() {
    let mut rt = app();
    focus(&mut rt, "before");
    for key in [1, 2, 3] {
        add(&mut rt, key, Options::new(format!("Toast {key}")));
    }
    assert_eq!(listed(&rt), [toast_key(3), toast_key(2), toast_key(1)]);
    rt.update(|_, tx| tx.focus("toasts/toast/2", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), Some(toast_key(1)), "the next one");
    press_key(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), Some(toast_key(3)), "the one before");
    press_key(&mut rt, Key::Escape);
    assert_eq!(focused(&rt).as_deref(), Some("before"), "back");
}

#[test]
fn escape_leaves_a_toast_that_is_not_dismissible() {
    let mut rt = app();
    let kept = Options {
        dismissible: Some(false),
        ..Options::new("Unsaved changes")
    };
    add(&mut rt, 1, kept);
    rt.update(|_, tx| tx.focus("toasts/toast/1", true));
    rt.frame(FRAME);
    press_key(&mut rt, Key::Escape);
    assert_eq!(listed(&rt), [toast_key(1)]);
    assert!(rt.state.closed.is_empty());
}

#[test]
fn the_action_runs_then_closes_the_toast_and_the_close_button_closes_it() {
    let mut rt = app();
    add(&mut rt, 1, in_the_background());
    add(&mut rt, 2, in_the_background());
    let tree = rt.accessibility_json();
    let action = find(&tree, "toasts/toast/1/action").expect("the action");
    assert_eq!(
        (&action["role"], &action["name"]),
        (&"button".into(), &"Undo".into())
    );
    let close = find(&tree, "toasts/toast/1/close").expect("the close button");
    assert_eq!(close["name"], "Dismiss");
    click(&mut rt, "toasts/toast/1/action");
    assert_eq!(rt.state.actions, [1]);
    click(&mut rt, "toasts/toast/2/close");
    assert_eq!(rt.state.actions, [1]);
    assert_eq!(rt.state.closed, [(1, Reason::Action), (2, Reason::Close)]);
    assert_eq!(listed(&rt), Vec::<String>::new());
}

#[test]
fn a_toast_shown_while_a_modal_dialog_is_open_is_read_and_its_buttons_wait_for_the_dialog() {
    let mut rt = app();
    click(&mut rt, "settings");
    assert!(rt.state.overlays.is_open(ui_behaviors::PopupId("settings")));
    rt.update(|_, tx| tx.focus("notify", true));
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("notify"));
    press_key(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.toasts.machine().toasts().len(), 1);
    let heard = heard_over(&mut rt, 0.3);
    assert_eq!(heard, [polite("Saved in the background")]);
    let tree = rt.accessibility_json();
    assert!(find(&tree, &toast_key(9)).is_none(), "the dialog hides it");
    let toast = (rt.elements().into_iter())
        .find(|e| e.key.as_deref() == Some(toast_key(9).as_str()))
        .expect("the toast")
        .rect;
    let in_its_padding = rt.element_at(toast[0] + 2.0, toast[1] + 2.0);
    assert_eq!(
        in_its_padding.and_then(|top| top.key().map(str::to_owned)),
        Some(toast_key(9)),
        "it draws above the dialog"
    );

    rt.accessibility_action("toasts/toast/9/action", Ak::Click, None);
    rt.frame(FRAME);
    assert!(
        rt.state.actions.is_empty(),
        "an assistive click reaches nothing"
    );
    for _ in 0..4 {
        press_key(&mut rt, Key::Tab);
        let at = focused(&rt);
        assert!(
            at.as_deref().is_some_and(|key| !key.starts_with("toasts")),
            "{at:?}"
        );
    }
    assert!(rt.state.actions.is_empty());

    click(&mut rt, "toasts/toast/9/action");
    assert!(
        rt.state.actions.is_empty(),
        "a pointer press runs nothing on the toast"
    );
    assert!(rt.state.closed.is_empty());
    let open = rt.state.overlays.is_open(ui_behaviors::PopupId("settings"));
    assert!(!open, "it lands outside the dialog, which closes");
    assert_eq!(listed(&rt), [toast_key(9)]);
    click(&mut rt, "toasts/toast/9/action");
    assert_eq!(rt.state.actions, [9]);
    assert_eq!(rt.state.closed, [(9, Reason::Action)]);
}

#[test]
fn the_time_stops_while_the_window_is_hidden_or_inactive() {
    let mut rt = app();
    add(&mut rt, 1, Options::new("Saved"));
    wait(&mut rt, 1.0);
    rt.set_live_visible(false);
    rt.frame(FRAME);
    wait(&mut rt, 10.0);
    rt.set_live_visible(true);
    rt.frame(FRAME);
    assert_eq!(listed(&rt), [toast_key(1)]);
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    wait(&mut rt, 10.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    rt.window_focus(true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    wait(&mut rt, 3.8);
    assert_eq!(listed(&rt), [toast_key(1)], "about 4 s were left");
    wait(&mut rt, 0.4);
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
}

#[test]
fn an_error_is_read_assertively_and_toasts_shown_together_are_read_once_newest_first() {
    let mut rt = app();
    add(
        &mut rt,
        1,
        Options::new("Couldn't upload photo.").kind(Kind::Error),
    );
    let heard = heard_over(&mut rt, 0.3);
    assert_eq!(heard, [assertive("Couldn't upload photo.")]);
    rt.update(|s, tx| {
        toaster().add(s, 2, Options::new("Saved"), tx);
        toaster().add(s, 3, Options::new("Copied"), tx);
    });
    let heard = heard_over(&mut rt, 0.5);
    assert_eq!(heard, [polite("Copied. Saved")]);
}

#[test]
fn a_promise_toast_loads_then_shows_its_result_and_stays_closed_once_dismissed() {
    let mut rt = app();
    add(&mut rt, 1, Options::new("Saving").kind(Kind::Loading));
    wait(&mut rt, 20.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    let saved = Options::new("Saved").kind(Kind::Success);
    rt.update(move |s, tx| assert!(toaster().update(s, &1, saved, tx)));
    let heard = heard_over(&mut rt, 0.3);
    assert_eq!(heard, [polite("Saved")]);
    wait(&mut rt, 5.0);
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
    let late = Options::new("Saved again").kind(Kind::Success);
    rt.update(move |s, tx| assert!(!toaster().update(s, &1, late, tx)));
}

#[test]
fn enter_and_space_press_a_focused_toast_button_ahead_of_the_window_default() {
    fn with_a_default_button(s: &App, cx: &mut Cx<App>) -> El {
        let submit = button("submit").default_button();
        view(s, cx).child(submit.on_press(|s: &mut App| s.submitted += 1))
    }
    for key in [Key::Enter, Key::Text(" ".into())] {
        let mut rt = app_with(with_a_default_button);
        add(&mut rt, 1, in_the_background());
        add(&mut rt, 2, in_the_background());
        focus(&mut rt, "toasts/toast/1/action");
        press_key(&mut rt, key.clone());
        focus(&mut rt, "toasts/toast/2/close");
        press_key(&mut rt, key.clone());
        assert_eq!(rt.state.actions, [1], "{key:?}");
        let closed = [(1, Reason::Action), (2, Reason::Close)];
        assert_eq!(rt.state.closed, closed, "{key:?}");
        assert_eq!(rt.state.submitted, 0, "{key:?}");
    }
}

#[test]
fn a_toast_with_the_longest_lifetime_stays_and_the_poll_can_schedule_its_close() {
    let mut rt = app();
    let forever = Lifetime::For(Duration::MAX);
    add(&mut rt, 1, Options::new("Syncing").lifetime(forever));
    assert_eq!(heard_over(&mut rt, 0.3), [polite("Syncing")]);
    wait(&mut rt, 60.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    assert!(rt.state.closed.is_empty());
}

#[test]
fn focus_from_a_control_with_no_key_never_goes_back_to_one_focused_before_it() {
    fn with_a_control_with_no_key(s: &App, _: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let no_key = el().role("button").label("No key").focusable(true);
        let page = col()
            .gap(10.0)
            .child(button("away"))
            .child(no_key.size(80.0, 20.0))
            .child(button("last"));
        toaster().view(s, &mut layer);
        layer.mount(page).expect("the layer mounts")
    }
    fn focused_name(rt: &Runtime<App>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.label)
    }
    let mut rt = app_with(with_a_control_with_no_key);
    focus(&mut rt, "away");
    press_key(&mut rt, Key::Tab);
    assert_eq!(focused_name(&rt).as_deref(), Some("No key"));
    add(&mut rt, 1, in_the_background());
    press_key(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt), Some(toast_key(1)));
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.closed, [(1, Reason::Escape)]);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("last"),
        "Rune's own rescue: the page's last control, not away"
    );
}

#[test]
fn the_last_toast_closing_gives_focus_back_to_where_it_came_from_however_it_closes() {
    type Close = Box<dyn Fn(&mut Runtime<App>)>;
    fn app_dismisses(keys: &'static [u32]) -> impl Fn(&mut Runtime<App>) {
        move |rt| {
            rt.update(move |s, tx| {
                for key in keys {
                    assert!(toaster().dismiss(s, key, tx));
                }
            });
            rt.frame(FRAME);
        }
    }
    fn presses(button: &'static str) -> impl Fn(&mut Runtime<App>) {
        move |rt| {
            focus(rt, button);
            press_key(rt, Key::Enter);
        }
    }
    let ways: [(&str, Close, Reason); 6] = [
        (
            "dismiss_all",
            Box::new(|rt| {
                rt.update(|s, tx| toaster().dismiss_all(s, tx));
                rt.frame(FRAME);
            }),
            Reason::Programmatic,
        ),
        (
            "the app's dismiss of every toast in one change",
            Box::new(app_dismisses(&[3, 2, 1])),
            Reason::Programmatic,
        ),
        (
            "the app's dismiss of the last",
            Box::new(app_dismisses(&[3])),
            Reason::Programmatic,
        ),
        (
            "Escape",
            Box::new(|rt| press_key(rt, Key::Escape)),
            Reason::Escape,
        ),
        (
            "the close button",
            Box::new(presses("toasts/toast/3/close")),
            Reason::Close,
        ),
        (
            "the action",
            Box::new(presses("toasts/toast/3/action")),
            Reason::Action,
        ),
    ];
    for (how, close, reason) in ways {
        let mut rt = app();
        focus(&mut rt, "before");
        for key in [1, 2, 3] {
            add(&mut rt, key, in_the_background());
        }
        press_key(&mut rt, Key::Function(6));
        assert_eq!(focused(&rt), Some(toast_key(3)), "{how}");
        if !how.contains("every") && how != "dismiss_all" {
            app_dismisses(&[1, 2])(&mut rt);
            assert_eq!(listed(&rt), [toast_key(3)], "{how}");
        }
        close(&mut rt);
        rt.frame(FRAME);
        assert!(listed(&rt).is_empty(), "{how}");
        assert!(rt.state.closed.contains(&(3, reason)), "{how}");
        assert_eq!(focused(&rt).as_deref(), Some("before"), "{how}");
    }
}

#[test]
fn clearing_the_toasts_and_showing_new_ones_in_one_update_gives_focus_back() {
    type Clear = fn(&mut App, &mut Tx);
    let ways: [(&str, Clear); 2] = [
        ("dismiss_all", |s, tx| toaster().dismiss_all(s, tx)),
        ("the app's dismiss of each", |s, tx| {
            for key in [2, 1] {
                assert!(toaster().dismiss(s, &key, tx));
            }
        }),
    ];
    for (how, clear) in ways {
        let mut rt = app();
        focus(&mut rt, "before");
        for key in [1, 2] {
            add(&mut rt, key, in_the_background());
        }
        press_key(&mut rt, Key::Function(6));
        assert_eq!(focused(&rt), Some(toast_key(2)), "{how}");
        rt.update(move |s, tx| {
            clear(s, tx);
            toaster().add(s, 3, in_the_background(), tx);
        });
        rt.frame(FRAME);
        assert_eq!(focused(&rt).as_deref(), Some("before"), "{how}");
        let tree = rt.accessibility_json();
        let region = find(&tree, "toasts").expect("the region");
        let named = (region["role"].as_str(), region["name"].as_str());
        assert_eq!(named, (Some("region"), Some("Notifications")), "{how}");
        assert_eq!(listed(&rt), [toast_key(3)], "{how}");
        press_key(&mut rt, Key::Function(6));
        assert_eq!(focused(&rt), Some(toast_key(3)), "F6 after {how}");
    }
}

#[test]
fn the_app_hears_a_timed_out_toast_close_before_a_late_call_reuses_its_key() {
    fn reusing() -> Toaster<App, u32> {
        toaster().on_dismiss(|s: &mut App, key, reason, _: &mut Tx| {
            let queued = s.toasts.machine().get(&key).is_some();
            assert!(
                !queued,
                "{key} is queued as the app hears it closed for {reason:?}"
            );
            s.closed.push((key, reason));
        })
    }
    fn app_polls_first(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        let app = |s: &mut App, now: f64, tx: &mut Tx| {
            let ran_out = s.toasts.machine().remaining(&1, now) == Some(0.0);
            if ran_out {
                reusing().add(s, 1, in_the_background(), tx);
                assert!(reusing().dismiss(s, &2, tx));
            }
            ran_out
        };
        let toasts = |s: &mut App, now: f64, tx: &mut Tx| reusing().poll(s, now, tx);
        WINDOW.poll_with(s, now, tx, &[&app, &toasts])
    }
    let mut rt = app();
    rt.poll = Some(app_polls_first);
    let brief = Options::new("Saved").lifetime(Lifetime::For(Duration::from_millis(1)));
    rt.update(move |s, tx| {
        reusing().add(s, 1, brief, tx);
        reusing().add(s, 2, in_the_background(), tx);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    let heard = [(1, Reason::Timeout), (2, Reason::Programmatic)];
    assert_eq!(rt.state.closed, heard);
    assert_eq!(listed(&rt), [toast_key(1)]);
}

#[test]
fn a_toast_a_late_call_closes_in_the_poll_leaves_in_that_frame_though_the_call_returns_false() {
    fn app_updates_first(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        let app = |s: &mut App, now: f64, tx: &mut Tx| {
            if s.toasts.machine().remaining(&1, now) == Some(0.0) {
                assert!(!toaster().update(s, &1, Options::new("Too late"), tx));
            }
            false
        };
        let toasts = |s: &mut App, now: f64, tx: &mut Tx| toaster().poll(s, now, tx);
        WINDOW.poll_with(s, now, tx, &[&app, &toasts])
    }
    let mut rt = app();
    rt.poll = Some(app_updates_first);
    let brief = Options::new("Saved").lifetime(Lifetime::For(Duration::from_millis(1)));
    rt.update(move |s, tx| toaster().add(s, 1, brief, tx));
    rt.frame(0.0);
    assert_eq!(listed(&rt), [toast_key(1)]);
    rt.frame(FRAME);
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
    assert!(listed(&rt).is_empty());
}

#[test]
fn readings_due_at_a_late_call_and_at_the_poll_of_one_frame_are_read_in_turn() {
    fn app_updates_first(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        let app = |s: &mut App, now: f64, tx: &mut Tx| {
            if s.toasts.machine().remaining(&1, now) == Some(0.0) {
                assert!(!toaster().update(s, &3, Options::new("Not queued"), tx));
            }
            false
        };
        let toasts = |s: &mut App, now: f64, tx: &mut Tx| toaster().poll(s, now, tx);
        WINDOW.poll_with(s, now, tx, &[&app, &toasts])
    }
    let mut rt = app();
    rt.state.toasts = ToasterState::new(Config {
        max_visible: 1,
        ..Config::default()
    });
    rt.poll = Some(app_updates_first);
    rt.update(|s, _| {
        // A `Tx` no runtime made asks for no wake, so no poll runs until the frame 0.3 s on.
        let tx = &mut Tx::default();
        let older = Options::new("Original older toast").lifetime(Lifetime::UntilDismissed);
        toaster().add(s, 2, older, tx);
        let newest = Options::new("Newest toast").kind(Kind::Error);
        let newest = newest.lifetime(Lifetime::For(Duration::from_millis(200)));
        toaster().add(s, 1, newest, tx);
        assert!(toaster().update(s, &2, Options::new("Older toast"), tx));
    });
    let mut link = listening(&mut rt);
    rt.frame(0.3 - FRAME);
    let heard = [assertive("Newest toast"), polite("Older toast")];
    assert_eq!(read_out(&mut rt, &mut link), heard);
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
    assert_eq!(listed(&rt), [toast_key(2)]);
    assert!(heard_over(&mut rt, 0.2).is_empty());
}

/// Three toasts that show one at a time, each read as it shows: "First" at 0.1 s, "Second" at
/// 0.25 s and "Third" at 0.5 s, as the two before close at 0.15 s and 0.4 s. The older two are
/// updated after the first pushes them out of view, so each is read as it shows again. A `Tx`
/// no runtime made asks for no wake, so nothing reads them until the app's next call or poll.
fn three_in_turn(rt: &mut Runtime<App>, kinds: [Kind; 2]) {
    rt.state.toasts = ToasterState::new(Config {
        max_visible: 1,
        ..Config::default()
    });
    rt.update(move |s, _| {
        let tx = &mut Tx::default();
        let brief =
            |title, ms| Options::new(title).lifetime(Lifetime::For(Duration::from_millis(ms)));
        toaster().add(s, 3, Options::new("Not read yet"), tx);
        toaster().add(s, 2, brief("Not read yet", 250), tx);
        toaster().add(s, 1, brief("First", 150).kind(kinds[0]), tx);
        assert!(toaster().update(s, &2, brief("Second", 250).kind(kinds[1]), tx));
        let third = Options::new("Third").lifetime(Lifetime::UntilDismissed);
        assert!(toaster().update(s, &3, third, tx));
    });
}

fn window_only(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

/// Each is read once, and Rune reads the assertive reading first.
#[test]
fn what_an_update_reads_and_what_the_next_frame_reads_are_each_read_once() {
    let (error, success) = (Kind::Error, Kind::Success);
    let cases = [
        (
            0.11,
            [error, success],
            [assertive("First"), polite("Second. Third")],
        ),
        (
            0.11,
            [success, error],
            [assertive("Second. Third"), polite("First")],
        ),
        (
            0.499,
            [error, success],
            [assertive("First. Second"), polite("Third")],
        ),
        (
            0.499,
            [success, error],
            [assertive("First. Second"), polite("Third")],
        ),
    ];
    for (at, kinds, heard) in cases {
        let mut rt = app();
        rt.poll = Some(window_only);
        three_in_turn(&mut rt, kinds);
        let mut link = listening(&mut rt);
        rt.frame(at - FRAME);
        assert!(read_out(&mut rt, &mut link).is_empty());
        rt.update(|s, tx| assert!(!toaster().update(s, &98, Options::new("Not queued"), tx)));
        rt.poll = Some(poll);
        rt.frame(0.5 - at);
        assert_eq!(read_out(&mut rt, &mut link), heard, "{at} s, {kinds:?}");
        assert_eq!(
            rt.state.closed,
            [(1, Reason::Timeout), (2, Reason::Timeout)]
        );
        assert!(heard_over(&mut rt, 0.2).is_empty());
    }
}

#[test]
fn no_reading_is_read_twice() {
    fn calls_but_never_polls_the_toaster(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        WINDOW.poll(s, now, tx);
        assert!(!toaster().update(s, &98, Options::new("Not queued"), tx));
        !s.closed.is_empty()
    }
    let mut rt = app();
    let mut link = listening(&mut rt);
    rt.poll = Some(calls_but_never_polls_the_toaster);
    three_in_turn(&mut rt, [Kind::Error, Kind::Success]);
    rt.frame(0.5 - FRAME);
    assert_eq!(read_out(&mut rt, &mut link), [assertive("First. Second")]);
    rt.poll = Some(poll);
    rt.frame(0.0);
    assert_eq!(read_out(&mut rt, &mut link), [polite("Third")]);

    let mut rt = app();
    let mut link = listening(&mut rt);
    three_in_turn(&mut rt, [Kind::Error, Kind::Success]);
    rt.frame(0.05);
    rt.frame(0.07);
    assert_eq!(read_out(&mut rt, &mut link), [assertive("First")]);
    rt.poll = Some(window_only);
    rt.frame(0.08);
    rt.update_if(|s, tx| toaster().update(s, &98, Options::new("Not queued"), tx));
    assert_eq!(rt.state.closed, [(1, Reason::Timeout)]);
    rt.poll = Some(poll);
    rt.frame(0.06);
    assert_eq!(read_out(&mut rt, &mut link), [polite("Second")]);
}

#[test]
fn a_modal_that_opens_again_covers_the_toasts_each_time() {
    let mut rt = app();
    for i in 1..=4 {
        add(&mut rt, i, in_the_background());
        let target = format!("toasts/toast/{i}/action");
        click(&mut rt, "settings");
        assert!(find(&rt.accessibility_json(), &target).is_none());
        assert!(!rt.accessibility_action(&target, Ak::Click, None));
        press_key(&mut rt, Key::Escape);
        assert!(find(&rt.accessibility_json(), &target).is_some());
        click(&mut rt, &target);
        assert_eq!(rt.state.actions.last(), Some(&i));
        assert!(listed(&rt).is_empty());
    }
}
