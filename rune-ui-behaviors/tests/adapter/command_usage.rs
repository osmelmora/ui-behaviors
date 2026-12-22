use crate::common;

use common::command::{
    App, EMPTY, FIELD_NAME, Row, WINDOW, app, command_row, inline, palette, runtime,
};
use common::drive::{FRAME, click, focus, focused, hover, key, node, plain, typed};
use rune::rune_json::Value;
use rune::{Cx, Env, Key, KeyEvent, Keybind, Mods, PhysicalInput, PhysicalKeyCode, Runtime, col};
use rune_ui_behaviors::{Command, CommandParts, Layer};
use ui_behaviors::command::{Action, Config, Filter};

const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

fn find_all<'a>(v: &'a Value, pred: &dyn Fn(&Value) -> bool, out: &mut Vec<&'a Value>) {
    if pred(v) {
        out.push(v);
    }
    for child in v["children"].as_array().into_iter().flatten() {
        find_all(child, pred, out);
    }
}

fn options(rt: &Runtime<App>, list: &str) -> Vec<String> {
    let list = node(rt, list);
    let mut found = Vec::new();
    find_all(&list, &|n| n["role"] == "list-box-option", &mut found);
    let names = found
        .into_iter()
        .map(|n| n["name"].as_str().unwrap_or_default());
    names.map(str::to_owned).collect()
}

fn highlighted(rt: &Runtime<App>, field: &str) -> Option<String> {
    let descendant = node(rt, field)["activeDescendant"].as_str()?.to_owned();
    Some(node(rt, &descendant)["name"].as_str()?.to_owned())
}

/// Whether the node keyed `key` reads busy.
fn busy(rt: &Runtime<App>, key: &str) -> bool {
    let tree = rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    nodes.any(|node| node.author_id() == Some(key) && node.is_busy())
}

