use crate::common;

use common::combobox::*;
use common::drive::*;
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::{Ime, Key, KeyEvent, Mods, Runtime};
use rune_ui_behaviors::ComboboxState;
use ui_behaviors::combobox::{Action, Combobox as Machine, Config, Filter, InvalidValue, Value};
use ui_behaviors::overlay::{PopupId, Within};
use ui_behaviors::popup::CloseReason;

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};
const CUSTOM: Config = Config {
    allow_custom_value: true,
    ..STRICT
};
const INLINE: Config = Config {
    inline: true,
    ..STRICT
};
const INLINE_CUSTOM: Config = Config {
    inline: true,
    ..CUSTOM
};
const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

fn focused_in(config: Config, value: Value<&'static str>) -> Runtime<App> {
    let mut rt = runtime(app(config, value));
    focus(&mut rt, "fruit");
    rt
}

fn queue(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
}

fn queue_text(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        queue(rt, Key::Text(c.to_string()));
    }
}

fn type_text(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        queue(rt, Key::Text(c.to_string()));
        rt.frame(FRAME);
        rt.frame(FRAME);
    }
}

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(FRAME);
    }
}

fn ime(rt: &mut Runtime<App>, ev: Ime) {
    rt.ime(ev);
    rt.frame(FRAME);
}

fn preedit(text: &str) -> Ime {
    Ime::Preedit(text.into(), None, Vec::new())
}

fn open_dialog(rt: &mut Runtime<App>) {
    click(rt, "settings");
    assert!(has(rt, "settings-popup"));
    focus(rt, "fruit");
}

#[test]
fn typed_text_shows_its_filtered_list_and_its_count_by_the_next_frame() {
    let mut rt = focused_in(STRICT, Value::Empty);
    queue(&mut rt, Key::Text("b".into()));
    rt.frame(FRAME);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "the keystroke's frame shows the text"
    );
    assert!(!is_open(&rt, "fruit"));
    assert!(rt.wake_deadline().is_some(), "and asks for the next frame");
    rt.frame(FRAME);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(highlighted(&rt, "fruit"), None);
    assert_eq!(announced(&rt), "2 results");
    assert!(states(&node(&rt, "fruit")).contains(&"expanded"));
    assert_eq!(focused(&rt), "fruit(ring)");
    frames(&mut rt, 3);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
}

#[test]
fn a_key_or_a_press_that_follows_typing_acts_on_the_text_already_typed() {
    let mut rt = focused_in(STRICT, Value::Empty);
    queue_text(&mut rt, "b");
    queue(&mut rt, Key::Down);
    rt.frame(FRAME);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));

    let mut rt = focused_in(STRICT, Value::Empty);
    queue_text(&mut rt, "cherry");
    queue(&mut rt, Key::Enter);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.log,
        ["option:Cherry"],
        "typed and committed within one frame"
    );
    assert_eq!(shown(&rt, "fruit"), "Cherry");
    assert_eq!(rt.state.submits, 0, "the Enter was the open list's");
    frames(&mut rt, 3);
    assert!(
        !is_open(&rt, "fruit"),
        "the spent edit opens nothing afterwards"
    );

    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    queue_text(&mut rt, "y");
    let (x, y) = center(&rt, "fruit/clear");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(
        shown(&rt, "fruit"),
        "",
        "the clear came after the last character"
    );
    assert_eq!(rt.state.log, ["empty"]);
    frames(&mut rt, 3);
    assert_eq!(shown(&rt, "fruit"), "");
}

fn a_keystroke_and_an_escape_in_one_frame(place: Place) -> Runtime<App> {
    let mut app = app(STRICT, Value::Option("Apple"));
    app.place = place;
    let mut rt = runtime(app);
    match place {
        Place::Page => focus(&mut rt, "fruit"),
        Place::Dialog => open_dialog(&mut rt),
    }
    queue_text(&mut rt, "x");
    queue(&mut rt, Key::Escape);
    rt.frame(FRAME);
    settle(&mut rt);
    rt
}

#[test]
fn an_escape_in_the_frame_of_a_keystroke_closes_the_list_and_the_page_field_keeps_focus() {
    let rt = a_keystroke_and_an_escape_in_one_frame(Place::Page);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Apple", "the text is put back");
    assert_eq!(focused(&rt), "fruit(ring)", "the Escape was the list's");
    assert!(rt.state.log.is_empty());
}

#[test]
fn an_escape_in_the_frame_of_a_keystroke_closes_the_list_and_not_the_dialog_around_it() {
    let rt = a_keystroke_and_an_escape_in_one_frame(Place::Dialog);
    assert!(has(&rt, "settings-popup"), "the Escape was the list's");
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Apple", "the text is put back");
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(rt.state.log.is_empty());
}

#[test]
fn a_trigger_press_in_the_frame_of_a_keystroke_acts_on_the_list_that_keystroke_opened() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    let (x, y) = center(&rt, "fruit/trigger");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    queue_text(&mut rt, "x");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    settle(&mut rt);
    assert!(
        !is_open(&rt, "fruit"),
        "the press closed the list the character opened"
    );
    assert_eq!(shown(&rt, "fruit"), "Apple", "and the text is put back");
    assert_eq!(focused(&rt), "fruit");
}

#[test]
fn the_arrows_open_the_list_and_focus_alone_never_does() {
    let mut rt = focused_in(STRICT, Value::Empty);
    frames(&mut rt, 3);
    assert!(!is_open(&rt, "fruit"), "focus alone");
    assert!(states(&node(&rt, "fruit")).contains(&"collapsed"));

    plain(&mut rt, Key::Down);
    assert_eq!(options(&rt, "fruit").len(), 5);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Apple"));
    key(&mut rt, Key::Up, ALT);
    assert!(!is_open(&rt, "fruit"), "Alt+Up closes");

    plain(&mut rt, Key::Up);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Cherry"));
    plain(&mut rt, Key::Escape);

    key(&mut rt, Key::Down, ALT);
    assert!(is_open(&rt, "fruit"));
    assert_eq!(
        highlighted(&rt, "fruit"),
        None,
        "Alt+Down highlights nothing"
    );
    assert_eq!(focused(&rt), "fruit(ring)", "focus never leaves the field");
}

#[test]
fn the_arrows_wrap_pages_stop_and_caret_keys_stay_the_fields() {
    let mut rt = focused_in(STRICT, Value::Empty);
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Apple"),
        "Down wraps"
    );
    plain(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Banana"),
        "the disabled option is skipped"
    );
    plain(&mut rt, Key::PageDown);
    plain(&mut rt, Key::PageDown);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Cherry"),
        "PageDown stops"
    );
    plain(&mut rt, Key::PageUp);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Apple"),
        "PageUp stops"
    );

    type_text(&mut rt, "an");
    plain(&mut rt, Key::Home);
    type_text(&mut rt, "b");
    assert_eq!(
        shown(&rt, "fruit"),
        "ban",
        "Home moved the caret, not the highlight"
    );
    plain(&mut rt, Key::End);
    space(&mut rt);
    assert_eq!(
        shown(&rt, "fruit"),
        "ban ",
        "End and Space are the field's too"
    );
    assert!(is_open(&rt, "fruit"));
}

