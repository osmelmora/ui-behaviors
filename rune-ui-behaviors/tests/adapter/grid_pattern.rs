use crate::common;

use std::cell::Cell;
use std::num::NonZeroUsize;

use common::drive::FRAME;
use rune::{Cx, El, Env, KeyEvent, LiveRegion, Runtime, ScrollSpec, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedCell, ExpectedGridSelection, GridPattern, Pattern, PatternReport, check_pattern,
};
use rune_ui_behaviors::{Grid, lens};
use ui_behaviors::{Collection, Grid as Pure, Item, LayoutDirection, Rectangular};

const SEATS: [&str; 4] = [
    "A1 A2 A3- A4 A5",
    "B1 B2 B3 B4- B5",
    "C1- C2 C3 C4 C5",
    "D1 D2 D3 D4 D5-",
];
const PAGE: usize = 2;
const CELL_H: f32 = 24.0;

struct Seat {
    name: &'static str,
    taken: bool,
}

impl Item for Seat {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.taken
    }
}

fn seats() -> Vec<Seat> {
    SEATS
        .iter()
        .flat_map(|row| row.split_whitespace())
        .map(|word| Seat {
            name: word.trim_end_matches('-'),
            taken: word.ends_with('-'),
        })
        .collect()
}

struct App {
    seats: Vec<Seat>,
    grid: Pure<&'static str>,
    dir: LayoutDirection,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through commits
    /// no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    wrong: Option<Wrong>,
}

/// What a grid does wrong with a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    SelectsNothing,
    KeepsTheRangeOnTheWayBack,
    DropsTheRangeOnRelease,
    MovesTheActiveCell,
    SaysTheSize,
    IgnoresASlide,
    StartsOverWithShift,
}

/// A fault and what it has seen of the drags so far.
struct Wrong {
    fault: Fault,
    dragging: bool,
    dragged: bool,
    /// The active cell when no drag is on.
    rested: &'static str,
    /// The cell this drag last selected to.
    reached: Option<&'static str>,
}

/// Undoes or adds to what the grid did since the last frame, as the fault says.
fn go_wrong(s: &mut App, tx: &mut Tx) -> bool {
    let Some(wrong) = &mut s.wrong else {
        return false;
    };
    let columns = five(&s.seats);
    let cells = Rectangular::new(&s.seats, columns).unwrap();
    let dragging = s.grid.dragging();
    let ended = wrong.dragging && !dragging;
    if dragging && !wrong.dragging {
        wrong.reached = None;
    }
    (wrong.dragging, wrong.dragged) = (dragging, wrong.dragged || dragging);
    let at = s.grid.active(&cells).unwrap();
    let active = cells.key(at);
    let far = s.grid.range(&cells).map(|b| {
        let opposite = |here, start, end| if here == start { end } else { start };
        let row = opposite(at / columns, b.top, b.bottom);
        cells.key(row * columns.get() + opposite(at % columns, b.left, b.right))
    });
    let select = match (wrong.fault, far) {
        (Fault::SelectsNothing, Some(_)) if dragging => Some((active, active)),
        (Fault::KeepsTheRangeOnTheWayBack, None) if dragging => {
            wrong.reached.map(|reached| (active, reached))
        }
        (Fault::DropsTheRangeOnRelease, Some(_)) if ended => Some((active, active)),
        (Fault::MovesTheActiveCell, Some(far)) if dragging && active < far => Some((far, active)),
        (Fault::SaysTheSize, Some(_)) if dragging && far != wrong.reached => {
            tx.announce("2 rows by 2 columns selected", LiveRegion::Polite);
            None
        }
        (Fault::IgnoresASlide, None) if ended && wrong.reached.is_none() => {
            Some((wrong.rested, wrong.rested))
        }
        (Fault::StartsOverWithShift, Some(far))
            if wrong.dragged && !dragging && tx.mods().shift =>
        {
            Some((far, far))
        }
        _ => None,
    };
    if dragging {
        wrong.reached = far.or(wrong.reached);
    } else {
        wrong.rested = active;
    }
    select.is_some_and(|(from, to)| s.grid.select(&cells, &from, &to).handled)
}

fn five(_: &Vec<Seat>) -> NonZeroUsize {
    NonZeroUsize::new(5).unwrap()
}

fn grid() -> Grid<App, Vec<Seat>> {
    Grid::new("seats", lens!(App => seats, grid), five)
        .page_rows(NonZeroUsize::new(PAGE).unwrap())
        .cell(|_, cell| text(cell.label.to_string()).size(40.0, CELL_H))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.shown_keys.set(s.app_keys);
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        col()
            .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
                s.app_keys += 1;
                false
            })
            .child(grid().view(
                s,
                cx,
                col().h(CELL_H * PAGE as f32).scroll(ScrollSpec {
                    stick_bottom: false,
                }),
                "Seats",
                s.dir,
            )),
        el().key("after").focusable(true).size(40.0, 20.0),
        el().key("app-keys")
            .role("status")
            .label(s.app_keys.to_string())
            .size(20.0, 10.0),
    ])
}

fn runtime(grid: Pure<&'static str>, dir: LayoutDirection) -> Runtime<App> {
    runtime_of(grid, dir, view)
}

