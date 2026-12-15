use crate::common;

use common::drive::{FRAME, SHIFT, click, focused, has, node, plain, rect, space, states};
use rune::accesskit::Action as Ak;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{Toolbar, lens};
use ui_behaviors::toolbar::DisabledItems;
use ui_behaviors::{Item, LayoutDirection, Orientation, RowKind, Selection};

struct Tool {
    key: &'static str,
    kind: RowKind,
    enabled: bool,
}

impl Item for Tool {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.key
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

fn tool(key: &'static str, kind: RowKind, enabled: bool) -> Tool {
    Tool { key, kind, enabled }
}

fn tools() -> Vec<Tool> {
    vec![
        tool("Text style", RowKind::GroupHeader, true),
        tool("Bold", RowKind::Choice, true),
        tool("Italic", RowKind::Choice, true),
        tool("History", RowKind::GroupHeader, true),
        tool("Undo", RowKind::Choice, true),
        tool("Redo", RowKind::Choice, false),
        tool("line", RowKind::Separator, true),
        tool("Help", RowKind::Choice, true),
    ]
}

struct Editor {
    tools: Vec<Tool>,
    bar: ui_behaviors::Toolbar<&'static str>,
    dir: LayoutDirection,
    width: Option<f32>,
    pressed: Vec<&'static str>,
    default_presses: usize,
    app_keys: Vec<String>,
}

fn toolbar() -> Toolbar<Editor, Vec<Tool>> {
    Toolbar::new("format", lens!(Editor => tools, bar))
        .row(|_, row| text(row.label.to_string()).size(60.0, 24.0))
        .on_press(|s: &mut Editor, key, _: &mut Tx| s.pressed.push(key))
}

fn stop<S: 'static>(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Editor, cx: &mut Cx<Editor>) -> El {
    let shortcut = el()
        .key("shortcut")
        .role("button")
        .label("Focus the toolbar")
        .size(60.0, 24.0)
        .on_press(|s: &mut Editor, tx: &mut Tx| {
            toolbar().focus(s, tx);
        });
    let bar = toolbar().view(s, cx, "Formatting", s.dir);
    let bar = match s.width {
        Some(width) => bar.w(width).scroll_x(),
        None => bar,
    };
    col()
        .child(stop::<Editor>("before"))
        .child(bar)
        .child(stop::<Editor>("after"))
        .child(shortcut)
        .child(
            el().key("default")
                .role("button")
                .label("Default")
                .size(60.0, 24.0)
                .default_button()
                .on_press(|s: &mut Editor| s.default_presses += 1),
        )
        .on_key(|s: &mut Editor, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?}", ev.key));
            false
        })
}

fn editor(bar: ui_behaviors::Toolbar<&'static str>) -> Runtime<Editor> {
    let s = Editor {
        tools: tools(),
        bar,
        dir: LayoutDirection::LeftToRight,
        width: None,
        pressed: Vec::new(),
        default_presses: 0,
        app_keys: Vec::new(),
    };
    let mut rt = Runtime::new(s, view, (640.0, 240.0), Env::default());
    rt.frame(0.0);
    rt
}

fn item(name: &str) -> String {
    format!("format/row/{name}")
}

fn ring(name: &str) -> String {
    format!("format/row/{name}(ring)")
}

fn tab(rt: &mut Runtime<Editor>, shift: bool) -> String {
    let mods = if shift { SHIFT } else { Mods::default() };
    common::drive::key(rt, Key::Tab, mods);
    focused(rt)
}

fn focus(rt: &mut Runtime<Editor>, key: &str) {
    let key = key.to_owned();
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn ax_click(rt: &mut Runtime<Editor>, key: &str) {
    rt.accessibility_action(key, Ak::Click, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn the_tree_has_a_named_toolbar_its_named_groups_and_its_buttons() {
    let rt = editor(ui_behaviors::Toolbar::new());
    let bar = node(&rt, "format");
    assert_eq!(
        (
            bar["role"].as_str(),
            bar["name"].as_str(),
            bar["orientation"].as_str()
        ),
        (Some("toolbar"), Some("Formatting"), Some("horizontal"))
    );
    for (group, items) in [
        ("Text style", ["Bold", "Italic"]),
        ("History", ["Undo", "Redo"]),
    ] {
        let node = node(&rt, &item(group));
        assert_eq!(
            (node["role"].as_str(), node["name"].as_str()),
            (Some("group"), Some(group))
        );
        let named: Vec<&str> = node["children"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["role"] == "button")
            .filter_map(|c| c["name"].as_str())
            .collect();
        assert_eq!(named, items, "{group}");
    }
    assert_eq!(states(&node(&rt, &item("Redo"))), ["disabled"]);
    assert_eq!(node(&rt, &item("Help"))["role"], "button");
    assert!(!has(&rt, &item("line")), "the separator is only drawn");
}

#[test]
fn tab_enters_on_the_first_enabled_item_then_on_the_one_focused_last() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, "before");
    assert_eq!(tab(&mut rt, false), ring("Bold"));
    assert_eq!(tab(&mut rt, false), "after(ring)", "one Tab stop");
    assert_eq!(tab(&mut rt, true), ring("Bold"));
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), ring("Undo"));
    assert_eq!(tab(&mut rt, false), "after(ring)");
    assert_eq!(tab(&mut rt, true), ring("Undo"));
    assert_eq!(tab(&mut rt, true), "before(ring)");
    assert_eq!(tab(&mut rt, false), ring("Undo"));
}

