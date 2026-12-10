use crate::common;

use common::FRAME;
use common::drive::{click, focused, node, plain, rect, settle, space, states, typed};
use rune::accesskit::{Action, Role};
use rune::{Cx, El, Env, Key, Runtime, Transition, col, text};
use rune_ui_behaviors::{Layer, Select as RuneSelect, Window, lens, window};
use ui_behaviors::select::Input;
use ui_behaviors::{Coverage, Item, Overlays, Select};

struct Lang {
    code: &'static str,
    name: &'static str,
}

impl Item for Lang {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.code
    }
    fn label(&self) -> &str {
        self.name
    }
}

const LANGS: [(&str, &str); 6] = [
    ("en", "English"),
    ("fr", "French"),
    ("de", "German"),
    ("ja", "Japanese"),
    ("pt", "Portuguese"),
    ("es", "Spanish"),
];

struct App {
    overlays: Overlays,
    langs: Vec<Lang>,
    spoken: Select<&'static str>,
    max_labels: Option<usize>,
    list_height: Option<f32>,
    log: Vec<String>,
}

const WINDOW: Window<App> = window!(App => overlays);

fn spoken(s: &App) -> RuneSelect<App, Vec<Lang>> {
    let select = RuneSelect::new("spoken", WINDOW, lens!(App => langs, spoken))
        .trigger(|_, t| {
            text(t.value.as_deref().unwrap_or("Pick some").to_owned()).size(200.0, 24.0)
        })
        .surface(|s| {
            let list = col().w(160.0).padding(4.0);
            match s.list_height {
                Some(height) => list.h(height),
                None => list,
            }
        })
        .row(|_, row| text(row.label.to_string()).h(24.0))
        .transition(Transition::none())
        .on_values_change(|s: &mut App, values, _| s.log.push(values.join(", ")));
    match s.max_labels {
        Some(max) => select.max_labels(max),
        None => select,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let select = spoken(s).view(s, cx, "Languages", &mut layer);
    layer
        .mount(col().child(select))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn langs(rows: &[(&'static str, &'static str)]) -> Vec<Lang> {
    rows.iter()
        .map(|&(code, name)| Lang { code, name })
        .collect()
}

fn multiple(values: &[&'static str]) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        langs: langs(&LANGS),
        spoken: Select::multiple(values.iter().copied()),
        max_labels: None,
        list_height: None,
        log: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (320.0, 360.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.frame(0.0);
    rt
}

fn trigger_value(rt: &Runtime<App>) -> Option<String> {
    node(rt, "spoken")["value"].as_str().map(str::to_owned)
}

fn open(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus("spoken", true));
    rt.frame(FRAME);
    plain(rt, Key::Down);
    settle(rt);
}

fn dispatch(rt: &mut Runtime<App>, input: Input<&'static str>) {
    rt.update(move |s, tx| spoken(s).dispatch(s, input, tx));
    settle(rt);
}

#[test]
fn the_trigger_names_a_value_whose_row_is_gone_by_the_label_its_row_had() {
    let mut rt = multiple(&["en", "ja"]);
    assert_eq!(trigger_value(&rt).as_deref(), Some("English, Japanese"));
    open(&mut rt);
    plain(&mut rt, Key::Escape);
    rt.update(|s, _| s.langs.retain(|l| l.code != "ja"));
    settle(&mut rt);
    assert_eq!(trigger_value(&rt).as_deref(), Some("English, Japanese"));
}

#[test]
fn a_value_the_select_never_saw_shows_its_key() {
    let mut rt = multiple(&["en", "ko"]);
    settle(&mut rt);
    assert_eq!(trigger_value(&rt).as_deref(), Some("English, ko"));
}

#[test]
fn max_labels_counts_the_labels_past_it() {
    let mut rt = multiple(&["ja", "en", "de"]);
    rt.update(|s, _| s.max_labels = Some(1));
    settle(&mut rt);
    assert_eq!(trigger_value(&rt).as_deref(), Some("Japanese and 2 more"));
}

#[test]
fn a_select_all_control_toggles_every_option_and_tells_the_app() {
    let mut rt = multiple(&["de"]);
    dispatch(&mut rt, Input::ToggleAll);
    assert_eq!(rt.state.log, ["de, en, fr, ja, pt, es"]);
    let coverage = rt.state.spoken.coverage(&rt.state.langs);
    assert_eq!(coverage, Some(Coverage::All));
    assert_eq!(
        trigger_value(&rt).as_deref(),
        Some("German, English, French, Japanese, Portuguese, Spanish")
    );
    dispatch(&mut rt, Input::ToggleAll);
    assert_eq!(rt.state.log[1], "");
    assert_eq!(trigger_value(&rt), None, "no values: no value to read");
}

#[test]
fn the_apps_own_values_reach_no_callback() {
    let mut rt = multiple(&[]);
    dispatch(&mut rt, Input::SetValues(vec!["pt", "en"]));
    assert_eq!(trigger_value(&rt).as_deref(), Some("Portuguese, English"));
    assert!(rt.state.log.is_empty());
}

#[test]
fn typing_on_the_closed_trigger_reaches_nothing() {
    let mut rt = multiple(&["en"]);
    rt.update(|_, tx| tx.focus("spoken", true));
    rt.frame(FRAME);
    typed(&mut rt, "f");
    settle(&mut rt);
    assert_eq!(trigger_value(&rt).as_deref(), Some("English"));
    assert!(rt.state.log.is_empty());
    assert!(states(&node(&rt, "spoken")).contains(&"collapsed"));
}

#[test]
fn a_press_toggles_and_keeps_focus_on_the_pressed_option() {
    let mut rt = multiple(&["en"]);
    open(&mut rt);
    click(&mut rt, "spoken/row/ja");
    settle(&mut rt);
    assert_eq!(focused(&rt), "spoken/row/ja");
    click(&mut rt, "spoken/row/en");
    settle(&mut rt);
    assert_eq!(focused(&rt), "spoken/row/en");
    assert_eq!(rt.state.log, ["en, ja", "ja"]);
    assert!(states(&node(&rt, "spoken-popup")).contains(&"multiselectable"));
}

#[test]
fn assistive_technologys_click_toggles_and_moves_focus_to_the_option() {
    let mut rt = multiple(&["en"]);
    open(&mut rt);
    assert!(rt.accessibility_action("spoken/row/ja", Action::Click, None));
    settle(&mut rt);
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "spoken/row/ja");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.log, ["en, ja", "en"], "Enter toggles Japanese");
}

#[test]
fn assistive_technologys_click_on_the_first_option_once_the_options_load_moves_focus_onto_it() {
    let mut rt = multiple(&[]);
    rt.update(|s, _| s.langs.clear());
    open(&mut rt);
    assert_eq!(focused(&rt), "spoken-popup(ring)");
    rt.update(|s, _| s.langs = langs(&LANGS));
    settle(&mut rt);
    assert!(rt.accessibility_action("spoken/row/en", Action::Click, None));
    settle(&mut rt);
    assert_eq!(rt.state.log, ["en"]);
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "spoken/row/en");
    let tree = rt.accessibility_tree();
    let reader_focus = (tree.nodes.iter())
        .find(|(id, _)| *id == tree.focus)
        .map(|(_, node)| (node.role(), node.author_id()));
    assert_eq!(
        reader_focus,
        Some((Role::ListBoxOption, Some("spoken/row/en")))
    );
}