fn runtime_of(
    grid: Pure<&'static str>,
    dir: LayoutDirection,
    view: fn(&App, &mut Cx<App>) -> El,
) -> Runtime<App> {
    let state = App {
        seats: seats(),
        grid,
        dir,
        app_keys: 0,
        shown_keys: Cell::new(0),
        wrong: None,
    };
    let mut rt = Runtime::new(state, view, (320.0, 400.0), Env::default());
    rt.poll =
        Some(|s: &mut App, _, tx: &mut Tx| go_wrong(s, tx) || s.app_keys != s.shown_keys.get());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn pattern(selection: ExpectedGridSelection, rtl: bool) -> Pattern {
    let rows = SEATS
        .iter()
        .map(|row| {
            row.split_whitespace()
                .map(|word| match word.strip_suffix('-') {
                    Some(name) => ExpectedCell::new(name).disabled(),
                    None => ExpectedCell::new(word),
                })
                .collect()
        })
        .collect();
    Pattern::Grid(Box::new(GridPattern {
        grid_key: "seats".into(),
        name: "Seats".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        rows,
        selection,
        rtl,
        page_rows: PAGE,
        app_keys_key: "app-keys".into(),
        copies: None,
        writes: None,
        editing: None,
    }))
}

fn passes(grid: Pure<&'static str>, dir: LayoutDirection, selection: ExpectedGridSelection) {
    let mut rt = runtime(grid, dir);
    let rtl = dir == LayoutDirection::RightToLeft;
    let report: PatternReport = check_pattern(&mut rt, pattern(selection, rtl))
        .unwrap_or_else(|e| panic!("the grid follows the pattern: {e:?}"));
    assert!(report.unsupported.is_empty());
    assert!(report.assertions > 1000, "{} assertions", report.assertions);
}

#[test]
fn a_rectangle_selection_grid_follows_the_pattern() {
    passes(
        Pure::multiple(),
        LayoutDirection::LeftToRight,
        ExpectedGridSelection::Rectangle,
    );
}

#[test]
fn a_grid_without_selection_follows_the_pattern() {
    passes(
        Pure::none(),
        LayoutDirection::LeftToRight,
        ExpectedGridSelection::None,
    );
}

#[test]
fn a_right_to_left_grid_follows_the_pattern() {
    passes(
        Pure::multiple(),
        LayoutDirection::RightToLeft,
        ExpectedGridSelection::Rectangle,
    );
}

#[test]
fn the_check_fails_when_the_fixture_says_the_wrong_selection_mode() {
    let mut rt = runtime(Pure::none(), LayoutDirection::LeftToRight);
    let err = check_pattern(&mut rt, pattern(ExpectedGridSelection::Rectangle, false))
        .expect_err("a grid without selection is no rectangle grid");
    assert!(format!("{err:?}").contains("multiselectable"), "{err:?}");
}

#[test]
fn the_check_takes_a_fixture_whose_first_enabled_cell_has_no_enabled_cell_below_it() {
    let below_a1 = ["B1", "C1", "D1"];
    let mut rt = runtime(Pure::multiple(), LayoutDirection::LeftToRight);
    rt.update(|s, _| {
        for seat in &mut s.seats {
            seat.taken |= below_a1.contains(&seat.name);
        }
    });
    rt.frame(FRAME);
    let Pattern::Grid(mut fixture) = pattern(ExpectedGridSelection::Rectangle, false) else {
        unreachable!("pattern makes a grid");
    };
    for cell in fixture.rows.iter_mut().flatten() {
        cell.enabled &= !below_a1.contains(&cell.name.as_str());
    }
    check_pattern(&mut rt, Pattern::Grid(fixture))
        .unwrap_or_else(|e| panic!("the grid follows the pattern: {e:?}"));
}

fn beside_another_grid_with_a_d1(s: &App, cx: &mut Cx<App>) -> El {
    let other = col()
        .key("other-grid")
        .role("grid")
        .label("Other grid")
        .row_count(1)
        .column_count(1)
        .child(
            col().role("row").row_index(1).child(
                el().key("other-D1")
                    .role("gridcell")
                    .label("D1")
                    .row_index(1)
                    .column_index(1)
                    .size(40.0, CELL_H),
            ),
        );
    col().children([view(s, cx), other])
}

#[test]
fn the_check_reads_cells_in_its_own_grid_only() {
    let mut rt = runtime_of(
        Pure::multiple(),
        LayoutDirection::LeftToRight,
        beside_another_grid_with_a_d1,
    );
    check_pattern(&mut rt, pattern(ExpectedGridSelection::Rectangle, false))
        .unwrap_or_else(|e| panic!("the other grid's D1 is no cell of this one: {e:?}"));
}

#[test]
fn the_check_fails_on_each_thing_a_grid_can_do_wrong_with_a_drag() {
    for (fault, step, what) in [
        (
            Fault::SelectsNothing,
            "drag: over the next row and column:",
            "selected",
        ),
        (
            Fault::KeepsTheRangeOnTheWayBack,
            "drag: back over the pressed cell:",
            "selected",
        ),
        (Fault::DropsTheRangeOnRelease, "drag: release:", "selected"),
        (
            Fault::MovesTheActiveCell,
            "drag: over the next row and column:",
            "the active descendant is A1",
        ),
        (
            Fault::SaysTheSize,
            "drag: over the next row and column:",
            "what was said",
        ),
        (
            Fault::IgnoresASlide,
            "drag: a slide within a cell presses it:",
            "the active descendant is A2",
        ),
        (
            Fault::StartsOverWithShift,
            "drag: with Shift it selects from the active cell to the pressed one:",
            "selected",
        ),
    ] {
        let mut rt = runtime(Pure::multiple(), LayoutDirection::LeftToRight);
        rt.state.wrong = Some(Wrong {
            fault,
            dragging: false,
            dragged: false,
            rested: "A1",
            reached: None,
        });
        let err = check_pattern(&mut rt, pattern(ExpectedGridSelection::Rectangle, false))
            .expect_err(&format!("{fault:?}"));
        let said = format!("{err:?}");
        assert!(
            said.contains(step) && said.contains(what),
            "{fault:?}: {said}"
        );
    }
}
