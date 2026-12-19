use crate::common;

use std::borrow::Cow;
use std::num::NonZeroUsize;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, key, node, plain, states};
use rune::clipboard::MemoryClipboard;
use rune::{
    Cx, El, Env, Key, KeyEvent, KeyPlatform, LiveRegion, Mods, PhysicalInput, PhysicalKeyCode,
    Runtime, Tx, col, el, text,
};
use rune_ui_behaviors::{Grid, WriteReason, lens};
use ui_behaviors::{Collection, Grid as Pure, LayoutDirection, Rectangular, RowKind};

struct Cell {
    name: &'static str,
    text: String,
    closed: bool,
    kind: RowKind,
}

struct Sheet {
    cells: Vec<Cell>,
}

impl Collection for Sheet {
    type Key = &'static str;
    fn len(&self) -> usize {
        self.cells.len()
    }
    fn key(&self, index: usize) -> &'static str {
        self.cells[index].name
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        let Cell { name, text, .. } = &self.cells[index];
        format!("{name} {text}").into()
    }
    fn disabled(&self, index: usize) -> bool {
        self.cells[index].closed
    }
    fn row_kind(&self, index: usize) -> RowKind {
        self.cells[index].kind
    }
}

#[derive(Clone, Copy)]
struct TurnsOn {
    copy: bool,
    write: bool,
}

struct App {
    sheet: Sheet,
    grid: Pure<&'static str>,
    dir: LayoutDirection,
    on: TurnsOn,
    locked: &'static [&'static str],
    /// A paste swaps B1 and C3, as a sort would.
    sorts: bool,
    /// The sheet takes no change, by the app's own rule.
    frozen: bool,
    /// One line for each write the app heard.
    writes: Vec<String>,
    passed: Vec<Key>,
}

/// Three rows of three. B2 is disabled.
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

fn three(_: &Sheet) -> NonZeroUsize {
    NonZeroUsize::new(3).unwrap()
}

/// Refuses a write that holds "no", and says why.
fn write(s: &mut App, reason: WriteReason, cells: &[(&'static str, String)], tx: &mut Tx) -> bool {
    let texts: Vec<String> = cells
        .iter()
        .map(|(k, text)| format!("{k}={text}"))
        .collect();
    s.writes.push(format!("{reason:?} {}", texts.join(" ")));
    if s.frozen {
        return false;
    }
    if cells.iter().any(|(_, text)| text == "no") {
        tx.announce("The sheet takes no \"no\"", LiveRegion::Polite);
        return false;
    }
    for (key, text) in cells {
        let cell = s.sheet.cells.iter_mut().find(|cell| cell.name == *key);
        cell.expect("a cell of the sheet").text.clone_from(text);
    }
    if s.sorts && reason == WriteReason::Paste {
        s.sheet.cells.swap(1, 8);
    }
    true
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut grid = Grid::new("sheet", lens!(App => sheet, grid), three)
        .cell(|_, cell| text(cell.label.to_string()).size(60.0, 20.0))
        .editable(|s, key| !s.locked.contains(key));
    if s.on.copy {
        grid = grid.copy_text(|s, key| {
            let cell = s.sheet.cells.iter().find(|cell| cell.name == *key);
            cell.expect("a cell of the sheet").text.clone()
        });
    }
    if s.on.write {
        grid = grid.on_write(|s, change, tx| write(s, change.reason, change.cells, tx));
    }
    col()
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.passed.push(ev.key.clone());
            false
        })
        .children([
            el().key("before").focusable(true).size(60.0, 20.0),
            grid.view(s, cx, col(), "Budget", s.dir),
        ])
}

