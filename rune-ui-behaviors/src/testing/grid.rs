use std::collections::HashSet;

use rune::clipboard::{MemoryClipboard, memory};
use rune::rune_json::Value;
use rune::{Key, Mods, PhysicalInput, Runtime};

use super::overlay::PatternRun;
use super::{PatternError, PatternReport, actions, bounds, middle, new_words, states};

/// A data grid between two focusable sentinels, checked through the keyboard, the pointer and
/// the accessibility tree. Expected values come from the fixture's cells and the rules of the
/// WAI-ARIA grid pattern, with vercel's keys for the rectangle selection; never from
/// `ui-behaviors`.
///
/// After every key press and release, and every pointer press, drag and release, the check reads
/// the whole grid: its role, name, counts and `multiselectable`, which element has focus, each
/// row's role and row index, its cells laid out in the layout direction, and each cell's role,
/// name, row and column index, disabled, read-only and selected state, Click action, that it reads
/// as one node, and whether it is the active descendant. After a key that moves the active cell or
/// the range's far corner, that cell shows inside the grid's view. While a cell is edited, its one
/// child is the text field, with its role, key, name and text, and its selection while it has
/// focus, and the cell offers no Click.
///
/// The check gives the runtime a clipboard in memory and leaves it there, so it never touches the
/// machine's.
#[derive(Clone, Debug)]
pub struct GridPattern {
    /// The `grid` element, the one Tab stop. It scrolls and shows fewer rows than it has, with
    /// every column showing, so the check sees each key reveal the cell it lands on. The check
    /// turns the wheel over it before it presses a cell out of view.
    pub grid_key: String,
    /// The grid's accessible name.
    pub name: String,
    /// A focusable control before the grid, where the check starts.
    pub before_key: String,
    /// The control after the grid, where Tab out of it lands.
    pub after_key: String,
    /// The cells at first, row by row. Every row has the same number of cells, at least two
    /// rows of at least two. Names are unique, and nothing starts selected. Cells are at least 10
    /// points wide and tall. The check needs at
    /// least two enabled cells, at least one disabled cell, a column with no disabled cell for
    /// the Page keys, and an enabled cell with a cell after it in its row and one below it in
    /// its column for the selection.
    pub rows: Vec<Vec<ExpectedCell>>,
    /// How cells are selected.
    pub selection: ExpectedGridSelection,
    /// Laid out right to left: Left goes toward the last column.
    pub rtl: bool,
    /// How many rows Page Up and Page Down move. At least one.
    pub page_rows: usize,
    /// Named by how many keys reached the app's key handler around the grid: the keys the grid
    /// passed on.
    pub app_keys_key: String,
    /// What each cell copies at first, laid out as [`GridPattern::rows`]. The check doesn't read
    /// a disabled cell's, which copies as an empty one. `None` for a grid that passes ⌘C on.
    pub copies: Option<Vec<Vec<String>>>,
    /// What paste, Delete and Backspace write. `None` for a grid that passes those keys on. ⌘X
    /// cuts in a grid with both this and [`GridPattern::copies`], and passes on in any other.
    pub writes: Option<ExpectedWrites>,
    /// How a cell's text is edited in place. `None` for a grid that passes Enter, F2 and
    /// characters on.
    pub editing: Option<ExpectedCellEditing>,
}

/// A grid whose cells a text field edits in place, as a spreadsheet's do. Enter, F2, a double
/// click and a character open the field in the active cell, with focus. Enter, Shift+Enter, Tab
/// and Shift+Tab save and make the cell below, above, in the next column or in the one before
/// active, as an arrow would, with focus on the grid and nothing selected. Escape puts the text
/// back. A press on another cell saves too. At the grid's edge, Enter and Tab save and the cell
/// stays active. A cell that reads read-only edits nothing, and those keys reach the app. The grid
/// has a cell that can change.
///
/// A save the app writes twice leaves the same text as one written once, so the check can't tell
/// them apart. An app that must write each save once counts its writes in a test of its own.
#[derive(Clone, Debug)]
pub struct ExpectedCellEditing {
    /// The text field's key.
    pub input_key: String,
    /// The field's accessible name while it edits the cell at a row and a column, both from 0.
    pub input_name: fn(usize, usize) -> String,
    /// The text each cell's field opens with at first, laid out as [`GridPattern::rows`]. The
    /// check doesn't read a disabled or read-only cell's. What a cell copies,
    /// [`GridPattern::copies`], may differ, such as an amount with its currency.
    pub texts: Vec<Vec<String>>,
    /// The accessible name of the cell at a row and a column, both from 0, once it holds a text,
    /// as [`ExpectedWrites::name`] says in a grid that has both.
    pub name: fn(usize, usize, &str) -> String,
    /// Two texts every cell that can change takes, unlike each other, of one line each, each
    /// starting with a character other than a space.
    pub typed: [String; 2],
    /// A text the app refuses, and what it says then. `None` when the cells take any text.
    pub refused: Option<ExpectedRefusal>,
}

/// A grid whose cells take new texts. It has an enabled cell in its last column, above its last
/// row.
#[derive(Clone, Debug)]
pub struct ExpectedWrites {
    /// The accessible name of the cell at a row and a column, both from 0, once it holds a text. An
    /// empty text is a cleared cell's. No two cells ever share a name, whatever they hold.
    pub name: fn(usize, usize, &str) -> String,
    /// Two rows of two texts that every cell takes, unless it is disabled or read-only. All four
    /// differ, and none is empty.
    pub pasted: [[String; 2]; 2],
    /// A paste the app refuses. `None` when the cells take any text. With it, the grid has two
    /// cells side by side that can change.
    pub refused: Option<ExpectedRefusal>,
}

/// A paste the app refuses. It changes no cell, not even those whose own text it would take.
#[derive(Clone, Debug)]
pub struct ExpectedRefusal {
    /// A text no cell takes.
    pub text: String,
    /// What the app says then.
    pub said: String,
}

/// One cell as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedCell {
    /// The cell's accessible name.
    pub name: String,
    /// `false` for a cell that reads as disabled, takes no focus and is never selected.
    pub enabled: bool,
    /// An enabled cell that reads as read-only. Paste, cut, Delete and editing leave it as it is.
    pub read_only: bool,
}

impl ExpectedCell {
    /// An enabled cell.
    pub fn new(name: &str) -> Self {
        ExpectedCell {
            name: name.to_owned(),
            enabled: true,
            read_only: false,
        }
    }

    /// The same cell, disabled.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// The same cell, read-only.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
}

/// How the user selects cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedGridSelection {
    /// Cells carry no selected state, and Shift with a key moves as the key alone does.
    None,
    /// A rectangle by Shift with the keys and a press, and by dragging, and the grid says
    /// `multiselectable`.
    Rectangle,
}

const FRAME: f64 = 1.0 / 60.0;
const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };
/// Control on macOS, which Rune sends without `cmd`.
const CONTROL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const PRIMARY: Mods = Mods {
    cmd: true,
    logo: cfg!(target_os = "macos"),
    ..PLAIN
};
const SHIFT_PRIMARY: Mods = Mods {
    shift: true,
    ..PRIMARY
};
const SHIFT_CONTROL: Mods = Mods {
    shift: true,
    ..CONTROL
};
const EDGE_SLACK: f32 = 1.0;
const WHEEL_TURNS: usize = 12;
/// How far a drag starts and ends from the border between its two rows.
const BESIDE_BORDER: f32 = 4.0;
/// Too far for a click, and short enough to stay in a cell.
const SLIDE: f32 = 6.0;

type Step<T = ()> = Result<T, PatternError>;
type At = (usize, usize);

pub(super) fn check<S: 'static>(rt: &mut Runtime<S>, p: &GridPattern) -> Step<PatternReport> {
    let mut c = GridCheck::new(rt, p);
    c.start()?;
    c.tab_stop()?;
    c.arrows()?;
    c.grid_ends()?;
    c.pointer()?;
    c.pages()?;
    match p.selection {
        ExpectedGridSelection::Rectangle => {
            c.rectangle()?;
            c.drag()?;
        }
        ExpectedGridSelection::None => c.no_selection()?,
    }
    if p.copies.is_some() {
        c.copies()?;
    }
    if let Some(writes) = &p.writes {
        c.writes(writes)?;
    }
    if let Some(editing) = &p.editing {
        c.edits(editing)?;
    }
    c.passes()?;
    c.run.report.result()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toward {
    Up,
    Down,
    PreviousColumn,
    NextColumn,
}

