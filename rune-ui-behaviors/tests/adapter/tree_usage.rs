use crate::common;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, focused, key, plain, space, states};
use common::tree::{App, Config, ROW, active_descendant, app, complete, rows, sidebar, tree_node};
use rune::rune_a11y::Action as Ak;
use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};
use ui_behaviors::tree::Input;
use ui_behaviors::{LayoutDirection, Tree as Pure};

const SIDEBAR: &str = "
Fruits+
  Apple
  Banana
  !Bitter melon
Vegetables+
  Leafy+
    Kale
    Chard
  Roots
    Beet
!Locked
  Key
Remote?
Zucchini
";

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};
const CMD: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: true,
    logo: cfg!(target_os = "macos"),
};
const MAC_CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};

fn single() -> Runtime<App> {
    app(SIDEBAR, Pure::single(false), Config::default())
}

fn tab_in(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(rt, Key::Tab);
}

fn surface(rt: &Runtime<App>, row: &str) -> (f32, f32) {
    let r = common::drive::rect(rt, &format!("sidebar/row/{row}"));
    (r[0] + r[2] - 8.0, r[1] + ROW / 2.0)
}

fn press_at(rt: &mut Runtime<App>, (x, y): (f32, f32), held: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(held));
    rt.frame(FRAME);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.frame(FRAME);
}

fn click_row(rt: &mut Runtime<App>, row: &str, held: Mods) {
    let at = surface(rt, row);
    press_at(rt, at, held);
}

fn click_chevron(rt: &mut Runtime<App>, row: &str, held: Mods) {
    let at = center(rt, &format!("chevron/{row}"));
    press_at(rt, at, held);
}

fn assist(rt: &mut Runtime<App>, row: &str, action: Ak) -> bool {
    let queued = rt.accessibility_action(&format!("sidebar/row/{row}"), action, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
    queued
}

fn shown(rt: &Runtime<App>, line: &str) -> bool {
    rows(rt).iter().any(|r| r == line)
}

#[test]
fn the_tree_is_one_tab_stop_naming_its_active_row() {
    let mut rt = single();
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "sidebar(ring)");
    assert_eq!(active_descendant(&rt), "Fruits");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)", "one Tab leaves");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "sidebar(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn rows_are_the_trees_direct_children_with_level_expanded_on_branches_and_selected() {
    let rt = single();
    assert_eq!(
        rows(&rt),
        [
            "+Fruits",
            "  Apple",
            "  Banana",
            "  !Bitter melon",
            "+Vegetables",
            "  +Leafy",
            "    Kale",
            "    Chard",
            "  -Roots",
            "-!Locked",
            "-Remote",
            "Zucchini",
        ],
        "no wrapper between the tree and its rows"
    );
    let tree = tree_node(&rt);
    assert_eq!(tree["role"], "tree");
    assert_eq!(tree["name"], "Files");
    let apple = common::drive::node(&rt, "sidebar/row/Apple");
    assert_eq!(apple["role"], "tree-item");
    assert!(
        states(&apple).contains(&"unselected"),
        "rows read unselected in single mode"
    );
    assert!(apple["children"].as_array().is_none_or(|c| c.is_empty()));
}

#[test]
fn none_mode_rows_carry_no_selected_state() {
    let mut rt = app(SIDEBAR, Pure::none(), Config::default());
    tab_in(&mut rt);
    plain(&mut rt, Key::Enter);
    let tree = tree_node(&rt);
    for row in tree["children"].as_array().unwrap() {
        let st = states(row);
        assert!(
            !st.contains(&"selected") && !st.contains(&"unselected"),
            "{row}"
        );
    }
}

#[test]
fn keys_move_expand_enter_and_leave_branches() {
    let mut rt = single();
    tab_in(&mut rt);
    for _ in 0..8 {
        plain(&mut rt, Key::Down);
    }
    assert_eq!(active_descendant(&rt), "Roots");
    plain(&mut rt, Key::Right);
    assert!(shown(&rt, "  +Roots"));
    plain(&mut rt, Key::Right);
    assert_eq!(active_descendant(&rt), "Beet");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Left);
    assert!(shown(&rt, "  -Roots"));
    key(&mut rt, Key::Text("*".into()), Mods::default());
    assert_eq!(active_descendant(&rt), "Roots", "`*` moves nothing");
    assert!(
        shown(&rt, "  +Roots"),
        "and opens Roots's siblings and itself"
    );
    plain(&mut rt, Key::Home);
    key(&mut rt, Key::Left, ALT);
    assert!(shown(&rt, "-Fruits"));
    assert_eq!(focused(&rt), "sidebar(ring)");
    assert_eq!(
        rt.state.passed_keys,
        Vec::<String>::new(),
        "every key was the tree's"
    );
}

