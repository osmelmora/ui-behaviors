use std::iter;
use std::time::Duration;

use ui_behaviors::UndoStack;

type Stack = UndoStack<&'static str>;

const TYPING: &str = "typing";

fn text(state: Option<&String>) -> Option<&str> {
    state.map(String::as_str)
}

#[test]
fn a_new_stack_has_nothing_to_undo_or_redo() {
    let mut stack = Stack::new("start");
    assert_eq!(stack.current(), &"start");
    assert!(!stack.can_undo() && !stack.can_redo());
    assert_eq!(stack.undo(), None);
    assert_eq!(stack.redo(), None);
    assert_eq!(stack.current(), &"start");
}

#[test]
fn undo_and_redo_step_through_every_recorded_edit() {
    let mut pixels: UndoStack<Vec<&str>> = UndoStack::new(vec![]);
    pixels.record(vec!["1:1"]);
    pixels.record(vec!["1:1", "2:2"]);
    assert_eq!(pixels.undo(), Some(&vec!["1:1"]));
    assert_eq!(pixels.redo(), Some(&vec!["1:1", "2:2"]));
    assert!(!pixels.can_redo());
    assert_eq!(pixels.redo(), None);
    assert_eq!(pixels.undo(), Some(&vec!["1:1"]));
    assert_eq!(pixels.undo(), Some(&vec![]));
    assert!(!pixels.can_undo());
    assert_eq!(pixels.undo(), None);
    assert_eq!(pixels.redo(), Some(&vec!["1:1"]));
    assert_eq!(pixels.current(), &vec!["1:1"]);
}

#[test]
fn a_new_edit_drops_the_redo_branch() {
    for grouped in [false, true] {
        let mut stack = Stack::new("");
        stack.record("a");
        stack.record("b");
        assert_eq!(stack.undo(), Some(&"a"));
        assert!(stack.can_redo());
        match grouped {
            true => stack.record_grouped("c", TYPING, 0.0),
            false => stack.record("c"),
        }
        assert!(!stack.can_redo(), "grouped: {grouped}");
        assert_eq!(stack.redo(), None, "grouped: {grouped}");
        assert_eq!(stack.undo(), Some(&"a"), "grouped: {grouped}");
        assert_eq!(stack.undo(), Some(&""), "grouped: {grouped}");
    }
}

#[test]
fn the_stack_keeps_100_undo_steps_by_default() {
    let mut stack = UndoStack::<u32>::new(0);
    for state in 1..=101 {
        stack.record(state);
    }
    for expected in (1..=100).rev() {
        assert_eq!(stack.undo(), Some(&expected));
    }
    assert_eq!(stack.undo(), None, "the 101st edit dropped the first entry");
}

#[test]
fn an_edit_past_the_limit_drops_the_oldest_entry() {
    let mut stack = Stack::new("first").with_limit(2);
    for state in ["a", "b", "c"] {
        stack.record(state);
    }
    assert_eq!(stack.undo(), Some(&"b"));
    assert_eq!(stack.undo(), Some(&"a"));
    assert_eq!(stack.undo(), None);
}

#[test]
fn with_a_limit_of_0_the_stack_keeps_only_the_current_entry() {
    let mut stack = Stack::new("first").with_limit(0);
    stack.record("a");
    stack.record_grouped("b", TYPING, 0.0);
    stack.record_grouped("c", TYPING, 5.0);
    assert_eq!(stack.current(), &"c");
    assert!(!stack.can_undo());
    assert_eq!(stack.undo(), None);
}

#[test]
fn grouped_edits_less_than_the_delay_apart_share_one_entry() {
    let mut stack = Stack::new("");
    stack.record_grouped("t", TYPING, 0.0);
    stack.record_grouped("te", TYPING, 0.25);
    stack.record_grouped("teh", TYPING, 0.5);
    stack.record_grouped("teh ", TYPING, 0.75);
    assert_eq!(
        stack.current(),
        &"teh ",
        "the run spans 0.75 s, but each gap is under the 0.5 s delay"
    );
    assert_eq!(stack.undo(), Some(&""));
    assert!(!stack.can_undo());
    assert_eq!(stack.redo(), Some(&"teh "));
}