#[test]
fn enter_commits_the_highlighted_option_and_is_the_fields_while_closed() {
    let mut rt = focused_in(STRICT, Value::Empty);
    type_text(&mut rt, "b");
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "fruit"), "Blueberry");
    assert!(caret_at_end(&rt, "fruit"));
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(rt.state.log, ["option:Blueberry"]);
    assert_eq!(rt.state.submits, 0, "Enter on an open list is consumed");
    assert_eq!(focused(&rt), "fruit(ring)");
    frames(&mut rt, 3);
    assert!(!is_open(&rt, "fruit"), "the library's own write is no edit");

    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submits, 1, "Enter on a closed list is the field's");
    assert_eq!(rt.state.log.len(), 1);

    key(&mut rt, Key::Down, ALT);
    assert_eq!(
        options(&rt, "fruit").len(),
        5,
        "a reopened list shows every option"
    );
    assert_eq!(selected(&rt, "fruit"), ["Blueberry"]);

    type_text(&mut rt, "zz");
    plain(&mut rt, Key::Enter);
    assert!(is_open(&rt, "fruit"), "nothing to commit");
    assert_eq!(rt.state.submits, 1, "and the Enter is still consumed");
}

#[test]
fn the_pointer_highlights_and_commits_without_taking_focus() {
    let mut rt = focused_in(STRICT, Value::Empty);
    type_text(&mut rt, "a");
    assert_eq!(options(&rt, "fruit"), ["Apple", "Apricot", "Banana"]);
    hover(&mut rt, "fruit/row/Banana");
    rt.frame(FRAME);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
    assert_eq!(
        selected(&rt, "fruit"),
        [] as [&str; 0],
        "a highlight selects nothing"
    );
    assert_eq!(announced(&rt), "3 results", "and announces nothing");
    assert!(focused(&rt).starts_with("fruit"));

    click(&mut rt, "fruit/row/Apricot");
    assert!(is_open(&rt, "fruit"), "a disabled option takes no press");
    assert!(rt.state.log.is_empty());
    assert_eq!(
        focused(&rt),
        "fruit",
        "and the press reaches nothing under the list"
    );

    let (x, y) = center(&rt, "fruit/row/Banana");
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert!(is_open(&rt, "fruit"), "nothing commits on the way down");
    assert_eq!(focused(&rt), "fruit");
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(shown(&rt, "fruit"), "Banana");
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(rt.state.log, ["option:Banana"]);
    assert_eq!(
        focused(&rt),
        "fruit",
        "the field keeps focus, without its ring"
    );
    frames(&mut rt, 3);
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn escape_closes_the_list_first_and_blurs_a_page_level_field_only_once_it_is_closed() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    assert!(is_open(&rt, "fruit"));
    plain(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Apple", "the text is put back");
    assert_eq!(focused(&rt), "fruit(ring)", "the Escape was consumed");
    assert!(rt.state.log.is_empty());

    plain(&mut rt, Key::Escape);
    assert_eq!(
        focused(&rt),
        "",
        "on the page, Rune blurs a field on Escape"
    );
}

#[test]
fn every_way_out_puts_the_text_back_or_keeps_it_as_the_value() {
    type Leave = fn(&mut Runtime<App>);
    let ways: [(&str, Leave, &str); 8] = [
        ("Escape", |rt| plain(rt, Key::Escape), "fruit(ring)"),
        ("Alt+Up", |rt| key(rt, Key::Up, ALT), "fruit(ring)"),
        ("Tab", |rt| plain(rt, Key::Tab), "after(ring)"),
        ("Shift+Tab", |rt| key(rt, Key::Tab, SHIFT), "before(ring)"),
        (
            "a press on another control",
            |rt| click(rt, "after"),
            "after",
        ),
        (
            "a press on nothing focusable",
            |rt| click(rt, "outside"),
            "",
        ),
        (
            "focus moved by the app",
            |rt| focus(rt, "before"),
            "before(ring)",
        ),
        (
            "window blur",
            |rt| {
                rt.window_focus(false);
                settle(rt);
            },
            "fruit(ring)",
        ),
    ];
    for (config, text, log) in [
        (STRICT, "Apple", vec![]),
        (CUSTOM, "Applex", vec!["custom:Applex".to_owned()]),
    ] {
        for (name, leave, lands) in ways {
            let mut rt = focused_in(config, Value::Option("Apple"));
            type_text(&mut rt, "x");
            assert!(is_open(&rt, "fruit"), "{name}");
            leave(&mut rt);
            settle(&mut rt);
            assert!(!is_open(&rt, "fruit"), "{name}");
            assert_eq!(shown(&rt, "fruit"), text, "{name}");
            assert_eq!(rt.state.log, log, "{name}: told once");
            assert_eq!(focused(&rt), lands, "{name}");
            frames(&mut rt, 4);
            assert!(!is_open(&rt, "fruit"), "{name}: nothing reopens");
            assert_eq!(rt.state.log, log, "{name}");
        }
    }
}

#[test]
fn in_a_resting_window_focus_leaving_the_field_closes_the_list() {
    type Leave = fn(&mut Runtime<App>);
    let ways: [(&str, Leave, &str); 3] = [
        (
            "Tab",
            |rt| resting_key(rt, Key::Tab, rune::Mods::default()),
            "after(ring)",
        ),
        (
            "Shift+Tab",
            |rt| resting_key(rt, Key::Tab, SHIFT),
            "before(ring)",
        ),
        (
            "a press on another control",
            |rt| {
                let (x, y) = center(rt, "after");
                resting(rt, |rt| {
                    rt.pointer_down(x, y);
                    rt.pointer_up(x, y);
                });
            },
            "after",
        ),
    ];
    for (name, leave, lands) in ways {
        let mut rt = focused_in(STRICT, Value::Option("Apple"));
        type_text(&mut rt, "x");
        assert!(is_open(&rt, "fruit"), "{name}");
        leave(&mut rt);
        assert!(!is_open(&rt, "fruit"), "{name}");
        assert_eq!(shown(&rt, "fruit"), "Apple", "{name}");
        assert_eq!(focused(&rt), lands, "{name}");
    }
}

#[test]
fn a_press_outside_reaches_what_it_lands_on() {
    let mut rt = focused_in(STRICT, Value::Empty);
    type_text(&mut rt, "b");
    click(&mut rt, "outside");
    assert_eq!(rt.state.outside, 1);
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn a_window_that_regains_focus_reopens_nothing() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    rt.window_focus(false);
    settle(&mut rt);
    assert_eq!(shown(&rt, "fruit"), "Apple");
    rt.window_focus(true);
    frames(&mut rt, 4);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(focused(&rt), "fruit(ring)");
    type_text(&mut rt, "x");
    assert!(
        is_open(&rt, "fruit"),
        "typing in the active window opens it again"
    );
}

#[test]
fn emptied_text_clears_the_value_on_tab_and_escape_keeps_it() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    plain(&mut rt, Key::Command('a'));
    plain(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt, "fruit"), "");
    assert_eq!(
        options(&rt, "fruit").len(),
        5,
        "emptied text lists every option"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(shown(&rt, "fruit"), "Apple");
    assert!(rt.state.log.is_empty(), "Escape keeps the value");

    plain(&mut rt, Key::Command('a'));
    plain(&mut rt, Key::Backspace);
    plain(&mut rt, Key::Tab);
    assert_eq!(shown(&rt, "fruit"), "");
    assert_eq!(rt.state.log, ["empty"]);
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn the_clear_button_empties_text_and_value_and_keeps_focus_without_opening() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    click(&mut rt, "fruit/clear");
    assert_eq!(shown(&rt, "fruit"), "");
    assert_eq!(rt.state.log, ["empty"]);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(focused(&rt), "fruit");
    frames(&mut rt, 3);
    assert!(!is_open(&rt, "fruit"), "the clear is no edit");
    type_text(&mut rt, "b");
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    click(&mut rt, "fruit/clear");
    assert!(is_open(&rt, "fruit"), "an open list stays open");
    assert_eq!(options(&rt, "fruit").len(), 5);
    assert_eq!(rt.state.log, ["empty"], "nothing was left to clear");
}