#[test]
fn right_to_left_mirrors_right_and_left() {
    let cfg = Config {
        dir: LayoutDirection::RightToLeft,
        ..Config::default()
    };
    let mut rt = app(SIDEBAR, Pure::single(false), cfg);
    tab_in(&mut rt);
    plain(&mut rt, Key::Right);
    assert!(shown(&rt, "-Fruits"), "Right collapses right to left");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Left);
    assert_eq!(active_descendant(&rt), "Apple", "Left expands and enters");
}

#[test]
fn macos_control_and_command_are_one_primary_modifier() {
    let mut rt = app(SIDEBAR, Pure::multiple(), Config::default());
    tab_in(&mut rt);
    key(&mut rt, Key::Text("a".into()), MAC_CTRL);
    assert!(
        shown(&rt, "+Fruits*") && shown(&rt, "Zucchini*"),
        "Ctrl+A selects all"
    );
    key(&mut rt, Key::Command('a'), CMD);
    assert!(
        rows(&rt).iter().all(|r| !r.ends_with('*')),
        "⌘A then selects none"
    );
    key(&mut rt, Key::Text(" ".into()), MAC_CTRL);
    assert!(shown(&rt, "+Fruits*"), "Ctrl+Space toggles");
    key(&mut rt, Key::Down, MAC_CTRL);
    assert_eq!(active_descendant(&rt), "Fruits");
    assert_eq!(
        rt.state.passed_keys,
        ["Down"],
        "an unused Control chord passes on"
    );
}

#[test]
fn a_press_on_a_row_selects_focuses_and_acts_and_modifiers_follow_the_mode() {
    let mut rt = app(SIDEBAR, Pure::multiple(), Config::default());
    click_row(&mut rt, "Apple", Mods::default());
    assert_eq!(
        focused(&rt),
        "sidebar",
        "a press focuses the tree without the ring"
    );
    assert_eq!(active_descendant(&rt), "Apple");
    click_row(&mut rt, "Kale", Mods::default());
    assert!(
        shown(&rt, "  Apple*") && shown(&rt, "    Kale*"),
        "a plain press toggles"
    );
    click_row(&mut rt, "Zucchini", SHIFT);
    assert!(
        shown(&rt, "  -Roots*") && shown(&rt, "Zucchini*"),
        "Shift extends"
    );
    assert!(shown(&rt, "-!Locked"), "past a disabled row");
    assert_eq!(rt.state.actions, ["Apple", "Kale", "Zucchini"]);
    let mut rt = single();
    click_row(&mut rt, "Apple", Mods::default());
    click_row(&mut rt, "Apple", CMD);
    assert!(
        shown(&rt, "  Apple"),
        "⌘ deselects in single mode: {:?}",
        rows(&rt)
    );
}

#[test]
fn a_press_with_control_and_no_command_doesnt_toggle_a_single_selection() {
    let mut rt = single();
    click_row(&mut rt, "Apple", Mods::default());
    click_row(&mut rt, "Apple", MAC_CTRL);
    assert!(
        shown(&rt, "  Apple*"),
        "Control-click is macOS's context menu gesture; Rune sends Control as ⌘ elsewhere"
    );
    click_row(&mut rt, "Apple", CMD);
    assert!(shown(&rt, "  Apple"), "⌘-click toggles");
}

