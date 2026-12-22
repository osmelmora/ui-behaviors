use crate::common;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, focused, has, node, plain, rect, states};
use rune::rune_a11y::Action as Ak;
use rune::{
    Cx, El, Env, GrowthSpec, Key, KeyEvent, LiveRegion, Mods, PhysicalInput, Runtime, ScrollSpec,
    TouchPhase, Tx, col, el, row, text,
};

const H: f32 = 20.0;
const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};
/// ⌘ as a native macOS key event carries it.
const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: true,
};
/// Control on macOS: never `cmd`.
const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};

#[derive(Clone, Copy, Debug)]
enum Disabled {
    /// `disabled(true)`, with the row's own press handler on.
    Hard,
    /// `aria_disabled(true)` and `aria_disabled_pressable(true)`, with no press handler of its own.
    Pressable,
}

#[derive(Clone)]
struct RowSpec {
    key: String,
    level: u32,
    expanded: Option<bool>,
    disabled: Option<Disabled>,
    selected: bool,
    position_and_set_size: (usize, usize),
}

#[derive(Default)]
struct Rig {
    rows: Vec<RowSpec>,
    active: usize,
    consume: bool,
    live_only: bool,
    focus_group: bool,
    positions: bool,
    beside: bool,
    busy_row: Option<usize>,
    version: u64,
    log: Vec<String>,
    polled_focus: Vec<Option<String>>,
}

fn spec(
    key: &str,
    level: u32,
    expanded: Option<bool>,
    position_and_set_size: (usize, usize),
) -> RowSpec {
    RowSpec {
        key: key.into(),
        level,
        expanded,
        disabled: None,
        selected: false,
        position_and_set_size,
    }
}

fn outline(count: usize) -> Vec<RowSpec> {
    let mut rows = vec![
        spec("fruits", 1, Some(true), (1, 3)),
        spec("apple", 2, None, (1, 3)),
        spec("banana", 2, None, (2, 3)),
        spec("cherry", 2, None, (3, 3)),
        spec("veg", 1, Some(false), (2, 3)),
    ];
    for i in 5..count {
        rows.push(spec(&format!("leaf{i}"), 1, None, (3, 3)));
    }
    rows
}

fn tree_row(s: &Rig, i: usize) -> El {
    let r = &s.rows[i];
    let key = r.key.clone();
    let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
    let press = move |s: &mut Rig, tx: &mut Tx| {
        let at = s.rows.iter().position(|r| r.key == k1).unwrap();
        if let Some(open) = s.rows[at].expanded {
            s.rows[at].expanded = Some(!open);
        }
        s.log.push(format!("row {k1} focused={:?}", tx.focused()));
    };
    let mut item = el()
        .key(key.clone())
        .role("treeitem")
        .label(key.clone())
        .level(r.level)
        .w_full()
        .h(H)
        .child(
            row()
                .key(format!("{key}/surface"))
                .a11y_hidden()
                .w_full()
                .h(H)
                .on_press(move |s: &mut Rig, tx: &mut Tx| {
                    let m = tx.mods();
                    s.log.push(format!(
                        "surface {k2} shift={} cmd={} alt={}",
                        m.shift, m.cmd, m.alt
                    ));
                })
                .child({
                    let indicator = el().key(format!("{key}/indicator")).size(16.0, 16.0);
                    if r.expanded.is_none() {
                        indicator
                    } else {
                        indicator.on_press(move |s: &mut Rig, tx: &mut Tx| {
                            s.log.push(format!("indicator {k3} alt={}", tx.mods().alt));
                        })
                    }
                })
                .child(text(key.clone())),
        );
    if let Some(open) = r.expanded {
        item = item.expanded(open);
    }
    item = match r.disabled {
        None => item.on_press(press),
        Some(Disabled::Hard) => item.on_press(press).disabled(true),
        Some(Disabled::Pressable) => item.aria_disabled(true).aria_disabled_pressable(true),
    };
    if s.focus_group {
        item = item.focus_selected(r.selected);
    }
    if s.positions {
        item = item.position_in_set(r.position_and_set_size.0, r.position_and_set_size.1);
    }
    if s.busy_row == Some(i) {
        item = item.busy(true);
    }
    item
}