#[test]
fn the_trigger_and_assistive_technology_toggle_the_list_and_the_padding_opens_it() {
    let mut rt = runtime(app(STRICT, Value::Empty));
    focus(&mut rt, "before");
    click(&mut rt, "fruit/trigger");
    assert_eq!(options(&rt, "fruit").len(), 5);
    assert_eq!(highlighted(&rt, "fruit"), None);
    assert_eq!(focused(&rt), "fruit", "opening puts focus in the field");
    frames(&mut rt, 3);
    assert!(is_open(&rt, "fruit"));
    click(&mut rt, "fruit/trigger");
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(focused(&rt), "fruit");

    press_at(&mut rt, "fruit/box", 2.0, 2.0);
    assert!(
        is_open(&rt, "fruit"),
        "a press on the combobox's own padding"
    );
    assert_eq!(focused(&rt), "fruit");
    press_at(&mut rt, "fruit/box", 2.0, 2.0);
    assert!(is_open(&rt, "fruit"), "a second press leaves it open");

    assert!(rt.accessibility_action("fruit", Ak::Collapse, None));
    settle(&mut rt);
    assert!(!is_open(&rt, "fruit"), "an assistive technology's collapse");
    assert!(rt.accessibility_action("fruit", Ak::Expand, None));
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"), "an assistive technology's expand");
    assert!(rt.accessibility_action("fruit", Ak::Collapse, None));
    settle(&mut rt);
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn a_press_on_the_padding_leaves_an_open_list_and_what_was_typed_alone() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    assert!(is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Applex");
    press_at(&mut rt, "fruit/box", 2.0, 2.0);
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"), "an open list stays open");
    assert_eq!(shown(&rt, "fruit"), "Applex", "and keeps what was typed");
    assert_eq!(focused(&rt), "fruit");
    assert!(rt.state.log.is_empty());

    assert!(rt.accessibility_action("fruit", Ak::Collapse, None));
    settle(&mut rt);
    assert!(
        !is_open(&rt, "fruit"),
        "an assistive collapse under the resting pointer still closes it"
    );
    assert_eq!(shown(&rt, "fruit"), "Apple");
}

#[test]
fn a_press_on_the_label_opens_the_list_and_leaves_an_open_one_alone() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    click(&mut rt, "fruit/label");
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"), "a closed list opens");
    assert_eq!(focused(&rt), "fruit");

    type_text(&mut rt, "x");
    assert_eq!(shown(&rt, "fruit"), "Applex");
    click(&mut rt, "fruit/label");
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"), "an open list stays open");
    assert_eq!(shown(&rt, "fruit"), "Applex", "and keeps what was typed");
    assert_eq!(focused(&rt), "fruit");
    assert!(rt.state.log.is_empty());
}

#[test]
fn a_press_on_the_fields_text_opens_the_list_and_the_editor_still_places_the_caret() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    assert!(caret_at_end(&rt, "fruit"));
    press_at(&mut rt, "fruit", 4.0, 8.0);
    frames(&mut rt, 3);
    assert!(
        is_open(&rt, "fruit"),
        "the observer saw the press the editor took"
    );
    assert_eq!(focused(&rt), "fruit");
    assert!(
        !caret_at_end(&rt, "fruit"),
        "the caret went where the press landed"
    );
    press_at(&mut rt, "fruit", 4.0, 8.0);
    frames(&mut rt, 3);
    assert!(
        is_open(&rt, "fruit"),
        "a press on the text leaves an open list open"
    );
}

#[test]
fn a_press_on_a_control_drawn_over_the_field_neither_opens_nor_keeps_the_list() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    rt.update(|s, _| s.covered = true);
    frames(&mut rt, 3);
    let (x, y) = center(&rt, "fruit");
    press_at_window(&mut rt, x, y);
    frames(&mut rt, 3);
    assert_eq!(node(&rt, "cover")["name"], "1", "the cover took the press");
    assert_eq!(focused(&rt), "fruit");
    assert!(
        !is_open(&rt, "fruit"),
        "it landed on the cover, not the text"
    );

    key(&mut rt, Key::Down, ALT);
    assert!(is_open(&rt, "fruit"));
    press_at_window(&mut rt, x, y);
    frames(&mut rt, 3);
    assert_eq!(node(&rt, "cover")["name"], "2");
    assert!(!is_open(&rt, "fruit"), "nor on the box");
    assert_eq!(focused(&rt), "fruit", "focus stays in the field");
}

fn press_at_window(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
}

#[test]
fn in_a_resting_window_a_press_on_the_text_opens_the_list() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    let r = rect(&rt, "fruit");
    let (x, y) = (r[0] + 4.0, r[1] + 8.0);
    resting(&mut rt, |rt| {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    });
    assert!(
        is_open(&rt, "fruit"),
        "the observer asked for the poll that opens it"
    );
}

#[test]
fn in_a_resting_window_a_press_that_moves_no_focus_closes_the_list() {
    let mut rt = focused_in(STRICT, Value::Empty);
    key(&mut rt, Key::Down, ALT);
    assert!(is_open(&rt, "fruit"));
    let (x, y) = center(&rt, "keeps-focus");
    resting(&mut rt, |rt| {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    });
    assert!(
        !is_open(&rt, "fruit"),
        "the observer asked for the poll that closes it"
    );
    assert_eq!(focused(&rt), "fruit", "focus stays in the field");
}

#[test]
fn the_combobox_adds_one_tab_stop_whether_open_or_closed() {
    for open in [false, true] {
        let mut rt = runtime(app(STRICT, Value::Empty));
        focus(&mut rt, "before");
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "fruit(ring)");
        if open {
            key(&mut rt, Key::Down, ALT);
            assert!(is_open(&rt, "fruit"));
        }
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "after(ring)", "open={open}");
        key(&mut rt, Key::Tab, SHIFT);
        assert_eq!(focused(&rt), "fruit(ring)", "open={open}");
        key(&mut rt, Key::Tab, SHIFT);
        assert_eq!(focused(&rt), "before(ring)", "open={open}");
    }
}