fn states(v: &Value) -> Vec<String> {
    let states = v["states"].as_array().into_iter().flatten();
    states
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn text_of(rt: &Runtime<App>, field: &str) -> String {
    node(rt, field)["value"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn announced(rt: &Runtime<App>) -> String {
    let tree = rt.accessibility_json();
    let mut found = Vec::new();
    find_all(
        &tree,
        &|n| n["role"] == "status" && n.get("key").is_none(),
        &mut found,
    );
    let name = found
        .first()
        .and_then(|n| n["name"].as_str())
        .unwrap_or_default();
    name.trim_end_matches('\u{200B}').to_owned()
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    rt.frame(FRAME);
}

fn command_runtime() -> Runtime<App> {
    let mut rt = runtime(app(Config::default()));
    focus(&mut rt, "inline");
    rt
}

#[test]
fn the_field_is_an_expanded_combobox_over_a_listbox_it_names() {
    let rt = command_runtime();
    let field = node(&rt, "inline");
    assert_eq!(field["role"], "editable-combo-box");
    assert_eq!(field["name"], FIELD_NAME);
    assert!(states(&field).contains(&"expanded".to_owned()));
    assert_eq!(field["controls"][0], "inline-popup");
    assert_eq!(node(&rt, "inline-popup")["name"], FIELD_NAME);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Calendar"));
    assert_eq!(
        options(&rt, "inline-popup"),
        [
            "Calendar",
            "Search Emoji",
            "Calculator",
            "Profile",
            "Billing",
            "Change theme…",
            "Settings"
        ]
    );
    let calendar = node(&rt, "inline/row/calendar");
    assert!(states(&calendar).contains(&"selected".to_owned()));
    assert!(states(&node(&rt, "inline/row/calculator")).contains(&"disabled".to_owned()));
    assert_eq!(node(&rt, "inline/group/suggestions")["name"], "Suggestions");
}

#[test]
fn typing_filters_and_enter_runs_the_best_match() {
    let mut rt = command_runtime();
    typed(&mut rt, "prof");
    assert_eq!(options(&rt, "inline-popup"), ["Profile"]);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Profile"));
    assert_eq!(rt.state.last_highlight, "profile:Typing");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.last_action, "action:profile");
    assert_eq!(focused(&rt), "inline(ring)");
}

#[test]
fn arrows_move_the_highlight_while_focus_stays_in_the_field() {
    let mut rt = command_runtime();
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Search Emoji"));
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Profile"));
    assert_eq!(rt.state.last_highlight, "profile:Navigation");
    assert!(!states(&node(&rt, "inline/row/calendar")).contains(&"selected".to_owned()));
    assert_eq!(focused(&rt), "inline(ring)");
}

#[test]
fn a_press_runs_a_command_and_a_disabled_one_runs_nothing() {
    let mut rt = command_runtime();
    click(&mut rt, "inline/row/billing");
    assert_eq!(rt.state.last_action, "action:billing");
    assert_eq!(
        focused(&rt),
        "inline",
        "a press moves no focus, and hides the ring"
    );
    click(&mut rt, "inline/row/calculator");
    assert_eq!(rt.state.last_action, "action:billing");
    hover(&mut rt, "inline/row/settings");
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Settings"));
    assert_eq!(rt.state.last_highlight, "settings:Hover");
}

#[test]
fn a_command_opens_its_page_and_backspace_goes_back_with_the_text() {
    let mut rt = command_runtime();
    typed(&mut rt, "them");
    plain(&mut rt, Key::Enter);
    assert_eq!(options(&rt, "inline-popup"), ["Light", "Dark", "System"]);
    assert_eq!(text_of(&rt, "inline"), "");
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Light"));
    assert!(rt.state.log.contains(&"pages [\"theme\"] Press".to_owned()));
    plain(&mut rt, Key::Backspace);
    assert_eq!(text_of(&rt, "inline"), "them");
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Change theme…"));
    assert_eq!(rt.state.last_highlight, "theme:Back");
}

#[test]
fn escape_clears_the_text_then_goes_back_then_reaches_the_page() {
    let mut rt = command_runtime();
    inline_dispatch(&mut rt, Action::SetPages(vec!["theme".into()]));
    typed(&mut rt, "da");
    plain(&mut rt, Key::Escape);
    assert_eq!(text_of(&rt, "inline"), "");
    assert_eq!(options(&rt, "inline-popup").len(), 3);
    plain(&mut rt, Key::Escape);
    assert_eq!(options(&rt, "inline-popup")[0], "Calendar");
    plain(&mut rt, Key::Escape);
    assert_eq!(
        focused(&rt),
        "",
        "past the page level it blurs the field, as in any Rune field"
    );
}

fn inline_dispatch(rt: &mut Runtime<App>, action: Action<String>) {
    rt.update(move |s, tx| inline().dispatch(s, action, tx));
    rt.frame(FRAME);
}

#[test]
fn the_count_is_said_after_typing_pauses_and_the_empty_message_says_no_results() {
    let mut rt = command_runtime();
    typed(&mut rt, "bil");
    assert_eq!(announced(&rt), "", "nothing while the user types");
    wait(&mut rt, 0.5);
    assert_eq!(announced(&rt), "1 result");
    typed(&mut rt, "zzz");
    wait(&mut rt, 0.5);
    assert_eq!(
        announced(&rt),
        "1 result",
        "the empty message speaks instead"
    );
    let empty = node(&rt, "inline/empty");
    assert_eq!(
        (empty["role"].as_str(), empty["name"].as_str()),
        (Some("status"), Some(EMPTY))
    );
    assert!(options(&rt, "inline-popup").is_empty());
}

#[test]
fn a_pending_command_reads_busy_and_disabled_says_loading_and_runs_once() {
    let mut rt = runtime(App {
        slow: true,
        ..app(Config::default())
    });
    focus(&mut rt, "inline");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["action:calendar"]);
    assert!(busy(&rt, "inline/row/calendar"));
    let calendar = node(&rt, "inline/row/calendar");
    assert!(states(&calendar).contains(&"disabled".to_owned()));
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["action:calendar"], "a pending command waits");
    wait(&mut rt, 1.0);
    assert_eq!(announced(&rt), "Loading");
    inline_dispatch(
        &mut rt,
        Action::Finished {
            key: "calendar".into(),
            failed: false,
        },
    );
    assert!(!busy(&rt, "inline/row/calendar"));
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["action:calendar", "action:calendar"]);
}

#[test]
fn a_shortcut_reads_on_its_command_and_runs_it_while_the_text_hides_it() {
    let mut rt = command_runtime();
    let billing = node(&rt, "inline/row/billing");
    assert_eq!(billing["shortcut"], Keybind::new("mod+b").label().as_str());
    typed(&mut rt, "cal");
    key(&mut rt, Key::Text("s".into()), PRIMARY);
    assert_eq!(rt.state.last_action, "action:settings");
    assert_eq!(text_of(&rt, "inline"), "cal", "the field typed nothing");
    focus(&mut rt, "after");
    key(&mut rt, Key::Text("b".into()), PRIMARY);
    assert_eq!(
        rt.state.last_action, "action:billing",
        "from anywhere on the page"
    );
}

