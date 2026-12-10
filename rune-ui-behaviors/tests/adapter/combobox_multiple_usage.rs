use crate::common;

use common::combobox::{announced, highlighted, is_open, options, selected};
use common::drive::{
    FRAME, button, center, click, focus, focused, has, hover, node, plain, rect, settle, states,
    typed,
};
use common::{FRUIT, Fruit};
use rune::accesskit::Action as Ak;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Transition, col, row, text};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::combobox::{Action, Combobox as Machine, Config, Value};

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: ComboboxState<&'static str>,
    log: Vec<String>,
    focusable_remove: bool,
    surface_moves: usize,
    surface_hover: Vec<bool>,
}

const WINDOW: Window<App> = window!(App => overlays);

fn fruit() -> Combobox<App, Vec<Fruit>> {
    Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .field(|_, field| field.size(120.0, 24.0))
        .surface(|_| {
            col()
                .w(200.0)
                .on_pointer_move_local(|s: &mut App, _, _| s.surface_moves += 1)
                .on_hover_change(|s: &mut App, over, _| s.surface_hover.push(over))
        })
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .chip(|_, chip| row().h(24.0).child(text(chip.label.to_owned()).w(80.0)))
        .chip_remove_button(
            |label| format!("Drop {label}"),
            |s: &App| text("×").size(16.0, 24.0).focusable(s.focusable_remove),
        )
        .transition(Transition::none())
        .on_values_change(|s: &mut App, values, _| s.log.push(values.join(", ")))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let combobox = fruit().view(s, cx, text("Fruit"), &mut layer, |parts| {
        row()
            .child(parts.label)
            .children(parts.chips)
            .child(parts.field)
    });
    let page = col()
        .child(button("before"))
        .child(combobox)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn multiple(values: &[&'static str], max: Option<usize>) -> Runtime<App> {
    let fruits: Vec<Fruit> = FRUIT.map(Fruit::from).into();
    let machine = Machine::multiple(&fruits, values.iter().copied(), max, Config::default());
    let app = App {
        overlays: Overlays::new(),
        fruits,
        fruit: ComboboxState::new(machine),
        log: Vec::new(),
        focusable_remove: false,
        surface_moves: 0,
        surface_hover: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (720.0, 360.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(s, now, tx, &[&|s, now, tx| fruit().poll(s, now, tx)])
    });
    rt.frame(0.0);
    rt
}

fn values(rt: &Runtime<App>) -> Vec<&'static str> {
    rt.state.fruit.values().copied().collect()
}

fn read(rt: &Runtime<App>, key: &str) -> (String, String) {
    let node = node(rt, key);
    let field = |name: &str| node[name].as_str().unwrap_or_default().to_owned();
    (field("role"), field("name"))
}

fn shown(rt: &Runtime<App>) -> String {
    node(rt, "fruit")["value"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn chips(rt: &Runtime<App>) -> Vec<String> {
    let toolbar = node(rt, "fruit/chips");
    (toolbar["children"].as_array().into_iter().flatten())
        .filter(|chip| chip["role"] == "group")
        .map(|chip| chip["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn each_value_is_a_chip_named_by_its_label_in_a_toolbar_the_label_names() {
    let mut rt = multiple(&["Cherry", "Apple"], None);
    assert_eq!(read(&rt, "fruit/chips"), ("toolbar".into(), "Fruit".into()));
    assert_eq!(chips(&rt), ["Cherry", "Apple"], "in the order chosen");
    assert_eq!(
        read(&rt, "fruit/chip/Apple"),
        ("group".into(), "Apple".into())
    );
    assert_eq!(
        read(&rt, "fruit/chip-remove/Apple"),
        ("button".into(), "Drop Apple".into())
    );
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert!(states(&node(&rt, "fruit-popup")).contains(&"multiselectable"));
    assert_eq!(selected(&rt, "fruit"), ["Apple", "Cherry"]);
}

#[test]
fn a_choice_toggles_its_option_empties_the_text_and_leaves_the_list_open() {
    let mut rt = multiple(&["Cherry"], None);
    focus(&mut rt, "fruit");
    typed(&mut rt, "b");
    settle(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry", "Banana"]);
    assert_eq!(rt.state.log, ["Cherry, Banana"]);
    assert_eq!(shown(&rt), "");
    assert!(is_open(&rt, "fruit"));
    assert_eq!(options(&rt, "fruit"), FRUIT.map(|(name, _)| name));
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
    assert_eq!(selected(&rt, "fruit"), ["Banana", "Cherry"]);
    assert_eq!(chips(&rt), ["Cherry", "Banana"]);

    click(&mut rt, "fruit/row/Banana");
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry"], "a press takes it out again");
    assert!(is_open(&rt, "fruit"));
    assert_eq!(focused(&rt), "fruit");
}

#[test]
fn the_arrows_move_through_the_chips_and_back_to_the_field() {
    let mut rt = multiple(&["Apple", "Banana", "Cherry"], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"));
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "fruit/chip/Cherry(ring)");
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"), "focus on a chip keeps the list open");
    plain(&mut rt, Key::Left);
    assert_eq!(
        focused(&rt),
        "fruit/chip/Banana(ring)",
        "the chip before it"
    );
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "fruit/chip/Apple(ring)");
    plain(&mut rt, Key::Left);
    assert_eq!(
        focused(&rt),
        "fruit/chip/Apple(ring)",
        "the first chip stops it"
    );
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "fruit(ring)", "past the last chip");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "fruit(ring)");
    settle(&mut rt);
    assert!(is_open(&rt, "fruit"));
    assert_eq!(rt.state.log, Vec::<String>::new());

    typed(&mut rt, "c");
    settle(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "fruit(ring)", "the caret moves first");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "fruit/chip/Cherry(ring)");
}

#[test]
fn backspace_and_delete_on_a_chip_remove_it_say_so_and_focus_its_neighbor() {
    let mut rt = multiple(&["Apple", "Banana", "Cherry"], None);
    focus(&mut rt, "fruit/chip/Banana");
    plain(&mut rt, Key::Backspace);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple", "Cherry"]);
    assert_eq!(rt.state.log, ["Apple, Cherry"]);
    assert_eq!(announced(&rt), "Banana removed");
    assert_eq!(focused(&rt), "fruit/chip/Apple(ring)");
    plain(&mut rt, Key::Delete);
    settle(&mut rt);
    assert_eq!(focused(&rt), "fruit/chip/Cherry(ring)", "no chip before it");
    assert_eq!(announced(&rt), "Apple removed");
    plain(&mut rt, Key::Backspace);
    settle(&mut rt);
    assert_eq!(values(&rt), Vec::<&str>::new());
    assert_eq!(focused(&rt), "fruit(ring)", "no chip left");
    assert!(
        !has(&rt, "fruit/chips"),
        "a toolbar of no chip reads nothing"
    );
}

#[test]
fn backspace_in_the_empty_field_removes_the_last_value() {
    let mut rt = multiple(&["Apple", "Cherry"], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Backspace);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple"]);
    assert_eq!(announced(&rt), "Cherry removed");
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(!is_open(&rt, "fruit"));

    typed(&mut rt, "ch");
    plain(&mut rt, Key::Backspace);
    settle(&mut rt);
    assert_eq!(
        shown(&rt),
        "c",
        "with text in the field it deletes a character"
    );
    assert_eq!(values(&rt), ["Apple"]);
}

#[test]
fn a_remove_button_removes_its_value_and_focus_stays_in_the_field() {
    let mut rt = multiple(&["Apple", "Cherry"], None);
    focus(&mut rt, "fruit");
    click(&mut rt, "fruit/chip-remove/Apple");
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry"]);
    assert_eq!(announced(&rt), "Apple removed");
    assert_eq!(focused(&rt), "fruit");

    focus(&mut rt, "fruit/chip/Cherry");
    click(&mut rt, "fruit/chip-remove/Cherry");
    settle(&mut rt);
    assert_eq!(values(&rt), Vec::<&str>::new());
    assert_eq!(focused(&rt), "fruit", "from the chip it was in");
}

#[test]
fn enter_on_a_chip_does_nothing_and_tab_leaves_it_for_the_next_stop() {
    let mut rt = multiple(&["Apple"], None);
    focus(&mut rt, "fruit/chip/Apple");
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple"]);
    assert_eq!(focused(&rt), "fruit/chip/Apple(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(
        focused(&rt),
        "fruit(ring)",
        "the field comes after the chips"
    );
}

#[test]
fn a_focused_chip_the_app_removes_gives_focus_to_the_field() {
    let mut rt = multiple(&["Apple", "Cherry"], None);
    focus(&mut rt, "fruit/chip/Cherry");
    rt.update(|s, tx| fruit().set_values(s, ["Apple"], tx).unwrap());
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple"]);
    assert_eq!(focused(&rt), "fruit(ring)");
    assert_eq!(rt.state.log, Vec::<String>::new(), "the app's own change");
}

#[test]
fn at_the_maximum_every_option_holding_no_value_reads_disabled_and_adds_nothing() {
    let mut rt = multiple(&["Apple"], Some(2));
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    click(&mut rt, "fruit/row/Banana");
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple", "Banana"]);
    let disabled = |rt: &Runtime<App>, name: &str| {
        states(&node(rt, &format!("fruit/row/{name}"))).contains(&"disabled")
    };
    for (name, reads) in [
        ("Apple", false),
        ("Apricot", true),
        ("Banana", false),
        ("Blueberry", true),
        ("Cherry", true),
    ] {
        assert_eq!(disabled(&rt, name), reads, "{name}");
    }
    click(&mut rt, "fruit/row/Cherry");
    settle(&mut rt);
    assert_eq!(values(&rt), ["Apple", "Banana"]);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Cherry"));
    plain(&mut rt, Key::Up);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Blueberry"),
        "the arrows reach an option the maximum blocks"
    );
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Cherry"));
    plain(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Apple"),
        "it wraps"
    );
    rt.update(|s, tx| fruit().dispatch(s, Action::Remove("Banana"), tx));
    settle(&mut rt);
    assert!(!disabled(&rt, "Cherry"));
}

#[test]
fn an_assistive_click_toggles_its_option_and_leaves_enter_on_the_highlighted_one() {
    let mut rt = multiple(&["Banana"], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Apple"));
    assert!(rt.accessibility_action("fruit/row/Cherry", Ak::Click, None));
    settle(&mut rt);
    assert_eq!(values(&rt), ["Banana", "Cherry"]);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Apple"),
        "the highlight stays where it was, as vercel's"
    );
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Banana", "Cherry", "Apple"]);
}

#[test]
fn a_press_where_the_pointer_rests_leaves_the_highlight_to_the_next_enter() {
    let mut rt = multiple(&[], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    hover(&mut rt, "fruit/row/Cherry");
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Cherry"));
    plain(&mut rt, Key::Up);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Blueberry"));
    let (x, y) = center(&rt, "fruit/row/Cherry");
    rt.pointer_down(x, y);
    settle(&mut rt);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Blueberry"));
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry"]);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Blueberry"),
        "the pointer did not move, so vercel's highlight stays"
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(values(&rt), ["Cherry", "Blueberry"]);

    rt.pointer_move(x, y + 1.0);
    rt.frame(FRAME);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Cherry"),
        "a move highlights again"
    );
}

