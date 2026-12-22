use crate::common;

use common::drive::{FRAME, center, click, drawn, find, focus, focused, key, node, plain, rect};
use common::drive::{listening, mounted, read_out, states, typed};
use common::trigger_menu::{App, NAME, app, item, menu, runtime, token_field};
use rune::{Ime, InputBudget, Key, Mods, Pick, Runtime, TextEdit};
use rune_ui_behaviors::{TokenChange, TriggerMenuState};
use std::ops::Range;
use ui_behaviors::combobox::Filter;
use ui_behaviors::trigger_menu::{
    After, Argument, Config, Entry, Insertion, Item, Items, QueryChars, Trigger,
    TriggerMenu as Machine,
};

const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};

const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: cfg!(target_os = "macos"),
    logo: false,
};

fn composing(text: &str) -> Runtime<App> {
    let mut rt = runtime(app("", Config::default()));
    focus(&mut rt, "composer");
    if !text.is_empty() {
        typed(&mut rt, text);
    }
    rt
}

fn options(rt: &Runtime<App>) -> Vec<String> {
    let mut found = Vec::new();
    collect(&node(rt, "composer-popup"), &mut found);
    found
}

fn collect(v: &rune::rune_json::Value, out: &mut Vec<String>) {
    if v["role"] == "list-box-option" {
        out.push(v["name"].as_str().unwrap_or_default().to_owned());
    }
    for child in v["children"].as_array().into_iter().flatten() {
        collect(child, out);
    }
}

fn open(rt: &Runtime<App>) -> bool {
    states(&node(rt, "composer")).contains(&"expanded")
}

fn text(rt: &Runtime<App>) -> &str {
    rt.state.composer.text()
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    rt.frame(FRAME);
}

fn configured(trigger: &str, items: Vec<Entry<String>>) -> Runtime<App> {
    let machine = Machine::new(
        vec![Trigger::new(trigger, Items::Data(items))],
        Config::default(),
    );
    let composer = TriggerMenuState::new(machine, "");
    let mut rt = runtime(App {
        composer,
        ..app("", Config::default())
    });
    focus(&mut rt, "composer");
    rt
}

fn pick(argument: Argument<String>) -> Entry<String> {
    let pick = Item {
        arguments: vec![argument],
        ..item("pick", "pick")
    };
    pick.into()
}

fn highlighted(rt: &Runtime<App>) -> Option<&str> {
    rt.state.composer.menu().highlighted().map(String::as_str)
}

fn highlight_in_view(rt: &Runtime<App>) -> bool {
    let key = highlighted(rt).expect("a highlighted option");
    let list = rect(rt, "composer-popup");
    let row = rect(rt, &format!("composer/row/{key}"));
    row[1] >= list[1] - 0.5 && row[1] + row[3] <= list[1] + list[3] + 0.5
}

#[test]
fn typing_a_trigger_opens_a_listbox_the_field_controls() {
    let rt = composing("@");
    let field = node(&rt, "composer");
    assert_eq!(
        field["role"], "multiline-text-input",
        "a multi-line field keeps its role"
    );
    assert_eq!(field["name"], NAME);
    assert_eq!(field["autoComplete"], "list");
    assert_eq!(field["hasPopup"], "listbox");
    assert_eq!(field["controls"][0], "composer-popup");
    assert!(open(&rt));
    let list = node(&rt, "composer-popup");
    assert_eq!(list["role"], "list-box");
    assert_eq!(list["name"], NAME);
    assert_eq!(options(&rt), ["Alice", "Alan", "Dan", "Bob"]);
    assert_eq!(node(&rt, "composer/group/0")["name"], "Team");
    assert!(states(&node(&rt, "composer/row/dan")).contains(&"disabled"));
    assert!(drawn(&rt, "composer/separator/4"));
    assert!(find(&rt.accessibility_json(), "composer/separator/4").is_none());
    assert_eq!(
        field.get("activeDescendant"),
        None,
        "typing leaves the highlight unread, so typed characters keep being echoed"
    );
    assert_eq!(rt.state.log, ["open true InputChange"]);
}

#[test]
fn a_single_line_field_is_a_combobox() {
    let mut rt = runtime(App {
        single_line: true,
        ..app("", Config::default())
    });
    focus(&mut rt, "composer");
    typed(&mut rt, "@");
    let field = node(&rt, "composer");
    assert_eq!(field["role"], "editable-combo-box");
    assert!(states(&field).contains(&"expanded"));
    assert_eq!(options(&rt), ["Alice", "Alan", "Dan", "Bob"]);
}

#[test]
fn the_list_sits_below_the_caret() {
    let rt = composing("hello @");
    let caret = rect(&rt, "composer/caret");
    let list = rect(&rt, "composer-popup");
    assert!(list[1] >= caret[1] + caret[3], "{list:?} below {caret:?}");
    assert!(
        (list[0] - caret[0]).abs() < 1.0,
        "{list:?} starts at {caret:?}"
    );
}

#[test]
fn an_arrow_makes_the_highlight_the_active_option_and_enter_writes_one_undo_step() {
    let mut rt = composing("hi @al");
    assert_eq!(options(&rt), ["Alice", "Alan"]);
    plain(&mut rt, Key::Down);
    assert_eq!(
        node(&rt, "composer")["activeDescendant"],
        "composer/row/alan"
    );
    assert!(states(&node(&rt, "composer/row/alan")).contains(&"selected"));
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "hi @Alan ");
    assert!(!open(&rt));
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(text(&rt), "hi @al", "undo takes the whole insertion back");
    assert!(
        rt.state.log.contains(&"select alan []".to_owned()),
        "{:?}",
        rt.state.log
    );
}

#[test]
fn a_press_on_an_option_chooses_it_and_leaves_focus_in_the_field() {
    let mut rt = composing("@");
    click(&mut rt, "composer/row/bob");
    assert_eq!(text(&rt), "@Bob ");
    assert_eq!(focused(&rt), "composer");
    assert!(!mounted(&rt, "composer-popup"));
}

#[test]
fn the_query_is_reported_before_the_list_opens() {
    let rt = composing("@a");
    assert_eq!(rt.state.log, ["query \"a\"", "open true InputChange"]);
}

#[test]
fn escape_closes_and_dismisses_the_match_until_the_shortcut() {
    let mut rt = composing("@a");
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "composer(ring)", "the field keeps focus");
    assert_eq!(rt.state.log.last().unwrap(), "open false EscapeKey");
    typed(&mut rt, "l");
    assert!(!open(&rt), "a dismissed match stays closed as it grows");
    key(&mut rt, Key::Text(" ".into()), CTRL);
    assert!(open(&rt));
    assert_eq!(text(&rt), "@al");
    assert_eq!(rt.state.log.last().unwrap(), "open true Shortcut");
}

