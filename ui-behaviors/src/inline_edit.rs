//! Inline editing: a value edited where it's shown, such as a cell in a table, a card's title
//! or a file's name in a list. Enter or F2 starts with the text, and typing a character starts
//! over with it, like a spreadsheet. Enter, Tab or leaving the input saves, and Escape puts the
//! text back.
//!
//! The host draws the values and, while [`InlineEdit::editing`] names one, a text input for
//! it. It asks [`on_shown_key`] what a key pressed on a shown value starts, and carries the
//! [`Start`] to [`InlineEdit::start`]. It then fills the input from [`InlineEdit::opening`] and
//! focuses it. It asks [`on_input_key`] about each key in the input that no input method is
//! composing with, and tells [`InlineEdit::end`] how editing ends. When the text has to be
//! saved, `end` answers [`Outcome::Save`]: the host asks the app, and reports the answer to
//! [`InlineEdit::answer`].
//!
//! # Example
//!
//! ```
//! use ui_behaviors::inline_edit::{EndReason, InputKey, Outcome, on_input_key, on_shown_key};
//! use ui_behaviors::{Direction, InlineEdit, KeyName, KeyPress, Mods};
//!
//! let press = |key| KeyPress { key, mods: Mods::NONE, repeat: false, now: 0.0 };
//! let mut title = "Budget".to_owned();
//! let mut edit = InlineEdit::new();
//!
//! // "P" on the shown title starts over with it.
//! let start = on_shown_key(&press(KeyName::Text("P"))).unwrap();
//! assert!(edit.start("title", &title, start, Some("title-text".to_owned())));
//! let opening = edit.opening().unwrap();
//! assert_eq!((opening.text, opening.select_all), ("P", false));
//!
//! // The user types on, and Enter saves.
//! let InputKey::End(reason) = on_input_key(&press(KeyName::Enter), false) else { panic!() };
//! let Outcome::Save { text, .. } = edit.end("Plan", reason) else { panic!() };
//! title = text;
//! let ended = edit.answer(true);
//! assert_eq!(
//!     ended,
//!     Outcome::Ended {
//!         key: "title",
//!         reason: EndReason::Enter(Direction::Forward),
//!         focus: Some("title-text".to_owned()),
//!     },
//! );
//! assert_eq!((title.as_str(), edit.editing()), ("Plan", None));
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Reasons. vercel has one `InlineEditReason` for starts and ends. Here [`StartReason`] and
//!   [`EndReason`] are two types, so an end can't say it came from a double click. Its `cancel`
//!   gives no reason, where an Escape here ends with [`EndReason::Escape`]. Enter and Tab say
//!   which way they go, so a grid can move on.
//! - Saving. vercel calls the app's `commit` from its `end`. Here `end` returns
//!   [`Outcome::Save`] and the host reports the answer. Until then the value is still being
//!   edited, and nothing else starts or ends.
//! - Unchanged text. vercel compares the text with the value as it is when editing ends. Here
//!   it is the value editing started with, so a value that changed meanwhile isn't overwritten
//!   by text the user left alone.
//! - One value at a time. vercel drops an open edit when a double click or code starts another,
//!   and ignores a key on another value meanwhile. Here [`InlineEdit::start`] refuses until the
//!   host ends the open one, with [`EndReason::FocusOut`] to save it or [`EndReason::Replaced`]
//!   to drop it.
//! - Held keys. A repeat of Enter doesn't save, and one of Enter or F2 doesn't start, so one
//!   press doesn't open and close the input, and asks an app that refuses only once. vercel
//!   takes each repeat as a press.
//! - Tab with Control, Alt or Command stays the app's in the input too. vercel's saves.
//! - A character is any printable text one key types. vercel takes one UTF-16 unit, so an emoji
//!   key does nothing there.

use crate::{Direction, KeyName, KeyPress, Mods};

/// Why a value started being edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StartReason {
    /// Enter or F2 on the shown value, or an assistive technology's action that stands for them.
    EditKey,
    /// A character typed on the shown value.
    Typed,
    /// A double click on the shown value.
    DoubleClick,
    /// The app's own code, such as a Rename button.
    Programmatic,
}