impl Toward {
    fn rows_and_columns(self) -> (isize, isize) {
        match self {
            Toward::Up => (-1, 0),
            Toward::Down => (1, 0),
            Toward::PreviousColumn => (0, -1),
            Toward::NextColumn => (0, 1),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Goal {
    Step(Toward),
    Edge(Toward),
    RowStart,
    RowEnd,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Corners {
    anchor: At,
    far_corner: At,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppHandler {
    SeesKey,
    SeesNothing,
}

struct Model {
    cells: Vec<Vec<ExpectedCell>>,
    /// What each cell copies. Nothing at all in a grid that doesn't copy. A paste writes the
    /// text the cell then copies. After a save the check copies no more.
    copies: Vec<Vec<String>>,
    /// What each cell's field opens with. Nothing at all in a grid that doesn't edit.
    edits: Vec<Vec<String>>,
    rtl: bool,
    active: At,
    range: Option<Corners>,
    editing: Option<Editing>,
}

/// The cell being edited, as its field should read.
#[derive(Clone, Debug)]
struct Editing {
    at: At,
    text: String,
    /// The selection's anchor and focus, in bytes, while the field has focus. `None` once focus
    /// left it.
    selection: Option<[usize; 2]>,
}

impl Model {
    fn rows(&self) -> usize {
        self.cells.len()
    }

    fn columns(&self) -> usize {
        self.cells[0].len()
    }

    fn enabled(&self, (r, c): At) -> bool {
        self.cells[r][c].enabled
    }

    fn editable(&self, (r, c): At) -> bool {
        self.cells[r][c].enabled && !self.cells[r][c].read_only
    }

    fn name(&self, (r, c): At) -> &str {
        &self.cells[r][c].name
    }

    fn all(&self) -> Vec<At> {
        (0..self.rows())
            .flat_map(|r| (0..self.columns()).map(move |c| (r, c)))
            .collect()
    }

    fn first(&self) -> At {
        self.all()
            .into_iter()
            .find(|&at| self.enabled(at))
            .expect("an enabled cell")
    }

    fn last(&self) -> At {
        self.all()
            .into_iter()
            .rev()
            .find(|&at| self.enabled(at))
            .expect("an enabled cell")
    }

    /// An enabled cell with a cell after it in its row and one below it in its column.
    fn start(&self) -> At {
        self.all()
            .into_iter()
            .find(|&(r, c)| self.enabled((r, c)) && r + 1 < self.rows() && c + 1 < self.columns())
            .expect("an enabled cell with a cell after it and one below it")
    }

    fn toward(&self, key: &Key) -> Toward {
        match (key, self.rtl) {
            (Key::Right, false) | (Key::Left, true) => Toward::NextColumn,
            _ => Toward::PreviousColumn,
        }
    }

    fn inside(&self, r: isize, c: isize) -> bool {
        (0..self.rows() as isize).contains(&r) && (0..self.columns() as isize).contains(&c)
    }

    fn moved(&self, goal: Goal) -> At {
        self.moved_from(self.active, goal)
    }

    fn moved_from(&self, from: At, goal: Goal) -> At {
        let (r, c) = from;
        let row_ends = |start: isize, step: isize| {
            let mut at = start;
            let mut found = None;
            while (0..self.columns() as isize).contains(&at) {
                if self.enabled((r, at as usize)) {
                    found = Some((r, at as usize));
                    break;
                }
                at += step;
            }
            found.unwrap_or(from)
        };
        match goal {
            Goal::Step(toward) | Goal::Edge(toward) => {
                let (dr, dc) = toward.rows_and_columns();
                let (mut nr, mut nc) = (r as isize + dr, c as isize + dc);
                while self.inside(nr, nc) {
                    if self.enabled((nr as usize, nc as usize)) {
                        return (nr as usize, nc as usize);
                    }
                    nr += dr;
                    nc += dc;
                }
                from
            }
            Goal::RowStart => row_ends(0, 1),
            Goal::RowEnd => row_ends(self.columns() as isize - 1, -1),
            Goal::First => self.first(),
            Goal::Last => self.last(),
        }
    }

    /// The arrow key that goes `toward`.
    fn arrow(&self, toward: Toward) -> Key {
        match (toward, self.rtl) {
            (Toward::Up, _) => Key::Up,
            (Toward::Down, _) => Key::Down,
            (Toward::NextColumn, false) | (Toward::PreviousColumn, true) => Key::Right,
            _ => Key::Left,
        }
    }

    /// The first cell that can change from which a step `toward` stays put, at the grid's edge,
    /// or moves.
    fn cell_that_can_change(&self, toward: Toward, at_the_edge: bool) -> Option<At> {
        let stays = |at: At| self.moved_from(at, Goal::Step(toward)) == at;
        (self.all().into_iter()).find(|&at| self.editable(at) && stays(at) == at_the_edge)
    }

    /// One of the typed texts, unlike what the cell at `at` holds.
    fn new_text<'e>(&self, editing: &'e ExpectedCellEditing, (r, c): At) -> &'e str {
        let held = &self.edits[r][c];
        let mut typed = editing.typed.iter();
        typed
            .find(|&text| text != held)
            .expect("two typed texts that differ")
    }

    fn by_place_including_disabled(&self, goal: Goal) -> At {
        let (r, c) = self.range.map_or(self.active, |range| range.far_corner);
        let (last_r, last_c) = (self.rows() - 1, self.columns() - 1);
        let clamp = |v: isize, last: usize| v.clamp(0, last as isize) as usize;
        match goal {
            Goal::Step(toward) => {
                let (dr, dc) = toward.rows_and_columns();
                (
                    clamp(r as isize + dr, last_r),
                    clamp(c as isize + dc, last_c),
                )
            }
            Goal::Edge(Toward::Up) => (0, c),
            Goal::Edge(Toward::Down) => (last_r, c),
            Goal::Edge(Toward::PreviousColumn) => (r, 0),
            Goal::Edge(Toward::NextColumn) => (r, last_c),
            Goal::RowStart => (r, 0),
            Goal::RowEnd => (r, last_c),
            Goal::First => (0, 0),
            Goal::Last => (last_r, last_c),
        }
    }

    fn selected(&self, (r, c): At) -> bool {
        let Some(Corners {
            anchor: (r1, c1),
            far_corner: (r2, c2),
        }) = self.range
        else {
            return false;
        };
        (r1.min(r2)..=r1.max(r2)).contains(&r)
            && (c1.min(c2)..=c1.max(c2)).contains(&c)
            && self.enabled((r, c))
    }

    fn rows_and_columns_selected_or_active_cell(&self) -> (usize, usize, usize, usize) {
        let selected: Vec<At> = self
            .all()
            .into_iter()
            .filter(|&at| self.selected(at))
            .collect();
        if selected.is_empty() {
            let (r, c) = self.active;
            return (r, c, r, c);
        }
        let rows = selected.iter().map(|&(r, _)| r);
        let columns = selected.iter().map(|&(_, c)| c);
        (
            rows.clone().min().unwrap_or_default(),
            columns.clone().min().unwrap_or_default(),
            rows.max().unwrap_or_default(),
            columns.max().unwrap_or_default(),
        )
    }

    /// The first enabled cell to paste two rows of two at so that they cover a cell `wanted`
    /// takes.
    fn block_over(&self, wanted: impl Fn(At) -> bool) -> Option<At> {
        self.all().into_iter().find(|&(r, c)| {
            let block = [(r, c), (r, c + 1), (r + 1, c), (r + 1, c + 1)];
            let mut inside =
                (block.into_iter()).filter(|&(r, c)| r < self.rows() && c < self.columns());
            self.enabled((r, c)) && inside.any(&wanted)
        })
    }

    /// The selected cells' texts, or the active cell's, with none for a disabled cell.
    fn copied(&self) -> String {
        let (top, left, bottom, right) = self.rows_and_columns_selected_or_active_cell();
        let text = |r: usize, c: usize| match self.enabled((r, c)) {
            true => self.copies[r][c].clone(),
            false => String::new(),
        };
        let rows: Vec<Vec<String>> = (top..=bottom)
            .map(|r| (left..=right).map(|c| text(r, c)).collect())
            .collect();
        tab_separated(&rows)
    }

    /// Whether the cell took the text: a disabled or a read-only one takes none.
    fn write(&mut self, writes: &ExpectedWrites, at: At, text: &str) -> bool {
        let editable = self.editable(at);
        if editable {
            let (r, c) = at;
            self.cells[r][c].name = (writes.name)(r, c, text);
            for texts in [&mut self.copies, &mut self.edits] {
                if let Some(texts) = texts.get_mut(r) {
                    texts[c] = text.to_owned();
                }
            }
        }
        editable
    }

    /// The cell holding `text` from now on.
    fn save(&mut self, editing: &ExpectedCellEditing, (r, c): At, text: &str) {
        self.cells[r][c].name = (editing.name)(r, c, text);
        self.edits[r][c] = text.to_owned();
    }

    fn clear(&mut self, writes: &ExpectedWrites) {
        let (top, left, bottom, right) = self.rows_and_columns_selected_or_active_cell();
        for r in top..=bottom {
            for c in left..=right {
                self.write(writes, (r, c), "");
            }
        }
    }

    fn words(&self) -> String {
        let (top, left, bottom, right) = self.rows_and_columns_selected_or_active_cell();
        let (rows, columns) = (bottom - top + 1, right - left + 1);
        let plural = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        match (rows, columns) {
            (1, 1) => "1 cell selected".to_owned(),
            _ => format!(
                "{} by {} selected",
                plural(rows, "row"),
                plural(columns, "column")
            ),
        }
    }
}

struct GridCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p GridPattern,
    model: Model,
    app_keys: u64,
    board: MemoryClipboard,
}

impl<'a, 'p, S: 'static> GridCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p GridPattern) -> Self {
        let columns = p.rows.first().map_or(0, Vec::len);
        assert!(
            p.rows.len() >= 2 && columns >= 2,
            "the fixture has at least two rows of at least two cells"
        );
        assert!(
            p.rows.iter().all(|r| r.len() == columns),
            "every row of the fixture has {columns} cells"
        );
        let mut names = HashSet::new();
        for cell in p.rows.iter().flatten() {
            assert!(
                names.insert(&cell.name),
                "the fixture names {} twice",
                cell.name
            );
        }
        assert!(p.page_rows >= 1, "the fixture's page is at least one row");
        check_texts(p);
        let board = memory();
        rt.use_clipboard(&board);
        let edits = p.editing.as_ref().map(|editing| editing.texts.clone());
        let mut model = Model {
            cells: p.rows.clone(),
            copies: p.copies.clone().unwrap_or_default(),
            edits: edits.unwrap_or_default(),
            rtl: p.rtl,
            active: (0, 0),
            range: None,
            editing: None,
        };
        model.active = model.first();
        GridCheck {
            run: PatternRun::new(rt),
            p,
            model,
            app_keys: 0,
            board,
        }
    }