#[test]
fn a_press_outside_closes_the_list_for_that_reason() {
    let mut rt = composing("@");
    click(&mut rt, "outside");
    assert!(!open(&rt));
    assert_eq!(rt.state.log.last().unwrap(), "open false OutsidePress");
}

#[test]
fn focus_leaving_closes_the_list_for_that_reason() {
    let mut rt = composing("@");
    focus(&mut rt, "before");
    assert!(!mounted(&rt, "composer-popup"));
    assert_eq!(rt.state.log.last().unwrap(), "open false FocusOut");
}

#[test]
fn the_window_losing_focus_closes_the_list_for_that_reason() {
    let mut rt = composing("@");
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!mounted(&rt, "composer-popup"));
    assert_eq!(rt.state.log.last().unwrap(), "open false WindowBlur");
}

type Close = fn(&mut Runtime<App>);

#[test]
fn a_close_the_app_refuses_keeps_the_match_its_rows_and_its_highlight() {
    let closes: [(&str, Close); 4] = [
        ("EscapeKey", |rt| plain(rt, Key::Escape)),
        ("OutsidePress", |rt| click(rt, "outside")),
        ("FocusOut", |rt| focus(rt, "before")),
        ("WindowBlur", |rt| {
            rt.window_focus(false);
            rt.frame(FRAME);
            rt.frame(FRAME);
        }),
    ];
    for (reason, close) in closes {
        let mut rt = composing("@al");
        rt.state.refuse_closes = true;
        close(&mut rt);
        assert_eq!(
            rt.state.log.last().unwrap(),
            &format!("open false {reason}")
        );
        assert!(open(&rt), "{reason}");
        assert_eq!(options(&rt), ["Alice", "Alan"], "{reason}");
        assert_eq!(highlighted(&rt), Some("alice"), "{reason}");
        rt.window_focus(true);
        rt.frame(FRAME);
        if !focused(&rt).starts_with("composer") {
            focus(&mut rt, "composer");
        }
        plain(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "@Alice ", "{reason}");
    }
}

#[test]
fn every_highlight_move_keeps_the_highlighted_option_in_view() {
    let rows = (0..100).map(|n| item(&format!("row-{n}"), &format!("Row {n}")).into());
    let mut rt = configured("@", rows.collect());
    typed(&mut rt, "@");
    let pages = std::iter::repeat_n(Key::PageDown, 10);
    for key in pages.chain([Key::Down, Key::Up, Key::PageUp, Key::Up, Key::Down]) {
        plain(&mut rt, key.clone());
        assert!(highlight_in_view(&rt), "{key:?} to {:?}", highlighted(&rt));
    }
    assert_eq!(highlighted(&rt), Some("row-89"));
    typed(&mut rt, "R");
    assert_eq!(highlighted(&rt), Some("row-0"));
    assert!(highlight_in_view(&rt), "typing");
}

#[test]
fn the_pointer_highlights_a_row_the_lists_edge_cuts_and_the_list_stays_where_it_is() {
    let rows = (0..100).map(|n| item(&format!("row-{n}"), &format!("Row {n}")).into());
    let mut rt = configured("@", rows.collect());
    typed(&mut rt, "@");
    wait(&mut rt, 1.0);
    let list = rect(&rt, "composer-popup");
    let bottom = list[1] + list[3];
    let cut = (0..100)
        .map(|n| format!("row-{n}"))
        .find(|key| {
            let row = rect(&rt, &format!("composer/row/{key}"));
            row[1] < bottom - 1.0 && row[1] + row[3] > bottom + 1.0
        })
        .expect("a row the list's edge cuts");
    let first = rect(&rt, "composer/row/row-0");

    rt.pointer_move(first[0] + 4.0, bottom - 1.0);
    wait(&mut rt, 1.0);
    assert_eq!(highlighted(&rt), Some(cut.as_str()));
    assert_eq!(
        rect(&rt, "composer/row/row-0"),
        first,
        "the list doesn't scroll under the pointer"
    );
    plain(&mut rt, Key::Down);
    assert!(highlight_in_view(&rt), "the arrows still bring theirs in");
}

#[test]
fn a_key_that_takes_over_the_last_row_the_pointer_highlighted_brings_it_into_view() {
    let rows = (0..100).map(|n| item(&format!("row-{n}"), &format!("Row {n}")).into());
    let mut rt = configured("@", rows.collect());
    typed(&mut rt, "@");
    let list = rect(&rt, "composer-popup");
    let (x, bottom) = (list[0] + list[2] / 2.0, list[1] + list[3]);
    rt.pointer_move(x, list[1] + list[3] / 2.0);
    // To the end, then back up by half a row.
    for by in [-1e6, 10.0] {
        rt.wheel(x, list[1] + list[3] / 2.0, by);
        wait(&mut rt, 1.0);
    }
    let cut = rect(&rt, "composer/row/row-99");
    assert!(cut[1] < bottom - 1.0 && cut[1] + cut[3] > bottom + 1.0);
    rt.pointer_move(x, bottom - 1.0);
    wait(&mut rt, 1.0);
    assert_eq!(highlighted(&rt), Some("row-99"));
    assert!(!highlight_in_view(&rt), "the pointer scrolls nothing");

    plain(&mut rt, Key::PageDown);
    assert_eq!(highlighted(&rt), Some("row-99"));
    assert!(highlight_in_view(&rt));
}

#[test]
fn the_apps_command_enter_waits_while_the_list_is_open_and_sends_once_it_closes() {
    let mut rt = runtime(App {
        return_inserts_newline: true,
        ..app("", Config::default())
    });
    focus(&mut rt, "composer");
    typed(&mut rt, "@al");
    key(&mut rt, Key::Enter, PRIMARY);
    assert_eq!(rt.state.sent, 0, "a half-typed mention isn't sent");
    assert!(open(&rt));
    assert_eq!(text(&rt), "@al", "and nothing is chosen");

    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    key(&mut rt, Key::Enter, PRIMARY);
    assert_eq!(rt.state.sent, 1);
    assert_eq!(text(&rt), "@al");
}

#[test]
fn the_apps_command_enter_waits_on_an_empty_list_a_loading_one_and_an_arguments_values() {
    for (input, is_text) in [("@zzzz", "@zzzz"), ("#d", "#d"), ("/mo", "/model ")] {
        let config = Config {
            empty_part: true,
            ..Config::default()
        };
        let mut rt = runtime(App {
            return_inserts_newline: true,
            ..app("", config)
        });
        focus(&mut rt, "composer");
        typed(&mut rt, input);
        match input {
            "#d" => wait(&mut rt, 0.2),
            "/mo" => plain(&mut rt, Key::Tab),
            _ => {}
        }
        assert!(open(&rt), "{input}");
        key(&mut rt, Key::Enter, PRIMARY);
        assert_eq!((rt.state.sent, text(&rt)), (0, is_text), "{input}");
        assert!(open(&rt), "{input}");
    }
}

