//! The grid pattern's check of a grid that edits its cells in place, and what it catches.

use crate::common;

use std::borrow::Cow;
use std::cell::Cell;
use std::num::NonZeroUsize;

use common::drive::FRAME;
use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Runtime, ScrollSpec, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedCell, ExpectedCellEditing, ExpectedGridSelection, ExpectedRefusal, ExpectedWrites,
    GridPattern, Pattern, PatternError, PatternReport, check_pattern,
};
use rune_ui_behaviors::{CellWrite, Grid, InlineEdit, InlineEditState, lens};
use ui_behaviors::Direction;
use ui_behaviors::grid::Way;
use ui_behaviors::inline_edit::{EndReason, Start, StartReason};
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Mods, Rectangular};

/// A cell ending in `*` is read-only, and one ending in `-` is disabled.
const AMOUNTS: [&str; 4] = [
    "Rent* 1200 1250 1300",
    "Food* 420 385- 410",
    "Fun* 90 130 75",
    "Gas* 60 64 58",
];
const COLUMNS: usize = 4;
const PAGE: usize = 2;
const CELL_W: f32 = 60.0;
const CELL_H: f32 = 24.0;
const REFUSAL: &str = "Amounts are numbers";

#[derive(Clone)]
struct Amount {
    key: String,
    text: String,
    read_only: bool,
    disabled: bool,
}

struct Amounts(Vec<Amount>);

impl Collection for Amounts {
    type Key = String;
    fn len(&self) -> usize {
        self.0.len()
    }
    fn key(&self, index: usize) -> String {
        self.0[index].key.clone()
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        name(index / COLUMNS, index % COLUMNS, &self.0[index].text).into()
    }
    fn disabled(&self, index: usize) -> bool {
        self.0[index].disabled
    }
}

impl Amounts {
    fn of(&mut self, key: &str) -> &mut Amount {
        (self.0.iter_mut())
            .find(|amount| amount.key == key)
            .expect("a cell of the sheet")
    }
}

fn place(r: usize, c: usize) -> String {
    format!("{}{}", ["A", "B", "C", "D"][c], r + 1)
}

fn name(r: usize, c: usize, text: &str) -> String {
    let text = if text.is_empty() { "empty" } else { text };
    format!("{} {text}", place(r, c))
}

fn amounts() -> Amounts {
    let words = AMOUNTS.iter().flat_map(|row| row.split_whitespace());
    let amounts = words.enumerate().map(|(i, word)| Amount {
        key: place(i / COLUMNS, i % COLUMNS),
        text: word.trim_end_matches(['*', '-']).into(),
        read_only: word.ends_with('*'),
        disabled: word.ends_with('-'),
    });
    Amounts(amounts.collect())
}

fn number(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit())
}

/// What a grid does wrong with editing.
#[derive(Clone, Debug, PartialEq)]
enum Fault {
    NoEditing,
    EnterSelectsNothing,
    TypingStartsWithTheText,
    EscapeMovesOn,
    EndHidesTheRing,
    EnterStaysPut,
    ShiftTabGoesForward,
    TabWrapsAtTheEdge,
    PressDropsTheText,
    RefusalCloses,
    RefusalSaysNothing,
    ReadOnlyEdits,
    LaterReadOnlyEdits,
}

struct App {
    amounts: Amounts,
    grid: Pure<String>,
    edit: InlineEditState<String>,
    dir: LayoutDirection,
    copies: bool,
    /// A cell copies its amount with a currency, which its field leaves out.
    copies_with_currency: bool,
    writes: bool,
    /// B1 is the one cell that can change.
    only_b1: bool,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through commits
    /// no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    fault: Option<Fault>,
    /// An edit that ended since the last frame, which the poll has not seen yet.
    ended: Option<(String, EndReason)>,
}

impl App {
    fn has(&self, fault: Fault) -> bool {
        self.fault.as_ref() == Some(&fault)
    }
}

fn four(_: &Amounts) -> NonZeroUsize {
    NonZeroUsize::new(COLUMNS).unwrap()
}

fn write(s: &mut App, change: &CellWrite<'_, String>, tx: &mut Tx) -> bool {
    if !change.cells.iter().all(|(_, text)| number(text)) {
        tx.announce(REFUSAL, LiveRegion::Polite);
        return false;
    }
    for (key, text) in change.cells {
        s.amounts.of(key).text.clone_from(text);
    }
    true
}

