use crate::common;

use common::drive::{FRAME, SHIFT, center, focus, focused, node, plain, rect, states};
use rune::accesskit::Action as Ak;
use rune::{Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, Tx, col, el, row};

const LIST: &str = "tl";
const NAMES: [&str; 4] = ["Alpha", "Beta", "Gamma", "Delta"];

#[derive(Clone, Copy, Default, PartialEq)]
enum Group {
    #[default]
    Presentation,
    Core,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Scroll {
    #[default]
    None,
    Strip,
    Nested,
    PageOnly,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum KeyReveal {
    #[default]
    InStrip,
    Unscoped,
    InStripThenTheStrip,
    Nothing,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum PanelKind {
    #[default]
    StaticWithKeys,
    StaticWithoutKeys,
    Interactive,
}

/// How the disabled tab is disabled.
#[derive(Clone, Copy, Default)]
enum Disable {
    /// `aria_disabled(true)` after `focusable(true)`: still focusable.
    #[default]
    Aria,
    /// `disabled(true)` before `focusable(true)`.
    Before,
    /// `disabled(true)` after `focusable(true)`.
    After,
}

#[derive(Clone, Copy, PartialEq)]
enum KeepFocus {
    PreserveFocusOnPress,
    KeepsTextSelection,
}

#[derive(Default)]
struct Strip {
    names: Vec<String>,
    sel: usize,
    disabled: Option<usize>,
    disable: Disable,
    disabled_keeps: Option<KeepFocus>,
    group: Group,
    vertical: bool,
    rtl: bool,
    scroll: Scroll,
    own_keys: bool,
    key_reveal: KeyReveal,
    page_filler_above: f32,
    default_button: bool,
    panel: PanelKind,
    presses: Vec<String>,
    default_presses: usize,
    app_keys: Vec<String>,
}

fn tabs() -> Strip {
    Strip {
        names: NAMES.map(String::from).into(),
        ..Strip::default()
    }
}

fn many(n: usize) -> Strip {
    Strip {
        names: (0..n).map(|i| format!("Tab{i:02}")).collect(),
        own_keys: true,
        scroll: Scroll::Strip,
        ..Strip::default()
    }
}

fn tab_key(name: &str) -> String {
    format!("t-{}", name.to_lowercase())
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut Strip, _: &KeyEvent, _: &mut Tx| false)
}

fn select(s: &mut Strip, i: usize) {
    if s.disabled != Some(i) {
        s.sel = i;
    }
}

fn own_key(s: &mut Strip, i: usize, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let n = s.names.len();
    let (back, ahead) = match (s.vertical, s.rtl) {
        (true, _) => (Key::Up, Key::Down),
        (false, false) => (Key::Left, Key::Right),
        (false, true) => (Key::Right, Key::Left),
    };
    let to = match &ev.key {
        k if *k == ahead => Some((i + 1) % n),
        k if *k == back => Some((i + n - 1) % n),
        Key::Home => Some(0),
        Key::End => Some(n - 1),
        _ => None,
    };
    if let Some(to) = to {
        let key = tab_key(&s.names[to]);
        tx.focus(key.clone(), true);
        match s.key_reveal {
            KeyReveal::InStrip => tx.scroll_into_view_in(LIST, key),
            KeyReveal::Unscoped => tx.scroll_into_view(key),
            KeyReveal::InStripThenTheStrip => {
                tx.scroll_into_view_in(LIST, key);
                tx.scroll_into_view(LIST);
            }
            KeyReveal::Nothing => {}
        }
        return true;
    }
    match &ev.key {
        Key::Enter => {
            select(s, i);
            true
        }
        Key::Text(t) if t == " " => {
            select(s, i);
            true
        }
        Key::Text(_) | Key::Up | Key::Down | Key::Left | Key::Right => true,
        _ => false,
    }
}

fn tab(s: &Strip, i: usize) -> El {
    let name = &s.names[i];
    let disabled = s.disabled == Some(i);
    let tab = el()
        .key(tab_key(name))
        .role("tab")
        .label(name.clone())
        .size(60.0, 24.0);
    let mut tab = match (disabled, s.disable) {
        (true, Disable::Aria) => tab.focusable(true).aria_disabled(true),
        (true, Disable::Before) => tab.disabled(true).focusable(true),
        (true, Disable::After) => tab.focusable(true).disabled(true),
        (false, _) => tab.focusable(true),
    };
    tab = match (disabled, s.disabled_keeps) {
        (true, Some(KeepFocus::PreserveFocusOnPress)) => tab.preserve_focus_on_press(true),
        (true, Some(KeepFocus::KeepsTextSelection)) => tab.keeps_text_selection(),
        _ => tab,
    };
    tab = tab
        .focus_selected(i == s.sel)
        .position_in_set(i + 1, s.names.len());
    if !disabled {
        tab = tab.on_press(move |s: &mut Strip, _: &mut Tx| {
            s.presses.push(s.names[i].clone());
            s.sel = i;
        });
    }
    if s.own_keys {
        tab = tab.on_key(move |s: &mut Strip, ev: &KeyEvent, tx: &mut Tx| own_key(s, i, ev, tx));
    }
    tab
}

fn list(s: &Strip) -> El {
    let axis = || if s.vertical { col() } else { row() };
    let tabs = (0..s.names.len()).map(|i| tab(s, i));
    let list = axis().key(LIST).role("tablist").label("Sections");
    let mut list = match s.group {
        Group::Presentation => list.child(axis().role("presentation").focus_group().children(tabs)),
        Group::Core => list.focus_group().children(tabs),
    };
    if s.rtl {
        list = list.dir(Direction::Rtl);
    }
    match (s.scroll, s.vertical) {
        (Scroll::None | Scroll::PageOnly, _) => list,
        (_, false) => list.w(200.0).h(24.0).scroll_x(),
        (_, true) => list.w(60.0).h(96.0).scroll(ScrollSpec {
            stick_bottom: false,
        }),
    }
}

fn panel(s: &Strip) -> El {
    let panel = col()
        .key("panel")
        .role("tabpanel")
        .labelled_by(tab_key(&s.names[s.sel]))
        .size(200.0, 40.0);
    match s.panel {
        PanelKind::StaticWithKeys => panel
            .focusable(true)
            .on_key(|_: &mut Strip, _: &KeyEvent, _: &mut Tx| false),
        PanelKind::StaticWithoutKeys => panel.focusable(true),
        PanelKind::Interactive => panel.child(stop("in-panel")),
    }
}

fn view(s: &Strip, _: &mut Cx<Strip>) -> El {
    let body = if s.vertical { row() } else { col() };
    let mut after = stop("after");
    if s.default_button {
        after = after
            .default_button()
            .on_press(|s: &mut Strip| s.default_presses += 1);
    }
    let shortcut = el()
        .key("shortcut")
        .role("button")
        .label("Show the last tab")
        .size(60.0, 24.0)
        .on_press(|s: &mut Strip, tx: &mut Tx| {
            s.sel = s.names.len() - 1;
            tx.scroll_into_view_in(LIST, tab_key(&s.names[s.sel]));
        });
    let page = col()
        .key("content")
        .child(stop("before"))
        .child(body.child(list(s)).child(panel(s)))
        .child(after)
        .child(shortcut)
        .on_key(|s: &mut Strip, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?} {:?}", ev.mods, ev.key));
            false
        });
    match s.scroll {
        Scroll::Nested | Scroll::PageOnly => col()
            .key("page")
            .w(400.0)
            .h(300.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(el().size(10.0, s.page_filler_above))
            .child(page.child(el().size(10.0, 900.0))),
        Scroll::None | Scroll::Strip => page,
    }
}

fn runtime(s: Strip) -> Runtime<Strip> {
    let mut rt = Runtime::new(s, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn tab_from_before(rt: &mut Runtime<Strip>) {
    focus(rt, "before");
    plain(rt, Key::Tab);
}

fn with(rt: &mut Runtime<Strip>, key: Key, mods: Mods) {
    common::drive::key(rt, key, mods);
}

fn walk(rt: &mut Runtime<Strip>, shift: bool, n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            with(rt, Key::Tab, if shift { SHIFT } else { Mods::default() });
            focused(rt)
        })
        .collect()
}

fn scroll_settles(rt: &mut Runtime<Strip>) {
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

fn press(rt: &mut Runtime<Strip>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn ax_click(rt: &mut Runtime<Strip>, key: &str) {
    rt.accessibility_action(key, Ak::Click, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn core_tablist_moves_on_both_axes_and_presses_every_tab_it_lands_on() {
    let mut rt = runtime(Strip {
        group: Group::Core,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "t-beta(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "t-gamma(ring)",
        "a horizontal core tablist moves on Down too"
    );
    assert_eq!(
        rt.state.presses,
        ["Beta", "Gamma"],
        "every core move presses the tab it lands on, so the adapter owns the arrows"
    );
}

#[test]
fn core_tablist_type_selects_on_shift_letter() {
    let mut rt = runtime(Strip {
        group: Group::Core,
        ..tabs()
    });
    tab_from_before(&mut rt);
    with(&mut rt, Key::Text("G".into()), SHIFT);
    assert_eq!(focused(&rt), "t-gamma(ring)");
    assert_eq!(
        rt.state.presses,
        ["Gamma"],
        "Shift+G type-selects and presses in a core tablist, so the group can't be the tablist"
    );
}

#[test]
fn presentation_group_passes_shift_text_to_the_app_and_type_selects_nothing() {
    let mut rt = runtime(Strip {
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    rt.state.app_keys.clear();
    with(&mut rt, Key::Text("G".into()), SHIFT);
    assert_eq!(focused(&rt), "t-alpha(ring)", "no type-select");
    assert!(rt.state.presses.is_empty());
    assert_eq!(rt.state.app_keys.len(), 1, "the app's handler got Shift+G");
    plain(&mut rt, Key::Text("g".into()));
    assert_eq!(focused(&rt), "t-alpha(ring)");
    assert_eq!(
        rt.state.app_keys.len(),
        1,
        "a plain letter the tab consumes reaches nothing else"
    );
}

#[test]
fn presentation_group_leaves_the_tree_and_the_tablist_keeps_its_tabs_and_set_size() {
    for vertical in [false, true] {
        let rt = runtime(Strip {
            disabled: Some(1),
            vertical,
            ..tabs()
        });
        let list = node(&rt, LIST);
        assert_eq!(list["role"], "tab-list");
        assert_eq!(list["name"], "Sections");
        assert_eq!(list["setSize"], 4, "the size lands on the tablist");
        let children = list["children"].as_array().expect("tabs");
        let keys: Vec<_> = children.iter().map(|c| c["key"].clone()).collect();
        assert_eq!(
            keys,
            ["t-alpha", "t-beta", "t-gamma", "t-delta"],
            "the tabs are the tablist's own children: the presentation group is pruned"
        );
        for (i, tab) in children.iter().enumerate() {
            assert_eq!(tab["role"], "tab");
            assert_eq!(tab["position"], i + 1);
            assert!(tab.get("setSize").is_none(), "the size isn't on the tab");
        }
        assert!(states(&children[0]).contains(&"selected"));
        assert!(states(&children[1]).contains(&"unselected"));
        assert!(states(&children[1]).contains(&"disabled"));
        let panel = node(&rt, "panel");
        assert_eq!(panel["role"], "tab-panel");
        assert_eq!(panel["name"], "Alpha", "labelled_by copies the tab's words");
        let all = rt.accessibility_json().to_string();
        assert!(
            !all.contains("controls") && !all.contains("orientation"),
            "Rune has no controls or orientation, vertical={vertical}"
        );
    }
}

#[test]
fn labelled_by_follows_the_selection_on_rebuild() {
    let mut rt = runtime(tabs());
    ax_click(&mut rt, "t-gamma");
    assert_eq!(node(&rt, "panel")["name"], "Gamma");
    assert!(states(&node(&rt, "t-gamma")).contains(&"selected"));
}

#[test]
fn an_assistive_technology_click_presses_a_tab_without_focusing_it() {
    let mut rt = runtime(tabs());
    ax_click(&mut rt, "t-gamma");
    assert_eq!(rt.state.presses, ["Gamma"]);
    assert_eq!(focused(&rt), "");
}

#[test]
fn a_tab_handler_moves_focus_and_its_true_keeps_the_group_from_moving_or_pressing() {
    let mut rt = runtime(Strip {
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(
        focused(&rt),
        "t-beta(ring)",
        "tx.focus from on_key shows the ring"
    );
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "t-beta(ring)",
        "a consumed arrow moves nothing"
    );
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "t-delta(ring)");
    assert!(
        rt.state.presses.is_empty(),
        "the group's press-on-move never ran: {:?}",
        rt.state.presses
    );
}

#[test]
fn modified_arrows_and_page_keys_pass_to_the_app_and_move_nothing() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    let mut rt = runtime(Strip {
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    for (key, mods) in [
        (Key::Right, SHIFT),
        (Key::Right, alt),
        (Key::Right, cmd),
        (Key::Home, SHIFT),
        (Key::PageDown, Mods::default()),
        (Key::PageUp, Mods::default()),
    ] {
        rt.state.app_keys.clear();
        with(&mut rt, key.clone(), mods);
        assert_eq!(focused(&rt), "t-alpha(ring)", "{mods:?} {key:?}");
        assert_eq!(rt.state.app_keys.len(), 1, "the app got {mods:?} {key:?}");
    }
    assert!(rt.state.presses.is_empty());
}

#[test]
fn enter_on_a_tab_presses_the_default_button_unless_the_tab_handles_it() {
    let mut rt = runtime(Strip {
        default_button: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.default_presses, 1, "an unhandled Enter");
    assert_eq!(rt.state.sel, 0);

    let mut rt = runtime(Strip {
        default_button: true,
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.default_presses, 0, "a handled Enter");
    assert_eq!(rt.state.sel, 1);
}

#[test]
fn space_handled_on_a_tab_presses_nothing_more() {
    let mut rt = runtime(Strip {
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.sel, 1);
    assert!(
        rt.state.presses.is_empty(),
        "Rune's own Space press didn't run after the handler took it"
    );
}

#[test]
fn only_aria_disabled_lets_a_disabled_tab_take_focus() {
    let mut rt = runtime(Strip {
        disabled: Some(1),
        disable: Disable::Aria,
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(
        focused(&rt),
        "t-beta(ring)",
        "aria_disabled(true) takes focus"
    );
    assert_eq!(rt.state.sel, 0);

    // `disabled` refuses tx.focus whatever the builder order, since anomalyco/rune#2132.
    for disable in [Disable::Before, Disable::After] {
        let mut rt = runtime(Strip {
            disabled: Some(1),
            disable,
            own_keys: true,
            ..tabs()
        });
        tab_from_before(&mut rt);
        plain(&mut rt, Key::Right);
        assert_eq!(
            focused(&rt),
            "t-alpha(ring)",
            "disabled(true) refuses tx.focus"
        );
    }
}

#[test]
fn a_pointer_press_focuses_a_disabled_tab_unless_it_keeps_focus_either_way() {
    let pressed = |keeps| {
        let mut rt = runtime(Strip {
            disabled: Some(1),
            disabled_keeps: keeps,
            own_keys: true,
            ..tabs()
        });
        tab_from_before(&mut rt);
        press(&mut rt, "t-beta");
        let after = focused(&rt);
        assert_eq!(rt.state.sel, 0, "a disabled tab is never selected");
        assert!(rt.state.presses.is_empty());
        focus(&mut rt, "t-alpha");
        plain(&mut rt, Key::Right);
        assert_eq!(focused(&rt), "t-beta(ring)", "arrows still focus it");
        after
    };
    assert_eq!(
        pressed(None),
        "t-beta",
        "Rune focuses a pressed focusable element"
    );
    assert_eq!(
        pressed(Some(KeepFocus::PreserveFocusOnPress)),
        "t-alpha",
        "preserve_focus_on_press keeps focus where it was, on a focusable element too"
    );
    assert_eq!(
        pressed(Some(KeepFocus::KeepsTextSelection)),
        "t-alpha",
        "keeps_text_selection keeps focus where it was"
    );
}

#[test]
fn without_full_keyboard_access_a_key_handler_keeps_the_tabs_one_tab_stop() {
    let mut rt = runtime(Strip { sel: 1, ..tabs() });
    rt.set_full_keyboard_access(false);
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 1),
        ["panel(ring)"],
        "tabs with no key handler are skipped"
    );

    let mut rt = runtime(Strip {
        sel: 1,
        own_keys: true,
        ..tabs()
    });
    rt.set_full_keyboard_access(false);
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 3),
        ["t-beta(ring)", "panel(ring)", "after(ring)"],
        "the selected tab is the strip's one stop"
    );
}

#[test]
fn without_full_keyboard_access_a_focusable_panel_needs_a_key_handler() {
    for (panel, expected) in [
        (PanelKind::StaticWithKeys, ["t-alpha(ring)", "panel(ring)"]),
        (
            PanelKind::StaticWithoutKeys,
            ["t-alpha(ring)", "after(ring)"],
        ),
    ] {
        let mut rt = runtime(Strip {
            own_keys: true,
            panel,
            ..tabs()
        });
        rt.set_full_keyboard_access(false);
        focus(&mut rt, "before");
        assert_eq!(walk(&mut rt, false, 2), expected);
    }
}

#[test]
fn tab_enters_on_the_selected_tab_then_the_panel_or_its_first_control() {
    let mut rt = runtime(Strip {
        sel: 2,
        own_keys: true,
        ..tabs()
    });
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 3),
        ["t-gamma(ring)", "panel(ring)", "after(ring)"]
    );
    assert_eq!(walk(&mut rt, true, 2), ["panel(ring)", "t-gamma(ring)"]);

    let mut rt = runtime(Strip {
        sel: 2,
        own_keys: true,
        panel: PanelKind::Interactive,
        ..tabs()
    });
    focus(&mut rt, "before");
    assert_eq!(walk(&mut rt, false, 2), ["t-gamma(ring)", "in-panel(ring)"]);
    assert_eq!(walk(&mut rt, true, 1), ["t-gamma(ring)"]);
}

#[test]
fn shift_tab_back_lands_on_the_selected_tab_not_the_one_last_focused() {
    let mut rt = runtime(Strip {
        own_keys: true,
        ..tabs()
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "t-gamma(ring)");
    assert_eq!(walk(&mut rt, false, 1), ["panel(ring)"]);
    assert_eq!(walk(&mut rt, true, 1), ["t-alpha(ring)"]);
}

#[test]
fn dir_on_the_tablist_lays_the_presentation_group_out_right_to_left() {
    let rt = runtime(Strip {
        rtl: true,
        ..tabs()
    });
    assert!(rect(&rt, "t-beta")[0] < rect(&rt, "t-alpha")[0]);
}

fn assert_tabs_overflow(rt: &Runtime<Strip>, vertical: bool) {
    let viewport = rect(rt, LIST);
    let axis = usize::from(vertical);
    let step = if vertical { 24.0 } else { 60.0 };
    for (i, name) in rt.state.names.iter().enumerate() {
        let r = rect(rt, &tab_key(name));
        assert_eq!([r[2], r[3]], [60.0, 24.0], "{name} keeps its size");
        let start = viewport[axis] + step * i as f32;
        assert!((r[axis] - start).abs() < 0.5, "{name} at {r:?}");
    }
    let last = rect(rt, &tab_key(rt.state.names.last().expect("tabs")));
    assert!(!inside(viewport, last), "the last tab starts out of view");
}

#[test]
fn a_horizontal_strip_scrolls_its_tab_into_view_from_a_handler_and_from_on_key() {
    let mut rt = runtime(many(12));
    assert_tabs_overflow(&rt, false);
    focus(&mut rt, "before");
    ax_click(&mut rt, "shortcut");
    scroll_settles(&mut rt);
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab11")));
    assert_eq!(focused(&rt), "before(ring)", "the reveal moves no focus");

    let mut rt = runtime(many(12));
    tab_from_before(&mut rt);
    plain(&mut rt, Key::End);
    scroll_settles(&mut rt);
    assert_eq!(focused(&rt), "t-tab11(ring)");
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab11")));
}

#[test]
fn a_vertical_strip_scrolls_its_tab_into_view_from_a_handler_and_from_on_key() {
    let strip = || Strip {
        vertical: true,
        ..many(12)
    };
    let mut rt = runtime(strip());
    assert_tabs_overflow(&rt, true);
    ax_click(&mut rt, "shortcut");
    scroll_settles(&mut rt);
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab11")));

    let mut rt = runtime(strip());
    tab_from_before(&mut rt);
    plain(&mut rt, Key::End);
    scroll_settles(&mut rt);
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab11")));
}

#[test]
fn a_strip_inside_a_scrolling_page_reveals_its_tab_and_leaves_the_page_still() {
    let mut rt = runtime(Strip {
        scroll: Scroll::Nested,
        ..many(12)
    });
    assert_tabs_overflow(&rt, false);
    let strip = rect(&rt, LIST);
    ax_click(&mut rt, "shortcut");
    scroll_settles(&mut rt);
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab11")));
    assert_eq!(rect(&rt, LIST), strip, "the page didn't scroll");
}

#[test]
fn tx_focus_alone_leaves_a_strip_where_it_was() {
    let mut rt = runtime(Strip {
        key_reveal: KeyReveal::Nothing,
        ..many(12)
    });
    tab_from_before(&mut rt);
    plain(&mut rt, Key::End);
    scroll_settles(&mut rt);
    assert_eq!(focused(&rt), "t-tab11(ring)");
    assert!(
        !inside(rect(&rt, LIST), rect(&rt, "t-tab11")),
        "a focus move from on_key doesn't reveal, so the adapter reveals every move itself"
    );
}

fn strip_across_the_fold(key_reveal: KeyReveal) -> Strip {
    Strip {
        vertical: true,
        scroll: Scroll::Nested,
        page_filler_above: 220.0,
        key_reveal,
        ..many(12)
    }
}

#[test]
fn a_tab_reveal_scrolls_only_the_nearest_vertical_viewport_scoped_or_not() {
    for key_reveal in [KeyReveal::InStrip, KeyReveal::Unscoped] {
        let mut rt = runtime(strip_across_the_fold(key_reveal));
        let page = rect(&rt, "page");
        tab_from_before(&mut rt);
        for _ in 0..3 {
            plain(&mut rt, Key::Down);
        }
        scroll_settles(&mut rt);
        assert_eq!(focused(&rt), "t-tab03(ring)");
        assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab03")));
        assert!(
            !inside(page, rect(&rt, "t-tab03")),
            "the strip is the tab's nearest vertical viewport, so the page around it stays put"
        );
    }
}

#[test]
fn revealing_the_strip_after_its_tab_shows_the_tab_in_the_page_around_it() {
    let mut rt = runtime(strip_across_the_fold(KeyReveal::InStripThenTheStrip));
    let page = rect(&rt, "page");
    tab_from_before(&mut rt);
    for _ in 0..3 {
        plain(&mut rt, Key::Down);
    }
    scroll_settles(&mut rt);
    assert_eq!(focused(&rt), "t-tab03(ring)");
    assert!(inside(rect(&rt, LIST), rect(&rt, "t-tab03")));
    assert!(inside(page, rect(&rt, "t-tab03")));
}

#[test]
fn revealing_a_strip_taller_than_its_page_moves_the_page_off_a_tab_it_showed() {
    let tall = |key_reveal| Strip {
        vertical: true,
        scroll: Scroll::PageOnly,
        page_filler_above: 100.0,
        key_reveal,
        ..many(30)
    };
    let mut rt = runtime(tall(KeyReveal::InStrip));
    let (page, strip) = (rect(&rt, "page"), rect(&rt, LIST));
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Down);
    scroll_settles(&mut rt);
    assert_eq!(focused(&rt), "t-tab01(ring)");
    assert_eq!(
        rect(&rt, LIST),
        strip,
        "the tab showed, so the page stays put"
    );
    assert!(inside(page, rect(&rt, "t-tab01")));

    let mut rt = runtime(tall(KeyReveal::InStripThenTheStrip));
    tab_from_before(&mut rt);
    plain(&mut rt, Key::Down);
    scroll_settles(&mut rt);
    assert_eq!(focused(&rt), "t-tab01(ring)");
    assert_ne!(rect(&rt, LIST), strip);
    assert!(
        !inside(page, rect(&rt, "t-tab01")),
        "a strip taller than the page scrolls to its far end, past the focused tab"
    );
}

mod view_layout_reads {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    struct Reads {
        scroll: bool,
        span_and_strip: Cell<Option<(f32, f32)>>,
    }

    fn view(s: &Reads, cx: &mut Cx<Reads>) -> El {
        let (first, last, strip) = (cx.layout("a0"), cx.layout("a9"), cx.layout("strip"));
        if let (Some(first), Some(last), Some(strip)) = (first, last, strip) {
            s.span_and_strip
                .set(Some((last[1] + last[3] - first[1], strip[3])));
        }
        let tabs = (0..10).map(|i| el().key(format!("a{i}")).focusable(true).size(60.0, 24.0));
        let strip = col().key("strip").children(tabs);
        let strip = match s.scroll {
            true => strip.h(96.0).scroll(ScrollSpec {
                stick_bottom: false,
            }),
            false => strip,
        };
        col().child(el().size(10.0, 50.0)).child(strip)
    }

    fn read(rt: &mut Runtime<Reads>) -> Option<(f32, f32)> {
        rt.invalidate();
        rt.frame(FRAME);
        rt.state.span_and_strip.get()
    }

    #[test]
    fn a_view_reads_a_strip_shorter_than_its_tabs_only_while_it_scrolls_them() {
        let reads = |scroll| Reads {
            scroll,
            ..Reads::default()
        };
        let mut rt = Runtime::new(reads(true), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        assert_eq!(read(&mut rt), Some((240.0, 96.0)));
        rt.update(|_, tx: &mut Tx| tx.scroll_into_view("a9"));
        for _ in 0..30 {
            rt.frame(FRAME);
        }
        assert_eq!(
            read(&mut rt),
            Some((240.0, 96.0)),
            "a view reads the strip's tabs unscrolled"
        );

        let mut rt = Runtime::new(reads(false), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        assert_eq!(read(&mut rt), Some((240.0, 240.0)));
    }
}
