//! The rules match Rune core's type-select (`runtime/input/focus.rs`, `focus_machine.rs`), so a
//! native listbox and a virtual one find the same row for the same keys:
//! a query lives while `now - last <= timeout` and expires once `now - last > timeout`.

use std::time::Duration;

use crate::Collection;
use crate::nav::{self, Disabled};

/// Whether text typed in a listbox or a tree moves to a row whose label starts with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypeaheadPolicy {
    /// Typed text is not the widget's.
    Off,
    /// Lowercase prefix matching; the query starts over `timeout` after the last character.
    Prefix {
        /// How long the query lives after its last character.
        timeout: Duration,
    },
}

const PAUSE: Duration = Duration::from_secs(1);

impl Default for TypeaheadPolicy {
    /// One second: Rune core's type-select pause.
    fn default() -> Self {
        TypeaheadPolicy::Prefix { timeout: PAUSE }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typeahead {
    timeout: f64,
    query: String,
    last: f64,
}

impl Default for Typeahead {
    fn default() -> Self {
        Typeahead::prefix(PAUSE)
    }
}

impl Typeahead {
    pub(crate) fn new(policy: TypeaheadPolicy) -> Option<Self> {
        match policy {
            TypeaheadPolicy::Off => None,
            TypeaheadPolicy::Prefix { timeout } => Some(Typeahead::prefix(timeout)),
        }
    }

    fn prefix(timeout: Duration) -> Self {
        Typeahead {
            timeout: timeout.as_secs_f64(),
            query: String::new(),
            last: 0.0,
        }
    }

    fn live(&self, now: f64) -> bool {
        !self.query.is_empty() && now - self.last <= self.timeout
    }

    pub(crate) fn query(&self, now: f64) -> &str {
        if self.live(now) { &self.query } else { "" }
    }

    pub(crate) fn push(&mut self, text: &str, now: f64) -> &str {
        if !self.live(now) {
            self.query.clear();
        }
        self.query.push_str(&text.to_lowercase());
        self.last = now;
        &self.query
    }

    pub(crate) fn clear(&mut self) -> bool {
        let had = !self.query.is_empty();
        self.query.clear();
        had
    }

    pub(crate) fn tick(&mut self, now: f64) -> bool {
        !self.query.is_empty() && !self.live(now) && self.clear()
    }

    pub(crate) fn expires(&self) -> Option<f64> {
        (!self.query.is_empty()).then_some(self.last + self.timeout)
    }
}

/// The enabled row `query` picks, by lowercase label prefix.
///
/// A query of one repeated character (`"b"`, `"bbb"`) cycles: the next enabled row after `from`
/// whose label starts with that character, wrapping, with `from` itself checked last. Any other
/// query picks the first enabled row from the top whose label starts with it. `None` when
/// nothing matches.
pub fn search<C: Collection + ?Sized>(rows: &C, query: &str, from: Option<usize>) -> Option<usize> {
    find(rows, query, from, Disabled::Skip)
}

pub(crate) fn find<C: Collection + ?Sized>(
    rows: &C,
    query: &str,
    from: Option<usize>,
    disabled: Disabled,
) -> Option<usize> {
    let query = query.to_lowercase();
    let first = query.chars().next()?;
    let n = rows.len();
    let cycle = query.chars().all(|c| c == first);
    let start = if cycle { from.map_or(0, |i| i + 1) } else { 0 };
    let mut buf = [0; 4];
    let prefix: &str = if cycle {
        first.encode_utf8(&mut buf)
    } else {
        &query
    };
    (0..n)
        .map(|k| (start + k) % n)
        .filter(|&i| nav::takes(disabled, rows, i))
        .find(|&i| rows.label(i).to_lowercase().starts_with(prefix))
}
