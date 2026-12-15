//! One-time code input: a code of a fixed length, typed into a row of slots. One text field
//! holds the whole code, so a screen reader hears one field. The slots are only drawn, from
//! the code and the field's selection, with the slot under the caret selected, so typing
//! replaces it.
//!
//! The host owns the field's editor. It passes each edit to [`Otp::edited`] with its
//! [`EditKind`], each paste to [`Otp::pasted`], each caret move to [`Otp::selection_moved`]
//! and each key to [`Otp::on_key`], and carries out the [`Edit`] or selection it gets back.
//! Positions count `char`s, and the host converts them to its editor's offsets.
//!
//! # Example
//!
//! ```
//! use std::num::NonZeroU8;
//! use ui_behaviors::otp::{Charset, EditKind, Otp};
//! use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods};
//!
//! let six = NonZeroU8::new(6).unwrap();
//! let mut code = Otp::new(six, Charset::Digits, "");
//! assert_eq!(code.focus(), (0, 0));
//!
//! // The field took "1": the code follows, and the caret stays after it.
//! let typed = code.edited("1", (1, 1), EditKind::Input);
//! assert!(typed.changed && !typed.rewrite);
//! // A letter doesn't fit: the field goes back to the code.
//! let refused = code.edited("1a", (2, 2), EditKind::Input);
//! assert!(refused.rewrite && !refused.changed);
//! assert_eq!(refused.select, Some((1, 1)));
//!
//! // A pasted code with a dash fills every slot.
//! let pasted = code.pasted("123-456");
//! assert!(pasted.completed);
//! assert_eq!((code.value(), code.selection()), ("123456", (5, 6)));
//!
//! // Left selects the slot before.
//! let left = KeyPress { key: KeyName::Left, mods: Mods::NONE, repeat: false, now: 0.0 };
//! assert_eq!(code.on_key(&left, LayoutDirection::LeftToRight), Some((4, 5)));
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Normalizing. vercel reads a paste or an insertion through Unicode NFKC and then reads any
//!   script's decimal digits, such as Arabic-Indic "٤٨٢", as plain digits. Rust's standard
//!   library has no NFKC, so here only the full-width forms U+FF01 to U+FF5E, such as "１２３"
//!   from an input method, become their ASCII forms, and the ideographic space a space. Other
//!   scripts' digits stay as they are, so a code of them is ignored unless a
//!   [`Charset::Custom`] takes them.
//! - The charset. vercel's custom pattern is a regular expression each character must match.
//!   Here it is a function of one `char`.
//! - The length. vercel's input has a native `maxlength`, which cuts an input method's commit
//!   to the room left. Here the model sees every insertion whole, whatever brought it: typing,
//!   an input method's commit, autofill or a paste. A whole code replaces the code, and a
//!   shorter one goes over the selection, cut to the length.
//! - Composition. While an input method composes, the code doesn't change, and its commit is
//!   read like any other insertion. vercel takes a composition at once when it already reads
//!   as a code.
//! - Undo. vercel leaves undo to the browser's own. Here the host says an edit is its editor's
//!   undo, and the text it puts back is the code, with the caret where the editor put it.
//! - A refused insertion. vercel puts the caret back where the refused text began. Here the
//!   selection from before the edit comes back, as vercel's own handling of a typed character
//!   leaves it.
//! - Callbacks. The app hears that the code changed and that it completed, with no reason and
//!   no way to cancel. A code completes on every accepted change to a full code unlike the one
//!   before, as vercel's does. The app's own writes ([`Otp::set_value`]) call back nothing,
//!   where vercel's controller reports them and completes.
//! - The selection's direction. vercel selects a slot backward after a move back. Here every
//!   selection runs forward.
//! - Left out: forms (`name`, `required`, the length and pattern constraints, reset and a
//!   restored page), `textAlign` and room for a password manager's badge.

use std::num::NonZeroU8;

use crate::{KeyName, KeyPress, LayoutDirection, Mods};

/// Which characters a code takes. Each preset takes ASCII only, as vercel's do.
#[derive(Clone, Copy, Debug, Default)]
pub enum Charset {
    /// The digits 0 to 9. The default.
    #[default]
    Digits,
    /// The letters A to Z, in either case.
    Letters,
    /// The letters A to Z in either case, and the digits 0 to 9.
    Alphanumeric,
    /// The characters the function takes, such as hexadecimal digits.
    Custom(fn(char) -> bool),
}