#[test]
fn a_press_on_a_branch_selects_then_toggles_it() {
    let mut rt = single();
    click_row(&mut rt, "Roots", Mods::default());
    assert!(shown(&rt, "  +Roots*"));
    assert_eq!(rt.state.actions, ["Roots"]);
}

#[test]
fn the_indicator_toggles_without_selecting_and_alt_goes_deep() {
    let mut rt = single();
    click_chevron(&mut rt, "Vegetables", Mods::default());
    assert!(shown(&rt, "-Vegetables"));
    assert_eq!(focused(&rt), "sidebar");
    click_chevron(&mut rt, "Vegetables", ALT);
    assert!(shown(&rt, "  +Roots"), "Alt opened every branch below");
    assert!(rows(&rt).iter().all(|r| !r.ends_with('*')));
    assert_eq!(rt.state.actions, Vec::<String>::new());
}

#[test]
fn a_press_on_a_leafs_indicator_is_the_rows_press() {
    let mut rt = single();
    click_chevron(&mut rt, "Apple", Mods::default());
    assert_eq!(focused(&rt), "sidebar");
    assert_eq!(active_descendant(&rt), "Apple");
    assert!(shown(&rt, "  Apple*"), "it selects: {:?}", rows(&rt));
    assert_eq!(rt.state.actions, ["Apple"], "and acts");
}

#[test]
fn assistive_technology_toggles_a_branch_only_and_selects_and_acts_on_a_leaf() {
    let mut rt = app(
        SIDEBAR,
        Pure::single(false).with_expand_on_press(false),
        Config::default(),
    );
    tab_in(&mut rt);
    assert!(assist(&mut rt, "Roots", Ak::Expand));
    assert!(
        shown(&rt, "  +Roots"),
        "Expand works with expand-on-press off"
    );
    assert!(assist(&mut rt, "Roots", Ak::Collapse));
    assert!(shown(&rt, "  -Roots"));
    assert!(assist(&mut rt, "Roots", Ak::Click));
    assert!(shown(&rt, "  +Roots"), "Click on a branch is disclosure");
    assert_eq!(rt.state.actions, Vec::<String>::new());
    assert!(assist(&mut rt, "Apple", Ak::Click));
    assert!(shown(&rt, "  Apple*"));
    assert_eq!(rt.state.actions, ["Apple"]);
    assert_eq!(focused(&rt), "sidebar(ring)");
}

#[test]
fn a_disabled_row_takes_a_press_as_focus_and_refuses_everything_else() {
    let mut rt = single();
    click_row(&mut rt, "Locked", Mods::default());
    assert_eq!(active_descendant(&rt), "Locked");
    assert!(shown(&rt, "-!Locked"));
    click_chevron(&mut rt, "Locked", Mods::default());
    assert!(
        !assist(&mut rt, "Bitter melon", Ak::Click),
        "Rune refuses an assistive press on a disabled row"
    );
    assert!(shown(&rt, "-!Locked") && shown(&rt, "  !Bitter melon"));
    assert_eq!(rt.state.actions, Vec::<String>::new());
}

#[test]
fn enter_and_space_never_reach_a_row_or_the_default_button() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    space(&mut rt);
    assert_eq!(rt.state.default_presses, 0);
    assert_eq!(
        rt.state.actions,
        ["Apple"],
        "Enter acted once; Space only selects"
    );
    assert!(shown(&rt, "  Apple"), "Space toggled Enter's selection off");
}

#[test]
fn tab_reentry_is_the_first_selected_visible_row_even_rapidly_and_across_a_blur() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Down);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: SHIFT,
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "sidebar(ring)");
    assert_eq!(
        active_descendant(&rt),
        "Banana",
        "no poll ran between: Tab itself forgot Bitter melon"
    );
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Down);
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.window_focus(true);
    rt.frame(FRAME);
    assert_eq!(
        active_descendant(&rt),
        "Bitter melon",
        "a window blur keeps the active row"
    );
    plain(&mut rt, Key::Tab);
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.window_focus(true);
    rt.frame(FRAME);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(
        active_descendant(&rt),
        "Banana",
        "re-entry after a blur: the selected row"
    );
}

