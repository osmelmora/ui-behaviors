use crate::common;

use common::drive::{FRAME, SHIFT, click, focus, focused, node, plain, space, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, Tx, col, el, row};

const NAMES: [&str; 4] = ["Alpha", "Beta", "Gamma", "Delta"];

#[derive(Default)]
struct Radios {
    selected: usize,
    checked: Option<usize>,
    disabled: Vec<usize>,
    removed: Vec<usize>,
    focus_return: bool,
    web_focus: bool,
    around: Around,
    presses: Vec<String>,
    by_keys: Vec<bool>,
    app_keys: Vec<String>,
    default_presses: usize,
}

/// A focusable element around the group, or none.
#[derive(Default, Clone, Copy)]
enum Around {
    #[default]
    Nothing,
    Scroller,
    KeyOwner,
}

fn radio(s: &Radios, i: usize) -> El {
    let name = NAMES[i];
    let radio = el()
        .key(name)
        .role("radio")
        .label(name)
        .size(60.0, 24.0)
        .checked(s.checked == Some(i))
        .position_in_set(i + 1, NAMES.len());
    if s.disabled.contains(&i) {
        return radio.disabled(true);
    }
    let radio = radio
        .focusable(true)
        .focus_selected(s.selected == i)
        .on_key(|_: &mut Radios, _: &KeyEvent, _: &mut Tx| false)
        .on_press(move |s: &mut Radios, tx: &mut Tx| {
            s.presses.push(name.into());
            s.by_keys.push(tx.by_keys());
        });
    match s.focus_return {
        true => radio.focus_return("group"),
        false => radio,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut Radios, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Radios, cx: &mut Cx<Radios>) -> El {
    if s.web_focus {
        cx.web_focus();
    }
    let group = row()
        .key("group")
        .role("radiogroup")
        .label("Speed")
        .required(true)
        .orientation(rune::Orientation::Horizontal)
        .focus_group()
        .children(
            (0..NAMES.len())
                .filter(|i| !s.removed.contains(i))
                .map(|i| radio(s, i)),
        );
    let around = col().key("around").focusable(true).size(300.0, 40.0);
    let group = match s.around {
        Around::Nothing => group,
        Around::Scroller => around.scroll(ScrollSpec::default()).child(group),
        Around::KeyOwner => around
            .on_key(|_: &mut Radios, _: &KeyEvent, _: &mut Tx| false)
            .child(group),
    };
    col()
        .child(stop("before"))
        .child(group)
        .child(stop("after"))
        .child(
            el().key("default")
                .role("button")
                .label("Default")
                .size(60.0, 24.0)
                .default_button()
                .on_press(|s: &mut Radios| s.default_presses += 1),
        )
        .on_key(|s: &mut Radios, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?}", ev.key));
            false
        })
}

