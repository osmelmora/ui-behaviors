use std::num::NonZeroUsize;
use std::ops::Range;

use ui_behaviors::grid::{Bounds, Changes, Landing, Outcome, Way};
use ui_behaviors::{Grid, Item, KeyName, KeyPress, LayoutDirection, Mods, Rectangular, RowKind};

use KeyName::*;
use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};

struct Cell {
    name: &'static str,
    disabled: bool,
    kind: RowKind,
}

impl Item for Cell {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

struct Sheet {
    cells: Vec<Cell>,
    columns: NonZeroUsize,
}

fn sheet(spec: &'static str) -> Sheet {
    let rows: Vec<&str> = spec.split('/').map(str::trim).collect();
    let columns = rows[0].split_whitespace().count();
    let cells = rows
        .iter()
        .flat_map(|row| row.split_whitespace())
        .map(|word| match word.strip_suffix('-') {
            Some(name) => Cell {
                name,
                disabled: true,
                kind: RowKind::Choice,
            },
            None => Cell {
                name: word,
                disabled: false,
                kind: RowKind::Choice,
            },
        })
        .collect();
    Sheet {
        cells,
        columns: NonZeroUsize::new(columns).unwrap(),
    }
}

fn numbered(enabled: Range<usize>) -> Sheet {
    const NAMES: [&str; 15] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
    ];
    let rows = enabled.end.div_ceil(3);
    Sheet {
        cells: (0..rows * 3)
            .map(|i| Cell {
                name: NAMES[i],
                disabled: !enabled.contains(&i),
                kind: RowKind::Choice,
            })
            .collect(),
        columns: NonZeroUsize::new(3).unwrap(),
    }
}

impl Sheet {
    fn grid(&self) -> Rectangular<'_, [Cell]> {
        Rectangular::new(&self.cells[..], self.columns).unwrap()
    }
}

const PAGE: NonZeroUsize = NonZeroUsize::new(2).unwrap();
const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};
const PRIMARY: Mods = Mods {
    primary: true,
    ..Mods::NONE
};
const BOTH: Mods = Mods {
    shift: true,
    primary: true,
    ..Mods::NONE
};

fn key(
    grid: &mut Grid<&'static str>,
    s: &Sheet,
    key: KeyName<'static>,
    mods: Mods,
) -> Outcome<&'static str> {
    on(grid, s, key, mods, Ltr)
}

fn on(
    grid: &mut Grid<&'static str>,
    s: &Sheet,
    key: KeyName<'static>,
    mods: Mods,
    dir: LayoutDirection,
) -> Outcome<&'static str> {
    let press = KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    };
    grid.on_key(&s.grid(), &press, PAGE, dir)
}

fn press(grid: &mut Grid<&'static str>, s: &Sheet, at: &'static str) {
    let out = grid.press(&s.grid(), &at, Mods::NONE);
    assert!(out.handled, "a press on {at}");
}

fn active(grid: &Grid<&'static str>, s: &Sheet) -> &'static str {
    s.cells[grid.active(&s.grid()).expect("an active cell")].name
}

fn selected(grid: &Grid<&'static str>, s: &Sheet) -> Vec<&'static str> {
    grid.selection(&s.grid()).selected_keys(&s.grid())
}

fn walk(
    grid: &mut Grid<&'static str>,
    s: &Sheet,
    keys: &[(KeyName<'static>, Mods)],
    dir: LayoutDirection,
) -> Vec<&'static str> {
    keys.iter()
        .map(|&(k, mods)| {
            let out = on(grid, s, k, mods, dir);
            assert!(out.handled, "{k:?} is the grid's");
            active(grid, s)
        })
        .collect()
}

const NO: Mods = Mods::NONE;

const THREE_BY_THREE: &str = "a1 b1 c1 / a2 b2 c2 / a3 b3 c3";

#[test]
fn before_any_input_the_first_enabled_cell_row_by_row_is_active() {
    let s = sheet("a1- b1- c1- / a2- b2 c2");
    assert_eq!(active(&Grid::none(), &s), "b2");
    let none = sheet("a1- b1-");
    assert_eq!(Grid::<&str>::none().active(&none.grid()), None);
}

#[test]
fn arrows_move_one_cell_and_stop_at_the_edges() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    let path = walk(
        &mut grid,
        &s,
        &[
            (Right, NO),
            (Down, NO),
            (Left, NO),
            (Up, NO),
            (Up, NO),
            (Left, NO),
            (Down, NO),
            (Down, NO),
            (Down, NO),
        ],
        Ltr,
    );
    assert_eq!(path, ["b1", "b2", "a2", "a1", "a1", "a1", "a2", "a3", "a3"]);
    let out = key(&mut grid, &s, Down, NO);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: Changes::default(),
            focus: false,
            reveal: Some("a3"),
            announce: None,
        },
        "at the last row Down is consumed and moves nothing"
    );
}

