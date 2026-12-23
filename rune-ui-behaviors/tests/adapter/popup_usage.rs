use crate::common;

use common::{App, FRAME, Show, app, edit, fruit, runtime, runtime_without_poll};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};
use ui_behaviors::menu::Input as MenuInput;
use ui_behaviors::popup::Opener;
use ui_behaviors::select::Input as SelectInput;

const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
    // A Tab that closes a popup is re-sent, and arrives a frame later.
    rt.frame(FRAME);
}

fn plain(rt: &mut Runtime<App>, k: Key) {
    key(rt, k, Mods::default());
}

fn space(rt: &mut Runtime<App>) {
    plain(rt, Key::Text(" ".into()));
}

fn typed(rt: &mut Runtime<App>, text: &str) {
    plain(rt, Key::Text(text.into()));
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
}

fn focused(rt: &Runtime<App>) -> String {
    rt.elements()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| {
            let ring = if e.focus_visible { "(ring)" } else { "" };
            format!("{}{ring}", e.key.unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn center(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    let r = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect;
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn hover(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn node(rt: &Runtime<App>, key: &str) -> Value {
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no node keyed {key}"))
        .clone()
}

fn has(rt: &Runtime<App>, key: &str) -> bool {
    find(&rt.accessibility_json(), key).is_some()
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn select(value: Option<&'static str>) -> Runtime<App> {
    let mut rt = runtime(app(Show::Select, value));
    focus(&mut rt, "fruit");
    rt
}

fn menu() -> Runtime<App> {
    let mut rt = runtime(app(Show::Menu, None));
    focus(&mut rt, "edit");
    rt
}

#[test]
fn select_opens_on_its_value_and_enter_chooses() {
    let mut rt = select(Some("Banana"));
    let trigger = node(&rt, "fruit");
    assert_eq!(trigger["role"], "combo-box");
    assert_eq!(trigger["name"], "Fruit");
    assert_eq!(trigger["value"], "Banana");
    assert!(states(&trigger).contains(&"collapsed"), "{trigger:#}");
    assert!(!has(&rt, "fruit-popup"));

    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");
    let list = node(&rt, "fruit-popup");
    assert_eq!(list["role"], "list-box");
    assert_eq!(list["name"], "Fruit", "named by its trigger");
    // Since anomalyco/rune#2076 the list doesn't read as modal, and its trigger stays readable.
    assert!(!states(&list).contains(&"modal"), "{list:#}");
    let trigger = node(&rt, "fruit");
    assert!(states(&trigger).contains(&"expanded"), "{trigger:#}");
    assert_eq!(trigger["controls"][0], "fruit-popup");
    assert!(
        trigger.get("actions").is_none(),
        "but takes no action: {trigger:#}"
    );
    assert!(states(&node(&rt, "fruit/row/Banana")).contains(&"selected"));

    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Blueberry(ring)");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        focused(&rt),
        "fruit(ring)",
        "focus returns to the trigger with the ring"
    );
    assert!(!has(&rt, "fruit-popup"));
    assert_eq!(node(&rt, "fruit")["value"], "Blueberry");
    assert_eq!(rt.state.log, ["Blueberry"], "one change");
}

#[test]
fn every_opening_key_opens_the_select_where_the_checklist_says() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let cases = [
        (Key::Down, Mods::default(), "Banana"),
        (Key::Up, Mods::default(), "Banana"),
        (Key::Enter, Mods::default(), "Banana"),
        (Key::Text(" ".into()), Mods::default(), "Banana"),
        (Key::Down, alt, "Banana"),
        (Key::Home, Mods::default(), "Apple"),
        (Key::End, Mods::default(), "Cherry"),
    ];
    for (k, mods, lands) in cases {
        let mut rt = select(Some("Banana"));
        key(&mut rt, k.clone(), mods);
        assert_eq!(
            focused(&rt),
            format!("fruit/row/{lands}(ring)"),
            "{k:?} {mods:?}"
        );
        assert_eq!(rt.state.outside, 0);
    }
}

#[test]
fn the_select_list_owns_its_keys() {
    let mut rt = select(Some("Apple"));
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "fruit/row/Banana(ring)",
        "Down skips the disabled Apricot"
    );
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "fruit/row/Cherry(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Apple(ring)", "wraps");
    typed(&mut rt, "b");
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");
    typed(&mut rt, "l");
    assert_eq!(focused(&rt), "fruit/row/Blueberry(ring)", "\"bl\"");
    assert!(
        rt.state.log.is_empty(),
        "typing in the list chooses nothing"
    );

    key(
        &mut rt,
        Key::Up,
        Mods {
            alt: true,
            ..Mods::default()
        },
    );
    assert_eq!(focused(&rt), "fruit(ring)");
    assert_eq!(rt.state.log, ["Blueberry"], "Alt+Up chose it");

    space(&mut rt);
    plain(&mut rt, Key::Home);
    space(&mut rt);
    assert_eq!(rt.state.log, ["Blueberry", "Apple"], "Space chooses");
}

#[test]
fn escape_and_tab_close_the_select_without_choosing() {
    let mut rt = select(Some("Apple"));
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(!has(&rt, "fruit-popup"));

    for (mods, lands) in [(Mods::default(), "after(ring)"), (SHIFT, "before(ring)")] {
        focus(&mut rt, "fruit");
        plain(&mut rt, Key::Down);
        plain(&mut rt, Key::Down);
        key(&mut rt, Key::Tab, mods);
        assert_eq!(focused(&rt), lands, "Tab moves on past the trigger");
        assert!(!has(&rt, "fruit-popup"));
    }
    assert_eq!(node(&rt, "fruit")["value"], "Apple");
    assert!(rt.state.log.is_empty());
}

#[test]
fn typing_on_the_closed_select_selects_without_opening() {
    let mut rt = select(Some("Apple"));
    typed(&mut rt, "b");
    assert_eq!(node(&rt, "fruit")["value"], "Banana");
    typed(&mut rt, "b");
    assert_eq!(node(&rt, "fruit")["value"], "Blueberry");
    assert!(!has(&rt, "fruit-popup"));
    assert_eq!(focused(&rt), "fruit(ring)");
    assert_eq!(rt.state.log, ["Banana", "Blueberry"]);
}

#[test]
fn a_typeahead_query_does_not_leak_across_a_reopen() {
    let mut rt = select(Some("Apple"));
    plain(&mut rt, Key::Down);
    typed(&mut rt, "b");
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");
    plain(&mut rt, Key::Escape);
    plain(&mut rt, Key::Down);
    typed(&mut rt, "c");
    assert_eq!(
        focused(&rt),
        "fruit/row/Cherry(ring)",
        "\"c\", not \"bc\": well inside Rune's one-second window"
    );
}

#[test]
fn the_pointer_opens_chooses_and_dismisses_the_select() {
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    click(&mut rt, "fruit");
    assert_eq!(
        focused(&rt),
        "fruit/row/Banana",
        "on the value, with no ring"
    );

    click(&mut rt, "fruit/row/Apricot");
    assert!(
        has(&rt, "fruit-popup"),
        "a disabled option's press does nothing"
    );
    assert!(rt.state.log.is_empty());

    click(&mut rt, "fruit/row/Cherry");
    assert!(!has(&rt, "fruit-popup"));
    assert_eq!(node(&rt, "fruit")["value"], "Cherry");
    assert_eq!(focused(&rt), "fruit", "back on the trigger, with no ring");

    click(&mut rt, "fruit");
    click(&mut rt, "outside");
    assert!(!has(&rt, "fruit-popup"), "a press outside closes");
    assert_eq!(rt.state.outside, 0, "and reaches nothing");
    assert_eq!(focused(&rt), "fruit");
    click(&mut rt, "outside");
    assert_eq!(rt.state.outside, 1);
    assert_eq!(rt.state.log, ["Cherry"]);
}

#[test]
fn enter_chooses_the_option_the_pointer_moved_focus_to() {
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    click(&mut rt, "fruit");
    hover(&mut rt, "fruit/row/Cherry");
    assert_eq!(
        focused(&rt),
        "fruit/row/Cherry",
        "Rune's highlight follows the pointer"
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["Cherry"]);

    click(&mut rt, "fruit");
    hover(&mut rt, "fruit/row/Apple");
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "fruit/row/Banana(ring)",
        "and the arrows go on from there"
    );
}

#[test]
fn an_empty_select_still_takes_escape_and_tab() {
    let mut empty = app(Show::Select, None);
    empty.fruits.clear();
    let mut rt = runtime(empty);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "fruit-popup(ring)", "the list itself");
    for k in [Key::Down, Key::Enter, Key::Text("a".into())] {
        plain(&mut rt, k);
        assert_eq!(focused(&rt), "fruit-popup(ring)");
    }
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(!has(&rt, "fruit-popup"));

    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(!has(&rt, "fruit-popup"));

    let mut zero_area = app(Show::Select, None);
    zero_area.fruits.clear();
    zero_area.empty_surface_has_no_area = true;
    let mut rt = runtime(zero_area);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "fruit-popup"));
    plain(&mut rt, Key::Escape);
    assert!(
        !has(&rt, "fruit-popup"),
        "a list with no area gets no keys, and Escape still closes it"
    );
    assert_eq!(focused(&rt), "fruit(ring)");

    let mut dimmed = app(Show::Select, Some("Apple"));
    dimmed.fruits.iter_mut().for_each(|f| f.enabled = false);
    let mut rt = runtime(dimmed);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit-popup(ring)", "no option is enabled");
    let value = node(&rt, "fruit/row/Apple");
    assert!(
        states(&value).contains(&"selected") && states(&value).contains(&"disabled"),
        "a disabled value still reads as selected: {value:#}"
    );
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn a_disabled_select_cannot_open() {
    let mut rt = runtime(app(Show::Select, Some("Banana")));
    rt.update(|s, tx| fruit().dispatch(s, SelectInput::SetDisabled(true), tx));
    rt.frame(FRAME);
    assert!(states(&node(&rt, "fruit")).contains(&"disabled"));
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)", "it is no Tab stop");
    click(&mut rt, "fruit");
    assert!(
        !rt.accessibility_action("fruit", Action::Click, None),
        "nor does it take an accessibility click"
    );
    assert!(!has(&rt, "fruit-popup"));
}