#[test]
fn in_a_dialog_a_press_chooses_an_option_and_escape_closes_the_list_first() {
    let mut rt = runtime(App {
        in_dialog: true,
        ..app("", Config::default())
    });
    click(&mut rt, "settings");
    focus(&mut rt, "composer");
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert!(mounted(&rt, "settings-popup"), "the Escape was the list's");
    typed(&mut rt, " @bo");
    let (x, y) = center(&rt, "composer/row/bob");
    let picked = rt.element_at_with(x, y, Pick::new().interactive(true));
    let picked = picked.as_ref().and_then(|picked| picked.key());
    assert_eq!(
        picked,
        Some("composer/row/bob"),
        "the list is over the dialog"
    );
    click(&mut rt, "composer/row/bob");
    assert_eq!(text(&rt), "@a @Bob ");
    assert!(mounted(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "composer");
    plain(&mut rt, Key::Escape);
    assert!(
        !mounted(&rt, "settings-popup"),
        "with no list, Escape is the dialog's"
    );
}

#[test]
fn the_status_says_the_count_and_the_keys_once_typing_pauses() {
    let mut rt = composing("@");
    assert_eq!(node(&rt, "composer/status")["name"], "");
    wait(&mut rt, 0.4);
    let status = node(&rt, "composer/status");
    assert_eq!(status["role"], "status");
    assert!(states(&status).contains(&"live-polite"));
    assert_eq!(
        status["name"],
        "4 suggestions. Up and Down to choose, Enter to insert"
    );
}

#[test]
fn an_argument_shows_ghost_text_at_the_caret_that_readers_skip() {
    let mut rt = composing("/mo");
    plain(&mut rt, Key::Tab);
    assert_eq!(text(&rt), "/model ");
    let hint = rt.state.composer.menu().hint().to_owned();
    assert!(!hint.is_empty());
    assert!(drawn(&rt, "composer/hint"));
    assert!(find(&rt.accessibility_json(), "composer/hint").is_none());
    assert!(rect(&rt, "composer/hint")[0] >= rect(&rt, "composer/caret")[0]);
    assert_eq!(options(&rt), ["opus", "sonnet"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/model opus ");
    assert!(!drawn(&rt, "composer/hint"));
}

#[test]
fn undo_takes_back_the_choice_then_the_last_arguments_label() {
    let modes = vec![
        item("fast", "Fast mode").into(),
        item("slow", "Slow mode").into(),
    ];
    let mode = Argument {
        required: true,
        items: Some(Items::Data(modes)),
        ..Argument::new("mode")
    };
    let mut rt = configured("/", vec![pick(mode)]);
    typed(&mut rt, "/pi");
    plain(&mut rt, Key::Tab);
    typed(&mut rt, "F");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/pick fast ");
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(text(&rt), "/pick Fast mode ");
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(text(&rt), "/pick F");
}

#[test]
fn the_apps_replacement_of_the_text_ends_argument_entry_and_keeps_the_apps_text() {
    let prompt = Argument {
        required: true,
        ..Argument::new("prompt")
    };
    let mut rt = configured("/", vec![pick(prompt)]);
    typed(&mut rt, "hi /pi");
    plain(&mut rt, Key::Tab);
    assert_eq!(rt.state.composer.menu().argument(), Some("prompt"));
    rt.update(|s, _| s.composer.editor_mut().replace_text("😀😀 looking"));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.composer.menu().argument(), None);
    assert_eq!(rt.state.composer.menu().anchor(), None);
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "😀😀 looking");
}

#[test]
fn an_item_that_submits_hands_the_field_to_the_app() {
    let mut rt = composing("/se");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/send ");
    assert_eq!(rt.state.submitted, 1);
}

#[test]
fn the_apps_answer_replaces_the_default_text() {
    let mut rt = composing("@bo");
    rt.state.answer = Insertion::Text("Robert ".into());
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "Robert ");
    rt.state.answer = Insertion::Nothing;
    typed(&mut rt, "@al");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "Robert @al");
}

#[test]
fn a_loader_runs_after_the_pause_and_its_items_land() {
    let mut rt = composing("#d");
    assert!(rt.state.loads.is_empty());
    wait(&mut rt, 0.2);
    assert_eq!(rt.state.loads.len(), 1);
    let load = rt.state.loads[0].clone();
    assert_eq!(load.request.query, "d");
    assert!(
        rt.accessibility_tree()
            .nodes
            .iter()
            .any(|(_, node)| { node.author_id() == Some("composer-popup") && node.is_busy() })
    );
    rt.update(move |s, tx| {
        let items = vec![item("design", "design").into(), item("dev", "dev").into()];
        menu().loaded(s, load.request.id, Ok(items), tx);
    });
    rt.frame(FRAME);
    assert_eq!(options(&rt), ["design", "dev"]);
}

#[test]
fn the_apps_own_edit_closes_the_match_and_opens_none() {
    let mut rt = composing("@a");
    rt.update(|s, _| s.composer.editor_mut().replace_text("plain"));
    rt.frame(FRAME);
    assert!(!open(&rt));
    rt.update(|s, _| s.composer.editor_mut().replace_text("@b"));
    rt.frame(FRAME);
    assert!(!open(&rt), "an edit the app makes opens nothing");
}