/// Saves a number, and refuses any other text and says why.
fn editor() -> InlineEdit<App, String> {
    InlineEdit::new(
        "amount",
        lens!(App => edit),
        |s: &App, key| {
            let amount = s.amounts.0.iter().find(|amount| amount.key == *key);
            amount.expect("a cell of the sheet").text.clone()
        },
        |s: &mut App, key, text, reason, tx| {
            if reason == EndReason::FocusOut && s.has(Fault::PressDropsTheText) {
                return true;
            }
            if !number(text) {
                if !s.has(Fault::RefusalSaysNothing) {
                    tx.announce(REFUSAL, LiveRegion::Polite);
                }
                return s.has(Fault::RefusalCloses);
            }
            s.amounts.of(key).text = text.to_owned();
            true
        },
    )
    .label(|_, key| format!("Edit {key}"))
    .field(|_, field| field.size(CELL_W, CELL_H))
    .on_end(|s: &mut App, key, reason, tx| {
        if s.has(Fault::EndHidesTheRing) {
            tx.focus("amounts", false);
        }
        s.ended = Some((key.clone(), reason));
    })
}

/// Starts editing where the grid would not, or not that way, as the fault says.
fn before_the_grid(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.edit.model().editing().is_some() {
        return false;
    }
    let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
    let Some(active) = s.grid.active(&cells).map(|at| cells.key(at)) else {
        return false;
    };
    let amount = s.amounts.of(&active);
    let (read_only, held) = (amount.read_only, amount.text.clone());
    let start = match (&s.fault, &ev.key) {
        (Some(Fault::ReadOnlyEdits), Key::Enter) if read_only => {
            Start::new(StartReason::Programmatic)
        }
        (Some(Fault::LaterReadOnlyEdits), Key::Enter) if read_only && active != "A1" => {
            Start::new(StartReason::Programmatic)
        }
        (Some(Fault::EnterSelectsNothing), Key::Enter) if !read_only => Start {
            reason: StartReason::EditKey,
            text: Some(held),
        },
        (Some(Fault::TypingStartsWithTheText), Key::Text(_)) if !read_only => {
            Start::new(StartReason::EditKey)
        }
        _ => return false,
    };
    editor().start(s, &active, start, tx)
}

/// Moves the active cell after an edit ended, as the fault says.
fn after_an_end(s: &mut App) -> bool {
    let Some((key, reason)) = s.ended.take() else {
        return false;
    };
    let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
    let outcome = match (&s.fault, reason) {
        (Some(Fault::EnterStaysPut), EndReason::Enter(_)) => s.grid.press(&cells, &key, Mods::NONE),
        (Some(Fault::ShiftTabGoesForward), EndReason::Tab(Direction::Backward)) => {
            s.grid.step(&cells, &key, Way::NextColumn)
        }
        (Some(Fault::EscapeMovesOn), EndReason::Escape) => s.grid.step(&cells, &key, Way::Down),
        (Some(Fault::TabWrapsAtTheEdge), EndReason::Tab(Direction::Forward))
            if key.starts_with('D') =>
        {
            // On to the next row's first cell, as some spreadsheets do.
            let row: usize = key[1..].parse().expect("a row number");
            let next = place(row % AMOUNTS.len(), 0);
            s.grid.press(&cells, &next, Mods::NONE)
        }
        _ => return false,
    };
    outcome.handled
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.shown_keys.set(s.app_keys);
    let mut grid = Grid::new("amounts", lens!(App => amounts, grid), four)
        .page_rows(NonZeroUsize::new(PAGE).unwrap())
        .cell(|_, cell| text(cell.label.to_string()).size(CELL_W, CELL_H))
        .editable(|s, key| {
            let kept = (s.amounts.0.iter()).all(|amount| amount.key != *key || !amount.read_only);
            kept && (!s.only_b1 || key == "B1")
        });
    if s.copies {
        grid = grid.copy_text(|s: &App, key| {
            let amount = s.amounts.0.iter().find(|amount| amount.key == *key);
            let text = amount.expect("a cell of the sheet").text.clone();
            match s.copies_with_currency {
                true => format!("{text} USD"),
                false => text,
            }
        });
    }
    if s.writes {
        grid = grid.on_write(write);
    }
    if !s.has(Fault::NoEditing) {
        grid = grid.editing(editor());
    }
    let host = col().h(CELL_H * PAGE as f32).scroll(ScrollSpec {
        stick_bottom: false,
    });
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        col()
            .on_key_preview(before_the_grid)
            .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
                s.app_keys += 1;
                false
            })
            .child(grid.view(s, cx, host, "Amounts", s.dir)),
        el().key("after").focusable(true).size(40.0, 20.0),
        el().key("app-keys")
            .role("status")
            .label(s.app_keys.to_string())
            .size(20.0, 10.0),
    ])
}