fn app(change: impl FnOnce(&mut App)) -> (Runtime<App>, MemoryClipboard) {
    let cells = CELLS.map(|(name, text)| Cell {
        name,
        text: text.into(),
        closed: name == "B2",
        kind: RowKind::Choice,
    });
    let mut s = App {
        sheet: Sheet {
            cells: cells.into(),
        },
        grid: Pure::multiple(),
        dir: LayoutDirection::LeftToRight,
        on: TurnsOn {
            copy: true,
            write: true,
        },
        locked: &[],
        sorts: false,
        frozen: false,
        writes: Vec::new(),
        passed: Vec::new(),
    };
    change(&mut s);
    let mut rt = Runtime::new(s, view, (320.0, 240.0), Env::default());
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.update(|_, tx| tx.focus("sheet", true));
    rt.frame(FRAME);
    (rt, clipboard)
}

fn sheet() -> (Runtime<App>, MemoryClipboard) {
    app(|_| {})
}

const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: true,
    logo: cfg!(target_os = "macos"),
};

fn command(rt: &mut Runtime<App>, c: char) {
    key(rt, Key::Command(c), PRIMARY);
    rt.frame(FRAME);
}

fn select(rt: &mut Runtime<App>, from: &'static str, to: &'static str) {
    rt.update(|s, _| {
        let cells = Rectangular::new(&s.sheet, three(&s.sheet)).unwrap();
        assert!(s.grid.select(&cells, &from, &to).handled);
    });
    rt.frame(FRAME);
}

fn copied(clipboard: &MemoryClipboard) -> String {
    clipboard.text().expect("text on the clipboard").to_string()
}

fn texts(rt: &Runtime<App>) -> Vec<&str> {
    (rt.state.sheet.cells.iter())
        .map(|cell| cell.text.as_str())
        .collect()
}

fn writes(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.writes)
}

/// The active cell, and the range's first row, first column, last row and last column.
fn at(rt: &Runtime<App>) -> (String, Option<[usize; 4]>) {
    let sheet = &rt.state.sheet;
    let cells = Rectangular::new(sheet, three(sheet)).unwrap();
    let range = rt.state.grid.range(&cells);
    let active = node(rt, "sheet")["activeDescendant"].clone();
    (
        active
            .as_str()
            .unwrap()
            .trim_start_matches("sheet/cell/")
            .to_owned(),
        range.map(|b| [b.top, b.left, b.bottom, b.right]),
    )
}

#[test]
fn copy_takes_the_selected_cells_as_tab_separated_text_and_changes_nothing() {
    let (mut rt, clipboard) = sheet();
    command(&mut rt, 'c');
    assert_eq!(copied(&clipboard), "Item", "the active cell alone");
    command(&mut rt, 'a');
    let silence = announced(&rt);
    command(&mut rt, 'c');
    assert_eq!(
        copied(&clipboard),
        "Item\tJan\tFeb\nRent\t\t1250\nFood\t420\t385",
        "B2 is disabled"
    );
    assert_eq!(announced(&rt), silence);
    assert_eq!(at(&rt), ("A1".into(), Some([0, 0, 2, 2])));
    assert!(writes(&mut rt).is_empty() && rt.state.passed.is_empty());
}

#[test]
fn a_copied_cell_with_tabs_quotes_and_line_breaks_pastes_back_whole() {
    let (mut rt, clipboard) = sheet();
    let odd = "3\" pan\tand\nlid";
    rt.state.sheet.cells[0].text = odd.into();
    rt.state.sheet.cells[3].text = String::new();
    select(&mut rt, "A1", "A2");
    command(&mut rt, 'c');
    assert_eq!(copied(&clipboard), "\"3\"\" pan\tand\nlid\"\n\n");
    select(&mut rt, "C2", "C2");
    command(&mut rt, 'v');
    assert_eq!((texts(&rt)[5], texts(&rt)[8]), (odd, ""));
}

#[test]
fn cut_copies_the_cells_and_clears_them_in_one_write() {
    let (mut rt, clipboard) = sheet();
    select(&mut rt, "B1", "C2");
    let silence = announced(&rt);
    command(&mut rt, 'x');
    assert_eq!(copied(&clipboard), "Jan\tFeb\n\t1250");
    assert_eq!(writes(&mut rt), ["Cut B1= C1= C2="]);
    assert_eq!(texts(&rt)[..6], ["Item", "", "", "Rent", "closed", ""]);
    assert_eq!(
        at(&rt),
        ("B1".into(), Some([0, 1, 1, 2])),
        "the range stays"
    );
    assert_eq!(announced(&rt), silence);
}