#[test]
fn keys_are_the_input_methods_while_it_composes() {
    let mut rt = focused_in(STRICT, Value::Empty);
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Apple"));
    ime(&mut rt, preedit("か"));
    plain(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Apple"),
        "an arrow moves nothing"
    );
    plain(&mut rt, Key::PageDown);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Apple"));
    plain(&mut rt, Key::Enter);
    assert!(is_open(&rt, "fruit"), "Enter commits nothing");
    assert!(rt.state.log.is_empty());
    plain(&mut rt, Key::Escape);
    assert!(is_open(&rt, "fruit"), "Escape is the composition's");
    assert_eq!(focused(&rt), "fruit(ring)");
}

#[test]
fn text_an_input_method_commits_filters_like_typed_text() {
    let mut rt = focused_in(STRICT, Value::Empty);
    ime(&mut rt, preedit("b"));
    frames(&mut rt, 2);
    assert!(!is_open(&rt, "fruit"), "a preedit is no text yet");
    ime(&mut rt, Ime::Commit("b".into()));
    rt.frame(FRAME);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
}

#[test]
fn a_composition_a_blur_commits_never_opens_the_list_or_announces() {
    type Leave = fn(&mut Runtime<App>);
    let ways: [(&str, Leave); 4] = [
        ("Tab", |rt| plain(rt, Key::Tab)),
        ("focus moved by the app", |rt| focus(rt, "before")),
        ("a press elsewhere", |rt| click(rt, "after")),
        ("window blur", |rt| {
            rt.finish_composition();
            rt.window_focus(false);
        }),
    ];
    for (config, text, log) in [
        (STRICT, "Apple", vec![]),
        (CUSTOM, "Appleさ", vec!["custom:Appleさ".to_owned()]),
    ] {
        for (name, leave) in ways {
            let mut rt = focused_in(config, Value::Option("Apple"));
            ime(&mut rt, preedit("さ"));
            leave(&mut rt);
            for _ in 0..5 {
                assert!(!is_open(&rt, "fruit"), "{name}: not for a single frame");
                assert_eq!(announced(&rt), "", "{name}");
                rt.frame(FRAME);
            }
            assert_eq!(shown(&rt, "fruit"), text, "{name}");
            assert_eq!(rt.state.log, log, "{name}");
        }
    }
}

#[test]
fn a_composition_committed_as_focus_leaves_an_open_list_is_part_of_what_settles() {
    for (config, text, log) in [
        (STRICT, "Apple", vec![]),
        (CUSTOM, "Applexさ", vec!["custom:Applexさ".to_owned()]),
    ] {
        let mut rt = focused_in(config, Value::Option("Apple"));
        type_text(&mut rt, "x");
        ime(&mut rt, preedit("さ"));
        assert!(is_open(&rt, "fruit"));
        click(&mut rt, "after");
        settle(&mut rt);
        assert!(!is_open(&rt, "fruit"));
        assert_eq!(shown(&rt, "fruit"), text);
        assert_eq!(rt.state.log, log);
    }
}

#[test]
fn an_edit_and_a_window_blur_in_one_frame_open_nothing() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    queue_text(&mut rt, "x");
    rt.window_focus(false);
    for _ in 0..5 {
        rt.frame(FRAME);
        assert!(!is_open(&rt, "fruit"));
    }
    assert_eq!(shown(&rt, "fruit"), "Apple", "the stray text is put back");
    assert_eq!(
        focused(&rt),
        "fruit(ring)",
        "though the field is still the focused element"
    );
}

#[test]
fn in_a_dialog_escape_closes_the_list_first_and_then_the_dialog() {
    let mut app = app(STRICT, Value::Option("Apple"));
    app.place = Place::Dialog;
    let mut rt = runtime(app);
    open_dialog(&mut rt);
    type_text(&mut rt, "x");
    assert!(is_open(&rt, "fruit"));
    plain(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "fruit"));
    assert!(has(&rt, "settings-popup"), "the dialog stays");
    assert_eq!(focused(&rt), "fruit(ring)");
    assert_eq!(shown(&rt, "fruit"), "Apple");

    plain(&mut rt, Key::Escape);
    assert!(
        !has(&rt, "settings-popup"),
        "the closed field's Escape is its level's"
    );
    assert_eq!(
        focused(&rt),
        "settings",
        "focus is back on the dialog's trigger"
    );
}

#[test]
fn in_a_dialog_the_comboboxes_own_parts_take_presses_without_taking_focus() {
    let mut app = app(STRICT, Value::Option("Apple"));
    app.place = Place::Dialog;
    let mut rt = runtime(app);
    open_dialog(&mut rt);
    let slow_press = |rt: &mut Runtime<App>, key: &str, dx: f32, dy: f32| {
        let r = rect(rt, key);
        let (x, y) = (r[0] + dx, r[1] + dy);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.pointer_down(x, y);
        frames(rt, 3);
        assert_eq!(focused(rt), "fruit", "{key}: focus stays through the press");
        rt.pointer_up(x, y);
        frames(rt, 3);
    };
    slow_press(&mut rt, "fruit/trigger", 4.0, 4.0);
    assert!(is_open(&rt, "fruit"));
    slow_press(&mut rt, "fruit/trigger", 4.0, 4.0);
    assert!(!is_open(&rt, "fruit"), "the trigger closes what it opened");
    slow_press(&mut rt, "fruit/box", 2.0, 2.0);
    assert!(is_open(&rt, "fruit"), "the padding opens");
    slow_press(&mut rt, "fruit/box", 2.0, 2.0);
    assert!(is_open(&rt, "fruit"), "and leaves an open list alone");
    type_text(&mut rt, "x");
    slow_press(&mut rt, "fruit/clear", 4.0, 4.0);
    assert!(is_open(&rt, "fruit"), "a clear closes nothing");
    assert_eq!(shown(&rt, "fruit"), "");
    assert_eq!(rt.state.log, ["empty"]);
    assert_eq!(focused(&rt), "fruit");
    press_at(&mut rt, "settings/before", 4.0, 4.0);
    press_at(&mut rt, "fruit", 4.0, 8.0);
    assert_eq!(
        focused(&rt),
        "fruit",
        "a press on the field still focuses it"
    );
}

#[test]
fn a_closed_fields_escape_can_be_refused_by_its_dialog_without_moving_focus() {
    let mut app = app(STRICT, Value::Option("Apple"));
    app.place = Place::Dialog;
    app.dialog_refuses_to_close = true;
    let mut rt = runtime(app);
    open_dialog(&mut rt);
    type_text(&mut rt, "x");
    plain(&mut rt, Key::Escape);
    assert!(
        !is_open(&rt, "fruit"),
        "the list's Escape is not the dialog's to refuse"
    );
    assert!(rt.state.log.is_empty());
    plain(&mut rt, Key::Escape);
    assert!(has(&rt, "settings-popup"));
    assert_eq!(rt.state.log, ["refused Escape"]);
    assert_eq!(
        focused(&rt),
        "fruit(ring)",
        "refused where Layer::field refuses it"
    );
    assert_eq!(shown(&rt, "fruit"), "Apple");
}