#[test]
fn dispatch_opens_and_sets_the_value_without_a_user_change() {
    let mut rt = select(Some("Banana"));
    rt.update(|s, tx| fruit().dispatch(s, SelectInput::SetValue(Some("Cherry")), tx));
    rt.frame(FRAME);
    assert_eq!(node(&rt, "fruit")["value"], "Cherry");
    assert!(
        rt.state.log.is_empty(),
        "on_change is for the user's changes"
    );

    rt.update(|s, tx| fruit().dispatch(s, SelectInput::Open(Opener::Programmatic), tx));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "fruit/row/Cherry");
    plain(&mut rt, Key::Escape);
    assert_eq!(
        focused(&rt),
        "fruit",
        "no ring: the keyboard didn't open it"
    );
}

#[test]
fn menu_button_opens_and_its_items_do_what_their_kind_says() {
    let mut rt = menu();
    let trigger = node(&rt, "edit");
    assert_eq!(trigger["role"], "button");
    assert_eq!(trigger["name"], "Edit");
    assert!(states(&trigger).contains(&"collapsed"), "{trigger:#}");

    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "edit/row/Cut(ring)");
    let popup = node(&rt, "edit-popup");
    assert_eq!(popup["role"], "menu");
    assert_eq!(popup["name"], "Edit", "named by its trigger");
    assert_eq!(node(&rt, "edit/row/Hidden")["role"], "menu-item-check-box");
    assert_eq!(node(&rt, "edit/row/Name")["role"], "menu-item-radio");

    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "edit/row/Copy(ring)",
        "a disabled item takes focus"
    );
    assert!(states(&node(&rt, "edit/row/Copy")).contains(&"disabled"));
    plain(&mut rt, Key::Enter);
    space(&mut rt);
    assert!(
        has(&rt, "edit-popup") && rt.state.log.is_empty(),
        "and does nothing"
    );

    plain(&mut rt, Key::Down);
    space(&mut rt);
    assert_eq!(focused(&rt), "edit/row/Hidden(ring)", "the menu stays open");
    assert!(states(&node(&rt, "edit/row/Hidden")).contains(&"checked"));

    assert!(states(&node(&rt, "edit/row/Name")).contains(&"checked"));
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert!(states(&node(&rt, "edit/row/Name")).contains(&"unchecked"));
    assert!(states(&node(&rt, "edit/row/Size")).contains(&"checked"));

    typed(&mut rt, "c");
    assert_eq!(focused(&rt), "edit/row/Cut(ring)");
    typed(&mut rt, "c");
    assert_eq!(
        focused(&rt),
        "edit/row/Copy(ring)",
        "typeahead reaches a disabled item"
    );
    plain(&mut rt, Key::Home);
    plain(&mut rt, Key::Enter);
    assert!(!has(&rt, "edit-popup"), "an action closes the menu");
    assert_eq!(focused(&rt), "edit(ring)");
    assert_eq!(rt.state.log, ["Hidden", "Name", "Size", "Cut"]);
}