/// The page with focus in its field, Calendar highlighted, and `shortcut` on the command keyed
/// `command`.
fn with_shortcut(command: &str, shortcut: &'static str) -> Runtime<App> {
    let mut app = app(Config::default());
    let mut rows = app.rows.iter_mut();
    let row = rows.find(|row| row.key == command).expect("the command");
    row.shortcut = Some(shortcut);
    let mut rt = runtime(app);
    focus(&mut rt, "inline");
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Calendar"));
    rt
}

#[test]
fn an_enter_shortcut_pressed_in_the_field_runs_its_own_command_not_the_highlighted_one() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    for (shortcut, mods) in [("mod+enter", PRIMARY), ("alt+enter", alt)] {
        let mut rt = with_shortcut("billing", shortcut);
        key(&mut rt, Key::Enter, mods);
        assert_eq!(rt.state.log, ["action:billing"], "{shortcut}");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.last_action, "action:calendar", "plain Enter");
    }
}

#[test]
fn an_enter_shortcut_held_down_in_the_field_runs_its_command_once() {
    let mut rt = with_shortcut("billing", "mod+enter");
    for repeat in [false, true] {
        let physical = PhysicalInput::Key {
            key: PhysicalKeyCode::Enter,
            mods: PRIMARY,
            pressed: true,
            repeat,
            text: None,
            consumed_mods: Mods::default(),
        };
        let pressed = KeyEvent {
            key: Key::Enter,
            mods: PRIMARY,
        };
        rt.physical_key_input(physical, pressed, None);
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.log, ["action:billing"]);
}

#[test]
fn a_modified_enter_that_no_enabled_command_claims_runs_the_highlighted_one() {
    let mut rt = command_runtime();
    key(&mut rt, Key::Enter, PRIMARY);
    assert_eq!(rt.state.log, ["action:calendar"], "unclaimed");

    let mut rt = with_shortcut("calculator", "mod+enter");
    key(&mut rt, Key::Enter, PRIMARY);
    assert_eq!(
        rt.state.log,
        ["action:calendar"],
        "claimed by a disabled one"
    );
}

#[test]
fn an_enter_shortcut_pressed_in_the_palettes_field_runs_its_own_command() {
    let mut rt = with_shortcut("billing", "mod+enter");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "in-palette");
    key(&mut rt, Key::Enter, PRIMARY);
    assert_eq!(rt.state.last_action, "action:billing");
    assert!(common::drive::find(&rt.accessibility_json(), "palette-popup").is_none());
}

#[test]
fn the_global_shortcut_opens_the_palette_with_focus_in_its_field_and_escape_gives_it_back() {
    let mut rt = command_runtime();
    focus(&mut rt, "after");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert!(node(&rt, "palette-popup")["role"] == "dialog");
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "in-palette");
    assert_eq!(highlighted(&rt, "in-palette").as_deref(), Some("Calendar"));
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert_eq!(
        focused(&rt).trim_end_matches("(ring)"),
        "in-palette",
        "it opens once"
    );
    plain(&mut rt, Key::Escape);
    assert!(common::drive::find(&rt.accessibility_json(), "palette-popup").is_none());
    assert_eq!(
        focused(&rt).trim_end_matches("(ring)"),
        "after",
        "back where it was"
    );
}

#[test]
fn in_the_palette_escape_leaves_a_page_first_and_a_run_closes_it() {
    let mut rt = command_runtime();
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    typed(&mut rt, "them");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        options(&rt, "in-palette-popup"),
        ["Light", "Dark", "System"]
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(
        text_of(&rt, "in-palette"),
        "them",
        "Escape went back a page"
    );
    assert!(common::drive::find(&rt.accessibility_json(), "palette-popup").is_some());
    plain(&mut rt, Key::Escape);
    assert_eq!(text_of(&rt, "in-palette"), "", "then cleared the text");
    typed(&mut rt, "bil");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.last_action, "action:billing");
    assert!(common::drive::find(&rt.accessibility_json(), "palette-popup").is_none());
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "inline");
}

