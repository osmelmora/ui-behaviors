use crate::common;

use common::drive::{FRAME, SHIFT, click, focus, focused, node, plain, rect, states};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Orientation, Runtime, TextEdit, TextStyle, Tx};
use rune::{col, el, row, text, text_input};

#[derive(Default)]
struct Chips {
    values: Vec<&'static str>,
    field: TextEdit,
    returns_focus: bool,
    takes_enter: bool,
    moves_focus_on_removal: bool,
    chip_keys: Vec<String>,
    app_keys: Vec<String>,
    removed: Vec<&'static str>,
    default_presses: usize,
}

fn chips(values: &[&'static str]) -> Chips {
    Chips {
        values: values.to_vec(),
        ..Chips::default()
    }
}

fn chip(s: &Chips, value: &'static str) -> El {
    let remove = text("×")
        .key(format!("remove/{value}"))
        .role("button")
        .label(format!("Remove {value}"))
        .size(16.0, 20.0)
        .keeps_text_selection()
        .on_press(move |s: &mut Chips| s.removed.push(value));
    let chip = row()
        .key(format!("chip/{value}"))
        .role("group")
        .label(value)
        .size(80.0, 20.0)
        .focusable(true)
        .tab_index(-1)
        .on_key(move |s: &mut Chips, ev: &KeyEvent, tx: &mut Tx| {
            s.chip_keys.push(format!("{value}:{:?}", ev.key));
            match ev.key {
                Key::Enter => s.takes_enter,
                Key::Backspace => {
                    let at = s.values.iter().position(|v| *v == value).unwrap();
                    s.values.remove(at);
                    if s.moves_focus_on_removal {
                        let before = at.checked_sub(1).and_then(|at| s.values.get(at));
                        let next = before.or(s.values.get(at)).map(|v| format!("chip/{v}"));
                        tx.focus(next.unwrap_or("field".to_owned()), true);
                    }
                    true
                }
                Key::Left | Key::Right | Key::Delete | Key::Escape => true,
                _ => false,
            }
        })
        .child(text(value))
        .child(remove);
    match s.returns_focus {
        true => chip.focus_return("field"),
        false => chip,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .size(60.0, 20.0)
        .focusable(true)
        .on_key(|_: &mut Chips, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Chips, _: &mut Cx<Chips>) -> El {
    let field = text_input(&s.field, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("field")
        .role("combobox")
        .label("Fruit")
        .size(120.0, 20.0)
        .on_edit(|s: &mut Chips| &mut s.field);
    let toolbar = row()
        .key("chips")
        .role("toolbar")
        .labelled_by("label")
        .orientation(Orientation::Horizontal)
        .children(s.values.iter().map(|value| chip(s, value)));
    col()
        .child(text("Fruit").key("label"))
        .child(stop("before"))
        .child(field)
        .child(toolbar)
        .child(stop("after"))
        .child(
            el().key("default")
                .role("button")
                .label("Default")
                .size(60.0, 20.0)
                .default_button()
                .on_press(|s: &mut Chips| s.default_presses += 1),
        )
        .on_key(|s: &mut Chips, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?}", ev.key));
            false
        })
}

fn runtime(chips: Chips, full_keyboard_access: bool) -> Runtime<Chips> {
    let mut rt = Runtime::new(chips, view, (480.0, 240.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn tab(rt: &mut Runtime<Chips>, shift: bool) -> String {
    let mods = if shift { SHIFT } else { Mods::default() };
    rt.key(KeyEvent {
        key: Key::Tab,
        mods,
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    focused(rt)
}

#[test]
fn a_focusable_group_with_a_negative_tab_index_reads_as_its_label_and_is_no_tab_stop() {
    for full_keyboard_access in [true, false] {
        let mut rt = runtime(chips(&["Apple", "Banana"]), full_keyboard_access);
        let toolbar = node(&rt, "chips");
        assert_eq!(
            (toolbar["role"].as_str(), toolbar["name"].as_str()),
            (Some("toolbar"), Some("Fruit"))
        );
        let chip = node(&rt, "chip/Apple");
        assert_eq!(
            (chip["role"].as_str(), chip["name"].as_str()),
            (Some("group"), Some("Apple"))
        );
        let remove = node(&rt, "remove/Apple");
        assert_eq!(
            (remove["role"].as_str(), remove["name"].as_str()),
            (Some("button"), Some("Remove Apple"))
        );
        focus(&mut rt, "before");
        let fka = format!("fka={full_keyboard_access}");
        assert_eq!(tab(&mut rt, false), "field(ring)", "{fka}");
        assert_eq!(tab(&mut rt, false), "after(ring)", "{fka}: past the chips");
        assert_eq!(tab(&mut rt, true), "field(ring)", "{fka}");
    }
}

#[test]
fn a_focused_chip_reads_focused_and_its_key_handler_sees_its_keys_before_the_window() {
    let mut rt = runtime(chips(&["Apple", "Banana"]), true);
    focus(&mut rt, "chip/Banana");
    assert_eq!(focused(&rt), "chip/Banana(ring)");
    assert!(states(&node(&rt, "chip/Banana")).contains(&"focused"));
    for key in [Key::Left, Key::Right, Key::Delete, Key::Escape] {
        plain(&mut rt, key);
    }
    assert_eq!(
        rt.state.chip_keys,
        [
            "Banana:Left",
            "Banana:Right",
            "Banana:Delete",
            "Banana:Escape"
        ]
    );
    assert_eq!(rt.state.app_keys, Vec::<String>::new(), "each one taken");
    assert_eq!(
        focused(&rt),
        "chip/Banana(ring)",
        "no arrow moves focus itself"
    );
}

#[test]
fn focus_in_a_chip_that_leaves_the_view_falls_to_the_next_tab_stop_unless_it_returns_focus() {
    for full_keyboard_access in [true, false] {
        for (returns_focus, lands) in [(false, "after(ring)"), (true, "field(ring)")] {
            let mut rt = runtime(
                Chips {
                    returns_focus,
                    ..chips(&["Apple", "Banana"])
                },
                full_keyboard_access,
            );
            focus(&mut rt, "chip/Banana");
            rt.update(|s: &mut Chips, _: &mut Tx| s.values.clear());
            rt.frame(FRAME);
            rt.frame(FRAME);
            assert_eq!(
                focused(&rt),
                lands,
                "fka={full_keyboard_access} returns_focus={returns_focus}"
            );
        }
    }
}

#[test]
fn focus_a_handler_moves_before_its_chip_leaves_stays_where_it_went() {
    let mut rt = runtime(
        Chips {
            returns_focus: true,
            moves_focus_on_removal: true,
            ..chips(&["Apple", "Banana", "Cherry"])
        },
        true,
    );
    focus(&mut rt, "chip/Banana");
    plain(&mut rt, Key::Backspace);
    assert_eq!(rt.state.values, ["Apple", "Cherry"]);
    assert_eq!(focused(&rt), "chip/Apple(ring)");
    plain(&mut rt, Key::Backspace);
    assert_eq!(focused(&rt), "chip/Cherry(ring)");
    plain(&mut rt, Key::Backspace);
    assert_eq!(rt.state.values, Vec::<&str>::new());
    assert_eq!(focused(&rt), "field(ring)");
}

#[test]
fn enter_on_a_chip_presses_the_default_button_unless_its_key_handler_takes_it() {
    for (takes_enter, default_presses) in [(false, 1), (true, 0)] {
        let mut rt = runtime(
            Chips {
                takes_enter,
                ..chips(&["Apple"])
            },
            true,
        );
        focus(&mut rt, "chip/Apple");
        plain(&mut rt, Key::Enter);
        assert_eq!(
            rt.state.default_presses, default_presses,
            "takes_enter={takes_enter}"
        );
        assert_eq!(rt.state.chip_keys, ["Apple:Enter"]);
    }
}

#[test]
fn a_press_on_a_remove_button_that_keeps_the_text_selection_runs_and_moves_no_focus() {
    let mut rt = runtime(chips(&["Apple", "Banana"]), true);
    focus(&mut rt, "field");
    click(&mut rt, "remove/Apple");
    assert_eq!(rt.state.removed, ["Apple"]);
    assert_eq!(
        focused(&rt),
        "field",
        "inside a chip, a focusable group, focus stays and the press takes its ring"
    );
    focus(&mut rt, "chip/Banana");
    click(&mut rt, "remove/Apple");
    assert_eq!(rt.state.removed, ["Apple", "Apple"]);
    assert_eq!(focused(&rt), "chip/Banana");
    let [x, y, _, h] = rect(&rt, "chip/Apple");
    rt.pointer_down(x + 2.0, y + h / 2.0);
    rt.pointer_up(x + 2.0, y + h / 2.0);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.removed,
        ["Apple", "Apple"],
        "the label, not the button"
    );
    assert_eq!(
        focused(&rt),
        "chip/Apple",
        "a press on a chip's body focuses it"
    );
}

/// What a multiple combobox's toolbar relies on to act on a press between its chips on the way
/// down, as vercel's does, with no action for assistive technology.
mod toolbar_gap {
    use super::*;
    use rune::accesskit::Action as Ak;
    use rune::{Pick, Picked, PointerButton, PointerEvent};

    #[derive(Default)]
    struct S {
        heard: Vec<String>,
        box_presses: usize,
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        let focusable = |key: &'static str| {
            el().key(key)
                .role("button")
                .label(key)
                .size(60.0, 20.0)
                .focusable(true)
        };
        let toolbar = row()
            .key("toolbar")
            .role("toolbar")
            .label("Fruit")
            .size(200.0, 20.0)
            .preserve_focus_on_press(true)
            .on_double_press(|_: &mut S| {})
            .on_any_press(
                |_: &mut S, _: PointerButton, p: PointerEvent, tx: &mut Tx| {
                    let pick = Pick::new().interactive(true);
                    let heard = |s: &mut S, hit: Option<Picked>, tx: &mut Tx| {
                        let hit = hit.and_then(|hit| hit.key().map(str::to_owned));
                        if hit.as_deref() == Some("toolbar") {
                            tx.focus("field", false);
                        }
                        s.heard.push(hit.unwrap_or_default());
                    };
                    tx.element_at_with(p.window_x, p.window_y, pick, heard);
                },
            )
            .child(focusable("chip").role("group").tab_index(-1));
        let frame = col()
            .key("box")
            .on_press(|s: &mut S| s.box_presses += 1)
            .child(toolbar)
            .child(focusable("field"));
        col().child(focusable("before")).child(frame)
    }

    #[test]
    fn a_toolbar_that_takes_double_presses_takes_a_press_and_names_no_action() {
        let mut rt = Runtime::new(S::default(), view, (480.0, 240.0), Env::default());
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        let toolbar = (tree.nodes.iter())
            .find_map(|(_, node)| (node.author_id() == Some("toolbar")).then_some(node))
            .expect("the toolbar reads");
        assert!(!toolbar.supports_action(Ak::Click));
        assert!(!rt.accessibility_action("toolbar", Ak::Click, None));

        focus(&mut rt, "before");
        let [x, y, w, h] = rect(&rt, "toolbar");
        let (gap_x, gap_y) = (x + w - 4.0, y + h / 2.0);
        rt.pointer_down(gap_x, gap_y);
        rt.frame(FRAME);
        assert_eq!(rt.state.heard, ["toolbar"], "heard on the way down");
        assert_eq!(
            focused(&rt),
            "field",
            "the pick's transaction moves focus before the release"
        );
        rt.pointer_up(gap_x, gap_y);
        rt.frame(FRAME);
        assert_eq!(focused(&rt), "field");
        assert_eq!(
            rt.state.box_presses, 0,
            "the press is the toolbar's, which runs nothing for one press"
        );

        click(&mut rt, "chip");
        assert_eq!(rt.state.heard, ["toolbar", "chip"]);
        assert_eq!(
            focused(&rt),
            "chip",
            "a focusable child takes the press's focus"
        );
        assert_eq!(rt.state.box_presses, 0);
    }
}