    fn rectangle_mode(&self) -> bool {
        self.p.selection == ExpectedGridSelection::Rectangle
    }

    fn check_whole_grid_returning_said(
        &mut self,
        step: &str,
        tree: &Value,
        focus: &str,
        said: Option<String>,
        before: &str,
    ) -> Step<String> {
        let grid = self.run.keyed(step, tree, &self.p.grid_key)?.clone();
        let m = &self.model;
        let header = (
            grid["role"].as_str().unwrap_or_default().to_owned(),
            grid["name"].as_str().unwrap_or_default().to_owned(),
            grid["rowCount"].as_u64(),
            grid["columnCount"].as_u64(),
            states(&grid).contains(&"multiselectable"),
        );
        let want = (
            "grid".to_owned(),
            self.p.name.clone(),
            Some(m.rows() as u64),
            Some(m.columns() as u64),
            self.rectangle_mode(),
        );
        self.run.check(
            &format!("{step}: the grid's role, name, row and column count, multiselectable"),
            want,
            header,
        )?;
        let focused: Vec<Option<String>> = self
            .run
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect();
        self.run.check(
            &format!("{step}: focus"),
            vec![Some(focus.to_owned())],
            focused,
        )?;
        let rows: Vec<Value> = grid["children"]
            .as_array()
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        self.run.check(
            &format!("{step}: the grid's rows are its children"),
            m.rows(),
            rows.len(),
        )?;
        let mut active_key = None;
        for (r, line) in rows.iter().enumerate() {
            let row_state = (
                line["role"].as_str().unwrap_or_default().to_owned(),
                line["rowIndex"].as_u64(),
                states(line).iter().any(|s| s.contains("selected")),
            );
            self.run.check(
                &format!("{step}: row {}: role, row index, no selected state", r + 1),
                ("row".to_owned(), Some(r as u64 + 1), false),
                row_state,
            )?;
            let cells: Vec<Value> = line["children"]
                .as_array()
                .map(<[_]>::to_vec)
                .unwrap_or_default();
            self.run.check(
                &format!("{step}: row {}: its cells", r + 1),
                self.model.columns(),
                cells.len(),
            )?;
            let lefts: Vec<f32> = cells.iter().map(|cell| bounds(cell)[0]).collect();
            let laid_out = lefts.windows(2).all(|pair| match self.p.rtl {
                false => pair[0] < pair[1],
                true => pair[0] > pair[1],
            });
            self.run.check(
                &format!(
                    "{step}: row {}: its cells laid out {}",
                    r + 1,
                    if self.p.rtl {
                        "right to left"
                    } else {
                        "left to right"
                    }
                ),
                true,
                laid_out,
            )?;
            for (c, cell) in cells.iter().enumerate() {
                let m = &self.model;
                let at = (r, c);
                let edited = m.editing.clone().filter(|editing| editing.at == at);
                let st = states(cell);
                let selected = match self.p.selection {
                    ExpectedGridSelection::None => (false, false),
                    ExpectedGridSelection::Rectangle => (m.selected(at), !m.selected(at)),
                };
                let want = (
                    "grid-cell".to_owned(),
                    m.name(at).to_owned(),
                    Some(r as u64 + 1),
                    Some(c as u64 + 1),
                    (!m.enabled(at), m.cells[r][c].read_only),
                    selected,
                    m.enabled(at) && edited.is_none(),
                    usize::from(edited.is_some()),
                );
                let seen = (
                    cell["role"].as_str().unwrap_or_default().to_owned(),
                    cell["name"].as_str().unwrap_or_default().to_owned(),
                    cell["rowIndex"].as_u64(),
                    cell["columnIndex"].as_u64(),
                    (st.contains(&"disabled"), st.contains(&"read-only")),
                    (st.contains(&"selected"), st.contains(&"unselected")),
                    actions(cell).contains(&"click"),
                    cell["children"].as_array().map_or(0, <[_]>::len),
                );
                self.run.check(
                    &format!(
                        "{step}: {}: role, name, row and column index, disabled and read-only, \
                         selected and unselected, Click, child nodes",
                        m.name(at)
                    ),
                    want,
                    seen,
                )?;
                if let Some(edited) = edited {
                    self.field(step, &cell["children"][0], &edited)?;
                }
                if at == self.model.active {
                    active_key = cell["key"].as_str().map(str::to_owned);
                }
            }
        }
        self.run.check(
            &format!(
                "{step}: the active descendant is {}",
                self.model.name(self.model.active)
            ),
            active_key,
            grid["activeDescendant"].as_str().map(str::to_owned),
        )?;
        let app_keys = self.run.presses(step, tree, &self.p.app_keys_key)?;
        self.run.check(
            &format!("{step}: keys that reached the app"),
            self.app_keys,
            app_keys,
        )?;
        let now = super::said(tree);
        let new = new_words(now.clone(), before);
        self.run
            .check(&format!("{step}: what was said"), said, new)?;
        Ok(now)
    }