fn on_key(s: &mut Rig, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.log.push(format!("key {:?} {}", ev.key, mods(ev.mods)));
    if s.live_only {
        tx.live_only();
    }
    let n = s.rows.len();
    match ev.key {
        Key::Down => s.active = (s.active + 1).min(n - 1),
        Key::Up => s.active = s.active.saturating_sub(1),
        Key::End => s.active = n - 1,
        Key::Home => s.active = 0,
        _ => return s.consume,
    }
    let key = s.rows[s.active].key.clone();
    tx.scroll_into_view_in("tree", key);
    true
}

fn mods(m: Mods) -> String {
    let names = [
        (m.shift, "shift"),
        (m.ctrl, "ctrl"),
        (m.alt, "alt"),
        (m.cmd, "cmd"),
    ];
    names
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .collect::<Vec<_>>()
        .join("+")
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let mut host = col()
        .key("tree")
        .role("tree")
        .label("Files")
        .focusable(true)
        .size(240.0, 100.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .active_descendant(s.rows[s.active].key.clone())
        .on_key(on_key)
        .child(
            col()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    s.rows.len(),
                    H,
                    |s: &Rig, i| s.rows[i].key.clone().into(),
                    tree_row,
                )
                .virtual_rows_version((s.rows.len(), s.version)),
        )
        .children(s.beside.then(|| {
            el().key("beside")
                .role("treeitem")
                .label("beside")
                .w_full()
                .h(H)
        }));
    if s.focus_group {
        host = host.focus_group();
    }
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        host,
        el().key("after").focusable(true).size(40.0, 20.0),
        el().key("default")
            .default_button()
            .size(40.0, 20.0)
            .on_press(|s: &mut Rig| s.log.push("default button".into())),
    ])
}

fn rig(count: usize, setup: impl FnOnce(&mut Rig)) -> Runtime<Rig> {
    let mut s = Rig {
        rows: outline(count),
        consume: true,
        ..Rig::default()
    };
    setup(&mut s);
    let mut rt = Runtime::new(s, view, (320.0, 240.0), Env::default());
    rt.poll = Some(|s: &mut Rig, _, tx: &mut Tx| {
        s.polled_focus.push(tx.focused().map(str::to_owned));
        false
    });
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn keyed(rt: &mut Runtime<Rig>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn tab_in(rt: &mut Runtime<Rig>) {
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(rt, Key::Tab);
}

fn drain(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn press_at(rt: &mut Runtime<Rig>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn tree_node(rt: &Runtime<Rig>) -> rune::rune_json::Value {
    node(rt, "tree")
}

fn child_roles(tree: &rune::rune_json::Value) -> Vec<String> {
    tree["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            format!(
                "{} {}",
                c["role"].as_str().unwrap_or("-"),
                c["key"].as_str().unwrap_or("-")
            )
        })
        .collect()
}

#[test]
fn an_active_descendant_tree_keeps_focus_and_names_a_virtual_row() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "tree(ring)", "Tab focuses the host");
    assert_eq!(tree_node(&rt)["activeDescendant"], "fruits");
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "tree(ring)",
        "a key move keeps focus on the host"
    );
    assert_eq!(tree_node(&rt)["activeDescendant"], "apple");
    let fruits = node(&rt, "fruits");
    assert_eq!(fruits["level"], 1, "level is the 1-based depth");
    assert!(states(&fruits).contains(&"expanded"));
    assert!(states(&node(&rt, "veg")).contains(&"collapsed"));
    let apple = node(&rt, "apple");
    assert_eq!(apple["level"], 2);
    let apple_states = states(&apple);
    assert!(
        !apple_states.contains(&"expanded") && !apple_states.contains(&"collapsed"),
        "a row with no expanded state reads neither: {apple_states:?}"
    );
}

