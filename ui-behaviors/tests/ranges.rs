mod common;

use std::collections::HashSet;

use common::outline::{Files, Node, parse};
use ui_behaviors::tree::Kind;
use ui_behaviors::{ActivationSelection, Collection, OutlineOrder, RangeMode, Selection};

const ADD: ActivationSelection = ActivationSelection::Extend(RangeMode::Add);

const FILES: &str = "
Docs+
  Notes
  Old/
Src
  Main
  Lib?
!Locked+
  Secret
";

fn keys<C: Collection<Key = String>>(order: &C) -> Vec<String> {
    (0..order.len()).map(|i| order.key(i)).collect()
}

fn files() -> (Files, HashSet<String>) {
    let parsed = parse(FILES);
    (parsed.files, parsed.expanded.into_iter().collect())
}

fn owned(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

#[test]
fn visible_lists_the_rows_a_tree_shows_in_preorder() {
    let (files, expanded) = files();
    let order = OutlineOrder::visible(&files, |k| expanded.contains(k));
    assert_eq!(
        keys(&order),
        ["Docs", "Notes", "Old", "Src", "Locked", "Secret"],
        "Src is collapsed, and a disabled branch that is open shows its children"
    );
    let order = OutlineOrder::visible(&files, |k| k == "Src" || k == "Lib");
    assert_eq!(
        keys(&order),
        ["Docs", "Src", "Main", "Lib", "Locked"],
        "an unloaded branch held open lists nothing"
    );
}

#[test]
fn all_lists_every_node_in_preorder() {
    let (files, _) = files();
    let order = OutlineOrder::all(&files);
    assert_eq!(
        keys(&order),
        [
            "Docs", "Notes", "Old", "Src", "Main", "Lib", "Locked", "Secret"
        ]
    );
    assert_eq!(order.index_of(&"Lib".to_owned()), Some(5));
    assert_eq!(order.index_of(&"Gone".to_owned()), None);
    assert!(order.disabled(6), "Locked");
    assert_eq!(order.label(4), "Main");
}

#[test]
fn a_range_runs_in_preorder_across_levels_and_leaves_out_disabled_nodes() {
    let (files, expanded) = files();
    let all = OutlineOrder::all(&files);
    let mut s = Selection::multi(false);
    let notes = "Notes".to_owned();
    s.activate(&all, None, &notes, ActivationSelection::Toggle);
    assert!(s.activate(&all, Some(&notes), &"Secret".to_owned(), ADD));
    assert_eq!(
        s.selected_keys(&all),
        owned(&["Notes", "Old", "Src", "Main", "Lib", "Secret"])
    );
    let visible = OutlineOrder::visible(&files, |k| expanded.contains(k));
    let mut s = Selection::multi(false);
    s.activate(&visible, None, &notes, ActivationSelection::Toggle);
    assert!(s.activate(&visible, Some(&notes), &"Secret".to_owned(), ADD));
    assert_eq!(
        s.selected_keys(&visible),
        owned(&["Notes", "Old", "Src", "Secret"]),
        "Src's children are hidden, so the range passes over them"
    );
}

#[test]
fn hidden_selected_keys_read_through_all_but_not_through_visible() {
    let (files, expanded) = files();
    let mut s = Selection::multi(false);
    let all = OutlineOrder::all(&files);
    assert!(s.set(&all, owned(&["Main", "Notes"])));
    let visible = OutlineOrder::visible(&files, |k| expanded.contains(k));
    assert_eq!(s.selected_keys(&visible), owned(&["Notes"]));
    assert_eq!(s.selected_keys(&all), owned(&["Notes", "Main"]));
}

#[test]
fn a_key_listed_twice_or_in_a_cycle_is_listed_once() {
    let mut files = Files::default();
    let node = |parent: Option<&str>, children: &[&str]| Node {
        parent: parent.map(str::to_owned),
        children: owned(children),
        disabled: false,
        kind: Kind::Branch,
    };
    files.roots = owned(&["A", "C"]);
    files.nodes.insert("A".into(), node(None, &["B"]));
    files.nodes.insert("B".into(), node(Some("A"), &["A", "C"]));
    files.nodes.insert("C".into(), node(None, &[]));
    assert_eq!(keys(&OutlineOrder::all(&files)), ["A", "B", "C"]);
    assert_eq!(
        keys(&OutlineOrder::visible(&files, |_| true)),
        ["A", "B", "C"]
    );
}
