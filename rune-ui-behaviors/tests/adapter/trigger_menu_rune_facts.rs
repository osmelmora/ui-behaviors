use crate::common;

use common::drive::{focused, node};
use rune::clipboard::{self, MemoryClipboard};
use rune::{
    ClipboardContent, Cx, El, Env, Ime, Key, KeyEvent, Keybind, Mark, Mods, Runtime, TextEdit,
    TextStyle, Tx, col, el, text_input,
};
use std::ops::Range;

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct App {
    edit: TextEdit,
    log: Vec<String>,
    caret: Option<[f32; 4]>,
    take_keys: bool,
    max_len: Option<usize>,
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let caret = cx.caret("field");
    let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
        .key("field")
        .label("field")
        .size(300.0, 60.0)
        .on_edit(|s: &mut App| &mut s.edit)
        .on_input_change(|s: &mut App, _: &mut Tx| {
            let line = format!("change {:?} at {:?}", s.edit.text, s.edit.range());
            s.log.push(line);
        })
        .on_input_selection(|s: &mut App, _: &mut Tx| {
            let line = format!("caret {:?} in {:?}", s.edit.range(), s.edit.text);
            s.log.push(line);
        })
        .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            let ctrl_space = Keybind::new("ctrl+space").matches_tx(ev, tx);
            s.log
                .push(format!("key {:?} {:?} {ctrl_space}", ev.key, ev.mods));
            s.take_keys
        });
    let field = match s.max_len {
        Some(max_len) => field.max_len(max_len),
        None => field,
    };
    // A view can't write state, so a probe keyed by what the view read reports it once
    // mounted. A new rect is a new key, which mounts a new probe: only a view that ran again
    // after the caret moved can report the new rect.
    let probe = el()
        .key(format!("probe/{caret:?}"))
        .size(1.0, 1.0)
        .on_layout_tx(move |s: &mut App, _, _: &mut Tx| s.caret = caret);
    col()
        .child(el().key("before").focusable(true).size(40.0, 20.0))
        .child(field)
        .child(el().key("after").focusable(true).size(40.0, 20.0))
        .child(probe)
}

fn runtime(text: &str) -> Runtime<App> {
    editing(TextEdit::new(text))
}

fn editing(edit: TextEdit) -> Runtime<App> {
    let app = App {
        edit,
        ..App::default()
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn typed(rt: &mut Runtime<App>, text: &str) {
    key(rt, Key::Text(text.into()), Mods::default());
}

fn field_rect(rt: &Runtime<App>) -> [f32; 4] {
    let elements = rt.elements().into_iter();
    let field = elements
        .into_iter()
        .find(|e| e.key.as_deref() == Some("field"));
    field.expect("the field").rect
}

const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};

const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: cfg!(target_os = "macos"),
    logo: false,
};

#[test]
fn the_caret_rect_is_known_only_while_the_field_has_focus_and_moves_with_the_caret() {
    let mut rt = runtime("");
    assert_eq!(rt.state.caret, None);
    focus(&mut rt, "field");
    let start = rt.state.caret.expect("a focused field's caret");
    let field = field_rect(&rt);
    assert!(
        start[0] >= field[0] && start[1] >= field[1],
        "{start:?} in {field:?}"
    );
    assert!(start[3] > 0.0, "a caret line has a height");
    typed(&mut rt, "hello @");
    let after = rt.state.caret.unwrap();
    assert!(after[0] > start[0], "{after:?} right of {start:?}");
    assert_eq!(after[1], start[1], "on the same line");
    key(&mut rt, Key::Left, Mods::default());
    let back = rt.state.caret.unwrap();
    assert!(back[0] < after[0], "a caret move alone runs the view again");
    focus(&mut rt, "before");
    assert_eq!(rt.state.caret, None);
}

#[test]
fn a_new_line_moves_the_caret_rect_down() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    let first = rt.state.caret.unwrap();
    key(
        &mut rt,
        Key::Enter,
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    assert_eq!(rt.state.edit.text, "\n");
    let second = rt.state.caret.unwrap();
    assert!(second[1] > first[1]);
}