    /// The text field in the cell being edited, and its selection while it has focus.
    fn field(&mut self, step: &str, node: &Value, edited: &Editing) -> Step {
        let Some(e) = &self.p.editing else {
            return Ok(());
        };
        let (r, c) = edited.at;
        let read = |at: &str| node[at].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: the field's role, key, name and text"),
            (
                "text-input".to_owned(),
                e.input_key.clone(),
                (e.input_name)(r, c),
                edited.text.clone(),
            ),
            (read("role"), read("key"), read("name"), read("value")),
        )?;
        let Some(selection) = edited.selection else {
            return Ok(());
        };
        let mut elements = self.run.rt.elements().into_iter();
        let focused = elements.find(|e| e.focused);
        let held = focused.filter(|f| f.key.as_deref() == Some(e.input_key.as_str()));
        self.run.check(
            &format!("{step}: the field's selection, in bytes"),
            Some(selection),
            held.and_then(|f| f.edit_range),
        )
    }

    fn said_now(&mut self, step: &str) -> Step<String> {
        Ok(super::said(&self.run.settle(step)?))
    }

    fn key(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        said: Option<String>,
        app: AppHandler,
    ) -> Step {
        let focus = self.focus_key();
        let before = self.said_now(step)?;
        let tree = self.run.key(step, key.clone(), mods)?;
        if app == AppHandler::SeesKey {
            self.app_keys += 1;
        }
        let focus = self.focus_after(&focus, &key, mods);
        let before = self.check_whole_grid_returning_said(
            &format!("{step}: press"),
            &tree,
            &focus,
            said,
            &before,
        )?;
        let tree = self.run.key_up(step, key, mods)?;
        self.check_whole_grid_returning_said(
            &format!("{step}: release"),
            &tree,
            &focus,
            None,
            &before,
        )?;
        Ok(())
    }

    fn focus_key(&self) -> String {
        self.run
            .rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
            .unwrap_or_default()
    }

    /// Where focus is after `key`, which moved it `from` there. The model has taken in what the
    /// key did to editing.
    fn focus_after(&self, from: &str, key: &Key, mods: Mods) -> String {
        let grid = self.p.grid_key.as_str();
        let field = self.p.editing.as_ref().map(|e| e.input_key.as_str());
        let editing = self.model.editing.as_ref();
        if let (Some(field), Some(editing)) = (field, editing) {
            return match editing.selection {
                Some(_) => field.to_owned(),
                None => from.to_owned(),
            };
        }
        if field == Some(from) {
            return grid.to_owned();
        }
        match (key, from, mods.shift) {
            (Key::Tab, f, false) if f == self.p.before_key => grid.to_owned(),
            (Key::Tab, f, false) if f == grid => self.p.after_key.clone(),
            (Key::Tab, f, true) if f == self.p.after_key => grid.to_owned(),
            (Key::Tab, f, true) if f == grid => self.p.before_key.clone(),
            _ => from.to_owned(),
        }
    }

    fn go(&mut self, step: &str, key: Key, mods: Mods, goal: Goal) -> Step {
        self.model.active = self.model.moved(goal);
        self.model.range = None;
        self.key(step, key, mods, None, AppHandler::SeesNothing)?;
        self.shows(step, self.model.active)
    }

    fn extend(&mut self, step: &str, key: Key, mods: Mods, goal: Goal) -> Step {
        let before = self.model.range;
        let anchor = before.map_or(self.model.active, |range| range.anchor);
        let to = self.model.by_place_including_disabled(goal);
        self.model.range = (to != anchor).then_some(Corners {
            anchor,
            far_corner: to,
        });
        let said = (self.model.range != before).then(|| self.model.words());
        self.key(step, key, mods, said, AppHandler::SeesNothing)?;
        self.shows(step, to)
    }

    fn span(&mut self, step: &str, key: Key, mods: Mods, range: Corners) -> Step {
        let before = self.model.range;
        self.model.range = Some(range);
        let said = (self.model.range != before).then(|| self.model.words());
        self.key(step, key, mods, said, AppHandler::SeesNothing)
    }

    fn view_and_cell(&mut self, step: &str, at: At) -> Step<(Value, [f32; 4], [f32; 4])> {
        let tree = self.run.settle(step)?;
        let grid = self.run.keyed(step, &tree, &self.p.grid_key)?.clone();
        let name = self.model.name(at).to_owned();
        let found = super::all(&grid, |n| {
            n["role"] == "grid-cell" && n["name"] == name.as_str()
        });
        self.run
            .check(&format!("{step}: one cell named {name}"), 1, found.len())?;
        let cell = bounds(found[0]);
        Ok((tree, bounds(&grid), cell))
    }

    fn inside([_, top, _, height]: [f32; 4], [_, y, _, h]: [f32; 4]) -> bool {
        y >= top - EDGE_SLACK && y + h <= top + height + EDGE_SLACK
    }

    fn shows(&mut self, step: &str, at: At) -> Step {
        let (_, view, cell) = self.view_and_cell(step, at)?;
        self.run.check(
            &format!(
                "{step}: {} shows inside the grid's view at {view:?}, at {cell:?}",
                self.model.name(at)
            ),
            true,
            Self::inside(view, cell),
        )
    }

    fn wheel_into_view(&mut self, step: &str, at: At) -> Step<(Value, [f32; 4])> {
        for _ in 0..WHEEL_TURNS {
            let (tree, view, cell) = self.view_and_cell(step, at)?;
            if Self::inside(view, cell) {
                return Ok((tree, cell));
            }
            let (x, y) = middle(view);
            let (_, aim) = middle(cell);
            self.run.rt.wheel(x, y, y - aim);
            self.run.rt.frame(FRAME);
        }
        let (tree, view, cell) = self.view_and_cell(step, at)?;
        self.run.check(
            &format!(
                "{step}: the wheel brings {} inside the grid's view at {view:?}",
                self.model.name(at)
            ),
            true,
            Self::inside(view, cell),
        )?;
        Ok((tree, cell))
    }

    /// Pointer down focuses the grid, and the press runs on release, so the active cell and the
    /// range change only then, to `active` and `range`. No press before it is near enough in time
    /// to make it a double click.
    fn click(
        &mut self,
        step: &str,
        at: At,
        held: Mods,
        active: At,
        range: Option<Corners>,
    ) -> Step {
        wait_out_a_double_click(&mut *self.run.rt);
        let (tree, cell) = self.wheel_into_view(step, at)?;
        let (x, y) = middle(cell);
        let before = super::said(&tree);
        let rt = &mut *self.run.rt;
        rt.physical_input(PhysicalInput::Modifiers(held));
        rt.frame(FRAME);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.pointer_down(x, y);
        rt.frame(FRAME);
        let grid = self.p.grid_key.clone();
        let tree = self.run.settle(step)?;
        let before = self.check_whole_grid_returning_said(
            &format!("{step}: pointer down"),
            &tree,
            &grid,
            None,
            &before,
        )?;
        self.model.active = active;
        self.model.range = range;
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(FRAME);
        let tree = self.run.settle(step)?;
        self.check_whole_grid_returning_said(
            &format!("{step}: pointer up"),
            &tree,
            &grid,
            None,
            &before,
        )?;
        self.run.rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        self.run.rt.frame(FRAME);
        self.run
            .focused(&format!("{step}: a press shows no ring"), &grid, false)
    }

    fn start(&mut self) -> Step {
        let step = "start";
        let tree = self.run.focus(step, &self.p.before_key)?;
        let before = super::said(&tree);
        self.check_whole_grid_returning_said(
            &format!("{step}: the first enabled cell is the active descendant"),
            &tree,
            &self.p.before_key,
            None,
            &before,
        )?;
        let last_row = (self.model.rows() - 1, 0);
        let (_, view, cell) = self.view_and_cell(step, last_row)?;
        self.run.check(
            &format!("{step}: the fixture's grid scrolls, its last row below its view"),
            true,
            !Self::inside(view, cell),
        )
    }

    fn tab_stop(&mut self) -> Step {
        let step = "tab_stop";
        self.key(
            &format!("{step}: Tab enters the grid"),
            Key::Tab,
            PLAIN,
            None,
            AppHandler::SeesNothing,
        )?;
        self.run.focused(
            &format!("{step}: Tab shows the ring"),
            &self.p.grid_key,
            true,
        )?;
        let ahead = if self.p.rtl { Key::Left } else { Key::Right };
        let first = self.model.active;
        let (name, key, mods, goal) = [
            ("Down", Key::Down, PLAIN, Goal::Step(Toward::Down)),
            ("ahead", ahead, PLAIN, Goal::Step(Toward::NextColumn)),
            ("⌘+End", Key::End, PRIMARY, Goal::Last),
        ]
        .into_iter()
        .find(|&(.., goal)| self.model.moved(goal) != first)
        .expect("two enabled cells");
        self.go(
            &format!("{step}: {name} leaves the first cell"),
            key,
            mods,
            goal,
        )?;
        self.key(
            &format!("{step}: Tab leaves: one Tab stop"),
            Key::Tab,
            PLAIN,
            None,
            AppHandler::SeesKey,
        )?;
        self.key(
            &format!("{step}: Shift+Tab comes back"),
            Key::Tab,
            SHIFT,
            None,
            AppHandler::SeesNothing,
        )?;
        self.key(
            &format!("{step}: Shift+Tab leaves"),
            Key::Tab,
            SHIFT,
            None,
            AppHandler::SeesKey,
        )?;
        self.key(
            &format!("{step}: Tab comes back to the cell it left"),
            Key::Tab,
            PLAIN,
            None,
            AppHandler::SeesNothing,
        )
    }

    fn arrows(&mut self) -> Step {
        let step = "arrows";
        let (rows, columns) = (self.model.rows(), self.model.columns());
        self.go(&format!("{step}: End"), Key::End, PLAIN, Goal::RowEnd)?;
        self.go(&format!("{step}: Home"), Key::Home, PLAIN, Goal::RowStart)?;
        for key in [Key::Right, Key::Left] {
            for _ in 0..columns {
                let toward = self.model.toward(&key);
                self.go(
                    &format!("{step}: {key:?}"),
                    key.clone(),
                    PLAIN,
                    Goal::Step(toward),
                )?;
            }
        }
        for (key, toward) in [(Key::Down, Toward::Down), (Key::Up, Toward::Up)] {
            for _ in 0..rows {
                self.go(
                    &format!("{step}: {key:?}"),
                    key.clone(),
                    PLAIN,
                    Goal::Step(toward),
                )?;
            }
        }
        Ok(())
    }

    fn grid_ends(&mut self) -> Step {
        let step = "grid_ends";
        let keys = [
            (Key::End, Goal::Last, "End"),
            (Key::Home, Goal::First, "Home"),
        ];
        let mut modifiers = vec![("⌘", PRIMARY)];
        if cfg!(target_os = "macos") {
            modifiers.push(("Control", CONTROL));
        }
        for (modifier, held) in modifiers {
            let order = if self.model.active == self.model.first() {
                [0, 1]
            } else {
                [1, 0]
            };
            for i in order.into_iter().chain(order) {
                let (key, goal, name) = keys[i].clone();
                self.go(&format!("{step}: {modifier}+{name}"), key, held, goal)?;
            }
        }
        Ok(())
    }

    fn pointer(&mut self) -> Step {
        let step = "pointer";
        let before_key = self.p.before_key.clone();
        self.run.focus(step, &before_key)?;
        let target = self
            .model
            .all()
            .into_iter()
            .rev()
            .find(|&at| self.model.enabled(at) && at != self.model.active)
            .expect("two enabled cells");
        self.click(
            &format!("{step}: a press from outside"),
            target,
            PLAIN,
            target,
            None,
        )?;
        let disabled = self
            .model
            .all()
            .into_iter()
            .find(|&at| !self.model.enabled(at))
            .expect("the fixture has a disabled cell");
        self.click(
            &format!("{step}: a press on a disabled cell changes no cell state"),
            disabled,
            PLAIN,
            target,
            None,
        )?;
        let other = self.model.first();
        let (active, range) = match self.rectangle_mode() {
            true => (
                target,
                Some(Corners {
                    anchor: target,
                    far_corner: other,
                }),
            ),
            false => (other, None),
        };
        self.click(
            &format!(
                "{step}: Shift+press selects from the active cell, or moves without selection"
            ),
            other,
            SHIFT,
            active,
            range,
        )?;
        let last = if self.rectangle_mode() { other } else { target };
        self.click(&format!("{step}: a plain press"), last, PLAIN, last, None)
    }

    fn pages(&mut self) -> Step {
        let step = "pages";
        let column = (0..self.model.columns())
            .find(|&c| (0..self.model.rows()).all(|r| self.model.enabled((r, c))))
            .expect("the fixture has a column with no disabled cell");
        let top = (0, column);
        self.click(
            &format!("{step}: press the column's top"),
            top,
            PLAIN,
            top,
            None,
        )?;
        let last = self.model.rows() - 1;
        let page = self.p.page_rows;
        for (key, down) in [(Key::PageDown, true), (Key::PageUp, false)] {
            let walks = last.div_ceil(page) + 1;
            for _ in 0..walks {
                let (r, c) = self.model.active;
                let to = if down {
                    (r + page).min(last)
                } else {
                    r.saturating_sub(page)
                };
                self.model.active = (to, c);
                let step = format!("{step}: {key:?} to row {}", to + 1);
                self.key(&step, key.clone(), PLAIN, None, AppHandler::SeesNothing)?;
                self.shows(&step, (to, c))?;
            }
        }
        Ok(())
    }

    fn rectangle(&mut self) -> Step {
        let step = "rectangle";
        let start = self.model.start();
        self.click(
            &format!("{step}: press the start"),
            start,
            PLAIN,
            start,
            None,
        )?;
        let (ahead, back) = if self.p.rtl {
            (Key::Left, Key::Right)
        } else {
            (Key::Right, Key::Left)
        };
        let mut extends = vec![
            (
                format!("Shift+{ahead:?}"),
                ahead.clone(),
                SHIFT,
                Goal::Step(Toward::NextColumn),
            ),
            (
                format!("Shift+{back:?} back onto the anchor"),
                back.clone(),
                SHIFT,
                Goal::Step(Toward::PreviousColumn),
            ),
            (
                format!("Shift+{ahead:?} again"),
                ahead.clone(),
                SHIFT,
                Goal::Step(Toward::NextColumn),
            ),
            (
                "Shift+Down".into(),
                Key::Down,
                SHIFT,
                Goal::Step(Toward::Down),
            ),
            (
                format!("Shift+{back:?}"),
                back.clone(),
                SHIFT,
                Goal::Step(Toward::PreviousColumn),
            ),
            (
                format!("Shift+{back:?}"),
                back.clone(),
                SHIFT,
                Goal::Step(Toward::PreviousColumn),
            ),
            ("Shift+Up".into(), Key::Up, SHIFT, Goal::Step(Toward::Up)),
            (
                "⌘+Shift+Down".into(),
                Key::Down,
                SHIFT_PRIMARY,
                Goal::Edge(Toward::Down),
            ),
            (
                format!("⌘+Shift+{ahead:?}"),
                ahead.clone(),
                SHIFT_PRIMARY,
                Goal::Edge(Toward::NextColumn),
            ),
            (
                "⌘+Shift+Up".into(),
                Key::Up,
                SHIFT_PRIMARY,
                Goal::Edge(Toward::Up),
            ),
            (
                format!("⌘+Shift+{back:?}"),
                back.clone(),
                SHIFT_PRIMARY,
                Goal::Edge(Toward::PreviousColumn),
            ),
        ];
        if cfg!(target_os = "macos") {
            extends.push((
                "Control+Shift+Down".into(),
                Key::Down,
                SHIFT_CONTROL,
                Goal::Edge(Toward::Down),
            ));
        }
        extends.extend([
            ("Shift+Home".into(), Key::Home, SHIFT, Goal::RowStart),
            ("⌘+Shift+Home".into(), Key::Home, SHIFT_PRIMARY, Goal::First),
            ("Shift+End".into(), Key::End, SHIFT, Goal::RowEnd),
            ("⌘+Shift+End".into(), Key::End, SHIFT_PRIMARY, Goal::Last),
        ]);
        for (name, key, mods, goal) in extends {
            self.extend(&format!("{step}: {name}"), key, mods, goal)?;
        }
        self.model.range = None;
        let said = Some(self.model.words());
        self.key(
            &format!("{step}: Escape selects nothing"),
            Key::Escape,
            PLAIN,
            said,
            AppHandler::SeesNothing,
        )?;
        self.key(
            &format!("{step}: Escape again passes"),
            Key::Escape,
            PLAIN,
            None,
            AppHandler::SeesKey,
        )?;
        let (last_r, last_c) = (self.model.rows() - 1, self.model.columns() - 1);
        let rows = |top: usize, bottom: usize| Corners {
            anchor: (top, 0),
            far_corner: (bottom, last_c),
        };
        let column = |c: usize| Corners {
            anchor: (0, c),
            far_corner: (last_r, c),
        };
        let (r, _) = self.model.active;
        self.span(
            &format!("{step}: Shift+Space selects the row"),
            Key::Text(" ".into()),
            SHIFT,
            rows(r, r),
        )?;
        self.extend(
            &format!("{step}: Shift+Down"),
            Key::Down,
            SHIFT,
            Goal::Step(Toward::Down),
        )?;
        let (top, _, bottom, _) = self.model.rows_and_columns_selected_or_active_cell();
        self.span(
            &format!("{step}: Shift+Space keeps the range's rows"),
            Key::Text(" ".into()),
            SHIFT,
            rows(top, bottom),
        )?;
        self.go(
            &format!("{step}: a move selects nothing"),
            Key::Up,
            PLAIN,
            Goal::Step(Toward::Up),
        )?;
        let (_, c) = self.model.active;
        self.span(
            &format!("{step}: ⌘+Space selects the column"),
            Key::Command(' '),
            PRIMARY,
            column(c),
        )?;
        let mut all = vec![("⌘A", Key::Command('a'), PRIMARY)];
        if cfg!(target_os = "macos") {
            all.push(("Control+A", Key::Text("a".into()), CONTROL));
            self.go(
                &format!("{step}: a move selects nothing"),
                Key::Down,
                PLAIN,
                Goal::Step(Toward::Down),
            )?;
            let (_, c) = self.model.active;
            self.span(
                &format!("{step}: Control+Space selects the column"),
                Key::Text(" ".into()),
                CONTROL,
                column(c),
            )?;
        }
        for (name, key, mods) in all {
            self.go(
                &format!("{step}: a move before {name}"),
                Key::Down,
                PLAIN,
                Goal::Step(Toward::Down),
            )?;
            self.span(
                &format!("{step}: {name} selects every cell"),
                key,
                mods,
                Corners {
                    anchor: (0, 0),
                    far_corner: (last_r, last_c),
                },
            )?;
        }
        Ok(())
    }

    /// Turns the wheel until the point `part` of the way down the cell at `at` is in the middle
    /// of the grid's view, or as near as the rows go, and gives that point's height. A grid that
    /// scrolls under a drag near its edge holds still there.
    fn wheel_to_middle(&mut self, step: &str, at: At, part: f32) -> Step<f32> {
        let mut last = None;
        for _ in 0..WHEEL_TURNS {
            let (_, view, [_, top, _, height]) = self.view_and_cell(step, at)?;
            let (x, y) = middle(view);
            let aim = top + height * part;
            if (aim - y).abs() <= EDGE_SLACK || last == Some(aim) {
                break;
            }
            last = Some(aim);
            self.run.rt.wheel(x, y, y - aim);
            self.run.rt.frame(FRAME);
        }
        let (_, _, [_, top, _, height]) = self.view_and_cell(step, at)?;
        Ok(top + height * part)
    }

    /// Where a drag from `from` to `to` in the next row starts and ends.
    fn across_the_border(&mut self, step: &str, from: At, to: At) -> Step<[(f32, f32); 2]> {
        let border = self.wheel_to_middle(step, to, 0.0)?;
        let (_, _, pressed) = self.view_and_cell(step, from)?;
        let (_, _, reached) = self.view_and_cell(step, to)?;
        Ok([
            (middle(pressed).0, border - BESIDE_BORDER),
            (middle(reached).0, border + BESIDE_BORDER),
        ])
    }

    /// Runs the pointer's `input` and reads the whole grid, which has focus and says nothing.
    fn pointer_input(&mut self, step: &str, input: impl FnOnce(&mut Runtime<S>)) -> Step {
        let before = self.said_now(step)?;
        input(&mut *self.run.rt);
        self.run.rt.frame(FRAME);
        let tree = self.run.settle(step)?;
        let grid = self.p.grid_key.clone();
        self.check_whole_grid_returning_said(step, &tree, &grid, None, &before)?;
        Ok(())
    }

    fn drag(&mut self) -> Step {
        let step = "drag";
        let from = self.model.start();
        let to = (from.0 + 1, from.1 + 1);
        let to_next = Some(Corners {
            anchor: from,
            far_corner: to,
        });
        let [on, over] = self.across_the_border(step, from, to)?;
        self.pointer_input(&format!("{step}: pointer down changes no cell"), |rt| {
            press_at(rt, on);
        })?;
        self.model.active = from;
        for (name, (x, y), range) in [
            ("over the next row and column", over, to_next),
            ("back over the pressed cell", on, None),
            ("over the next row and column again", over, to_next),
        ] {
            self.model.range = range;
            self.pointer_input(&format!("{step}: {name}"), |rt| rt.pointer_move(x, y))?;
        }
        self.pointer_input(&format!("{step}: release"), |rt| {
            rt.pointer_up(over.0, over.1);
        })?;

        let other = (self.model.all().into_iter())
            .find(|&at| self.model.enabled(at) && at != from)
            .expect("two enabled cells");
        let y = self.wheel_to_middle(step, other, 0.5)?;
        let (_, _, cell) = self.view_and_cell(step, other)?;
        let x = middle(cell).0;
        self.model.active = other;
        self.model.range = None;
        self.pointer_input(&format!("{step}: a slide within a cell presses it"), |rt| {
            press_at(rt, (x - SLIDE / 2.0, y));
            rt.pointer_move(x + SLIDE / 2.0, y);
            rt.frame(FRAME);
            rt.pointer_up(x + SLIDE / 2.0, y);
        })?;

        let [on, over] = self.across_the_border(step, from, to)?;
        self.model.range = Some(Corners {
            anchor: other,
            far_corner: from,
        });
        self.pointer_input(
            &format!("{step}: with Shift it selects from the active cell to the pressed one"),
            |rt| {
                rt.physical_input(PhysicalInput::Modifiers(SHIFT));
                press_at(rt, on);
                rt.pointer_move(over.0, over.1);
            },
        )?;
        self.pointer_input(&format!("{step}: release with Shift"), |rt| {
            rt.pointer_up(over.0, over.1);
            rt.frame(FRAME);
            rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        })?;
        let grid = self.p.grid_key.clone();
        self.run
            .focused(&format!("{step}: a drag shows no ring"), &grid, false)
    }

    fn no_selection(&mut self) -> Step {
        let step = "no_selection";
        let (ahead, back) = if self.p.rtl {
            (Key::Left, Key::Right)
        } else {
            (Key::Right, Key::Left)
        };
        self.go(
            &format!("{step}: Shift+{ahead:?} moves"),
            ahead,
            SHIFT,
            Goal::Step(Toward::NextColumn),
        )?;
        self.go(
            &format!("{step}: Shift+{back:?} moves"),
            back,
            SHIFT,
            Goal::Step(Toward::PreviousColumn),
        )?;
        self.go(
            &format!("{step}: Shift+End moves"),
            Key::End,
            SHIFT,
            Goal::RowEnd,
        )?;
        for (name, key, mods) in [
            ("Shift+Space", Key::Text(" ".into()), SHIFT),
            ("⌘+Space", Key::Command(' '), PRIMARY),
            ("⌘A", Key::Command('a'), PRIMARY),
            ("Escape", Key::Escape, PLAIN),
        ] {
            self.key(
                &format!("{step}: {name} passes"),
                key,
                mods,
                None,
                AppHandler::SeesKey,
            )?;
        }
        Ok(())
    }

    fn press(&mut self, step: &str, at: At) -> Step {
        self.click(&format!("{step}: press a cell"), at, PLAIN, at, None)
    }

    fn select_every_cell(&mut self, step: &str) -> Step {
        let last = (self.model.rows() - 1, self.model.columns() - 1);
        self.span(
            &format!("{step}: ⌘A"),
            Key::Command('a'),
            PRIMARY,
            Corners {
                anchor: (0, 0),
                far_corner: last,
            },
        )
    }

    /// A key that copies `texts` over what was on the clipboard, and says nothing.
    fn puts_on_the_clipboard(&mut self, step: &str, key: char, texts: String) -> Step {
        self.board.set_text("copied before");
        self.key(
            step,
            Key::Command(key),
            PRIMARY,
            None,
            AppHandler::SeesNothing,
        )?;
        let now = self.board.text().map(|text| text.to_string());
        (self.run).check(&format!("{step}: the clipboard"), Some(texts), now)
    }

    fn copy(&mut self, step: &str) -> Step {
        let texts = self.model.copied();
        self.puts_on_the_clipboard(step, 'c', texts)
    }

    fn cut(&mut self, step: &str, writes: &ExpectedWrites) -> Step {
        let texts = self.model.copied();
        self.model.clear(writes);
        self.puts_on_the_clipboard(step, 'x', texts)
    }

    fn clear(&mut self, step: &str, key: Key, writes: &ExpectedWrites) -> Step {
        self.model.clear(writes);
        self.key(step, key, PLAIN, None, AppHandler::SeesNothing)
    }

    /// Pastes the fixture's block from the top left one of the selected cells on, or from the
    /// active cell. A grid that selects then has the cells the block covers selected, and says how
    /// many, unless none of them takes a text.
    fn paste(&mut self, step: &str, writes: &ExpectedWrites) -> Step {
        let (top, left, ..) = self.model.rows_and_columns_selected_or_active_cell();
        let last = (
            (top + 1).min(self.model.rows() - 1),
            (left + 1).min(self.model.columns() - 1),
        );
        let mut written = false;
        for (r, texts) in (top..=last.0).zip(&writes.pasted) {
            for (c, text) in (left..=last.1).zip(texts) {
                written |= self.model.write(writes, (r, c), text);
            }
        }
        let first = (top, left);
        let selects = written && self.rectangle_mode();
        if selects {
            if self.model.enabled(first) {
                self.model.active = first;
            }
            self.model.range = (first != last).then_some(Corners {
                anchor: first,
                far_corner: last,
            });
        }
        let said = selects.then(|| self.model.words());
        self.board
            .set_text(&tab_separated(&writes.pasted.clone().map(Vec::from)));
        self.key(
            step,
            Key::Command('v'),
            PRIMARY,
            said,
            AppHandler::SeesNothing,
        )
    }

    fn copies(&mut self) -> Step {
        let step = "copies";
        let start = self.model.start();
        self.press(step, start)?;
        self.copy(&format!("{step}: ⌘C copies the active cell"))?;
        if self.rectangle_mode() {
            self.select_every_cell(step)?;
            self.copy(&format!("{step}: ⌘C copies every cell"))?;
        }
        Ok(())
    }

    fn writes(&mut self, writes: &ExpectedWrites) -> Step {
        let step = "writes";
        let m = &self.model;
        let last_column = m.columns() - 1;
        let edge = (m.all().into_iter())
            .find(|&(r, c)| c == last_column && r + 1 < m.rows() && m.enabled((r, c)))
            .expect("the fixture has an enabled cell in its last column, above its last row");
        let over_disabled = m.block_over(|at| !m.enabled(at));
        let over_read_only = m.block_over(|at| m.enabled(at) && !m.editable(at));
        let places = [
            ("at the first cell", Some(m.first())),
            ("over a disabled cell", over_disabled),
            ("over a read-only cell", over_read_only),
            ("in the last column", Some(edge)),
            ("at the last cell", Some(m.last())),
        ];
        for (name, at) in places {
            if let Some(at) = at {
                self.press(step, at)?;
                self.paste(&format!("{step}: ⌘V {name}"), writes)?;
            }
        }
        if self.rectangle_mode() {
            self.press(step, self.model.last())?;
            let back = if self.p.rtl { Key::Right } else { Key::Left };
            for (key, toward) in [(Key::Up, Toward::Up), (back, Toward::PreviousColumn)] {
                let step = format!("{step}: Shift+{key:?}");
                self.extend(&step, key, SHIFT, Goal::Step(toward))?;
            }
            self.paste(
                &format!("{step}: ⌘V over cells selected up and back"),
                writes,
            )?;
        }
        let copies = self.p.copies.is_some();
        if copies {
            self.cut(&format!("{step}: ⌘X"), writes)?;
        }

        let editable = (self.model.all().into_iter())
            .find(|&at| self.model.editable(at))
            .expect("the fixture has a cell that can change");
        self.press(step, editable)?;
        if self.rectangle_mode() {
            self.extend(
                &format!("{step}: Shift+Down"),
                Key::Down,
                SHIFT,
                Goal::Step(Toward::Down),
            )?;
        }
        self.clear(&format!("{step}: Backspace"), Key::Backspace, writes)?;
        let m = &self.model;
        if let Some(read_only) = (m.all().into_iter()).find(|&at| m.enabled(at) && !m.editable(at))
        {
            self.press(step, read_only)?;
            let step = format!("{step}: Delete on a read-only cell");
            self.clear(&step, Key::Delete, writes)?;
        }
        if let Some(refusal) = &writes.refused {
            self.refused(step, writes, refusal)?;
        }
        match self.rectangle_mode() {
            true => self.select_every_cell(step)?,
            false => self.press(step, edge)?,
        }
        if copies {
            self.copy(&format!("{step}: ⌘C copies the new texts"))?;
        }
        self.clear(&format!("{step}: Delete"), Key::Delete, writes)
    }

    /// Pastes a text a cell would take beside one no cell takes.
    fn refused(&mut self, step: &str, writes: &ExpectedWrites, refusal: &ExpectedRefusal) -> Step {
        let m = &self.model;
        let (r, c) = (m.all().into_iter())
            .find(|&(r, c)| c + 1 < m.columns() && m.editable((r, c)) && m.editable((r, c + 1)))
            .expect("the fixture has two cells side by side that can change");
        let new = (writes.pasted.iter().flatten())
            .find(|&text| (writes.name)(r, c, text) != m.name((r, c)))
            .expect("the four pasted texts differ");
        let block = [vec![new.clone(), refusal.text.clone()]];
        self.press(step, (r, c))?;
        self.board.set_text(&tab_separated(&block));
        self.key(
            &format!("{step}: ⌘V of a text the app refuses"),
            Key::Command('v'),
            PRIMARY,
            Some(refusal.said.clone()),
            AppHandler::SeesNothing,
        )
    }

    /// A key that opens the field in the active cell with `text`, and `selection` in it.
    fn opens(&mut self, step: &str, key: Key, text: &str, selection: [usize; 2]) -> Step {
        self.model.editing = Some(Editing {
            at: self.model.active,
            text: text.to_owned(),
            selection: Some(selection),
        });
        self.key(step, key, PLAIN, None, AppHandler::SeesNothing)
    }

    /// Enter opens the field in the active cell, with its whole text selected.
    fn opens_by_enter(&mut self, step: &str) -> Step {
        let (r, c) = self.model.active;
        let text = self.model.edits[r][c].clone();
        let step = format!("{step}: Enter opens the field with its text selected");
        self.opens(&step, Key::Enter, &text, [0, text.len()])
    }

    /// Types `text` over the field's text, all of it selected.
    fn types_over(&mut self, step: &str, text: &str) -> Step {
        let editing = self.model.editing.as_mut().expect("a cell being edited");
        editing.text = text.to_owned();
        editing.selection = Some([text.len(); 2]);
        let step = format!("{step}: type {text:?}");
        self.key(
            &step,
            Key::Text(text.into()),
            PLAIN,
            None,
            AppHandler::SeesNothing,
        )
    }

    /// A key that ends editing, after the model has: focus goes back to the grid, with its ring.
    fn ends(&mut self, step: &str, key: Key, mods: Mods) -> Step {
        self.key(step, key, mods, None, AppHandler::SeesNothing)?;
        let grid = self.p.grid_key.clone();
        (self.run).focused(&format!("{step}: back on the grid"), &grid, true)
    }

    fn escape(&mut self, step: &str) -> Step {
        self.model.editing = None;
        let step = format!("{step}: Escape puts the text back");
        self.ends(&step, Key::Escape, PLAIN)
    }

    /// Two presses on `at`, a double click. The first makes it active, and the second opens
    /// `editing`.
    fn double_click(&mut self, step: &str, at: At, editing: Option<Editing>) -> Step {
        wait_out_a_double_click(&mut *self.run.rt);
        let (tree, cell) = self.wheel_into_view(step, at)?;
        let (x, y) = middle(cell);
        let before = super::said(&tree);
        let rt = &mut *self.run.rt;
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(FRAME);
        }
        let focus = match (&editing, &self.p.editing) {
            (Some(_), Some(e)) => e.input_key.clone(),
            _ => self.p.grid_key.clone(),
        };
        self.model.active = at;
        self.model.range = None;
        self.model.editing = editing;
        let tree = self.run.settle(step)?;
        self.check_whole_grid_returning_said(step, &tree, &focus, None, &before)?;
        Ok(())
    }

    fn edits(&mut self, e: &ExpectedCellEditing) -> Step {
        let step = "edits";
        let m = &self.model;
        let at = (m.all().into_iter())
            .find(|&at| m.editable(at))
            .expect("the fixture has a cell that can change");
        self.press(step, at)?;
        if self.rectangle_mode() && at.0 + 1 < self.model.rows() {
            let shift_down = format!("{step}: Shift+Down");
            self.extend(&shift_down, Key::Down, SHIFT, Goal::Step(Toward::Down))?;
        }
        let (r, c) = at;
        let text = self.model.edits[r][c].clone();
        let all = [0, text.len()];
        for (name, key) in [("Enter", Key::Enter), ("F2", Key::Function(2))] {
            let step = format!("{step}: {name}");
            let opens = format!("{step} opens the field with its text selected");
            self.opens(&opens, key, &text, all)?;
            let typed = self.model.new_text(e, at).to_owned();
            self.types_over(&step, &typed)?;
            self.escape(&step)?;
        }
        let first = e.typed[0].chars().next().expect("a typed text").to_string();
        let step_first = format!("{step}: {first:?}");
        let caret = [first.len(); 2];
        let opens = format!("{step_first} opens the field with it");
        self.opens(&opens, Key::Text(first.clone()), &first, caret)?;
        self.escape(&step_first)?;
        let opened = Editing {
            at,
            text: text.clone(),
            selection: Some(all),
        };
        let step_double = format!("{step}: a double click");
        let opens = format!("{step_double} opens the field with its text selected");
        self.double_click(&opens, at, Some(opened))?;
        self.escape(&step_double)?;

        for (name, key, mods, toward) in [
            ("Enter", Key::Enter, PLAIN, Toward::Down),
            ("Shift+Enter", Key::Enter, SHIFT, Toward::Up),
            ("Tab", Key::Tab, PLAIN, Toward::NextColumn),
            ("Shift+Tab", Key::Tab, SHIFT, Toward::PreviousColumn),
        ] {
            let m = &self.model;
            let moves = m.cell_that_can_change(toward, false);
            let edge = m.cell_that_can_change(toward, true);
            let from = moves
                .or(edge)
                .expect("the fixture has a cell that can change");
            self.saves(
                &format!("{step}: {name}"),
                e,
                key.clone(),
                mods,
                toward,
                from,
            )?;
            if let (Some(_), Some(edge)) = (moves, edge) {
                let step = format!("{step}: {name} at the edge");
                self.saves(&step, e, key, mods, toward, edge)?;
            }
        }
        self.saves_on_a_press(&format!("{step}: a press"), e)?;
        if let Some(refusal) = &e.refused {
            self.edit_refused(&format!("{step}: a refused text"), refusal)?;
        }
        let m = &self.model;
        let read_only = (m.all().into_iter()).find(|&at| m.enabled(at) && !m.editable(at));
        if let Some(read_only) = read_only {
            let step = format!("{step}: a read-only cell");
            self.press(&step, read_only)?;
            for (name, key, mods) in edit_keys() {
                let passes = format!("{step}: {name} reaches the app");
                self.key(&passes, key, mods, None, AppHandler::SeesKey)?;
            }
            let opens = format!("{step}: a double click opens nothing");
            self.double_click(&opens, read_only, None)?;
            self.other_read_only_cells(read_only)?;
        }
        Ok(())
    }

    /// Enter on every read-only cell but `first` reaches the app. Down goes to the next one where
    /// it is the cell below.
    fn other_read_only_cells(&mut self, first: At) -> Step {
        let m = &self.model;
        let others: Vec<At> = (m.all().into_iter())
            .filter(|&at| at != first && m.enabled(at) && !m.editable(at))
            .collect();
        for at in others {
            let step = format!("edits: another read-only cell, {}", self.model.name(at));
            match self.model.moved(Goal::Step(Toward::Down)) == at {
                true => self.go(
                    &format!("{step}: Down"),
                    Key::Down,
                    PLAIN,
                    Goal::Step(Toward::Down),
                )?,
                false => self.press(&step, at)?,
            }
            let passes = format!("{step}: Enter reaches the app");
            self.key(&passes, Key::Enter, PLAIN, None, AppHandler::SeesKey)?;
        }
        Ok(())
    }

    /// Enter opens the field of `from`, a new text goes in, and `key` saves it and makes the cell
    /// one step `toward` from it active, or keeps `from` active at the grid's edge. In a grid that
    /// selects, it drops the range Shift and an arrow made first.
    fn saves(
        &mut self,
        step: &str,
        e: &ExpectedCellEditing,
        key: Key,
        mods: Mods,
        toward: Toward,
        from: At,
    ) -> Step {
        self.press(step, from)?;
        if self.rectangle_mode() {
            let arrow = self.model.arrow(toward);
            let extend = format!("{step}: Shift+{arrow:?}");
            self.extend(&extend, arrow, SHIFT, Goal::Step(toward))?;
        }
        self.opens_by_enter(step)?;
        let typed = self.model.new_text(e, from).to_owned();
        self.types_over(step, &typed)?;
        self.model.save(e, from, &typed);
        self.model.editing = None;
        self.model.active = self.model.moved_from(from, Goal::Step(toward));
        self.model.range = None;
        let does = match self.model.active == from {
            true => "saves and stays",
            false => "saves and moves on",
        };
        self.ends(&format!("{step} {does}"), key, mods)?;
        self.shows(step, self.model.active)
    }

    /// A press on another cell saves the text and makes that cell active.
    fn saves_on_a_press(&mut self, step: &str, e: &ExpectedCellEditing) -> Step {
        let m = &self.model;
        let from = (m.all().into_iter())
            .find(|&at| m.editable(at))
            .expect("the fixture has a cell that can change");
        let other = (m.all().into_iter())
            .rev()
            .find(|&at| m.enabled(at) && at != from)
            .expect("two enabled cells");
        self.press(step, from)?;
        self.opens_by_enter(step)?;
        let typed = self.model.new_text(e, from).to_owned();
        self.types_over(step, &typed)?;
        self.model.save(e, from, &typed);
        self.model.editing = None;
        let saves = format!("{step} on another cell saves");
        self.click(&saves, other, PLAIN, other, None)
    }

    /// Enter on a text the app refuses keeps the field, and Escape then puts the text back.
    fn edit_refused(&mut self, step: &str, refusal: &ExpectedRefusal) -> Step {
        let m = &self.model;
        let at = (m.all().into_iter())
            .find(|&at| m.editable(at))
            .expect("the fixture has a cell that can change");
        self.press(step, at)?;
        self.opens_by_enter(step)?;
        self.types_over(step, &refusal.text)?;
        let said = Some(refusal.said.clone());
        let keeps = format!("{step}: Enter keeps the field");
        self.key(&keeps, Key::Enter, PLAIN, said, AppHandler::SeesNothing)?;
        self.escape(step)
    }

    fn passes(&mut self) -> Step {
        let step = "passes";
        let mut keys = vec![
            ("Enter", Key::Enter, PLAIN),
            ("Space", Key::Text(" ".into()), PLAIN),
            ("F2", Key::Function(2), PLAIN),
            ("a letter", Key::Text("x".into()), PLAIN),
            ("⌘+Right", Key::Right, PRIMARY),
            ("⌘+Page Down", Key::PageDown, PRIMARY),
            ("Alt+Down", Key::Down, ALT),
        ];
        if self.p.editing.is_some() {
            let edits: Vec<&str> = edit_keys().iter().map(|&(name, ..)| name).collect();
            keys.retain(|(name, ..)| !edits.contains(name));
        }
        let (copies, writes) = (self.p.copies.is_some(), self.p.writes.is_some());
        if !copies {
            keys.push(("⌘C", Key::Command('c'), PRIMARY));
        }
        if !(copies && writes) {
            keys.push(("⌘X", Key::Command('x'), PRIMARY));
        }
        if !writes {
            keys.extend([
                ("⌘V", Key::Command('v'), PRIMARY),
                ("Delete", Key::Delete, PLAIN),
                ("Backspace", Key::Backspace, PLAIN),
            ]);
        }
        for (name, key, mods) in keys {
            self.key(
                &format!("{step}: {name} reaches the app"),
                key,
                mods,
                None,
                AppHandler::SeesKey,
            )?;
        }
        Ok(())
    }
}

