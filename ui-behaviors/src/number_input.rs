//! Number input: a text field for one number on a [`Grid`], with step keys and two stepper
//! buttons, as the WAI-ARIA spin button pattern describes. Typing changes the value live while
//! the text reads as a number between the grid's ends. Enter and leaving the field commit the
//! text, snapped to the grid. A key step, a stepper press and an assistive-technology step move
//! the value along the grid and show it as text again.
//!
//! The model owns the value and the text the field shows. The host owns the editor. It passes
//! each edit to [`NumberInput::on_text`] and writes [`NumberInput::text`] back whenever the two
//! differ, which puts back an edit the model refused.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::number::{Grid, Separators};
//! use ui_behaviors::number_input::NumberInput;
//! use ui_behaviors::{KeyName, KeyPress, Mods};
//!
//! let grid = Grid::new(0.0, 5000.0, 0.01).unwrap();
//! let english = Separators::new('.', Some(',')).unwrap();
//! let mut price = NumberInput::new(grid, english, 1234.5).unwrap();
//! assert_eq!(price.text(), "1,234.50");
//!
//! let typed = price.on_text("2,000");
//! assert_eq!(typed.changed, Some(2000.0));
//! let left = price.on_blur();
//! assert_eq!((left.committed, price.text()), (Some(2000.0), "2,000.00"));
//!
//! let up = KeyPress { key: KeyName::Up, mods: Mods::default(), repeat: false, now: 0.0 };
//! assert_eq!(price.on_key(&up).changed, Some(2000.01));
//! assert_eq!(price.on_key_up().committed, Some(2000.01));
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Role. vercel's field is a plain text input, which reads as a text box with no range. The
//!   host here makes it a spin button, as the pattern does, with the value, the grid's ends and
//!   the step. While the text doesn't read as a number between the ends,
//!   [`NumberInput::invalid`] is true, as the pattern's `aria-invalid` is.
//! - Empty. vercel's value can be empty, and a step from an empty field starts at 0. Here the
//!   value is always a number. Text that is empty or isn't a number goes back to the value when
//!   committed, and a step from it starts at the value.
//! - Bounds. vercel takes infinite bounds and counts steps from 0 without a `min`. A [`Grid`]
//!   needs finite bounds and starts at `min`.
//! - Typed values. vercel's value follows typed text between `min` and `max`. Here it follows
//!   between `min` and [`Grid::end`], so the value never reads above the highest value the
//!   field reports. With `1..10` by 2, typed 10 leaves the value as it was and the field
//!   invalid, and the commit snaps it to 9, where vercel's value is 10 until the commit.
//! - Escape. vercel leaves Escape to the browser, which does nothing in a text input. Here
//!   Escape puts back the value from before the interaction and shows it, while an edit or a
//!   step is uncommitted. With nothing to put back it isn't the widget's. Rune's text field
//!   blurs on an Escape nobody takes, and a blur commits, so the widget takes Escape to undo
//!   instead.
//! - Small step. vercel's Alt with an arrow steps by a small step, a tenth of the step by
//!   default, on a grid of its own. Here it takes the plain step, since the value lives on one
//!   grid.
//! - Large step. vercel takes a distance, 10 steps by default, and snaps a value off the grid
//!   after adding it. Here it is a count of steps, 10 by default, and [`Grid::step_by`] takes
//!   them, so a value off the grid first steps to the grid value beside it.
//! - Left out: number formats beyond the two separators (currency, percent, units and a
//!   locale's own digits), read-only, forms (`name`, `required` and reset), the wheel, scrubbing
//!   (`scrubTo`), the controller's steps from code, which commit nothing, and a change callback
//!   that cancels a change.

use std::num::NonZeroU32;

use crate::number::{self, Arrows, Grid, Move, Separators, Size};
use crate::{DragEnd, KeyName, KeyPress};

/// A value that is NaN. [`NumberInput::new`] and [`NumberInput::set_value`] refuse it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotANumber;

impl std::fmt::Display for NotANumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a number input's value must be a number")
    }
}