#[test]
fn a_paste_writes_from_the_selections_top_left_and_selects_and_says_what_it_covers() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("1\t2\r\n3\t4\r\n");
    select(&mut rt, "C3", "A2");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste A2=1 A3=3 B3=4"], "B2 is disabled");
    assert_eq!(
        texts(&rt),
        ["Item", "Jan", "Feb", "1", "closed", "1250", "3", "4", "385"]
    );
    assert_eq!(at(&rt), ("A2".into(), Some([1, 0, 2, 1])));
    assert_eq!(announced(&rt), "2 rows by 2 columns selected");
    rt.update(|_, tx| tx.announce("Something else", LiveRegion::Polite));
    rt.frame(FRAME);
    command(&mut rt, 'v');
    assert_eq!(
        announced(&rt),
        "2 rows by 2 columns selected",
        "again over the same cells"
    );
}

#[test]
fn a_paste_stops_at_the_last_row_and_column() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("1\t2\n3\t4\n5\t6");
    select(&mut rt, "C2", "C2");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste C2=1 C3=3"]);
    assert_eq!(at(&rt), ("C2".into(), Some([1, 2, 2, 2])));
}

#[test]
fn one_pasted_text_fills_one_cell_of_a_range() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("7");
    select(&mut rt, "A1", "C3");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste A1=7"]);
    assert_eq!(at(&rt), ("A1".into(), None));
    assert_eq!(announced(&rt), "1 cell selected");
}

#[test]
fn delete_and_backspace_clear_the_cells_and_pass_with_another_modifier() {
    let (mut rt, _clipboard) = sheet();
    select(&mut rt, "A1", "A2");
    let silence = announced(&rt);
    plain(&mut rt, Key::Delete);
    assert_eq!(writes(&mut rt), ["Clear A1= A2="]);
    select(&mut rt, "C3", "C3");
    plain(&mut rt, Key::Backspace);
    key(&mut rt, Key::Backspace, SHIFT);
    assert_eq!(writes(&mut rt), ["Clear C3=", "Clear C3="]);
    assert_eq!(announced(&rt), silence);
    assert!(rt.state.passed.is_empty());
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let control = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for mods in [alt, control, PRIMARY] {
        key(&mut rt, Key::Delete, mods);
    }
    assert!(writes(&mut rt).is_empty());
    assert_eq!(rt.state.passed, [Key::Delete, Key::Delete, Key::Delete]);
}

#[test]
fn a_cell_that_is_not_editable_reads_read_only_copies_and_never_changes() {
    let (mut rt, clipboard) = app(|s| s.locked = &["A2", "C2"]);
    let read_only = |name: &str| {
        let node = node(&rt, &format!("sheet/cell/{name}"));
        states(&node).contains(&"read-only")
    };
    assert_eq!(
        ["A1", "A2", "B2", "C2"].map(read_only),
        [false, true, false, true]
    );
    select(&mut rt, "A1", "C2");
    command(&mut rt, 'x');
    assert_eq!(copied(&clipboard), "Item\tJan\tFeb\nRent\t\t1250");
    assert_eq!(writes(&mut rt), ["Cut A1= B1= C1="]);
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste A1=Item B1=Jan C1=Feb"]);
    assert_eq!(at(&rt), ("A1".into(), Some([0, 0, 1, 2])));
    let covered = announced(&rt);
    select(&mut rt, "C2", "C2");
    clipboard.set_text("9\t9");
    command(&mut rt, 'v');
    plain(&mut rt, Key::Delete);
    assert!(writes(&mut rt).is_empty(), "no cell there can change");
    assert_eq!((at(&rt), announced(&rt)), (("C2".into(), None), covered));
    assert!(rt.state.passed.is_empty(), "the keys are still the grid's");
}