#[test]
fn a_key_while_a_press_is_held_still_leaves_its_highlight_to_the_next_enter() {
    let mut rt = multiple(&[], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    hover(&mut rt, "fruit/row/Cherry");
    plain(&mut rt, Key::Up);
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Blueberry"));
    let (x, y) = center(&rt, "fruit/row/Cherry");
    rt.pointer_down(x, y);
    settle(&mut rt);
    let up = KeyEvent {
        key: Key::Up,
        mods: Mods::default(),
    };
    rt.key_with(up, rune::PhysicalKeyCode::ArrowUp, None);
    settle(&mut rt);
    assert!(rt.pressing());
    assert_eq!(highlighted(&rt, "fruit").as_deref(), Some("Banana"));
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry"]);
    assert_eq!(
        highlighted(&rt, "fruit").as_deref(),
        Some("Banana"),
        "the pointer did not move, so the key's highlight stays"
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(values(&rt), ["Cherry", "Banana"]);
}

#[test]
fn a_move_back_to_where_a_press_went_down_highlights_what_is_there() {
    for released_off_the_list in [false, true] {
        let case = format!("released off the list: {released_off_the_list}");
        let mut rt = multiple(&[], None);
        focus(&mut rt, "fruit");
        plain(&mut rt, Key::Down);
        let (x, y) = center(&rt, "fruit/row/Cherry");
        let (away_x, away_y) = center(&rt, "before");
        rt.pointer_down(x, y);
        rt.frame(FRAME);
        if released_off_the_list {
            rt.pointer_move(away_x, away_y);
            rt.frame(FRAME);
            rt.pointer_up(away_x, away_y);
            settle(&mut rt);
        } else {
            rt.pointer_up(x, y);
            settle(&mut rt);
            rt.pointer_move(away_x, away_y);
            settle(&mut rt);
        }
        let chosen: &[&str] = if released_off_the_list {
            &[]
        } else {
            &["Cherry"]
        };
        assert_eq!(values(&rt), chosen, "{case}");
        assert!(is_open(&rt, "fruit"), "{case}");
        assert_eq!(
            highlighted(&rt, "fruit").as_deref(),
            Some("Apple"),
            "{case}"
        );
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        assert_eq!(
            highlighted(&rt, "fruit").as_deref(),
            Some("Cherry"),
            "{case}: the pointer moved there, as vercel's pointermove"
        );
        plain(&mut rt, Key::Enter);
        let toggled: &[&str] = if released_off_the_list {
            &["Cherry"]
        } else {
            &[]
        };
        assert_eq!(values(&rt), toggled, "{case}");
    }
}

#[test]
fn the_kits_own_move_and_hover_handlers_on_its_list_still_run() {
    let mut rt = multiple(&[], None);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    let (away_x, away_y) = center(&rt, "before");
    for row in ["fruit/row/Apple", "fruit/row/Banana"] {
        let (x, y) = center(&rt, row);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
    }
    rt.pointer_move(away_x, away_y);
    rt.frame(FRAME);
    assert_eq!(rt.state.surface_moves, 2);
    assert_eq!(rt.state.surface_hover, [true, false]);
}

#[test]
fn enter_on_a_typed_label_adds_it_and_enter_again_leaves_it() {
    let mut rt = multiple(&[], None);
    focus(&mut rt, "fruit");
    typed(&mut rt, "apple");
    settle(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(values(&rt), ["Apple"]);
    assert_eq!(highlighted(&rt, "fruit"), None, "nothing was highlighted");
    plain(&mut rt, Key::Enter);
    assert_eq!(values(&rt), ["Apple"]);
}

#[test]
fn emptying_the_text_says_no_count() {
    let mut rt = multiple(&["Cherry"], None);
    focus(&mut rt, "fruit");
    typed(&mut rt, "b");
    settle(&mut rt);
    assert_eq!(announced(&rt), "2 results");
    plain(&mut rt, Key::Backspace);
    settle(&mut rt);
    assert_eq!(shown(&rt), "");
    assert_eq!(options(&rt, "fruit").len(), 5);
    assert_eq!(
        announced(&rt),
        "2 results",
        "as vercel's says none for an empty field"
    );
}

#[test]
fn a_press_between_the_chips_focuses_the_field_and_leaves_the_list_as_it_was() {
    let mut rt = multiple(&["Banana", "Cherry"], None);
    focus(&mut rt, "before");
    let [x, _, w, _] = rect(&rt, "fruit/chip/Banana");
    let [next, ..] = rect(&rt, "fruit/chip/Cherry");
    let (gap, y) = center(&rt, "fruit/chips");
    assert!(x + w < gap && gap < next, "a press in the gap: {gap}");
    rt.pointer_down(gap, y);
    settle(&mut rt);
    assert_eq!(
        focused(&rt),
        "fruit",
        "on the way down, as vercel's chips focus the input"
    );
    rt.pointer_up(gap, y);
    settle(&mut rt);
    assert_eq!(focused(&rt), "fruit");
    assert!(!is_open(&rt, "fruit"), "and open nothing");

    plain(&mut rt, Key::Down);
    rt.pointer_down(gap, y);
    rt.pointer_up(gap, y);
    settle(&mut rt);
    assert_eq!(focused(&rt), "fruit");
    assert!(is_open(&rt, "fruit"), "an open list stays open");
}

#[test]
fn the_toolbar_names_no_action_and_an_assistive_click_on_it_does_nothing() {
    let mut rt = multiple(&["Banana", "Cherry"], None);
    focus(&mut rt, "before");
    let tree = rt.accessibility_tree();
    let toolbar = (tree.nodes.iter())
        .find_map(|(_, node)| (node.author_id() == Some("fruit/chips")).then_some(node))
        .expect("the toolbar reads");
    assert!(
        !toolbar.supports_action(Ak::Click),
        "a named group of controls, as vercel's acts on pointer down only"
    );
    assert!(!rt.accessibility_action("fruit/chips", Ak::Click, None));
    settle(&mut rt);
    assert_eq!(focused(&rt), "before(ring)");
    assert!(!is_open(&rt, "fruit"));
}

#[test]
fn a_remove_button_is_no_tab_stop_whatever_its_visuals_set() {
    let mut rt = multiple(&["Banana", "Cherry"], None);
    rt.update(|s, _| s.focusable_remove = true);
    settle(&mut rt);
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(rt.accessibility_action("fruit/chip-remove/Banana", Ak::Click, None));
    settle(&mut rt);
    assert_eq!(values(&rt), ["Cherry"]);
    click(&mut rt, "fruit/chip-remove/Cherry");
    settle(&mut rt);
    assert_eq!(values(&rt), Vec::<&str>::new());
    assert_eq!(focused(&rt), "fruit");
}

#[test]
fn a_value_the_app_sets_keeps_the_text_typed_in_the_same_frame_filtering() {
    for set_values in [false, true] {
        let mut rt = multiple(&["Cherry"], None);
        focus(&mut rt, "fruit");
        plain(&mut rt, Key::Down);
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Text("b".into()),
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        assert_eq!(
            rt.state.fruit.filter_query(),
            "",
            "the edit waits for the poll"
        );
        rt.update(|s, tx| match set_values {
            true => fruit().set_values(s, ["Apple"], tx).unwrap(),
            false => fruit().set_value(s, Value::Option("Apple"), tx).unwrap(),
        });
        settle(&mut rt);
        assert_eq!(values(&rt), ["Apple"], "set_values: {set_values}");
        assert_eq!(shown(&rt), "b", "set_values: {set_values}");
        assert_eq!(
            rt.state.fruit.filter_query(),
            "b",
            "set_values: {set_values}"
        );
        assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    }

    let mut rt = multiple(&["Banana"], None);
    focus(&mut rt, "fruit");
    typed(&mut rt, "b");
    settle(&mut rt);
    let mut set = None;
    rt.update(|s, tx| set = Some(fruit().set_value(s, Value::Option("Durian"), tx)));
    settle(&mut rt);
    assert_eq!(set, Some(Ok(())), "a multiple combobox takes any key");
    assert_eq!(values(&rt), ["Durian"]);
    assert_eq!(
        chips(&rt),
        ["Durian"],
        "named by the key until a row names it"
    );
    assert_eq!(shown(&rt), "b");
}
