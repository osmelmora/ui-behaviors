//! A free-text combobox, vercel's autocomplete, in an app: what the user types is the value, a
//! suggestion only fills it in, and Enter with nothing highlighted is the field's, which submits.

use crate::common;

use common::combobox::*;
use common::drive::*;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};
use ui_behaviors::combobox::{Config, Filter};

const PLAIN: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

const PLAIN_MODS: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

const ALT: Mods = Mods {
    alt: true,
    ..PLAIN_MODS
};

fn typing_into(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    focus(&mut rt, "fruit");
    rt
}

fn queued(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: PLAIN_MODS,
    });
}

fn ime(rt: &mut Runtime<App>, ev: Ime) {
    rt.ime(ev);
    rt.frame(FRAME);
}

#[test]
fn enter_with_nothing_highlighted_submits_the_words_once_spaces_and_all() {
    let mut rt = typing_into(free_text_app("", PLAIN));
    for c in "ripe berry ".chars() {
        typed(&mut rt, &c.to_string());
    }
    assert!(is_open(&rt, "fruit"));
    assert_eq!(highlighted(&rt, "fruit"), None);
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("custom:ripe berry ")
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submitted, ["custom:ripe berry "]);
    assert_eq!(shown(&rt, "fruit"), "ripe berry ");
    assert!(!is_open(&rt, "fruit"));
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.submitted,
        ["custom:ripe berry ", "custom:ripe berry "],
        "Enter on the closed field submits too"
    );
}

#[test]
fn on_change_hears_an_edit_up_to_a_frame_after_its_key() {
    let mut rt = typing_into(free_text_app("", PLAIN));
    queued(&mut rt, Key::Text("b".into()));
    rt.frame(FRAME);
    assert_eq!(shown(&rt, "fruit"), "b", "the field shows the key at once");
    assert!(rt.state.log.is_empty(), "not yet in the key's frame");
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["custom:b"], "heard in the next frame's poll");
}

#[test]
fn typing_and_enter_in_one_frame_submit_all_that_was_typed() {
    let mut rt = typing_into(free_text_app("", PLAIN));
    for c in "ripe berry ".chars() {
        queued(&mut rt, Key::Text(c.to_string()));
    }
    queued(&mut rt, Key::Enter);
    rt.frame(FRAME);
    settle(&mut rt);
    assert_eq!(rt.state.submitted, ["custom:ripe berry "]);
    let each_key: Vec<String> = (1..="ripe berry ".len())
        .map(|end| format!("custom:{}", &"ripe berry "[..end]))
        .collect();
    assert_eq!(
        rt.state.log, each_key,
        "each key is an edit of its own, heard before the next key"
    );
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn a_composition_is_one_change() {
    let mut rt = typing_into(free_text_app("", PLAIN));
    ime(&mut rt, Ime::Preedit("か".into(), None, Vec::new()));
    ime(&mut rt, Ime::Preedit("かな".into(), None, Vec::new()));
    settle(&mut rt);
    assert!(rt.state.log.is_empty(), "a preedit is no text yet");
    ime(&mut rt, Ime::Commit("かな".into()));
    settle(&mut rt);
    assert_eq!(rt.state.log, ["custom:かな"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submitted, ["custom:かな"]);
}

#[test]
fn text_that_spells_an_options_label_stays_text() {
    for words in ["banana", "Banana"] {
        let mut rt = typing_into(free_text_app("", PLAIN));
        typed(&mut rt, words);
        plain(&mut rt, Key::Enter);
        let text = format!("custom:{words}");
        assert_eq!(rt.state.submitted, [text.as_str()], "{words}");
        assert_eq!(rt.state.log, [text.as_str()], "{words}");
        key(&mut rt, Key::Down, ALT);
        assert_eq!(
            options(&rt, "fruit"),
            ["Banana"],
            "{words}: what the text matches"
        );
        assert!(
            selected(&rt, "fruit").is_empty(),
            "{words}: no option was chosen"
        );
    }
}

#[test]
fn a_choice_fills_in_the_option_and_submits_nothing() {
    let mut rt = typing_into(free_text_app("", PLAIN));
    typed(&mut rt, "b");
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("option:Banana")
    );
    assert_eq!(shown(&rt, "fruit"), "Banana");
    assert!(!is_open(&rt, "fruit"));
    key(&mut rt, Key::Down, ALT);
    assert_eq!(options(&rt, "fruit"), ["Banana"], "what the text matches");
    assert_eq!(selected(&rt, "fruit"), ["Banana"]);

    plain(&mut rt, Key::Escape);
    plain(&mut rt, Key::Command('a'));
    typed(&mut rt, "bl");
    click(&mut rt, "fruit/row/Blueberry");
    settle(&mut rt);
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("option:Blueberry")
    );
    assert_eq!(shown(&rt, "fruit"), "Blueberry");
    assert_eq!(focused(&rt), "fruit", "a press keeps focus in the field");
    assert!(rt.state.submitted.is_empty());
    assert_eq!(rt.state.submits, 0);
}

#[test]
fn an_app_submits_a_choice_from_on_change_as_vercels_submit_on_select() {
    let mut app = free_text_app("", PLAIN);
    app.submits_on_choice = true;
    let mut rt = typing_into(app);
    typed(&mut rt, "b");
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submits, 1, "on_change heard option:Banana");
    assert!(
        rt.state.submitted.is_empty(),
        "the field's on_submit never ran"
    );
}

#[test]
fn a_value_set_from_on_change_replaces_what_was_typed() {
    let mut app = free_text_app("", PLAIN);
    app.expands = Some(("nyc", "New York"));
    let mut rt = typing_into(app);
    for c in "nyc".chars() {
        typed(&mut rt, &c.to_string());
    }
    settle(&mut rt);
    assert_eq!(rt.state.log, ["custom:n", "custom:ny", "custom:nyc"]);
    assert_eq!(shown(&rt, "fruit"), "New York");
    assert_eq!(rt.state.fruit.filter_query(), "New York");
    assert!(is_open(&rt, "fruit"), "the edit still opens the list");
    typed(&mut rt, "!");
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("custom:New York!")
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submitted, ["custom:New York!"]);
}

#[test]
fn on_change_hears_the_users_edit_when_on_query_change_sets_another_value() {
    let mut app = free_text_app("", PLAIN);
    app.query_change_sets = Some(("ban", "replacement "));
    let mut rt = typing_into(app);
    typed(&mut rt, "ban");
    settle(&mut rt);
    assert_eq!(shown(&rt, "fruit"), "replacement ", "the app's value shows");
    assert_eq!(
        rt.state.log,
        ["custom:ban"],
        "and on_change heard the user's"
    );
}