#[test]
fn arrows_pass_over_disabled_cells_in_their_row_or_column() {
    let s = sheet("a1 b1- c1 / a2- b2 c2 / a3 b3- c3-");
    let mut grid = Grid::none();
    assert_eq!(
        walk(
            &mut grid,
            &s,
            &[(Right, NO), (Down, NO), (Left, NO), (Down, NO), (Left, NO)],
            Ltr
        ),
        ["c1", "c2", "b2", "b2", "b2"],
        "Left from b2 finds no enabled cell before it in row 2, nor Down in column b"
    );
}

#[test]
fn right_to_left_swaps_left_and_right() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    assert_eq!(
        walk(
            &mut grid,
            &s,
            &[(Left, NO), (Left, NO), (Right, NO), (End, NO), (Home, NO)],
            Rtl
        ),
        ["b1", "c1", "b1", "c1", "a1"]
    );
}

#[test]
fn home_and_end_go_to_the_rows_ends() {
    let s = sheet("a1- b1 c1 d1- / a2 b2 c2 d2");
    let mut grid = Grid::none();
    assert_eq!(
        walk(&mut grid, &s, &[(End, NO), (Home, NO), (Down, NO)], Ltr),
        ["c1", "b1", "b2"]
    );
    assert_eq!(
        walk(&mut grid, &s, &[(End, NO), (Home, NO)], Ltr),
        ["d2", "a2"]
    );
}

#[test]
fn primary_with_home_and_end_reach_the_first_and_last_enabled_cell() {
    let ctrl_end = |enabled: Range<usize>, from: &'static str| {
        let s = numbered(enabled);
        let mut grid = Grid::none();
        press(&mut grid, &s, from);
        assert!(key(&mut grid, &s, End, PRIMARY).handled);
        active(&grid, &s)
    };
    let ctrl_home = |enabled: Range<usize>, from: &'static str| {
        let s = numbered(enabled);
        let mut grid = Grid::none();
        press(&mut grid, &s, from);
        assert!(key(&mut grid, &s, Home, PRIMARY).handled);
        active(&grid, &s)
    };
    assert_eq!(
        ctrl_end(0..13, "0"),
        "12",
        "row 4 holds one cell, at column 0"
    );
    assert_eq!(ctrl_home(2..12, "11"), "2", "row 0 starts at column 2");
    assert_eq!(ctrl_home(0..9, "7"), "0");
    assert_eq!(ctrl_end(0..9, "1"), "8");
}

#[test]
fn page_keys_move_a_page_of_rows_in_the_column() {
    let s = sheet("a1 b1 / a2 b2 / a3 b3 / a4 b4 / a5 b5 / a6 b6");
    let mut grid = Grid::none();
    press(&mut grid, &s, "b1");
    assert_eq!(
        walk(
            &mut grid,
            &s,
            &[
                (PageDown, NO),
                (PageDown, NO),
                (PageDown, NO),
                (PageUp, NO),
                (PageUp, NO),
                (PageUp, NO),
                (PageUp, NO),
            ],
            Ltr
        ),
        ["b3", "b5", "b6", "b4", "b2", "b1", "b1"]
    );
}

#[test]
fn a_page_onto_a_disabled_cell_takes_the_farthest_enabled_one_within_it() {
    let s = sheet("a1 / a2 / a3- / a4");
    let mut grid = Grid::none();
    assert_eq!(walk(&mut grid, &s, &[(PageDown, NO)], Ltr), ["a2"]);
    let s = sheet("a1 / a2- / a3- / a4");
    let mut grid = Grid::none();
    assert_eq!(
        walk(&mut grid, &s, &[(PageDown, NO)], Ltr),
        ["a4"],
        "none within the page: the next enabled one past it"
    );
}

#[test]
fn keys_the_grid_doesnt_bind_pass() {
    let s = sheet(THREE_BY_THREE);
    let alt = Mods { alt: true, ..NO };
    let secondary = Mods {
        secondary: true,
        ..NO
    };
    for (k, mods) in [
        (Right, PRIMARY),
        (Down, PRIMARY),
        (PageDown, PRIMARY),
        (Right, alt),
        (Right, secondary),
        (Enter, NO),
        (Space, NO),
        (Tab, NO),
        (F2, NO),
        (Escape, NO),
        (Text("a"), NO),
        (Shortcut('a'), PRIMARY),
        (Space, SHIFT),
    ] {
        let mut grid = Grid::none();
        let out = key(&mut grid, &s, k, mods);
        assert!(!out.handled, "{k:?} with {mods:?}");
        assert_eq!(active(&grid, &s), "a1");
    }
}

#[test]
fn a_moved_cell_keeps_focus_where_it_went() {
    let mut s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    press(&mut grid, &s, "b1");
    s.cells.reverse();
    assert_eq!(
        active(&grid, &s),
        "b1",
        "b1 is in the last row now, still active"
    );
    assert_eq!(walk(&mut grid, &s, &[(Up, NO)], Ltr), ["b2"]);
}

