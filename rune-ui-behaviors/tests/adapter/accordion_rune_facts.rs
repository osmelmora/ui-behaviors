use crate::common;

use common::drive::{FRAME, center, focus, focused, node, states};
use rune::accesskit::Action as Ak;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};

#[derive(Clone, Copy, Default, PartialEq)]
enum Closed {
    #[default]
    Unmounted,
    Hidden,
}

#[derive(Default)]
struct S {
    open: bool,
    closed: Closed,
    disabled: bool,
    keyed_wrappers: bool,
    returns_focus: bool,
    first_open: bool,
    presses: usize,
    default_presses: usize,
}

fn section(s: &S, name: &'static str, open: bool, button: El) -> Vec<El> {
    let heading = el().role("heading").level(3).child(button);
    let heading = match s.keyed_wrappers {
        true => heading.key(format!("h-{name}")),
        false => heading,
    };
    let panel = col()
        .key(format!("p-{name}"))
        .role("region")
        .labelled_by(format!("b-{name}"))
        .child(text("Words"))
        .child(
            el().key(format!("in-{name}"))
                .role("button")
                .label("Inside")
                .focusable(true)
                .size(80.0, 24.0),
        );
    let panel = match s.returns_focus {
        true => panel.focus_return(format!("b-{name}")),
        false => panel,
    };
    let panel = match (open, s.closed) {
        (true, _) => Some(panel),
        (false, Closed::Hidden) => Some(panel.a11y_hidden()),
        (false, Closed::Unmounted) => None,
    };
    [Some(heading), panel].into_iter().flatten().collect()
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let first = el()
        .key("b-first")
        .role("button")
        .label("First")
        .focusable(true)
        .size(80.0, 24.0)
        .expanded(s.first_open);
    let button = el()
        .key("b-shipping")
        .role("button")
        .label("Shipping")
        .focusable(true)
        .size(80.0, 24.0)
        .expanded(s.open)
        .aria_disabled(s.disabled)
        .controls("p-shipping")
        .on_press(|s: &mut S, _: &mut Tx| {
            s.presses += 1;
            s.open = !s.open;
        });
    let after = el()
        .key("after")
        .role("button")
        .label("After")
        .focusable(true)
        .size(80.0, 24.0);
    let default = el()
        .key("default")
        .role("button")
        .label("default")
        .size(40.0, 20.0)
        .default_button()
        .on_press(|s: &mut S| s.default_presses += 1);
    col()
        .instant_changes()
        .children(section(s, "first", s.first_open, first))
        .children(section(s, "shipping", s.open, button))
        .child(after)
        .child(default)
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn frames(rt: &mut Runtime<S>) {
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn set(rt: &mut Runtime<S>, change: impl FnOnce(&mut S) + 'static) {
    rt.update(move |s, _| change(s));
    frames(rt);
}

fn controls(rt: &Runtime<S>) -> Vec<String> {
    node(rt, "b-shipping")["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn controls_names_its_panel_only_while_the_panel_is_mounted_and_shown() {
    for closed in [Closed::Unmounted, Closed::Hidden] {
        let mut rt = runtime(S {
            closed,
            ..S::default()
        });
        assert_eq!(
            controls(&rt),
            [] as [&str; 0],
            "a closed panel, unmounted or a11y_hidden, is no relation target"
        );
        set(&mut rt, |s| s.open = true);
        assert_eq!(controls(&rt), ["p-shipping"]);
        set(&mut rt, |s| s.open = false);
        assert_eq!(controls(&rt), [] as [&str; 0]);
    }
}

#[test]
fn a_heading_reads_its_level_and_holds_its_button() {
    let rt = runtime(S {
        keyed_wrappers: true,
        ..S::default()
    });
    let heading = node(&rt, "h-shipping");
    assert_eq!(heading["role"], "heading");
    assert_eq!(heading["level"], 3);
    assert_eq!(heading["children"][0]["key"], "b-shipping");
}

#[test]
fn an_expandable_button_reads_its_state_and_offers_the_action_that_turns_it() {
    let mut rt = runtime(S::default());
    let button = node(&rt, "b-shipping");
    assert_eq!(states(&button), ["collapsed"]);
    assert!(button["actions"].to_string().contains("\"expand\""));
    set(&mut rt, |s| s.open = true);
    let button = node(&rt, "b-shipping");
    assert_eq!(states(&button), ["expanded"]);
    assert!(button["actions"].to_string().contains("\"collapse\""));
}

#[test]
fn assistive_expand_and_collapse_run_the_press_only_when_they_turn_the_button() {
    let mut rt = runtime(S::default());
    for (action, presses, why) in [
        (Ak::Collapse, 0, "Collapse on a collapsed button"),
        (Ak::Expand, 1, "Expand on a collapsed button"),
        (Ak::Expand, 1, "Expand on an expanded button"),
        (Ak::Collapse, 2, "Collapse on an expanded button"),
    ] {
        rt.accessibility_action("b-shipping", action, None);
        frames(&mut rt);
        assert_eq!(rt.state.presses, presses, "{why}");
    }
    assert_eq!(focused(&rt), "", "no action moves focus");
}

#[test]
fn aria_disabled_withdraws_every_assistive_action_but_focus() {
    let mut rt = runtime(S {
        disabled: true,
        ..S::default()
    });
    let button = node(&rt, "b-shipping");
    assert_eq!(button["actions"].to_string(), "[\"focus\"]");
    for action in [Ak::Click, Ak::Expand] {
        rt.accessibility_action("b-shipping", action, None);
        frames(&mut rt);
    }
    assert_eq!(rt.state.presses, 0);
}

#[test]
fn a_pointer_press_focuses_on_the_way_down_and_presses_on_the_way_up() {
    let mut rt = runtime(S::default());
    let (x, y) = center(&rt, "b-shipping");
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!((rt.state.presses, focused(&rt)), (0, "b-shipping".into()));
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(rt.state.presses, 1);
}

#[test]
fn enter_or_space_with_a_modifier_presses_nothing() {
    let space = || Key::Text(" ".into());
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    for (mods, key) in [
        (shift, space()),
        (alt, space()),
        (cmd, Key::Command(' ')),
        (shift, Key::Enter),
        (alt, Key::Enter),
        (cmd, Key::Enter),
    ] {
        let mut rt = runtime(S::default());
        focus(&mut rt, "b-shipping");
        rt.key(KeyEvent {
            key: key.clone(),
            mods,
        });
        rt.key_up(KeyEvent {
            key: key.clone(),
            mods,
        });
        frames(&mut rt);
        assert_eq!(
            (rt.state.presses, rt.state.default_presses),
            (0, 0),
            "{mods:?} {key:?}"
        );
    }
}

#[test]
fn focus_stays_on_a_button_when_a_panel_above_unmounts_only_through_keyed_wrappers() {
    for keyed_wrappers in [true, false] {
        let mut rt = runtime(S {
            keyed_wrappers,
            first_open: true,
            ..S::default()
        });
        focus(&mut rt, "b-shipping");
        set(&mut rt, |s| s.first_open = false);
        assert_eq!(
            focused(&rt) == "b-shipping(ring)",
            keyed_wrappers,
            "keyed wrappers: {keyed_wrappers}, focus on {}",
            focused(&rt)
        );
    }
}

#[test]
fn focus_in_a_panel_that_unmounts_returns_to_its_button_only_through_focus_return() {
    for (returns_focus, lands) in [(true, "b-shipping(ring)"), (false, "after(ring)")] {
        let mut rt = runtime(S {
            open: true,
            returns_focus,
            ..S::default()
        });
        focus(&mut rt, "in-shipping");
        set(&mut rt, |s| s.open = false);
        assert_eq!(focused(&rt), lands, "focus_return: {returns_focus}");
    }
}