#[test]
fn rows_are_direct_accessible_children_of_the_tree() {
    let rt = rig(8, |_| {});
    let roles = child_roles(&tree_node(&rt));
    assert!(!roles.is_empty());
    assert!(
        roles.iter().all(|r| r.starts_with("tree-item ")),
        "the unkeyed virtual stack and the hidden press surfaces add no node: {roles:?}"
    );
    let fruits = node(&rt, "fruits");
    assert_eq!(fruits["name"], "fruits");
    assert!(
        fruits["children"].as_array().is_none_or(|c| c.is_empty()),
        "the a11y-hidden surface and indicator leave the row a leaf node: {fruits}"
    );
}

#[test]
fn a_focus_group_host_reads_rows_unselected_and_a_plain_host_reads_no_state() {
    let grouped = rig(8, |s| {
        s.focus_group = true;
        s.rows[2].selected = true;
    });
    assert!(states(&node(&grouped, "banana")).contains(&"selected"));
    assert!(states(&node(&grouped, "apple")).contains(&"unselected"));
    let plain_host = rig(8, |s| s.rows[2].selected = true);
    for key in ["apple", "banana"] {
        let n = node(&plain_host, key);
        let st = states(&n);
        assert!(
            !st.contains(&"selected") && !st.contains(&"unselected"),
            "{key} carries no selected state without a focus group: {st:?}"
        );
    }
}

#[test]
fn virtual_rows_number_flat_and_a_position_puts_the_last_size_on_the_container() {
    let flat = rig(8, |_| {});
    let tree = tree_node(&flat);
    assert!(
        tree["setSize"].is_null(),
        "the flat count goes on the virtual container, which an unkeyed stack drops"
    );
    let apple = node(&flat, "apple");
    assert_eq!(
        apple["position"], 2,
        "apple reads its flat index, not 1 of 3"
    );
    assert!(
        apple["setSize"].is_null(),
        "a row carries no set size of its own"
    );
    let numbered = rig(8, |s| s.positions = true);
    let tree = tree_node(&numbered);
    assert_eq!(node(&numbered, "apple")["position"], 1);
    assert_eq!(
        tree["setSize"], 3,
        "the last mounted row's size wins on the container, for every row"
    );
}

#[test]
fn a_row_beside_the_virtual_rows_gets_no_position_from_rune() {
    let rt = rig(8, |s| s.beside = true);
    assert_eq!(node(&rt, "apple")["position"], 2);
    assert!(
        node(&rt, "beside")["position"].is_null(),
        "only a virtual row is numbered by its list"
    );
}

#[test]
fn the_hosts_on_key_sees_every_tree_key_first() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    drain(&mut rt);
    let keys = [
        (Key::Right, Mods::default()),
        (Key::Left, Mods::default()),
        (Key::Right, ALT),
        (Key::Text("*".into()), Mods::default()),
        (Key::Text("*".into()), CMD),
        (Key::Down, SHIFT),
        (Key::Home, SHIFT),
        (Key::Command('a'), CMD),
        (Key::Text("a".into()), CTRL),
        (Key::Text(" ".into()), CTRL),
        (Key::Enter, Mods::default()),
        (Key::Text(" ".into()), Mods::default()),
        (Key::PageDown, Mods::default()),
    ];
    for (key, mods) in keys.clone() {
        keyed(&mut rt, key, mods);
    }
    let seen = drain(&mut rt);
    let expected: Vec<String> = keys
        .iter()
        .map(|(k, m)| format!("key {k:?} {}", mods(*m)))
        .collect();
    assert_eq!(
        seen, expected,
        "each key reaches on_key once, and nothing else runs"
    );
    assert_eq!(focused(&rt), "tree(ring)");
}

#[test]
fn enter_and_space_consumed_by_the_host_press_no_row_and_no_default_button() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    drain(&mut rt);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        drain(&mut rt),
        ["key Enter ", "key Text(\" \") "],
        "no row press, no default button"
    );
    rt.update(|s, _| s.consume = false);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        drain(&mut rt),
        ["key Enter ", "default button"],
        "an unconsumed Enter on the host goes to the default button"
    );
}