#[test]
fn a_dialog_that_closes_around_an_open_combobox_still_has_it_settled() {
    type Close = fn(&mut Runtime<App>);
    let closes: [(&str, Close); 2] = [
        ("its own button", |rt| click(rt, "settings/done")),
        ("the app", |rt| {
            rt.update(|s, tx| {
                let close = ui_behaviors::popup::Input::Close(
                    ui_behaviors::popup::CloseReason::Programmatic,
                );
                rune_ui_behaviors::Dialog::new("settings", WINDOW).dispatch(s, close, tx)
            });
            rt.frame(FRAME);
        }),
    ];
    for (config, log) in [(STRICT, vec![]), (CUSTOM, vec!["custom:Applex".to_owned()])] {
        for (name, close) in closes {
            let mut app = app(config, Value::Option("Apple"));
            app.place = Place::Dialog;
            let mut rt = runtime(app);
            open_dialog(&mut rt);
            type_text(&mut rt, "x");
            assert!(is_open(&rt, "fruit"), "{name}");
            close(&mut rt);
            frames(&mut rt, 4);
            assert!(!has(&rt, "settings-popup"), "{name}");
            assert!(
                !mounted(&rt, "fruit"),
                "{name}: the field is gone from the view"
            );
            assert_eq!(rt.state.log, log, "{name}: settled once all the same");

            open_dialog(&mut rt);
            let text = if log.is_empty() { "Apple" } else { "Applex" };
            assert_eq!(shown(&rt, "fruit"), text, "{name}");
            assert!(!is_open(&rt, "fruit"), "{name}");
            key(&mut rt, Key::Down, ALT);
            assert_eq!(options(&rt, "fruit").len(), 5, "{name}: a clean reopen");
            assert_eq!(rt.state.log, log, "{name}");
        }
    }
}

#[test]
fn a_tooltip_showing_at_the_fields_level_takes_one_escape_first() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    hover(&mut rt, "hint");
    rt.frame(1.0);
    settle(&mut rt);
    assert!(has(&rt, "hint-tooltip"), "the hint shows");
    assert!(is_open(&rt, "fruit"));
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "hint-tooltip"));
    assert!(is_open(&rt, "fruit"), "the first Escape was the tooltip's");
    assert_eq!(shown(&rt, "fruit"), "Applex");
    plain(&mut rt, Key::Escape);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(focused(&rt), "fruit(ring)");
}

#[test]
fn an_inline_completion_is_selected_after_the_typed_text() {
    let mut rt = focused_in(INLINE, Value::Empty);
    type_text(&mut rt, "b");
    assert_eq!(shown(&rt, "fruit"), ("b", "anana"));
    assert_eq!(
        options(&rt, "fruit"),
        ["Banana", "Blueberry"],
        "it does not filter"
    );
    assert_eq!(highlighted(&rt, "fruit"), None, "and highlights nothing");
    type_text(&mut rt, "L");
    assert_eq!(
        shown(&rt, "fruit"),
        ("bL", "ueberry"),
        "typing over it completes again, case kept"
    );
    plain(&mut rt, Key::Backspace);
    frames(&mut rt, 2);
    assert_eq!(
        shown(&rt, "fruit"),
        "bL",
        "Backspace removes it and completes nothing"
    );
    assert!(is_open(&rt, "fruit"));
    plain(&mut rt, Key::Backspace);
    frames(&mut rt, 2);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "the next Backspace is an ordinary deletion"
    );
    type_text(&mut rt, "a");
    assert_eq!(shown(&rt, "fruit"), ("ba", "nana"));
    plain(&mut rt, Key::Delete);
    frames(&mut rt, 2);
    assert_eq!(shown(&rt, "fruit"), "ba", "Delete removes it too");
}

#[test]
fn right_and_end_accept_a_completion_and_escape_drops_it() {
    for accept in [Key::Right, Key::End] {
        let mut rt = focused_in(INLINE_CUSTOM, Value::Empty);
        type_text(&mut rt, "b");
        plain(&mut rt, accept);
        assert_eq!(shown(&rt, "fruit"), "banana");
        assert!(caret_at_end(&rt, "fruit"));
        assert_eq!(options(&rt, "fruit"), ["Banana"], "accepted text filters");
        plain(&mut rt, Key::Escape);
        assert_eq!(rt.state.log, ["custom:banana"]);
    }
    let mut rt = focused_in(INLINE_CUSTOM, Value::Empty);
    type_text(&mut rt, "b");
    plain(&mut rt, Key::Escape);
    assert!(
        !is_open(&rt, "fruit"),
        "one Escape drops the completion and closes"
    );
    assert_eq!(shown(&rt, "fruit"), "b");
    assert_eq!(rt.state.log, ["custom:b"], "the value is what was typed");

    let mut rt = focused_in(INLINE, Value::Empty);
    type_text(&mut rt, "b");
    plain(&mut rt, Key::Escape);
    assert_eq!(shown(&rt, "fruit"), "", "listed only: nothing stays");
}

fn enter_on_a_shown_completion(config: Config) -> Runtime<App> {
    let mut rt = focused_in(config, Value::Empty);
    type_text(&mut rt, "b");
    assert_eq!(shown(&rt, "fruit"), ("b", "anana"));
    plain(&mut rt, Key::Enter);
    rt
}