#[test]
fn menu_button_trigger_keys_and_wrapping() {
    for (k, lands) in [
        (Key::Enter, "Cut"),
        (Key::Text(" ".into()), "Cut"),
        (Key::Down, "Cut"),
        (Key::Up, "Wrap"),
    ] {
        let mut rt = menu();
        plain(&mut rt, k.clone());
        assert_eq!(focused(&rt), format!("edit/row/{lands}(ring)"), "{k:?}");
    }
    let mut rt = menu();
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "edit/row/Cut(ring)", "Down wraps");
    plain(&mut rt, Key::Up);
    assert_eq!(focused(&rt), "edit/row/Wrap(ring)", "Up wraps");
    plain(&mut rt, Key::Home);
    assert_eq!(focused(&rt), "edit/row/Cut(ring)");
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "edit/row/Wrap(ring)");
}

#[test]
fn close_on_select_overrides_the_items_kind() {
    let mut rt = menu();
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "r");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        focused(&rt),
        "edit/row/Refresh(ring)",
        "an action that keeps the menu open"
    );
    plain(&mut rt, Key::End);
    plain(&mut rt, Key::Enter);
    assert!(!has(&rt, "edit-popup"), "a checkbox that closes it");
    assert_eq!(focused(&rt), "edit(ring)");
    plain(&mut rt, Key::Up);
    assert!(states(&node(&rt, "edit/row/Wrap")).contains(&"checked"));
    assert_eq!(rt.state.log, ["Refresh", "Wrap"]);
}