impl Charset {
    /// Whether a code takes `c`.
    pub fn accepts(self, c: char) -> bool {
        match self {
            Charset::Digits => c.is_ascii_digit(),
            Charset::Letters => c.is_ascii_alphabetic(),
            Charset::Alphanumeric => c.is_ascii_alphanumeric(),
            Charset::Custom(accepts) => accepts(c),
        }
    }

    /// Whether touch screens should show a numeric keyboard: true for [`Charset::Digits`]
    /// only, as vercel's `inputmode` is.
    pub fn numeric(self) -> bool {
        matches!(self, Charset::Digits)
    }
}

/// One slot of the code, drawn from the code and the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Slot {
    /// The character in the slot, `None` when it's empty.
    pub char: Option<char>,
    /// Typing goes here: the selected character, or the empty slot after the code. Only
    /// while the field has focus.
    pub active: bool,
    /// The slot draws a caret: it's active and empty. The field's own caret is hidden.
    pub fake_caret: bool,
}

/// What made an edit, as the host's editor knows it. Each kind is read from where it changed
/// the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditKind {
    /// Typing, an input method's commit, or anything else that edits at the selection. The
    /// default.
    #[default]
    Input,
    /// An input method composing. The code waits for its commit.
    Composing,
    /// A write that replaces the whole text, whatever the selection was, such as an assistive
    /// technology setting the value, or autofill.
    Whole,
    /// The editor's undo, which puts back an earlier text and its selection.
    Undo,
}

/// What an edit or a paste did. Write [`Otp::value`] into the field when `rewrite` says so,
/// then set the selection, then tell the app.
#[must_use = "write the code back, set the selection and tell the app"]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    /// The field's text isn't the code: write [`Otp::value`] into it.
    pub rewrite: bool,
    /// Set the field's selection to this, `(start, end)` in `char`s.
    pub select: Option<(usize, usize)>,
    /// The code changed.
    pub changed: bool,
    /// The change filled every slot, with a code unlike the one before.
    pub completed: bool,
}

/// A one-time code and the field's selection over it. The app stores it, and reads
/// [`Otp::value`] and [`Otp::slots`].
#[derive(Clone, Debug)]
pub struct Otp {
    value: String,
    length: NonZeroU8,
    charset: Charset,
    selection: (usize, usize),
    after_delete: bool,
    focused: bool,
    disabled: bool,
    read_only: bool,
}

impl Otp {
    /// A code of `length` slots taking `charset`, starting at `value` kept to the characters
    /// the charset takes and cut to the length. Enabled, editable and unfocused.
    pub fn new(length: NonZeroU8, charset: Charset, value: &str) -> Self {
        let value = clean(value, charset, usize::from(length.get()));
        let selection = focus_selection(value.chars().count(), usize::from(length.get()));
        Otp {
            value,
            length,
            charset,
            selection,
            after_delete: false,
            focused: false,
            disabled: false,
            read_only: false,
        }
    }

    /// The code, as long as the characters typed so far.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// How many slots the code has.
    pub fn length(&self) -> usize {
        usize::from(self.length.get())
    }

    /// The characters the code takes.
    pub fn charset(&self) -> Charset {
        self.charset
    }

    /// Whether every slot is filled.
    pub fn is_complete(&self) -> bool {
        self.chars().len() == self.length()
    }

    /// The field's selection as the code last set or saw it, `(start, end)` in `char`s.
    pub fn selection(&self) -> (usize, usize) {
        self.selection
    }

    /// Whether the field has focus, as [`Otp::focus`] and [`Otp::blur`] say.
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Whether the field is disabled: it takes no focus, and the code doesn't change.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Disables or enables the field.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    /// Whether the field is read-only: it takes focus, and the code doesn't change.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// Makes the field read-only, or editable again.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// The app sets the code, kept to the characters the charset takes and cut to the length.
    /// The selection goes after it, or onto its last character when it's full. Write
    /// [`Otp::value`] and [`Otp::selection`] into the field; nothing is reported.
    pub fn set_value(&mut self, value: &str) {
        self.value = clean(value, self.charset, self.length());
        self.after_delete = false;
        self.selection = focus_selection(self.chars().len(), self.length());
    }