#[test]
fn while_the_palette_is_open_the_pages_shortcuts_pause_and_its_own_run() {
    let mut rt = command_runtime();
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    key(&mut rt, Key::Text("p".into()), PRIMARY);
    assert_eq!(rt.state.last_action, "action:profile");
    assert!(
        common::drive::find(&rt.accessibility_json(), "palette-popup").is_none(),
        "the palette's own command ran, and its action closed it"
    );
}

#[test]
fn right_to_left_the_arrows_move_the_highlight_and_left_and_right_the_caret() {
    let mut rt = runtime(App {
        rtl: true,
        ..app(Config::default())
    });
    focus(&mut rt, "inline");
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Search Emoji"));
    typed(&mut rt, "bil");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Left);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Billing"));
    assert_eq!(focused(&rt), "inline(ring)");
}

#[test]
fn a_virtual_list_of_ten_thousand_reaches_and_ranks_every_command() {
    let mut rt = runtime(App {
        show_long: true,
        show_inline: false,
        ..app(Config::default())
    });
    focus(&mut rt, "long");
    let built = rt.elements().into_iter();
    let rows = built.filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("long/row/")));
    assert!(rows.count() < 30, "only the rows in view are built");
    for _ in 0..49 {
        rt.key(KeyEvent {
            key: Key::Down,
            mods: Mods::default(),
        });
    }
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(highlighted(&rt, "long").as_deref(), Some("Item 50"));
    let item = node(&rt, "long/active/item-50");
    assert_eq!(item["position"].as_u64(), Some(50));
    assert_eq!(item["setSize"], Value::Null, "it reads the list's");
    assert_eq!(node(&rt, "long-popup")["setSize"], 10_000);
    typed(&mut rt, "Item 9999");
    assert_eq!(highlighted(&rt, "long").as_deref(), Some("Item 9999"));
}

#[test]
fn a_highlight_the_app_clears_leaves_no_active_descendant_and_enter_runs_nothing() {
    let mut rt = command_runtime();
    inline_dispatch(&mut rt, Action::Highlight(None));
    assert_eq!(node(&rt, "inline")["activeDescendant"], Value::Null);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.last_action, "");
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Calendar"));
}

#[test]
fn a_palette_the_view_leaves_out_takes_no_shortcut_and_closes_with_the_view() {
    let mut rt = runtime(App {
        show_palette: false,
        ..app(Config::default())
    });
    focus(&mut rt, "before");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert!(!palette().is_open(&rt.state));
    key(&mut rt, Key::Text("p".into()), PRIMARY);
    assert_eq!(
        rt.state.last_action, "action:profile",
        "the page's shortcuts run"
    );

    rt.update(|s, _| s.show_palette = true);
    rt.frame(FRAME);
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert!(palette().is_open(&rt.state));
    rt.update(|s, _| s.show_palette = false);
    rt.frame(FRAME);
    assert!(
        palette().is_open(&rt.state),
        "the layer reports the view's triggers a frame later"
    );
    rt.frame(FRAME);
    assert!(!palette().is_open(&rt.state));
    key(&mut rt, Key::Text("b".into()), PRIMARY);
    assert_eq!(rt.state.last_action, "action:billing");
}

#[test]
fn with_the_filter_off_new_text_highlights_the_first_row_the_app_returns() {
    fn refiltered() -> Command<App, Vec<Row>> {
        inline().on_query_change(|s: &mut App, _, _, _| {
            s.rows = vec![
                command_row("new", "Brighter"),
                command_row("calendar", "Calendar"),
            ];
        })
    }
    let config = Config {
        filter: Filter::Off,
        ..Config::default()
    };
    let view = |s: &App, _: &mut Cx<App>| {
        let mut layer = Layer::new(WINDOW, s);
        let laid = |parts: CommandParts| col().child(parts.field).child(parts.list);
        let list = refiltered().view(s, FIELD_NAME, &mut layer, laid);
        layer.mount(list).unwrap()
    };
    let mut rt = Runtime::new(app(config), view, (400.0, 600.0), Env::default());
    rt.poll = Some(|s, now, tx| {
        WINDOW.poll_with(s, now, tx, &[&|s, now, tx| refiltered().poll(s, now, tx)])
    });
    rt.frame(FRAME);
    focus(&mut rt, "inline");
    plain(&mut rt, Key::Down);
    typed(&mut rt, "b");
    assert_eq!(highlighted(&rt, "inline").as_deref(), Some("Brighter"));
    assert_eq!(rt.state.last_highlight, "new:Typing");
}
