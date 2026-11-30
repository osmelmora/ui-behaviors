mod common;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;
use std::num::NonZeroUsize;

use common::outline::{Files, Node, parse};
use ui_behaviors::tree::Kind;
use ui_behaviors::{
    ActivationSelection, Collection, Item, OutlineOrder, RangeMode, RangeOrder, Rectangular,
    RowKind, Selection,
};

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

type At = (&'static str, u8);

#[derive(Clone, Debug)]
struct Cell {
    at: At,
    disabled: bool,
    kind: RowKind,
}

impl Item for Cell {
    type Key = At;
    fn key(&self) -> At {
        self.at
    }
    fn label(&self) -> &str {
        self.at.0
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

const FOUR: NonZeroUsize = NonZeroUsize::new(4).unwrap();

fn grid(rows: &[&'static str]) -> Vec<Cell> {
    rows.iter()
        .flat_map(|&row| {
            (0..4).map(move |col| Cell {
                at: (row, col),
                disabled: false,
                kind: RowKind::Choice,
            })
        })
        .collect()
}

fn drag(cells: &[Cell], from: At, to: At) -> Vec<At> {
    let grid = Rectangular::new(cells, FOUR).expect("whole rows");
    let mut s = Selection::multi(false);
    s.activate(&grid, None, &from, ActivationSelection::Toggle);
    s.activate(&grid, Some(&from), &to, ADD);
    s.selected_keys(&grid)
}

#[test]
fn a_range_covers_the_rectangle_between_its_corners() {
    let cells = grid(&["a", "b", "c"]);
    let rectangle = [("a", 1), ("a", 2), ("b", 1), ("b", 2), ("c", 1), ("c", 2)];
    assert_eq!(drag(&cells, ("a", 1), ("c", 2)), rectangle);
    assert_eq!(
        drag(&cells, ("c", 2), ("a", 1)),
        rectangle,
        "corners swapped"
    );
    assert_eq!(
        drag(&cells, ("a", 2), ("c", 1)),
        rectangle,
        "the other diagonal"
    );
}

#[test]
fn a_range_in_one_row_or_one_column_is_a_line() {
    let cells = grid(&["a", "b", "c"]);
    assert_eq!(
        drag(&cells, ("b", 3), ("b", 0)),
        [("b", 0), ("b", 1), ("b", 2), ("b", 3)]
    );
    assert_eq!(
        drag(&cells, ("a", 3), ("c", 3)),
        [("a", 3), ("b", 3), ("c", 3)]
    );
}

#[test]
fn a_range_leaves_out_disabled_and_header_cells() {
    let mut cells = grid(&["a", "b", "c"]);
    cells[5].disabled = true;
    cells[6].kind = RowKind::GroupHeader;
    assert_eq!(
        drag(&cells, ("a", 1), ("c", 2)),
        [("a", 1), ("a", 2), ("c", 1), ("c", 2)],
        "(b, 1) is disabled and (b, 2) is a header"
    );
}

#[test]
fn a_range_runs_from_where_the_anchor_cell_is_now() {
    let mut cells = grid(&["a", "b", "c"]);
    let mut s = Selection::multi(false);
    let grid = Rectangular::new(&cells[..], FOUR).unwrap();
    s.activate(&grid, None, &("a", 1), ActivationSelection::Toggle);
    cells.rotate_left(4);
    let grid = Rectangular::new(&cells[..], FOUR).unwrap();
    assert!(s.activate(&grid, None, &("c", 3), ADD));
    assert_eq!(
        s.selected_keys(&grid),
        [("c", 1), ("c", 2), ("c", 3), ("a", 1), ("a", 2), ("a", 3)],
        "the rows are b, c, a now, so the rectangle spans rows c and a"
    );
}

#[test]
fn new_refuses_cells_that_dont_fill_whole_rows() {
    let three = NonZeroUsize::new(3).unwrap();
    let cells = grid(&["a", "b"]);
    let err = Rectangular::new(&cells[..7], three).unwrap_err();
    assert_eq!((err.cells, err.columns), (7, three));
    assert_eq!(
        err.to_string(),
        "7 cells don't fill whole rows of 3 columns"
    );
    assert!(Rectangular::new(&cells[..6], three).is_ok());
    assert!(Rectangular::new(&cells[..0], three).is_ok(), "no rows");
}

#[test]
fn a_range_leaves_out_places_past_the_last_cell_when_the_cells_shrink_after_new() {
    struct Shrinking(RefCell<Vec<Cell>>);
    impl Collection for Shrinking {
        type Key = At;
        fn len(&self) -> usize {
            self.0.borrow().len()
        }
        fn key(&self, index: usize) -> At {
            self.0.borrow()[index].at
        }
        fn label(&self, index: usize) -> Cow<'_, str> {
            Cow::Borrowed(self.0.borrow()[index].at.0)
        }
    }

    let cells = Shrinking(RefCell::new(grid(&["a", "b"])));
    let grid = Rectangular::new(&cells, FOUR).expect("two whole rows");
    cells.0.borrow_mut().pop();
    let mut visited = Vec::new();
    grid.visit_range(3, 6, |i| visited.push(i));
    assert_eq!(
        visited,
        [2, 3, 6],
        "(b, 3) at index 7 is gone, and every index is below len()"
    );
    let mut s = Selection::multi(false);
    s.activate(&grid, None, &("a", 3), ActivationSelection::Toggle);
    assert!(s.activate(&grid, Some(&("a", 3)), &("b", 2), ADD));
    assert_eq!(s.selected_keys(&grid), [("a", 2), ("a", 3), ("b", 2)]);
}

#[test]
fn a_rectangle_says_its_columns_and_rows_a_short_last_row_counted() {
    struct Shrinking(RefCell<Vec<Cell>>);
    impl Collection for Shrinking {
        type Key = At;
        fn len(&self) -> usize {
            self.0.borrow().len()
        }
        fn key(&self, index: usize) -> At {
            self.0.borrow()[index].at
        }
        fn label(&self, index: usize) -> Cow<'_, str> {
            Cow::Borrowed(self.0.borrow()[index].at.0)
        }
    }

    let cells = Shrinking(RefCell::new(grid(&["a", "b", "c"])));
    let grid = Rectangular::new(&cells, FOUR).expect("three whole rows");
    assert_eq!((grid.columns(), grid.rows()), (FOUR, 3));
    cells.0.borrow_mut().truncate(5);
    assert_eq!(grid.rows(), 2, "row b keeps one cell");
    cells.0.borrow_mut().clear();
    assert_eq!(grid.rows(), 0);
}