#[test]
fn escape_and_tab_close_the_menu() {
    let mut rt = menu();
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "edit(ring)");
    assert!(!has(&rt, "edit-popup"));
    for (mods, lands) in [(Mods::default(), "after(ring)"), (SHIFT, "before(ring)")] {
        focus(&mut rt, "edit");
        plain(&mut rt, Key::Enter);
        key(&mut rt, Key::Tab, mods);
        assert_eq!(focused(&rt), lands);
        assert!(!has(&rt, "edit-popup"));
    }
    assert!(rt.state.log.is_empty());
}

#[test]
fn the_pointer_opens_the_menu_on_itself_and_the_open_trigger_closes_it() {
    let mut rt = runtime(app(Show::Menu, None));
    click(&mut rt, "edit");
    assert_eq!(
        focused(&rt),
        "edit-popup",
        "the menu itself, no item highlighted, no ring"
    );
    plain(&mut rt, Key::Enter);
    assert!(
        has(&rt, "edit-popup") && rt.state.log.is_empty(),
        "nothing to activate"
    );
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "edit/row/Cut(ring)");

    click(&mut rt, "edit");
    assert!(
        !has(&rt, "edit-popup"),
        "a press on the open trigger is an outside press"
    );
    rt.frame(FRAME);
    assert!(!has(&rt, "edit-popup"), "and it stays closed");
    assert_eq!(focused(&rt), "edit", "with no ring");

    click(&mut rt, "edit");
    plain(&mut rt, Key::Up);
    assert_eq!(
        focused(&rt),
        "edit/row/Wrap(ring)",
        "Up from the menu itself is the last item"
    );
    click(&mut rt, "edit/row/Copy");
    assert!(
        has(&rt, "edit-popup") && rt.state.log.is_empty(),
        "a disabled item's press does nothing"
    );
    click(&mut rt, "outside");
    assert!(!has(&rt, "edit-popup"));
    assert_eq!(rt.state.outside, 0, "the press that closes reaches nothing");
}

#[test]
fn each_way_to_activate_an_item_invokes_it_once() {
    let mut rt = menu();
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["Cut"], "Enter");

    space(&mut rt);
    space(&mut rt);
    assert_eq!(rt.state.log, ["Cut", "Cut"], "Space");

    click(&mut rt, "edit");
    click(&mut rt, "edit/row/Cut");
    assert_eq!(rt.state.log, ["Cut", "Cut", "Cut"], "a press");

    plain(&mut rt, Key::Enter);
    assert!(rt.accessibility_action("edit/row/Cut", Action::Click, None));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.log,
        ["Cut", "Cut", "Cut", "Cut"],
        "an accessibility click"
    );
    assert!(!has(&rt, "edit-popup"));
}