#[test]
fn enter_on_a_shown_completion_commits_the_option_the_field_spells() {
    let rt = enter_on_a_shown_completion(INLINE);
    assert_eq!(rt.state.log, ["option:Banana"]);
    assert_eq!(shown(&rt, "fruit"), "Banana");
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn enter_on_a_shown_completion_commits_that_option_before_any_custom_text() {
    let rt = enter_on_a_shown_completion(INLINE_CUSTOM);
    assert_eq!(rt.state.log, ["option:Banana"]);
    assert_eq!(shown(&rt, "fruit"), "Banana");
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn tab_on_a_shown_completion_keeps_the_whole_text_as_the_custom_value() {
    let mut rt = focused_in(INLINE_CUSTOM, Value::Empty);
    type_text(&mut rt, "b");
    assert_eq!(shown(&rt, "fruit"), ("b", "anana"));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(
        shown(&rt, "fruit"),
        "banana",
        "the text stays as it was shown"
    );
    assert_eq!(rt.state.log, ["custom:banana"]);
    assert_eq!(focused(&rt), "after(ring)", "and Tab moved on");
}

#[test]
fn enter_with_nothing_typed_and_nothing_highlighted_changes_nothing() {
    let mut rt = focused_in(CUSTOM, Value::Option("Apricot"));
    key(&mut rt, Key::Down, ALT);
    assert_eq!(selected(&rt, "fruit"), ["Apricot"]);
    plain(&mut rt, Key::Enter);
    assert!(rt.state.log.is_empty(), "nothing was typed, so no change");
    assert_eq!(rt.state.submits, 0, "the Enter was the open list's");
    assert_eq!(shown(&rt, "fruit"), "Apricot");
    key(&mut rt, Key::Down, ALT);
    assert_eq!(
        selected(&rt, "fruit"),
        ["Apricot"],
        "the disabled option is still the value"
    );
}

#[test]
fn only_a_final_insertion_at_the_end_of_the_text_is_completed() {
    type Edit = fn(&mut Runtime<App>);
    let cases: [(&str, &str, Edit, (&str, &str)); 9] = [
        (
            "type, type",
            "",
            |rt| queue_text(rt, "bl"),
            ("bl", "ueberry"),
        ),
        (
            "type, delete: Backspace takes the completion, as it does a frame later",
            "",
            |rt| {
                queue_text(rt, "bl");
                queue(rt, Key::Backspace);
            },
            ("bl", ""),
        ),
        (
            "delete, type",
            "bx",
            |rt| {
                queue(rt, Key::Backspace);
                queue_text(rt, "l");
            },
            ("bl", "ueberry"),
        ),
        (
            "select-all, then type",
            "cherry",
            |rt| {
                queue(rt, Key::Command('a'));
                queue_text(rt, "b");
            },
            ("b", "anana"),
        ),
        (
            "an assistive technology sets a shorter value",
            "banx",
            |rt| {
                let value = ActionData::Value("ban".into());
                assert!(rt.accessibility_action("fruit", Ak::SetValue, Some(value)));
            },
            ("ban", ""),
        ),
        (
            "an assistive technology sets a longer value",
            "b",
            |rt| {
                let value = ActionData::Value("blu".into());
                assert!(rt.accessibility_action("fruit", Ak::SetValue, Some(value)));
            },
            ("blu", "eberry"),
        ),
        (
            "a cut",
            "banx",
            |rt| {
                queue(rt, Key::Command('a'));
                queue(rt, Key::Command('x'));
            },
            ("", ""),
        ),
        (
            "an undo that takes a typed character away",
            "ban",
            |rt| {
                queue_text(rt, "x");
                queue(rt, Key::Command('z'));
            },
            ("ban", ""),
        ),
        (
            "typing away from the end",
            "lu",
            |rt| {
                queue(rt, Key::Home);
                queue_text(rt, "b");
            },
            ("blu", ""),
        ),
    ];
    for (name, before, edit, after) in cases {
        let mut rt = inline_custom_holding(before);
        edit(&mut rt);
        frames(&mut rt, 3);
        assert_eq!(shown(&rt, "fruit"), after, "{name}");
    }
}

fn inline_custom_holding(text: &str) -> Runtime<App> {
    let mut app = app(INLINE_CUSTOM, Value::Empty);
    app.fruit = rune_ui_behaviors::ComboboxState::new(
        ui_behaviors::Combobox::new(&app.fruits, Value::Custom(text.to_owned()), INLINE_CUSTOM)
            .unwrap(),
    );
    let mut rt = runtime(app);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::End);
    rt
}

#[test]
fn the_last_of_two_values_set_between_polls_is_read_against_the_first() {
    let mut rt = inline_custom_holding("");
    for text in ["ba", "b"] {
        let value = ActionData::Value(text.into());
        assert!(rt.accessibility_action("fruit", Ak::SetValue, Some(value)));
    }
    frames(&mut rt, 3);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "the last change took a character away, so nothing is completed"
    );
}

#[test]
fn a_paste_over_a_selection_made_in_the_same_frame_is_an_insertion() {
    let mut rt = inline_custom_holding("cherry");
    queue(&mut rt, Key::Command('a'));
    rt.paste("c");
    frames(&mut rt, 3);
    assert_eq!(
        shown(&rt, "fruit"),
        ("c", "herry"),
        "the paste replaced everything, as a typed character would"
    );
}

#[test]
fn a_shorter_value_set_after_the_pointer_moved_the_caret_off_a_completion_is_a_deletion() {
    let mut rt = focused_in(INLINE, Value::Empty);
    type_text(&mut rt, "b");
    assert_eq!(shown(&rt, "fruit"), ("b", "anana"));
    press_at(&mut rt, "fruit", 150.0, 8.0);
    let value = ActionData::Value("banan".into());
    assert!(rt.accessibility_action("fruit", Ak::SetValue, Some(value)));
    frames(&mut rt, 3);
    assert_eq!(
        shown(&rt, "fruit"),
        "banan",
        "nothing was inserted, so nothing completes"
    );
}

#[test]
fn a_completion_written_for_one_key_is_what_the_next_key_in_the_frame_deletes() {
    let mut rt = focused_in(INLINE, Value::Empty);
    queue_text(&mut rt, "b");
    queue(&mut rt, Key::Down);
    queue(&mut rt, Key::Backspace);
    frames(&mut rt, 3);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "Backspace took the completion and nothing came back"
    );
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
}

#[test]
fn backspace_after_the_pointer_moved_the_caret_off_a_completion_deletes_one_character() {
    let mut rt = focused_in(INLINE, Value::Empty);
    type_text(&mut rt, "b");
    assert_eq!(shown(&rt, "fruit"), ("b", "anana"));
    press_at(&mut rt, "fruit", 150.0, 8.0);
    assert_eq!(
        shown(&rt, "fruit"),
        "banana",
        "the press put the caret at the end"
    );
    plain(&mut rt, Key::Backspace);
    frames(&mut rt, 2);
    assert_eq!(
        shown(&rt, "fruit"),
        "banan",
        "one character, and no completion again"
    );
}

#[test]
fn an_app_that_filters_its_own_rows_does_it_before_they_are_read() {
    let config = Config {
        filter: Filter::Off,
        ..STRICT
    };
    let mut app = app(config, Value::Empty);
    app.app_filters_by_prefix = true;
    let mut rt = runtime(app);
    focus(&mut rt, "fruit");
    type_text(&mut rt, "b");
    assert_eq!(rt.state.queries, ["b"]);
    assert_eq!(
        options(&rt, "fruit"),
        ["Banana", "Blueberry"],
        "the app's own filter"
    );
    assert_eq!(
        announced(&rt),
        "2 results",
        "counted after the app filtered"
    );
    type_text(&mut rt, "l");
    assert_eq!(options(&rt, "fruit"), ["Blueberry"]);
    assert_eq!(announced(&rt), "1 result");
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.queries,
        ["b", "bl", ""],
        "a commit asks for every row again"
    );
    assert_eq!(rt.state.log, ["option:Blueberry"]);
    key(&mut rt, Key::Down, ALT);
    assert_eq!(options(&rt, "fruit").len(), 5);
    plain(&mut rt, Key::Escape);
    assert_eq!(
        shown(&rt, "fruit"),
        "Blueberry",
        "the chosen label outlives the app's filter"
    );
}

