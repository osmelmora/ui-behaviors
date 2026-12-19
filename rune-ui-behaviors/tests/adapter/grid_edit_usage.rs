//! A grid that edits its cells in place through an `InlineEdit`: what starts an edit, where Enter
//! and Tab move, a refused text, a press elsewhere, and an edit the app starts.

use crate::common;

use std::borrow::Cow;
use std::num::NonZeroUsize;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, focused, key, node, plain, rect, settle, states, typed};
use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Mods, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{CellWrite, Grid, InlineEdit, InlineEditState, lens};
use ui_behaviors::inline_edit::{Start, StartReason};
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Rectangular};

const INPUT: &str = "cell/input";
const REFUSAL: &str = "The sheet takes no \"no\"";
const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: true,
    logo: cfg!(target_os = "macos"),
};

/// Three rows of three. Column A names the rows and can't be edited, and B2 is disabled.
const CELLS: [(&str, &str); 9] = [
    ("A1", "Item"),
    ("B1", "Jan"),
    ("C1", "Feb"),
    ("A2", "Rent"),
    ("B2", "closed"),
    ("C2", "1250"),
    ("A3", "Food"),
    ("B3", "420"),
    ("C3", "385"),
];

struct Cell {
    name: &'static str,
    text: String,
}

struct Sheet(Vec<Cell>);

impl Collection for Sheet {
    type Key = &'static str;
    fn len(&self) -> usize {
        self.0.len()
    }
    fn key(&self, index: usize) -> &'static str {
        self.0[index].name
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        let Cell { name, text } = &self.0[index];
        format!("{name} {text}").into()
    }
    fn disabled(&self, index: usize) -> bool {
        self.0[index].name == "B2"
    }
}

struct App {
    sheet: Sheet,
    grid: Pure<&'static str>,
    edit: InlineEditState<&'static str>,
    dir: LayoutDirection,
    /// The grid takes the editor.
    edits: bool,
    /// The grid takes pastes.
    pastes: bool,
    /// The grid copies its cells, so with `pastes` it cuts too.
    cuts: bool,
    /// Cells the app made read-only.
    locked: Vec<&'static str>,
    /// A cell the editor's own rule refuses.
    editor_refuses: Option<&'static str>,
    log: Vec<String>,
    passed: Vec<Key>,
}

fn three(_: &Sheet) -> NonZeroUsize {
    NonZeroUsize::new(3).unwrap()
}

fn text_of(s: &App, key: &str) -> String {
    let cell = s.sheet.0.iter().find(|cell| cell.name == key);
    cell.expect("a cell of the sheet").text.clone()
}

fn active(s: &App) -> &'static str {
    let cells = Rectangular::new(&s.sheet, three(&s.sheet)).unwrap();
    cells.key(s.grid.active(&cells).expect("an active cell"))
}

fn range(s: &App) -> Vec<&'static str> {
    let cells = Rectangular::new(&s.sheet, three(&s.sheet)).unwrap();
    s.grid.selection(&cells).selected_keys(&cells)
}

/// Refuses "no", and says why. Its own listener logs the active cell as editing ends.
fn editor() -> InlineEdit<App, &'static str> {
    InlineEdit::new(
        "cell",
        lens!(App => edit),
        |s: &App, key| text_of(s, key),
        |s: &mut App, key, text, reason, tx| {
            s.log.push(format!("commit {key} {text:?} {reason:?}"));
            if text == "no" {
                tx.announce(REFUSAL, LiveRegion::Polite);
                return false;
            }
            let cell = s.sheet.0.iter_mut().find(|cell| cell.name == *key);
            cell.expect("a cell of the sheet").text = text.to_owned();
            true
        },
    )
    .editable(|s: &App, key| s.editor_refuses != Some(*key))
    .label(|_, key| format!("Edit {key}"))
    .field(|_, field| field.size(60.0, 20.0))
    .on_end(|s: &mut App, key, reason, _| {
        let active = active(s);
        s.log.push(format!("end {key} {reason:?} at {active}"));
    })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut grid = Grid::new("sheet", lens!(App => sheet, grid), three)
        .cell(|_, cell| text(cell.label.to_string()).size(60.0, 20.0))
        .editable(|s: &App, key| !key.starts_with('A') && !s.locked.contains(key));
    if s.edits {
        grid = grid.editing(editor());
    }
    if s.cuts {
        grid = grid.copy_text(|s: &App, key| {
            let cell = s.sheet.0.iter().find(|cell| cell.name == *key);
            cell.expect("a cell of the sheet").text.clone()
        });
    }
    if s.pastes {
        grid = grid.on_write(|s: &mut App, change: &CellWrite<'_, &'static str>, _| {
            for (key, text) in change.cells {
                s.log.push(format!("write {key} {text:?}"));
                let cell = s.sheet.0.iter_mut().find(|cell| cell.name == *key);
                cell.expect("a cell of the sheet").text.clone_from(text);
            }
            true
        });
    }
    col()
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.passed.push(ev.key.clone());
            false
        })
        .children([
            el().key("before").focusable(true).size(60.0, 20.0),
            grid.view(s, cx, col(), "Budget", s.dir),
            el().key("after").focusable(true).size(60.0, 20.0),
        ])
}