#[test]
fn the_default_delay_is_half_a_second() {
    let mut stack = Stack::new("");
    stack.record_grouped("a", TYPING, 0.0);
    stack.record_grouped("ab", TYPING, 0.375);
    stack.record_grouped("abc", TYPING, 0.875);
    assert_eq!(stack.undo(), Some(&"ab"), "a gap of 0.5 s starts an entry");
    assert_eq!(stack.undo(), Some(&""), "a gap of 0.375 s joins the run");
}

#[test]
fn a_gap_of_the_whole_delay_starts_an_entry() {
    let mut stack = Stack::new("").with_group_delay(Duration::from_millis(250));
    stack.record_grouped("a", TYPING, 1.0);
    stack.record_grouped("ab", TYPING, 1.125);
    stack.record_grouped("abc", TYPING, 1.375);
    assert_eq!(stack.undo(), Some(&"ab"));
    assert_eq!(stack.undo(), Some(&""));
}

#[derive(Debug, PartialEq)]
enum Edit {
    Insert,
    Delete,
}

#[test]
fn an_edit_of_another_group_starts_an_entry() {
    let mut stack: UndoStack<&str, Edit> = UndoStack::new("abc");
    stack.record_grouped("abcd", Edit::Insert, 0.0);
    stack.record_grouped("abc", Edit::Delete, 0.1);
    stack.record_grouped("ab", Edit::Delete, 0.2);
    stack.record_grouped("abx", Edit::Insert, 0.3);
    assert_eq!(stack.undo(), Some(&"ab"));
    assert_eq!(stack.undo(), Some(&"abcd"));
    assert_eq!(stack.undo(), Some(&"abc"));
    assert_eq!(stack.undo(), None);
}

#[test]
fn an_ungrouped_edit_is_an_entry_of_its_own_and_ends_the_run() {
    let mut stack = Stack::new("");
    stack.record_grouped("a", TYPING, 0.0);
    stack.record("a!");
    stack.record_grouped("a!b", TYPING, 0.1);
    assert_eq!(stack.undo(), Some(&"a!"));
    assert_eq!(stack.undo(), Some(&"a"));
    assert_eq!(stack.undo(), Some(&""));
}

#[test]
fn seal_ends_the_run() {
    let mut stack = Stack::new("");
    stack.record_grouped("a", TYPING, 0.0);
    stack.seal();
    stack.record_grouped("ab", TYPING, 0.1);
    assert_eq!(stack.undo(), Some(&"a"));
    assert_eq!(stack.undo(), Some(&""));
}

#[test]
fn an_undo_ends_the_run() {
    let mut stack = Stack::new("");
    stack.record_grouped("a", TYPING, 0.0);
    assert_eq!(stack.undo(), Some(&""));
    stack.record_grouped("b", TYPING, 0.1);
    assert_eq!(
        stack.undo(),
        Some(&""),
        "b is an entry after the first one, not a replacement for it"
    );
}

#[test]
fn a_redo_ends_the_run_even_with_nothing_to_redo() {
    let mut stack = Stack::new("");
    stack.record_grouped("a", TYPING, 0.0);
    assert_eq!(stack.redo(), None);
    stack.record_grouped("ab", TYPING, 0.1);
    assert_eq!(stack.undo(), Some(&"a"));
}

#[test]
fn a_reset_starts_over_from_one_entry_and_ends_the_run() {
    let mut stack = Stack::new("");
    stack.record("a");
    stack.record("b");
    assert_eq!(stack.undo(), Some(&"a"));
    assert!(stack.can_undo() && stack.can_redo());
    stack.reset("fresh");
    assert_eq!(stack.current(), &"fresh");
    assert!(!stack.can_undo() && !stack.can_redo());

    stack.record_grouped("fresh a", TYPING, 0.0);
    stack.reset("again");
    stack.record_grouped("again b", TYPING, 0.1);
    assert_eq!(stack.undo(), Some(&"again"));
}