#[test]
fn a_load_that_lands_with_the_apps_edit_opens_nothing() {
    let mut rt = composing("#");
    wait(&mut rt, 0.3);
    let id = rt.state.loads[0].request.id;
    rt.update(|s, tx| menu().close(s, tx));
    rt.frame(FRAME);
    rt.update(move |s, tx| {
        let editor = s.composer.editor_mut();
        editor.set_selection(0, 1);
        editor.insert("@al");
        menu().loaded(s, id, Ok(vec![item("late", "Late").into()]), tx);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(text(&rt), "@al");
    assert!(!open(&rt));
    assert_eq!(rt.state.log.last().unwrap(), "open false Imperative");
}

#[test]
fn an_input_method_opens_nothing_until_it_commits() {
    let mut rt = composing("");
    rt.ime(Ime::Preedit("＠".into(), None, Vec::new()));
    rt.frame(FRAME);
    assert!(!open(&rt));
    rt.ime(Ime::Commit("＠".into()));
    rt.frame(FRAME);
    assert!(open(&rt));
    assert_eq!(text(&rt), "＠");
}

#[test]
fn the_controller_opens_inserts_and_closes() {
    let mut rt = runtime(app("hi ", Config::default()));
    rt.update(|s, tx| menu().open(s, Some("@"), tx));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(text(&rt), "hi @");
    assert!(open(&rt));
    assert_eq!(focused(&rt), "composer");
    rt.update(|s, tx| menu().insert(s, "@everyone ", tx));
    rt.frame(FRAME);
    assert_eq!(text(&rt), "hi @everyone ");
    assert!(!open(&rt));
}

fn modes(single_line: bool, before: &str, after: &str) -> Runtime<App> {
    let modes = vec![
        item("fast", "Fast mode").into(),
        item("slow", "Slow mode").into(),
    ];
    let mode = Argument {
        required: true,
        items: Some(Items::Data(modes)),
        ..Argument::new("mode")
    };
    let machine = Machine::new(
        vec![Trigger::new("/", Items::Data(vec![pick(mode)]))],
        Config::default(),
    );
    let composer = TriggerMenuState::new(machine, &format!("{before}{after}"));
    let mut rt = runtime(App {
        composer,
        single_line,
        ..app("", Config::default())
    });
    focus(&mut rt, "composer");
    let at = before.len();
    rt.update(move |s, _| s.composer.editor_mut().set_caret(at));
    rt.frame(FRAME);
    typed(&mut rt, "/pi");
    plain(&mut rt, Key::Tab);
    rt
}

fn exact_argument_pick(tail: &str) -> Runtime<App> {
    let mut rt = modes(false, "", tail);
    typed(&mut rt, "Fast mode ");
    assert_eq!(text(&rt), format!("/pick Fast mode {tail}"));
    plain(&mut rt, Key::Enter);
    rt
}

#[test]
fn undo_after_accepting_an_exact_argument_label() {
    let mut rt = exact_argument_pick("");
    assert_eq!(text(&rt), "/pick fast ");
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(
        text(&rt),
        "/pick Fast mode ",
        "a label that is the typed text adds no undo step"
    );
}

#[test]
fn accepting_an_exact_argument_label_keeps_the_rest_of_the_draft() {
    let rt = exact_argument_pick("tail to keep");
    assert_eq!(text(&rt), "/pick fast tail to keep");
}

#[derive(Clone, Copy, Debug)]
enum Choice {
    Enter,
    Tab,
    Press,
}

#[test]
fn each_undo_after_a_choice_takes_back_one_write_and_the_rest_stays() {
    let placements = [("", ""), ("", "tail to keep"), ("hi ", "tail")];
    for single_line in [false, true] {
        for choice in [Choice::Enter, Choice::Tab, Choice::Press] {
            for typed_label in ["Fast mode ", "fast mode ", "F"] {
                for (before, after) in placements {
                    let case = format!(
                        "single line {single_line}, {choice:?}, typed {typed_label:?}, \
                         {before:?} before the caret, {after:?} after it"
                    );
                    let mut rt = modes(single_line, before, after);
                    typed(&mut rt, typed_label);
                    let draft = format!("{before}/pick {typed_label}{after}");
                    assert_eq!(text(&rt), draft, "{case}");
                    choose(&mut rt, choice);
                    let chosen = format!("{before}/pick fast {after}");
                    let label = format!("{before}/pick Fast mode {after}");
                    let states = match typed_label == "Fast mode " {
                        true => vec![chosen.as_str(), draft.as_str()],
                        false => vec![chosen.as_str(), label.as_str(), draft.as_str()],
                    };
                    undo_and_redo(&mut rt, &states, &case);
                }
            }
        }
    }
}

#[test]
fn an_app_edit_cannot_reopen_an_async_match_after_its_new_result() {
    let mut rt = composing("#d");
    wait(&mut rt, 0.2);
    let first = rt.state.loads[0].request.id;
    rt.update(move |s, tx| menu().loaded(s, first, Ok(Vec::new()), tx));
    rt.frame(FRAME);
    assert!(!open(&rt));
    rt.update(|s, _| s.composer.editor_mut().insert("e"));
    rt.frame(FRAME);
    assert!(!open(&rt), "an app edit must not open the list");
    wait(&mut rt, 0.2);
    let second = rt.state.loads[1].request.id;
    let dev = vec![item("dev", "dev").into()];
    rt.update(move |s, tx| menu().loaded(s, second, Ok(dev), tx));
    rt.frame(FRAME);
    assert!(
        !open(&rt),
        "a load that lands after an app edit must not open the list"
    );
    assert_eq!(rt.state.composer.menu().query(), "de");
}

const REDO: Mods = Mods {
    shift: cfg!(target_os = "macos"),
    ..PRIMARY
};

fn undo(rt: &mut Runtime<App>) {
    key(rt, Key::Command('z'), PRIMARY);
}

fn redo(rt: &mut Runtime<App>) {
    let letter = if cfg!(target_os = "macos") { 'z' } else { 'y' };
    key(rt, Key::Command(letter), REDO);
}

fn selection(rt: &mut Runtime<App>) -> (usize, usize) {
    rt.state.composer.editor_mut().range()
}

/// Checks the text is `states[0]`, undoes once per later state, checking each, and redoes back.
fn undo_and_redo(rt: &mut Runtime<App>, states: &[&str], case: &str) {
    assert_eq!(text(rt), states[0], "{case}");
    for (n, state) in states.iter().enumerate().skip(1) {
        undo(rt);
        assert_eq!(text(rt), *state, "undo {n}: {case}");
    }
    for (n, state) in states.iter().rev().enumerate().skip(1) {
        redo(rt);
        assert_eq!(text(rt), *state, "redo {n}: {case}");
    }
}

fn choose(rt: &mut Runtime<App>, choice: Choice) {
    match choice {
        Choice::Enter => plain(rt, Key::Enter),
        Choice::Tab => plain(rt, Key::Tab),
        Choice::Press => click(rt, "composer/row/fast"),
    }
}

#[test]
fn a_caret_set_in_on_select_gives_way_to_the_choices_write() {
    for choice in [Choice::Enter, Choice::Tab, Choice::Press] {
        let mut rt = modes(false, "", " tail");
        rt.state.edit_on_select = |editor| editor.set_caret(0);
        typed(&mut rt, "F");
        assert_eq!(selection(&mut rt), (7, 7));
        choose(&mut rt, choice);
        assert_eq!(text(&rt), "/pick fast  tail", "{choice:?}");
        assert_eq!(
            selection(&mut rt),
            (11, 11),
            "the write puts the caret: {choice:?}"
        );
        undo(&mut rt);
        assert_eq!(text(&rt), "/pick Fast mode  tail", "undo 1: {choice:?}");
        assert_eq!(selection(&mut rt), (0, 0), "{choice:?}");
        undo(&mut rt);
        assert_eq!(text(&rt), "/pick F tail", "undo 2: {choice:?}");
        assert_eq!(selection(&mut rt), (7, 7), "{choice:?}");
    }
    let mut rt = modes(false, "", " tail");
    rt.state.edit_on_select = |editor| editor.set_caret(0);
    rt.state.answer = Insertion::Nothing;
    typed(&mut rt, "F");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/pick Fast mode  tail", "the label stays");
    assert_eq!(
        selection(&mut rt),
        (0, 0),
        "with nothing written the app's caret stays"
    );
    undo(&mut rt);
    assert_eq!(text(&rt), "/pick F tail");
    assert_eq!(selection(&mut rt), (7, 7));
}

fn edited_on_select(edit: fn(&mut TextEdit)) -> Runtime<App> {
    let mut rt = modes(false, "", "tail");
    rt.state.edit_on_select = edit;
    typed(&mut rt, "F");
    assert_eq!(text(&rt), "/pick Ftail");
    plain(&mut rt, Key::Enter);
    rt
}

#[test]
fn on_select_prefix_outside_the_choice_survives() {
    let mut rt = edited_on_select(|editor| {
        editor.set_caret(0);
        editor.insert("prefix ");
    });
    assert_eq!(text(&rt), "prefix /pick fast tail");
    assert_eq!(selection(&mut rt), (18, 18));
    let states = [
        "prefix /pick fast tail",
        "prefix /pick Fast mode tail",
        "/pick Fast mode tail",
        "/pick Ftail",
    ];
    undo_and_redo(
        &mut rt,
        &states,
        "the choice, the app's edit, then the label",
    );
}

#[test]
fn an_on_select_edit_after_the_choice_survives_as_its_own_undo_step() {
    let mut rt = edited_on_select(|editor| {
        editor.set_caret(editor.text.len());
        editor.insert(" [app]");
    });
    assert_eq!(selection(&mut rt), (11, 11));
    let states = [
        "/pick fast tail [app]",
        "/pick Fast mode tail [app]",
        "/pick Fast mode tail",
        "/pick Ftail",
    ];
    undo_and_redo(
        &mut rt,
        &states,
        "the choice, the app's edit, then the label",
    );
}

#[test]
fn an_on_select_edit_into_the_choice_stands_and_nothing_is_written_over_it() {
    let mut rt = edited_on_select(|editor| {
        assert_eq!(editor.text, "/pick Fast mode tail");
        editor.set_selection(6, 10);
        editor.insert("Slow");
    });
    assert_eq!(text(&rt), "/pick Slow mode tail");
    assert!(!open(&rt));
    assert_eq!(selection(&mut rt), (10, 10));
    let states = [
        "/pick Slow mode tail",
        "/pick Fast mode tail",
        "/pick Ftail",
    ];
    undo_and_redo(&mut rt, &states, "the app's edit, then the label");
}

fn pills(rt: &mut Runtime<App>) -> Vec<(Range<usize>, String)> {
    let editor = rt.state.composer.editor_mut();
    editor.pills().map(|(at, id)| (at, id.to_owned())).collect()
}

fn mention(state: App) -> Runtime<App> {
    let mut rt = runtime(state);
    focus(&mut rt, "composer");
    typed(&mut rt, "@bo");
    plain(&mut rt, Key::Enter);
    rt
}

#[test]
fn the_app_can_replace_a_mention_with_a_pill() {
    let mut state = app("", Config::default());
    state.answer = Insertion::Nothing;
    state.edit_on_select = |editor| {
        editor.replace_with_pill(0..editor.text.len(), "person:bob", "@Bob");
    };
    let mut rt = mention(state);
    let bob = vec![(0..4, "person:bob".to_owned())];
    assert_eq!(text(&rt), "@Bob");
    assert_eq!(pills(&mut rt), bob);
    undo(&mut rt);
    assert_eq!(text(&rt), "@bo");
    redo(&mut rt);
    assert_eq!(pills(&mut rt), bob);
}

#[test]
fn an_existing_pill_between_the_choice_and_an_app_insert_keeps_its_id() {
    let mut state = app(" tail", Config::default());
    let editor = state.composer.editor_mut();
    editor.set_caret(1);
    editor.insert_pill("person:alice", "Alice");
    editor.set_caret(0);
    state.edit_on_select = |editor| {
        assert_eq!(editor.text, "@bo Alicetail");
        editor.set_caret(editor.text.len());
        editor.insert(" [app]");
    };
    let mut rt = mention(state);
    assert_eq!(text(&rt), "@Bob  Alicetail [app]");
    assert_eq!(pills(&mut rt), [(6..11, "person:alice".to_owned())]);
}

#[test]
fn editing_text_from_a_removed_pill_keeps_its_unchanged_bytes() {
    let mut state = app(" ", Config::default());
    state
        .composer
        .editor_mut()
        .insert_pill("person:alice", "Alice");
    state.composer.editor_mut().set_caret(0);
    state.answer = Insertion::Nothing;
    state.edit_on_select = |editor| {
        assert_eq!(editor.text, "@bo Alice");
        editor.set_marks(Vec::new());
        editor.set_selection(8, 9);
        editor.insert("ia");
    };
    let mut rt = mention(state);
    assert_eq!(text(&rt), "@bo Alicia");
    assert!(pills(&mut rt).is_empty());
}

#[test]
fn clear_history_in_on_select_keeps_prior_typing_out_of_undo() {
    let mut state = app("", Config::default());
    state.answer = Insertion::Nothing;
    state.edit_on_select = TextEdit::clear_history;
    let mut rt = mention(state);
    assert_eq!(rt.state.composer.editor_mut().history_len(), (0, 0));
    undo(&mut rt);
    assert_eq!(text(&rt), "@bo");
}

#[test]
fn undo_does_not_restore_a_draft_cleared_on_submit() {
    let mut rt = composing("");
    rt.state.clear_on_submit = true;
    typed(&mut rt, "/se");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submitted, 1);
    assert_eq!(text(&rt), "");
    assert_eq!(rt.state.composer.editor_mut().history_len(), (0, 0));
    undo(&mut rt);
    assert_eq!(text(&rt), "");
}

/// An empty field whose choices go in as tokens.
fn with_tokens(trigger: &str, items: Vec<Entry<String>>) -> Runtime<App> {
    with_tokens_in(token_field(""), trigger, items)
}

fn with_tokens_in(editor: TextEdit, trigger: &str, items: Vec<Entry<String>>) -> Runtime<App> {
    with_trigger(editor, Trigger::new(trigger, Items::Data(items)), true)
}

/// A field over `editor` with `trigger`, whose choices go in as tokens when `tokens` says so.
fn with_trigger(editor: TextEdit, trigger: Trigger<String>, tokens: bool) -> Runtime<App> {
    let machine = Machine::new(vec![trigger], Config::default());
    let mut rt = runtime(App {
        composer: TriggerMenuState::with_editor(machine, editor),
        tokens,
        ..app("", Config::default())
    });
    focus(&mut rt, "composer");
    rt
}

fn friends() -> Vec<Entry<String>> {
    vec![item("ada", "Ada").into(), item("bob", "Bob").into()]
}

/// Pastes what the clipboard holds, as the Paste command does.
fn paste(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.request_paste());
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn select(rt: &mut Runtime<App>, at: Range<usize>) {
    rt.state
        .composer
        .editor_mut()
        .set_selection(at.start, at.end);
}

fn token(at: Range<usize>, id: &str) -> (Range<usize>, String) {
    (at, id.to_owned())
}

#[test]
fn backspace_against_a_token_labelled_with_its_trigger_opens_nothing_and_enter_keeps_it() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "@Ada ");
    assert_eq!(selection(&mut rt), (5, 5));
    let ada = [token(0..4, "id:ada")];
    assert_eq!(pills(&mut rt), ada);
    plain(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), "@Ada");
    assert!(!open(&rt), "a token's label is no trigger");
    plain(&mut rt, Key::Enter);
    assert_eq!(pills(&mut rt), ada, "Enter leaves the token as it is");
    assert_eq!(rt.state.sent, 1, "Enter is the field's own again");
}