#[test]
fn a_removed_or_disabled_active_cell_hands_focus_to_the_next_enabled_cell() {
    let mut s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    press(&mut grid, &s, "b2");
    s.cells.drain(3..6);
    assert_eq!(
        active(&grid, &s),
        "b3",
        "the row of b2 is gone: the cell now where b2 was"
    );
    let mut s = sheet(THREE_BY_THREE);
    press(&mut grid, &s, "b2");
    s.cells[4].disabled = true;
    assert_eq!(active(&grid, &s), "c2");
    s.cells[5].disabled = true;
    s.cells[6].disabled = true;
    s.cells[7].disabled = true;
    s.cells[8].disabled = true;
    assert_eq!(active(&grid, &s), "a2", "nothing enabled after it");
}

fn bounds(top: usize, left: usize, bottom: usize, right: usize) -> Bounds {
    Bounds {
        top,
        left,
        bottom,
        right,
    }
}

const FOUR_BY_FOUR: &str = "a1 b1 c1 d1 / a2 b2 c2 d2 / a3 b3 c3 d3 / a4 b4 c4 d4";

#[test]
fn shift_arrows_grow_a_range_from_the_active_cell_and_focus_stays() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let out = key(&mut grid, &s, Right, SHIFT);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: Changes {
                active: false,
                selection: true
            },
            focus: false,
            reveal: Some("c2"),
            announce: Some(bounds(1, 1, 1, 2)),
        }
    );
    assert_eq!(selected(&grid, &s), ["b2", "c2"]);
    let out = key(&mut grid, &s, Down, SHIFT);
    assert_eq!(out.announce, Some(bounds(1, 1, 2, 2)));
    assert_eq!(out.reveal, Some("c3"));
    assert_eq!(selected(&grid, &s), ["b2", "c2", "b3", "c3"]);
    assert_eq!(active(&grid, &s), "b2");
    assert_eq!(grid.range(&s.grid()), Some(bounds(1, 1, 2, 2)));
    let out = key(&mut grid, &s, Left, SHIFT);
    assert_eq!(out.announce, Some(bounds(1, 1, 2, 1)));
    let out = key(&mut grid, &s, Left, SHIFT);
    assert_eq!(
        out.announce,
        Some(bounds(1, 0, 2, 1)),
        "past the anchor the rectangle turns"
    );
    assert_eq!(selected(&grid, &s), ["a2", "b2", "a3", "b3"]);
}

#[test]
fn a_shift_move_back_onto_the_anchor_selects_nothing_and_says_one_cell() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let _ = key(&mut grid, &s, Down, SHIFT);
    let out = key(&mut grid, &s, Up, SHIFT);
    assert_eq!(out.announce, Some(bounds(1, 1, 1, 1)));
    assert!(out.changes.selection);
    assert!(selected(&grid, &s).is_empty());
    assert_eq!(grid.range(&s.grid()), None);
}

#[test]
fn primary_shift_arrows_reach_the_edge_and_shift_home_and_end_the_row() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    assert_eq!(
        key(&mut grid, &s, Down, BOTH).announce,
        Some(bounds(1, 1, 3, 1))
    );
    assert_eq!(
        key(&mut grid, &s, End, SHIFT).announce,
        Some(bounds(1, 1, 3, 3)),
        "the far corner's row, b4, to its end"
    );
    assert_eq!(
        key(&mut grid, &s, Home, SHIFT).announce,
        Some(bounds(1, 0, 3, 1))
    );
    assert_eq!(
        key(&mut grid, &s, Home, BOTH).announce,
        Some(bounds(0, 0, 1, 1))
    );
    assert_eq!(
        key(&mut grid, &s, End, BOTH).announce,
        Some(bounds(1, 1, 3, 3))
    );
    assert_eq!(
        key(&mut grid, &s, Left, BOTH).announce,
        Some(bounds(1, 0, 3, 1))
    );
    assert_eq!(active(&grid, &s), "b2");
}

#[test]
fn right_to_left_shift_left_grows_toward_the_last_column() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let out = on(&mut grid, &s, Left, SHIFT, Rtl);
    assert_eq!(out.announce, Some(bounds(1, 1, 1, 2)));
    assert_eq!(selected(&grid, &s), ["b2", "c2"]);
}

