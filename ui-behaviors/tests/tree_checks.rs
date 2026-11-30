mod common;

use std::collections::HashSet;

use common::outline::{Files, Node, Parsed, parse};
use ui_behaviors::tree::{Input, Kind, Outline, Rows};
use ui_behaviors::{Coverage, KeyName, KeyPress, LayoutDirection, Mods, Tree};

const FOOD: &str = "
fruit+
  apple
  berries+
    straw
    blue
  lemon
veg+
  carrot
nuts/
";

struct T {
    files: Files,
    tree: Tree<String>,
}

impl T {
    fn new(spec: &str, tree: Tree<String>) -> T {
        let Parsed { files, expanded } = parse(spec);
        T {
            files,
            tree: tree.with_expanded(expanded),
        }
    }

    fn checkable(spec: &str, checked: &[&str]) -> T {
        T::new(
            spec,
            Tree::none().with_checkboxes(checked.iter().map(|k| (*k).to_owned())),
        )
    }

    fn rows(&self) -> Rows<String> {
        self.tree.rows(&self.files)
    }

    fn state(&self, key: &str) -> Option<Coverage> {
        let rows = self.rows();
        let at = rows.index_of(&key.to_owned()).expect("a visible row");
        rows.get(at).unwrap().checked()
    }

    fn checked(&self) -> Vec<String> {
        self.tree.checked(&self.files)
    }

    fn check(&mut self, key: &str) -> ui_behaviors::tree::Outcome<String> {
        self.tree.apply(&self.files, Input::Check(key.to_owned()))
    }

    fn key(&mut self, key: KeyName<'_>, mods: Mods) -> ui_behaviors::tree::Outcome<String> {
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        };
        self.tree
            .on_key(&self.files, &press, LayoutDirection::LeftToRight)
    }

    fn active(&self) -> Option<String> {
        let rows = self.rows();
        rows.active().map(|i| rows.get(i).unwrap().key().clone())
    }
}

