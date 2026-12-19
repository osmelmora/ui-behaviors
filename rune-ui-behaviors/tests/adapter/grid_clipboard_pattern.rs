use crate::common;

use std::borrow::Cow;
use std::cell::Cell;
use std::num::NonZeroUsize;

use common::drive::FRAME;
use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Runtime, ScrollSpec, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedCell, ExpectedGridSelection, ExpectedRefusal, ExpectedWrites, GridPattern, Pattern,
    PatternError, PatternReport, check_pattern,
};
use rune_ui_behaviors::{CellWrite, Grid, WriteReason, lens};
use ui_behaviors::grid::Landing;
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Rectangular, tsv};

/// A cell ending in `*` is read-only, and one ending in `-` is disabled.
const AMOUNTS: [&str; 4] = [
    "Rent* 1200 1250 1300",
    "Food* 420 385- 410",
    "Fun* 90 130 75",
    "Gas* 60 64 58",
];
const COLUMNS: usize = 4;
const PAGE: usize = 2;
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

/// What a grid does wrong with the clipboard.
#[derive(Clone, Debug, PartialEq)]
enum Fault {
    Ignores(Key),
    CopySkipsDisabledCells,
    CopySaysSo,
    CutEmptiesTheClipboard,
    CutKeepsItsCells,
    DeleteClearsReadOnlyCells,
    DeleteClearsTheActiveReadOnlyCell,
    PasteGoesOnInTheNextRow,
    PasteFillsReadOnlyCells,
    PasteStartsAtTheActiveCell,
    PasteSelectsNothing,
    PasteSaysNothing,
    RefusalWritesTheRest,
    RefusalSaysNothing,
    NoCellReadsReadOnly,
}

struct App {
    amounts: Amounts,
    grid: Pure<String>,
    dir: LayoutDirection,
    copies: bool,
    writes: bool,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through commits
    /// no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    fault: Option<Fault>,
    /// The first cell of a paste the poll has not seen yet.
    pasted: Option<String>,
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
    let cut = change.reason == WriteReason::Cut;
    let paste = change.reason == WriteReason::Paste;
    if cut && s.has(Fault::CutEmptiesTheClipboard) {
        tx.copy("");
    }
    let number = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let refuses = !change.cells.iter().all(|(_, text)| number(text));
    if refuses && !s.has(Fault::RefusalSaysNothing) {
        tx.announce(REFUSAL, LiveRegion::Polite);
    }
    if (refuses && !s.has(Fault::RefusalWritesTheRest)) || (cut && s.has(Fault::CutKeepsItsCells)) {
        return !refuses;
    }
    for (key, text) in change.cells {
        if number(text) {
            s.amounts.of(key).text.clone_from(text);
        }
    }
    if refuses {
        return false;
    }
    if change.reason == WriteReason::Clear && s.has(Fault::DeleteClearsReadOnlyCells) {
        s.amounts.of("A1").text.clear();
    }
    if paste && s.has(Fault::PasteFillsReadOnlyCells) {
        s.amounts.of("A1").text = "1".into();
    }
    let in_the_last_column = |(key, _): &(String, String)| key == "D1";
    if paste && s.has(Fault::PasteGoesOnInTheNextRow) && change.cells.iter().any(in_the_last_column)
    {
        s.amounts.of("A2").text = "2".into();
    }
    if paste {
        s.pasted = change.cells.first().map(|(key, _)| key.clone());
    }
    true
}

/// Takes a key from the grid, or changes what the grid then does with it, as the fault says.
fn before_the_grid(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match (&s.fault, &ev.key) {
        (Some(Fault::Ignores(ignored)), key) => ignored == key,
        (Some(Fault::CopySkipsDisabledCells), Key::Command('c')) => {
            let rows: Vec<String> = (s.amounts.0.chunks(COLUMNS))
                .map(|row| {
                    let enabled = row.iter().filter(|amount| !amount.disabled);
                    let texts: Vec<&str> = enabled.map(|amount| amount.text.as_str()).collect();
                    texts.join("\t")
                })
                .collect();
            let all = Rectangular::new(&s.amounts, four(&s.amounts))
                .is_ok_and(|cells| s.grid.range(&cells).is_some());
            if all {
                tx.copy(rows.join("\n"));
            }
            all
        }
        (Some(Fault::CopySaysSo), Key::Command('c')) => {
            tx.announce("Copied", LiveRegion::Polite);
            false
        }
        (Some(Fault::DeleteClearsTheActiveReadOnlyCell), Key::Delete) => {
            let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
            let active = cells.key(s.grid.active(&cells).unwrap());
            let amount = s.amounts.of(&active);
            if amount.read_only {
                amount.text.clear();
            }
            false
        }
        (Some(Fault::PasteStartsAtTheActiveCell), Key::Command('v')) => {
            let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
            let active = cells.key(s.grid.active(&cells).unwrap());
            let _ = s.grid.select(&cells, &active, &active);
            false
        }
        (Some(Fault::PasteSaysNothing), Key::Command('v')) => {
            let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
            let target = s.grid.target(&cells).unwrap();
            let first = cells.key(target.top * COLUMNS + target.left);
            tx.read_clipboard(move |s: &mut App, content, _| {
                paste_quietly(s, &first, content.text())
            });
            true
        }
        _ => false,
    }
}

