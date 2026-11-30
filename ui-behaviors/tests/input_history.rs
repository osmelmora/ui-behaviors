use std::collections::HashMap;

use ui_behaviors::input_history::{Field, InputHistory, Lines};
use ui_behaviors::{KeyName, KeyPress, Mods};

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    KeyPress {
        key,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    }
}

fn single(text: &str) -> Field<'_> {
    Field {
        text,
        lines: Lines::Single,
        composing: false,
    }
}

struct Composer {
    history: InputHistory,
    text: String,
}

impl Composer {
    fn with(text: &str) -> Self {
        Composer {
            history: InputHistory::new(),
            text: text.to_owned(),
        }
    }

    fn press<S: AsRef<str>>(&mut self, entries: &[S], key: KeyName<'_>) -> bool {
        let recalled = self
            .history
            .on_key(entries, single(&self.text), &press(key));
        let handled = recalled.is_some();
        if let Some(text) = recalled {
            self.text = text;
        }
        handled
    }
}

#[test]
fn up_steps_back_down_steps_forward_and_down_past_the_newest_brings_back_the_draft() {
    let entries = ["one", "two"];
    let mut field = Composer::with("dra");
    assert!(field.press(&entries, KeyName::Up));
    assert_eq!(field.text, "two");
    assert!(field.press(&entries, KeyName::Up));
    assert_eq!(field.text, "one");
    assert!(
        !field.press(&entries, KeyName::Up),
        "Up at the oldest passes"
    );
    assert_eq!(field.text, "one");
    assert!(field.press(&entries, KeyName::Down));
    assert_eq!(field.text, "two");
    assert!(field.press(&entries, KeyName::Down));
    assert_eq!(field.text, "dra");
    assert!(
        !field.press(&entries, KeyName::Down),
        "Down at the draft passes"
    );
    assert_eq!(field.text, "dra");
}

#[test]
fn keeps_edits_to_a_recalled_entry_while_stepping() {
    let entries = ["one", "two"];
    let mut field = Composer::with("");
    field.press(&entries, KeyName::Up);
    field.text = "two!".to_owned();
    field.press(&entries, KeyName::Up);
    assert_eq!(field.text, "one");
    field.press(&entries, KeyName::Down);
    assert_eq!(field.text, "two!");
}

#[test]
fn the_draft_is_the_text_at_the_last_step_up_from_it() {
    let entries = ["one"];
    let mut field = Composer::with("a");
    field.press(&entries, KeyName::Up);
    field.press(&entries, KeyName::Down);
    assert_eq!(field.text, "a");
    field.text = "ab".to_owned();
    field.press(&entries, KeyName::Up);
    field.press(&entries, KeyName::Down);
    assert_eq!(field.text, "ab");
}

#[test]
fn starts_over_from_the_newest_when_a_send_adds_an_entry() {
    let mut field = Composer::with("");
    field.press(&["one"], KeyName::Up);
    field.text = "two".to_owned();
    let sent = std::mem::take(&mut field.text);
    let entries = ["one", sent.as_str()];
    assert!(field.press(&entries, KeyName::Up));
    assert_eq!(field.text, "two");
    assert!(field.press(&entries, KeyName::Down));
    assert_eq!(field.text, "");
}

#[test]
fn a_change_of_entries_forgets_every_edit_and_takes_the_field_as_the_draft() {
    let mut field = Composer::with("draft");
    field.press(&["one", "two"], KeyName::Up);
    field.text = "TWO".to_owned();
    field.press(&["one", "two"], KeyName::Up);
    assert_eq!(field.text, "one");

    let grown = ["one", "two", "three"];
    assert!(field.press(&grown, KeyName::Up));
    assert_eq!(field.text, "three", "the change started again at the draft");
    field.press(&grown, KeyName::Up);
    assert_eq!(field.text, "two", "the edit to two is gone");
    field.press(&grown, KeyName::Down);
    field.press(&grown, KeyName::Down);
    assert_eq!(
        field.text, "one",
        "the field's text at the change is the draft"
    );
}