#[test]
fn a_letter_after_a_token_opens_nothing_and_a_trigger_there_opens_the_list() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Backspace);
    typed(&mut rt, "x");
    assert_eq!(text(&rt), "@Adax");
    assert!(!open(&rt));
    plain(&mut rt, Key::Backspace);
    typed(&mut rt, "@");
    assert_eq!(options(&rt), ["Ada", "Bob"]);
    typed(&mut rt, "b");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "@Ada@Bob ");
    assert_eq!(
        pills(&mut rt),
        [token(0..4, "id:ada"), token(4..8, "id:bob")]
    );
}

#[test]
fn a_query_typed_before_a_token_ends_where_the_token_starts() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Home);
    typed(&mut rt, "@b");
    assert_eq!(options(&rt), ["Bob"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "@Bob @Ada ");
    assert_eq!(
        pills(&mut rt),
        [token(0..4, "id:bob"), token(5..9, "id:ada")]
    );
}

#[test]
fn one_undo_takes_back_a_token_with_its_space_and_the_list_opens_on_the_query() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "hi ");
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    let ada = [token(3..7, "id:ada")];
    assert_eq!(text(&rt), "hi @Ada ");
    assert_eq!(pills(&mut rt), ada);
    undo(&mut rt);
    assert_eq!(text(&rt), "hi @a");
    assert!(pills(&mut rt).is_empty());
    assert_eq!(options(&rt), ["Ada"]);
    redo(&mut rt);
    assert_eq!(text(&rt), "hi @Ada ");
    assert_eq!(pills(&mut rt), ada);
    assert!(!open(&rt));
}

