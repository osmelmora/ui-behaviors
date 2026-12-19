use std::borrow::Cow;
use std::cell::Cell;
use std::num::NonZeroUsize;

use rune::{Cx, Direction, DragAutoScroll, El, KeyEvent, ScrollSpec, Tx, col, row, text};
use rune_ui_behaviors::testing::{ExpectedCell, ExpectedGridSelection, GridPattern, Pattern};
use rune_ui_behaviors::{CellView, Grid, lens};
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Rectangular};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const SHEET_ROWS: usize = 8;
const SHEET_COLUMNS: &str = "ABCDE";
const LOCKED: [&str; 2] = ["C4", "E7"];

const SEAT_ROWS: &str = "ABCDEF";
const SEATS_IN_A_ROW: usize = 8;
const TAKEN: [&str; 6] = ["A3", "A4", "B6", "C1", "D8", "E5"];

const PAGE_ROWS: usize = SHEET_ROWS / 2;
const CELL_W: f32 = 52.0;
const CELL_H: f32 = 26.0;

struct Spot {
    name: String,
    disabled: bool,
}

/// The cells in row-major order, and how many make a row.
pub struct Cells {
    spots: Vec<Spot>,
    columns: NonZeroUsize,
}

impl Collection for Cells {
    type Key = String;
    fn len(&self) -> usize {
        self.spots.len()
    }
    fn key(&self, index: usize) -> String {
        self.spots[index].name.clone()
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(&self.spots[index].name)
    }
    fn disabled(&self, index: usize) -> bool {
        self.spots[index].disabled
    }
}

fn sheet() -> Cells {
    let spots = (1..=SHEET_ROWS)
        .flat_map(|r| SHEET_COLUMNS.chars().map(move |c| format!("{c}{r}")))
        .map(|name| Spot {
            disabled: LOCKED.contains(&name.as_str()),
            name,
        })
        .collect();
    Cells {
        spots,
        columns: NonZeroUsize::new(SHEET_COLUMNS.len()).expect("columns"),
    }
}

fn seats() -> Cells {
    let spots = SEAT_ROWS
        .chars()
        .flat_map(|r| (1..=SEATS_IN_A_ROW).map(move |s| format!("{r}{s}")))
        .map(|name| Spot {
            disabled: TAKEN.contains(&name.as_str()),
            name,
        })
        .collect();
    Cells {
        spots,
        columns: NonZeroUsize::new(SEATS_IN_A_ROW).expect("seats"),
    }
}

pub struct GridStory {
    cells: Cells,
    grid: Pure<String>,
    name: &'static str,
    dir: LayoutDirection,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through
    /// commits no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    slot: Slot,
}

staged!(GridStory);

fn init() -> GridStory {
    GridStory {
        cells: sheet(),
        grid: Pure::multiple(),
        name: "Budget",
        dir: LayoutDirection::LeftToRight,
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

fn grid() -> Grid<GridStory, Cells> {
    Grid::new("sheet", lens!(GridStory => cells, grid), |c: &Cells| {
        c.columns
    })
    .page_rows(NonZeroUsize::new(PAGE_ROWS).expect("a page"))
}

fn cell_look(p: Pal, c: &CellView<'_, String>) -> El {
    let ink = if c.disabled { p.faint } else { p.text };
    let fill = if c.selected { p.accent_soft } else { p.surface };
    let base = row()
        .w(CELL_W)
        .h(CELL_H)
        .center()
        .fill(fill)
        .outline(1.0, 0.0, p.line)
        .child(text(c.label.to_string()).font(look::BODY).color(ink));
    if c.active {
        base.outline(2.0, -2.0, p.accent)
    } else {
        base
    }
}

fn poll(s: &mut GridStory, _: f64, _: &mut Tx) -> bool {
    s.app_keys != s.shown_keys.get()
}

fn view(s: &GridStory, cx: &mut Cx<GridStory>) -> El {
    s.shown_keys.set(s.app_keys);
    let p = look::pal(cx);
    let host = col()
        .h(CELL_H * PAGE_ROWS as f32)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(s.grid.dragging()))
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent);
    let table = grid()
        .cell(move |_, c| cell_look(p, c))
        .view(s, cx, host, s.name, s.dir);
    let selected = Rectangular::new(&s.cells, s.cells.columns)
        .map_or(0, |cells| s.grid.selection(&cells).selected(&cells).len());
    let note = "Arrows move by cell, Home and End by row, ⌘ with them to the corners. Shift grows a range while focus stays, Shift+Space takes rows, ⌘+Space columns, ⌘A every cell. A drag selects to the cell it reaches, and scrolls the grid near its edge.";
    let page = look::page(p, "Data grid", note)
        .child(row().child(look::stop::<GridStory>(p, "before", "Before")))
        .child(
            col()
                .on_key(|s: &mut GridStory, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                })
                .child(table),
        )
        .child(row().child(look::stop::<GridStory>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::readout(p, "selected", "Selected", selected))
                .child(look::readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys,
                )),
        );
    match s.dir {
        LayoutDirection::RightToLeft => page.dir(Direction::Rtl),
        LayoutDirection::LeftToRight => page.dir(Direction::Ltr),
    }
}