#[test]
fn a_list_rebuilt_with_the_same_texts_keeps_the_entry_shown() {
    let messages = || vec!["one".to_owned(), "two".to_owned(), "three".to_owned()];
    let mut field = Composer::with("");
    field.press(&messages(), KeyName::Up);
    field.press(&messages(), KeyName::Up);
    field.press(&messages(), KeyName::Up);
    assert_eq!(field.text, "one");
}

#[test]
fn a_new_entry_while_stepping_starts_over_from_the_newest() {
    let mut messages = vec!["one", "two", "three"];
    let mut field = Composer::with("");
    field.press(&messages, KeyName::Up);
    field.press(&messages, KeyName::Up);
    messages.push("four");
    field.press(&messages, KeyName::Up);
    assert_eq!(field.text, "four");
}

#[test]
fn reset_starts_again_at_the_draft_and_forgets_edits() {
    let entries = ["one", "two"];
    let mut field = Composer::with("dra");
    field.press(&entries, KeyName::Up);
    field.text = "TWO".to_owned();
    field.history.reset();
    assert!(
        !field.press(&entries, KeyName::Down),
        "the draft has no newer entry"
    );
    assert!(field.press(&entries, KeyName::Up));
    assert_eq!(field.text, "two");
    assert!(field.press(&entries, KeyName::Down));
    assert_eq!(field.text, "TWO");
}

#[test]
fn does_nothing_without_entries() {
    let none: [&str; 0] = [];
    let mut field = Composer::with("dra");
    assert!(!field.press(&none, KeyName::Up));
    assert!(!field.press(&none, KeyName::Down));
    assert_eq!(field.text, "dra");
}

#[test]
fn passes_up_and_down_with_a_modifier_held_or_while_composing() {
    let entries = ["one"];
    let mut history = InputHistory::new();
    let held = [
        Mods {
            shift: true,
            ..Mods::NONE
        },
        Mods {
            primary: true,
            ..Mods::NONE
        },
        Mods {
            alt: true,
            ..Mods::NONE
        },
        Mods {
            secondary: true,
            ..Mods::NONE
        },
    ];
    for mods in held {
        let key = KeyPress {
            mods,
            ..press(KeyName::Up)
        };
        assert_eq!(
            history.on_key(&entries, single("dra"), &key),
            None,
            "{mods:?}"
        );
    }
    let composing = Field {
        composing: true,
        ..single("dra")
    };
    assert_eq!(
        history.on_key(&entries, composing, &press(KeyName::Up)),
        None
    );
    assert_eq!(
        history
            .on_key(&entries, single("dra"), &press(KeyName::Up))
            .as_deref(),
        Some("one"),
        "the passed keys moved nothing"
    );
}

#[test]
fn passes_every_key_besides_up_and_down() {
    let entries = ["one"];
    let mut history = InputHistory::new();
    for key in [
        KeyName::Left,
        KeyName::Right,
        KeyName::Home,
        KeyName::End,
        KeyName::PageUp,
        KeyName::PageDown,
        KeyName::Enter,
        KeyName::Escape,
        KeyName::Tab,
        KeyName::Text("k"),
    ] {
        assert_eq!(
            history.on_key(&entries, single(""), &press(key)),
            None,
            "{key:?}"
        );
    }
}

const ONE_TWO: [&str; 2] = ["one", "two"];

fn showing_two_of_one_two() -> InputHistory {
    let mut history = InputHistory::new();
    history
        .on_key(&ONE_TWO, single(""), &press(KeyName::Up))
        .expect("Up from the draft brings back two");
    history
}

fn reaches_history(text: &str, caret: usize, key: KeyName<'_>) -> bool {
    let mut history = showing_two_of_one_two();
    let field = Field {
        text,
        lines: Lines::Multi { caret: Some(caret) },
        composing: false,
    };
    history.on_key(&ONE_TWO, field, &press(key)).is_some()
}