impl std::error::Error for NotANumber {}

/// One of the two buttons beside the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stepper {
    /// Steps up, toward [`Grid::end`].
    Increment,
    /// Steps down, toward [`Grid::min`].
    Decrement,
}

impl Stepper {
    fn toward(steps: i64) -> Self {
        match steps < 0 {
            true => Stepper::Decrement,
            false => Stepper::Increment,
        }
    }
}

/// What an input did. Deliver `changed` before `committed`.
#[must_use = "deliver `changed` before `committed`, and return `handled` to the renderer"]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The input was the number input's, so the host consumes it. `false` lets the renderer
    /// pass a key on.
    pub handled: bool,
    /// The value it changed to, as a live update.
    pub changed: Option<f64>,
    /// An interaction ended with the value unlike its start, and the value stands at this.
    pub committed: Option<f64>,
}

/// An uncommitted change to the value: typing, key steps, stepper presses or a mix.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edit {
    /// The value before the edit, which Escape puts back and a commit compares with.
    start: f64,
    /// A key step made the last change, so a key's release commits the edit.
    by_key: bool,
}

/// What the field shows and the edit behind it.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    value: f64,
    text: String,
    /// The text was typed since the last commit, rather than written from the value.
    typed: bool,
    edit: Option<Edit>,
}

/// A stepper press in progress, over the edit it found.
#[derive(Clone, Debug, PartialEq)]
struct Press {
    stepper: Stepper,
    /// The entry from just before the press, which a cancel puts back. A commit or Escape
    /// during the press replaces it with what stands after them.
    before: Entry,
    /// Focus left the field during the press, so the text commits when the press ends.
    blurred: bool,
}

/// A number input's value, its text and its interaction. The app stores it and reads
/// [`NumberInput::value`] and [`NumberInput::text`].
#[derive(Clone, Debug, PartialEq)]
pub struct NumberInput {
    grid: Grid,
    separators: Separators,
    large_step: NonZeroU32,
    disabled: bool,
    entry: Entry,
    press: Option<Press>,
}

const LARGE_STEP: NonZeroU32 = NonZeroU32::new(10).expect("ten is not zero");

impl NumberInput {
    /// `value` snapped to `grid`, written with `separators`. A large step of 10 steps, enabled.
    /// An infinity snaps to the end it points to.
    pub fn new(grid: Grid, separators: Separators, value: f64) -> Result<Self, NotANumber> {
        if value.is_nan() {
            return Err(NotANumber);
        }
        let value = grid.snap(value);
        let text = number::format(value, grid.decimals(), separators);
        Ok(NumberInput {
            grid,
            separators,
            large_step: LARGE_STEP,
            disabled: false,
            entry: Entry {
                value,
                text,
                typed: false,
                edit: None,
            },
            press: None,
        })
    }

    /// The steps that Shift with an arrow, Page Up, Page Down and Shift with a stepper press
    /// take.
    pub fn with_large_step(mut self, steps: NonZeroU32) -> Self {
        self.large_step = steps;
        self
    }

    /// The grid the value steps on.
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The characters the text is written and read with.
    pub fn separators(&self) -> Separators {
        self.separators
    }

    /// The steps a large step takes ([`NumberInput::with_large_step`]).
    pub fn large_step(&self) -> NonZeroU32 {
        self.large_step
    }

    /// The value. It is on the grid except after typing a number between the grid's values,
    /// until the commit snaps it.
    pub fn value(&self) -> f64 {
        self.entry.value
    }

    /// What the field shows. It is the value written with the grid's decimals, or the text typed
    /// since the last commit.
    pub fn text(&self) -> &str {
        &self.entry.text
    }

    /// Whether the input refuses every edit, key and press ([`NumberInput::set_disabled`]).
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Whether typed text doesn't read as a number between [`Grid::min`] and [`Grid::end`]:
    /// empty text, a sign alone, or a number out of range. The commit puts it right.
    pub fn invalid(&self) -> bool {
        self.entry.typed
            && !number::parse(&self.entry.text, self.separators)
                .is_some_and(|value| self.in_range(value))
    }