#[test]
fn shift_space_takes_the_rows_primary_space_the_columns_and_primary_a_every_cell() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let out = key(&mut grid, &s, Space, SHIFT);
    assert_eq!(out.announce, Some(bounds(1, 0, 1, 3)));
    assert_eq!(selected(&grid, &s), ["a2", "b2", "c2", "d2"]);
    let _ = key(&mut grid, &s, Down, SHIFT);
    assert_eq!(
        grid.range(&s.grid()),
        Some(bounds(1, 0, 2, 3)),
        "the range's anchor is a2 now, and its far corner d3"
    );
    let out = key(&mut grid, &s, Space, PRIMARY);
    assert_eq!(out.announce, Some(bounds(0, 0, 3, 3)));
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "c3");
    let out = key(&mut grid, &s, Space, PRIMARY);
    assert_eq!(out.announce, Some(bounds(0, 2, 3, 2)));
    assert_eq!(selected(&grid, &s), ["c1", "c2", "c3", "c4"]);
    let out = key(&mut grid, &s, Shortcut('a'), PRIMARY);
    assert_eq!(out.announce, Some(bounds(0, 0, 3, 3)));
    assert_eq!(selected(&grid, &s).len(), 16);
    assert_eq!(active(&grid, &s), "c3");
    let again = key(&mut grid, &s, Shortcut('a'), PRIMARY);
    assert_eq!(
        (again.handled, again.changes, again.announce),
        (true, Changes::default(), None),
        "the same range again changes and says nothing"
    );
}

#[test]
fn escape_drops_a_range_and_passes_without_one() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let _ = key(&mut grid, &s, Right, SHIFT);
    let out = key(&mut grid, &s, Escape, NO);
    assert_eq!(out.announce, Some(bounds(1, 1, 1, 1)));
    assert!(selected(&grid, &s).is_empty());
    assert!(!key(&mut grid, &s, Escape, NO).handled);
}

#[test]
fn a_move_drops_the_range_and_says_nothing() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let _ = key(&mut grid, &s, Right, SHIFT);
    let out = key(&mut grid, &s, Down, NO);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: Changes {
                active: true,
                selection: true
            },
            focus: false,
            reveal: Some("b3"),
            announce: None,
        }
    );
    assert!(selected(&grid, &s).is_empty());
    let _ = key(&mut grid, &s, Right, SHIFT);
    let out = key(&mut grid, &s, PageDown, SHIFT);
    assert_eq!(
        (active(&grid, &s), out.changes.selection),
        ("b4", true),
        "Shift with a Page key moves as the key alone does"
    );
    let _ = key(&mut grid, &s, Right, SHIFT);
    assert!(!key(&mut grid, &s, Right, PRIMARY).handled);
    assert_eq!(
        selected(&grid, &s),
        ["b4", "c4"],
        "a key that passes keeps the range"
    );
}

#[test]
fn a_range_leaves_out_disabled_cells() {
    let s = sheet("a1 b1- c1 / a2 b2 c2-");
    let mut grid = Grid::multiple();
    let _ = key(&mut grid, &s, Shortcut('a'), PRIMARY);
    assert_eq!(selected(&grid, &s), ["a1", "c1", "a2", "b2"]);
    assert_eq!(grid.range(&s.grid()), Some(bounds(0, 0, 1, 2)));
}

#[test]
fn a_press_makes_its_cell_active_and_drops_the_range() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let _ = key(&mut grid, &s, Right, SHIFT);
    let out = grid.press(&s.grid(), &"d4", NO);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: Changes {
                active: true,
                selection: true
            },
            focus: true,
            reveal: Some("d4"),
            announce: None,
        }
    );
    assert!(selected(&grid, &s).is_empty());
}

#[test]
fn shift_press_selects_from_the_anchor_and_leaves_the_active_cell() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let out = grid.press(&s.grid(), &"c3", SHIFT);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: Changes {
                active: false,
                selection: true
            },
            focus: true,
            reveal: None,
            announce: None,
        }
    );
    assert_eq!(selected(&grid, &s), ["b2", "c2", "b3", "c3"]);
    let _ = grid.press(&s.grid(), &"a1", SHIFT);
    assert_eq!(grid.range(&s.grid()), Some(bounds(0, 0, 1, 1)));
    assert_eq!(active(&grid, &s), "b2");
}

#[test]
fn shift_press_before_any_cell_is_active_is_a_plain_press() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::multiple();
    let out = grid.press(&s.grid(), &"c3", SHIFT);
    assert!(out.changes.active);
    assert_eq!(active(&grid, &s), "c3");
    assert!(selected(&grid, &s).is_empty());
}

#[test]
fn a_press_on_a_disabled_or_missing_cell_changes_nothing() {
    let s = sheet("a1 b1- / a2 b2");
    let mut grid = Grid::multiple();
    let _ = key(&mut grid, &s, Shortcut('a'), PRIMARY);
    for at in ["b1", "z9"] {
        let out = grid.press(&s.grid(), &at, NO);
        assert_eq!(
            (out.handled, out.changes, out.focus),
            (false, Changes::default(), false),
            "{at}"
        );
    }
    assert_eq!(selected(&grid, &s), ["a1", "a2", "b2"]);
}