#[test]
fn a_replacement_in_an_undo_group_is_one_step_with_the_caret_after_it() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    typed(&mut rt, "hi ");
    typed(&mut rt, "@al");
    rt.update(|s, _| {
        s.edit.undo_group(|edit| {
            edit.set_selection(3, 6);
            edit.insert("@Alice ");
        })
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.edit.text, "hi @Alice ");
    assert_eq!(rt.state.edit.range(), (10, 10));
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(
        rt.state.edit.text, "hi @al",
        "one undo takes the replacement back"
    );
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_ne!(
        rt.state.edit.text, "hi @al",
        "the typing before is a step of its own"
    );
}

#[test]
fn an_undo_reports_its_change_as_any_edit() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    typed(&mut rt, "@al");
    rt.update(|s, _| {
        s.edit.undo_group(|edit| {
            edit.set_selection(0, 3);
            edit.insert("@Alice ");
        })
    });
    rt.frame(FRAME);
    rt.state.log.clear();
    key(&mut rt, Key::Command('z'), PRIMARY);
    let change = rt.state.log.iter().find(|line| line.starts_with("change"));
    assert_eq!(change.map(String::as_str), Some("change \"@al\" at (3, 3)"));
}

#[test]
fn an_edit_reports_its_change_and_then_its_caret_and_a_caret_move_only_the_caret() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    rt.state.log.clear();
    typed(&mut rt, "ab");
    key(&mut rt, Key::Left, Mods::default());
    key(&mut rt, Key::Home, Mods::default());
    key(&mut rt, Key::Home, Mods::default());
    let lines: Vec<&str> = rt.state.log.iter().map(String::as_str).collect();
    let reports: Vec<&str> = lines
        .into_iter()
        .filter(|line| !line.starts_with("key"))
        .collect();
    assert_eq!(
        reports,
        [
            "change \"ab\" at (2, 2)",
            "caret (2, 2) in \"ab\"",
            "caret (1, 1) in \"ab\"",
            "caret (0, 0) in \"ab\"",
        ],
        "a second Home moves nothing and reports nothing"
    );
}

#[test]
fn the_apps_own_caret_move_and_text_change_report_nothing() {
    let mut rt = runtime("abc");
    focus(&mut rt, "field");
    rt.state.log.clear();
    rt.update(|s, _| s.edit.set_caret(1));
    rt.frame(FRAME);
    rt.update(|s, _| s.edit.replace_text("xyz"));
    rt.frame(FRAME);
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
}

#[test]
fn a_composition_reports_nothing_until_it_commits_and_the_caret_rect_follows_it() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    typed(&mut rt, "a");
    let before = rt.state.caret.unwrap();
    rt.state.log.clear();
    rt.ime(Ime::Preedit("＠".into(), Some((3, 3)), Vec::new()));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
    assert_eq!(rt.state.edit.text, "a");
    assert!(rt.state.edit.is_composing());
    let composing = rt.state.caret.unwrap();
    assert!(
        composing[0] > before[0],
        "at the cursor inside the composition"
    );
    rt.ime(Ime::Commit("＠".into()));
    rt.frame(FRAME);
    assert_eq!(
        rt.state.log,
        ["change \"a＠\" at (4, 4)", "caret (4, 4) in \"a＠\""]
    );
    assert!(!rt.state.edit.is_composing());
}

#[test]
fn control_space_reaches_the_fields_key_handler_as_a_space_the_keybind_matches() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    rt.state.take_keys = true;
    rt.state.log.clear();
    key(&mut rt, Key::Text(" ".into()), CTRL);
    assert_eq!(rt.state.log.len(), 1, "{:?}", rt.state.log);
    assert!(rt.state.log[0].ends_with("true"), "{:?}", rt.state.log);
    assert_eq!(rt.state.edit.text, "", "a taken key types nothing");
}

/// `hi @Ada ` with a token at 3 to 7, in a field that takes tokens and no formatting.
fn with_token() -> TextEdit {
    let mut edit = TextEdit::new("hi ").rich().allow_marks([]).allow_blocks([]);
    edit.insert_pill("id:ada", "@Ada");
    edit.insert(" ");
    edit
}

fn pills(edit: &TextEdit) -> Vec<(Range<usize>, String)> {
    edit.pills().map(|(at, id)| (at, id.to_owned())).collect()
}