/// Why a value stopped being edited. [`EndReason::saves`] tells the ones that save from the
/// ones that put the text back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EndReason {
    /// Enter saved, going this way: Shift+Enter goes backward. A grid moves down or up on it.
    Enter(Direction),
    /// Tab saved, going this way: Shift+Tab goes backward. A grid moves to the next cell or the
    /// one before on it.
    Tab(Direction),
    /// Leaving the input saved.
    FocusOut,
    /// The app's own code saved, such as a Save button.
    Programmatic,
    /// Escape put the text back.
    Escape,
    /// Another value started being edited, and this one's text was dropped.
    Replaced,
    /// The app's own code put the text back, such as a Cancel button.
    Cancelled,
}

impl EndReason {
    /// Whether an end for this reason leaves the text saved: the app saved it, or it was the
    /// value already. The others put the old one back.
    pub fn saves(self) -> bool {
        match self {
            EndReason::Enter(_)
            | EndReason::Tab(_)
            | EndReason::FocusOut
            | EndReason::Programmatic => true,
            EndReason::Escape | EndReason::Replaced | EndReason::Cancelled => false,
        }
    }
}

/// How editing starts: why, and with which text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// Why it starts.
    pub reason: StartReason,
    /// Text that replaces the value in the input, with the caret after it, as a typed character
    /// does. `None` starts with the value, all of it selected.
    pub text: Option<String>,
}

impl Start {
    /// A start with the value's own text, selected.
    pub fn new(reason: StartReason) -> Self {
        Start { reason, text: None }
    }
}

/// What a key pressed in the input does ([`on_input_key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKey {
    /// End editing with [`InlineEdit::end`], and keep the key from the input and the app. An
    /// Escape kept here doesn't close a popup around the value.
    End(EndReason),
    /// Do nothing, and keep the key from the input and the app.
    Consume,
    /// Leave the key to the input.
    Pass,
}

/// What a key pressed on a shown value that can be edited starts, which keeps the key from the
/// app. Enter and F2 start with the text, and a printable character starts over with it. `None`
/// leaves the key to the app: Space, and every key with Control, Alt or Command, stays its own.
pub fn on_shown_key(press: &KeyPress<'_>) -> Option<Start> {
    if let Some(text) = press.typed() {
        return Some(Start {
            reason: StartReason::Typed,
            text: Some(text.to_owned()),
        });
    }
    let edits = matches!(press.key, KeyName::Enter | KeyName::F2)
        && !press.repeat
        && !command_held(press.mods);
    edits.then(|| Start::new(StartReason::EditKey))
}

/// What a key pressed in the input does. Enter and Tab save, and Escape puts the text back. In
/// a `multiline` input Shift+Enter is a new line. Don't ask about a key an input method is
/// composing with: it's the input method's.
pub fn on_input_key(press: &KeyPress<'_>, multiline: bool) -> InputKey {
    let way = match press.mods.shift {
        true => Direction::Backward,
        false => Direction::Forward,
    };
    match press.key {
        KeyName::Enter if multiline && press.mods.shift => InputKey::Pass,
        KeyName::Enter if press.repeat => InputKey::Consume,
        KeyName::Enter => InputKey::End(EndReason::Enter(way)),
        KeyName::Escape => InputKey::End(EndReason::Escape),
        KeyName::Tab if !command_held(press.mods) => InputKey::End(EndReason::Tab(way)),
        _ => InputKey::Pass,
    }
}

fn command_held(mods: Mods) -> bool {
    mods.primary || mods.alt || mods.secondary
}

/// What the input holds as editing starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Opening<'a> {
    /// The text to put in it.
    pub text: &'a str,
    /// Select all of it. Otherwise the caret goes after it.
    pub select_all: bool,
}

/// What the host does after [`InlineEdit::end`] and [`InlineEdit::answer`].
#[must_use = "ask the app to save, or carry out the end"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome<K> {
    /// Nothing: no value is being edited, or a save still waits for its answer.
    Nothing,
    /// Ask the app to save `text` as the value of `key`, then report whether it did to
    /// [`InlineEdit::answer`].
    Save {
        /// The value being edited.
        key: K,
        /// The text to save.
        text: String,
        /// What asked for the save.
        reason: EndReason,
    },
    /// The app refused the text, and editing goes on.
    Refused {
        /// Put focus in the input, if it isn't there. False when leaving the input asked for the
        /// save, since focus is where the user put it.
        refocus: bool,
    },
    /// Editing ended. Draw the value in place of the input.
    Ended {
        /// The value that was being edited.
        key: K,
        /// Why it ended.
        reason: EndReason,
        /// Where focus goes back to if it was still in the input and the app didn't move it: the
        /// origin given to [`InlineEdit::start`]. If that element is gone, or there was none, it
        /// goes to the focusable element around the input. Always `None` after
        /// [`EndReason::FocusOut`] and [`EndReason::Replaced`], which leave focus where it is.
        focus: Option<String>,
    },
}