/// Writes and selects what a paste covers, as the grid does, and says nothing.
fn paste_quietly(s: &mut App, first: &String, text: &str) {
    let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
    let Some(landing) = Landing::at(&cells, first, tsv::from_text(text)) else {
        return;
    };
    let _ = s.grid.select(&cells, &landing.from, &landing.to);
    for (key, text) in landing.cells {
        let amount = s.amounts.of(&key);
        if !amount.read_only {
            amount.text = text;
        }
    }
}

/// Undoes what the grid did with a paste since the last frame, as the fault says.
fn after_a_paste(s: &mut App) -> bool {
    let Some(first) = s.pasted.take() else {
        return false;
    };
    if !s.has(Fault::PasteSelectsNothing) {
        return false;
    }
    let cells = Rectangular::new(&s.amounts, four(&s.amounts)).unwrap();
    s.grid.select(&cells, &first, &first).handled
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.shown_keys.set(s.app_keys);
    let mut grid = Grid::new("amounts", lens!(App => amounts, grid), four)
        .page_rows(NonZeroUsize::new(PAGE).unwrap())
        .cell(|_, cell| text(cell.label.to_string()).size(60.0, CELL_H));
    if s.copies {
        grid = grid.copy_text(|s: &App, key| {
            let amount = s.amounts.0.iter().find(|amount| amount.key == *key);
            amount.expect("a cell of the sheet").text.clone()
        });
    }
    if s.writes {
        grid = grid.on_write(write);
    }
    if !s.has(Fault::NoCellReadsReadOnly) {
        grid = grid.editable(|s, key| {
            (s.amounts.0.iter()).all(|amount| amount.key != *key || !amount.read_only)
        });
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
        dir: LayoutDirection::LeftToRight,
        copies: true,
        writes: true,
        app_keys: 0,
        shown_keys: Cell::new(0),
        fault: None,
        pasted: None,
    };
    change(&mut state);
    let mut rt = Runtime::new(state, view, (320.0, 400.0), Env::default());
    rt.poll =
        Some(|s: &mut App, _, _: &mut Tx| after_a_paste(s) || s.app_keys != s.shown_keys.get());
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
        copies: Some(texts.chunks(COLUMNS).map(<[_]>::to_vec).collect()),
        writes: Some(ExpectedWrites {
            name,
            pasted: [["11", "12"], ["21", "22"]].map(|row| row.map(str::to_owned)),
            refused: Some(ExpectedRefusal {
                text: "soon".into(),
                said: REFUSAL.into(),
            }),
        }),
        editing: None,
    }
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
fn a_grid_that_copies_and_takes_new_texts_follows_the_pattern() {
    passes(|_| {}, |_| {});
}

#[test]
fn a_right_to_left_grid_with_the_clipboard_follows_the_pattern() {
    passes(
        |s| s.dir = LayoutDirection::RightToLeft,
        |fixture| fixture.rtl = true,
    );
}

#[test]
fn a_grid_without_selection_with_the_clipboard_follows_the_pattern() {
    passes(
        |s| s.grid = Pure::none(),
        |fixture| fixture.selection = ExpectedGridSelection::None,
    );
}

#[test]
fn a_grid_that_only_copies_follows_the_pattern() {
    passes(
        |s| s.writes = false,
        |fixture| {
            fixture.writes = None;
            // A grid that takes no new text reads as read-only nowhere.
            (fixture.rows.iter_mut().flatten()).for_each(|cell| cell.read_only = false);
        },
    );
}

#[test]
fn a_grid_that_takes_new_texts_without_copying_follows_the_pattern() {
    passes(|s| s.copies = false, |fixture| fixture.copies = None);
}