#[test]
fn a_value_the_app_sets_keeps_text_typed_in_the_same_frame() {
    let mut rt = focused_in(STRICT, Value::Empty);
    queue_text(&mut rt, "b");
    rt.frame(FRAME);
    rt.update(|s, tx| {
        let set = fruit().set_value(s, Value::Option("Cherry"), tx);
        assert_eq!(set, Ok(()));
    });
    frames(&mut rt, 4);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "what the user typed stays, as vercel's"
    );
    assert_eq!(rt.state.fruit.filter_query(), "b");
    assert_eq!(
        options(&rt, "fruit"),
        ["Banana", "Blueberry"],
        "the typed character opens the list it filters"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(shown(&rt, "fruit"), "Cherry");
    assert!(rt.state.log.is_empty());
}

#[test]
fn the_app_sets_the_value_and_dispatches_actions() {
    let mut rt = focused_in(STRICT, Value::Empty);
    type_text(&mut rt, "b");
    rt.update(|s, tx| {
        let set = fruit().set_value(s, Value::Option("Cherry"), tx);
        assert_eq!(set, Ok(()));
    });
    frames(&mut rt, 3);
    assert_eq!(
        shown(&rt, "fruit"),
        "b",
        "what the user typed stays, as vercel's"
    );
    assert_eq!(
        options(&rt, "fruit"),
        ["Banana", "Blueberry"],
        "and filters"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(
        shown(&rt, "fruit"),
        "Cherry",
        "a close shows the value the app set"
    );
    assert!(
        rt.state.log.is_empty(),
        "the app is not told of its own change"
    );
    key(&mut rt, Key::Down, ALT);
    assert_eq!(selected(&rt, "fruit"), ["Cherry"]);

    rt.update(|s, tx| {
        let unknown = fruit().set_value(s, Value::Option("Durian"), tx);
        assert_eq!(unknown, Err(InvalidValue::MissingOption("Durian")));
        let custom = fruit().set_value(s, Value::Custom("Durian".into()), tx);
        assert_eq!(custom, Err(InvalidValue::CustomNotAllowed));
    });
    rt.frame(FRAME);
    assert_eq!(
        shown(&rt, "fruit"),
        "Cherry",
        "a refused value changes nothing"
    );

    rt.update(|s, tx| {
        fruit().dispatch(
            s,
            Action::Close(ui_behaviors::popup::CloseReason::Programmatic),
            tx,
        )
    });
    rt.frame(FRAME);
    assert!(!is_open(&rt, "fruit"));
    focus(&mut rt, "before");
    rt.update(|s, tx| fruit().dispatch(s, Action::Open, tx));
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"));
    assert_eq!(
        focused(&rt),
        "fruit",
        "an open from the app focuses the field"
    );
    rt.update(|s, tx| {
        let close = Action::Close(ui_behaviors::popup::CloseReason::Programmatic);
        fruit().dispatch(s, close, tx)
    });
    focus(&mut rt, "fruit");
    rt.update(|s, tx| fruit().dispatch(s, Action::Open, tx));
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"));
    assert_eq!(
        focused(&rt),
        "fruit(ring)",
        "a field that has focus keeps its ring"
    );
    rt.update(|s, tx| fruit().dispatch(s, Action::Clear, tx));
    rt.frame(FRAME);
    assert_eq!(shown(&rt, "fruit"), "");
    assert_eq!(
        rt.state.log,
        ["empty"],
        "a clear the app dispatches is the user's"
    );
}

#[test]
fn a_value_the_app_sets_while_an_input_method_composes_keeps_the_composition() {
    for multiple in [false, true] {
        for set_values in [false, true] {
            for committed in [true, false] {
                let case = format!(
                    "multiple: {multiple}, set_values: {set_values}, committed: {committed}"
                );
                let mut app = app(STRICT, Value::Empty);
                if multiple {
                    let machine = Machine::multiple(&app.fruits, [], None, Config::default());
                    app.fruit = ComboboxState::new(machine);
                }
                let mut rt = runtime(app);
                focus(&mut rt, "fruit");
                ime(&mut rt, preedit("b"));
                rt.update(|s, tx| match set_values {
                    true => fruit().set_values(s, ["Cherry"], tx).unwrap(),
                    false => fruit().set_value(s, Value::Option("Cherry"), tx).unwrap(),
                });
                settle(&mut rt);
                assert!(!is_open(&rt, "fruit"), "{case}: a preedit is no text yet");
                match committed {
                    true => ime(&mut rt, Ime::Commit("b".into())),
                    false => ime(&mut rt, preedit("")),
                }
                settle(&mut rt);
                let values: Vec<_> = rt.state.fruit.values().copied().collect();
                assert_eq!(values, ["Cherry"], "{case}");
                if committed {
                    assert_eq!(shown(&rt, "fruit"), "b", "{case}: as vercel's");
                    assert_eq!(rt.state.fruit.filter_query(), "b", "{case}");
                    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"], "{case}");
                } else {
                    let value_text = if multiple { "" } else { "Cherry" };
                    assert_eq!(shown(&rt, "fruit"), value_text, "{case}: nothing typed");
                    assert_eq!(rt.state.fruit.filter_query(), "", "{case}");
                    assert!(!is_open(&rt, "fruit"), "{case}");
                }
                assert!(rt.state.log.is_empty(), "{case}");
            }
        }
    }
}

#[test]
fn a_commit_right_after_an_emptied_preedit_is_all_the_field_holds() {
    for multiple in [false, true] {
        for set_values in [false, true] {
            for committed in ["b", "Cherry"] {
                let case = format!(
                    "multiple: {multiple}, set_values: {set_values}, committed: {committed}"
                );
                let mut app = app(STRICT, Value::Empty);
                if multiple {
                    let machine = Machine::multiple(&app.fruits, [], None, Config::default());
                    app.fruit = ComboboxState::new(machine);
                }
                let mut rt = runtime(app);
                focus(&mut rt, "fruit");
                ime(&mut rt, preedit(committed));
                rt.update(|s, tx| match set_values {
                    true => fruit().set_values(s, ["Cherry"], tx).unwrap(),
                    false => fruit().set_value(s, Value::Option("Cherry"), tx).unwrap(),
                });
                settle(&mut rt);
                // winit on macOS and Windows empties the preedit right before each commit.
                rt.ime(preedit(""));
                rt.ime(Ime::Commit(committed.into()));
                rt.frame(FRAME);
                settle(&mut rt);
                let values: Vec<_> = rt.state.fruit.values().copied().collect();
                assert_eq!(values, ["Cherry"], "{case}");
                assert_eq!(shown(&rt, "fruit"), committed, "{case}");
                assert_eq!(rt.state.fruit.filter_query(), committed, "{case}");
            }
        }
    }
}

#[test]
fn a_composition_that_ends_with_no_text_shows_the_value_set_during_it_by_the_next_frame() {
    for set_values in [false, true] {
        let mut rt = focused_in(STRICT, Value::Empty);
        ime(&mut rt, preedit("b"));
        rt.update(|s, tx| match set_values {
            true => fruit().set_values(s, ["Cherry"], tx).unwrap(),
            false => fruit().set_value(s, Value::Option("Cherry"), tx).unwrap(),
        });
        settle(&mut rt);
        assert_eq!(
            shown(&rt, "fruit"),
            "b",
            "set_values: {set_values}: the composition stays"
        );
        resting(&mut rt, |rt| rt.ime(preedit("")));
        assert_eq!(
            shown(&rt, "fruit"),
            "Cherry",
            "set_values: {set_values}: a resting window draws the frame that shows it"
        );
        settle(&mut rt);
        assert_eq!(shown(&rt, "fruit"), "Cherry", "set_values: {set_values}");
        assert_eq!(
            rt.state.fruit.filter_query(),
            "",
            "set_values: {set_values}"
        );
        assert!(!is_open(&rt, "fruit"), "set_values: {set_values}");
        assert!(rt.state.log.is_empty(), "set_values: {set_values}");
    }
}

#[test]
fn a_value_the_app_sets_after_a_close_it_never_saw_follows_that_close() {
    for (set, shows) in [
        (Value::Custom("Durian".into()), "Durian"),
        (Value::Option("Apple"), "Apple"),
    ] {
        let mut rt = focused_in(CUSTOM, Value::Empty);
        type_text(&mut rt, "Durian");
        assert!(is_open(&rt, "fruit"));
        let value = set.clone();
        rt.update(move |s, tx| {
            let id = PopupId("fruit");
            let mut popup = s.overlays.popup(id, Machine::<&str>::policy());
            let close = ui_behaviors::popup::Input::Close(CloseReason::Programmatic);
            assert!(popup.apply(close).is_some());
            s.overlays.commit(id, Within::PAGE, popup, tx.clock());
            fruit().set_value(s, value, tx).unwrap();
        });
        settle(&mut rt);
        assert_eq!(
            rt.state.log,
            ["custom:Durian"],
            "the close kept the typed text, the user's change, and came first"
        );
        assert_eq!(rt.state.fruit.value(), set.as_ref());
        assert_eq!(shown(&rt, "fruit"), shows);
        assert!(!is_open(&rt, "fruit"));
    }
}

#[test]
fn a_disabled_combobox_takes_no_input() {
    let mut rt = focused_in(STRICT, Value::Option("Apple"));
    type_text(&mut rt, "x");
    rt.update(|s, tx| fruit().dispatch(s, Action::SetDisabled(true), tx));
    settle(&mut rt);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Apple");
    assert!(states(&node(&rt, "fruit")).contains(&"disabled"));
    click(&mut rt, "fruit/trigger");
    click(&mut rt, "fruit/clear");
    press_at(&mut rt, "fruit/box", 2.0, 2.0);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "Apple");
    assert!(rt.state.log.is_empty());
}