    /// The field took focus. Returns the selection to set: after the code, or on its last
    /// character when it's full.
    pub fn focus(&mut self) -> (usize, usize) {
        self.focused = true;
        self.after_delete = false;
        self.selection = focus_selection(self.chars().len(), self.length());
        self.selection
    }

    /// The field lost focus. No slot is active until it has focus again.
    pub fn blur(&mut self) {
        self.focused = false;
    }

    /// The field's editor changed its text to `text`, with `selection` in `char`s after the
    /// change, by an edit of `kind`. While an input method composes, the code and the
    /// selection wait for its commit.
    ///
    /// The insertion is read from the selection before the edit, or from the whole text for
    /// [`EditKind::Whole`]. One character goes in when the charset takes it. In a longer one,
    /// spaces and dashes go, full-width forms become ASCII, and anything else the charset
    /// doesn't take refuses it whole, with the code and the selection put back. A whole code
    /// replaces the code, and a shorter one goes over the selection, cut to the length. A
    /// deletion keeps the caret where it was, so the next character typed goes back there, and
    /// so does an undo that puts back a code.
    pub fn edited(&mut self, text: &str, selection: (usize, usize), kind: EditKind) -> Edit {
        if kind == EditKind::Composing {
            return Edit::default();
        }
        let old = self.chars();
        let typed: Vec<char> = text.chars().collect();
        if typed == old {
            return Edit {
                select: self.sync(ordered(selection, typed.len())),
                ..Edit::default()
            };
        }
        let refuse = Edit {
            rewrite: true,
            select: Some(self.selection),
            ..Edit::default()
        };
        if self.disabled || self.read_only {
            return refuse;
        }
        let selection = ordered(selection, typed.len());
        let fits = typed.len() <= self.length() && typed.iter().all(|&c| self.charset.accepts(c));
        if kind == EditKind::Undo && fits {
            self.after_delete = selection.0 == selection.1 && selection.0 < typed.len();
            return self.accept(&old, typed, selection);
        }
        let (start, end, inserted) = match kind {
            EditKind::Whole => (0, old.len(), 0..typed.len()),
            _ => split(&old, &typed, self.selection),
        };
        let inserted = &typed[inserted];
        if inserted.is_empty() {
            self.after_delete = true;
            return self.accept(&old, typed, selection);
        }
        self.after_delete = false;
        let code = match inserted {
            &[c] if self.takes(c) => Some(vec![narrow(c)]),
            _ => code_in(inserted, self.charset),
        };
        let Some(code) = code else {
            return refuse;
        };
        let next = insert(&old, (start, end), &code, self.length());
        if next == typed {
            return self.accept(&old, typed, selection);
        }
        let caret = (start + code.len()).min(next.len());
        let mut edit = self.accept(&old, next, (caret, caret));
        edit.rewrite = true;
        edit.select = Some(self.selection);
        edit
    }

    /// Whether typing `c` alone goes into the code: the charset takes it, or its ASCII form
    /// when it's a full-width form. A host can refuse any other typed character before its
    /// editor records the edit, which would end the editor's redo.
    pub fn takes(&self, c: char) -> bool {
        self.charset.accepts(narrow(c))
    }

    /// Text pasted into the field, which the host takes from its editor. Spaces and dashes go
    /// and full-width forms become ASCII. A paste with anything the charset doesn't take
    /// changes nothing, so "Your code is 123456" is ignored rather than half pasted. A whole
    /// code replaces the code, and a shorter one goes over the selection, cut to the length.
    /// The caret goes after the code, or onto its last character when it's full.
    ///
    /// Write [`Otp::value`] into the field as one step its undo takes back.
    pub fn pasted(&mut self, text: &str) -> Edit {
        if self.disabled || self.read_only {
            return Edit::default();
        }
        let input: Vec<char> = text.chars().collect();
        let Some(code) = code_in(&input, self.charset) else {
            return Edit::default();
        };
        let old = self.chars();
        let next = insert(&old, self.selection, &code, self.length());
        if next == old {
            return Edit::default();
        }
        self.after_delete = false;
        let completed = next.len() == self.length();
        self.selection = focus_selection(next.len(), self.length());
        self.value = next.into_iter().collect();
        Edit {
            rewrite: true,
            select: Some(self.selection),
            changed: true,
            completed,
        }
    }