#[test]
fn tab_reaches_the_hosts_on_key_before_focus_moves() {
    let mut rt = rig(8, |s| s.consume = false);
    tab_in(&mut rt);
    drain(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(drain(&mut rt), ["key Tab "]);
    assert_eq!(
        focused(&rt),
        "after(ring)",
        "an unconsumed Tab still moves on"
    );
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: SHIFT,
    });
    assert_eq!(
        rt.state.log,
        Vec::<String>::new(),
        "Shift+Tab on another element"
    );
}

#[test]
fn an_unconsumed_letter_moves_nothing_and_page_down_scrolls() {
    let mut rt = rig(40, |s| s.consume = false);
    tab_in(&mut rt);
    let before = rect(&rt, "fruits")[1];
    plain(&mut rt, Key::Text("v".into()));
    assert_eq!(
        focused(&rt),
        "tree(ring)",
        "no row is focusable: type-select finds none"
    );
    assert_eq!(tree_node(&rt)["activeDescendant"], "fruits");
    plain(&mut rt, Key::PageDown);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    assert!(has(&rt, "tree"));
    let moved = before
        - rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("fruits") && !e.exiting)
            .map_or(f32::MAX, |e| e.rect[1]);
    assert!(moved > 0.0, "PageDown scrolls the viewport: moved {moved}");
}

#[test]
fn live_only_skips_a_taken_keys_commit_and_is_taken_back_from_a_passed_one() {
    let mut rt = rig(40, |s| s.live_only = true);
    rt.check_live_only(false);
    tab_in(&mut rt);
    // Let focus and the virtual rows settle before counting the key's commits.
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    let commits = |rt: &mut Runtime<Rig>, k: Key| {
        let before = rune::commit_generation();
        plain(rt, k);
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        rune::commit_generation() - before
    };
    assert_eq!(commits(&mut rt, Key::Escape), 0, "taken, live only");
    rt.state.consume = false;
    assert!(
        commits(&mut rt, Key::PageDown) > 0,
        "passed on: Rune's page scroll takes it and commits"
    );
}

#[test]
fn a_mouse_press_on_the_surface_or_the_indicator_runs_only_that_target_once() {
    let mut rt = rig(8, |_| {});
    let r = rect(&rt, "banana/surface");
    press_at(&mut rt, (r[0] + r[2] - 10.0, r[1] + H / 2.0));
    assert_eq!(
        drain(&mut rt),
        ["surface banana shift=false cmd=false alt=false"]
    );
    let at = center(&rt, "fruits/indicator");
    press_at(&mut rt, at);
    assert_eq!(drain(&mut rt), ["indicator fruits alt=false"]);
    assert_eq!(
        rt.state.rows[0].expanded,
        Some(true),
        "the outer row's press never ran"
    );
}

#[test]
fn a_press_on_an_indicator_with_no_press_of_its_own_is_the_surfaces() {
    let mut rt = rig(8, |_| {});
    let at = center(&rt, "apple/indicator");
    press_at(&mut rt, at);
    assert_eq!(
        drain(&mut rt),
        ["surface apple shift=false cmd=false alt=false"]
    );
}

#[test]
fn a_press_on_a_surface_reads_the_held_modifiers() {
    let mut rt = rig(8, |_| {});
    for (held, expected) in [
        (SHIFT, "surface apple shift=true cmd=false alt=false"),
        (CMD, "surface apple shift=false cmd=true alt=false"),
        (CTRL, "surface apple shift=false cmd=false alt=false"),
    ] {
        rt.physical_input(PhysicalInput::Modifiers(held));
        rt.frame(FRAME);
        let r = rect(&rt, "apple/surface");
        press_at(&mut rt, (r[0] + r[2] - 10.0, r[1] + H / 2.0));
        assert_eq!(drain(&mut rt), [expected]);
    }
    rt.physical_input(PhysicalInput::Modifiers(ALT));
    rt.frame(FRAME);
    let at = center(&rt, "veg/indicator");
    press_at(&mut rt, at);
    assert_eq!(drain(&mut rt), ["indicator veg alt=true"]);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.frame(FRAME);
}

