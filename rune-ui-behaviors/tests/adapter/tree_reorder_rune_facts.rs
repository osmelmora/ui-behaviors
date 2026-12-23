use crate::common;

use common::drive::{FRAME, find, focus, focused, states};
use rune::{Cx, El, Env, Runtime, col, el};

struct Rig {
    rows: Vec<&'static str>,
}

fn handle(key: &'static str) -> El {
    el().key(key)
        .size(100.0, 20.0)
        .label(key)
        .role("button")
        .focusable(true)
        .focus_return(key)
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    col()
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(
            col()
                .key("tree")
                .role("tree")
                .label("Pages")
                .children(s.rows.iter().map(|&k| {
                    el().key(format!("row-{k}"))
                        .role("treeitem")
                        .label(k)
                        .level(1)
                        .position_in_set(1, 1)
                        .expanded(true)
                        .child(handle(k))
                })),
        )
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run() -> Runtime<Rig> {
    let rig = Rig {
        rows: vec!["a", "b", "c"],
    };
    let mut rt = Runtime::new(rig, view, (200.0, 200.0), Env::default());
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn remove(rt: &mut Runtime<Rig>, key: &'static str) {
    rt.update(move |s, _| s.rows.retain(|k| *k != key));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn focus_on_a_handle_that_returns_focus_to_itself_and_leaves_goes_to_the_next_handle_beside_it() {
    let mut rt = run();
    focus(&mut rt, "b");
    remove(&mut rt, "b");
    assert_eq!(focused(&rt), "c(ring)", "the next handle in the tree");
    remove(&mut rt, "c");
    assert_eq!(
        focused(&rt),
        "a(ring)",
        "the last one's goes to the one before it, not to the Tab stop after the tree"
    );
}

#[test]
fn a_button_inside_a_tree_item_reads_as_its_child_and_the_item_keeps_its_place_and_state() {
    let rt = run();
    let tree = rt.accessibility_json();
    let row = find(&tree, "row-a").expect("the tree item");
    assert_eq!(row["role"], "tree-item");
    assert_eq!(
        (
            row["level"].as_u64(),
            row["position"].as_u64(),
            row["setSize"].as_u64()
        ),
        (Some(1), Some(1), Some(1))
    );
    assert!(states(row).contains(&"expanded"));
    let children = row["children"]
        .as_array()
        .map(<[_]>::to_vec)
        .unwrap_or_default();
    let buttons: Vec<_> = (children.iter())
        .map(|c| (c["key"].as_str(), c["role"].as_str()))
        .collect();
    assert_eq!(buttons, [(Some("a"), Some("button"))]);
}
