use std::borrow::Cow;
use std::cell::Cell;
use std::num::NonZeroUsize;

use rune::{
    Align, Cx, Direction, DragAutoScroll, El, KeyEvent, LiveRegion, ScrollSpec, Tx, col, row, text,
};
use rune_ui_behaviors::testing::{
    ExpectedCell, ExpectedCellEditing, ExpectedGridSelection, ExpectedRefusal, ExpectedWrites,
    GridPattern, Pattern,
};
use rune_ui_behaviors::{CellView, CellWrite, Grid, InlineEdit, InlineEditState, lens};
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Rectangular};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// What each row of the budget is for, which no key changes, then its amounts by month.
const SHEET: [&str; 8] = [
    "Rent 1200 1200 1250 1250",
    "Food 420 385 410 440",
    "Power 90 84 71 60",
    "Phone 35 35 35 35",
    "Travel 60 120 45 310",
    "Gym 40 40 40 40",
    "Gifts 25 0 80 15",
    "Other 130 75 95 110",
];
const SHEET_COLUMNS: &str = "ABCDE";
const LOCKED: [&str; 2] = ["C4", "E7"];
const REFUSAL: &str = "Nothing pasted. Amounts are whole numbers.";
const NOT_SAVED: &str = "Not saved. Amounts are whole numbers.";

const SEAT_ROWS: &str = "ABCDEF";
const SEATS_IN_A_ROW: usize = 8;
const TAKEN: [&str; 6] = ["A3", "A4", "B6", "C1", "D8", "E5"];

const PAGE_ROWS: usize = SHEET.len() / 2;
const CELL_W: f32 = 52.0;
const CELL_H: f32 = 26.0;

struct Spot {
    name: String,
    /// What a cell of the budget holds. A seat holds nothing.
    text: Option<String>,
    disabled: bool,
}

impl Spot {
    /// The budget's first column says what each row is for, and no key changes it.
    fn names_a_row(&self) -> bool {
        self.text.is_some() && self.name.starts_with('A')
    }

    fn spoken(&self) -> String {
        match &self.text {
            Some(text) => amount_spoken(&self.name, text),
            None => self.name.clone(),
        }
    }
}

/// A cell of the budget as a screen reader hears it.
fn amount_spoken(name: &str, text: &str) -> String {
    match text {
        "" => format!("{name}, empty"),
        _ => format!("{name}, {text}"),
    }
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
        self.spots[index].spoken().into()
    }
    fn disabled(&self, index: usize) -> bool {
        self.spots[index].disabled
    }
}

fn sheet_place(row: usize, column: usize) -> String {
    let letter = SHEET_COLUMNS.chars().nth(column).expect("a column");
    format!("{letter}{}", row + 1)
}