    /// Whether the value is at the end `stepper` steps toward.
    pub fn at_bound(&self, stepper: Stepper) -> bool {
        match stepper {
            Stepper::Increment => self.entry.value >= self.grid.end(),
            Stepper::Decrement => self.entry.value <= self.grid.min(),
        }
    }

    /// Whether a press on `stepper` steps, which it does while the input is enabled and the
    /// value isn't at that stepper's end. A host shows the stepper disabled otherwise.
    pub fn can_step(&self, stepper: Stepper) -> bool {
        !self.disabled && !self.at_bound(stepper)
    }

    /// The field's text became `text` by an edit. The model refuses text that couldn't become a
    /// number as more is typed ([`number::is_partial`]), such as a letter, or a minus sign when
    /// [`Grid::min`] isn't below zero, and keeps its own [`NumberInput::text`]. It takes any
    /// other text, and the value follows it while it reads as a number between the grid's ends.
    pub fn on_text(&mut self, text: &str) -> Outcome {
        let negative = self.grid.min() < 0.0;
        if self.disabled || !number::is_partial(text, self.separators, negative) {
            return Outcome::default();
        }
        text.clone_into(&mut self.entry.text);
        self.entry.typed = true;
        let typed = number::parse(text, self.separators).filter(|&value| self.in_range(value));
        Outcome {
            handled: true,
            changed: typed.and_then(|value| self.set(value, false)),
            committed: None,
        }
    }

    /// A key on the focused field. Up and Down step by one, Shift with them, Page Up and Page
    /// Down by the large step, and Home and End go to [`Grid::min`] and [`Grid::end`]. Alt with
    /// an arrow takes a plain step, and Alt leaves the Page keys, Home and End to the caret. A
    /// key with the primary or secondary modifier is the app's. A step key toward the bound the
    /// value is at is still the input's, and keeps the value and the text. A step starts from
    /// the typed text when it reads as a number, else from the value, and shows the value it
    /// lands on.
    ///
    /// Enter commits the text as [`NumberInput::on_blur`] does, and isn't the input's, so the
    /// host lets it go on. Escape puts back the value from before the uncommitted edit or step
    /// and shows it. With nothing uncommitted, Escape isn't the input's.
    ///
    /// Steps change the value live, and the next key release commits them
    /// ([`NumberInput::on_key_up`]).
    pub fn on_key(&mut self, key: &KeyPress<'_>) -> Outcome {
        if self.disabled {
            return Outcome::default();
        }
        match key.key {
            KeyName::Enter => {
                return Outcome {
                    handled: false,
                    ..self.commit_text()
                };
            }
            KeyName::Escape => return self.revert(),
            _ => {}
        }
        let arrow = matches!(key.key, KeyName::Up | KeyName::Down);
        let Some(step) = number::step_from_key(key, Arrows::UpDown) else {
            return Outcome::default();
        };
        if key.mods.alt && !arrow {
            return Outcome::default();
        }
        let large = i64::from(self.large_step.get());
        let changed = match step {
            Move::Min => self.show(self.grid.min(), true),
            Move::Max => self.show(self.grid.end(), true),
            Move::Up(Size::Large) => self.step(large, true),
            Move::Down(Size::Large) => self.step(-large, true),
            Move::Up(Size::Step | Size::Small) => self.step(1, true),
            Move::Down(Size::Step | Size::Small) => self.step(-1, true),
        };
        Outcome {
            handled: true,
            changed,
            committed: None,
        }
    }

    /// A key came up. Any key's release commits the key steps since the last commit, so a held
    /// key's repeats commit once. During a stepper press, key steps from before the press stay
    /// uncommitted under it, and no later key release commits them.
    pub fn on_key_up(&mut self) -> Outcome {
        if let Some(Press {
            before: Entry {
                edit: Some(edit), ..
            },
            ..
        }) = &mut self.press
        {
            edit.by_key = false;
        }
        if !self.entry.edit.is_some_and(|edit| edit.by_key) {
            return Outcome::default();
        }
        Outcome {
            handled: true,
            changed: None,
            committed: self.commit(),
        }
    }