fn app(change: impl FnOnce(&mut App)) -> Runtime<App> {
    let cells = CELLS.map(|(name, text)| Cell {
        name,
        text: text.into(),
    });
    let mut s = App {
        sheet: Sheet(cells.into()),
        grid: Pure::multiple(),
        edit: InlineEditState::new(),
        dir: LayoutDirection::LeftToRight,
        edits: true,
        pastes: false,
        cuts: false,
        locked: Vec::new(),
        editor_refuses: None,
        log: Vec::new(),
        passed: Vec::new(),
    };
    change(&mut s);
    let mut rt = Runtime::new(s, view, (320.0, 300.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

/// Focus on the grid, with `at` active.
fn on(rt: &mut Runtime<App>, at: &'static str) {
    rt.update(move |s, _| {
        let cells = Rectangular::new(&s.sheet, three(&s.sheet)).unwrap();
        let _ = s.grid.press(&cells, &at, ui_behaviors::Mods::NONE);
    });
    rt.update(|_, tx| tx.focus("sheet", true));
    rt.frame(FRAME);
    rt.frame(FRAME);
    take(rt);
}

fn take(rt: &mut Runtime<App>) -> Vec<String> {
    rt.state.passed.clear();
    std::mem::take(&mut rt.state.log)
}

/// The field's text, its selection, and the cell it is in.
fn field(rt: &Runtime<App>) -> (String, Option<[usize; 2]>, String) {
    let field = node(rt, INPUT);
    let element = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(INPUT));
    let selection = element.filter(|e| e.focused).and_then(|e| e.edit_range);
    let edited = rt.state.edit.model().editing().map(ToString::to_string);
    (
        field["value"].as_str().unwrap_or_default().to_owned(),
        selection,
        edited.unwrap_or_default(),
    )
}

fn open(rt: &Runtime<App>) -> bool {
    common::drive::has(rt, INPUT)
}

fn double_click(rt: &mut Runtime<App>, key: &str) {
    let apart = rt.double_click_interval + FRAME;
    rt.frame(apart);
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
    }
    rt.frame(FRAME);
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let apart = rt.double_click_interval + FRAME;
    rt.frame(apart);
    common::drive::click(rt, key);
}

#[test]
fn enter_f2_and_a_character_edit_the_active_cell_in_its_place_and_escape_puts_it_back() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    for start in [Key::Enter, Key::Function(2)] {
        plain(&mut rt, start.clone());
        assert_eq!(
            field(&rt),
            ("Jan".into(), Some([0, 3]), "B1".into()),
            "{start:?}"
        );
        assert_eq!(focused(&rt), format!("{INPUT}(ring)"));
        let cell = node(&rt, "sheet/cell/B1");
        assert_eq!(
            (&cell["role"], &cell["name"], &cell["children"][0]["key"]),
            (&"grid-cell".into(), &"B1 Jan".into(), &INPUT.into())
        );
        assert_eq!(node(&rt, INPUT)["name"], "Edit B1");
        typed(&mut rt, "Mar");
        plain(&mut rt, Key::Escape);
        assert!(!open(&rt));
        assert_eq!(focused(&rt), "sheet(ring)");
        assert_eq!(
            (text_of(&rt.state, "B1"), active(&rt.state)),
            ("Jan".into(), "B1")
        );
    }
    typed(&mut rt, "M");
    assert_eq!(field(&rt), ("M".into(), Some([1, 1]), "B1".into()));
    plain(&mut rt, Key::Escape);
    assert_eq!(
        take(&mut rt),
        [
            "end B1 Escape at B1",
            "end B1 Escape at B1",
            "end B1 Escape at B1"
        ]
    );
    plain(&mut rt, Key::Text(" ".into()));
    assert!(!open(&rt));
    assert_eq!(
        rt.state.passed,
        [Key::Text(" ".into())],
        "Space stays the app's"
    );
}