fn ada(at: Range<usize>) -> [(Range<usize>, String); 1] {
    [(at, "id:ada".to_owned())]
}

fn select(rt: &mut Runtime<App>, from: usize, to: usize) {
    rt.update(move |s, _| s.edit.set_selection(from, to));
    rt.frame(FRAME);
}

fn paste(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.request_paste());
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn with_clipboard(rt: &mut Runtime<App>) -> MemoryClipboard {
    let clipboard = clipboard::memory();
    rt.use_clipboard(&clipboard);
    clipboard
}

fn changes(rt: &Runtime<App>) -> Vec<&str> {
    let log = rt.state.log.iter().map(String::as_str);
    log.filter(|line| line.starts_with("change")).collect()
}

#[test]
fn a_field_that_allows_no_marks_keeps_tokens_and_takes_no_bold_from_a_key_or_pasted_html() {
    let mut formatted = TextEdit::new("hi ").rich();
    formatted.insert_pill("id:ada", "@Ada");
    formatted.insert(" ");
    for (edit, takes_bold) in [(with_token(), false), (formatted, true)] {
        let mut rt = editing(edit);
        let clipboard = with_clipboard(&mut rt);
        focus(&mut rt, "field");
        let bold = |rt: &Runtime<App>| {
            let marks = rt.state.edit.marks();
            marks.iter().filter(|m| m.mark == Mark::Bold).count() > 0
        };
        select(&mut rt, 0, 8);
        key(&mut rt, Key::Command('b'), PRIMARY);
        assert_eq!(bold(&rt), takes_bold, "⌘B");
        key(&mut rt, Key::Command('b'), PRIMARY);
        assert!(!bold(&rt));
        select(&mut rt, 8, 8);
        clipboard.set_content(ClipboardContent::new("new").with_html("<b>new</b>"));
        paste(&mut rt);
        assert_eq!(rt.state.edit.text, "hi @Ada new");
        assert_eq!(bold(&rt), takes_bold, "pasted HTML");
        assert_eq!(pills(&rt.state.edit), ada(3..7));
    }
}

#[test]
fn tab_leaves_a_field_that_allows_no_blocks_and_shift_enter_writes_a_line_break() {
    let mut rt = editing(with_token());
    focus(&mut rt, "field");
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    key(&mut rt, Key::Enter, shift);
    assert_eq!(rt.state.edit.text, "hi @Ada \n");
    key(&mut rt, Key::Tab, Mods::default());
    assert_eq!(rt.state.edit.text, "hi @Ada \n");
    assert!(focused(&rt).starts_with("after"), "{}", focused(&rt));
}

#[test]
fn an_arrow_crosses_a_token_and_backspace_delete_and_a_selection_take_it_whole() {
    let mut rt = editing(with_token());
    focus(&mut rt, "field");
    key(&mut rt, Key::Left, Mods::default());
    assert_eq!(rt.state.edit.range(), (7, 7));
    key(&mut rt, Key::Left, Mods::default());
    assert_eq!(rt.state.edit.range(), (3, 3));
    key(&mut rt, Key::Right, Mods::default());
    assert_eq!(rt.state.edit.range(), (7, 7));
    select(&mut rt, 1, 5);
    assert_eq!(rt.state.edit.range(), (1, 7));
    for (caret, erase) in [(7, Key::Backspace), (3, Key::Delete)] {
        select(&mut rt, caret, caret);
        key(&mut rt, erase, Mods::default());
        assert_eq!(rt.state.edit.text, "hi  ");
        assert!(pills(&rt.state.edit).is_empty());
        key(&mut rt, Key::Command('z'), PRIMARY);
        assert_eq!(pills(&rt.state.edit), ada(3..7));
    }
}

#[test]
fn a_token_and_the_space_after_it_in_an_undo_group_are_one_step() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    typed(&mut rt, "@a");
    rt.update(|s, _| {
        s.edit.undo_group(|edit| {
            edit.replace_with_pill(0..2, "id:ada", "@Ada");
            edit.insert(" ");
        })
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.edit.text, "@Ada ");
    assert_eq!(pills(&rt.state.edit), ada(0..4));
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(rt.state.edit.text, "@a");
    assert!(pills(&rt.state.edit).is_empty());
}

