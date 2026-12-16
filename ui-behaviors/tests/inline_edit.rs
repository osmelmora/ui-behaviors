//! vercel's `createInlineEdit` tests from `rebuilt-blocks.test.ts`, by their names, through the
//! model's public API, and the rules those tests leave out. A test here is the host: it keeps
//! the values and the input's text, and answers each save.

use ui_behaviors::inline_edit::{
    EndReason, InputKey, Opening, Outcome, Start, StartReason, on_input_key, on_shown_key,
};
use ui_behaviors::{Direction, InlineEdit, KeyName, KeyPress, Mods};

const PRIMARY: Mods = Mods {
    primary: true,
    ..Mods::NONE
};
const ALT: Mods = Mods {
    alt: true,
    ..Mods::NONE
};
const SECONDARY: Mods = Mods {
    secondary: true,
    ..Mods::NONE
};
const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

const ENTER: EndReason = EndReason::Enter(Direction::Forward);

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    with(key, Mods::NONE)
}

fn with(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

fn held(key: KeyName<'_>) -> KeyPress<'_> {
    KeyPress {
        repeat: true,
        ..press(key)
    }
}

/// A table of two values, as vercel's test mounts. It refuses text that `valid` does.
struct Table {
    values: [(&'static str, String); 2],
    edit: InlineEdit<&'static str>,
    /// What the input holds.
    text: String,
    valid: fn(&str) -> bool,
    /// Each save the app was asked for.
    commits: Vec<(&'static str, String, EndReason)>,
}

impl Table {
    fn new() -> Self {
        Table {
            values: [("a", "Alpha".to_owned()), ("b", "Beta".to_owned())],
            edit: InlineEdit::new(),
            text: String::new(),
            valid: |_| true,
            commits: Vec::new(),
        }
    }

    fn value(&self, key: &str) -> &str {
        &self.values.iter().find(|(k, _)| *k == key).unwrap().1
    }

    /// Starts as a host does: from the cell of `key`, with the input filled.
    fn start(&mut self, key: &'static str, start: Start) -> bool {
        let value = self.value(key).to_owned();
        let origin = format!("cell-{key}");
        let started = self.edit.start(key, &value, start, Some(origin));
        if started {
            self.text = self.edit.opening().unwrap().text.to_owned();
        }
        started
    }

    fn press_cell(&mut self, key: &'static str, pressed: &KeyPress<'_>) -> bool {
        on_shown_key(pressed).is_some_and(|start| self.start(key, start))
    }

    fn end(&mut self, reason: EndReason) -> Outcome<&'static str> {
        match self.edit.end(&self.text, reason) {
            Outcome::Save { key, text, reason } => {
                let saved = (self.valid)(&text);
                if saved {
                    self.values.iter_mut().find(|(k, _)| *k == key).unwrap().1 = text.clone();
                }
                self.commits.push((key, text, reason));
                self.edit.answer(saved)
            }
            other => other,
        }
    }

    fn press_input(&mut self, pressed: &KeyPress<'_>) -> Option<Outcome<&'static str>> {
        match on_input_key(pressed, false) {
            InputKey::End(reason) => Some(self.end(reason)),
            InputKey::Consume | InputKey::Pass => None,
        }
    }
}

fn ended(
    key: &'static str,
    reason: EndReason,
    focus: Option<&str>,
) -> Option<Outcome<&'static str>> {
    Some(Outcome::Ended {
        key,
        reason,
        focus: focus.map(str::to_owned),
    })
}

#[test]
fn enter_starts_with_the_text_selected_enter_saves_and_focus_goes_back() {
    let mut table = Table::new();
    assert!(table.press_cell("a", &press(KeyName::Enter)));
    assert_eq!(table.edit.editing(), Some(&"a"));
    let opening = table.edit.opening().unwrap();
    assert_eq!((opening.text, opening.select_all), ("Alpha", true));

    table.text = "Alpha 2".to_owned();
    assert_eq!(
        table.press_input(&press(KeyName::Enter)),
        ended("a", ENTER, Some("cell-a")),
    );
    assert_eq!(table.value("a"), "Alpha 2");
    assert_eq!(table.edit.editing(), None);
    assert_eq!(table.edit.opening(), None);
    assert_eq!(table.commits, [("a", "Alpha 2".to_owned(), ENTER)]);
}

#[test]
fn typing_starts_over_with_the_character_and_escape_puts_the_text_back() {
    let mut table = Table::new();
    assert!(table.press_cell("b", &press(KeyName::Text("x"))));
    let opening = table.edit.opening().unwrap();
    assert_eq!((opening.text, opening.select_all), ("x", false));
    assert_eq!(
        table.press_input(&press(KeyName::Escape)),
        ended("b", EndReason::Escape, Some("cell-b")),
    );
    assert_eq!(table.value("b"), "Beta");
    assert_eq!(table.edit.editing(), None);
    assert_eq!(table.commits, []);
}

#[test]
fn text_that_doesnt_save_keeps_editing() {
    let mut table = Table::new();
    table.valid = |text| !text.is_empty();
    assert!(table.start("a", Start::new(StartReason::Programmatic)));
    table.text.clear();
    let refused = Outcome::Refused { refocus: true };
    assert_eq!(table.end(ENTER), refused);
    assert_eq!(table.edit.editing(), Some(&"a"));
    assert_eq!(table.value("a"), "Alpha");

    // The next text saves.
    table.text = "Al".to_owned();
    assert_eq!(Some(table.end(ENTER)), ended("a", ENTER, Some("cell-a")));
    assert_eq!(table.value("a"), "Al");
}

#[test]
fn a_refused_save_takes_focus_back_unless_leaving_asked_for_it() {
    for (reason, refocus) in [
        (ENTER, true),
        (EndReason::Tab(Direction::Forward), true),
        (EndReason::Programmatic, true),
        (EndReason::FocusOut, false),
    ] {
        let mut table = Table::new();
        table.valid = |_| false;
        assert!(table.press_cell("a", &press(KeyName::F2)));
        table.text = "No".to_owned();
        assert_eq!(
            table.end(reason),
            Outcome::Refused { refocus },
            "{reason:?}"
        );
        assert_eq!(table.edit.editing(), Some(&"a"), "{reason:?}");
    }
}

#[test]
fn unchanged_text_ends_without_a_save() {
    for reason in [
        ENTER,
        EndReason::Tab(Direction::Backward),
        EndReason::Programmatic,
    ] {
        let mut table = Table::new();
        assert!(table.press_cell("a", &press(KeyName::Enter)));
        assert_eq!(
            Some(table.end(reason)),
            ended("a", reason, Some("cell-a")),
            "{reason:?}"
        );
        assert_eq!(table.commits, [], "{reason:?}");
    }

    // Typed text is compared with the value, not with the character that started over.
    let mut table = Table::new();
    assert!(table.press_cell("a", &press(KeyName::Text("x"))));
    assert_eq!(
        Some(table.end(EndReason::FocusOut)),
        ended("a", EndReason::FocusOut, None)
    );
    assert_eq!(table.value("a"), "x");
    assert!(table.press_cell("a", &press(KeyName::Text("y"))));
    table.text = "x".to_owned();
    assert_eq!(Some(table.end(ENTER)), ended("a", ENTER, Some("cell-a")));
    assert_eq!(table.commits.len(), 1);
}

#[test]
fn text_left_alone_doesnt_overwrite_a_value_that_changed_meanwhile() {
    let mut table = Table::new();
    assert!(table.press_cell("a", &press(KeyName::Enter)));
    table.values[0].1 = "Synced".to_owned();
    assert_eq!(
        Some(table.end(EndReason::FocusOut)),
        ended("a", EndReason::FocusOut, None)
    );
    assert_eq!(table.value("a"), "Synced");
}

#[test]
fn every_save_and_every_end_carries_its_reason() {
    for (pressed, reason) in [
        (press(KeyName::Enter), ENTER),
        (
            with(KeyName::Enter, SHIFT),
            EndReason::Enter(Direction::Backward),
        ),
        (press(KeyName::Tab), EndReason::Tab(Direction::Forward)),
        (
            with(KeyName::Tab, SHIFT),
            EndReason::Tab(Direction::Backward),
        ),
    ] {
        let mut table = Table::new();
        assert!(table.press_cell("a", &press(KeyName::Enter)));
        table.text = "New".to_owned();
        assert_eq!(
            table.press_input(&pressed),
            ended("a", reason, Some("cell-a"))
        );
        assert_eq!(table.commits, [("a", "New".to_owned(), reason)]);
    }
}

#[test]
fn only_an_end_that_saves_asks_the_app() {
    for (reason, focus) in [
        (EndReason::Escape, Some("cell-a")),
        (EndReason::Cancelled, Some("cell-a")),
        (EndReason::Replaced, None),
    ] {
        let mut table = Table::new();
        assert!(table.press_cell("a", &press(KeyName::Enter)));
        table.text = "Dropped".to_owned();
        assert!(!reason.saves());
        assert_eq!(Some(table.end(reason)), ended("a", reason, focus));
        assert_eq!((table.value("a"), table.commits.len()), ("Alpha", 0));
    }
    for reason in [
        ENTER,
        EndReason::Tab(Direction::Forward),
        EndReason::FocusOut,
        EndReason::Programmatic,
    ] {
        assert!(reason.saves(), "{reason:?}");
    }
}

#[test]
fn enter_f2_and_a_character_start_and_every_other_key_stays_the_apps() {
    let edit = || Some(Start::new(StartReason::EditKey));
    let typed = |text: &str| {
        Some(Start {
            reason: StartReason::Typed,
            text: Some(text.to_owned()),
        })
    };
    for (pressed, expected) in [
        (press(KeyName::Enter), edit()),
        (press(KeyName::F2), edit()),
        (with(KeyName::Enter, SHIFT), edit()),
        (press(KeyName::Text("x")), typed("x")),
        (with(KeyName::Text("X"), SHIFT), typed("X")),
        (press(KeyName::Text("é")), typed("é")),
        (press(KeyName::Text("🙂")), typed("🙂")),
        (press(KeyName::Space), None),
        (press(KeyName::Escape), None),
        (press(KeyName::Tab), None),
        (press(KeyName::Down), None),
        (press(KeyName::Delete), None),
        (press(KeyName::F1), None),
        (with(KeyName::Shortcut('x'), PRIMARY), None),
    ] {
        assert_eq!(on_shown_key(&pressed), expected, "{pressed:?}");
    }
    for mods in [PRIMARY, ALT, SECONDARY] {
        for key in [KeyName::Enter, KeyName::F2, KeyName::Text("x")] {
            let pressed = with(key, mods);
            assert_eq!(on_shown_key(&pressed), None, "{pressed:?}");
        }
    }
}

#[test]
fn shift_enter_is_a_new_line_in_a_multiline_input_only() {
    let shifted = with(KeyName::Enter, SHIFT);
    assert_eq!(on_input_key(&shifted, true), InputKey::Pass);
    assert_eq!(
        on_input_key(&shifted, false),
        InputKey::End(EndReason::Enter(Direction::Backward))
    );
    assert_eq!(
        on_input_key(&press(KeyName::Enter), true),
        InputKey::End(ENTER)
    );
}

#[test]
fn the_input_keeps_its_own_keys() {
    for pressed in [
        press(KeyName::Text("x")),
        press(KeyName::Space),
        press(KeyName::Left),
        press(KeyName::Home),
        press(KeyName::Backspace),
        press(KeyName::F2),
        with(KeyName::Shortcut('a'), PRIMARY),
        with(KeyName::Tab, SECONDARY),
    ] {
        assert_eq!(on_input_key(&pressed, false), InputKey::Pass, "{pressed:?}");
    }
}

#[test]
fn a_held_enter_neither_saves_nor_starts_again() {
    assert_eq!(
        on_input_key(&held(KeyName::Enter), false),
        InputKey::Consume
    );
    for key in [KeyName::Enter, KeyName::F2] {
        assert_eq!(on_shown_key(&held(key)), None, "{key:?}");
    }
    // A held character goes on typing.
    let x = KeyName::Text("x");
    assert_eq!(on_shown_key(&held(x)), on_shown_key(&press(x)));
    assert_eq!(on_input_key(&held(x), false), InputKey::Pass);
}

#[test]
fn one_value_is_edited_at_a_time() {
    let mut table = Table::new();
    assert!(table.press_cell("a", &press(KeyName::Text("x"))));
    assert!(!table.press_cell("a", &press(KeyName::Text("y"))));
    assert!(!table.press_cell("b", &press(KeyName::Text("y"))));
    assert_eq!(table.edit.editing(), Some(&"a"));
    assert_eq!(table.edit.opening().unwrap().text, "x");

    let _ = table.end(EndReason::Replaced);
    assert!(table.press_cell("b", &press(KeyName::Text("y"))));
    assert_eq!(table.edit.editing(), Some(&"b"));
}

#[test]
fn nothing_starts_or_ends_while_a_save_waits_for_its_answer() {
    let mut edit = InlineEdit::new();
    assert!(edit.start("a", "Alpha", Start::new(StartReason::DoubleClick), None));
    let save = edit.end("New", ENTER);
    assert_eq!(
        save,
        Outcome::Save {
            key: "a",
            text: "New".to_owned(),
            reason: ENTER,
        },
    );

    // As when the app's own save takes focus from the input, or starts another value.
    assert_eq!(edit.end("New", EndReason::FocusOut), Outcome::Nothing);
    assert_eq!(edit.end("New", EndReason::Escape), Outcome::Nothing);
    assert!(!edit.start("b", "Beta", Start::new(StartReason::EditKey), None));
    assert_eq!(edit.editing(), Some(&"a"));

    assert_eq!(
        Some(edit.answer(true)),
        ended("a", ENTER, None),
        "the first reason stands, with no origin to go back to",
    );
    assert_eq!(edit.answer(true), Outcome::Nothing);
    assert_eq!(edit.end("New", ENTER), Outcome::Nothing);
    assert_eq!(edit.editing(), None);
}

#[test]
fn the_app_starts_with_its_own_text_and_reason() {
    let mut edit = InlineEdit::new();
    let start = Start {
        reason: StartReason::Programmatic,
        text: Some("Copy of Alpha".to_owned()),
    };
    assert!(edit.start(7_u32, "Alpha", start, Some("rename".to_owned())));
    let Opening {
        text, select_all, ..
    } = edit.opening().unwrap();
    assert_eq!((text, select_all), ("Copy of Alpha", false));
    assert_eq!(
        edit.end("Copy of Alpha", EndReason::Cancelled),
        Outcome::Ended {
            key: 7,
            reason: EndReason::Cancelled,
            focus: Some("rename".to_owned()),
        },
    );
}