#[test]
fn assistive_technologys_click_scrolls_its_option_into_view() {
    let mut rt = multiple(&[]);
    rt.update(|s, _| s.list_height = Some(64.0));
    open(&mut rt);
    let list = rect(&rt, "spoken-popup");
    let in_view = |row: [f32; 4]| row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3];
    assert!(!in_view(rect(&rt, "spoken/row/es")));
    assert!(rt.accessibility_action("spoken/row/es", Action::Click, None));
    settle(&mut rt);
    assert_eq!(rt.state.log, ["es"]);
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "spoken/row/es");
    let row = rect(&rt, "spoken/row/es");
    assert!(in_view(row), "{row:?} out of {list:?}");
}

#[test]
fn space_continues_a_query_typed_before_a_click_on_another_option() {
    let mut rt = multiple(&[]);
    rt.update(|s, _| {
        s.langs = langs(&[
            ("en", "English"),
            ("tkl", "Tokelauan"),
            ("tpi", "Tok Pisin"),
            ("es", "Spanish"),
        ])
    });
    open(&mut rt);
    for letter in ["t", "o", "k"] {
        typed(&mut rt, letter);
    }
    assert_eq!(focused(&rt), "spoken/row/tkl(ring)");
    assert!(rt.accessibility_action("spoken/row/es", Action::Click, None));
    settle(&mut rt);
    space(&mut rt);
    assert_eq!(
        focused(&rt),
        "spoken/row/tpi(ring)",
        "\"tok \" matches Tok Pisin"
    );
    assert_eq!(rt.state.log, ["es"], "Space toggles nothing");
}