fn sheet() -> Cells {
    let spots = (SHEET.iter().enumerate())
        .flat_map(|(r, line)| {
            let texts = line.split_whitespace().enumerate();
            texts.map(move |(c, text)| (sheet_place(r, c), text))
        })
        .map(|(name, text)| Spot {
            disabled: LOCKED.contains(&name.as_str()),
            text: Some(text.into()),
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
            text: None,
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
    /// Why the app took nothing from the last paste or edit, if it took nothing.
    refused: Option<&'static str>,
    edit: InlineEditState<String>,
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
        refused: None,
        edit: InlineEditState::new(),
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

impl GridStory {
    fn is_budget(&self) -> bool {
        self.cells.spots.iter().all(|spot| spot.text.is_some())
    }

    fn spot(&self, name: &str) -> &Spot {
        let mut spots = self.cells.spots.iter();
        spots.find(|spot| spot.name == name).expect("a cell")
    }
}

fn grid(s: &GridStory, p: Pal) -> Grid<GridStory, Cells> {
    let grid = Grid::new("sheet", lens!(GridStory => cells, grid), |c: &Cells| {
        c.columns
    })
    .page_rows(NonZeroUsize::new(PAGE_ROWS).expect("a page"));
    if !s.is_budget() {
        return grid;
    }
    grid.copy_text(|s, name| s.spot(name).text.clone().unwrap_or_default())
        .editable(|s, name| !s.spot(name).names_a_row())
        .on_write(write)
        .editing(editor(p))
}

fn amount(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit())
}

/// Takes every amount or none, and says why when it takes none.
fn write(s: &mut GridStory, change: &CellWrite<'_, String>, tx: &mut Tx) -> bool {
    let refused = !change.cells.iter().all(|(_, text)| amount(text));
    s.refused = refused.then_some(REFUSAL);
    if refused {
        tx.announce(REFUSAL, LiveRegion::Polite);
        return false;
    }
    for spot in &mut s.cells.spots {
        if let Some((_, text)) = change.cells.iter().find(|(name, _)| *name == spot.name) {
            spot.text = Some(text.clone());
        }
    }
    true
}

/// Edits an amount in its cell, and takes only a whole number.
fn editor(p: Pal) -> InlineEdit<GridStory, String> {
    InlineEdit::new(
        "amount",
        lens!(GridStory => edit),
        |s: &GridStory, name| s.spot(name).text.clone().unwrap_or_default(),
        |s: &mut GridStory, name, text, _, tx| {
            let saved = amount(text);
            s.refused = (!saved).then_some(NOT_SAVED);
            if !saved {
                tx.announce(NOT_SAVED, LiveRegion::Polite);
                return false;
            }
            let mut spots = s.cells.spots.iter_mut();
            let spot = spots.find(|spot| spot.name == *name).expect("a cell");
            spot.text = Some(text.to_owned());
            true
        },
    )
    .label(|_, name| format!("Edit {name}"))
    .text_style(look::BODY)
    .field(move |_, field| {
        (field.size(CELL_W, CELL_H).px(6.0).align_y(Align::Center))
            .fill(p.surface)
            .color(p.text)
            .outline(2.0, -2.0, p.accent)
    })
}

fn cell_look(p: Pal, spot: &Spot, c: &CellView<'_, String>) -> El {
    let ink = match (c.disabled, spot.names_a_row()) {
        (true, _) => p.faint,
        (_, true) => p.muted,
        _ => p.text,
    };
    let words = spot.text.as_ref().unwrap_or(&spot.name);
    let fill = if c.selected { p.accent_soft } else { p.surface };
    let base = row()
        .w(CELL_W)
        .h(CELL_H)
        .center()
        .fill(fill)
        .outline(1.0, 0.0, p.line)
        .child(text(words.clone()).font(look::BODY).color(ink));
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
    let table = grid(s, p)
        .cell(move |s, c| {
            let columns = s.cells.columns.get();
            cell_look(p, &s.cells.spots[c.row * columns + c.column], c)
        })
        .view(s, cx, host, s.name, s.dir);
    let selected = Rectangular::new(&s.cells, s.cells.columns)
        .map_or(0, |cells| s.grid.selection(&cells).selected(&cells).len());
    let note = "Arrows move by cell, Home and End by row, ⌘ with them to the corners. Shift grows a range while focus stays, Shift+Space takes rows, ⌘+Space columns, ⌘A every cell. A drag selects to the cell it reaches, and scrolls the grid near its edge. In the budget ⌘C, ⌘X and ⌘V take amounts to a spreadsheet and back, and Delete clears them. Enter, F2, a double click or typing edits an amount in its cell, Enter and Tab save it and move on, and Escape puts it back.";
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
        )
        .children(s.refused.map(|why| look::caption(p, why)));
    match s.dir {
        LayoutDirection::RightToLeft => page.dir(Direction::Rtl),
        LayoutDirection::LeftToRight => page.dir(Direction::Ltr),
    }
}

fn expected_cell(spot: &Spot) -> ExpectedCell {
    let cell = ExpectedCell::new(&spot.spoken());
    match (spot.disabled, spot.names_a_row()) {
        (true, _) => cell.disabled(),
        (_, true) => cell.read_only(),
        _ => cell,
    }
}

fn expected_copies(s: &GridStory) -> Vec<Vec<String>> {
    let text = |spot: &Spot| spot.text.clone().unwrap_or_default();
    let lines = s.cells.spots.chunks(s.cells.columns.get());
    lines.map(|line| line.iter().map(text).collect()).collect()
}

fn expected_writes() -> ExpectedWrites {
    ExpectedWrites {
        name: |row, column, text| amount_spoken(&sheet_place(row, column), text),
        pasted: [["11", "12"], ["21", "22"]].map(|line| line.map(str::to_owned)),
        refused: Some(ExpectedRefusal {
            text: "soon".into(),
            said: REFUSAL.into(),
        }),
    }
}

fn expected_editing(s: &GridStory) -> ExpectedCellEditing {
    ExpectedCellEditing {
        input_key: "amount/input".into(),
        input_name: |row, column| format!("Edit {}", sheet_place(row, column)),
        texts: expected_copies(s),
        name: |row, column, text| amount_spoken(&sheet_place(row, column), text),
        typed: ["500".into(), "750".into()],
        refused: Some(ExpectedRefusal {
            text: "soon".into(),
            said: NOT_SAVED.into(),
        }),
    }
}

fn pattern(s: &GridStory) -> Pattern {
    let lines = s.cells.spots.chunks(s.cells.columns.get());
    let rows = lines
        .map(|line| line.iter().map(expected_cell).collect())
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
        copies: s.is_budget().then(|| expected_copies(s)),
        writes: s.is_budget().then(expected_writes),
        editing: s.is_budget().then(|| expected_editing(s)),
    }))
}

const BUDGET: &[Step] = &[
    Step::key(Press::Tab, "Tab into the sheet, on A1"),
    Step::key(Press::Right, "Right to B1"),
    Step::key(Press::Down, "Down to B2"),
    Step::key(Press::Right, "Shift Right grows the range to C2").shift(),
    Step::key(Press::Down, "Shift Down grows it to C3").shift(),
    Step::key(Press::Text("c"), "Command C copies the four amounts").cmd(),
    Step::key(Press::Escape, "Escape selects nothing"),
    Step::key(Press::Space, "Shift Space takes row 2").shift(),
    Step::key(Press::Down, "Down drops the range, to B3"),
    Step::key(
        Press::Text("v"),
        "Command V pastes from B3 on, around the locked C4",
    )
    .cmd(),
    Step::key(Press::Backspace, "Backspace clears them"),
    Step::key(Press::Space, "Command Space takes column B").cmd(),
    Step::key(Press::End, "End goes to the row's last cell"),
    Step::key(Press::Home, "Command Home goes to A1").cmd(),
    Step::key(Press::Right, "Right to B1"),
    Step::key(Press::Enter, "Enter edits B1, its amount selected"),
    Step::key(Press::Text("1300"), "Typing replaces it"),
    Step::key(Press::Enter, "Enter saves it, and moves down to B2"),
    Step::key(Press::Text("4"), "Typing starts B2 over"),
    Step::key(Press::Escape, "Escape puts its amount back"),
    Step::key(Press::Enter, "Enter edits B2"),
    Step::key(Press::Tab, "Tab saves it, and moves on to C2"),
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
            script: BUDGET,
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