#[test]
fn a_multi_line_field_reaches_the_history_from_its_first_line_up_and_its_last_line_down() {
    let text = "first\nsecond";
    for (caret, up, down) in [(0, true, false), (2, true, false), (5, true, false)] {
        assert_eq!(
            reaches_history(text, caret, KeyName::Up),
            up,
            "Up at {caret}"
        );
        assert_eq!(
            reaches_history(text, caret, KeyName::Down),
            down,
            "Down at {caret}"
        );
    }
    for (caret, up, down) in [(6, false, true), (9, false, true), (12, false, true)] {
        assert_eq!(
            reaches_history(text, caret, KeyName::Up),
            up,
            "Up at {caret}"
        );
        assert_eq!(
            reaches_history(text, caret, KeyName::Down),
            down,
            "Down at {caret}"
        );
    }
}

#[test]
fn a_recalled_entry_returns_to_a_multi_line_draft_from_the_end_where_the_caret_lands() {
    let entries = ["one"];
    let draft = "first\nsecond";
    let mut history = InputHistory::new();
    let first_line = Field {
        text: draft,
        lines: Lines::Multi { caret: Some(2) },
        composing: false,
    };
    assert_eq!(
        history
            .on_key(&entries, first_line, &press(KeyName::Up))
            .as_deref(),
        Some("one")
    );
    let caret_at_end = Field {
        text: "one",
        lines: Lines::Multi { caret: Some(3) },
        composing: false,
    };
    assert_eq!(
        history
            .on_key(&entries, caret_at_end, &press(KeyName::Down))
            .as_deref(),
        Some(draft)
    );
}

#[test]
fn a_multi_line_field_with_text_selected_keeps_up_and_down() {
    let entries = ["one"];
    let mut history = InputHistory::new();
    let selected = Field {
        text: "draft",
        lines: Lines::Multi { caret: None },
        composing: false,
    };
    assert_eq!(
        history.on_key(&entries, selected, &press(KeyName::Up)),
        None
    );
}

#[test]
fn a_caret_inside_a_character_or_past_the_end_reads_as_the_boundary_before_it() {
    let text = "é\nü";
    assert_eq!(
        text.len(),
        5,
        "é is bytes 0..2, the newline byte 2, ü bytes 3..5"
    );
    for (caret, as_caret) in [(1, 0), (4, 3), (99, 5)] {
        for key in [KeyName::Up, KeyName::Down] {
            assert_eq!(
                reaches_history(text, caret, key),
                reaches_history(text, as_caret, key),
                "{key:?} at byte {caret} reads as byte {as_caret}"
            );
        }
    }
    assert!(reaches_history(text, 1, KeyName::Up));
    assert!(!reaches_history(text, 1, KeyName::Down));
    assert!(!reaches_history(text, 4, KeyName::Up));
    assert!(reaches_history(text, 4, KeyName::Down));
    assert!(reaches_history(text, 99, KeyName::Down));
}