    /// The field's caret or selection moved to `selection`, in `char`s, by anything but an
    /// edit, such as a click or Shift with an arrow. A caret inside the code moves onto the
    /// character after it, so typing replaces that character, and a caret at the end of a
    /// full code onto its last character. Returns the selection to set when it moves.
    pub fn selection_moved(&mut self, selection: (usize, usize)) -> Option<(usize, usize)> {
        let selection = ordered(selection, self.chars().len());
        let next = self.sync(selection);
        next.filter(|&next| next != selection)
    }

    /// A key on the field. The arrows along the slots, Home and End without modifiers move
    /// the selection a slot at a time, and return it to set: onto the character before or
    /// after, or the empty slot after the code. Right to left, the arrows swap. Every other
    /// key is the editor's.
    pub fn on_key(&mut self, key: &KeyPress, dir: LayoutDirection) -> Option<(usize, usize)> {
        if !matches!(key.key, KeyName::Backspace | KeyName::Delete) {
            self.after_delete = false;
        }
        if key.mods != Mods::NONE {
            return None;
        }
        let (start, end) = self.selection;
        let length = self.chars().len();
        let at_end = focus_selection(length, self.length());
        let slot = |index: usize| match length {
            0 => at_end,
            _ => {
                let index = index.min(length - 1);
                (index, index + 1)
            }
        };
        let (back, forward) = match dir {
            LayoutDirection::LeftToRight => (KeyName::Left, KeyName::Right),
            LayoutDirection::RightToLeft => (KeyName::Right, KeyName::Left),
        };
        let next = match key.key {
            KeyName::Home => slot(0),
            KeyName::End => at_end,
            k if k == back => {
                let one_slot = start == end || end - start == 1;
                slot(start.saturating_sub(usize::from(one_slot)))
            }
            k if k == forward => {
                let index = if start == end { start } else { start + 1 };
                if index < length { slot(index) } else { at_end }
            }
            _ => return None,
        };
        self.selection = next;
        Some(next)
    }

    /// A press on slot `index`, counted from the first slot. Returns the selection to set:
    /// that slot's character, or the empty slot after the code. `None` while disabled.
    pub fn pressed(&mut self, index: usize) -> Option<(usize, usize)> {
        if self.disabled {
            return None;
        }
        self.after_delete = false;
        let length = self.chars().len();
        self.selection = match index < length {
            true => (index, index + 1),
            false => focus_selection(length, self.length()),
        };
        Some(self.selection)
    }

    /// Every slot, from the first: its character, and while the field has focus, whether
    /// typing goes there and whether it draws a caret.
    pub fn slots(&self) -> Vec<Slot> {
        let chars = self.chars();
        let (start, end) = self.selection;
        (0..self.length())
            .map(|index| {
                let char = chars.get(index).copied();
                let active = self.focused
                    && match start == end {
                        true => index == start,
                        false => (start..end).contains(&index),
                    };
                Slot {
                    char,
                    active,
                    fake_caret: active && char.is_none(),
                }
            })
            .collect()
    }

    fn chars(&self) -> Vec<char> {
        self.value.chars().collect()
    }

    /// Takes `next` as the code, and syncs the selection to `selection` after it.
    fn accept(&mut self, old: &[char], next: Vec<char>, selection: (usize, usize)) -> Edit {
        let changed = next != old;
        let completed = changed && next.len() == self.length();
        self.value = next.into_iter().collect();
        Edit {
            rewrite: false,
            select: self.sync(selection),
            changed,
            completed,
        }
    }

    /// vercel's `syncSelection`: records `selection`, first moving a caret inside the code
    /// onto the character under it. Returns the selection when it moved.
    fn sync(&mut self, selection: (usize, usize)) -> Option<(usize, usize)> {
        let deleted = self.after_delete && selection.0 == selection.1;
        let next = match deleted {
            true => None,
            false => slot_selection(selection, self.selection, self.chars().len(), self.length()),
        };
        self.selection = next.unwrap_or(selection);
        next
    }
}