#[test]
fn rewrite_changes_every_entry_and_adds_none() {
    let mut stack = UndoStack::<String>::new("teh".into());
    stack.record("teh cat".into());
    stack.record("teh cat sat".into());
    assert_eq!(text(stack.undo()), Some("teh cat"));
    stack.rewrite(|text| *text = text.replace("teh", "the"));
    assert_eq!(stack.current(), "the cat");
    assert_eq!(text(stack.undo()), Some("the"));
    assert_eq!(stack.undo(), None);
    assert_eq!(text(stack.redo()), Some("the cat"));
    assert_eq!(text(stack.redo()), Some("the cat sat"));
    assert_eq!(stack.redo(), None);
}

#[test]
fn rewrite_visits_entries_oldest_first() {
    let mut stack = UndoStack::<Vec<u32>>::new(vec![]);
    for state in 1..=4 {
        stack.record(vec![state]);
    }
    stack.undo();
    stack.undo();
    let mut order = 0;
    stack.rewrite(|entry| {
        order += 1;
        entry.push(order);
    });
    assert_eq!(stack.current(), &vec![2, 3]);
    assert_eq!(stack.redo(), Some(&vec![3, 4]));
    assert_eq!(stack.redo(), Some(&vec![4, 5]));
    stack.undo();
    stack.undo();
    assert_eq!(stack.undo(), Some(&vec![1, 2]));
    assert_eq!(stack.undo(), Some(&vec![1]));
}

#[test]
fn a_lower_limit_drops_older_entries_at_once() {
    let mut stack = Stack::new("first");
    stack.record("a");
    stack.record_grouped("b", TYPING, 0.0);
    let mut stack = stack.with_limit(0);
    assert!(!stack.can_undo());
    stack.record_grouped("bc", TYPING, 0.1);
    assert_eq!(stack.current(), &"bc");
    assert_eq!(stack.undo(), None);
}

#[test]
fn rewrite_leaves_the_run_open() {
    let mut stack = UndoStack::<String>::new(String::new());
    stack.record_grouped("teh".into(), TYPING, 0.0);
    stack.rewrite(|text| *text = text.replace("teh", "the"));
    assert_eq!(stack.current(), "the");
    stack.record_grouped("the cat".into(), TYPING, 0.1);
    assert_eq!(text(stack.undo()), Some(""));
}

#[test]
fn notes_typing_undoes_by_runs_and_a_fix_reaches_every_step() {
    let mut notes = UndoStack::new(String::new())
        .with_limit(10)
        .with_group_delay(Duration::from_millis(800));
    let mut typed = String::new();
    let mut type_at = |notes: &mut UndoStack<String>, keys: &str, start: f64| {
        for (i, key) in keys.chars().enumerate() {
            typed.push(key);
            notes.record_grouped(typed.clone(), TYPING, start + i as f64 * 0.1);
        }
    };
    type_at(&mut notes, "teh cat", 0.0);
    type_at(&mut notes, " sat", 1.6);
    assert_eq!(text(notes.undo()), Some("teh cat"));
    assert_eq!(text(notes.redo()), Some("teh cat sat"));
    notes.rewrite(|text| *text = text.replace("teh", "the"));
    assert_eq!(notes.current(), "the cat sat");
    assert_eq!(text(notes.undo()), Some("the cat"));
    assert_eq!(text(notes.undo()), Some(""), "\"teh cat\" was one step");
    notes.reset(String::new());
    assert!(!notes.can_undo() && !notes.can_redo());
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next() % from.len() as u64) as usize]
    }
}

struct VercelStack {
    entries: Vec<u32>,
    index: usize,
    open: Option<(u8, f64)>,
    limit: usize,
    delay: f64,
}