#[test]
fn the_arrows_walk_every_item_past_headers_and_the_separator_and_wrap() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, &item("Bold"));
    let mut walk = Vec::new();
    for _ in 0..5 {
        plain(&mut rt, Key::Right);
        walk.push(focused(&rt));
    }
    assert_eq!(
        walk,
        [
            ring("Italic"),
            ring("Undo"),
            ring("Redo"),
            ring("Help"),
            ring("Bold")
        ]
    );
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), ring("Help"));
    plain(&mut rt, Key::Home);
    assert_eq!(focused(&rt), ring("Bold"));
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), ring("Help"));
    assert!(rt.state.app_keys.is_empty(), "{:?}", rt.state.app_keys);
}

#[test]
fn right_to_left_left_goes_on_and_vertical_moves_on_down() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    rt.state.dir = LayoutDirection::RightToLeft;
    focus(&mut rt, &item("Bold"));
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), ring("Italic"));

    let mut rt = editor(ui_behaviors::Toolbar::new().with_orientation(Orientation::Vertical));
    assert_eq!(node(&rt, "format")["orientation"], "vertical");
    focus(&mut rt, &item("Bold"));
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), ring("Italic"));
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), ring("Italic"));
    assert_eq!(rt.state.app_keys, ["Right"]);
}

#[test]
fn enter_space_a_pointer_press_and_an_assistive_click_press_an_enabled_item() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, &item("Bold"));
    plain(&mut rt, Key::Enter);
    space(&mut rt);
    click(&mut rt, &item("Undo"));
    assert_eq!(focused(&rt), item("Undo"), "the press focuses Undo");
    ax_click(&mut rt, &item("Help"));
    assert_eq!(rt.state.pressed, ["Bold", "Bold", "Undo", "Help"]);
    assert_eq!(rt.state.default_presses, 0);
    assert_eq!(tab(&mut rt, false), "after(ring)");
    assert_eq!(
        tab(&mut rt, true),
        ring("Undo"),
        "the pointer moved the Tab stop"
    );
}

#[test]
fn a_disabled_item_takes_focus_and_does_nothing() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, &item("Redo"));
    for key in [Key::Enter, Key::Text(" ".into()), Key::Down, Key::Up] {
        plain(&mut rt, key);
    }
    ax_click(&mut rt, &item("Redo"));
    click(&mut rt, &item("Redo"));
    assert_eq!(focused(&rt), item("Redo"));
    assert!(rt.state.pressed.is_empty(), "{:?}", rt.state.pressed);
    assert_eq!(rt.state.default_presses, 0);
    assert!(rt.state.app_keys.is_empty(), "{:?}", rt.state.app_keys);
}

#[test]
fn skipped_disabled_items_take_no_focus_and_still_read_as_disabled() {
    let mut rt = editor(ui_behaviors::Toolbar::new().with_disabled_items(DisabledItems::Skipped));
    focus(&mut rt, &item("Undo"));
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), ring("Help"));
    assert_eq!(states(&node(&rt, &item("Redo"))), ["disabled"]);
}

#[test]
fn an_arrow_across_the_axis_typed_text_and_a_modified_arrow_reach_the_app() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, &item("Bold"));
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Text("b".into()));
    common::drive::key(&mut rt, Key::Right, SHIFT);
    assert_eq!(focused(&rt), ring("Bold"));
    assert_eq!(rt.state.app_keys, ["Down", "Text(\"b\")", "Right"]);
}

#[test]
fn a_shortcut_focuses_the_item_holding_the_tab_stop() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    focus(&mut rt, &item("Undo"));
    focus(&mut rt, "before");
    ax_click(&mut rt, "shortcut");
    assert_eq!(focused(&rt), ring("Undo"));
}

fn settle(rt: &mut Runtime<Editor>) {
    for _ in 0..30 {
        rt.frame(FRAME);
    }
}

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

