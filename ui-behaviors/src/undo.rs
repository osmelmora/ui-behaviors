//! An undo stack for any state a widget edits, such as a field's text or a board's columns. The
//! host records the state after each edit, and undo and redo return the state to show. Grouped
//! edits that come close together share one entry, so a run of typing undoes in one step.
//!
//! Where it differs from `createUndoStack` in vercel-labs/ui:
//!
//! - A grouped edit carries its time in seconds on the host's clock. vercel reads `Date.now()`
//!   in milliseconds unless the caller passes a time.
//! - The limit and the group delay are fixed when the stack is built. vercel can read them from
//!   a getter on every edit.
//! - A group is any value with `PartialEq`, such as an enum. vercel takes a string and treats
//!   an empty one as no group. Here an empty string is a group, and an edit with no group calls
//!   [`UndoStack::record`].
//! - [`UndoStack::current`] reads the entry to show. vercel has no such read, so its callers
//!   keep their own copy.
//! - [`UndoStack::rewrite`] changes the entries in place. vercel's `map` builds new ones.

use std::collections::VecDeque;
use std::mem;
use std::time::Duration;

/// The undo history of a widget's state `T`. `G` names a kind of edit, such as `"typing"`.
///
/// [`UndoStack::record`] adds an entry for each edit. [`UndoStack::record_grouped`] lets a run
/// of edits share one entry. An edit of the run's group that comes less than the group delay
/// after the edit before it replaces the current entry instead of adding one. Any other edit,
/// an undo, a redo, a seal or a reset ends the run.
///
/// ```
/// use ui_behaviors::UndoStack;
///
/// let mut notes = UndoStack::new("");
/// notes.record_grouped("h", "typing", 0.0);
/// notes.record_grouped("hi", "typing", 0.1);
/// notes.record_grouped("hi there", "typing", 2.0);
///
/// assert_eq!(notes.undo(), Some(&"hi"));
/// assert_eq!(notes.undo(), Some(&""));
/// assert_eq!(notes.undo(), None);
/// assert_eq!(notes.redo(), Some(&"hi"));
/// ```
#[derive(Clone, Debug)]
pub struct UndoStack<T, G = &'static str> {
    past: VecDeque<T>,
    current: T,
    phase: Phase<T, G>,
    limit: usize,
    group_delay: f64,
}

#[derive(Clone, Debug)]
enum Phase<T, G> {
    Open { group: G, at: f64 },
    Sealed { future: Vec<T> },
}

impl<T, G: PartialEq> UndoStack<T, G> {
    /// A stack whose only entry is `initial`. It keeps 100 undo steps, with a group delay of
    /// 0.5 seconds.
    pub fn new(initial: T) -> Self {
        UndoStack {
            past: VecDeque::new(),
            current: initial,
            phase: Phase::Sealed { future: Vec::new() },
            limit: 100,
            group_delay: 0.5,
        }
    }

    /// Keeps at most `limit` undo steps, 100 by default. Older entries past the limit are
    /// dropped now, and an edit past it drops the oldest entry. With 0, the stack keeps only
    /// the current entry.
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self.trim();
        self
    }

    /// The pause that ends a run of grouped edits, 0.5 seconds by default. A grouped edit joins
    /// the run only when it comes less than `delay` after the edit before it.
    pub fn with_group_delay(mut self, delay: Duration) -> Self {
        self.group_delay = delay.as_secs_f64();
        self
    }

    /// The entry to show.
    pub fn current(&self) -> &T {
        &self.current
    }

    /// Adds `state` as an entry of its own and makes it current. The entries redo would step
    /// forward to are dropped, and an open run ends.
    pub fn record(&mut self, state: T) {
        self.push(state);
        self.phase = Phase::Sealed { future: Vec::new() };
    }

    /// Records `state` after an edit of `group` at `now`, in seconds on the host's clock, and
    /// leaves a run of `group` open. If a run of `group` is open and its last edit came less
    /// than the group delay before `now`, `state` replaces the current entry. Otherwise it adds
    /// an entry as [`UndoStack::record`] does.
    pub fn record_grouped(&mut self, state: T, group: G, now: f64) {
        let joins = matches!(
            &self.phase,
            Phase::Open { group: open, at } if *open == group && now - at < self.group_delay
        );
        match joins {
            true => self.current = state,
            false => self.push(state),
        }
        self.phase = Phase::Open { group, at: now };
    }

    /// Ends the open run, so the next grouped edit adds an entry. A host seals when the caret
    /// moves without an edit, for example.
    pub fn seal(&mut self) {
        if let Phase::Open { .. } = self.phase {
            self.phase = Phase::Sealed { future: Vec::new() };
        }
    }

    /// Steps back one entry and returns it, the state to show. `None` at the oldest entry. An
    /// open run ends either way.
    pub fn undo(&mut self) -> Option<&T> {
        let mut future = self.take_future();
        let newer = self
            .past
            .pop_back()
            .map(|older| mem::replace(&mut self.current, older));
        let stepped = newer.is_some();
        future.extend(newer);
        self.phase = Phase::Sealed { future };
        stepped.then_some(&self.current)
    }

    /// Steps forward one entry and returns it, the state to show. `None` at the newest entry.
    /// An open run ends either way.
    pub fn redo(&mut self) -> Option<&T> {
        let mut future = self.take_future();
        let older = future
            .pop()
            .map(|newer| mem::replace(&mut self.current, newer));
        let stepped = older.is_some();
        self.past.extend(older);
        self.phase = Phase::Sealed { future };
        stepped.then_some(&self.current)
    }

    /// Whether there is an older entry to step back to.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether there is a newer entry to step forward to.
    pub fn can_redo(&self) -> bool {
        matches!(&self.phase, Phase::Sealed { future } if !future.is_empty())
    }

    /// Changes every entry in place with `update`, oldest first. It adds no entry and leaves an
    /// open run open, as when a tag's new name must show at every step.
    pub fn rewrite(&mut self, update: impl FnMut(&mut T)) {
        let future: &mut [T] = match &mut self.phase {
            Phase::Open { .. } => &mut [],
            Phase::Sealed { future } => future.as_mut_slice(),
        };
        self.past
            .iter_mut()
            .chain([&mut self.current])
            .chain(future.iter_mut().rev())
            .for_each(update);
    }

    /// Starts over with `state` as the only entry, as when the app sets the value from outside.
    pub fn reset(&mut self, state: T) {
        self.past.clear();
        self.current = state;
        self.phase = Phase::Sealed { future: Vec::new() };
    }

    fn push(&mut self, state: T) {
        self.past.push_back(mem::replace(&mut self.current, state));
        self.trim();
    }

    fn trim(&mut self) {
        let excess = self.past.len().saturating_sub(self.limit);
        self.past.drain(..excess);
    }

    fn take_future(&mut self) -> Vec<T> {
        match mem::replace(&mut self.phase, Phase::Sealed { future: Vec::new() }) {
            Phase::Open { .. } => Vec::new(),
            Phase::Sealed { future } => future,
        }
    }
}