/// The keys that edit a cell, which a grid without editing, and a cell that can't be edited, leave
/// to the app.
fn edit_keys() -> [(&'static str, Key, Mods); 3] {
    [
        ("Enter", Key::Enter, PLAIN),
        ("F2", Key::Function(2), PLAIN),
        ("a letter", Key::Text("x".into()), PLAIN),
    ]
}

/// Lets the double-click interval pass, so the next press is a click on its own.
fn wait_out_a_double_click<S: 'static>(rt: &mut Runtime<S>) {
    let apart = rt.double_click_interval + FRAME;
    rt.frame(apart);
}

fn press_at<S: 'static>(rt: &mut Runtime<S>, (x, y): (f32, f32)) {
    wait_out_a_double_click(rt);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
}

fn check_texts(p: &GridPattern) {
    let rows = &p.rows;
    let shaped = |texts: &Vec<Vec<String>>| {
        texts.len() == rows.len() && texts.iter().zip(rows).all(|(t, row)| t.len() == row.len())
    };
    if let Some(texts) = &p.copies {
        assert!(shaped(texts), "the fixture has a text for each cell");
    }
    if let Some(editing) = &p.editing {
        check_editing(p, editing, shaped(&editing.texts));
    }
    let Some(writes) = &p.writes else {
        return;
    };
    let mut pasted = HashSet::new();
    assert!(
        (writes.pasted.iter().flatten()).all(|text| !text.is_empty() && pasted.insert(text)),
        "the four pasted texts differ, and none is empty"
    );
    let Some(texts) = &p.copies else {
        return;
    };
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if cell.enabled && !cell.read_only {
                let name = (writes.name)(r, c, &texts[r][c]);
                assert_eq!(cell.name, name, "the fixture names a cell by its text");
            }
        }
    }
}

