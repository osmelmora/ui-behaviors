use rune::rune_json::Value;
use rune::{Align, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Side, Transition, Tx, col, el};

const FRAME: f64 = 1.0 / 60.0;
const ITEMS: [&str; 4] = ["Copy", "Cut", "Paste", "Delete"];

struct S {
    selected: [bool; 4],
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let trigger = el()
        .key("t")
        .role("combobox")
        .label("T")
        .focusable(true)
        .expanded(true)
        .size(80.0, 20.0);
    let items = ITEMS.iter().enumerate().map(|(i, name)| {
        el().key(format!("i{i}"))
            .role("option")
            .label(*name)
            .size(80.0, 20.0)
            .focusable(true)
            .focus_selected(s.selected[i])
    });
    let popup = col()
        .key("pop")
        .role("listbox")
        .labelled_by("t")
        .multiselectable(true)
        .focus_group()
        .size(80.0, 80.0)
        .anchored_fit("t", Side::Bottom, Align::Start, 4.0)
        .transition(Transition::none())
        .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Some(at) = tx
                .focused()
                .and_then(|key| key.strip_prefix('i')?.parse::<usize>().ok())
            else {
                return false;
            };
            if ev.key != Key::Enter {
                return false;
            }
            s.selected[at] = !s.selected[at];
            true
        })
        .modal_tx(true, |_: &mut S, _: &mut Tx| {})
        .children(items);
    col().w_full().h_full().child(trigger).child(popup)
}

fn runtime(selected: [bool; 4]) -> Runtime<S> {
    let mut rt = Runtime::new(S { selected }, view, (400.0, 300.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn node<'a>(v: &'a Value, key: &str) -> &'a Value {
    fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(v, key).unwrap_or_else(|| panic!("no node keyed {key}"))
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn selected(tree: &Value) -> Vec<&str> {
    (0..ITEMS.len())
        .map(|i| {
            let read = states(node(tree, &format!("i{i}")));
            match (read.contains(&"selected"), read.contains(&"unselected")) {
                (true, false) => "selected",
                (false, true) => "unselected",
                _ => "neither",
            }
        })
        .collect()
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

#[test]
fn one_modal_listbox_reads_multiselectable_and_several_selected_options() {
    let rt = runtime([true, false, true, false]);
    let tree = rt.accessibility_json();
    assert!(states(node(&tree, "pop")).contains(&"multiselectable"));
    assert_eq!(
        selected(&tree),
        ["selected", "unselected", "selected", "unselected"]
    );
}

#[test]
fn an_option_whose_selected_state_flips_under_focus_keeps_focus_and_its_ring() {
    let mut rt = runtime([true, false, false, false]);
    rt.update(|_, tx| tx.focus("i1", true));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "i1(ring)");
    for expected in [true, false] {
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        assert_eq!(rt.state.selected[1], expected);
        assert_eq!(focused(&rt), "i1(ring)");
        let read = if expected { "selected" } else { "unselected" };
        assert_eq!(selected(&rt.accessibility_json())[1], read);
    }
}