#[test]
fn a_token_before_whitespace_takes_no_space_and_leaves_the_caret_after_it() {
    for space in [" ", "\n", "\u{3000}"] {
        let mut editor = token_field(&format!("{space}tail"));
        editor.set_caret(0);
        let mut rt = with_tokens_in(editor, "@", friends());
        typed(&mut rt, "@a");
        plain(&mut rt, Key::Enter);
        assert_eq!(text(&rt), format!("@Ada{space}tail"));
        assert_eq!(selection(&mut rt), (4, 4), "{space:?}");
    }
}

#[test]
fn an_empty_label_and_a_secure_field_take_no_token() {
    let machine = || Machine::new(Vec::<Trigger<String>>::new(), Config::default());
    let cases = [
        ("", TextEdit::new("@a")),
        ("Ada", TextEdit::new("@a").secure()),
    ];
    for (label, editor) in cases {
        let mut state = TriggerMenuState::with_editor(machine(), editor);
        state.insert_token(0..2, "id:ada", label);
        assert_eq!(state.text(), "@a", "{label:?}");
        assert_eq!(state.editor_mut().history_len(), (0, 0), "{label:?}");
    }
}

#[test]
fn a_draft_loaded_with_tokens_opens_nothing_and_keeps_them() {
    let mut draft = token_field("hi ");
    draft.insert_pill("id:ada", "@Ada");
    let mut rt = with_tokens_in(draft, "@", friends());
    assert_eq!(text(&rt), "hi @Ada");
    typed(&mut rt, "!");
    plain(&mut rt, Key::Backspace);
    assert!(!open(&rt));
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
    assert_eq!(pills(&mut rt), [token(3..7, "id:ada")]);
}

/// `/ask `, which takes `arguments`, with a token labelled `label` pasted after it.
fn asking(arguments: Vec<Argument<String>>, label: &str) -> Runtime<App> {
    let ask = Item {
        arguments,
        ..item("ask", "ask")
    };
    let mut draft = token_field("");
    draft.insert_pill("id:ada", label);
    draft.set_selection(0, label.len());
    let mut rt = with_tokens_in(draft, "/", vec![ask.into()]);
    rt.state.tokens = false;
    rt.use_clipboard(&rune::clipboard::memory());
    key(&mut rt, Key::Command('x'), PRIMARY);
    assert_eq!(text(&rt), "");
    typed(&mut rt, "/a");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/ask ");
    paste(&mut rt);
    assert_eq!(text(&rt), format!("/ask {label}"));
    assert_eq!(pills(&mut rt), [token(5..5 + label.len(), "id:ada")]);
    rt
}

#[test]
fn a_token_pasted_into_a_free_text_argument_is_its_value_and_stays_a_token() {
    for label in ["@Ada", "Al"] {
        let required = Argument {
            required: true,
            ..Argument::new("who")
        };
        let mut rt = asking(vec![required], label);
        plain(&mut rt, Key::Enter);
        assert_eq!(text(&rt), format!("/ask {label} "));
        assert_eq!(pills(&mut rt), [token(5..5 + label.len(), "id:ada")]);
        let heard = format!("select ask [(\"who\", {label:?})]");
        assert!(rt.state.log.contains(&heard), "{:?}", rt.state.log);
    }
}

#[test]
fn a_suggestion_that_continues_or_changes_a_tokens_label_replaces_the_token() {
    // `Adam` continues `Ada`, and changes `Adz` after two letters. A second argument, required,
    // keeps `on_select` from running, so the choice's write alone says what it took out.
    for label in ["Ada", "Adz"] {
        let loaded = Argument {
            items: Some(Items::Loader),
            ..Argument::new("who")
        };
        let why = Argument {
            required: true,
            ..Argument::new("why")
        };
        let mut rt = asking(vec![loaded, why], label);
        wait(&mut rt, 0.2);
        let load = rt.state.loads.pop().expect("a load");
        rt.update(move |s, tx| {
            let adam = Ok(vec![item("Adam", "Adam").into()]);
            menu().loaded(s, load.request.id, adam, tx);
        });
        rt.frame(FRAME);
        assert_eq!(options(&rt), ["Adam"]);
        let mut reader = listening(&mut rt);
        read_out(&mut rt, &mut reader);
        plain(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "/ask Adam ", "{label}");
        assert!(pills(&mut rt).is_empty(), "{label}");
        let selected = rt.state.log.iter().any(|heard| heard.starts_with("select"));
        assert!(!selected, "{:?}", rt.state.log);
        let removed = format!("Removed {label}");
        assert_eq!(read_out(&mut rt, &mut reader), [removed]);
    }
}

