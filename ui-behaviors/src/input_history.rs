//! Input history: Up and Down in a text field bring back earlier entries, as in a terminal or a
//! chat box. Up brings back the entry before the one shown, and Down the entry after it. Down
//! past the newest entry brings back the draft, the text the field held when the user last
//! stepped up from it.
//!
//! The app owns the entries, oldest first, and passes them with every key. The history keeps a
//! copy of their texts to notice a change. While the entries stay the same, the history keeps
//! the user's edits to each entry it brought back, so an entry the user edited, left and came
//! back to shows the edited text. When the entries differ from the ones at the last step, as
//! after a send, the history forgets every edit and starts again at the draft, so Up brings
//! back the newest entry. The app decides about repeated entries and a length limit, as in
//! vercel. The history drops nothing.
//!
//! The host routes keys. It sends a key to a popup open on the field, such as a list of
//! suggestions, before the history. It sends no key from a read-only field, or from a field
//! where Up and Down step a number.
//!
//! Four choices differ from vercel. Entries are text, where vercel takes any value, such as a
//! list of tokens. Entries compare by value. vercel compares them with `Object.is`, so strings
//! by value and objects by identity, and takes `getEntryKey` to keep the entry shown when the
//! app rebuilds a list of objects from the same messages. Here a rebuilt list with the same
//! texts keeps the entry shown with no key, and a
//! new entry that arrives while the user steps through starts over, as in vercel without
//! `getEntryKey`. The host writes every text [`InputHistory::on_key`] returns, where vercel
//! lets the app cancel the write and then leaves the key to the browser. And vercel measures a
//! textarea's wrapped rows itself, where a host here reports the caret's row with
//! [`Lines::Wrapped`].
//!
//! # Example
//!
//! ```
//! use ui_behaviors::input_history::{Field, InputHistory, Lines};
//! use ui_behaviors::{KeyName, KeyPress, Mods};
//!
//! let sent = ["ls", "cd src"];
//! let mut history = InputHistory::new();
//! let key = |key| KeyPress { key, mods: Mods::NONE, repeat: false, now: 0.0 };
//! let field = |text| Field { text, lines: Lines::Single, composing: false };
//!
//! let shown = history.on_key(&sent, field("git"), &key(KeyName::Up));
//! assert_eq!(shown.as_deref(), Some("cd src"));
//! let shown = history.on_key(&sent, field("cd src"), &key(KeyName::Down));
//! assert_eq!(shown.as_deref(), Some("git"));
//! ```

use std::mem;

use crate::{Direction, KeyName, KeyPress, Mods};

/// The text field a key arrived in, as the host reads it then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    /// The text the field holds.
    pub text: &'a str,
    /// Where the caret can move with Up and Down before the history takes them.
    pub lines: Lines,
    /// An input method is composing in the field. Every key is then the input method's.
    pub composing: bool,
}

/// How a field lays out its lines, and so when Up and Down reach the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// One line, as in a text input. Up and Down reach the history from anywhere in it, with
    /// text selected too.
    Single,
    /// Several lines, broken only at `\n`, with no line wrapped. Up reaches the history from
    /// the first line, and Down from the last.
    Multi {
        /// Byte offset of a collapsed caret in the field's text, or `None` when text is
        /// selected. With text selected, Up and Down are the field's. An offset inside a
        /// character gives the same answer as the character's start, and an offset past the
        /// end counts as the end.
        caret: Option<usize>,
    },
    /// Several lines that the host wraps into rows. Up reaches the history from the first row,
    /// and Down from the last. With text selected, the host passes `false` for both.
    Wrapped {
        /// A collapsed caret is on the field's first row.
        caret_on_first_row: bool,
        /// A collapsed caret is on the field's last row.
        caret_on_last_row: bool,
    },
}