#[derive(Clone, Debug)]
struct Edit<K> {
    key: K,
    value: String,
    typed: Option<String>,
    origin: Option<String>,
}

#[derive(Clone, Debug)]
enum Phase<K> {
    Showing,
    Editing(Edit<K>),
    /// The app was asked to save for this reason, and hasn't answered.
    Saving(Edit<K>, EndReason),
}

/// Which of the app's values is being edited, one at most, keyed by the app's own key type. The
/// app keeps the values and the text in the input.
#[derive(Clone, Debug)]
pub struct InlineEdit<K> {
    phase: Phase<K>,
}

impl<K> Default for InlineEdit<K> {
    fn default() -> Self {
        InlineEdit {
            phase: Phase::Showing,
        }
    }
}

impl<K: Clone + PartialEq> InlineEdit<K> {
    /// Every value is shown, and none is being edited.
    pub fn new() -> Self {
        Self::default()
    }

    /// The value being edited, whose place the input takes.
    pub fn editing(&self) -> Option<&K> {
        self.edit().map(|edit| &edit.key)
    }

    /// What to put in the input as editing starts: the value, selected, or the text that started
    /// over, with the caret after it. `None` while nothing is being edited.
    pub fn opening(&self) -> Option<Opening<'_>> {
        self.edit().map(|edit| Opening {
            text: edit.typed.as_deref().unwrap_or(&edit.value),
            select_all: edit.typed.is_none(),
        })
    }

    /// Starts editing the value of `key`, whose text is `value` now, and returns whether it did.
    /// `origin` is the host's id for the element focus goes back to as editing ends
    /// ([`Outcome::Ended`]): the one that has it now, or one the host chose.
    ///
    /// Refused while any value is being edited: end that one first. Whether a value may be edited
    /// at all is the host's to ask the app.
    pub fn start(&mut self, key: K, value: &str, start: Start, origin: Option<String>) -> bool {
        if self.edit().is_some() {
            return false;
        }
        self.phase = Phase::Editing(Edit {
            key,
            value: value.to_owned(),
            typed: start.text,
            origin,
        });
        true
    }

    /// Ends editing with `text` in the input. A `reason` that saves asks for
    /// [`Outcome::Save`], unless the text is still the value editing started with. Any other
    /// ends at once, and the value stays as it was.
    pub fn end(&mut self, text: &str, reason: EndReason) -> Outcome<K> {
        match std::mem::replace(&mut self.phase, Phase::Showing) {
            Phase::Editing(edit) if reason.saves() && text != edit.value => {
                let key = edit.key.clone();
                self.phase = Phase::Saving(edit, reason);
                Outcome::Save {
                    key,
                    text: text.to_owned(),
                    reason,
                }
            }
            Phase::Editing(edit) => ended(edit, reason),
            phase => {
                self.phase = phase;
                Outcome::Nothing
            }
        }
    }

    /// Reports whether the app saved the text [`Outcome::Save`] asked it to. Editing ends, or
    /// goes on with the text as it is.
    pub fn answer(&mut self, saved: bool) -> Outcome<K> {
        match std::mem::replace(&mut self.phase, Phase::Showing) {
            Phase::Saving(edit, reason) if saved => ended(edit, reason),
            Phase::Saving(edit, reason) => {
                self.phase = Phase::Editing(edit);
                Outcome::Refused {
                    refocus: reason != EndReason::FocusOut,
                }
            }
            phase => {
                self.phase = phase;
                Outcome::Nothing
            }
        }
    }

    fn edit(&self) -> Option<&Edit<K>> {
        match &self.phase {
            Phase::Showing => None,
            Phase::Editing(edit) | Phase::Saving(edit, _) => Some(edit),
        }
    }
}

fn ended<K>(edit: Edit<K>, reason: EndReason) -> Outcome<K> {
    let stays = matches!(reason, EndReason::FocusOut | EndReason::Replaced);
    Outcome::Ended {
        key: edit.key,
        reason,
        focus: edit.origin.filter(|_| !stays),
    }
}
