use crate::common;

use common::drive::{FRAME, SHIFT, click, focus, focused, node, plain, space, states};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, row};

const NAMES: [&str; 3] = ["Bold", "Italic", "Link"];

#[derive(Default)]
struct Bar {
    stop: usize,
    focus_changes: Vec<(String, bool)>,
    presses: Vec<String>,
    default_presses: usize,
    app_keys: Vec<String>,
    return_presses: bool,
    key_handlers: bool,
}

fn item(s: &Bar, i: usize) -> El {
    let name = NAMES[i];
    let item = el()
        .key(name)
        .role("button")
        .label(name)
        .size(60.0, 24.0)
        .focusable(true)
        .tab_index(if s.stop == i { 0 } else { -1 })
        .on_focus_change(move |s: &mut Bar, focused, _: &mut Tx| {
            s.focus_changes.push((name.into(), focused));
            if focused {
                s.stop = i;
            }
        })
        .on_press(move |s: &mut Bar| s.presses.push(name.into()));
    let item = match s.key_handlers {
        true => item.on_key(|_: &mut Bar, _: &KeyEvent, _: &mut Tx| false),
        false => item,
    };
    match s.return_presses {
        true => item.press_on_return(),
        false => item,
    }
}

fn stop<S: 'static>(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Bar, _: &mut Cx<Bar>) -> El {
    let bar = row()
        .key("bar")
        .role("toolbar")
        .label("Formatting")
        .children((0..NAMES.len()).map(|i| item(s, i)))
        .child(
            el().key("line")
                .role("separator")
                .orientation(rune::Orientation::Vertical)
                .size(1.0, 24.0),
        )
        .child(
            row()
                .key("history")
                .role("group")
                .label("History")
                .child(stop::<Bar>("undo")),
        );
    col()
        .child(stop::<Bar>("before"))
        .child(bar)
        .child(stop::<Bar>("after"))
        .child(
            el().key("default")
                .role("button")
                .label("Default")
                .size(60.0, 24.0)
                .default_button()
                .on_press(|s: &mut Bar| s.default_presses += 1),
        )
        .on_key(|s: &mut Bar, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?}", ev.key));
            false
        })
}