#[test]
fn without_selection_shift_moves_and_cells_read_unselected() {
    let s = sheet(FOUR_BY_FOUR);
    let mut grid = Grid::none();
    assert!(!grid.selects());
    assert_eq!(
        walk(&mut grid, &s, &[(Right, SHIFT), (End, SHIFT)], Ltr),
        ["b1", "d1"]
    );
    let out = grid.press(&s.grid(), &"a2", SHIFT);
    assert!(out.changes.active);
    assert!(selected(&grid, &s).is_empty());
    assert_eq!(grid.range(&s.grid()), None);
}

const SECONDARY: Mods = Mods {
    secondary: true,
    ..Mods::NONE
};

#[test]
fn control_counts_as_the_modifier_with_command_as_vercel_reads_either() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::multiple();
    assert_eq!(
        walk(&mut grid, &s, &[(End, SECONDARY), (Home, SECONDARY)], Ltr),
        ["c3", "a1"]
    );
    let both = Mods {
        shift: true,
        ..SECONDARY
    };
    assert_eq!(
        key(&mut grid, &s, Down, both).announce,
        Some(bounds(0, 0, 2, 0))
    );
    assert!(!key(&mut grid, &s, Right, SECONDARY).handled);
}

fn range_of(grid: &Grid<&'static str>, s: &Sheet) -> (Option<Bounds>, Vec<&'static str>) {
    (grid.range(&s.grid()), selected(grid, s))
}

fn a1_to_b2(spec: &'static str) -> (Grid<&'static str>, Sheet) {
    let s = sheet(spec);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "a1");
    let _ = key(&mut grid, &s, Right, SHIFT);
    let _ = key(&mut grid, &s, Down, SHIFT);
    (grid, s)
}

#[test]
fn a_range_covers_where_its_corners_are_after_the_app_reorders_cells() {
    let (grid, mut s) = a1_to_b2(THREE_BY_THREE);
    s.cells.swap(1, 8);
    assert_eq!(
        range_of(&grid, &s),
        (Some(bounds(0, 0, 1, 1)), vec!["a1", "c3", "a2", "b2"]),
        "c3 sits where b1 was, inside the rectangle from a1 to b2"
    );
}

fn remove(s: &mut Sheet, index: usize) {
    s.cells[index] = Cell {
        name: "new",
        disabled: false,
        kind: RowKind::Choice,
    };
}

#[test]
fn a_range_whose_anchor_the_app_removes_selects_nothing() {
    let (grid, mut s) = a1_to_b2(THREE_BY_THREE);
    remove(&mut s, 0);
    assert_eq!(range_of(&grid, &s), (None, vec![]));
}

#[test]
fn a_range_whose_far_corner_the_app_removes_selects_nothing() {
    let (mut grid, mut s) = a1_to_b2(THREE_BY_THREE);
    remove(&mut s, 4);
    assert_eq!(range_of(&grid, &s), (None, vec![]));
    let out = key(&mut grid, &s, Right, SHIFT);
    assert_eq!(
        (out.announce, active(&grid, &s)),
        (Some(bounds(0, 0, 0, 1)), "a1"),
        "the next Shift key starts a new range at the active cell"
    );
}

#[test]
fn a_range_whose_corner_cells_stop_being_selectable_keeps_the_rest_of_its_rectangle() {
    let (grid, mut s) = a1_to_b2(THREE_BY_THREE);
    s.cells[4].kind = RowKind::Separator;
    assert_eq!(
        range_of(&grid, &s),
        (Some(bounds(0, 0, 1, 1)), vec!["a1", "b1", "a2"]),
        "b2 still bounds the rectangle"
    );
    s.cells[4].kind = RowKind::Choice;
    s.cells[0].disabled = true;
    assert_eq!(
        range_of(&grid, &s),
        (Some(bounds(0, 0, 1, 1)), vec!["b1", "a2", "b2"]),
        "a1 still bounds the rectangle"
    );
}

#[test]
fn a_range_covers_where_its_corners_are_after_the_column_count_changes() {
    let (grid, mut s) = a1_to_b2("a1 b1 c1 / a2 b2 c2 / a3 b3 c3 / a4 b4 c4");
    s.columns = NonZeroUsize::new(4).unwrap();
    assert_eq!(
        range_of(&grid, &s),
        (Some(bounds(0, 0, 1, 0)), vec!["a1", "b2"]),
        "in rows of four, b2 is at row 1, column 0"
    );
}

#[test]
fn a_range_says_and_reports_only_the_rows_and_columns_its_selected_cells_fill() {
    let s = sheet("a1- b1");
    let mut grid = Grid::multiple();
    let out = key(&mut grid, &s, Home, SHIFT);
    assert_eq!(out.announce, Some(bounds(0, 1, 0, 1)));
    assert_eq!(range_of(&grid, &s), (Some(bounds(0, 1, 0, 1)), vec!["b1"]));
    let s = sheet("a1 b1 / a2- b2-");
    let mut grid = Grid::multiple();
    let out = key(&mut grid, &s, Down, SHIFT);
    assert_eq!(out.announce, Some(bounds(0, 0, 0, 0)), "a2 is disabled");
    let out = key(&mut grid, &s, Right, SHIFT);
    assert_eq!(out.announce, Some(bounds(0, 0, 0, 1)));
    assert_eq!(
        range_of(&grid, &s),
        (Some(bounds(0, 0, 0, 1)), vec!["a1", "b1"])
    );
}

