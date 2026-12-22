use rune::{
    Align, Color, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Side, Transition, Tx, col, el,
};

const FRAME: f64 = 1.0 / 60.0;
const ITEMS: [&str; 4] = ["Copy", "Cut", "Paste", "Delete"];

/// How the disabled item is disabled.
#[derive(Clone, Copy, Default)]
enum Disable {
    /// `aria_disabled(true)` after `focusable(true)`.
    #[default]
    Aria,
    /// `disabled(true)` before `focusable(true)`.
    Before,
    /// `disabled(true)` after `focusable(true)`.
    After,
}

#[derive(Default)]
struct S {
    open: bool,
    listbox: bool,
    selected: Option<usize>,
    autofocus: Option<usize>,
    disabled: Option<usize>,
    disable: Disable,
    focus_after_on_pick: bool,
    focus_on_open: Option<&'static str>,
    empty: bool,
    surface_focusable: bool,
    zero_height: bool,
    consumes_keys: bool,
    page_down_focuses: Option<&'static str>,
    stays_open: bool,
    picks: Vec<usize>,
    presses_by_keys: Vec<bool>,
    dismissed_by_keys: Vec<bool>,
    popup_keys: Vec<String>,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let trigger = el()
        .key("t")
        .role(if s.listbox { "combobox" } else { "button" })
        .label("T")
        .focusable(true)
        .expanded(s.open)
        .size(80.0, 20.0)
        .on_key(|s: &mut S, ev: &KeyEvent, _| {
            let alt_down = ev.mods.alt && ev.key == Key::Down;
            if alt_down {
                s.open = true;
            }
            alt_down
        })
        .on_press(|s: &mut S, tx: &mut Tx| {
            s.presses_by_keys.push(tx.by_keys());
            s.open = !s.open;
            if let Some(key) = s.focus_on_open {
                tx.focus(key, tx.by_keys());
            }
        });
    let button = |key: &str| {
        el().key(key)
            .role("button")
            .label(key)
            .focusable(true)
            .size(80.0, 20.0)
    };
    let root = col()
        .w_full()
        .h_full()
        .child(button("before"))
        .child(trigger)
        .child(button("after"));
    if !s.open {
        return root;
    }
    let (role, item_role) = if s.listbox {
        ("listbox", "option")
    } else {
        ("menu", "menuitem")
    };
    let popup = col()
        .key("pop")
        .role(role)
        .labelled_by("t")
        .focus_group()
        .size(80.0, if s.zero_height { 0.0 } else { 80.0 })
        .anchored_fit("t", Side::Bottom, Align::Start, 4.0)
        .transition(Transition::none())
        .on_key(|s: &mut S, ev: &KeyEvent, tx| match ev.key {
            Key::Tab => {
                s.open = false;
                tx.return_focus("t", true);
                tx.send_key(KeyEvent {
                    key: Key::Tab,
                    mods: ev.mods,
                });
                true
            }
            Key::Escape => {
                s.open = false;
                true
            }
            _ => {
                s.popup_keys.push(format!("{:?}", ev.key));
                if ev.key == Key::PageDown
                    && let Some(key) = s.page_down_focuses
                {
                    tx.focus(key, true);
                }
                s.consumes_keys
            }
        })
        .modal_tx(true, |s: &mut S, tx: &mut Tx| {
            s.dismissed_by_keys.push(tx.by_keys());
            s.open = false;
        });
    let popup = if s.surface_focusable {
        popup.focusable(true).tab_index(-1)
    } else {
        popup
    };
    let items = ITEMS.iter().enumerate().map(|(i, name)| {
        let item = el()
            .key(format!("i{i}"))
            .role(item_role)
            .label(*name)
            .size(80.0, 20.0);
        let item = if s.disabled == Some(i) {
            match s.disable {
                Disable::Aria => item.focusable(true).aria_disabled(true),
                Disable::Before => item.disabled(true).focusable(true),
                Disable::After => item.focusable(true).disabled(true),
            }
        } else {
            item.focusable(true)
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    s.picks.push(i);
                    s.open = s.stays_open;
                    if s.focus_after_on_pick {
                        tx.focus("after", true);
                    }
                })
        };
        let item = item
            .focus_selected(s.listbox && s.selected == Some(i))
            .focus_highlight(Color::TRANSPARENT);
        if s.autofocus == Some(i) {
            item.autofocus()
        } else {
            item
        }
    });
    root.child(popup.children(items.take(if s.empty { 0 } else { ITEMS.len() })))
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (400.0, 300.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("t", true));
    rt.frame(FRAME);
    rt
}

fn key(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
}

fn plain(rt: &mut Runtime<S>, k: Key) {
    key(rt, k, Mods::default());
}

fn space(rt: &mut Runtime<S>) {
    plain(rt, Key::Text(" ".into()));
}

fn focused(rt: &Runtime<S>) -> String {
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

fn click(rt: &mut Runtime<S>, key: &str) {
    let r = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap()
        .rect;
    rt.pointer_down(r[0] + 3.0, r[1] + 3.0);
    rt.pointer_up(r[0] + 3.0, r[1] + 3.0);
    rt.frame(FRAME);
}

fn node<'a>(v: &'a rune::rune_json::Value, key: &str) -> Option<&'a rune::rune_json::Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| node(c, key))
}