fn check_editing(p: &GridPattern, editing: &ExpectedCellEditing, shaped: bool) {
    assert!(shaped, "the fixture has a text for each cell to edit");
    let [one, two] = &editing.typed;
    let one_line = |text: &String| {
        let starts = text.chars().next().is_some_and(|c| !c.is_whitespace());
        starts && !text.contains(['\n', '\r'])
    };
    assert!(
        one != two && one_line(one) && one_line(two),
        "the two typed texts differ, and each is one line that starts with a character other \
         than a space"
    );
    for (r, row) in p.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let text = &editing.texts[r][c];
            if !cell.enabled || cell.read_only {
                continue;
            }
            let name = (editing.name)(r, c, text);
            assert_eq!(cell.name, name, "the fixture names a cell by its text");
            let Some(writes) = &p.writes else {
                continue;
            };
            for typed in &editing.typed {
                assert_eq!(
                    (writes.name)(r, c, typed),
                    (editing.name)(r, c, typed),
                    "a cell's name is the same after a paste and an edit"
                );
            }
        }
    }
}

/// `rows` as a spreadsheet copies them.
fn tab_separated(rows: &[Vec<String>]) -> String {
    let quoted = |text: &String| match text.contains(['\t', '\n', '\r', '"']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.clone(),
    };
    let lines: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(quoted).collect::<Vec<_>>().join("\t"))
        .collect();
    let last_is_one_empty_cell = lines.last().is_some_and(String::is_empty);
    lines.join("\n") + if last_is_one_empty_cell { "\n" } else { "" }
}