fn runtime(s: Radios) -> Runtime<Radios> {
    let mut rt = Runtime::new(s, view, (480.0, 240.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn walk(rt: &mut Runtime<Radios>, shift: bool, n: usize) -> Vec<String> {
    let mods = if shift { SHIFT } else { Mods::default() };
    (0..n)
        .map(|_| {
            common::drive::key(rt, Key::Tab, mods);
            focused(rt)
        })
        .collect()
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn a_radio_group_moves_on_home_and_end_and_presses_the_radio_it_lands_on() {
    let mut rt = runtime(Radios {
        selected: 1,
        disabled: vec![3],
        ..Radios::default()
    });
    focus(&mut rt, "Beta");
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "Gamma(ring)", "End skips the disabled Delta");
    plain(&mut rt, Key::Home);
    assert_eq!(focused(&rt), "Alpha(ring)");
    assert_eq!(rt.state.presses, ["Gamma", "Alpha"]);
    assert_eq!(
        rt.state.app_keys,
        ["End", "Home"],
        "the app's own handler sees each first and passes it"
    );
}

#[test]
fn tab_enters_on_the_selected_radio_else_the_first_enabled_one_and_skips_a_group_with_none() {
    let mut rt = runtime(Radios {
        selected: 2,
        ..Radios::default()
    });
    focus(&mut rt, "before");
    assert_eq!(walk(&mut rt, false, 2), ["Gamma(ring)", "after(ring)"]);
    assert_eq!(walk(&mut rt, true, 2), ["Gamma(ring)", "before(ring)"]);

    let mut rt = runtime(Radios {
        selected: 2,
        disabled: vec![0, 2],
        ..Radios::default()
    });
    focus(&mut rt, "before");
    assert_eq!(
        walk(&mut rt, false, 1),
        ["Beta(ring)"],
        "the selected radio is disabled"
    );

    let mut rt = runtime(Radios {
        disabled: vec![0, 1, 2, 3],
        ..Radios::default()
    });
    focus(&mut rt, "before");
    assert_eq!(walk(&mut rt, false, 1), ["after(ring)"]);
}

#[test]
fn tab_and_shift_tab_leave_the_group_from_a_focused_radio_that_is_not_selected() {
    for (shift, out) in [(false, "after(ring)"), (true, "before(ring)")] {
        let mut rt = runtime(Radios {
            selected: 3,
            ..Radios::default()
        });
        focus(&mut rt, "Alpha");
        assert_eq!(walk(&mut rt, shift, 1), [out]);
    }
}

#[test]
fn a_radio_reads_its_own_checked_state_and_focus_selected_adds_no_state() {
    let rt = runtime(Radios {
        selected: 0,
        checked: Some(2),
        disabled: vec![2],
        ..Radios::default()
    });
    let group = node(&rt, "group");
    assert_eq!(
        (
            group["role"].as_str(),
            group["name"].as_str(),
            group["setSize"].as_u64(),
            group["orientation"].as_str(),
            states(&group),
        ),
        (
            Some("radio-group"),
            Some("Speed"),
            Some(4),
            Some("horizontal"),
            vec!["required"]
        )
    );
    let read = |key: &str| {
        let radio = node(&rt, key);
        (
            radio["role"].as_str().map(str::to_owned),
            radio["name"].as_str().map(str::to_owned),
            radio["position"].as_u64(),
            states(&radio).into_iter().map(str::to_owned).collect(),
            actions(&radio).into_iter().map(str::to_owned).collect(),
        )
    };
    let expected = |name: &str, position: u64, states: &[&str], actions: &[&str]| {
        (
            Some("radio-button".to_owned()),
            Some(name.to_owned()),
            Some(position),
            states.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            actions.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        read("Alpha"),
        expected("Alpha", 1, &["unchecked"], &["click", "focus"]),
        "focus_selected reads neither as checked nor as selected"
    );
    assert_eq!(
        read("Gamma"),
        expected("Gamma", 3, &["disabled", "checked"], &[]),
        "a disabled radio offers no action"
    );
}

#[test]
fn a_pointer_press_on_a_disabled_radio_focuses_a_focusable_ancestor_that_scrolls_or_owns_keys() {
    for (around, focus_after) in [
        (Around::Nothing, ""),
        (Around::Scroller, "around"),
        (Around::KeyOwner, "around"),
    ] {
        let mut rt = runtime(Radios {
            disabled: vec![1],
            around,
            ..Radios::default()
        });
        focus(&mut rt, "Alpha");
        click(&mut rt, "Beta");
        assert!(rt.state.presses.is_empty());
        assert_eq!(focused(&rt), focus_after);
    }
}

fn remove_focused_alpha(focus_return: bool) -> String {
    let mut rt = runtime(Radios {
        selected: 2,
        focus_return,
        ..Radios::default()
    });
    focus(&mut rt, "Alpha");
    rt.update(|s, _| s.removed = vec![0]);
    common::drive::settle(&mut rt);
    focused(&rt)
}

#[test]
fn focus_return_moves_focus_from_a_removed_radio_to_the_groups_selected_radio() {
    assert_eq!(
        remove_focused_alpha(true),
        "Gamma(ring)",
        "the selected radio, Gamma, over the first one, Beta"
    );
    assert_ne!(remove_focused_alpha(false), "Gamma(ring)");
}

#[test]
fn under_web_focus_enter_presses_the_focused_radio_by_keys_and_no_default_button() {
    for full_keyboard_access in [true, false] {
        let mut rt = runtime(Radios {
            web_focus: true,
            ..Radios::default()
        });
        rt.set_full_keyboard_access(full_keyboard_access);
        focus(&mut rt, "Beta");
        plain(&mut rt, Key::Enter);
        click(&mut rt, "Gamma");
        rt.accessibility_action("Delta", Ak::Click, None);
        rt.frame(FRAME);
        assert_eq!(rt.state.presses, ["Beta", "Gamma", "Delta"]);
        assert_eq!(
            rt.state.by_keys,
            [true, false, false],
            "only the press Enter brought is by keys"
        );
        assert_eq!(rt.state.default_presses, 0);
        assert_eq!(
            rt.state.app_keys,
            ["Enter"],
            "the app's own handler sees Enter before Rune presses the radio"
        );
    }
}

#[test]
fn enter_on_a_radio_presses_the_default_button_and_space_presses_the_radio() {
    let mut rt = runtime(Radios::default());
    focus(&mut rt, "Beta");
    plain(&mut rt, Key::Enter);
    assert_eq!((rt.state.presses.len(), rt.state.default_presses), (0, 1));
    space(&mut rt);
    assert_eq!(rt.state.presses, ["Beta"]);
}

#[test]
fn typed_text_and_the_page_keys_on_a_radio_reach_the_app_and_move_nothing() {
    let mut rt = runtime(Radios::default());
    focus(&mut rt, "Alpha");
    for key in [
        Key::Text("g".into()),
        Key::Text("G".into()),
        Key::PageDown,
        Key::PageUp,
    ] {
        plain(&mut rt, key);
        assert_eq!(focused(&rt), "Alpha(ring)");
    }
    assert!(rt.state.presses.is_empty());
    assert_eq!(
        rt.state.app_keys,
        ["Text(\"g\")", "Text(\"G\")", "PageDown", "PageUp"]
    );
}