    /// Focus left the field. Typed text that reads as a number goes to the grid value nearest
    /// it, the greater of two equally near, within the grid's ends. Other text goes back to the
    /// value, which snaps the same way. The field shows the value, and an interaction that
    /// changed it commits.
    ///
    /// During a stepper press the blur changes nothing yet, and the text commits when
    /// [`NumberInput::release`] ends the press.
    pub fn on_blur(&mut self) -> Outcome {
        if let Some(press) = &mut self.press {
            press.blurred = true;
            return Outcome {
                handled: true,
                ..Outcome::default()
            };
        }
        self.commit_text()
    }

    /// A pointer pressed `stepper`. It steps once from the typed text or the value, by the large
    /// step when `large`, and shows the value it lands on. A press that can't step
    /// ([`NumberInput::can_step`]) does nothing and leaves nothing for [`NumberInput::release`]
    /// to end. A held press steps again through [`NumberInput::repeat`].
    ///
    /// A press is an interaction of its own, over an uncommitted edit when there is one. A host
    /// that cancels a held press on Escape ends it with [`DragEnd::Cancel`] before the key
    /// reaches the field, as Rune does.
    pub fn press(&mut self, stepper: Stepper, large: bool) -> Outcome {
        if !self.can_step(stepper) {
            return Outcome::default();
        }
        if self.press.is_none() {
            self.press = Some(Press {
                stepper,
                before: self.entry.clone(),
                blurred: false,
            });
        }
        self.step_by(stepper, large)
    }

    /// The stepper whose press is in progress.
    pub fn pressed(&self) -> Option<Stepper> {
        self.press.as_ref().map(|press| press.stepper)
    }

    /// One repeat of the held press [`NumberInput::press`] began: it steps as the press did.
    /// Once the press has ended, by [`NumberInput::release`], [`NumberInput::set_value`] or
    /// [`NumberInput::set_disabled`], a repeat does nothing.
    pub fn repeat(&mut self, stepper: Stepper, large: bool) -> Outcome {
        if self.press.is_none() || !self.can_step(stepper) {
            return Outcome::default();
        }
        self.step_by(stepper, large)
    }

    fn step_by(&mut self, stepper: Stepper, large: bool) -> Outcome {
        let steps = if large {
            i64::from(self.large_step.get())
        } else {
            1
        };
        let steps = match stepper {
            Stepper::Increment => steps,
            Stepper::Decrement => -steps,
        };
        Outcome {
            handled: true,
            changed: self.step(steps, false),
            committed: None,
        }
    }

    /// The press [`NumberInput::press`] began ended. [`DragEnd::Commit`] commits the
    /// interaction, typing before the press included. [`DragEnd::Cancel`] puts back the value
    /// and the text from just before the press and commits nothing. A typed edit from before
    /// the press stays uncommitted, for Escape to put back or a blur to commit. When focus left
    /// the field during the press, the text then commits as [`NumberInput::on_blur`] does.
    pub fn release(&mut self, end: DragEnd) -> Outcome {
        let Some(press) = self.press.take() else {
            return Outcome::default();
        };
        let from = self.entry.value;
        if matches!(end, DragEnd::Cancel) {
            self.entry = press.before;
        }
        let committed = match (press.blurred, end) {
            (true, _) => self.commit_text().committed,
            (false, DragEnd::Commit) => self.commit(),
            (false, DragEnd::Cancel) => None,
        };
        Outcome {
            handled: true,
            changed: (self.entry.value != from).then_some(self.entry.value),
            committed,
        }
    }