#[test]
fn a_paste_the_app_refuses_changes_no_cell_and_selects_nothing_new() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("1\tno");
    select(&mut rt, "C3", "B3");
    let before: Vec<String> = texts(&rt).into_iter().map(str::to_owned).collect();
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste B3=1 C3=no"]);
    assert_eq!(texts(&rt), before);
    assert_eq!(at(&rt), ("C3".into(), Some([2, 1, 2, 2])));
    assert_eq!(
        announced(&rt),
        "The sheet takes no \"no\"",
        "the app's words"
    );
}

#[test]
fn an_empty_clipboard_pastes_nothing_and_one_copied_empty_cell_clears_one() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("");
    command(&mut rt, 'v');
    assert!(writes(&mut rt).is_empty());
    assert!(rt.state.passed.is_empty(), "the key is still the grid's");
    rt.state.sheet.cells[2].text = String::new();
    select(&mut rt, "C1", "C1");
    command(&mut rt, 'c');
    select(&mut rt, "A1", "A1");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste A1="]);
}

#[test]
fn a_held_key_works_once() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("7");
    for (code, k, mods, expected) in [
        (
            PhysicalKeyCode::KeyV,
            Key::Command('v'),
            PRIMARY,
            "Paste A1=7",
        ),
        (PhysicalKeyCode::KeyX, Key::Command('x'), PRIMARY, "Cut A1="),
        (
            PhysicalKeyCode::Delete,
            Key::Delete,
            Mods::default(),
            "Clear A1=",
        ),
    ] {
        for (pressed, repeat) in [(true, false), (true, true), (true, true), (false, false)] {
            let physical = PhysicalInput::Key {
                key: code,
                mods,
                pressed,
                repeat,
                text: None,
                consumed_mods: Mods::default(),
            };
            let key = k.clone();
            rt.physical_key_input(physical, KeyEvent { key, mods }, None);
            for _ in 0..3 {
                rt.frame(FRAME);
            }
        }
        assert_eq!(writes(&mut rt), [expected], "{k:?}");
    }
    assert!(rt.state.passed.is_empty(), "repeats are still the grid's");
}

#[test]
fn a_paste_lands_on_the_cell_of_its_key_press_whatever_the_user_or_the_app_does_next() {
    let paste_then = |change: fn(&mut Runtime<App>)| {
        let (mut rt, clipboard) = sheet();
        clipboard.set_text("1\t2");
        rt.key(KeyEvent {
            key: Key::Command('v'),
            mods: PRIMARY,
        });
        change(&mut rt);
        for _ in 0..4 {
            rt.frame(FRAME);
        }
        (writes(&mut rt), at(&rt))
    };
    let moves: fn(&mut Runtime<App>) = |rt| {
        rt.key(KeyEvent {
            key: Key::Down,
            mods: Mods::default(),
        });
    };
    assert_eq!(
        paste_then(moves),
        (
            vec!["Paste A1=1 B1=2".into()],
            ("A1".into(), Some([0, 0, 0, 1]))
        )
    );
    let swaps_rows: fn(&mut Runtime<App>) = |rt| {
        rt.frame(FRAME);
        rt.update(|s, _| s.sheet.cells.rotate_left(3));
    };
    assert_eq!(
        paste_then(swaps_rows).0,
        ["Paste A1=1 B1=2"],
        "A1 is in the last row now"
    );
    let removes: fn(&mut Runtime<App>) = |rt| {
        rt.frame(FRAME);
        rt.update(|s, _| drop(s.sheet.cells.drain(..3)));
    };
    assert_eq!(paste_then(removes).0, Vec::<String>::new());
}