#[test]
fn aria_disabled_keeps_a_menu_item_in_the_arrow_order() {
    let mut rt = runtime(S {
        disabled: Some(1),
        disable: Disable::Aria,
        ..S::default()
    });
    space(&mut rt);
    assert_eq!(focused(&rt), "i0(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "i1(ring)", "the disabled item takes focus");
    let tree = rt.accessibility_json();
    let states = node(&tree, "i1").unwrap()["states"].to_string();
    assert!(
        states.contains("focused") && states.contains("disabled"),
        "{states}"
    );
    plain(&mut rt, Key::Enter);
    space(&mut rt);
    assert!(
        rt.state.open && rt.state.picks.is_empty(),
        "Enter and Space press nothing on it"
    );
    plain(&mut rt, Key::Home);
    plain(&mut rt, Key::Text("c".into()));
    assert_eq!(focused(&rt), "i1(ring)", "type-select cycles into it");
}

#[test]
fn disabled_drops_a_menu_item_from_the_arrow_order_before_or_after_focusable() {
    // Order-independent since anomalyco/rune#2132.
    for disable in [Disable::Before, Disable::After] {
        let mut rt = runtime(S {
            disabled: Some(1),
            disable,
            ..S::default()
        });
        space(&mut rt);
        plain(&mut rt, Key::Down);
        assert_eq!(focused(&rt), "i2(ring)");
    }
}

#[test]
fn autofocus_beats_focus_selected_as_a_modal_opens() {
    let mut rt = runtime(S {
        listbox: true,
        selected: Some(1),
        autofocus: Some(3),
        ..S::default()
    });
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "i3(ring)");
    plain(&mut rt, Key::Escape);
    rt.state.autofocus = None;
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "i1(ring)",
        "without autofocus, the selected item"
    );
}

#[test]
fn focus_asked_by_the_opening_change_beats_the_modals_initial_focus() {
    for (ask, lands) in [("i2", "i2(ring)"), ("pop", "pop(ring)")] {
        let mut rt = runtime(S {
            listbox: true,
            selected: Some(1),
            focus_on_open: Some(ask),
            surface_focusable: true,
            ..S::default()
        });
        space(&mut rt);
        assert_eq!(focused(&rt), lands, "the element is mounted by that change");
        plain(&mut rt, Key::Escape);
        assert_eq!(focused(&rt), "t(ring)", "and closing still returns focus");
    }
}

#[test]
fn an_open_listbox_modal_keeps_its_trigger_readable_and_inert() {
    // Since anomalyco/rune#2076.
    let mut rt = runtime(S {
        listbox: true,
        ..S::default()
    });
    plain(&mut rt, Key::Down);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "pop").is_some());
    let trigger = node(&tree, "t").expect("the trigger stays in the tree");
    assert!(
        trigger["states"].to_string().contains("expanded"),
        "{trigger}"
    );
    assert!(
        trigger.get("actions").is_none(),
        "and takes no action: {trigger}"
    );
    plain(&mut rt, Key::Escape);
    let tree = rt.accessibility_json();
    let states = node(&tree, "t").unwrap()["states"].to_string();
    assert!(states.contains("collapsed"), "{states}");
}

#[test]
fn labelled_by_names_the_popup_from_its_trigger() {
    let mut rt = runtime(S::default());
    space(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "t").is_some());
    assert_eq!(node(&tree, "pop").unwrap()["name"], "T", "{tree:#}");
}

#[test]
fn return_focus_and_send_key_tab_move_past_the_trigger() {
    for (shift, to) in [(false, "after(ring)"), (true, "before(ring)")] {
        let mut rt = runtime(S {
            listbox: true,
            ..S::default()
        });
        plain(&mut rt, Key::Down);
        key(
            &mut rt,
            Key::Tab,
            Mods {
                shift,
                ..Mods::default()
            },
        );
        rt.frame(FRAME);
        assert_eq!(focused(&rt), to, "shift={shift}");
        assert!(!rt.state.open);
    }
}

