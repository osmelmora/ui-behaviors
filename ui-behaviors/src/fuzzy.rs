//! Fuzzy matching of typed text against a label, for filtering and ranking a list as the user
//! types. [`score`] says how well a label matches, and [`ranges`] says which parts of it
//! matched, for highlighting them.
//!
//! A match is, from best to worst: the whole label, a prefix, a word that starts with the
//! text, the text anywhere else, then the text's characters in order. Among prefixes, among
//! words and among other places, a shorter label scores higher, so "se" ranks "Settings" above
//! "Search emoji". Characters in order score more at the start of a word and right after the
//! previous one, so "gp" ranks "Git push" above "Grep". A word starts at the label's start or
//! after a space or one of ``-_/.:,()[]@#``.
//!
//! Case is ignored by `char::to_lowercase`, as [`Filter::Contains`] ignores it, so every label
//! that filter lists matches here too. Spaces around the text and the label are ignored. A space
//! inside the text counts where the text appears whole, and only separates words for the
//! characters-in-order match, so "git ps" finds "git push".
//!
//! Each call takes O(text × label) time in characters.
//!
//! The rules follow vercel's `fuzzyScore` and `matchRanges(text, query, "fuzzy")` in
//! `packages/core/src/foundation/text`. These choices differ:
//!
//! - Accents count, so "ecl" does not match "Éclair". Vercel folds case and accents the way the
//!   user's language does, through `Intl.Collator`. This crate has no collation tables. An app
//!   that wants accents folded filters with [`Filter::Custom`].
//! - `İ` lowercases to two characters, `i` and a combining dot above, as `char::to_lowercase`
//!   has it. Vercel folds it to `i`.
//! - Lengths and runs count characters, where vercel counts UTF-16 units. An emoji counts once,
//!   and the character right after it continues a run.
//! - [`ranges`] are byte ranges on character boundaries. Vercel's are UTF-16 indexes, and one
//!   can end inside an emoji.
//! - The spaces trimmed are those `str::trim` removes. JavaScript's `trim` also removes U+FEFF
//!   and keeps U+0085.
//! - Only the label is scored. Vercel's filter also scores an item's keywords, at 0.95 of their
//!   score, and the [`command`](crate::command) list does so from its rows' keywords.
//!
//! [`Filter::Contains`]: crate::combobox::Filter::Contains
//! [`Filter::Custom`]: crate::combobox::Filter::Custom

use std::iter;
use std::ops::Range;

const WORD_ENDS: [char; 13] = [
    ' ', '-', '_', '/', '.', ':', ',', '(', ')', '[', ']', '@', '#',
];

/// How well `label` matches `query`. The same text scores 1 and a weaker match less, and a
/// label that does not hold the query's characters in order gives `None`. Every score is above
/// 0. A query that is empty or only spaces matches every label with 1.
pub fn score(label: &str, query: &str) -> Option<f64> {
    let needle = lowercase(query.trim());
    if needle.is_empty() {
        return Some(1.0);
    }
    let haystack = lowercase(label.trim());
    if haystack == needle {
        return Some(1.0);
    }
    let coverage = || 0.09 * needle.len() as f64 / haystack.len() as f64;
    let mut found = occurrences(&haystack, &needle);
    match found.next() {
        Some(0) => Some(0.9 + coverage()),
        Some(first) => {
            let at_a_word = iter::once(first)
                .chain(found)
                .any(|at| starts_word(&haystack, at));
            let base = if at_a_word { 0.75 } else { 0.6 };
            Some(base + coverage())
        }
        None => {
            let letters = in_order(&haystack, &needle)?;
            let word_starts = letters.iter().filter(|&&at| starts_word(&haystack, at));
            let runs = letters.windows(2).filter(|pair| pair[1] == pair[0] + 1);
            let bonus = word_starts.count() + runs.count();
            Some(0.1 + 0.4 * bonus as f64 / (2 * letters.len()) as f64)
        }
    }
}

/// The parts of `label` to mark for `query`, as byte ranges in order on character boundaries,
/// with neighbors joined. Where the query appears whole, it is one range, at the first place it
/// starts a word, else at the first place it appears. Otherwise each of its characters but
/// spaces is marked where it first appears after the one before. Empty when the label does not
/// match or the query is empty or only spaces.
///
/// [`score`] trims the label and `ranges` does not, as in vercel, so the two can pick different
/// places. For `"\tfoo foo"` and `"foo"`, `score` counts a prefix and `ranges` marks the second
/// `foo`.
pub fn ranges(label: &str, query: &str) -> Vec<Range<usize>> {
    marked(label, query, |haystack, needle| {
        let mut found = occurrences(haystack, needle);
        match found.next() {
            Some(first) => {
                let start = iter::once(first)
                    .chain(found)
                    .find(|&at| starts_word(haystack, at))
                    .unwrap_or(first);
                (start..start + needle.len()).collect()
            }
            None => in_order(haystack, needle).unwrap_or_default(),
        }
    })
}

pub(crate) fn contained(label: &str, query: &str) -> Vec<Range<usize>> {
    marked(label, query, |haystack, needle| {
        let first = occurrences(haystack, needle).next();
        first.map_or_else(Vec::new, |start| (start..start + needle.len()).collect())
    })
}

fn marked(
    label: &str,
    query: &str,
    pick: impl FnOnce(&[char], &[char]) -> Vec<usize>,
) -> Vec<Range<usize>> {
    let needle = lowercase(query.trim());
    if needle.is_empty() {
        return Vec::new();
    }
    let (haystack, label_bytes_of): (Vec<char>, Vec<Range<usize>>) = fold(label).unzip();
    let picked = pick(&haystack, &needle);
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for span in picked.into_iter().map(|at| label_bytes_of[at].clone()) {
        match ranges.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => ranges.push(span),
        }
    }
    ranges
}

fn fold(text: &str) -> impl Iterator<Item = (char, Range<usize>)> + '_ {
    text.char_indices().flat_map(|(at, c)| {
        let bytes = at..at + c.len_utf8();
        c.to_lowercase().map(move |lower| (lower, bytes.clone()))
    })
}

fn lowercase(text: &str) -> Vec<char> {
    fold(text).map(|(c, _)| c).collect()
}

fn occurrences<'a>(haystack: &'a [char], needle: &'a [char]) -> impl Iterator<Item = usize> + 'a {
    (0..haystack.len()).filter(move |&at| haystack[at..].starts_with(needle))
}

fn in_order(haystack: &[char], needle: &[char]) -> Option<Vec<usize>> {
    let mut from = 0;
    needle
        .iter()
        .filter(|&&c| c != ' ')
        .map(|&c| {
            let at = from + haystack[from..].iter().position(|&h| h == c)?;
            from = at + 1;
            Some(at)
        })
        .collect()
}

fn starts_word(text: &[char], at: usize) -> bool {
    at == 0 || WORD_ENDS.contains(&text[at - 1])
}
