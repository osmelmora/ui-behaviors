mod common;

use common::outline::{Files, Node, Parsed, keys, parse, shown};
use ui_behaviors::Tree;
use ui_behaviors::tree::{Disclosure, Kind, OutlineError, audit};

const SIDEBAR: &str = "
Fruits+
  Apple
  Banana
  !Bitter melon
Vegetables+
  Leafy+
    Kale
    Chard
  Roots
    Beet
!Locked
  Key
Remote?
Empty/
Zucchini
";

fn sidebar() -> (Files, Tree<String>) {
    let Parsed { files, expanded } = parse(SIDEBAR);
    (files, Tree::single(false).with_expanded(expanded))
}

#[test]
fn the_walk_lists_top_level_rows_and_enters_only_expanded_branches() {
    let (files, tree) = sidebar();
    assert_eq!(
        shown(&tree.rows(&files)),
        [
            "+Fruits <",
            "  Apple",
            "  Banana",
            "  !Bitter melon",
            "+Vegetables",
            "  +Leafy",
            "    Kale",
            "    Chard",
            "  -Roots",
            "-!Locked",
            "-Remote",
            "-Empty",
            "Zucchini",
        ]
    );
}

#[test]
fn levels_positions_and_set_sizes_count_siblings_not_visible_rows() {
    let (files, tree) = sidebar();
    let rows = tree.rows(&files);
    let place: Vec<(&str, u32, usize, usize)> = rows
        .iter()
        .map(|r| (r.key().as_str(), r.level(), r.position(), r.set_size()))
        .collect();
    assert_eq!(
        place,
        [
            ("Fruits", 1, 1, 6),
            ("Apple", 2, 1, 3),
            ("Banana", 2, 2, 3),
            ("Bitter melon", 2, 3, 3),
            ("Vegetables", 1, 2, 6),
            ("Leafy", 2, 1, 2),
            ("Kale", 3, 1, 2),
            ("Chard", 3, 2, 2),
            ("Roots", 2, 2, 2),
            ("Locked", 1, 3, 6),
            ("Remote", 1, 4, 6),
            ("Empty", 1, 5, 6),
            ("Zucchini", 1, 6, 6),
        ]
    );
}

#[test]
fn a_rows_parent_index_is_above_it_and_names_its_parent() {
    let (files, tree) = sidebar();
    let rows = tree.rows(&files);
    for (i, row) in rows.iter().enumerate() {
        match row.parent() {
            None => assert_eq!(row.level(), 1, "{:?} is top level", row.key()),
            Some(p) => {
                assert!(p < i, "{:?}'s parent is above it", row.key());
                let parent = rows.get(p).unwrap();
                assert_eq!(files.nodes[row.key()].parent.as_ref(), Some(parent.key()));
                assert_eq!(parent.level() + 1, row.level());
            }
        }
        assert_eq!(rows.index_of(row.key()), Some(i));
    }
}

#[test]
fn disclosure_reads_the_apps_kind_and_the_expanded_keys() {
    let (files, _) = sidebar();
    let tree =
        Tree::single(false).with_expanded(["Fruits", "Remote", "Empty", "Apple"].map(String::from));
    let rows = tree.rows(&files);
    let of = |key: &str| {
        rows.get(rows.index_of(&key.to_owned()).unwrap())
            .unwrap()
            .disclosure()
    };
    assert_eq!(of("Fruits"), Disclosure::Expanded);
    assert_eq!(of("Vegetables"), Disclosure::Collapsed);
    assert_eq!(
        of("Apple"),
        Disclosure::Leaf,
        "an expanded key on a leaf stays a leaf"
    );
    assert_eq!(
        of("Remote"),
        Disclosure::Collapsed,
        "an expanded key on a branch the app hasn't listed reads collapsed"
    );
    assert_eq!(
        of("Empty"),
        Disclosure::Expanded,
        "an empty folder opens on nothing"
    );
    assert_eq!(
        rows.get(rows.index_of(&"Empty".to_owned()).unwrap() + 1)
            .unwrap()
            .key(),
        "Zucchini"
    );
    assert_eq!(
        Disclosure::Leaf.expanded(),
        None,
        "only branches carry expanded"
    );
    assert_eq!(Disclosure::Loading.expanded(), Some(false));
    assert_eq!(Disclosure::Failed.expanded(), Some(false));
    assert!(Disclosure::Loading.busy() && !Disclosure::Collapsed.busy());
}

