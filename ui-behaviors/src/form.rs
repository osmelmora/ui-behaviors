//! When a form's errors show, and where focus goes when a submit is refused.
//!
//! The app owns its values and its rules. For each field it says what is wrong now, as a
//! [`Problem`], which also says when a person may see it. [`Form`] keeps whether a submit was
//! refused, so [`Form::shown`] gives the words to show, and [`Form::submit`] gives the first
//! field in error, for focus to go to.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::form::{Form, Problem, Submit};
//!
//! let name = Some(Problem::OnSubmit("Enter your name.".into()));
//! let mut form = Form::new();
//! // An empty name is no error yet: nobody had the chance to fill it in.
//! assert_eq!(form.shown(name.as_ref()), None);
//!
//! // A submit is refused, and focus goes to the first field in error.
//! let refused = form.submit([("email", None), ("name", name.as_ref())]);
//! assert_eq!(refused, Submit::Refused { focus: "name" });
//! assert_eq!(form.shown(name.as_ref()), Some("Enter your name."));
//!
//! // With every field right, the submit goes ahead.
//! assert_eq!(form.submit([("email", None), ("name", None)]), Submit::Accepted);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - There is no browser to validate a value, so the app hands in the problem and its words. An
//!   error has no `match`, which picks a message by the browser's reason.
//! - One refused submit reveals every field's problems, for good or until [`Form::reset`]. vercel
//!   reveals only the fields that submit found invalid, so a field that was right then, and is
//!   emptied later, shows nothing until the next submit. Here it shows its error at once.
//! - vercel's `invalid` option, for a rule of the app's or a server's answer, is
//!   [`Problem::Now`].
//! - An error that goes and comes back with the same words stays quiet until the next submit
//!   ([`Form::is_quiet`]). vercel reads it again.

/// What is wrong with a field's value, in the words a person reads, and when they may read them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Shows at once: a server's answer, or a rule worth checking while a person types.
    Now(String),
    /// Shows once a submit was refused: a required field that is still empty.
    OnSubmit(String),
}

impl Problem {
    fn words(&self) -> &str {
        match self {
            Problem::Now(words) | Problem::OnSubmit(words) => words,
        }
    }
}

/// What a submit does. Carry it out.
#[must_use = "send the form, or move focus to the field in error"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submit<K> {
    /// No field has a problem: send the form.
    Accepted,
    /// A field has a problem: send nothing.
    Refused {
        /// The first field in error, which takes focus.
        focus: K,
    },
}

/// Whether a form's errors show yet, over the keys `K` of its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form<K> {
    /// A submit was refused, so every problem shows.
    revealed: bool,
    /// What the last submit found wrong.
    found: Vec<(K, String)>,
}

impl<K> Default for Form<K> {
    fn default() -> Self {
        Form {
            revealed: false,
            found: Vec::new(),
        }
    }
}

impl<K: Clone + Eq> Form<K> {
    /// A form nobody submitted yet.
    pub fn new() -> Self {
        Form::default()
    }

    /// A person submits the form, whose `fields` are in reading order, each with what is wrong
    /// with it now. Pass `None` for a disabled field. A refused submit reveals every problem. Call
    /// it again when a server answers with one.
    pub fn submit<'a>(
        &mut self,
        fields: impl IntoIterator<Item = (K, Option<&'a Problem>)>,
    ) -> Submit<K> {
        self.found = fields
            .into_iter()
            .filter_map(|(key, problem)| Some((key, problem?.words().to_owned())))
            .collect();
        match self.found.first() {
            None => Submit::Accepted,
            Some((first, _)) => {
                self.revealed = true;
                Submit::Refused {
                    focus: first.clone(),
                }
            }
        }
    }

    /// The form starts over, as after the app cleared its values: a problem that waits for a
    /// submit is hidden again.
    pub fn reset(&mut self) {
        *self = Form::new();
    }

    /// The words to show for a field's `problem`, `None` while it has none or it waits for a
    /// submit.
    pub fn shown<'a>(&self, problem: Option<&'a Problem>) -> Option<&'a str> {
        match problem? {
            Problem::Now(words) => Some(words),
            Problem::OnSubmit(words) => self.revealed.then_some(words.as_str()),
        }
    }

    /// Whether the error `shown` on field `key` is one the last submit found, word for word, so a
    /// screen reader doesn't announce it: focus goes to the first field in error, which reads
    /// its own, and each other field reads its error when a person gets there. Other words came
    /// later, while the person stayed put, and are announced.
    pub fn is_quiet(&self, key: &K, shown: &str) -> bool {
        self.found
            .iter()
            .any(|(found, words)| found == key && words == shown)
    }
}