fn runtime(bar: Bar, full_keyboard_access: bool) -> Runtime<Bar> {
    let mut rt = Runtime::new(bar, view, (480.0, 240.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn tab(rt: &mut Runtime<Bar>, shift: bool) -> String {
    let mods = if shift { SHIFT } else { Mods::default() };
    rt.key(KeyEvent {
        key: Key::Tab,
        mods,
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    focused(rt)
}

#[test]
fn tab_skips_a_negative_tab_index_and_stops_on_the_zero_one_with_keyboard_access_on_or_off() {
    for full_keyboard_access in [true, false] {
        let mut rt = runtime(
            Bar {
                stop: 1,
                key_handlers: true,
                ..Bar::default()
            },
            full_keyboard_access,
        );
        focus(&mut rt, "before");
        let walk = [
            tab(&mut rt, false),
            tab(&mut rt, false),
            tab(&mut rt, false),
        ];
        assert_eq!(
            walk,
            ["Italic(ring)", "undo(ring)", "after(ring)"],
            "fka={full_keyboard_access}"
        );
        let back = [tab(&mut rt, true), tab(&mut rt, true), tab(&mut rt, true)];
        assert_eq!(
            back,
            ["undo(ring)", "Italic(ring)", "before(ring)"],
            "fka={full_keyboard_access}"
        );
    }
}

#[test]
fn without_keyboard_access_an_item_with_no_key_handler_is_no_tab_stop() {
    let mut rt = runtime(Bar::default(), false);
    focus(&mut rt, "before");
    assert_eq!(tab(&mut rt, false), "undo(ring)");
}

#[test]
fn every_way_focus_lands_on_an_item_reports_it_and_the_stop_follows() {
    let mut rt = runtime(
        Bar {
            key_handlers: true,
            ..Bar::default()
        },
        true,
    );
    focus(&mut rt, "Link");
    assert_eq!(rt.state.stop, 2, "Tx::focus on a negative tab index");
    click(&mut rt, "Italic");
    assert_eq!(focused(&rt), "Italic", "a press focuses it, with no ring");
    assert_eq!(rt.state.stop, 1);
    assert_eq!(tab(&mut rt, false), "undo(ring)");
    assert_eq!(tab(&mut rt, true), "Italic(ring)");
    assert_eq!(
        rt.state.focus_changes,
        [
            ("Link".to_string(), true),
            ("Link".to_string(), false),
            ("Italic".to_string(), true),
            ("Italic".to_string(), false),
            ("Italic".to_string(), true),
        ]
    );
}

#[test]
fn an_arrow_no_handler_takes_moves_no_focus_and_reaches_the_window() {
    let mut rt = runtime(
        Bar {
            key_handlers: true,
            ..Bar::default()
        },
        true,
    );
    focus(&mut rt, "Bold");
    for key in [
        Key::Right,
        Key::Down,
        Key::Left,
        Key::Up,
        Key::Home,
        Key::End,
    ] {
        plain(&mut rt, key);
        assert_eq!(focused(&rt), "Bold(ring)");
    }
    assert_eq!(
        rt.state.app_keys,
        ["Right", "Down", "Left", "Up", "Home", "End"]
    );
}

#[test]
fn enter_presses_the_default_button_unless_the_item_presses_on_return() {
    let mut rt = runtime(
        Bar {
            key_handlers: true,
            ..Bar::default()
        },
        true,
    );
    focus(&mut rt, "Bold");
    plain(&mut rt, Key::Enter);
    assert_eq!((rt.state.presses.len(), rt.state.default_presses), (0, 1));
    space(&mut rt);
    assert_eq!(rt.state.presses, ["Bold"]);

    let mut rt = runtime(
        Bar {
            key_handlers: true,
            return_presses: true,
            ..Bar::default()
        },
        true,
    );
    focus(&mut rt, "Bold");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.presses, ["Bold"]);
    assert_eq!(rt.state.default_presses, 0);
}

#[test]
fn the_toolbar_and_a_group_read_with_their_roles_and_a_keyed_separator_reads_as_a_splitter() {
    let rt = runtime(Bar::default(), true);
    let bar = node(&rt, "bar");
    assert_eq!(
        (bar["role"].as_str(), bar["name"].as_str()),
        (Some("toolbar"), Some("Formatting"))
    );
    assert_eq!(
        node(&rt, "line")["role"],
        "splitter",
        "Rune reads a separator as decoration only while it has no key, label, focus or press. \
         Rune `272a23c` read every separator that didn't drag as decoration"
    );
    let group = node(&rt, "history");
    assert_eq!(
        (group["role"].as_str(), group["name"].as_str()),
        (Some("group"), Some("History"))
    );
    assert!(states(&node(&rt, "Bold")).is_empty());
}

#[derive(Default)]
struct Moving {
    in_style: bool,
    returns_focus: bool,
}

fn moving_view(s: &Moving, _: &mut Cx<Moving>) -> El {
    let undo = el()
        .key("undo")
        .role("button")
        .label("Undo")
        .size(60.0, 24.0)
        .focusable(true)
        .on_key(|_: &mut Moving, _: &KeyEvent, _: &mut Tx| false);
    let undo = match s.returns_focus {
        true => undo.focus_return("undo"),
        false => undo,
    };
    let group = |key: &'static str| row().key(key).role("group").child(el().size(60.0, 24.0));
    let (style, history) = match s.in_style {
        true => (group("style").child(undo), group("history")),
        false => (group("style"), group("history").child(undo)),
    };
    col()
        .child(stop::<Moving>("before"))
        .child(row().key("bar").role("toolbar").child(style).child(history))
        .child(stop::<Moving>("after"))
}

fn moved(returns_focus: bool, full_keyboard_access: bool) -> String {
    let moving = Moving {
        in_style: false,
        returns_focus,
    };
    let mut rt = Runtime::new(moving, moving_view, (480.0, 240.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    focus(&mut rt, "undo");
    rt.update(|s: &mut Moving, _: &mut Tx| s.in_style = true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    focused(&rt)
}

#[test]
fn focus_leaves_an_element_that_moves_to_another_parent_unless_it_returns_focus_to_its_own_key() {
    for full_keyboard_access in [true, false] {
        assert_eq!(
            moved(false, full_keyboard_access),
            "after(ring)",
            "fka={full_keyboard_access}"
        );
        assert_eq!(
            moved(true, full_keyboard_access),
            "undo(ring)",
            "fka={full_keyboard_access}"
        );
    }
}