impl VercelStack {
    fn record(&mut self, state: u32, group: Option<u8>, time: f64) {
        self.entries.truncate(self.index + 1);
        let joins = matches!(
            (group, self.open),
            (Some(group), Some((open, at))) if group == open && time - at < self.delay
        );
        if joins {
            self.entries[self.index] = state;
        } else {
            self.entries.push(state);
            if self.entries.len() > self.limit + 1 {
                self.entries.remove(0);
            }
            self.index = self.entries.len() - 1;
        }
        self.open = group.map(|group| (group, time));
    }

    fn undo(&mut self) -> Option<u32> {
        self.open = None;
        if self.index == 0 {
            return None;
        }
        self.index -= 1;
        Some(self.entries[self.index])
    }

    fn redo(&mut self) -> Option<u32> {
        self.open = None;
        if self.index == self.entries.len() - 1 {
            return None;
        }
        self.index += 1;
        Some(self.entries[self.index])
    }

    fn reset(&mut self, state: u32) {
        self.entries = vec![state];
        self.index = 0;
        self.open = None;
    }
}

fn assert_same(stack: &UndoStack<u32, u8>, model: &VercelStack, context: &str) {
    assert_eq!(stack.current(), &model.entries[model.index], "{context}");
    assert_eq!(stack.can_undo(), model.index > 0, "{context}");
    assert_eq!(
        stack.can_redo(),
        model.index + 1 < model.entries.len(),
        "{context}"
    );
    let mut back = stack.clone();
    let older: Vec<u32> = iter::from_fn(|| back.undo().copied()).collect();
    let expected: Vec<u32> = model.entries[..model.index].iter().rev().copied().collect();
    assert_eq!(older, expected, "{context}: undo to the oldest entry");
    assert!(older.len() <= model.limit, "{context}: within the limit");
    let mut forward = stack.clone();
    let newer: Vec<u32> = iter::from_fn(|| forward.redo().copied()).collect();
    assert_eq!(
        newer,
        model.entries[model.index + 1..],
        "{context}: redo to the newest entry"
    );
}

#[test]
fn any_sequence_of_operations_matches_vercels_entry_list() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    for round in 0..2000 {
        let limit = random.pick(&[0, 1, 2, 3, 5, 100]);
        let delay_ms = random.pick(&[0, 250]);
        let mut stack = UndoStack::<u32, u8>::new(0)
            .with_limit(limit)
            .with_group_delay(Duration::from_millis(delay_ms));
        let mut model = VercelStack {
            entries: vec![0],
            index: 0,
            open: None,
            limit,
            delay: delay_ms as f64 / 1000.0,
        };
        let (mut state, mut now) = (0u32, 0.0f64);
        for step in 0..60 {
            state += 1;
            now += random.pick(&[-0.125, 0.0, 0.125, 0.25, 0.5]);
            let context = format!("round {round}, step {step}");
            match random.next() % 20 {
                0..=4 => {
                    stack.record(state);
                    model.record(state, None, now);
                    assert!(!stack.can_redo(), "{context}: an edit drops redo");
                }
                5..=11 => {
                    let group = random.pick(&[0u8, 1, 2]);
                    stack.record_grouped(state, group, now);
                    model.record(state, Some(group), now);
                    assert!(!stack.can_redo(), "{context}: an edit drops redo");
                }
                12..=14 => assert_eq!(stack.undo().copied(), model.undo(), "{context}"),
                15..=16 => assert_eq!(stack.redo().copied(), model.redo(), "{context}"),
                17 => {
                    stack.seal();
                    model.open = None;
                }
                18 => {
                    let mut order = 0;
                    stack.rewrite(|entry| {
                        order += 1;
                        *entry += 1000 * order;
                    });
                    for (order, entry) in (1..).zip(model.entries.iter_mut()) {
                        *entry += 1000 * order;
                    }
                }
                _ => {
                    stack.reset(state);
                    model.reset(state);
                }
            }
            assert_same(&stack, &model, &context);
        }
    }
}