#[test]
fn a_wrapped_field_reaches_the_history_from_the_rows_the_host_reports() {
    let entries = ["one"];
    let rows = |text, first, last| Field {
        text,
        lines: Lines::Wrapped {
            caret_on_first_row: first,
            caret_on_last_row: last,
        },
        composing: false,
    };
    let mut history = InputHistory::new();
    let up = press(KeyName::Up);
    let down = press(KeyName::Down);
    assert_eq!(
        history.on_key(&entries, rows("long draft", false, true), &up),
        None
    );
    assert_eq!(
        history
            .on_key(&entries, rows("long draft", true, false), &up)
            .as_deref(),
        Some("one")
    );
    assert_eq!(
        history.on_key(&entries, rows("one", true, false), &down),
        None
    );
    assert_eq!(
        history
            .on_key(&entries, rows("one", false, true), &down)
            .as_deref(),
        Some("long draft")
    );
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

#[derive(Default)]
struct Vercel {
    seen: Vec<String>,
    at: usize,
    edits: HashMap<usize, String>,
    restarts_on_an_entry: usize,
}

impl Vercel {
    fn draft(&self) -> usize {
        self.seen.len()
    }

    fn reset(&mut self, entries: &[String]) {
        self.seen = entries.to_vec();
        self.at = self.draft();
        self.edits.clear();
    }

    fn step(&mut self, entries: &[String], field: &str, by: isize) -> Option<String> {
        if self.seen != entries {
            self.restarts_on_an_entry += usize::from(self.at != self.draft());
            self.reset(entries);
        }
        let next = self
            .at
            .checked_add_signed(by)
            .filter(|&next| next <= self.draft())?;
        self.edits.insert(self.at, field.to_owned());
        let value = match self.edits.get(&next) {
            Some(edit) => edit.clone(),
            None => self.seen[next].clone(),
        };
        self.at = next;
        Some(value)
    }
}

#[test]
fn random_sends_edits_and_steps_match_vercels_step_and_every_step_undoes() {
    const TEXTS: [&str; 6] = ["", "a", "b", "ab", "é", "a\nb"];
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    let (mut steps, mut restarts_on_an_entry) = (0, 0);
    for round in 0..2000 {
        let mut history = InputHistory::new();
        let mut model = Vercel::default();
        let mut entries: Vec<String> = Vec::new();
        let mut text = String::new();
        for op in 0..40 {
            let at = format!("round {round}, op {op}");
            match random.below(20) {
                0..=11 => {
                    let (key, by, back) = if random.below(2) == 0 {
                        (KeyName::Up, -1, KeyName::Down)
                    } else {
                        (KeyName::Down, 1, KeyName::Up)
                    };
                    let got = history.on_key(&entries, single(&text), &press(key));
                    assert_eq!(got, model.step(&entries, &text, by), "{at}: {key:?}");
                    if let Some(shown) = got {
                        steps += 1;
                        let mut undo = history.clone();
                        let returned = undo.on_key(&entries, single(&shown), &press(back));
                        assert_eq!(returned.as_ref(), Some(&text), "{at}: {back:?} undoes");
                        text = shown;
                    }
                }
                12..=14 => text = random.pick(&TEXTS).to_owned(),
                15..=16 => entries.push(std::mem::take(&mut text)),
                17 => {
                    entries = entries
                        .iter()
                        .map(|entry| entry.as_str().to_owned())
                        .collect()
                }
                18 => {
                    if !entries.is_empty() {
                        entries.remove(0);
                    }
                }
                _ => {
                    history.reset();
                    model.reset(&entries);
                }
            }
        }
        restarts_on_an_entry += model.restarts_on_an_entry;
    }
    assert!(steps > 10_000, "the rounds stepped {steps} times");
    assert!(
        restarts_on_an_entry > 1_000,
        "changed entries restarted from a shown entry {restarts_on_an_entry} times"
    );
}

#[test]
fn random_carets_in_multi_line_text_match_the_lines_split_at_the_character_boundary() {
    const CHARS: [&str; 5] = ["a", "é", "\n", "ü", "𝄞"];
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    for round in 0..3000 {
        let text: String = (0..random.below(8)).map(|_| random.pick(&CHARS)).collect();
        let caret = random.below(text.len() + 3);
        let boundary = (0..=caret.min(text.len()))
            .rev()
            .find(|&i| text.is_char_boundary(i))
            .unwrap();
        let (before, after) = text.split_at(boundary);
        assert_eq!(
            reaches_history(&text, caret, KeyName::Up),
            !before.contains('\n'),
            "round {round}: Up in {text:?} at byte {caret}"
        );
        assert_eq!(
            reaches_history(&text, caret, KeyName::Down),
            !after.contains('\n'),
            "round {round}: Down in {text:?} at byte {caret}"
        );
    }
}