#[test]
fn an_item_that_continues_goes_in_as_a_token_and_the_next_choice_adds_another() {
    let urgent = Item {
        after: After::Continue,
        ..item("urgent", "urgent")
    };
    let mut rt = with_tokens("+", vec![urgent.into(), item("later", "later").into()]);
    typed(&mut rt, "+u");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "+urgent ");
    assert_eq!(options(&rt), ["urgent", "later"]);
    typed(&mut rt, "l");
    assert_eq!(options(&rt), ["later"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "+urgent +later ");
    assert!(!open(&rt));
    assert_eq!(
        pills(&mut rt),
        [token(0..7, "id:urgent"), token(8..14, "id:later")]
    );
}

#[test]
fn an_item_that_submits_goes_in_as_a_token_before_the_app_hears_it() {
    let send = Item {
        after: After::Submit,
        ..item("send", "send")
    };
    let mut rt = with_tokens("/", vec![send.into()]);
    typed(&mut rt, "/s");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submitted, 1);
    assert_eq!(text(&rt), "/send ");
    assert_eq!(pills(&mut rt), [token(0..5, "id:send")]);
}

#[test]
fn a_reader_hears_each_token_the_user_puts_in_or_takes_out() {
    let mut rt = with_tokens("@", friends());
    let mut reader = listening(&mut rt);
    typed(&mut rt, "@a");
    assert!(read_out(&mut rt, &mut reader).is_empty());
    plain(&mut rt, Key::Enter);
    assert_eq!(read_out(&mut rt, &mut reader), ["Inserted @Ada"]);
    plain(&mut rt, Key::Backspace);
    assert!(read_out(&mut rt, &mut reader).is_empty(), "the space");
    plain(&mut rt, Key::Backspace);
    assert_eq!(read_out(&mut rt, &mut reader), ["Removed @Ada"]);
    undo(&mut rt);
    assert_eq!(read_out(&mut rt, &mut reader), ["Inserted @Ada"]);
    redo(&mut rt);
    assert_eq!(read_out(&mut rt, &mut reader), ["Removed @Ada"]);
}

#[test]
fn one_edit_says_the_tokens_it_takes_out_then_those_it_puts_in_as_one_message() {
    let mut draft = token_field("");
    draft.insert_pill("id:ada", "@Ada");
    draft.insert(" and ");
    draft.insert_pill("id:bob", "@Bob");
    let end = draft.text.len();
    draft.set_selection(0, end);
    let mut rt = with_tokens_in(draft, "@", friends());
    rt.use_clipboard(&rune::clipboard::memory());
    let mut reader = listening(&mut rt);
    assert!(read_out(&mut rt, &mut reader).is_empty(), "a loaded draft");
    key(&mut rt, Key::Command('x'), PRIMARY);
    let heard = read_out(&mut rt, &mut reader);
    assert_eq!(heard, ["Removed @Ada. Removed @Bob"]);
    paste(&mut rt);
    let heard = read_out(&mut rt, &mut reader);
    assert_eq!(heard, ["Inserted @Ada. Inserted @Bob"]);
    select(&mut rt, 9..13);
    key(&mut rt, Key::Command('c'), PRIMARY);
    select(&mut rt, 0..4);
    paste(&mut rt);
    assert_eq!(text(&rt), "@Bob and @Bob");
    let heard = read_out(&mut rt, &mut reader);
    assert_eq!(heard, ["Removed @Ada. Inserted @Bob"]);
}

#[test]
fn the_apps_own_edits_to_tokens_are_unheard_even_where_the_text_keeps_its_length() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    let mut reader = listening(&mut rt);
    read_out(&mut rt, &mut reader);
    rt.update(|s, _| (s.composer.editor_mut()).replace_with_pill(0..4, "id:bob", "@Bob"));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(pills(&mut rt), [token(0..4, "id:bob")]);
    assert!(read_out(&mut rt, &mut reader).is_empty());
    plain(&mut rt, Key::Backspace);
    assert_eq!(read_out(&mut rt, &mut reader), ["Removed @Bob"]);
}

#[test]
fn the_app_words_what_a_reader_hears_by_id_and_empty_words_say_nothing() {
    let mut rt = with_tokens("@", friends());
    rt.use_clipboard(&rune::clipboard::memory());
    rt.state.token_words = Some(|change| match change {
        TokenChange::Inserted { id, label } => format!("Inserted {id} as {label}"),
        _ => String::new(),
    });
    let mut reader = listening(&mut rt);
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    let heard = read_out(&mut rt, &mut reader);
    assert_eq!(heard, ["Inserted id:ada as @Ada"]);
    typed(&mut rt, "@b");
    plain(&mut rt, Key::Enter);
    read_out(&mut rt, &mut reader);
    select(&mut rt, 0..10);
    key(&mut rt, Key::Command('x'), PRIMARY);
    assert_eq!(text(&rt), "");
    assert!(read_out(&mut rt, &mut reader).is_empty(), "two removals");
}

#[test]
fn an_input_method_that_writes_over_a_token_says_so_once_it_commits() {
    let mut rt = with_tokens("@", friends());
    typed(&mut rt, "@a");
    plain(&mut rt, Key::Enter);
    let mut reader = listening(&mut rt);
    read_out(&mut rt, &mut reader);
    select(&mut rt, 0..4);
    rt.ime(Ime::Preedit("か".into(), None, Vec::new()));
    rt.frame(FRAME);
    assert!(read_out(&mut rt, &mut reader).is_empty(), "composing");
    rt.ime(Ime::Commit("か".into()));
    rt.frame(FRAME);
    assert_eq!(text(&rt), "か ");
    assert_eq!(read_out(&mut rt, &mut reader), ["Removed @Ada"]);
}

#[test]
fn a_submit_that_clears_the_draft_says_only_the_token_it_chose() {
    let send = Item {
        after: After::Submit,
        ..item("send", "send")
    };
    let mut rt = with_tokens("/", vec![send.into()]);
    rt.state.clear_on_submit = true;
    let mut reader = listening(&mut rt);
    typed(&mut rt, "/s");
    plain(&mut rt, Key::Enter);
    assert_eq!((rt.state.submitted, text(&rt)), (1, ""));
    assert_eq!(read_out(&mut rt, &mut reader), ["Inserted /send"]);
}