#[test]
fn characters_typed_in_one_frame_all_reach_the_field() {
    let mut rt = app(|_| {});
    on(&mut rt, "C2");
    for c in ["4", "2"] {
        rt.key(KeyEvent {
            key: Key::Text(c.into()),
            mods: Mods::default(),
        });
    }
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(field(&rt).0, "42");
}

#[test]
fn enter_and_tab_save_and_move_on_past_disabled_cells_after_the_apps_own_listener() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "7");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        [
            "commit B1 \"7\" Enter(Forward)",
            "end B1 Enter(Forward) at B1"
        ]
    );
    assert_eq!(
        (text_of(&rt.state, "B1"), active(&rt.state)),
        ("7".into(), "B3")
    );
    assert_eq!(focused(&rt), "sheet(ring)");
    assert!(!open(&rt));

    for (end, mods, lands) in [
        (Key::Enter, SHIFT, "B1"),
        (Key::Tab, Mods::default(), "C1"),
        (Key::Tab, Mods::default(), "C1"),
        (Key::Tab, SHIFT, "B1"),
    ] {
        plain(&mut rt, Key::Function(2));
        key(&mut rt, end.clone(), mods);
        assert_eq!(active(&rt.state), lands, "{end:?} shift={}", mods.shift);
        assert_eq!(focused(&rt), "sheet(ring)");
    }
    assert!(
        take(&mut rt).iter().all(|line| !line.starts_with("commit")),
        "text left as it was saves nothing, and still moves on"
    );
}

#[test]
fn escape_keeps_the_range_and_a_save_drops_it() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    key(&mut rt, Key::Right, SHIFT);
    assert_eq!(range(&rt.state), ["B1", "C1"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        field(&rt).2,
        "B1",
        "the active cell, not the range's far corner"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(
        (active(&rt.state), range(&rt.state)),
        ("B1", vec!["B1", "C1"])
    );
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Enter);
    assert_eq!((active(&rt.state), range(&rt.state)), ("B3", vec![]));
}

#[test]
fn right_to_left_tab_goes_to_the_next_column_on_the_left() {
    let mut rt = app(|s| s.dir = LayoutDirection::RightToLeft);
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Tab);
    assert_eq!(active(&rt.state), "C1");
    assert!(rect(&rt, "sheet/cell/C1")[0] < rect(&rt, "sheet/cell/B1")[0]);
}

#[test]
fn a_double_click_edits_its_cell_with_the_text_selected() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    double_click(&mut rt, "sheet/cell/C2");
    assert_eq!(field(&rt), ("1250".into(), Some([0, 4]), "C2".into()));
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), INPUT);
    assert_eq!(active(&rt.state), "C2", "its first press made it active");
    let cell = node(&rt, "sheet/cell/C2");
    assert!(
        !cell["actions"].to_string().contains("click"),
        "the cell being edited takes no press: {cell}"
    );
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "sheet");
}

#[test]
fn a_cell_that_cant_be_edited_reads_read_only_and_leaves_its_keys_to_the_app() {
    let mut rt = app(|_| {});
    assert!(states(&node(&rt, "sheet/cell/A2")).contains(&"read-only"));
    assert!(!states(&node(&rt, "sheet/cell/C2")).contains(&"read-only"));
    on(&mut rt, "A2");
    for pressed in [Key::Enter, Key::Function(2), Key::Text("x".into())] {
        plain(&mut rt, pressed);
    }
    assert!(!open(&rt));
    assert_eq!(
        rt.state.passed,
        [Key::Enter, Key::Function(2), Key::Text("x".into())]
    );
    double_click(&mut rt, "sheet/cell/A3");
    assert!(!open(&rt));
    assert_eq!(active(&rt.state), "A3");
}

#[test]
fn a_grid_without_an_editor_reads_no_cell_read_only_and_leaves_enter_to_the_app() {
    let mut rt = app(|s| s.edits = false);
    assert!(!states(&node(&rt, "sheet/cell/A2")).contains(&"read-only"));
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    double_click(&mut rt, "sheet/cell/C2");
    assert!(!open(&rt));
    assert_eq!(rt.state.passed, [Key::Enter]);
}