/// A browser sets `cmd` for ⌘ and for Ctrl alike, so the runtime's key platform, not the build's,
/// says which of the two is the primary modifier.
#[test]
fn the_primary_modifier_follows_the_runtimes_key_platform() {
    let command_key = Mods {
        cmd: true,
        logo: true,
        ..Mods::default()
    };
    let control = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    };
    for (platform, primary, other) in [
        (KeyPlatform::Mac, command_key, control),
        (KeyPlatform::Linux, control, command_key),
        (KeyPlatform::Windows, control, command_key),
    ] {
        let (mut rt, clipboard) = sheet();
        rt.set_key_platform(platform);
        clipboard.set_text("before");
        for c in ['c', 'x', 'v'] {
            key(&mut rt, Key::Command(c), other);
            rt.frame(FRAME);
        }
        assert_eq!(copied(&clipboard), "before", "{platform:?}");
        assert!(writes(&mut rt).is_empty(), "{platform:?}");
        assert_eq!(rt.state.passed.len(), 3, "{platform:?}");
        key(&mut rt, Key::Command('c'), primary);
        rt.frame(FRAME);
        assert_eq!(copied(&clipboard), "Item", "{platform:?}");
        key(&mut rt, Key::Command('x'), primary);
        rt.frame(FRAME);
        assert_eq!(writes(&mut rt), ["Cut A1="], "{platform:?}");
        assert_eq!(rt.state.passed.len(), 3, "{platform:?}");
    }
}

#[test]
fn the_keys_pass_until_the_app_turns_them_on() {
    let commands = ['c', 'x', 'v'].map(Key::Command);
    let all = [&commands[..], &[Key::Delete, Key::Backspace]].concat();
    for (copy, write, passed) in [
        (false, false, all.clone()),
        (true, false, all[1..].to_vec()),
        (false, true, commands[..2].to_vec()),
        (true, true, vec![]),
    ] {
        let (mut rt, _clipboard) = app(|s| s.on = TurnsOn { copy, write });
        for k in all.clone() {
            let mods = match k {
                Key::Command(_) => PRIMARY,
                _ => Mods::default(),
            };
            key(&mut rt, k, mods);
        }
        assert_eq!(rt.state.passed, passed, "copy {copy}, write {write}");
    }
}

#[test]
fn control_on_macos_and_any_second_modifier_leave_the_letters_to_the_app() {
    let (mut rt, clipboard) = sheet();
    let shifted = Mods {
        shift: true,
        ..PRIMARY
    };
    let alt = Mods {
        alt: true,
        ..PRIMARY
    };
    let mut passed = Vec::new();
    for c in ['c', 'x', 'v'] {
        for mods in [shifted, alt] {
            key(&mut rt, Key::Command(c), mods);
            passed.push(Key::Command(c));
        }
        if cfg!(target_os = "macos") {
            let control = Mods {
                ctrl: true,
                ..Mods::default()
            };
            key(&mut rt, Key::Text(c.to_string()), control);
            passed.push(Key::Text(c.to_string()));
        }
    }
    assert_eq!(rt.state.passed, passed);
    assert!(clipboard.text().is_none() && writes(&mut rt).is_empty());
}

#[test]
fn a_grid_without_selection_copies_and_clears_its_active_cell_and_takes_a_whole_block() {
    let (mut rt, clipboard) = app(|s| s.grid = Pure::none());
    let silence = announced(&rt);
    plain(&mut rt, Key::Right);
    command(&mut rt, 'x');
    assert_eq!(copied(&clipboard), "Jan");
    clipboard.set_text("1\t2\n3\t4");
    command(&mut rt, 'v');
    assert_eq!(
        writes(&mut rt),
        ["Cut B1=", "Paste B1=1 C1=2 C2=4"],
        "B2 is disabled"
    );
    assert_eq!(at(&rt), ("B1".into(), None));
    assert_eq!(announced(&rt), silence, "no cell is ever selected");
}

#[test]
fn a_right_to_left_grid_copies_and_pastes_in_column_order() {
    let (mut rt, clipboard) = app(|s| s.dir = LayoutDirection::RightToLeft);
    assert!(center(&rt, "sheet/cell/B1").0 < center(&rt, "sheet/cell/A1").0);
    key(&mut rt, Key::Left, SHIFT);
    command(&mut rt, 'c');
    assert_eq!(copied(&clipboard), "Item\tJan");
    select(&mut rt, "B3", "B3");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste B3=Item C3=Jan"]);
}