#[test]
fn a_token_ends_a_query_whose_chars_take_its_filler() {
    // `@` takes letters and `(`, and `é` is a token of two bytes, filler with no U+FFFC.
    let trigger = Trigger {
        filter: Filter::Off,
        query_chars: QueryChars::Custom(|c| c.is_alphabetic() || c == '('),
        ..Trigger::new("@", Items::Data(friends()))
    };
    let mut draft = token_field("");
    draft.insert_pill("saved", "é");
    draft.set_selection(0, 2);
    let mut rt = with_trigger(draft, trigger, false);
    rt.use_clipboard(&rune::clipboard::memory());
    key(&mut rt, Key::Command('x'), PRIMARY);
    typed(&mut rt, "@a");
    assert!(open(&rt));
    paste(&mut rt);
    assert_eq!(text(&rt), "@aé");
    assert!(!open(&rt), "the token ends the query");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "@aé");
    assert_eq!(pills(&mut rt), [token(2..4, "saved")]);
}

#[test]
fn a_final_argument_that_fills_a_length_limit_is_accepted_without_its_space() {
    let ask = Item {
        arguments: vec![Argument {
            required: true,
            ..Argument::new("query")
        }],
        ..item("ask", "ask")
    };
    let trigger = Trigger::new("/", Items::Data(vec![ask.into()]));
    let draft = TextEdit::new("").with_input_budget(InputBudget::chars(8));
    let mut rt = with_trigger(draft, trigger, false);
    typed(&mut rt, "/a");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "abc");
    assert_eq!(text(&rt), "/ask abc");
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/ask abc");
    assert!(!open(&rt));
    let heard = r#"select ask [("query", "abc")]"#;
    assert!(
        rt.state.log.iter().any(|l| l == heard),
        "{:?}",
        rt.state.log
    );
}

#[test]
fn an_insert_a_length_limit_cuts_leaves_the_caret_after_what_went_in() {
    let trigger = Trigger::new("@", Items::Data(friends()));
    let draft = TextEdit::new("tail").with_input_budget(InputBudget::chars(5));
    let mut rt = with_trigger(draft, trigger, false);
    rt.update(|s, tx| {
        s.composer.editor_mut().set_caret(0);
        menu().insert(s, "XYZ", tx);
    });
    rt.frame(FRAME);
    assert_eq!(text(&rt), "Xtail");
    assert_eq!(selection(&mut rt), (1, 1));
}

#[test]
fn a_token_a_length_limit_cant_take_whole_stays_out_and_its_space_goes_in_only_if_it_fits() {
    let machine = || Machine::<String>::new(Vec::new(), Config::default());
    let limited = |most| token_field("@a").with_input_budget(InputBudget::chars(most));
    let mut state = TriggerMenuState::with_editor(machine(), limited(3));
    state.insert_token(0..2, "ada", "@Ada");
    assert_eq!(state.text(), "@a");
    assert_eq!(state.editor_mut().pills().count(), 0);
    assert_eq!(state.editor_mut().range(), (2, 2));
    assert_eq!(state.editor_mut().history_len(), (0, 0));
    let mut state = TriggerMenuState::with_editor(machine(), limited(4));
    state.insert_token(0..2, "ada", "@Ada");
    assert_eq!(state.text(), "@Ada");
    assert_eq!(state.editor_mut().pills().count(), 1);
    let mut state = TriggerMenuState::with_editor(machine(), limited(5));
    state.insert_token(0..2, "ada", "@Ada");
    assert_eq!(state.text(), "@Ada ");
}

#[test]
fn a_draft_loaded_as_the_app_opens_the_menu_says_nothing() {
    let mut rt = with_trigger(
        token_field(""),
        Trigger::new("@", Items::Data(friends())),
        false,
    );
    let mut reader = listening(&mut rt);
    read_out(&mut rt, &mut reader);
    rt.update(|s, tx| {
        s.composer.editor_mut().insert_pill("draft:ada", "@Ada");
        menu().open(s, None, tx);
    });
    rt.frame(FRAME);
    assert_eq!(text(&rt), "@Ada@");
    assert_eq!(pills(&mut rt), [token(0..4, "draft:ada")]);
    assert!(open(&rt));
    assert!(read_out(&mut rt, &mut reader).is_empty());
}

#[test]
fn a_choice_that_takes_a_token_out_and_puts_one_in_says_both_at_once() {
    let ask = Item {
        arguments: vec![Argument {
            required: true,
            items: Some(Items::Data(vec![item("alan", "Alan").into()])),
            ..Argument::new("who")
        }],
        ..item("ask", "ask")
    };
    let trigger = Trigger {
        filter: Filter::Off,
        ..Trigger::new("/", Items::Data(vec![ask.into()]))
    };
    let mut draft = token_field("");
    draft.insert_pill("id:ada", "Ada");
    draft.set_selection(0, 3);
    let mut rt = with_trigger(draft, trigger, true);
    rt.use_clipboard(&rune::clipboard::memory());
    key(&mut rt, Key::Command('x'), PRIMARY);
    typed(&mut rt, "/a");
    plain(&mut rt, Key::Enter);
    paste(&mut rt);
    assert_eq!(text(&rt), "/ask Ada");
    assert_eq!(pills(&mut rt), [token(5..8, "id:ada")]);
    let mut reader = listening(&mut rt);
    read_out(&mut rt, &mut reader);
    plain(&mut rt, Key::Enter);
    assert_eq!(text(&rt), "/ask ");
    assert_eq!(pills(&mut rt), [token(0..4, "id:ask")]);
    let heard = read_out(&mut rt, &mut reader);
    assert_eq!(heard, ["Removed Ada. Inserted /ask"]);
}

#[test]
fn a_token_pasted_over_one_with_the_same_label_says_nothing_as_rune_reports_no_input() {
    let mut draft = token_field("");
    draft.insert_pill("person:ada", "@Ada");
    draft.insert(" and ");
    draft.insert_pill("team:ada", "@Ada");
    let mut rt = with_tokens_in(draft, "@", friends());
    rt.use_clipboard(&rune::clipboard::memory());
    let mut reader = listening(&mut rt);
    read_out(&mut rt, &mut reader);
    select(&mut rt, 9..13);
    key(&mut rt, Key::Command('c'), PRIMARY);
    select(&mut rt, 0..4);
    paste(&mut rt);
    assert_eq!(text(&rt), "@Ada and @Ada");
    assert_eq!(
        pills(&mut rt),
        [token(0..4, "team:ada"), token(9..13, "team:ada")]
    );
    assert!(read_out(&mut rt, &mut reader).is_empty());
}