#[test]
fn a_press_on_another_cell_saves_and_makes_that_cell_active() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "5");
    click(&mut rt, "sheet/cell/C3");
    assert_eq!(
        take(&mut rt),
        ["commit B1 \"5\" FocusOut", "end B1 FocusOut at B1"]
    );
    assert!(!open(&rt));
    assert_eq!(
        (text_of(&rt.state, "B1"), active(&rt.state)),
        ("5".into(), "C3")
    );
    assert_eq!(focused(&rt), "sheet");
}

#[test]
fn a_refused_text_keeps_the_field_and_the_grid_passes_every_key_until_editing_ends() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "no");
    plain(&mut rt, Key::Enter);
    assert_eq!(take(&mut rt), ["commit B1 \"no\" Enter(Forward)"]);
    assert_eq!(field(&rt), ("no".into(), Some([2, 2]), "B1".into()));
    assert_eq!(announced(&rt), REFUSAL);
    assert_eq!(active(&rt.state), "B1");

    click(&mut rt, "sheet/cell/C3");
    assert_eq!(take(&mut rt), ["commit B1 \"no\" FocusOut"]);
    assert_eq!((field(&rt).0, focused(&rt)), ("no".into(), "sheet".into()));
    assert_eq!(
        active(&rt.state),
        "C3",
        "the press still made its cell active"
    );
    for pressed in [Key::Down, Key::Enter, Key::Text("x".into())] {
        plain(&mut rt, pressed);
    }
    assert_eq!(
        (active(&rt.state), rt.state.passed.len()),
        ("C3", 3),
        "the grid took none"
    );

    plain(&mut rt, Key::Tab);
    assert_eq!(
        focused(&rt),
        format!("{INPUT}(ring)"),
        "Tab goes back to the field"
    );
    plain(&mut rt, Key::Backspace);
    plain(&mut rt, Key::Backspace);
    typed(&mut rt, "6");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        [
            "commit B1 \"6\" Enter(Forward)",
            "end B1 Enter(Forward) at C3"
        ]
    );
    assert_eq!(
        active(&rt.state),
        "B3",
        "Enter moves down from the cell that was edited"
    );
}

#[test]
fn an_edit_the_app_starts_moves_on_and_goes_back_to_the_grid_only_where_its_editor_says() {
    for (to_grid, lands) in [(true, "sheet(ring)"), (false, "after(ring)")] {
        let mut rt = app(|_| {});
        rt.update(|_, tx| tx.focus("after", true));
        rt.frame(FRAME);
        rt.update(move |s, tx| {
            let edit = match to_grid {
                true => editor().focus_return(|_| "sheet".to_owned()),
                false => editor(),
            };
            assert!(edit.start(s, &"C1", Start::new(StartReason::Programmatic), tx));
        });
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(field(&rt).2, "C1");
        plain(&mut rt, Key::Enter);
        assert_eq!(active(&rt.state), "C2", "to_grid={to_grid}");
        assert_eq!(focused(&rt), lands);
    }
}

#[test]
fn a_paste_the_clipboard_answers_after_an_edit_started_writes_nothing() {
    let mut rt = app(|s| s.pastes = true);
    let board = rune::clipboard::memory();
    board.set_text("801");
    rt.use_clipboard(&board);
    on(&mut rt, "B1");
    // The clipboard answers in a later frame than the keys of this one.
    for (pressed, mods) in [
        (Key::Command('v'), PRIMARY),
        (Key::Text("921".into()), Mods::default()),
        (Key::Enter, Mods::default()),
    ] {
        rt.key(KeyEvent { key: pressed, mods });
    }
    settle(&mut rt);
    assert_eq!(
        (text_of(&rt.state, "B1"), active(&rt.state)),
        ("921".into(), "B3")
    );
    assert_eq!(
        take(&mut rt),
        [
            "commit B1 \"921\" Enter(Forward)",
            "end B1 Enter(Forward) at B1"
        ]
    );

    key(&mut rt, Key::Command('v'), PRIMARY);
    settle(&mut rt);
    assert_eq!(
        take(&mut rt),
        ["write B3 \"801\""],
        "a paste with no edit after it writes"
    );
}