#[test]
fn a_grid_with_no_enabled_cell_passes_the_keys() {
    let (mut rt, _clipboard) = app(|s| s.sheet.cells.iter_mut().for_each(|c| c.closed = true));
    command(&mut rt, 'c');
    command(&mut rt, 'v');
    plain(&mut rt, Key::Delete);
    assert_eq!(
        rt.state.passed,
        [Key::Command('c'), Key::Command('v'), Key::Delete]
    );
}

#[test]
fn a_group_header_and_a_separator_copy_as_empty_cells_and_never_change() {
    let (mut rt, clipboard) = app(|s| {
        s.sheet.cells[2].kind = RowKind::GroupHeader;
        s.sheet.cells[6].kind = RowKind::Separator;
    });
    command(&mut rt, 'a');
    command(&mut rt, 'x');
    assert_eq!(copied(&clipboard), "Item\tJan\t\nRent\t\t1250\n\t420\t385");
    assert_eq!(writes(&mut rt), ["Cut A1= B1= A2= C2= B3= C3="]);
    plain(&mut rt, Key::Delete);
    assert_eq!(writes(&mut rt), ["Clear A1= B1= A2= C2= B3= C3="]);
    assert_eq!((texts(&rt)[2], texts(&rt)[6]), ("Feb", "Food"));
}

#[test]
fn a_cut_clears_nothing_when_the_clipboard_refuses_the_text() {
    let (mut rt, clipboard) = sheet();
    select(&mut rt, "B1", "C1");
    clipboard.set_text("before");
    clipboard.fail_writes(Some("no clipboard"));
    command(&mut rt, 'x');
    rt.frame(FRAME);
    assert_eq!(copied(&clipboard), "before");
    assert!(writes(&mut rt).is_empty());
    assert_eq!(texts(&rt)[1..3], ["Jan", "Feb"]);
    clipboard.fail_writes(None);
    command(&mut rt, 'x');
    rt.frame(FRAME);
    assert_eq!(writes(&mut rt), ["Cut B1= C1="]);
}

#[test]
fn a_cut_leaves_out_a_cell_that_stopped_taking_part_before_the_clipboard_answered() {
    let (mut rt, clipboard) = sheet();
    select(&mut rt, "B1", "C1");
    rt.key(KeyEvent {
        key: Key::Command('x'),
        mods: PRIMARY,
    });
    rt.frame(FRAME);
    assert!(
        writes(&mut rt).is_empty(),
        "the clipboard has yet to answer"
    );
    rt.update(|s, _| s.sheet.cells[2].closed = true);
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    assert_eq!(copied(&clipboard), "Jan\tFeb");
    assert_eq!(writes(&mut rt), ["Cut B1="]);
}

#[test]
fn a_paste_whose_write_moves_the_cells_selects_nothing() {
    let (mut rt, clipboard) = app(|s| s.sorts = true);
    select(&mut rt, "B1", "B1");
    let silence = announced(&rt);
    clipboard.set_text("7\t8");
    command(&mut rt, 'v');
    assert_eq!(writes(&mut rt), ["Paste B1=7 C1=8"]);
    assert_eq!(at(&rt), ("B1".into(), None));
    assert_eq!(announced(&rt), silence);
}

/// The clipboard answers through the `on_write` of the key press, which the app's own rule
/// refuses once the app has turned writes off.
#[test]
fn a_paste_answered_after_the_app_stopped_writing_is_refused_by_the_apps_own_rule() {
    let (mut rt, clipboard) = sheet();
    clipboard.set_text("7");
    rt.key(KeyEvent {
        key: Key::Command('v'),
        mods: PRIMARY,
    });
    rt.frame(FRAME);
    assert!(
        writes(&mut rt).is_empty(),
        "the clipboard has yet to answer"
    );
    rt.update(|s, _| {
        s.on.write = false;
        s.frozen = true;
    });
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    assert_eq!(writes(&mut rt), ["Paste A1=7"], "the key press's on_write");
    assert_eq!(texts(&rt)[0], "Item");
    assert_eq!(at(&rt), ("A1".into(), None));
}