fn select(grid: &mut Grid<&'static str>, s: &Sheet, from: &'static str, to: &'static str) -> Seen {
    let out = grid.select(&s.grid(), &from, &to);
    assert_eq!((out.focus, out.reveal), (false, None), "{from} to {to}");
    (out.handled, out.changes, out.announce)
}

type Seen = (bool, Changes, Option<Bounds>);

fn changed(active: bool, selection: bool) -> Changes {
    Changes { active, selection }
}

#[test]
fn select_makes_its_first_cell_active_and_selects_to_the_other_either_way() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::multiple();
    assert_eq!(
        select(&mut grid, &s, "b2", "a3"),
        (true, changed(true, true), Some(bounds(1, 0, 2, 1)))
    );
    assert_eq!(active(&grid, &s), "b2");
    assert_eq!(selected(&grid, &s), ["a2", "b2", "a3", "b3"]);
    assert_eq!(
        select(&mut grid, &s, "b2", "c1"),
        (true, changed(false, true), Some(bounds(0, 1, 1, 2)))
    );
    assert_eq!(selected(&grid, &s), ["b1", "c1", "b2", "c2"]);
    assert_eq!(
        select(&mut grid, &s, "b2", "c1"),
        (true, changed(false, false), None),
        "the same range again"
    );
    let out = key(&mut grid, &s, Left, SHIFT);
    assert_eq!(
        out.announce,
        Some(bounds(0, 1, 1, 1)),
        "a Shift key moves the corner it selected to"
    );
}

#[test]
fn select_from_a_cell_to_itself_selects_nothing_and_says_the_one_cell() {
    let (mut grid, s) = a1_to_b2(THREE_BY_THREE);
    assert_eq!(
        select(&mut grid, &s, "c3", "c3"),
        (true, changed(true, true), Some(bounds(2, 2, 2, 2)))
    );
    assert_eq!(range_of(&grid, &s), (None, vec![]));
    assert_eq!(active(&grid, &s), "c3");
}

#[test]
fn select_takes_a_disabled_cell_at_either_end_and_makes_only_an_enabled_one_active() {
    let s = sheet("a1 b1- c1 / a2 b2 c2-");
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "c1");
    assert_eq!(
        select(&mut grid, &s, "a1", "c2"),
        (true, changed(true, true), Some(bounds(0, 0, 1, 2)))
    );
    assert_eq!(selected(&grid, &s), ["a1", "c1", "a2", "b2"]);
    assert_eq!(
        select(&mut grid, &s, "b1", "c2"),
        (true, changed(false, true), Some(bounds(0, 1, 1, 2)))
    );
    assert_eq!(
        (active(&grid, &s), selected(&grid, &s)),
        ("a1", vec!["c1", "b2"])
    );
}

#[test]
fn select_changes_nothing_without_both_cells_or_an_enabled_one() {
    let (mut grid, s) = a1_to_b2(THREE_BY_THREE);
    let before = range_of(&grid, &s);
    let nothing = (false, changed(false, false), None);
    assert_eq!(select(&mut grid, &s, "z9", "c3"), nothing);
    assert_eq!(select(&mut grid, &s, "c3", "z9"), nothing);
    assert_eq!((active(&grid, &s), range_of(&grid, &s)), ("a1", before));
    let s = sheet("a1- b1-");
    let mut grid = Grid::multiple();
    assert_eq!(select(&mut grid, &s, "a1", "b1"), nothing);
    assert_eq!(range_of(&grid, &s), (None, vec![]));
}

#[test]
fn select_without_selection_only_moves_the_active_cell() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    assert_eq!(
        select(&mut grid, &s, "b2", "c3"),
        (true, changed(true, false), None)
    );
    assert_eq!(active(&grid, &s), "b2");
    assert_eq!(grid.range(&s.grid()), None);
}

#[test]
fn a_drag_goes_on_from_the_pressed_cell_until_it_ends_and_keeps_its_range() {
    let (mut grid, s) = a1_to_b2(THREE_BY_THREE);
    assert!(!grid.dragging());
    let out = grid.start_drag(&s.grid(), &"c2", Mods::NONE);
    assert_eq!(
        out,
        Outcome {
            handled: true,
            changes: changed(true, true),
            focus: true,
            reveal: None,
            announce: None,
        }
    );
    assert_eq!(
        (active(&grid, &s), selected(&grid, &s), grid.dragging()),
        ("c2", vec![], true)
    );
    let _ = select(&mut grid, &s, "c2", "b3");
    assert!(grid.dragging());
    grid.end_drag();
    assert!(!grid.dragging());
    assert_eq!(selected(&grid, &s), ["b2", "c2", "b3", "c3"]);
}

