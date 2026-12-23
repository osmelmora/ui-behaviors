use crate::common;

use common::combobox::*;
use common::drive::*;
use rune::rune_json::Value as Json;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};
use ui_behaviors::combobox::{Config, Filter, Value};

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};
const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

struct Listener {
    node: Json,
    heard: Vec<String>,
}

impl Listener {
    fn new(rt: &Runtime<App>) -> Self {
        Listener {
            node: announcer(rt),
            heard: Vec::new(),
        }
    }

    fn frame(&mut self, rt: &mut Runtime<App>) {
        rt.frame(FRAME);
        let node = announcer(rt);
        if node["name"] != self.node["name"] {
            assert!(
                states(&node).contains(&"live-polite"),
                "every announcement is polite: {node}"
            );
            let words = node["name"].as_str().unwrap_or_default();
            self.heard.push(without_repeat_marker(words).to_owned());
        }
        self.node = node;
    }

    fn frames(&mut self, rt: &mut Runtime<App>, n: usize) {
        for _ in 0..n {
            self.frame(rt);
        }
    }

    fn key(&mut self, rt: &mut Runtime<App>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        self.frames(rt, 3);
    }

    fn plain(&mut self, rt: &mut Runtime<App>, key: Key) {
        self.key(rt, key, Mods::default());
    }

    fn type_text(&mut self, rt: &mut Runtime<App>, text: &str) {
        for c in text.chars() {
            self.plain(rt, Key::Text(c.to_string()));
        }
    }
}