#[test]
fn a_cut_the_clipboard_takes_after_an_edit_started_clears_nothing() {
    let mut rt = app(|s| (s.pastes, s.cuts) = (true, true));
    rt.use_clipboard(&rune::clipboard::memory());
    on(&mut rt, "B1");
    // The clipboard takes the text in a later frame than the keys of this one.
    for (pressed, mods) in [
        (Key::Command('x'), PRIMARY),
        (Key::Text("921".into()), Mods::default()),
        (Key::Enter, Mods::default()),
    ] {
        rt.key(KeyEvent { key: pressed, mods });
    }
    settle(&mut rt);
    assert_eq!(
        (text_of(&rt.state, "B1"), active(&rt.state)),
        ("921".into(), "B3")
    );
    assert_eq!(
        take(&mut rt),
        [
            "commit B1 \"921\" Enter(Forward)",
            "end B1 Enter(Forward) at B1"
        ]
    );

    key(&mut rt, Key::Command('x'), PRIMARY);
    settle(&mut rt);
    assert_eq!(
        take(&mut rt),
        ["write B3 \"\""],
        "a cut with no edit after it clears"
    );
}

#[test]
fn a_refused_edit_whose_cell_the_app_removes_ends_at_the_grids_next_key() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "no");
    click(&mut rt, "sheet/cell/B3");
    assert_eq!((field(&rt).0, focused(&rt)), ("no".into(), "sheet".into()));
    take(&mut rt);

    rt.update(|s, _| {
        s.sheet.0.drain(..3);
    });
    settle(&mut rt);
    assert!(!open(&rt));
    plain(&mut rt, Key::Right);
    assert_eq!(active(&rt.state), "C3", "the grid takes the key");
    assert_eq!(
        take(&mut rt).last().map(String::as_str),
        Some("end B1 Cancelled at B3")
    );
    plain(&mut rt, Key::Function(2));
    assert_eq!(field(&rt).2, "C3");
}

#[test]
fn a_cell_made_read_only_while_edited_saves_nothing_and_its_edit_ends_at_the_next_key() {
    let mut rt = app(|_| {});
    on(&mut rt, "B1");
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "900");
    take(&mut rt);
    rt.update(|s, _| s.locked.push("B1"));
    settle(&mut rt);
    assert!(!open(&rt));
    assert!(states(&node(&rt, "sheet/cell/B1")).contains(&"read-only"));
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), "sheet");

    plain(&mut rt, Key::Enter);
    assert_eq!(text_of(&rt.state, "B1"), "Jan");
    assert_eq!(
        take(&mut rt),
        ["end B1 Cancelled at B1"],
        "the app's commit never ran"
    );
    assert!(!open(&rt));
    plain(&mut rt, Key::Right);
    assert_eq!(active(&rt.state), "C1");
}

#[test]
fn an_edit_the_app_starts_on_a_cell_the_grid_keeps_read_only_shows_no_field_and_writes_nothing() {
    let mut rt = app(|_| {});
    on(&mut rt, "A3");
    rt.update(|s, tx| {
        let start = Start::new(StartReason::Programmatic);
        assert!(editor().start(s, &"A3", start, tx));
    });
    settle(&mut rt);
    assert!(!open(&rt));
    rt.update(|_, tx| tx.focus("sheet", true));
    settle(&mut rt);

    typed(&mut rt, "9");
    assert_eq!(
        rt.state.passed,
        [Key::Text("9".into())],
        "A3 can't be edited"
    );
    assert_eq!(take(&mut rt), ["end A3 Cancelled at A3"]);
    assert_eq!(text_of(&rt.state, "A3"), "Food");
    plain(&mut rt, Key::Right);
    assert_eq!(active(&rt.state), "B3");
}

#[test]
fn a_cell_the_editors_own_rule_refuses_reads_read_only_in_a_grid_that_only_edits() {
    for pastes in [false, true] {
        let mut rt = app(|s| {
            s.editor_refuses = Some("C2");
            s.pastes = pastes;
        });
        let read_only = states(&node(&rt, "sheet/cell/C2")).contains(&"read-only");
        assert_eq!(read_only, !pastes, "a paste can still change it: {pastes}");
        on(&mut rt, "C2");
        plain(&mut rt, Key::Enter);
        assert!(!open(&rt));
        assert_eq!(rt.state.passed, [Key::Enter]);
        double_click(&mut rt, "sheet/cell/C2");
        assert!(!open(&rt));
    }
}