#[test]
fn an_expanded_key_under_a_collapsed_ancestor_stays_hidden() {
    let Parsed { files, expanded } = parse(SIDEBAR);
    let tree =
        Tree::single(false).with_expanded(expanded.into_iter().filter(|k| k != "Vegetables"));
    let rows = tree.rows(&files);
    assert_eq!(rows.index_of(&"Leafy".to_owned()), None);
    assert_eq!(rows.index_of(&"Kale".to_owned()), None);
    assert!(shown(&rows).contains(&"-Vegetables".to_owned()));
}

#[test]
fn the_rows_follow_the_apps_data_on_the_next_call() {
    let (mut files, tree) = sidebar();
    files.remove("Banana");
    files.disable("Apple", true);
    files.list("Remote", &["Doc 1"]);
    let tree = tree.with_expanded(["Remote".to_owned()]);
    let rows = tree.rows(&files);
    assert_eq!(
        &shown(&rows)[..3],
        ["+Fruits <", "  !Apple", "  !Bitter melon"]
    );
    assert!(keys(&rows).contains(&"Doc 1"));
    assert_eq!(rows.get(1).unwrap().set_size(), 2);
}

#[test]
fn a_duplicate_or_cyclic_key_is_listed_once_and_not_entered() {
    let (mut files, tree) = sidebar();
    files
        .nodes
        .get_mut("Leafy")
        .unwrap()
        .children
        .push("Fruits".into());
    files.roots.push("Kale".into());
    let rows = tree.rows(&files);
    let listed = keys(&rows);
    for key in ["Fruits", "Kale"] {
        assert_eq!(
            listed.iter().filter(|k| **k == key).count(),
            1,
            "{key} once"
        );
    }
    assert_eq!(listed.len(), 13, "the walk ended: {listed:?}");
}

#[test]
fn audit_accepts_a_lawful_outline() {
    let (files, _) = sidebar();
    assert_eq!(audit(&files), Ok(()));
}

#[test]
fn audit_reports_a_duplicate_key_a_cycle_and_a_wrong_parent() {
    let (mut files, _) = sidebar();
    files
        .nodes
        .get_mut("Fruits")
        .unwrap()
        .children
        .push("Apple".into());
    assert_eq!(
        audit(&files),
        Err(OutlineError::DuplicateKey {
            key: "Apple".into()
        })
    );
    let (mut files, _) = sidebar();
    files
        .nodes
        .get_mut("Kale")
        .unwrap()
        .children
        .push("Vegetables".into());
    files.nodes.get_mut("Kale").unwrap().kind = Kind::Branch;
    assert_eq!(
        audit(&files),
        Err(OutlineError::DuplicateKey {
            key: "Vegetables".into()
        }),
        "a cycle ends the audit"
    );
    let (mut files, _) = sidebar();
    files.nodes.insert(
        "Stray".into(),
        Node {
            parent: Some("Fruits".into()),
            children: Vec::new(),
            disabled: false,
            kind: Kind::Leaf,
        },
    );
    files
        .nodes
        .get_mut("Roots")
        .unwrap()
        .children
        .push("Stray".into());
    assert_eq!(
        audit(&files),
        Err(OutlineError::WrongParent {
            key: "Stray".into(),
            listed_under: Some("Roots".into()),
            parent: Some("Fruits".into()),
        })
    );
}

#[test]
fn with_nothing_selected_the_first_row_is_active() {
    let (files, tree) = sidebar();
    assert_eq!(tree.rows(&files).active(), Some(0));
    let empty = Files::default();
    let rows = tree.rows(&empty);
    assert!(rows.is_empty());
    assert_eq!(rows.active(), None);
}

#[test]
fn the_walk_reads_each_visible_row_once_and_lists_only_expanded_children() {
    let (files, tree) = sidebar();
    files.calls.reset();
    let rows = tree.rows(&files);
    let visible = rows.len();
    let expanded = rows
        .iter()
        .filter(|r| r.disclosure() == Disclosure::Expanded)
        .count();
    assert_eq!(files.calls.kind.get(), visible);
    assert_eq!(files.calls.disabled.get(), visible);
    assert_eq!(
        files.calls.children.get(),
        expanded + 1,
        "the top level and each open branch"
    );
    assert_eq!(files.calls.parent.get(), 0);
    assert_eq!(files.calls.label.get(), 0);
}