#[test]
fn two_comboboxes_keep_their_text_and_their_changes_apart() {
    let mut rt = focused_in(CUSTOM, Value::Empty);
    queue_text(&mut rt, "kiwi");
    rt.frame(FRAME);
    rt.update(|_, tx| tx.focus("city", true));
    rt.frame(FRAME);
    queue_text(&mut rt, "l");
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(options(&rt, "city"), ["Lisbon", "London", "Lyon"]);
    assert!(!is_open(&rt, "fruit"));
    assert_eq!(shown(&rt, "fruit"), "kiwi");
    assert_eq!(rt.state.log, ["custom:kiwi"]);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["custom:kiwi", "city option:Lisbon"]);
    assert_eq!(shown(&rt, "city"), "Lisbon");
    assert_eq!(shown(&rt, "fruit"), "kiwi");
}

#[test]
fn each_option_hands_the_kit_the_parts_of_its_label_the_text_matched() {
    let mut rt = runtime(app(STRICT, Value::Empty));
    rt.update(|_, tx| tx.focus("city", true));
    rt.frame(FRAME);
    type_text(&mut rt, "on");
    assert_eq!(
        drawn_options(&rt, "city"),
        ["Lisb[on]", "L[on]don", "Ly[on]"],
        "contains marks the first place the text appears"
    );

    let mut app = app(STRICT, Value::Empty);
    let fuzzy = Config {
        filter: Filter::Fuzzy,
        ..STRICT
    };
    let city = Machine::new(&app.cities, Value::Empty, fuzzy).expect("no value");
    app.city = ComboboxState::new(city);
    let mut rt = runtime(app);
    rt.update(|_, tx| tx.focus("city", true));
    rt.frame(FRAME);
    type_text(&mut rt, "lo");
    assert_eq!(
        drawn_options(&rt, "city"),
        ["[Lo]ndon", "[L]isb[o]n", "[L]y[o]n"],
        "a prefix ranks first and is marked whole; the others mark each letter in order"
    );
}

mod a_poll_the_app_forgot {
    use super::*;

    fn forgetful(value: Value<&'static str>) -> Runtime<App> {
        let mut rt = runtime_whose_poll_forgets_the_fruit_combobox(app(STRICT, value));
        focus(&mut rt, "fruit");
        rt
    }

    #[test]
    fn a_registered_poll_is_never_reported() {
        let mut rt = focused_in(STRICT, Value::Empty);
        type_text(&mut rt, "b");
        plain(&mut rt, Key::Escape);
        key(&mut rt, Key::Down, ALT);
        click(&mut rt, "after");
        frames(&mut rt, 6);
        assert!(!has(&rt, "mount-error"));
    }

    #[test]
    #[should_panic(expected = "doesn't run Combobox::poll for combobox \"fruit\"")]
    fn a_close_the_widget_made_is_reported() {
        let mut rt = forgetful(Value::Empty);
        key(&mut rt, Key::Down, ALT);
        plain(&mut rt, Key::Escape);
        frames(&mut rt, 3);
    }

    #[test]
    #[should_panic(expected = "doesn't run Combobox::poll for combobox \"fruit\"")]
    fn a_close_the_window_made_is_reported() {
        let mut rt = forgetful(Value::Empty);
        key(&mut rt, Key::Down, ALT);
        click(&mut rt, "after");
        frames(&mut rt, 3);
    }

    #[test]
    #[should_panic(expected = "doesn't run Combobox::poll for combobox \"fruit\"")]
    fn typed_text_nothing_acts_on_is_reported() {
        let mut rt = forgetful(Value::Empty);
        queue_text(&mut rt, "b");
        frames(&mut rt, 4);
    }

    #[test]
    fn a_combobox_nobody_touched_owes_nothing() {
        let mut rt = forgetful(Value::Empty);
        plain(&mut rt, Key::Tab);
        click(&mut rt, "outside");
        frames(&mut rt, 6);
        assert!(!has(&rt, "mount-error"));
    }
}

/// The last letter leaves the text as it was, and Rune still reports the edit.
#[test]
fn typing_a_completion_through_to_its_end_keeps_the_list_and_enter_commits_it() {
    let mut rt = focused_in(INLINE, Value::Empty);
    for letter in ["b", "a", "n", "a", "n", "a"] {
        type_text(&mut rt, letter);
    }
    assert_eq!(shown(&rt, "fruit"), "banana");
    assert!(caret_at_end(&rt, "fruit"));
    assert!(is_open(&rt, "fruit"));
    assert_eq!(options(&rt, "fruit"), ["Banana"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["option:Banana"]);
}