#[test]
fn a_drag_with_shift_selects_to_its_pressed_cell_and_goes_no_further() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "b2");
    let out = grid.start_drag(&s.grid(), &"c3", SHIFT);
    assert!(out.handled && out.focus);
    assert_eq!(
        (active(&grid, &s), selected(&grid, &s), grid.dragging()),
        ("b2", vec!["b2", "c2", "b3", "c3"], false)
    );
    let mut fresh = Grid::multiple();
    let _ = fresh.start_drag(&s.grid(), &"c3", SHIFT);
    assert_eq!(
        (active(&fresh, &s), selected(&fresh, &s), fresh.dragging()),
        ("c3", vec![], true),
        "before any cell is active, Shift selects nothing"
    );
}

#[test]
fn no_drag_starts_on_a_disabled_or_missing_cell_or_without_selection() {
    let s = sheet("a1 b1- / a2 b2");
    for pressed in ["b1", "z9"] {
        let mut grid = Grid::multiple();
        let out = grid.start_drag(&s.grid(), &pressed, Mods::NONE);
        assert_eq!((out.handled, grid.dragging()), (false, false), "{pressed}");
    }
    let mut grid = Grid::none();
    let out = grid.start_drag(&s.grid(), &"b2", Mods::NONE);
    assert_eq!(
        (out.handled, active(&grid, &s), grid.dragging()),
        (true, "b2", false)
    );
}

#[test]
fn a_target_is_the_active_cell_or_the_rows_and_columns_the_selected_cells_fill() {
    let s = sheet("a1- b1 c1 / a2- b2- c2 / a3- b3 c3");
    let mut grid = Grid::multiple();
    assert_eq!(grid.target(&s.grid()), Some(bounds(0, 1, 0, 1)), "b1 alone");
    let _ = select(&mut grid, &s, "b3", "a1");
    assert_eq!(
        grid.target(&s.grid()),
        Some(bounds(0, 1, 2, 1)),
        "column a holds no enabled cell, and b2 is between two"
    );
    let mut grid = Grid::none();
    press(&mut grid, &s, "c2");
    assert_eq!(grid.target(&s.grid()), Some(bounds(1, 2, 1, 2)));
    let none = sheet("a1- b1-");
    assert_eq!(Grid::multiple().target(&none.grid()), None);
}