#[test]
fn home_and_end_reveal_the_item_they_land_on_in_a_toolbar_that_scrolls() {
    let mut rt = editor(ui_behaviors::Toolbar::new());
    rt.update(|s: &mut Editor, _: &mut Tx| s.width = Some(120.0));
    settle(&mut rt);
    assert!(!inside(rect(&rt, "format"), rect(&rt, &item("Help"))));
    focus(&mut rt, "before");
    assert_eq!(tab(&mut rt, false), ring("Bold"));
    for (key, to) in [(Key::End, "Help"), (Key::Home, "Bold")] {
        plain(&mut rt, key);
        settle(&mut rt);
        assert_eq!(focused(&rt), ring(to));
        assert!(
            inside(rect(&rt, "format"), rect(&rt, &item(to))),
            "{to} at {:?} in a toolbar at {:?}",
            rect(&rt, &item(to)),
            rect(&rt, "format")
        );
    }
}

#[test]
fn focus_stays_on_an_item_the_app_moves_to_another_group() {
    for full_keyboard_access in [true, false] {
        let mut rt = editor(ui_behaviors::Toolbar::new());
        rt.set_full_keyboard_access(full_keyboard_access);
        focus(&mut rt, &item("Undo"));
        rt.update(|s: &mut Editor, _: &mut Tx| {
            let undo = s.tools.remove(4);
            s.tools.insert(3, undo);
        });
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(focused(&rt), ring("Undo"), "fka={full_keyboard_access}");
        let style: Vec<String> = node(&rt, &item("Text style"))["children"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["role"] == "button")
            .filter_map(|c| c["name"].as_str().map(str::to_owned))
            .collect();
        assert_eq!(
            style,
            ["Bold", "Italic", "Undo"],
            "fka={full_keyboard_access}"
        );
    }
}

struct Toggles {
    tools: Vec<Tool>,
    bar: ui_behaviors::Toolbar<&'static str>,
    on: Selection<&'static str>,
}

fn toggles_view(s: &Toggles, cx: &mut Cx<Toggles>) -> El {
    Toolbar::new("format", lens!(Toggles => tools, bar))
        .row(|s: &Toggles, row| {
            text(row.label.to_string())
                .size(60.0, 24.0)
                .checked(s.on.stored_contains(row.key))
        })
        .on_press(|s: &mut Toggles, key, _: &mut Tx| {
            s.on.toggle(&s.tools, &key);
        })
        .view(s, cx, "Formatting", LayoutDirection::LeftToRight)
}

fn toggles(on: Selection<&'static str>, names: [&'static str; 3]) -> Runtime<Toggles> {
    let s = Toggles {
        tools: names
            .map(|name| tool(name, RowKind::Choice, name != "Locked"))
            .into(),
        bar: ui_behaviors::Toolbar::new(),
        on,
    };
    let mut rt = Runtime::new(s, toggles_view, (640.0, 240.0), Env::default());
    rt.frame(0.0);
    rt
}

fn read(rt: &Runtime<Toggles>) -> Vec<String> {
    rt.state
        .tools
        .iter()
        .map(|tool| {
            let node = node(rt, &item(tool.key));
            assert_eq!(node["role"], "button");
            let mut states = states(&node);
            states.retain(|state| *state != "focused");
            format!("{} {}", tool.key, states.join(" "))
        })
        .collect()
}

#[test]
fn toggles_of_which_one_is_pressed_read_pressed_or_not_and_a_second_press_clears_it() {
    let mut rt = toggles(Selection::single(false), ["Left", "Center", "Right"]);
    let none = ["Left unchecked", "Center unchecked", "Right unchecked"];
    assert_eq!(read(&rt), none);
    common::drive::key(&mut rt, Key::Tab, Mods::default());
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), ring("Center"));
    assert_eq!(read(&rt), none, "an arrow presses nothing");
    space(&mut rt);
    assert_eq!(
        read(&rt),
        ["Left unchecked", "Center checked", "Right unchecked"]
    );
    click(&mut rt, &item("Right"));
    assert_eq!(
        read(&rt),
        ["Left unchecked", "Center unchecked", "Right checked"]
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(read(&rt), none);
}

#[test]
fn toggles_of_which_several_are_pressed_each_flip_and_a_locked_one_stays_pressed() {
    let names = ["Bold", "Locked", "Italic"];
    let mut on = Selection::multi(false);
    on.set(
        &names.map(|name| tool(name, RowKind::Choice, true))[..],
        ["Locked"],
    );
    let mut rt = toggles(on, names);
    for name in ["Locked", "Bold", "Italic"] {
        click(&mut rt, &item(name));
    }
    assert_eq!(
        read(&rt),
        ["Bold checked", "Locked disabled checked", "Italic checked"]
    );
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), ring("Locked"));
    space(&mut rt);
    plain(&mut rt, Key::Left);
    space(&mut rt);
    assert_eq!(
        read(&rt),
        [
            "Bold unchecked",
            "Locked disabled checked",
            "Italic checked"
        ]
    );
}
