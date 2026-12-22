use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};

#[derive(Default)]
struct S {
    seen: Vec<String>,
    focused_in_handler: Vec<Option<String>>,
    presses: Vec<(usize, bool)>,
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn states(v: &Value) -> Vec<String> {
    v["states"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn key(rt: &mut Runtime<S>, key: Key, shift: bool) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 60.0);
}

fn focused(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn virtual_view(_: &S, _: &mut Cx<S>) -> El {
    let after = el()
        .key("after")
        .size(8.0, 8.0)
        .focusable(true)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false);
    col()
        .child(
            col()
                .key("list")
                .role("listbox")
                .label("Fruit")
                .focusable(true)
                .focus_group()
                .active_descendant("r1")
                .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                    if ev.key == Key::Tab {
                        return false;
                    }
                    s.seen.push(format!("{:?}", ev.key));
                    true
                })
                .children((0..3).map(|i| {
                    el().key(format!("r{i}"))
                        .role("option")
                        .label(format!("Row {i}"))
                        .focus_selected(i == 1)
                        .child(text(format!("Row {i}")))
                })),
        )
        .child(after)
}

#[test]
fn virtual_shape_is_one_tab_stop_owns_its_keys_and_reports_unselected_rows() {
    let mut rt = Runtime::new(S::default(), virtual_view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    key(&mut rt, Key::Tab, false);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("list"),
        "Tab lands on the listbox itself"
    );
    key(&mut rt, Key::Down, false);
    key(&mut rt, Key::Text("r".into()), false);
    assert_eq!(
        rt.state.seen,
        ["Down", "Text(\"r\")"],
        "keys reach on_key; core's group navigation never runs"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("list"),
        "focus stays on the listbox"
    );
    let tree = rt.accessibility_json();
    let list = find(&tree, "list").unwrap();
    assert_eq!(list["activeDescendant"], "r1", "{tree:#}");
    assert!(
        states(find(&tree, "r1").unwrap()).contains(&"selected".into()),
        "{tree:#}"
    );
    assert!(
        states(find(&tree, "r0").unwrap()).contains(&"unselected".into()),
        "focus_group on the listbox makes unselected rows say so: {tree:#}"
    );
    key(&mut rt, Key::Tab, false);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("after"),
        "a second Tab leaves: one Tab stop"
    );
}

fn native_view(_: &S, _: &mut Cx<S>) -> El {
    col()
        .key("list")
        .role("listbox")
        .label("Fruit")
        .focus_group()
        .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let shift = if ev.mods.shift { "S-" } else { "" };
            s.seen.push(format!("{shift}{:?}", ev.key));
            s.focused_in_handler.push(tx.focused().map(String::from));
            false
        })
        .children((0..3).map(|i| {
            el().key(format!("r{i}"))
                .role("option")
                .label(format!("Row {i}"))
                .focusable(true)
                .on_press(move |s: &mut S, tx: &mut Tx| s.presses.push((i, tx.by_keys())))
                .child(text(format!("Row {i}")))
        }))
}

#[test]
fn native_group_on_key_sees_keys_first_and_core_moves_focus_when_it_passes() {
    let mut rt = Runtime::new(S::default(), native_view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    key(&mut rt, Key::Tab, false);
    assert_eq!(focused(&rt).as_deref(), Some("r0"));
    key(&mut rt, Key::Down, false);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("r1"),
        "the group's on_key returned false; core moved focus"
    );
    key(&mut rt, Key::Down, true);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("r1"),
        "core does not move on Shift+Down"
    );
    assert_eq!(
        rt.state.seen,
        ["Down", "S-Down"],
        "the group's on_key saw both, before core"
    );
    assert_eq!(
        rt.state.focused_in_handler,
        [Some("r0".to_string()), Some("r1".to_string())],
        "Tx::focused names the row"
    );
    key(&mut rt, Key::Text(" ".into()), false);
    assert_eq!(
        rt.state.presses,
        [(1, true)],
        "Space presses the focused row once, flagged as a key press"
    );
}