impl Lines {
    fn reaches_history(self, text: &str, toward: Direction) -> bool {
        match self {
            Lines::Single => true,
            Lines::Multi { caret: None } => false,
            Lines::Multi { caret: Some(caret) } => {
                let (before, after) = text.as_bytes().split_at(caret.min(text.len()));
                let passed = match toward {
                    Direction::Backward => before,
                    Direction::Forward => after,
                };
                !passed.contains(&b'\n')
            }
            Lines::Wrapped {
                caret_on_first_row,
                caret_on_last_row,
            } => match toward {
                Direction::Backward => caret_on_first_row,
                Direction::Forward => caret_on_last_row,
            },
        }
    }
}

/// A text field's history state: the entries' texts at the last step, the user's edits to
/// them, and whether the field shows an entry or the draft.
#[derive(Clone, Debug, Default)]
pub struct InputHistory {
    entries: Vec<Kept>,
    shown: Shown,
}

#[derive(Clone, Debug)]
struct Kept {
    text: String,
    edit: Option<String>,
}

#[derive(Clone, Debug, Default)]
enum Shown {
    #[default]
    Draft,
    Entry {
        index: usize,
        draft: String,
    },
}

impl InputHistory {
    /// A history that shows the draft and has seen no entries.
    pub const fn new() -> Self {
        InputHistory {
            entries: Vec::new(),
            shown: Shown::Draft,
        }
    }

    /// A key pressed in `field`, with the app's `entries` as they are now, oldest first.
    /// Returns the text to put in the field, with the caret at its end, and the host then
    /// consumes the key. `None` leaves the field as it is, and the host passes the key on.
    ///
    /// - Up brings back the entry before the one shown, and Down the entry after it. Up from
    ///   the draft brings back the newest entry, and Down from the newest entry brings back
    ///   the draft.
    /// - Up at the oldest entry, and Down at the draft, return `None`.
    /// - Up and Down return `None` with any modifier held, while an input method composes, or
    ///   when the caret has a line to move to in that direction ([`Lines`]). So does every
    ///   other key.
    /// - Before a step, the history compares `entries` with the entries at its last step.
    ///   When they differ, it starts again at the draft, with no edits, and then steps.
    /// - A step keeps the field's text for the entry or draft it leaves. Coming back to that
    ///   entry or draft shows the kept text.
    pub fn on_key<S: AsRef<str>>(
        &mut self,
        entries: &[S],
        field: Field<'_>,
        press: &KeyPress<'_>,
    ) -> Option<String> {
        let toward = match press.key {
            KeyName::Up => Direction::Backward,
            KeyName::Down => Direction::Forward,
            _ => return None,
        };
        if press.mods != Mods::NONE
            || field.composing
            || !field.lines.reaches_history(field.text, toward)
        {
            return None;
        }
        if !self.saw(entries) {
            self.entries = entries
                .iter()
                .map(|entry| Kept {
                    text: entry.as_ref().to_owned(),
                    edit: None,
                })
                .collect();
            self.shown = Shown::Draft;
        }
        let at = match self.shown {
            Shown::Draft => self.entries.len(),
            Shown::Entry { index, .. } => index,
        };
        let next = match toward {
            Direction::Backward => at.checked_sub(1)?,
            Direction::Forward => Some(at + 1).filter(|&next| next <= self.entries.len())?,
        };
        let left = field.text.to_owned();
        let draft = match mem::take(&mut self.shown) {
            Shown::Draft => left,
            Shown::Entry { index, draft } => {
                self.entries[index].edit = Some(left);
                draft
            }
        };
        let Some(entry) = self.entries.get(next) else {
            return Some(draft);
        };
        let text = entry.edit.as_ref().unwrap_or(&entry.text).clone();
        self.shown = Shown::Entry { index: next, draft };
        Some(text)
    }

    /// Starts again at the draft, and forgets every edit to an entry. The next step reads the
    /// entries afresh.
    pub fn reset(&mut self) {
        *self = InputHistory::new();
    }

    fn saw<S: AsRef<str>>(&self, entries: &[S]) -> bool {
        self.entries.len() == entries.len()
            && self
                .entries
                .iter()
                .zip(entries)
                .all(|(kept, entry)| kept.text == entry.as_ref())
    }
}