fn pattern(s: &GridStory) -> Pattern {
    let columns = s.cells.columns.get();
    let rows = s
        .cells
        .spots
        .chunks(columns)
        .map(|line| {
            line.iter()
                .map(|spot| match spot.disabled {
                    true => ExpectedCell::new(&spot.name).disabled(),
                    false => ExpectedCell::new(&spot.name),
                })
                .collect()
        })
        .collect();
    Pattern::Grid(Box::new(GridPattern {
        grid_key: "sheet".into(),
        name: s.name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        rows,
        selection: match s.grid.selects() {
            true => ExpectedGridSelection::Rectangle,
            false => ExpectedGridSelection::None,
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        page_rows: PAGE_ROWS,
        app_keys_key: "app-keys".into(),
        clipboard: None,
    }))
}

const SHEET: &[Step] = &[
    Step::key(Press::Tab, "Tab into the sheet, on A1"),
    Step::key(Press::Right, "Right to B1"),
    Step::key(Press::Down, "Down to B2"),
    Step::key(Press::Right, "Shift Right grows the range to C2").shift(),
    Step::key(Press::Down, "Shift Down grows it to C3").shift(),
    Step::key(Press::Escape, "Escape selects nothing"),
    Step::key(Press::Space, "Shift Space takes row 2").shift(),
    Step::key(Press::Down, "Down drops the range, to B3"),
    Step::key(Press::Space, "Command Space takes column B").cmd(),
    Step::key(Press::End, "End goes to the row's last cell"),
    Step::key(Press::Home, "Command Home goes to A1").cmd(),
];

const SEATS: &[Step] = &[
    Step::key(Press::Tab, "Tab into the seat map, on A1"),
    Step::key(Press::Right, "Right to A2"),
    Step::key(Press::Right, "Right passes the taken A3 and A4, to A5"),
    Step::key(Press::Down, "Down to B5"),
    Step::key(Press::PageDown, "Page Down four rows, to F5"),
    Step::key(Press::End, "End to F8"),
    Step::key(Press::Up, "Up to E8"),
    Step::key(Press::Up, "Up passes the taken D8, to C8"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the sheet, on A1 at the right"),
    Step::key(Press::Left, "Left goes on to B1"),
    Step::key(Press::Left, "Shift Left grows the range to C1").shift(),
    Step::key(Press::Right, "Shift Right back onto B1 selects nothing").shift(),
];

pub static DEF: Def<GridStory> = Def {
    path: "Lists/Data grid",
    init,
    view,
    poll: Some(poll),
    size: (720.0, 560.0),
    widget: "sheet",
    variants: &[
        Variant {
            name: "Sheet",
            apply: |_| {},
            start: "before",
            script: SHEET,
            pattern: Some(pattern),
        },
        Variant {
            name: "Seats",
            apply: |s| {
                s.cells = seats();
                s.grid = Pure::none();
                s.name = "Seats";
            },
            start: "before",
            script: SEATS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.dir = LayoutDirection::RightToLeft,
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
    ],
};