#[test]
fn a_grid_without_selection_that_takes_new_texts_without_copying_follows_the_pattern() {
    passes(
        |s| {
            s.copies = false;
            s.grid = Pure::none();
        },
        |fixture| {
            fixture.copies = None;
            fixture.selection = ExpectedGridSelection::None;
        },
    );
}

/// The step that fails, and what it reads there.
fn fails(rt: &mut Runtime<App>, fixture: GridPattern, step: &str, what: &str, case: &str) {
    let error = check(rt, fixture).expect_err(case);
    let PatternError::Assertion { step: failed, .. } = &error else {
        panic!("{case}: {error:?}");
    };
    assert!(
        failed.starts_with(step) && failed.contains(what),
        "{case}: {error:?}"
    );
}

#[test]
fn the_check_fails_on_each_thing_a_grid_can_do_wrong_with_the_clipboard() {
    for (fault, step, what) in [
        (
            Fault::Ignores(Key::Command('c')),
            "copies: ⌘C copies the active cell",
            "the clipboard",
        ),
        (
            Fault::Ignores(Key::Command('x')),
            "writes: ⌘X: press",
            "role, name",
        ),
        (
            Fault::Ignores(Key::Command('v')),
            "writes: ⌘V at the first cell: press",
            "role, name",
        ),
        (
            Fault::Ignores(Key::Delete),
            "writes: Delete: press",
            "role, name",
        ),
        (
            Fault::Ignores(Key::Backspace),
            "writes: Backspace: press",
            "role, name",
        ),
        (
            Fault::CopySkipsDisabledCells,
            "copies: ⌘C copies every cell",
            "the clipboard",
        ),
        (
            Fault::CopySaysSo,
            "copies: ⌘C copies the active cell: press",
            "what was said",
        ),
        (Fault::CutEmptiesTheClipboard, "writes: ⌘X", "the clipboard"),
        (Fault::CutKeepsItsCells, "writes: ⌘X: press", "role, name"),
        (
            Fault::DeleteClearsReadOnlyCells,
            "writes: Backspace: press: A1",
            "role, name",
        ),
        (
            Fault::DeleteClearsTheActiveReadOnlyCell,
            "writes: Delete on a read-only cell: press: A1",
            "role, name",
        ),
        (
            Fault::PasteGoesOnInTheNextRow,
            "writes: ⌘V in the last column: press: A2",
            "role, name",
        ),
        (
            Fault::PasteFillsReadOnlyCells,
            "writes: ⌘V at the first cell: press: A1",
            "role, name",
        ),
        (
            Fault::PasteStartsAtTheActiveCell,
            "writes: ⌘V over cells selected up and back: press",
            "role, name",
        ),
        (
            Fault::PasteSelectsNothing,
            "writes: ⌘V at the first cell: press",
            "selected",
        ),
        (
            Fault::PasteSaysNothing,
            "writes: ⌘V at the first cell: press",
            "what was said",
        ),
        (
            Fault::RefusalWritesTheRest,
            "writes: ⌘V of a text the app refuses: press",
            "role, name",
        ),
        (
            Fault::RefusalSaysNothing,
            "writes: ⌘V of a text the app refuses: press",
            "what was said",
        ),
        (Fault::NoCellReadsReadOnly, "start", "read-only"),
    ] {
        let case = format!("{fault:?}");
        let mut rt = runtime(|s| s.fault = Some(fault));
        fails(&mut rt, pattern(), step, what, &case);
    }
}

#[test]
fn the_check_fails_on_delete_clearing_a_read_only_cell_in_a_grid_without_selection() {
    let mut rt = runtime(|s| {
        s.grid = Pure::none();
        s.fault = Some(Fault::DeleteClearsTheActiveReadOnlyCell);
    });
    let fixture = GridPattern {
        selection: ExpectedGridSelection::None,
        ..pattern()
    };
    let step = "writes: Delete on a read-only cell: press: A1";
    fails(&mut rt, fixture, step, "role, name", step);
}

#[test]
fn the_check_fails_when_a_grid_takes_keys_the_fixture_says_it_passes() {
    let copies = GridPattern {
        writes: None,
        ..pattern()
    };
    let writes = GridPattern {
        copies: None,
        ..pattern()
    };
    let none = GridPattern {
        copies: None,
        writes: None,
        ..pattern()
    };
    for (fixture, step) in [
        (none, "passes: ⌘C reaches the app: press"),
        (copies, "passes: ⌘X reaches the app: press"),
        (writes, "passes: ⌘C reaches the app: press"),
    ] {
        fails(&mut runtime(|_| {}), fixture, step, "", step);
    }
}