#[test]
fn a_press_elsewhere_and_shift_tab_in_one_frame_enter_on_the_selected_row() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Down);
    assert_eq!(active_descendant(&rt), "Bitter melon");
    let r = common::drive::rect(&rt, "after");
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: SHIFT,
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "sidebar(ring)");
    assert_eq!(
        active_descendant(&rt),
        "Banana",
        "no frame saw focus elsewhere, but the host heard it leave"
    );
}

#[test]
fn a_collapse_by_the_app_or_its_data_moves_the_active_descendant_to_the_ancestor() {
    let mut rt = single();
    tab_in(&mut rt);
    for _ in 0..6 {
        plain(&mut rt, Key::Down);
    }
    assert_eq!(active_descendant(&rt), "Kale");
    rt.update(|s, tx| {
        sidebar(s.cfg).apply(s, Input::Collapse("Vegetables".into()), tx);
    });
    rt.frame(FRAME);
    assert_eq!(active_descendant(&rt), "Vegetables");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(active_descendant(&rt), "Kale");
    rt.update(|s, _| s.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Leaf);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        active_descendant(&rt),
        "Leafy",
        "the data hid it: no tree input ran"
    );
    rt.update(|s, _| {
        s.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Branch
    });
    rt.frame(FRAME);
    assert_eq!(
        active_descendant(&rt),
        "Leafy",
        "poll settled it: showing Kale again doesn't pull focus"
    );
}

#[test]
fn a_hide_right_after_tab_reentry_moves_the_active_descendant_to_the_row_that_shows_it() {
    type Hide = fn(&mut App, &mut rune::Tx);
    let hides: [(&str, Hide, &str); 2] = [
        (
            "the app collapses Vegetables",
            |s, tx| {
                sidebar(s.cfg).apply(s, Input::Collapse("Vegetables".into()), tx);
            },
            "Vegetables",
        ),
        (
            "the app's data makes Leafy a leaf",
            |s, _| s.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Leaf,
            "Leafy",
        ),
    ];
    for (name, hide, expect) in hides {
        let mut rt = single();
        tab_in(&mut rt);
        for _ in 0..6 {
            plain(&mut rt, Key::Down);
        }
        plain(&mut rt, Key::Enter);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "after(ring)", "{name}");
        key(&mut rt, Key::Tab, SHIFT);
        assert_eq!(focused(&rt), "sidebar(ring)", "{name}");
        assert_eq!(
            active_descendant(&rt),
            "Kale",
            "{name}: re-entry on the selected row"
        );
        rt.update(hide);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(
            active_descendant(&rt),
            expect,
            "{name}: never an unrelated row"
        );
    }
}

#[test]
fn a_load_is_asked_for_installed_once_and_stale_results_install_nothing() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Right);
    assert_eq!(announced(&rt), "Loading");
    assert_eq!(rt.state.loads.len(), 1);
    let busy: Vec<_> = rt
        .accessibility_tree()
        .nodes
        .iter()
        .filter(|(_, n)| n.is_busy())
        .filter_map(|(_, n)| n.author_id().map(str::to_owned))
        .collect();
    assert_eq!(busy, ["sidebar/row/Remote"], "the loading row is busy");
    plain(&mut rt, Key::Right);
    assert_eq!(
        rt.state.loads.len(),
        1,
        "a second Right asks for no second load"
    );
    assert!(complete(&mut rt, "Remote", Some(&["Doc 1", "Doc 2"])));
    assert_eq!(rt.state.installs, 1);
    assert_eq!(
        active_descendant(&rt),
        "Doc 1",
        "the remembered Right steps in"
    );
    assert!(
        !complete(&mut rt, "Remote", Some(&["Doc 1"])),
        "a duplicate"
    );
    assert_eq!(rt.state.installs, 1, "is never installed");
}