fn landing(s: &Sheet, at: &'static str, rows: &[&[&str]]) -> Option<Landing<&'static str>> {
    let rows = (rows.iter())
        .map(|row| row.iter().map(|text| (*text).to_owned()).collect())
        .collect();
    Landing::at(&s.grid(), &at, rows)
}

fn lands(
    cells: &[(&'static str, &str)],
    from: &'static str,
    to: &'static str,
) -> Option<Landing<&'static str>> {
    let cells = (cells.iter())
        .map(|&(key, text)| (key, text.to_owned()))
        .collect();
    Some(Landing { cells, from, to })
}

#[test]
fn a_paste_lands_from_its_cell_on_and_stops_at_the_grids_last_row_and_column() {
    let s = sheet(THREE_BY_THREE);
    let block: &[&[&str]] = &[&["1", "2"], &["3", "4"]];
    for (at, expected) in [
        (
            "a1",
            lands(
                &[("a1", "1"), ("b1", "2"), ("a2", "3"), ("b2", "4")],
                "a1",
                "b2",
            ),
        ),
        ("c1", lands(&[("c1", "1"), ("c2", "3")], "c1", "c2")),
        ("b3", lands(&[("b3", "1"), ("c3", "2")], "b3", "c3")),
        ("c3", lands(&[("c3", "1")], "c3", "c3")),
    ] {
        assert_eq!(landing(&s, at, block), expected, "at {at}");
    }
}

#[test]
fn a_paste_passes_over_disabled_cells_without_shifting_the_rest() {
    let s = sheet("a1- b1 c1 / a2 b2- c2");
    assert_eq!(
        landing(&s, "a1", &[&["1", "2", "3"], &["4", "5", "6"]]),
        lands(
            &[("b1", "2"), ("c1", "3"), ("a2", "4"), ("c2", "6")],
            "a1",
            "c2"
        )
    );
    assert_eq!(landing(&s, "b2", &[&["1"]]), lands(&[], "b2", "b2"));
}

#[test]
fn a_paste_of_uneven_rows_covers_the_widest_and_writes_only_the_texts_it_has() {
    let s = sheet(THREE_BY_THREE);
    assert_eq!(
        landing(&s, "a1", &[&["1"], &[], &["2", ""]]),
        lands(&[("a1", "1"), ("a3", "2"), ("b3", "")], "a1", "b3"),
        "an empty text is a text"
    );
}

#[test]
fn a_paste_of_nothing_or_on_a_cell_the_app_removed_lands_nowhere() {
    let s = sheet(THREE_BY_THREE);
    assert_eq!(landing(&s, "a1", &[]), None);
    assert_eq!(landing(&s, "a1", &[&[], &[]]), None);
    assert_eq!(landing(&s, "z9", &[&["1"]]), None);
}

#[test]
fn a_paste_is_as_wide_as_the_rows_that_fit() {
    let s = sheet(THREE_BY_THREE);
    assert_eq!(
        landing(&s, "b3", &[&["1"], &["2", "3", "4"]]),
        lands(&[("b3", "1")], "b3", "b3"),
        "the wide row is past the last row"
    );
    assert_eq!(landing(&s, "a3", &[&[], &["1", "2"]]), None);
}

fn step(
    grid: &mut Grid<&'static str>,
    s: &Sheet,
    from: &'static str,
    way: Way,
) -> Outcome<&'static str> {
    grid.step(&s.grid(), &from, way)
}

#[test]
fn a_step_makes_the_next_cell_that_way_from_a_cell_active_and_drops_the_range() {
    let (mut grid, s) = a1_to_b2(THREE_BY_THREE);
    assert_eq!(
        step(&mut grid, &s, "b2", Way::Down),
        Outcome {
            handled: true,
            changes: changed(true, true),
            focus: false,
            reveal: Some("b3"),
            announce: None,
        }
    );
    assert_eq!(
        (active(&grid, &s), range_of(&grid, &s)),
        ("b3", (None, vec![]))
    );
    for (way, lands) in [
        (Way::Up, "b1"),
        (Way::NextColumn, "c2"),
        (Way::PreviousColumn, "a2"),
    ] {
        let _ = step(&mut grid, &s, "b2", way);
        assert_eq!(active(&grid, &s), lands, "{way:?} from b2");
    }
}

#[test]
fn a_step_goes_by_column_order_whatever_the_layout_direction() {
    let s = sheet(THREE_BY_THREE);
    let mut grid = Grid::none();
    let _ = on(&mut grid, &s, Left, NO, Rtl);
    assert_eq!(
        active(&grid, &s),
        "b1",
        "Left goes to the next column right to left"
    );
    let _ = step(&mut grid, &s, "b1", Way::NextColumn);
    assert_eq!(active(&grid, &s), "c1");
}

#[test]
fn a_step_passes_over_disabled_cells_and_stays_at_the_grids_edge() {
    let s = sheet("a1 b1- c1 / a2- b2 c2 / a3 b3- c3-");
    let mut grid = Grid::none();
    for (from, way, lands) in [
        ("a1", Way::NextColumn, "c1"),
        ("a1", Way::Down, "a3"),
        ("c1", Way::NextColumn, "c1"),
        ("b2", Way::Down, "b2"),
        ("c2", Way::PreviousColumn, "b2"),
    ] {
        let out = step(&mut grid, &s, from, way);
        assert_eq!(
            (out.handled, active(&grid, &s), out.reveal),
            (true, lands, Some(lands)),
            "{way:?} from {from}"
        );
    }
    let out = step(&mut grid, &s, "b2", Way::Down);
    assert_eq!(
        out.changes,
        Changes::default(),
        "at the edge the step changes nothing"
    );
}

#[test]
fn a_step_from_a_disabled_cell_with_nothing_that_way_leaves_the_active_cell() {
    let s = sheet("a1 b1 / a2 b2-");
    let mut grid = Grid::multiple();
    press(&mut grid, &s, "a1");
    let _ = key(&mut grid, &s, Right, SHIFT);
    let out = step(&mut grid, &s, "b2", Way::NextColumn);
    assert_eq!(
        (out.handled, out.changes, out.reveal),
        (true, changed(false, true), Some("a1"))
    );
    assert_eq!(
        (active(&grid, &s), range_of(&grid, &s)),
        ("a1", (None, vec![]))
    );
    let _ = step(&mut grid, &s, "b2", Way::Up);
    assert_eq!(active(&grid, &s), "b1");
}

#[test]
fn a_step_from_a_missing_cell_or_in_a_grid_with_no_enabled_cell_changes_nothing() {
    let (mut grid, s) = a1_to_b2(THREE_BY_THREE);
    let before = range_of(&grid, &s);
    let out = step(&mut grid, &s, "z9", Way::Down);
    assert_eq!((out.handled, out.changes), (false, Changes::default()));
    assert_eq!((active(&grid, &s), range_of(&grid, &s)), ("a1", before));
    let s = sheet("a1- b1-");
    let mut grid = Grid::none();
    assert!(!step(&mut grid, &s, "a1", Way::NextColumn).handled);
}