#[test]
fn focus_the_apps_action_asks_for_beats_the_return_to_the_trigger() {
    let mut rt = menu();
    rt.state.invoke_focuses_after = true;
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Enter);
    assert!(!has(&rt, "edit-popup"));
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn a_disabled_menu_button_cannot_open() {
    let mut rt = runtime(app(Show::Menu, None));
    rt.update(|s, tx| edit().dispatch(s, MenuInput::SetDisabled(true), tx));
    rt.frame(FRAME);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)", "it is no Tab stop");
    click(&mut rt, "edit");
    assert!(!has(&rt, "edit-popup"));
}

#[test]
fn the_layer_mounts_the_page_then_overlays_then_the_modal() {
    let mut rt = menu();
    plain(&mut rt, Key::Enter);
    let order: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| ["edit", "toast", "edit-popup"].contains(&k.as_str()))
        .collect();
    assert_eq!(
        order,
        ["edit", "toast", "edit-popup"],
        "an overlay added after the popup still mounts before it"
    );
}

#[test]
fn opening_a_popup_while_another_is_open_closes_the_first() {
    let mut rt = runtime(app(Show::Both, Some("Banana")));
    rt.update(|s, tx| {
        fruit().dispatch(s, SelectInput::Open(Opener::Programmatic), tx);
        edit().dispatch(s, MenuInput::Open(Opener::Programmatic), tx);
    });
    rt.frame(FRAME);
    assert!(has(&rt, "edit-popup") && !has(&rt, "fruit-popup"));
    assert!(!has(&rt, "mount-error"));

    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "edit-popup"));
    assert!(
        states(&node(&rt, "fruit")).contains(&"collapsed"),
        "the select the menu took over stayed closed"
    );
}

#[test]
fn window_blur_closes_an_open_select_and_focus_goes_back_to_its_trigger() {
    let mut rt = select(Some("Banana"));
    rt.window_focus(true);
    rt.frame(FRAME);
    plain(&mut rt, Key::Down);
    assert!(has(&rt, "fruit-popup"));
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, "fruit-popup"));
    assert_eq!(focused(&rt), "fruit(ring)");
}

#[test]
#[should_panic(expected = "the app's poll doesn't call Window::poll")]
fn an_app_that_forgot_the_poll_is_stopped_at_the_next_mount() {
    let mut rt = runtime_without_poll(app(Show::Select, None));
    rt.frame(FRAME);
    click(&mut rt, "fruit");
}

#[test]
fn a_list_too_long_for_the_window_scrolls_its_highlighted_option_into_view() {
    let mut rt = select(Some("Apple"));
    rt.set_viewport((320.0, 150.0), 1.0);
    rt.frame(FRAME);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::End);
    for _ in 0..30 {
        rt.frame(FRAME);
    }
    let bounds = |key: &str| -> Vec<f64> {
        node(&rt, key)["bounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let (list, option) = (bounds("fruit-popup"), bounds("fruit/row/Cherry"));
    assert!(
        list[3] < 5.0 * 24.0,
        "the list is bounded by the window: {list:?}"
    );
    assert!(
        option[1] >= list[1] && option[1] + option[3] <= list[1] + list[3],
        "Cherry at {option:?} is inside the list at {list:?}"
    );
}

#[test]
fn the_wheel_scrolls_a_long_menu_buttons_menu() {
    use ui_behaviors::menu::{CloseOnSelect, ItemKind};

    let mut s = app(Show::Menu, None);
    s.commands = (0..40)
        .map(|i| common::Command {
            name: Box::leak(format!("Row {i}").into_boxed_str()),
            kind: ItemKind::Action,
            enabled: true,
            close: CloseOnSelect::ByKind,
        })
        .collect();
    let mut rt = runtime(s);
    common::drive::click(&mut rt, "edit");
    common::drive::settle(&mut rt);
    let scrolled = common::drive::wheel_scrolls(&mut rt, "edit-popup", "edit/row/Row 0");
    assert!(scrolled > 50.0, "the menu scrolled by {scrolled}");
}

#[test]
fn a_key_that_moves_nothing_shows_the_ring_on_a_pressed_selects_row() {
    let mut rt = select(Some("Apple"));
    click(&mut rt, "fruit");
    assert_eq!(focused(&rt), "fruit/row/Apple");
    plain(&mut rt, Key::Home);
    assert_eq!(focused(&rt), "fruit/row/Apple(ring)");
}