#[test]
fn a_failed_load_says_so_and_the_next_expand_retries() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Right);
    assert!(complete(&mut rt, "Remote", None));
    assert_eq!(announced(&rt), "Couldn't load Remote");
    assert_eq!(rt.state.installs, 0);
    plain(&mut rt, Key::Right);
    assert_eq!(rt.state.loads.len(), 2, "retried");
    assert_ne!(rt.state.loads[0].id, rt.state.loads[1].id);
}

#[test]
fn a_load_landing_while_focus_is_elsewhere_takes_no_focus() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Tab);
    assert!(complete(&mut rt, "Remote", Some(&["Doc 1"])));
    assert_eq!(focused(&rt), "after(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(
        active_descendant(&rt),
        "Fruits",
        "the step died with the Tab exit"
    );
}

#[test]
fn an_unloaded_branch_with_no_loader_fails_at_once() {
    let cfg = Config {
        loader: false,
        ..Config::default()
    };
    let mut rt = app(SIDEBAR, Pure::single(false), cfg);
    tab_in(&mut rt);
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Right);
    assert_eq!(announced(&rt), "Couldn't load Remote");
    let busy = rt
        .accessibility_tree()
        .nodes
        .iter()
        .any(|(_, n)| n.is_busy());
    assert!(!busy, "not left busy");
}

#[test]
fn disclosure_words_follow_announce_disclosure_and_several_are_joined() {
    for says in [true, false] {
        let cfg = Config {
            says_disclosure: says,
            ..Config::default()
        };
        let mut rt = app(SIDEBAR, Pure::multiple(), cfg);
        click_row(&mut rt, "Roots", Mods::default());
        let expected = if says {
            "Expanded. 1 selected"
        } else {
            "1 selected"
        };
        assert_eq!(announced(&rt), expected);
    }
}

#[test]
fn poll_reads_the_outline_in_depth_calls_and_never_walks_it() {
    let mut rt = single();
    tab_in(&mut rt);
    for _ in 0..6 {
        plain(&mut rt, Key::Down);
    }
    rt.state.files.reset();
    rt.update(|s, tx| {
        sidebar(s.cfg).poll(s, 1.0, tx);
    });
    assert_eq!(
        rt.state.files.children_calls.get(),
        0,
        "poll lists no children"
    );
    assert!(
        rt.state.files.other_calls.get() <= 6,
        "O(depth): {}",
        rt.state.files.other_calls.get()
    );
}

#[test]
fn set_selection_updates_selection_without_stealing_focus_or_acting() {
    let mut rt = single();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    let mut changed = false;
    rt.update(|s, tx| {
        changed = sidebar(s.cfg).apply(s, Input::SetSelection(vec!["Banana".into()]), tx);
    });
    rt.frame(FRAME);
    assert!(changed);
    assert_eq!(focused(&rt), "before(ring)", "focus stays on before");
    assert!(rt.state.actions.is_empty(), "no action ran");
    assert!(shown(&rt, "  Banana*"));

    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "sidebar(ring)");
    assert_eq!(
        active_descendant(&rt),
        "Banana",
        "Tab enters on the selected row"
    );

    // Selecting a hidden row leaves its branch collapsed and keeps focus where it is.
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    rt.update(|s, tx| {
        changed = sidebar(s.cfg).apply(s, Input::SetSelection(vec!["Beet".into()]), tx);
    });
    rt.frame(FRAME);
    assert!(changed);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(shown(&rt, "  -Roots"), "collapsed branch stays closed");
    assert_eq!(rt.state.sidebar.tree().selected(&rt.state.files), ["Beet"]);

    // Clearing selection.
    rt.update(|s, tx| {
        changed = sidebar(s.cfg).apply(s, Input::SetSelection(Vec::new()), tx);
    });
    rt.frame(FRAME);
    assert!(changed);
    assert!(rt.state.sidebar.tree().selected(&rt.state.files).is_empty());
}