fn runtime(change: impl FnOnce(&mut App)) -> Runtime<App> {
    let mut state = App {
        amounts: amounts(),
        grid: Pure::multiple(),
        edit: InlineEditState::new(),
        dir: LayoutDirection::LeftToRight,
        copies: false,
        copies_with_currency: false,
        writes: false,
        only_b1: false,
        app_keys: 0,
        shown_keys: Cell::new(0),
        fault: None,
        ended: None,
    };
    change(&mut state);
    let mut rt = Runtime::new(state, view, (320.0, 400.0), Env::default());
    rt.poll =
        Some(|s: &mut App, _, _: &mut Tx| after_an_end(s) || s.app_keys != s.shown_keys.get());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn pattern() -> GridPattern {
    let Amounts(amounts) = amounts();
    let cell = |(i, amount): (usize, &Amount)| {
        let cell = ExpectedCell::new(&name(i / COLUMNS, i % COLUMNS, &amount.text));
        match (amount.disabled, amount.read_only) {
            (true, _) => cell.disabled(),
            (_, true) => cell.read_only(),
            _ => cell,
        }
    };
    let cells: Vec<ExpectedCell> = amounts.iter().enumerate().map(cell).collect();
    let texts: Vec<String> = amounts.iter().map(|amount| amount.text.clone()).collect();
    GridPattern {
        grid_key: "amounts".into(),
        name: "Amounts".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        rows: cells.chunks(COLUMNS).map(<[_]>::to_vec).collect(),
        selection: ExpectedGridSelection::Rectangle,
        rtl: false,
        page_rows: PAGE,
        app_keys_key: "app-keys".into(),
        copies: None,
        writes: None,
        editing: Some(ExpectedCellEditing {
            input_key: "amount/input".into(),
            input_name: |r, c| format!("Edit {}", place(r, c)),
            texts: texts.chunks(COLUMNS).map(<[_]>::to_vec).collect(),
            name,
            typed: ["500".into(), "750".into()],
            refused: Some(ExpectedRefusal {
                text: "soon".into(),
                said: REFUSAL.into(),
            }),
        }),
    }
}

/// The fixture for a grid that also copies, and takes pastes, cuts and Delete.
fn with_the_clipboard(fixture: &mut GridPattern) {
    let texts = fixture
        .editing
        .as_ref()
        .map(|editing| editing.texts.clone());
    fixture.copies = texts;
    fixture.writes = Some(ExpectedWrites {
        name,
        pasted: [["11", "12"], ["21", "22"]].map(|row| row.map(str::to_owned)),
        refused: Some(ExpectedRefusal {
            text: "soon".into(),
            said: REFUSAL.into(),
        }),
    });
}

fn check(rt: &mut Runtime<App>, fixture: GridPattern) -> Result<PatternReport, PatternError> {
    check_pattern(rt, Pattern::Grid(Box::new(fixture)))
}

fn passes(change: impl FnOnce(&mut App), expect: impl FnOnce(&mut GridPattern)) {
    let mut fixture = pattern();
    expect(&mut fixture);
    let report = check(&mut runtime(change), fixture)
        .unwrap_or_else(|e| panic!("the grid follows the pattern: {e:?}"));
    assert!(report.unsupported.is_empty());
}

#[test]
fn a_grid_that_edits_its_cells_follows_the_pattern() {
    passes(|_| {}, |_| {});
}

#[test]
fn a_right_to_left_grid_that_edits_its_cells_follows_the_pattern() {
    passes(
        |s| s.dir = LayoutDirection::RightToLeft,
        |fixture| fixture.rtl = true,
    );
}

#[test]
fn a_grid_without_selection_that_edits_its_cells_follows_the_pattern() {
    passes(
        |s| s.grid = Pure::none(),
        |fixture| fixture.selection = ExpectedGridSelection::None,
    );
}

#[test]
fn a_grid_that_edits_its_cells_and_has_the_clipboard_follows_the_pattern() {
    passes(
        |s| {
            s.copies = true;
            s.writes = true;
        },
        with_the_clipboard,
    );
}

#[test]
fn a_grid_whose_cells_copy_other_texts_than_their_fields_hold_follows_the_pattern() {
    passes(
        |s| {
            s.copies = true;
            s.copies_with_currency = true;
        },
        |fixture| {
            let texts = fixture
                .editing
                .as_ref()
                .map(|editing| editing.texts.clone());
            let with_currency = |row: Vec<String>| row.into_iter().map(|t| format!("{t} USD"));
            let copies = texts.map(|rows| rows.into_iter().map(with_currency));
            fixture.copies = copies.map(|rows| rows.map(Iterator::collect).collect());
        },
    );
}

#[test]
fn a_grid_with_one_cell_that_can_change_follows_the_pattern() {
    passes(
        |s| s.only_b1 = true,
        |fixture| {
            let others = fixture.rows.iter_mut().flatten();
            let others = others.filter(|cell| cell.enabled && !cell.name.starts_with("B1 "));
            others.for_each(|cell| cell.read_only = true);
        },
    );
}

/// Why the check doesn't fail at `step`, reading `what` there.
fn not_failing(
    rt: &mut Runtime<App>,
    fixture: GridPattern,
    step: &str,
    what: &str,
) -> Option<String> {
    let error = match check(rt, fixture) {
        Ok(_) => return Some("passes".into()),
        Err(error) => error,
    };
    match &error {
        PatternError::Assertion { step: failed, .. }
            if failed.starts_with(step) && failed.contains(what) =>
        {
            None
        }
        _ => Some(format!("{error:?}")),
    }
}

/// The step that fails, and what it reads there.
fn fails(rt: &mut Runtime<App>, fixture: GridPattern, step: &str, what: &str, case: &str) {
    if let Some(why) = not_failing(rt, fixture, step, what) {
        panic!("{case}: {why}");
    }
}

#[test]
fn the_check_fails_on_each_thing_a_grid_can_do_wrong_with_editing() {
    let mut wrong = Vec::new();
    for (fault, step, what) in [
        (
            Fault::NoEditing,
            "edits: Enter opens the field with its text selected: press",
            "focus",
        ),
        (
            Fault::EnterSelectsNothing,
            "edits: Enter opens the field with its text selected: press",
            "the field's selection",
        ),
        (
            Fault::TypingStartsWithTheText,
            "edits: \"5\" opens the field with it: press",
            "the field's role, key, name and text",
        ),
        (
            Fault::EscapeMovesOn,
            "edits: Enter: Escape puts the text back: press",
            "role, name",
        ),
        (
            Fault::EndHidesTheRing,
            "edits: Enter: Escape puts the text back: back on the grid",
            "focus and its ring",
        ),
        (
            Fault::EnterStaysPut,
            "edits: Enter saves and moves on: press",
            "the active descendant",
        ),
        (
            Fault::ShiftTabGoesForward,
            "edits: Shift+Tab saves and moves on: press",
            "the active descendant",
        ),
        (
            Fault::TabWrapsAtTheEdge,
            "edits: Tab at the edge saves and stays: press",
            "the active descendant",
        ),
        (
            Fault::PressDropsTheText,
            "edits: a press on another cell saves: pointer down",
            "role, name",
        ),
        (
            Fault::RefusalCloses,
            "edits: a refused text: Enter keeps the field: press",
            "focus",
        ),
        (
            Fault::RefusalSaysNothing,
            "edits: a refused text: Enter keeps the field: press",
            "what was said",
        ),
        (
            Fault::ReadOnlyEdits,
            "edits: a read-only cell: Enter reaches the app: press",
            "keys that reached the app",
        ),
        (
            Fault::LaterReadOnlyEdits,
            "edits: another read-only cell, A2 Food: Enter reaches the app: press",
            "keys that reached the app",
        ),
    ] {
        let case = format!("{fault:?}");
        // A grid that neither edits nor writes reads no cell read-only, which the check would
        // catch at the start, so this one has the clipboard.
        let clipboard = fault == Fault::NoEditing;
        let mut fixture = pattern();
        if clipboard {
            with_the_clipboard(&mut fixture);
        }
        let mut rt = runtime(|s| {
            s.fault = Some(fault);
            s.copies = clipboard;
            s.writes = clipboard;
        });
        if let Some(why) = not_failing(&mut rt, fixture, step, what) {
            wrong.push(format!("{case}: {why}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_check_fails_when_a_grid_edits_where_the_fixture_says_it_passes_the_keys() {
    let fixture = GridPattern {
        editing: None,
        ..pattern()
    };
    let step = "passes: Enter reaches the app: press";
    fails(&mut runtime(|_| {}), fixture, step, "", step);
}