#[test]
fn a_touch_tap_on_the_surface_or_the_indicator_runs_only_that_target_once() {
    let mut rt = rig(8, |_| {});
    let r = rect(&rt, "cherry/surface");
    let (x, y) = (r[0] + r[2] - 10.0, r[1] + H / 2.0);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Ended, x, y, 0.05);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        ["surface cherry shift=false cmd=false alt=false"]
    );
    let (x, y) = center(&rt, "veg/indicator");
    rt.touch(2, TouchPhase::Started, x, y, 0.5);
    rt.frame(FRAME);
    rt.touch(2, TouchPhase::Ended, x, y, 0.55);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(drain(&mut rt), ["indicator veg alt=false"]);
}

#[test]
fn a_cancelled_touch_a_dragging_touch_or_a_wheel_presses_nothing() {
    let mut rt = rig(40, |_| {});
    let r = rect(&rt, "apple/surface");
    let (x, y) = (r[0] + r[2] - 10.0, r[1] + H / 2.0);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.frame(FRAME);
    rt.touch(1, TouchPhase::Cancelled, x, y, 0.05);
    rt.frame(FRAME);
    assert_eq!(drain(&mut rt), Vec::<String>::new(), "a cancelled touch");
    rt.touch(2, TouchPhase::Started, x, y, 0.5);
    rt.frame(FRAME);
    rt.touch(2, TouchPhase::Moved, x, y - 40.0, 0.55);
    rt.frame(FRAME);
    rt.touch(2, TouchPhase::Ended, x, y - 40.0, 0.6);
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        Vec::<String>::new(),
        "a touch that scrolled"
    );
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.wheel(x, y, -60.0);
    for _ in 0..5 {
        rt.frame(FRAME);
    }
    assert_eq!(drain(&mut rt), Vec::<String>::new(), "a wheel");
}

#[test]
fn assistive_click_expand_and_collapse_reach_only_the_outer_rows_press() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    drain(&mut rt);
    let veg_actions = node(&rt, "veg")["actions"].clone();
    assert!(
        veg_actions.to_string().contains("expand") && !veg_actions.to_string().contains("collapse"),
        "a collapsed branch offers Expand: {veg_actions}"
    );
    assert!(rt.accessibility_action("veg", Ak::Expand, None));
    rt.frame(FRAME);
    assert!(
        !rt.accessibility_action("veg", Ak::Expand, None),
        "Expand is refused on an expanded row"
    );
    assert!(rt.accessibility_action("veg", Ak::Collapse, None));
    rt.frame(FRAME);
    assert!(
        !rt.accessibility_action("veg", Ak::Collapse, None),
        "Collapse is refused on a collapsed row"
    );
    assert!(rt.accessibility_action("apple", Ak::Click, None));
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        [
            "row veg focused=Some(\"tree\")",
            "row veg focused=Some(\"tree\")",
            "row apple focused=Some(\"tree\")"
        ],
        "each runs the outer row's press once and neither lane inside; focus still names the \
         host, so it can't tell assistive technology from a pointer"
    );
    assert_eq!(
        focused(&rt),
        "tree(ring)",
        "an assistive press moves no focus"
    );
    assert!(
        !rt.accessibility_action("apple/surface", Ak::Click, None),
        "the hidden surface takes no assistive press"
    );
}

#[test]
fn a_disabled_row_offers_no_actions_and_its_surface_takes_a_press_only_when_the_row_opts_in() {
    for (disabled, heard) in [
        (Disabled::Hard, &[][..]),
        (
            Disabled::Pressable,
            &["surface veg shift=false cmd=false alt=false"],
        ),
    ] {
        let mut rt = rig(8, |s| s.rows[4].disabled = Some(disabled));
        let veg = node(&rt, "veg");
        assert!(states(&veg).contains(&"disabled"), "{disabled:?}");
        assert_eq!(
            veg["actions"],
            rune::rune_json::json!(["scroll-into-view"]),
            "{disabled:?}: no click, expand or collapse"
        );
        assert!(
            !rt.accessibility_action("veg", Ak::Click, None),
            "{disabled:?}: Rune refuses an assistive press"
        );
        rt.frame(FRAME);
        assert_eq!(drain(&mut rt), Vec::<String>::new(), "{disabled:?}");
        let r = rect(&rt, "veg/surface");
        press_at(&mut rt, (r[0] + r[2] - 10.0, r[1] + H / 2.0));
        assert_eq!(drain(&mut rt), heard, "{disabled:?}");
    }
}