    /// Assistive technology's Increment or Decrement, by `steps` steps from the typed text or
    /// the value, up when positive. It commits at once. Toward the bound the value is at, it
    /// keeps the value and the text and commits nothing.
    pub fn adjust(&mut self, steps: i64) -> Outcome {
        if self.disabled {
            return Outcome::default();
        }
        if self.at_bound(Stepper::toward(steps)) {
            return Outcome {
                handled: true,
                ..Outcome::default()
            };
        }
        let changed = self.step(steps, false);
        Outcome {
            handled: true,
            changed,
            committed: self.commit(),
        }
    }

    /// Assistive technology set the value to `value`. It lands on the grid value nearest it,
    /// the greater of two equally near, within the grid's ends, and commits at once. NaN does
    /// nothing.
    pub fn set_to(&mut self, value: f64) -> Outcome {
        if self.disabled || value.is_nan() {
            return Outcome::default();
        }
        let changed = self.show(self.grid.snap(value), false);
        Outcome {
            handled: true,
            changed,
            committed: self.commit(),
        }
    }

    /// The app sets the value, which snaps to the grid and shows. It drops typed text and an
    /// uncommitted interaction, ends a press, and reports nothing.
    pub fn set_value(&mut self, value: f64) -> Result<(), NotANumber> {
        if value.is_nan() {
            return Err(NotANumber);
        }
        self.entry.value = self.grid.snap(value);
        self.write_value();
        self.entry.edit = None;
        self.press = None;
        Ok(())
    }

    /// Disabling commits typed text as [`NumberInput::on_blur`] does and ends a press. Setting
    /// the state it already has does nothing.
    pub fn set_disabled(&mut self, disabled: bool) -> Outcome {
        if disabled == self.disabled {
            return Outcome::default();
        }
        let out = if disabled {
            self.press = None;
            self.commit_text()
        } else {
            Outcome::default()
        };
        self.disabled = disabled;
        out
    }

    fn in_range(&self, value: f64) -> bool {
        (self.grid.min()..=self.grid.end()).contains(&value)
    }

    fn current(&self) -> f64 {
        match self.entry.typed {
            true => number::parse(&self.entry.text, self.separators).unwrap_or(self.entry.value),
            false => self.entry.value,
        }
    }

    fn set(&mut self, value: f64, by_key: bool) -> Option<f64> {
        if value == self.entry.value {
            return None;
        }
        let start = self.entry.edit.map_or(self.entry.value, |edit| edit.start);
        self.entry.edit = Some(Edit { start, by_key });
        self.entry.value = value;
        Some(value)
    }

    fn step(&mut self, steps: i64, by_key: bool) -> Option<f64> {
        if self.at_bound(Stepper::toward(steps)) {
            return None;
        }
        let to = self.grid.step_by(self.current(), steps);
        self.show(to, by_key)
    }

    fn show(&mut self, value: f64, by_key: bool) -> Option<f64> {
        let changed = self.set(value, by_key);
        self.write_value();
        changed
    }

    fn write_value(&mut self) {
        self.entry.text = number::format(self.entry.value, self.grid.decimals(), self.separators);
        self.entry.typed = false;
    }

    fn commit(&mut self) -> Option<f64> {
        let edit = self.entry.edit.take();
        self.stand();
        let Edit { start, .. } = edit?;
        (self.entry.value != start).then_some(self.entry.value)
    }

    /// What the field shows now stands, so a press in progress cancels back to it.
    fn stand(&mut self) {
        if let Some(press) = &mut self.press {
            press.before = self.entry.clone();
        }
    }

    fn commit_text(&mut self) -> Outcome {
        let changed = self.show(self.grid.snap(self.current()), false);
        Outcome {
            handled: true,
            changed,
            committed: self.commit(),
        }
    }

    fn revert(&mut self) -> Outcome {
        if self.entry.edit.is_none() && !self.entry.typed {
            return Outcome::default();
        }
        let start = self
            .entry
            .edit
            .take()
            .map_or(self.entry.value, |edit| edit.start);
        let changed = (start != self.entry.value).then_some(start);
        self.entry.value = start;
        self.write_value();
        self.stand();
        Outcome {
            handled: true,
            changed,
            committed: None,
        }
    }
}