#[test]
fn a_pick_that_focuses_elsewhere_keeps_focus_there() {
    let mut rt = runtime(S {
        focus_after_on_pick: true,
        ..S::default()
    });
    space(&mut rt);
    plain(&mut rt, Key::Enter);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn escape_returns_focus_to_the_trigger_with_the_ring_after_a_keyboard_open() {
    let mut rt = runtime(S::default());
    plain(&mut rt, Key::Down);
    assert!(
        !rt.state.open,
        "core opens a `button` trigger on Space only: Down is the adapter's"
    );
    space(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "t(ring)");
}

#[test]
fn alt_down_reaches_the_trigger_and_by_keys_tells_keys_from_pointer() {
    let mut rt = runtime(S {
        listbox: true,
        selected: Some(2),
        ..S::default()
    });
    key(
        &mut rt,
        Key::Down,
        Mods {
            alt: true,
            ..Mods::default()
        },
    );
    assert_eq!(
        focused(&rt),
        "i2(ring)",
        "core ignores Alt; the trigger's on_key opened it"
    );
    plain(&mut rt, Key::Escape);
    space(&mut rt);
    plain(&mut rt, Key::Escape);
    click(&mut rt, "t");
    assert_eq!(rt.state.presses_by_keys, [true, false]);
}

#[test]
fn a_pointer_open_shows_the_highlight_in_place_on_the_first_arrow() {
    let mut rt = runtime(S::default());
    click(&mut rt, "t");
    assert_eq!(focused(&rt), "i0", "no ring after a pointer open");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "i0(ring)");
    plain(&mut rt, Key::Escape);
    assert_eq!(
        focused(&rt),
        "t",
        "a pointer-opened menu hands focus back without a ring"
    );
    click(&mut rt, "t");
    plain(&mut rt, Key::Up);
    assert_eq!(focused(&rt), "i3(ring)", "Up from nothing is the last item");
}

#[test]
fn an_outside_press_closes_and_reaches_nothing() {
    let mut rt = runtime(S::default());
    space(&mut rt);
    click(&mut rt, "t");
    assert!(
        !rt.state.open,
        "the open trigger's press dismissed the modal"
    );
    assert_eq!(
        rt.state.presses_by_keys,
        [true],
        "and never reached the trigger"
    );
}

#[test]
fn transition_none_unmounts_within_the_frame() {
    let mut rt = runtime(S::default());
    space(&mut rt);
    plain(&mut rt, Key::Escape);
    assert!(rt.elements().iter().all(|e| !e.exiting));
}

#[test]
fn a_key_the_popup_consumes_reaches_neither_core_navigation_nor_a_row_press() {
    let mut rt = runtime(S {
        consumes_keys: true,
        page_down_focuses: Some("i3"),
        ..S::default()
    });
    space(&mut rt);
    for k in [Key::Down, Key::End, Key::Text("p".into()), Key::Enter] {
        plain(&mut rt, k);
    }
    space(&mut rt);
    assert_eq!(focused(&rt), "i0(ring)", "core moved nothing");
    assert!(
        rt.state.open && rt.state.picks.is_empty(),
        "and pressed nothing"
    );
    assert_eq!(
        rt.state.popup_keys,
        ["Down", "End", "Text(\"p\")", "Enter", "Text(\" \")"]
    );
    plain(&mut rt, Key::PageDown);
    assert_eq!(
        focused(&rt),
        "i3(ring)",
        "the handler moves real focus itself"
    );
}

#[test]
fn escape_with_no_focusable_element_reaches_the_popups_on_key_and_a_press_reaches_dismiss() {
    let mut rt = runtime(S {
        empty: true,
        ..S::default()
    });
    space(&mut rt);
    plain(&mut rt, Key::Escape);
    assert!(!rt.state.open);
    assert!(
        rt.state.dismissed_by_keys.is_empty(),
        "the popup's on_key took it: a modal hears keys with nothing in it to focus"
    );
    space(&mut rt);
    click(&mut rt, "after");
    assert_eq!(rt.state.dismissed_by_keys, [false]);
}

#[test]
fn a_focusable_surface_takes_focus_in_an_empty_modal_and_sees_its_keys() {
    let mut rt = runtime(S {
        empty: true,
        surface_focusable: true,
        ..S::default()
    });
    space(&mut rt);
    assert_eq!(focused(&rt), "pop(ring)");
    plain(&mut rt, Key::Tab);
    rt.frame(FRAME);
    assert_eq!(
        focused(&rt),
        "after(ring)",
        "so Tab still closes and moves on"
    );
    assert!(rt.state.dismissed_by_keys.is_empty());
}

#[test]
fn a_press_inside_a_focusable_surface_still_presses_and_focuses_the_row() {
    let mut rt = runtime(S {
        surface_focusable: true,
        consumes_keys: true,
        stays_open: true,
        ..S::default()
    });
    space(&mut rt);
    click(&mut rt, "i2");
    assert_eq!(rt.state.picks, [2]);
    assert_eq!(focused(&rt), "i2", "the row, not the surface around it");
    let r = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("i1"))
        .unwrap()
        .rect;
    rt.pointer_move(r[0] + 3.0, r[1] + 3.0);
    rt.frame(FRAME);
    assert_eq!(
        focused(&rt),
        "i1",
        "a `focus_highlight` row takes focus as the pointer moves over it"
    );
}

#[test]
fn a_focusable_surface_with_no_area_gets_no_keys() {
    let mut rt = runtime(S {
        empty: true,
        surface_focusable: true,
        zero_height: true,
        ..S::default()
    });
    space(&mut rt);
    plain(&mut rt, Key::Tab);
    rt.frame(FRAME);
    assert!(
        rt.state.open,
        "Tab stays trapped: the popup's on_key never ran"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(
        rt.state.dismissed_by_keys,
        [true],
        "Escape still reaches core's dismiss"
    );
}