#[test]
fn poll_sees_focus_leave_by_tab_and_by_a_press_elsewhere() {
    let mut rt = rig(8, |s| s.consume = false);
    tab_in(&mut rt);
    rt.state.polled_focus.clear();
    rt.frame(FRAME);
    assert_eq!(
        rt.state.polled_focus.last().cloned().flatten().as_deref(),
        Some("tree")
    );
    plain(&mut rt, Key::Tab);
    assert_eq!(
        rt.state.polled_focus.last().cloned().flatten().as_deref(),
        Some("after")
    );
    plain(&mut rt, Key::Tab);
    let (x, y) = center(&rt, "before");
    press_at(&mut rt, (x, y));
    assert_eq!(
        rt.state.polled_focus.last().cloned().flatten().as_deref(),
        Some("before")
    );
}

#[test]
fn poll_still_names_the_host_across_a_window_blur() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.state.polled_focus.clear();
    rt.frame(FRAME);
    assert_eq!(
        rt.state.polled_focus,
        [Some("tree".to_owned())],
        "a blurred window keeps its focused element"
    );
    rt.window_focus(true);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "tree(ring)");
}

#[test]
fn a_reveal_in_the_handler_that_grows_the_rows_scrolls_to_the_new_row() {
    let mut rt = rig(8, |_| {});
    tab_in(&mut rt);
    rt.update(|s, tx| {
        for i in 0..200 {
            s.rows.push(spec(&format!("new{i}"), 1, None, (1, 1)));
        }
        s.active = s.rows.len() - 1;
        tx.scroll_into_view_in("tree", "new199");
    });
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    let row = rect(&rt, "new199");
    let host = rect(&rt, "tree");
    assert!(
        row[1] >= host[1] - 0.5 && row[1] + row[3] <= host[1] + host[3] + 0.5,
        "the new last row is in view: {row:?} in {host:?}"
    );
    assert_eq!(tree_node(&rt)["activeDescendant"], "new199");
}

#[test]
fn a_new_rows_version_at_the_same_count_rebuilds_mounted_rows() {
    let mut rt = rig(8, |_| {});
    rt.update(|s, _| {
        s.rows.swap(5, 6);
        s.version += 1;
    });
    rt.frame(FRAME);
    let keys: Vec<String> = child_roles(&tree_node(&rt));
    assert_eq!(keys[5], "tree-item leaf6");
    assert_eq!(keys[6], "tree-item leaf5");
}

/// Rune reads a listening reader every announcement, in turn (`toaster_rune_facts`), and the
/// tree holds the first while none listens. Rune `272a23c` kept only the last.
#[test]
fn every_announcement_a_handler_makes_is_read_and_the_tree_holds_the_first() {
    let mut rt = rig(8, |_| {});
    rt.update(|_, tx| {
        tx.announce("Loading", LiveRegion::Polite);
        tx.announce("2 selected", LiveRegion::Polite);
    });
    rt.frame(FRAME);
    assert_eq!(announced(&rt), "Loading");
}

/// Rune `272a23c` left busy out of the JSON.
#[test]
fn busy_reaches_accesskit_and_the_json() {
    let rt = rig(8, |s| s.busy_row = Some(4));
    let tree = rt.accessibility_tree();
    let busy: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.is_busy())
        .filter_map(|(_, n)| n.author_id())
        .collect();
    assert_eq!(busy, ["veg"], "Rune sets busy on the AccessKit node");
    let veg = node(&rt, "veg");
    assert!(
        veg.to_string().contains("busy"),
        "the accessibility JSON shows it: {veg}"
    );
}