/// `text` kept to the characters `charset` takes, cut to `length`.
fn clean(text: &str, charset: Charset, length: usize) -> String {
    text.chars()
        .filter(|&c| charset.accepts(c))
        .take(length)
        .collect()
}

/// vercel's `pastedCode`: what inserted text becomes. Full-width forms become ASCII, and
/// spaces and dashes go. `None` when it's empty after that, or has anything else the charset
/// doesn't take.
fn code_in(text: &[char], charset: Charset) -> Option<Vec<char>> {
    let code: Vec<char> = text
        .iter()
        .map(|&c| narrow(c))
        .filter(|&c| !c.is_whitespace() && c != '\u{FEFF}' && !is_dash(c))
        .collect();
    let fits = !code.is_empty() && code.iter().all(|&c| charset.accepts(c));
    fits.then_some(code)
}

/// The ASCII form of a full-width form, and a space for the ideographic space.
pub(crate) fn narrow(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c),
        '\u{3000}' => ' ',
        c => c,
    }
}

fn is_dash(c: char) -> bool {
    c == '-' || ('\u{2010}'..='\u{2015}').contains(&c)
}

/// vercel's `insertCode`: the code after inserting `code` over `start..end`, cut to `length`.
/// A whole code replaces everything, wherever the selection was.
fn insert(old: &[char], (start, end): (usize, usize), code: &[char], length: usize) -> Vec<char> {
    if code.len() >= length {
        return code[..length].to_vec();
    }
    let (start, end) = (start.min(old.len()), end.min(old.len()));
    let mut next = old[..start].to_vec();
    next.extend_from_slice(code);
    next.extend_from_slice(&old[end.max(start)..]);
    next.truncate(length);
    next
}

/// Where `typed` differs from `old`: the span of `old` it replaced and the span of `typed`
/// that replaced it. An insertion goes over the selection before the edit, so the span is read
/// there first, which keeps a whole code whole when it starts or ends like the code around it.
/// Otherwise, as after a deletion or an undo, it is what lies between the common start and the
/// common end.
fn split(
    old: &[char],
    typed: &[char],
    (start, end): (usize, usize),
) -> (usize, usize, std::ops::Range<usize>) {
    let (start, end) = (
        start.min(old.len()),
        end.min(old.len()).max(start.min(old.len())),
    );
    let tail = old.len() - end;
    let fits = typed.len() >= start + tail;
    if fits && typed[..start] == old[..start] && typed[typed.len() - tail..] == old[end..] {
        return (start, end, start..typed.len() - tail);
    }
    let shorter = old.len().min(typed.len());
    let head = (0..shorter).take_while(|&i| old[i] == typed[i]).count();
    let tail = (0..shorter - head)
        .take_while(|&i| old[old.len() - 1 - i] == typed[typed.len() - 1 - i])
        .count();
    (head, old.len() - tail, head..typed.len() - tail)
}

/// `selection` with its start first, inside `0..=length`.
fn ordered((a, b): (usize, usize), length: usize) -> (usize, usize) {
    (a.min(b).min(length), a.max(b).min(length))
}

/// After the code, or on its last character when it's full.
fn focus_selection(length: usize, slots: usize) -> (usize, usize) {
    match length >= slots {
        true => (slots - 1, slots),
        false => (length, length),
    }
}

/// vercel's `slotSelection`: where a collapsed caret goes so the slot under it is selected.
/// `None` when the selection stays: a real selection, an empty code, or a caret after a code
/// that isn't full. `previous` says whether an arrow went back.
fn slot_selection(
    (start, end): (usize, usize),
    previous: (usize, usize),
    length: usize,
    slots: usize,
) -> Option<(usize, usize)> {
    if start != end || length == 0 {
        return None;
    }
    let caret = start.min(length);
    if caret == length && length < slots {
        return None;
    }
    if caret >= slots {
        return Some((slots - 1, slots));
    }
    if caret == 0 {
        return Some((0, 1));
    }
    let backward = caret < previous.1;
    // From a selected slot a move back collapses to that slot's start, one slot back. From the
    // empty slot at the end it is the last character.
    let was_inserting = previous.0 == previous.1 && previous.0 < slots;
    let index = match backward && !was_inserting {
        true => caret - 1,
        false => caret,
    };
    Some((index, index + 1))
}