fn names(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

use Coverage::{All, None as Unchecked, Partial};

#[test]
fn a_branch_reads_checked_when_every_leaf_is_and_mixed_when_some_are() {
    let t = T::checkable(FOOD, &["straw", "blue", "apple"]);
    assert_eq!(t.state("berries"), Some(All));
    assert_eq!(t.state("fruit"), Some(Partial));
    assert_eq!(t.state("apple"), Some(All));
    assert_eq!(t.state("lemon"), Some(Unchecked));
    assert_eq!(t.state("veg"), Some(Unchecked));
    assert_eq!(t.state("nuts"), Some(Unchecked));
}

#[test]
fn a_branch_key_stands_for_every_leaf_under_it() {
    let t = T::checkable(FOOD, &["fruit"]);
    for key in ["fruit", "apple", "berries", "straw", "blue", "lemon"] {
        assert_eq!(t.state(key), Some(All), "{key}");
    }
    assert_eq!(t.checked(), names(&["apple", "straw", "blue", "lemon"]));
}

#[test]
fn an_empty_branch_checks_as_a_leaf() {
    let mut t = T::checkable(FOOD, &[]);
    let _ = t.check("nuts");
    assert_eq!(t.state("nuts"), Some(All));
    assert_eq!(t.checked(), names(&["nuts"]));
}

#[test]
fn a_branch_checked_before_its_children_load_stands_for_them_once_they_do() {
    let mut t = T::checkable("remote?\nlocal\n", &[]);
    let _ = t.check("remote");
    assert_eq!(t.state("remote"), Some(All));
    assert_eq!(t.checked(), names(&["remote"]));
    t.files.list("remote", &["doc 1", "doc 2"]);
    let _ = t.tree.apply(&t.files, Input::Expand("remote".to_owned()));
    assert_eq!(t.state("doc 1"), Some(All));
    assert_eq!(t.state("doc 2"), Some(All));
    assert_eq!(t.checked(), names(&["doc 1", "doc 2"]));
    let _ = t.check("doc 1");
    assert_eq!(t.state("remote"), Some(Partial));
    assert_eq!(t.checked(), names(&["doc 2"]));
}

#[test]
fn checking_a_collapsed_branch_checks_its_hidden_leaves() {
    let mut t = T::checkable(&FOOD.replace('+', ""), &[]);
    let out = t.check("fruit");
    assert!(out.changes.checked);
    assert_eq!(t.checked(), names(&["apple", "straw", "blue", "lemon"]));
    let _ = t.tree.apply(&t.files, Input::Expand("fruit".to_owned()));
    let _ = t.tree.apply(&t.files, Input::Expand("berries".to_owned()));
    for key in ["fruit", "apple", "berries", "straw", "blue", "lemon"] {
        assert_eq!(t.state(key), Some(All), "{key}");
    }
    assert_eq!(t.state("veg"), Some(Unchecked));
}

#[test]
fn pressing_a_mixed_branch_checks_all_of_it_and_a_checked_one_unchecks_it() {
    let mut t = T::checkable(FOOD, &["apple", "carrot"]);
    let _ = t.check("fruit");
    assert_eq!(
        t.checked(),
        names(&["apple", "straw", "blue", "lemon", "carrot"])
    );
    let _ = t.check("fruit");
    assert_eq!(t.checked(), names(&["carrot"]));
    assert_eq!(t.state("fruit"), Some(Unchecked));
}

#[test]
fn unchecking_a_leaf_under_a_checked_branch_keeps_its_siblings_checked() {
    let mut t = T::checkable(FOOD, &["fruit"]);
    let _ = t.check("straw");
    assert_eq!(t.checked(), names(&["apple", "blue", "lemon"]));
    assert_eq!(t.state("berries"), Some(Partial));
    assert_eq!(t.state("fruit"), Some(Partial));
    assert_eq!(t.state("apple"), Some(All));
}

#[test]
fn a_disabled_node_keeps_its_state_and_shields_the_nodes_under_it() {
    let spec = FOOD
        .replace("  berries+", "  !berries+")
        .replace("  lemon", "  !lemon");
    let mut t = T::checkable(&spec, &["lemon"]);
    let _ = t.check("fruit");
    assert_eq!(t.checked(), names(&["apple", "lemon"]));
    assert_eq!(t.state("berries"), Some(Unchecked));
    assert_eq!(
        t.state("lemon"),
        Some(All),
        "a disabled row reads its state"
    );
    let out = t.check("berries");
    assert!(!out.changes.checked);
    assert_eq!(t.checked(), names(&["apple", "lemon"]));
    assert_eq!(t.active().as_deref(), Some("berries"));
    let _ = t.key(KeyName::Space, Mods::NONE);
    assert_eq!(t.checked(), names(&["apple", "lemon"]));
}

#[test]
fn a_branch_held_mixed_by_a_disabled_leaf_still_unchecks_what_it_can() {
    let mut t = T::checkable(&FOOD.replace("  lemon", "  !lemon"), &[]);
    let _ = t.check("fruit");
    assert_eq!(t.checked(), names(&["apple", "straw", "blue"]));
    assert_eq!(t.state("fruit"), Some(Partial));
    let _ = t.check("fruit");
    assert_eq!(t.checked(), Vec::<String>::new());
}

#[test]
fn a_branch_with_every_leaf_disabled_changes_nothing() {
    let mut t = T::checkable("box+\n  !a\n  !b\n", &[]);
    let out = t.check("box");
    assert!(!out.changes.checked);
    assert_eq!(t.state("box"), Some(Unchecked));
}

#[test]
fn a_press_inside_a_checked_branch_stores_its_leaves_even_when_every_leaf_is_disabled() {
    for pressed in ["box", "inner"] {
        let mut t = T::checkable("box+\n  inner+\n    !a\n", &["box"]);
        let out = t.check(pressed);
        assert!(out.handled && out.changes.checked, "{pressed}");
        assert_eq!(t.checked(), names(&["a"]), "{pressed}");
        t.files.unload("box");
        assert_eq!(t.state("box"), Some(Unchecked), "{pressed}");
        assert_eq!(t.checked(), Vec::<String>::new(), "{pressed}");
    }
}

#[test]
fn a_checkbox_press_makes_the_row_active_and_focuses_without_selecting_or_acting() {
    let mut t = T::new(
        FOOD,
        Tree::single(false).with_checkboxes(Vec::<String>::new()),
    );
    let out = t.check("blue");
    assert!(out.handled && out.focus);
    assert!(out.changes.checked && out.changes.active && !out.changes.selection);
    assert_eq!(out.action, None);
    assert_eq!(t.active().as_deref(), Some("blue"));
    assert!(t.rows().iter().all(|r| !r.selected()));
    assert_eq!(t.checked(), names(&["blue"]));
}

#[test]
fn space_checks_instead_of_selecting_and_enter_still_selects() {
    let mut t = T::new(
        FOOD,
        Tree::single(false).with_checkboxes(Vec::<String>::new()),
    );
    let _ = t.key(KeyName::Down, Mods::NONE);
    let out = t.key(KeyName::Space, Mods::NONE);
    assert!(out.handled && out.changes.checked && !out.changes.selection);
    assert_eq!(t.checked(), names(&["apple"]));
    let out = t.key(
        KeyName::Space,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    assert!(out.changes.checked, "Shift+Space checks too");
    assert_eq!(t.checked(), Vec::<String>::new());
    let out = t.key(KeyName::Enter, Mods::NONE);
    assert!(out.changes.selection);
    assert_eq!(out.action.as_deref(), Some("apple"));
    assert_eq!(t.checked(), Vec::<String>::new());
}

#[test]
fn a_repeated_space_is_consumed_and_checks_once() {
    let mut t = T::checkable(FOOD, &[]);
    let _ = t.key(KeyName::Space, Mods::NONE);
    let press = KeyPress {
        key: KeyName::Space,
        mods: Mods::NONE,
        repeat: true,
        now: 0.0,
    };
    let out = t
        .tree
        .on_key(&t.files, &press, LayoutDirection::LeftToRight);
    assert!(out.handled && !out.changes.checked);
    assert_eq!(t.state("fruit"), Some(All));
}

#[test]
fn alt_space_passes() {
    let mut t = T::checkable(FOOD, &[]);
    let out = t.key(
        KeyName::Space,
        Mods {
            alt: true,
            ..Mods::NONE
        },
    );
    assert!(!out.handled);
}

#[test]
fn the_app_sets_the_checked_keys() {
    let mut t = T::checkable(FOOD, &["apple"]);
    let out = t
        .tree
        .apply(&t.files, Input::SetChecked(names(&["berries", "carrot"])));
    assert!(out.changes.checked && !out.focus && out.action.is_none());
    assert_eq!(t.checked(), names(&["straw", "blue", "carrot"]));
    assert_eq!(t.state("veg"), Some(All));
    let again = t
        .tree
        .apply(&t.files, Input::SetChecked(names(&["berries", "carrot"])));
    assert!(!again.changes.checked);
}

#[test]
fn a_tree_without_checkboxes_reads_none_and_passes_their_inputs() {
    let mut t = T::new(FOOD, Tree::single(false));
    assert!(!t.tree.has_checkboxes());
    assert!(t.rows().iter().all(|r| r.checked().is_none()));
    assert!(!t.check("apple").handled);
    assert!(
        !t.tree
            .apply(&t.files, Input::SetChecked(names(&["apple"])))
            .handled
    );
    let out = t.key(KeyName::Space, Mods::NONE);
    assert!(out.changes.selection && !out.changes.checked);
    assert_eq!(t.checked(), Vec::<String>::new());
}

fn big(folders: usize, files: usize) -> Files {
    let mut out = Files::default();
    for f in 0..folders {
        let folder = format!("folder {f}");
        let children: Vec<String> = (0..files).map(|i| format!("file {f}.{i}")).collect();
        for child in &children {
            out.nodes
                .insert(child.clone(), node(Some(&folder), Kind::Leaf));
        }
        let mut branch = node(None, Kind::Branch);
        branch.children = children;
        out.nodes.insert(folder.clone(), branch);
        out.roots.push(folder);
    }
    out
}

fn node(parent: Option<&str>, kind: Kind) -> Node {
    Node {
        parent: parent.map(str::to_owned),
        children: Vec::new(),
        disabled: false,
        kind,
    }
}

#[test]
fn rows_read_the_checked_keys_and_their_ancestors_never_an_unchecked_branchs_leaves() {
    let files = big(100, 100);
    let plain = Tree::<String>::none();
    files.calls.reset();
    let shown = plain.rows(&files);
    assert_eq!(shown.len(), 100);
    let without = (files.calls.children.get(), files.calls.parent.get());
    let checked = Tree::none().with_checkboxes(["file 50.7".to_owned()]);
    files.calls.reset();
    let rows = checked.rows(&files);
    let with = (files.calls.children.get(), files.calls.parent.get());
    let folder = rows.index_of(&"folder 50".to_owned()).unwrap();
    assert_eq!(rows.get(folder).unwrap().checked(), Some(Partial));
    assert_eq!(rows.get(0).unwrap().checked(), Some(Unchecked));
    assert!(
        with.0 <= without.0 + 1,
        "children calls: {with:?} against {without:?}"
    );
    assert!(with.1 <= 2, "parent calls: {with:?}");
}

#[test]
fn a_fully_checked_folder_costs_its_checked_keys() {
    let files = big(100, 100);
    let every: Vec<String> = (0..100).map(|i| format!("file 3.{i}")).collect();
    let tree = Tree::none().with_checkboxes(every);
    files.calls.reset();
    let rows = tree.rows(&files);
    let at = rows.index_of(&"folder 3".to_owned()).unwrap();
    assert_eq!(rows.get(at).unwrap().checked(), Some(All));
    assert!(
        files.calls.children.get() <= 100 + 2,
        "{} children calls",
        files.calls.children.get()
    );
    assert!(
        files.calls.parent.get() <= 100 + 1,
        "{} parent calls",
        files.calls.parent.get()
    );
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

fn random_outline(rng: &mut Xorshift, count: usize) -> Files {
    let mut files = Files::default();
    let mut order: Vec<String> = Vec::new();
    for n in 0..count {
        let key = format!("n{n}");
        let parent =
            (!order.is_empty() && !rng.chance(25)).then(|| order[rng.below(order.len())].clone());
        match &parent {
            None => files.roots.push(key.clone()),
            Some(p) => {
                let p = files.nodes.get_mut(p).unwrap();
                p.children.push(key.clone());
                p.kind = Kind::Branch;
            }
        }
        let mut node = node(parent.as_deref(), Kind::Leaf);
        node.disabled = rng.chance(12);
        files.nodes.insert(key.clone(), node);
        order.push(key);
    }
    for key in &order {
        let node = files.nodes.get_mut(key).unwrap();
        if node.children.is_empty() && rng.chance(15) {
            node.kind = if rng.chance(50) {
                Kind::Branch
            } else {
                Kind::Unloaded
            };
        }
    }
    files
}

struct VercelLeafStrategy<'a> {
    files: &'a Files,
}

impl VercelLeafStrategy<'_> {
    fn is_leaf(&self, key: &String) -> bool {
        self.files.children(Some(key)).is_empty()
    }

    fn below(&self, key: &String, out: &mut Vec<String>) {
        out.push(key.clone());
        for child in self.files.children(Some(key)) {
            self.below(child, out);
        }
    }

    fn leaves_under(&self, key: &String) -> Vec<String> {
        let mut all = Vec::new();
        self.below(key, &mut all);
        all.into_iter().filter(|k| self.is_leaf(k)).collect()
    }

    fn expand(&self, value: &[String]) -> HashSet<String> {
        value.iter().flat_map(|k| self.leaves_under(k)).collect()
    }

    fn ancestors(&self, key: &String) -> Vec<String> {
        let mut chain = Vec::new();
        let mut next = self.files.parent(key);
        while let Some(p) = next {
            next = self.files.parent(&p);
            chain.push(p);
        }
        chain.reverse();
        chain
    }

    fn toggle(&self, leaves: &mut HashSet<String>, key: &String) {
        if self.files.disabled(key) {
            return;
        }
        let depth = self.ancestors(key).len() + 1;
        let affected: Vec<String> = self
            .leaves_under(key)
            .into_iter()
            .filter(|leaf| {
                !self.files.disabled(leaf)
                    && self.ancestors(leaf)[depth.min(self.ancestors(leaf).len())..]
                        .iter()
                        .all(|n| !self.files.disabled(n))
            })
            .collect();
        let check = !affected.iter().all(|l| leaves.contains(l));
        for leaf in affected {
            if check {
                leaves.insert(leaf);
            } else {
                leaves.remove(&leaf);
            }
        }
    }

    fn preorder(&self) -> Vec<String> {
        let mut out = Vec::new();
        for root in self.files.children(None) {
            self.below(root, &mut out);
        }
        out
    }
}

#[test]
fn every_row_matches_a_direct_count_of_its_checked_leaves() {
    let mut rng = Xorshift(0x2545_f491_4f6c_dd1d);
    for case in 0..300 {
        let count = 2 + rng.below(30);
        let files = random_outline(&mut rng, count);
        let model = VercelLeafStrategy { files: &files };
        let keys = model.preorder();
        let expanded: Vec<String> = keys.iter().filter(|_| rng.chance(70)).cloned().collect();
        let first: Vec<String> = keys.iter().filter(|_| rng.chance(15)).cloned().collect();
        let mut leaves = model.expand(&first);
        let mut tree = Tree::none()
            .with_expanded(expanded)
            .with_checkboxes(first.clone());
        for press in 0..20 {
            let rows = tree.rows(&files);
            let what = format!("case {case}, press {press}, first {first:?}");
            let expected: Vec<String> = keys
                .iter()
                .filter(|k| leaves.contains(*k))
                .cloned()
                .collect();
            assert_eq!(tree.checked(&files), expected, "{what}");
            for row in rows.iter() {
                let under = model.leaves_under(row.key());
                let on = under.iter().filter(|l| leaves.contains(*l)).count();
                let count = match on {
                    0 => Unchecked,
                    n if n == under.len() => All,
                    _ => Partial,
                };
                assert_eq!(row.checked(), Some(count), "{what}: {}", row.key());
            }
            let key = rows.get(rng.below(rows.len())).unwrap().key().clone();
            let _ = tree.apply(&files, Input::Check(key.clone()));
            model.toggle(&mut leaves, &key);
        }
    }
}