#[test]
fn updating_mounted_tree_state_in_place_keeps_row_order_and_web_a11y() {
    let mut rt = single();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    assert_eq!(
        tree_node(&rt)["activeDescendant"],
        "sidebar/row/Apple",
        "visible active row is in the virtual stack"
    );
    let web: rune::rune_json::Value = rune::rune_json::parse_owned(&rt.a11y_json()).unwrap();
    let web_items = web
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["o"] == "treeitem")
        .count();
    assert_eq!(
        web_items, 12,
        "Rune's web accessibility mirror exposes every visible treeitem: {web}"
    );

    rt.update(|s, _| {
        s.sidebar.set_expand_on_press(false);
        s.sidebar.set_typeahead(ui_behaviors::TypeaheadPolicy::Off);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        tree_node(&rt)["activeDescendant"],
        "sidebar/row/Apple",
        "in-place setters keep in_view instead of pinning the visible active row"
    );

    rt.update(|s, _| {
        let next = s.sidebar.tree().clone().with_expand_on_press(true);
        s.sidebar.replace(next);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        tree_node(&rt)["activeDescendant"],
        "sidebar/row/Apple",
        "replace keeps in_view instead of pinning the visible active row"
    );
}

#[test]
fn replacing_a_tree_state_refuses_in_flight_loads_from_the_previous_tree() {
    let mut rt = app("Old?\nNew?\n", Pure::single(false), Config::default());
    rt.update(|s, tx| {
        sidebar(s.cfg).apply(s, Input::Expand("Old".into()), tx);
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.loads.len(), 1);
    let old_id = rt.state.loads[0].id;

    rt.update(|s, tx| {
        s.sidebar.replace(Pure::single(false));
        sidebar(s.cfg).apply(s, Input::Expand("New".into()), tx);
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.loads.len(), 2);
    assert_ne!(old_id, rt.state.loads[1].id);

    let mut took = true;
    rt.update(|s, tx| {
        took = sidebar(s.cfg).complete_load(
            s,
            old_id,
            Ok::<_, ()>(vec!["Stale child".to_owned()]),
            |s, key, children| {
                s.installs += 1;
                s.files.list(key, &children);
            },
            tx,
        );
    });
    assert!(!took, "stale load from before replace is refused");
    assert_eq!(rt.state.installs, 0, "stale children are never installed");
}

/// A loader that fails before it returns, and a clock held across frames.
mod a_loader_that_answers_at_once {
    use std::borrow::Cow;

    use rune::rune_a11y::Role;
    use rune::{AccessibilityLink, Cx, El, Env, Key, KeyEvent, Runtime, Tx, col};
    use rune_ui_behaviors::{RowHeight, Tree, TreeState, lens};
    use ui_behaviors::tree::{Kind, Outline};
    use ui_behaviors::{LayoutDirection, Tree as Pure};

    #[derive(Default)]
    struct Files {
        prepended: bool,
    }

    impl Outline for Files {
        type Key = &'static str;

        fn children(&self, parent: Option<&&'static str>) -> &[&'static str] {
            match (parent, self.prepended) {
                (None, false) => &["Remote"],
                (None, true) => &["Added", "Remote"],
                (Some(_), _) => &[],
            }
        }

        fn parent(&self, _: &&'static str) -> Option<&'static str> {
            None
        }
        fn label(&self, key: &&'static str) -> Cow<'_, str> {
            Cow::Borrowed(key)
        }
        fn disabled(&self, _: &&'static str) -> bool {
            false
        }
        fn kind(&self, key: &&'static str) -> Kind {
            if *key == "Remote" {
                Kind::Unloaded
            } else {
                Kind::Leaf
            }
        }
    }

    struct App {
        files: Files,
        sidebar: TreeState<&'static str>,
        loads: usize,
    }

    fn tree() -> Tree<App, Files> {
        Tree::new(
            "sidebar",
            lens!(App => files, sidebar),
            RowHeight::fixed(20.0).unwrap(),
        )
        .on_load(|s: &mut App, request, tx| {
            s.loads += 1;
            assert!(tree().complete_load(
                s,
                request.id,
                Err::<(), ()>(()),
                |_, _, _| unreachable!(),
                tx
            ));
        })
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        tree().view(
            s,
            cx,
            col().size(180.0, 100.0),
            "Files",
            LayoutDirection::LeftToRight,
        )
    }

    #[test]
    fn a_load_that_fails_before_its_loader_returns_says_only_that() {
        let mut rt = Runtime::new(
            App {
                files: Files::default(),
                sidebar: Pure::single(false).into(),
                loads: 0,
            },
            view,
            (300.0, 175.0),
            Env::default(),
        );
        rt.poll = Some(|s: &mut App, now, tx: &mut Tx| tree().poll(s, now, tx));
        rt.frame(1.0 / 60.0);
        rt.update(|_, tx| tx.focus("sidebar", true));
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let mut link = AccessibilityLink::new();
        link.activate();
        assert!(link.service(&mut rt, "Files").is_some());
        rt.key(KeyEvent::from(Key::Right));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.loads, 1);
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .all(|(_, node)| !node.is_busy())
        );
        let mut heard = Vec::new();
        while let Some(update) = link.service(&mut rt, "Files") {
            if let Some((_, status)) = update
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::Status && node.author_id().is_none())
            {
                heard.push(
                    status
                        .label()
                        .unwrap_or("")
                        .trim_end_matches('\u{200B}')
                        .to_owned(),
                );
            }
        }
        assert_eq!(heard, ["Couldn't load Remote"]);
    }

    #[test]
    fn the_active_row_stays_when_a_row_is_prepended_while_the_clock_holds() {
        let mut rt = Runtime::new(
            App {
                files: Files::default(),
                sidebar: Pure::single(false).into(),
                loads: 0,
            },
            view,
            (300.0, 175.0),
            Env::default(),
        );
        rt.poll = Some(|s: &mut App, now, tx: &mut Tx| tree().poll(s, now, tx));
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        rt.update(|_, tx| tx.focus("sidebar", true));
        for _ in 0..3 {
            rt.frame(0.0);
        }
        assert_eq!(active_label(&rt).as_deref(), Some("Remote"));
        rt.update(|s, _| s.files.prepended = true);
        for _ in 0..3 {
            rt.frame(0.0);
        }
        let active = active_label(&rt);
        assert_eq!(active.as_deref(), Some("Remote"));
    }

    fn active_label(rt: &Runtime<App>) -> Option<String> {
        let update = rt.accessibility_tree();
        let (_, host) = update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Tree)
            .unwrap();
        let active = host.active_descendant();
        update
            .nodes
            .iter()
            .find(|(id, _)| Some(*id) == active)
            .and_then(|(_, node)| node.label())
            .map(str::to_owned)
    }
}

/// A loader that fails at once and changes the selection before it returns.
mod a_loader_that_selects_at_once {
    use std::borrow::Cow;

    use rune::rune_a11y::Role;
    use rune::{AccessibilityLink, Cx, El, Env, Key, KeyEvent, Runtime, col};
    use rune_ui_behaviors::ui_behaviors::overlay::Overlays;
    use rune_ui_behaviors::{Layer, RowHeight, Tree, TreeState, lens, window};
    use ui_behaviors::tree::{Input, Kind, Outline};
    use ui_behaviors::{LayoutDirection, Tree as Pure};

    struct Files;

    impl Outline for Files {
        type Key = &'static str;

        fn children(&self, parent: Option<&&'static str>) -> &[&'static str] {
            if parent.is_none() {
                &["Remote", "Local"]
            } else {
                &[]
            }
        }
        fn parent(&self, _: &&'static str) -> Option<&'static str> {
            None
        }
        fn label(&self, key: &&'static str) -> Cow<'_, str> {
            Cow::Borrowed(key)
        }
        fn disabled(&self, _: &&'static str) -> bool {
            false
        }
        fn kind(&self, key: &&'static str) -> Kind {
            if *key == "Remote" {
                Kind::Unloaded
            } else {
                Kind::Leaf
            }
        }
    }

    struct App {
        overlays: Overlays,
        files: Files,
        tree: TreeState<&'static str>,
        loads: usize,
    }

    const WINDOW: rune_ui_behaviors::Window<App> = window!(App => overlays);
    const FRAME: f64 = 1.0 / 60.0;

    fn tree() -> Tree<App, Files> {
        Tree::new(
            "sidebar",
            lens!(App => files, tree),
            RowHeight::fixed(20.).unwrap(),
        )
        .on_load(|s: &mut App, request, tx| {
            s.loads += 1;
            assert!(tree().complete_load(
                s,
                request.id,
                Err::<(), ()>(()),
                |_, _, _| unreachable!(),
                tx
            ));
            // It keeps the folder selected and selects the local copy beside it.
            assert!(tree().apply(s, Input::SetSelection(vec!["Remote", "Local"]), tx));
        })
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let layer = Layer::new(WINDOW, s);
        let content = tree().view(
            s,
            cx,
            col().size(180., 100.),
            "Files",
            LayoutDirection::LeftToRight,
        );
        layer.mount(content).unwrap()
    }

    #[test]
    fn the_last_count_read_is_the_selection_the_loader_left() {
        let app = App {
            overlays: Overlays::default(),
            files: Files,
            tree: Pure::multiple().into(),
            loads: 0,
        };
        let mut rt = Runtime::new(app, view, (300., 175.), Env::default());
        rt.poll = Some(|s, now, tx| {
            WINDOW.poll_with(s, now, tx, &[&|s, now, tx| tree().poll(s, now, tx)])
        });
        rt.frame(FRAME);
        rt.update(|_, tx| tx.focus("sidebar", true));
        for _ in 0..3 {
            rt.frame(FRAME);
        }
        let mut link = AccessibilityLink::new();
        link.activate();
        assert!(link.service(&mut rt, "Files").is_some());
        rt.key(KeyEvent::from(Key::Enter));
        rt.frame(FRAME);
        assert_eq!(rt.state.loads, 1);
        assert_eq!(rt.state.tree.tree().selected(&rt.state.files).len(), 2);

        let mut words = Vec::new();
        while let Some(update) = link.service(&mut rt, "Files") {
            for (_, node) in update
                .nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::Status && n.author_id().is_none())
            {
                words.push(
                    node.label()
                        .unwrap_or("")
                        .trim_end_matches('\u{200B}')
                        .to_owned(),
                );
            }
        }
        let last_count = words
            .iter()
            .flat_map(|words| words.split(". "))
            .filter(|said| said.ends_with(" selected"))
            .last();
        assert_eq!(last_count, Some("2 selected"));
    }
}

#[test]
fn an_arrow_after_a_press_shows_the_ring_the_press_hid() {
    let mut rt = single();
    tab_in(&mut rt);
    click_row(&mut rt, "Apple", Mods::default());
    assert_eq!(focused(&rt), "sidebar");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "sidebar(ring)");
}

#[test]
fn a_disabled_row_offers_no_action_and_takes_no_press_or_key() {
    let mut rt = single();
    tab_in(&mut rt);
    let locked = common::drive::node(&rt, "sidebar/row/Locked");
    for action in [Ak::Click, Ak::Expand, Ak::Collapse] {
        assert!(!assist(&mut rt, "Locked", action), "{action:?}: {locked}");
    }
    click_chevron(&mut rt, "Locked", Mods::default());
    plain(&mut rt, Key::Enter);
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert!(shown(&rt, "-!Locked"));
    assert!(rt.state.actions.is_empty());
    assert_eq!(rt.state.default_presses, 0);
    assert!(!locked["actions"].to_string().contains("click"), "{locked}");
}