fn announcer(rt: &Runtime<App>) -> Json {
    fn find(v: &Json) -> Option<&Json> {
        if v["role"] == "status" && v.get("key").is_none() {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    let tree = rt.accessibility_json();
    find(&tree).expect("the window's announcer").clone()
}

fn listening(config: Config, value: Value<&'static str>) -> (Runtime<App>, Listener) {
    let mut rt = runtime(app(config, value));
    focus(&mut rt, "fruit");
    let listener = Listener::new(&rt);
    (rt, listener)
}

#[test]
fn a_count_is_announced_when_the_filter_changes_it_and_only_then() {
    let (mut rt, mut ear) = listening(STRICT, Value::Empty);
    ear.type_text(&mut rt, "b");
    assert_eq!(ear.heard, ["2 results"]);
    ear.type_text(&mut rt, "l");
    assert_eq!(ear.heard, ["2 results", "1 result"]);
    ear.type_text(&mut rt, "ue");
    assert_eq!(
        ear.heard.len(),
        2,
        "the count did not change: {:?}",
        ear.heard
    );
    ear.frames(&mut rt, 10);
    assert_eq!(ear.heard.len(), 2, "polls say nothing");
    ear.type_text(&mut rt, "z");
    assert_eq!(ear.heard.last().map(String::as_str), Some("No results"));
    ear.type_text(&mut rt, "z");
    assert_eq!(ear.heard.len(), 3, "still nothing: said once");
    ear.plain(&mut rt, Key::Backspace);
    ear.plain(&mut rt, Key::Backspace);
    assert_eq!(ear.heard.last().map(String::as_str), Some("1 result"));
    assert_eq!(ear.heard.len(), 4);
}

#[test]
fn moving_hovering_and_closing_announce_nothing() {
    let (mut rt, mut ear) = listening(STRICT, Value::Empty);
    ear.key(&mut rt, Key::Down, ALT);
    ear.plain(&mut rt, Key::Down);
    ear.plain(&mut rt, Key::Down);
    ear.plain(&mut rt, Key::PageDown);
    let (x, y) = center(&rt, "fruit/row/Banana");
    rt.pointer_move(x, y);
    ear.frames(&mut rt, 3);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
    ear.plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["option:Banana"]);
    ear.key(&mut rt, Key::Down, ALT);
    ear.plain(&mut rt, Key::Escape);
    assert_eq!(ear.heard, [] as [&str; 0], "nothing was typed");
}

#[test]
fn a_clear_on_an_open_unfiltered_list_announces_nothing() {
    let (mut rt, mut ear) = listening(STRICT, Value::Option("Apple"));
    ear.key(&mut rt, Key::Down, ALT);
    assert_eq!(options(&rt, "fruit").len(), 5);
    click(&mut rt, "fruit/clear");
    ear.frames(&mut rt, 3);
    assert_eq!(rt.state.log, ["empty"]);
    assert_eq!(options(&rt, "fruit").len(), 5);
    assert_eq!(ear.heard, [] as [&str; 0], "the count did not change");
}

#[test]
fn a_value_the_app_sets_on_an_open_unfiltered_list_announces_nothing() {
    let (mut rt, mut ear) = listening(STRICT, Value::Option("Apple"));
    ear.key(&mut rt, Key::Down, ALT);
    rt.update(|s, tx| fruit().set_value(s, Value::Option("Cherry"), tx).unwrap());
    ear.frames(&mut rt, 3);
    assert_eq!(selected(&rt, "fruit"), ["Cherry"]);
    assert_eq!(ear.heard, [] as [&str; 0], "the count did not change");
}

#[test]
fn each_open_announces_its_first_count_again() {
    let (mut rt, mut ear) = listening(STRICT, Value::Empty);
    ear.type_text(&mut rt, "b");
    ear.plain(&mut rt, Key::Escape);
    ear.type_text(&mut rt, "b");
    assert_eq!(ear.heard, ["2 results", "2 results"]);
}

#[test]
fn text_that_changes_without_opening_the_list_announces_nothing() {
    let (mut rt, mut ear) = listening(STRICT, Value::Option("Apple"));
    rt.ime(Ime::Preedit("さ".into(), None, Vec::new()));
    ear.frame(&mut rt);
    rt.update(|_, tx| tx.focus("after", true));
    ear.frames(&mut rt, 5);
    assert_eq!(shown(&rt, "fruit"), "Apple");
    assert_eq!(ear.heard, [] as [&str; 0]);

    let (mut rt, mut ear) = listening(STRICT, Value::Option("Apple"));
    rt.key(KeyEvent {
        key: Key::Text("x".into()),
        mods: Mods::default(),
    });
    rt.window_focus(false);
    ear.frames(&mut rt, 5);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(ear.heard, [] as [&str; 0]);

    let (mut rt, mut ear) = listening(STRICT, Value::Option("Apple"));
    click(&mut rt, "fruit/clear");
    ear.frames(&mut rt, 3);
    rt.update(|s, tx| fruit().set_value(s, Value::Option("Cherry"), tx).unwrap());
    ear.frames(&mut rt, 3);
    assert_eq!(
        ear.heard,
        [] as [&str; 0],
        "a clear and a set value on a closed list"
    );
}

#[test]
fn an_apps_own_filter_is_announced_by_the_rows_it_leaves() {
    let config = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let mut app = app(config, Value::Empty);
    app.app_filters_by_prefix = true;
    let mut rt = runtime(app);
    focus(&mut rt, "fruit");
    let mut ear = Listener::new(&rt);
    ear.type_text(&mut rt, "b");
    assert_eq!(
        ear.heard,
        ["2 results"],
        "counted after the app filtered, said once"
    );
    ear.plain(&mut rt, Key::Backspace);
    assert_eq!(
        ear.heard,
        ["2 results"],
        "an empty field says no count, as vercel's"
    );
    ear.type_text(&mut rt, "c");
    assert_eq!(ear.heard.last().map(String::as_str), Some("1 result"));
    ear.plain(&mut rt, Key::Command('a'));
    ear.type_text(&mut rt, "ch");
    assert_eq!(
        ear.heard,
        ["2 results", "1 result"],
        "the app's filter left the same count"
    );
    assert_eq!(rt.state.queries, ["b", "", "c", "ch"]);
}

#[test]
fn rows_the_app_changes_under_an_open_list_are_announced_without_a_keystroke() {
    let config = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let (mut rt, mut ear) = listening(config, Value::Empty);
    ear.type_text(&mut rt, "b");
    assert_eq!(ear.heard, ["5 results"], "the app has not filtered yet");
    rt.update(|s, _| s.fruits.truncate(2));
    ear.frames(&mut rt, 3);
    assert_eq!(ear.heard, ["5 results", "2 results"]);
    rt.update(|s, _| {
        s.fruits = fruits();
        s.fruits.truncate(2);
    });
    ear.frames(&mut rt, 3);
    assert_eq!(ear.heard.len(), 2, "other rows, the same count");
}

#[test]
fn the_field_is_the_combobox_and_it_and_its_list_are_named_by_the_visible_label() {
    let mut rt = runtime(app(STRICT, Value::Option("Banana")));
    focus(&mut rt, "fruit");
    let field = node(&rt, "fruit");
    assert!(!has(&rt, "fruit/box"), "the box around it is presentation");
    assert_eq!(field["role"], "editable-combo-box");
    assert_eq!(field["name"], "Fruit");
    assert_eq!(field["value"], "Banana");
    assert!(states(&field).contains(&"collapsed"));
    assert_eq!(field["autoComplete"], "list", "typing filters the list");
    assert!(field.get("activeDescendant").is_none());
    assert!(has(&rt, "fruit/label"), "the visible label is in the tree");
    assert!(
        !has(&rt, "fruit/trigger"),
        "the trigger is not: the combobox expands itself"
    );
    let clear = node(&rt, "fruit/clear");
    assert_eq!(
        (&clear["role"], &clear["name"]),
        (&"button".into(), &"Clear".into())
    );
    let actions = field["actions"].to_string();
    assert!(actions.contains("expand"), "{actions}");

    key(&mut rt, Key::Down, ALT);
    let (field, list) = (node(&rt, "fruit"), node(&rt, "fruit-popup"));
    assert!(states(&field).contains(&"expanded"));
    assert!(
        field.get("activeDescendant").is_none(),
        "nothing is highlighted yet"
    );
    assert_eq!(list["role"], "list-box");
    assert_eq!(list["name"], "Fruit");
    assert!(field["actions"].to_string().contains("collapse"));
    assert!(
        !states(&node(&rt, "fruit-popup")).contains(&"modal"),
        "the list is no modal: the page stays in the tree"
    );
    assert!(has(&rt, "before") && has(&rt, "after"));
}

#[test]
fn a_field_that_completes_inline_says_so() {
    let inline = Config {
        inline: true,
        ..STRICT
    };
    let rt = runtime(app(inline, Value::Empty));
    assert_eq!(node(&rt, "fruit")["autoComplete"], "both");
}

#[test]
fn options_carry_their_place_and_only_the_values_option_reads_selected() {
    let mut rt = runtime(app(STRICT, Value::Option("Banana")));
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    assert_eq!(
        options(&rt, "fruit"),
        ["Apple", "Apricot", "Banana", "Blueberry", "Cherry"]
    );
    assert_eq!(node(&rt, "fruit")["activeDescendant"], "fruit/row/Apple");
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Apple"));
    assert_eq!(
        selected(&rt, "fruit"),
        ["Banana"],
        "the highlight selects nothing"
    );
    for (place, name) in ["Apple", "Apricot", "Banana", "Blueberry", "Cherry"]
        .into_iter()
        .enumerate()
    {
        let option = node(&rt, &format!("fruit/row/{name}"));
        assert_eq!(option["role"], "list-box-option", "{name}");
        assert_eq!(option["position"], place + 1, "{name}");
        assert_eq!(
            states(&option).contains(&"disabled"),
            name == "Apricot",
            "{name}"
        );
        assert_eq!(
            states(&option).contains(&"selected"),
            name == "Banana",
            "{name}"
        );
        assert_eq!(
            states(&option).contains(&"unselected"),
            name != "Banana",
            "{name}: every other option says it is not selected"
        );
        assert!(
            !states(&option).contains(&"focused"),
            "{name}: focus is the field's"
        );
    }
    assert_eq!(node(&rt, "fruit-popup")["setSize"], 5);
    assert!(states(&node(&rt, "fruit")).contains(&"focused"));

    plain(&mut rt, Key::Command('a'));
    typed(&mut rt, "b");
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    let blueberry = node(&rt, "fruit/row/Blueberry");
    assert_eq!(blueberry["position"], 2, "places are the filtered list's");
    assert_eq!(node(&rt, "fruit-popup")["setSize"], 2);
    assert_eq!(selected(&rt, "fruit"), ["Banana"]);
}