#[test]
fn a_cut_a_paste_an_undo_and_a_drag_of_a_token_each_report_a_change() {
    let mut rt = editing(with_token());
    with_clipboard(&mut rt);
    focus(&mut rt, "field");
    select(&mut rt, 3, 7);
    rt.state.log.clear();
    key(&mut rt, Key::Command('x'), PRIMARY);
    assert_eq!(changes(&rt), ["change \"hi  \" at (3, 3)"], "a cut");
    rt.state.log.clear();
    paste(&mut rt);
    assert_eq!(changes(&rt), ["change \"hi @Ada \" at (7, 7)"], "a paste");
    assert_eq!(pills(&rt.state.edit), ada(3..7));
    rt.state.log.clear();
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(changes(&rt).len(), 1, "an undo: {:?}", rt.state.log);
    assert!(pills(&rt.state.edit).is_empty());
    paste(&mut rt);

    let mut caret_at = |at: usize| {
        select(&mut rt, at, at);
        rt.frame(FRAME);
        let [x, y, _, h] = rt.state.caret.expect("a focused field's caret");
        (x, y + h / 2.0)
    };
    let (start, left, right) = (caret_at(0), caret_at(3), caret_at(7));
    select(&mut rt, 3, 7);
    rt.state.log.clear();
    rt.pointer_down((left.0 + right.0) / 2.0, left.1);
    rt.pointer_move(start.0, start.1);
    rt.frame(FRAME);
    rt.pointer_up(start.0, start.1);
    rt.frame(FRAME);
    assert_eq!(rt.state.edit.text, "@Adahi  ");
    assert_eq!(pills(&rt.state.edit), ada(0..4));
    assert_eq!(changes(&rt).len(), 1, "a drag: {:?}", rt.state.log);
}

#[test]
fn an_undo_that_turns_a_token_into_the_same_text_reports_no_change() {
    let mut rt = runtime("");
    focus(&mut rt, "field");
    typed(&mut rt, "@Ada");
    rt.update(|s, _| s.edit.replace_with_pill(0..4, "id:ada", "@Ada"));
    rt.frame(FRAME);
    assert_eq!(pills(&rt.state.edit), ada(0..4));
    rt.state.log.clear();
    key(&mut rt, Key::Command('z'), PRIMARY);
    assert_eq!(rt.state.edit.text, "@Ada");
    assert!(pills(&rt.state.edit).is_empty());
    assert!(changes(&rt).is_empty(), "{:?}", rt.state.log);
}

#[test]
fn a_token_pastes_whole_from_the_apps_own_copy_and_as_its_label_from_outside_or_into_a_limit() {
    let html = "<span data-pill=\"id:ada\">@Ada</span>";
    for (own_copy, max_len, keeps) in [
        (true, None, true),
        (false, None, false),
        (true, Some(100), false),
    ] {
        let mut rt = editing(with_token());
        let clipboard = with_clipboard(&mut rt);
        rt.state.max_len = max_len;
        focus(&mut rt, "field");
        select(&mut rt, 3, 7);
        key(&mut rt, Key::Command('c'), PRIMARY);
        if !own_copy {
            clipboard.set_content(ClipboardContent::new("@Ada").with_html(html));
        }
        select(&mut rt, 8, 8);
        paste(&mut rt);
        let case = format!("own copy {own_copy}, limit {max_len:?}");
        assert_eq!(rt.state.edit.text, "hi @Ada @Ada", "{case}");
        let count = pills(&rt.state.edit).len();
        assert_eq!(count, if keeps { 2 } else { 1 }, "{case}");
    }
}

#[test]
fn the_accessible_value_holds_a_tokens_label_and_saved_html_holds_the_token() {
    let mut rt = editing(with_token());
    focus(&mut rt, "field");
    assert_eq!(node(&rt, "field")["value"], "hi @Ada ");
    let saved = TextEdit::from_html(&rt.state.edit.to_html());
    assert_eq!(saved.text, "hi @Ada ");
    assert_eq!(pills(&saved), ada(3..7));
}
