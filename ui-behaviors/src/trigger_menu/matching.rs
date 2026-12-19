use std::ops::Range;

use super::{Boundary, Match, QueryChars, Spaces, Trigger};
use crate::async_options::javascript_space;

/// A match [`find_match`] found, with the trigger that matched and where its query starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The index of the trigger that matched, in the list passed in.
    pub trigger: usize,
    /// The trigger, its query and their range.
    pub matched: Match,
    /// Where the query starts, right after the trigger as typed. A full-width trigger is three
    /// bytes where its ASCII form is one, so this is not always `start` plus the trigger's
    /// length.
    pub query_start: usize,
}

/// The trigger match that ends where `before` ends, the caret, or `None`. `before` is the text
/// before the caret and `offset` the byte where it starts in the field, so every offset in the
/// result is `offset` plus a byte offset into `before`, on a `char` boundary.
///
/// The scan goes back from the caret one `char` at a time, so the nearest trigger wins, and
/// stops at the first `char` no trigger contains, no query may contain and that is not a space
/// a trigger with [`Spaces`] allows. It reads at most [`look_behind`] UTF-16 units. At each
/// `char` it tests each trigger in order. A trigger matches when the text there starts with it,
/// once each full-width form an input method commits (＠＃／＋：［) reads as its ASCII form,
/// when the text after it is a query [`valid_query`] accepts with the same forms read as
/// ASCII, and when the trigger's [`Boundary`] allows it there ([`at_boundary`]).
///
/// Costs O(look_behind × triggers × the longest trigger) `char` reads, plus a copy of the
/// query it returns. Each `char` in the window is tested once against each trigger's query
/// `char`s.
pub fn find_match<K>(before: &str, offset: usize, triggers: &[Trigger<K>]) -> Option<Found> {
    if triggers.is_empty() {
        return None;
    }
    let limit = look_behind(triggers);
    let lengths: Vec<usize> = (triggers.iter())
        .map(|trigger| trigger.text.chars().count())
        .collect();
    let mut tails = Tails::new(before.ends_with(' '), triggers.len());
    let mut accepted = vec![false; triggers.len()];
    let mut units = 0;
    for (index, c) in before.char_indices().rev() {
        units += c.len_utf16();
        if units > limit {
            break;
        }
        let c = full_width_to_ascii(c);
        for (accepts, trigger) in accepted.iter_mut().zip(triggers) {
            *accepts = trigger.query_chars.accepts(c);
        }
        let scanned = tails.push(c, &accepted);
        for (rule, trigger) in triggers.iter().enumerate() {
            let Some(typed) = typed_trigger_len(&before[index..], &trigger.text) else {
                continue;
            };
            if tails.valid(scanned - lengths[rule], rule, trigger)
                && at_boundary(before, index, offset, trigger.boundary)
            {
                return Some(Found {
                    trigger: rule,
                    matched: Match {
                        trigger: trigger.text.clone(),
                        start: offset + index,
                        end: offset + before.len(),
                        query: before[index + typed..].to_owned(),
                    },
                    query_start: offset + index + typed,
                });
            }
        }
        let continues = triggers.iter().zip(&accepted).any(|(trigger, &accepts)| {
            trigger.text.contains(c)
                || (c == ' ' && spaces_allowed(trigger.spaces))
                || trigger.query_chars.continues_scan(c, accepts)
        });
        if !continues {
            break;
        }
    }
    None
}

/// What [`find_match`] knows of the text between each `char` it scanned and the caret, read as
/// a query: `tails[n]` is the last `n` `char`s. A rule that a longer text breaks once stays
/// broken, so it keeps the shortest length that breaks it.
struct Tails {
    tails: Vec<Tail>,
    ends_in_space: bool,
    double_space_from: Option<usize>,
    line_break_from: Option<usize>,
    rejected_from: Vec<Option<usize>>,
}

#[derive(Clone, Copy, Default)]
struct Tail {
    units: usize,
    spaces: usize,
    first: Option<char>,
}

impl Tails {
    fn new(ends_in_space: bool, triggers: usize) -> Self {
        Tails {
            tails: vec![Tail::default()],
            ends_in_space,
            double_space_from: None,
            line_break_from: None,
            rejected_from: vec![None; triggers],
        }
    }

    /// Adds `c` before the text read so far. `accepted` says which triggers' query `char`s
    /// hold `c`. Returns how many `char`s are read.
    fn push(&mut self, c: char, accepted: &[bool]) -> usize {
        let read = self.tails.len();
        let after = self.tails[read - 1];
        let space = c == ' ';
        if space && after.first == Some(' ') {
            self.double_space_from.get_or_insert(read);
        }
        if c == '\n' {
            self.line_break_from.get_or_insert(read);
        }
        for (rejected, &accepts) in self.rejected_from.iter_mut().zip(accepted) {
            if !space && !accepts {
                rejected.get_or_insert(read);
            }
        }
        self.tails.push(Tail {
            units: after.units + c.len_utf16(),
            spaces: after.spaces + usize::from(space),
            first: Some(c),
        });
        read
    }

    /// Whether the last `chars` `char`s are a query `trigger` accepts, as [`valid_query`]
    /// decides.
    fn valid<K>(&self, chars: usize, rule: usize, trigger: &Trigger<K>) -> bool {
        let tail = self.tails[chars];
        let shorter = |from: Option<usize>| from.is_none_or(|from| chars < from);
        let spaces_ok =
            tail.spaces == 0 || (spaces_allowed(trigger.spaces) && shorter(self.double_space_from));
        let words_ok = match trigger.spaces {
            Spaces::Words(most) => within_words(tail.spaces, chars > 0 && self.ends_in_space, most),
            _ => true,
        };
        tail.units <= trigger.max_length
            && !tail.first.is_some_and(javascript_space)
            && shorter(self.line_break_from)
            && shorter(self.rejected_from[rule])
            && spaces_ok
            && words_ok
    }
}

/// Whether `query`, the text after a trigger, is a query `trigger` accepts, as vercel's
/// `isValidQuery`:
///
/// - It is at most [`Trigger::max_length`] UTF-16 code units long.
/// - It starts with no space JavaScript's `\s` matches and holds no line break.
/// - Every `char` but a space is one [`Trigger::query_chars`] accepts.
/// - A space needs [`Trigger::spaces`], and two spaces in a row end it.
/// - With [`Spaces::Words`], the words, not counting a trailing space, are at most that many.
///
/// Costs O(query) `char` reads.
pub fn valid_query<K>(query: &str, trigger: &Trigger<K>) -> bool {
    valid_chars(query.chars(), trigger)
}

/// Whether a trigger at byte `index` of `text`, which starts at byte `offset` of the field, is
/// where `boundary` allows, as vercel's `isAtBoundary`. [`Boundary::Anywhere`] and the field's
/// first byte always are, and [`Boundary::Start`] nowhere else. The `char` before the trigger
/// decides the rest. [`Boundary::Line`] needs a line break, and [`Boundary::Word`] a space
/// JavaScript's `\s` matches or an opener (`(`, `[`, `{`, `"`, `'`, or U+FFFC or NUL, which a
/// host writes in a token's place). A full-width ［ reads as `[`. At `index` 0 the `char`
/// before is outside `text`, so it is unknown and no boundary.
pub fn at_boundary(text: &str, index: usize, offset: usize, boundary: Boundary) -> bool {
    if boundary == Boundary::Anywhere || offset + index == 0 {
        return true;
    }
    if boundary == Boundary::Start {
        return false;
    }
    let Some(before) = text[..index].chars().next_back().map(full_width_to_ascii) else {
        return false;
    };
    match boundary {
        Boundary::Line => before == '\n',
        _ => {
            javascript_space(before)
                || matches!(before, '(' | '[' | '{' | '"' | '\'' | '\u{FFFC}' | '\0')
        }
    }
}

/// How many UTF-16 code units before the caret matching reads, as vercel's `lookBehind`. It is
/// the longest [`Trigger::max_length`] plus its trigger's length, and one more for the `char`
/// a boundary checks. Code units, as in vercel, so a query of emoji reaches the
/// same length in both.
pub fn look_behind<K>(triggers: &[Trigger<K>]) -> usize {
    let longest = triggers.iter().map(|trigger| {
        let units = trigger.text.encode_utf16().count();
        trigger.max_length.saturating_add(units)
    });
    longest.max().unwrap_or(0).saturating_add(1)
}

pub(super) fn window_start(text: &str, caret: usize, utf16_limit: usize) -> usize {
    let mut units = 0;
    let mut start = caret;
    for (index, c) in text[..caret].char_indices().rev() {
        units += c.len_utf16();
        if units > utf16_limit {
            break;
        }
        start = index;
    }
    start
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dismissed {
    pub(super) trigger: String,
    pub(super) start: usize,
    pub(super) trigger_end: usize,
}

pub(super) fn map_dismissed(
    dismissed: Dismissed,
    range: &Range<usize>,
    inserted: usize,
) -> Option<Dismissed> {
    if range.end <= dismissed.start {
        let moved = |at: usize| at - (range.end - range.start) + inserted;
        return Some(Dismissed {
            start: moved(dismissed.start),
            trigger_end: moved(dismissed.trigger_end),
            ..dismissed
        });
    }
    if range.start < dismissed.trigger_end {
        return None;
    }
    Some(dismissed)
}

pub(super) fn full_width_to_ascii(c: char) -> char {
    match c {
        '＠' => '@',
        '＃' => '#',
        '／' => '/',
        '＋' => '+',
        '：' => ':',
        '［' => '[',
        c => c,
    }
}

fn typed_trigger_len(text: &str, trigger: &str) -> Option<usize> {
    if trigger.is_empty() {
        return None;
    }
    let mut typed = text.chars();
    let mut len = 0;
    for wanted in trigger.chars() {
        let c = typed.next()?;
        if full_width_to_ascii(c) != wanted {
            return None;
        }
        len += c.len_utf8();
    }
    Some(len)
}

fn spaces_allowed(spaces: Spaces) -> bool {
    match spaces {
        Spaces::No => false,
        Spaces::Yes => true,
        Spaces::Words(words) => words > 0,
    }
}

fn valid_chars<K>(query: impl Iterator<Item = char> + Clone, trigger: &Trigger<K>) -> bool {
    let units: usize = query.clone().map(char::len_utf16).sum();
    if units > trigger.max_length {
        return false;
    }
    let mut chars = query.clone();
    if chars.next().is_some_and(javascript_space) || query.clone().any(|c| c == '\n') {
        return false;
    }
    let allowed = spaces_allowed(trigger.spaces);
    let mut spaces = 0;
    let mut previous = None;
    for c in query {
        if c == ' ' {
            if !allowed || previous == Some(' ') {
                return false;
            }
            spaces += 1;
        } else if !trigger.query_chars.accepts(c) {
            return false;
        }
        previous = Some(c);
    }
    match trigger.spaces {
        Spaces::Words(most) => within_words(spaces, previous == Some(' '), most),
        _ => true,
    }
}

fn within_words(spaces: usize, trailing_space: bool, most: usize) -> bool {
    1 + spaces - usize::from(trailing_space) <= most
}

impl QueryChars {
    /// Whether a query may hold `c`. Never U+FFFC or NUL, which a host writes in a token's
    /// place.
    pub fn accepts(self, c: char) -> bool {
        !matches!(c, '\u{FFFC}' | '\0')
            && match self {
                QueryChars::Default => default_query_char(c),
                QueryChars::Custom(accepts) => accepts(c),
            }
    }

    /// Vercel's scan reads UTF-16 code units, and its default pattern matches neither half of a
    /// pair, so a `char` outside the Basic Multilingual Plane stops the scan there.
    fn continues_scan(self, c: char, accepted: bool) -> bool {
        match self {
            QueryChars::Default => c.len_utf16() == 1 && accepted,
            QueryChars::Custom(_) => accepted,
        }
    }
}

fn default_query_char(c: char) -> bool {
    matches!(c, '_' | '-' | '.')
        || (c.is_alphanumeric() && !within(&ALPHABETIC_SYMBOLS, c))
        || within(&MARKS_OUTSIDE_ALPHABETIC, c)
}

fn within(table: &[(u32, u32)], c: char) -> bool {
    let c = u32::from(c);
    let after = table.partition_point(|&(first, _)| first <= c);
    after > 0 && c <= table[after - 1].1
}

const ALPHABETIC_SYMBOLS: [(u32, u32); 4] = [
    (0x24B6, 0x24E9),
    (0x1F130, 0x1F149),
    (0x1F150, 0x1F169),
    (0x1F170, 0x1F189),
];

#[rustfmt::skip]
const MARKS_OUTSIDE_ALPHABETIC: [(u32, u32); 183] = [
    (0x300, 0x344), (0x346, 0x362), (0x483, 0x489), (0x591, 0x5AF), (0x658, 0x658), (0x6DF, 0x6E0),
    (0x6EA, 0x6EC), (0x740, 0x74A), (0x7EB, 0x7F3), (0x7FD, 0x7FD), (0x818, 0x819), (0x82D, 0x82D),
    (0x859, 0x85B), (0x898, 0x89F), (0x8CA, 0x8D3), (0x8E0, 0x8E1), (0x8EA, 0x8EF), (0x93C, 0x93C),
    (0x94D, 0x94D), (0x951, 0x954), (0x9BC, 0x9BC), (0x9CD, 0x9CD), (0x9FE, 0x9FE), (0xA3C, 0xA3C),
    (0xA4D, 0xA4D), (0xABC, 0xABC), (0xACD, 0xACD), (0xAFD, 0xAFF), (0xB3C, 0xB3C), (0xB4D, 0xB4D),
    (0xB55, 0xB55), (0xBCD, 0xBCD), (0xC3C, 0xC3C), (0xC4D, 0xC4D), (0xCBC, 0xCBC), (0xCCD, 0xCCD),
    (0xD3B, 0xD3C), (0xD4D, 0xD4D), (0xDCA, 0xDCA), (0xE47, 0xE4C), (0xE4E, 0xE4E), (0xEBA, 0xEBA),
    (0xEC8, 0xECC), (0xECE, 0xECE), (0xF18, 0xF19), (0xF35, 0xF35), (0xF37, 0xF37), (0xF39, 0xF39),
    (0xF3E, 0xF3F), (0xF84, 0xF84), (0xF86, 0xF87), (0xFC6, 0xFC6), (0x1037, 0x1037),
    (0x1039, 0x103A), (0x135D, 0x135F), (0x1714, 0x1715), (0x1734, 0x1734), (0x17B4, 0x17B5),
    (0x17C9, 0x17D3), (0x17DD, 0x17DD), (0x180B, 0x180D), (0x180F, 0x180F), (0x1939, 0x193B),
    (0x1A60, 0x1A60), (0x1A75, 0x1A7C), (0x1A7F, 0x1A7F), (0x1AB0, 0x1ABE), (0x1AC1, 0x1ACB),
    (0x1ACF, 0x1ADD), (0x1AE0, 0x1AEB), (0x1B34, 0x1B34), (0x1B44, 0x1B44), (0x1B6B, 0x1B73),
    (0x1BAA, 0x1BAB), (0x1BE6, 0x1BE6), (0x1BF2, 0x1BF3), (0x1C37, 0x1C37), (0x1CD0, 0x1CD2),
    (0x1CD4, 0x1CE8), (0x1CED, 0x1CED), (0x1CF4, 0x1CF4), (0x1CF7, 0x1CF9), (0x1DC0, 0x1DD2),
    (0x1DF5, 0x1DFF), (0x20D0, 0x20F0), (0x2CEF, 0x2CF1), (0x2D7F, 0x2D7F), (0x302A, 0x302F),
    (0x3099, 0x309A), (0xA66F, 0xA672), (0xA67C, 0xA67D), (0xA6F0, 0xA6F1), (0xA806, 0xA806),
    (0xA82C, 0xA82C), (0xA8C4, 0xA8C4), (0xA8E0, 0xA8F1), (0xA92B, 0xA92D), (0xA953, 0xA953),
    (0xA9B3, 0xA9B3), (0xA9C0, 0xA9C0), (0xAABF, 0xAABF), (0xAAC1, 0xAAC1), (0xAAF6, 0xAAF6),
    (0xABEC, 0xABED), (0xFE00, 0xFE0F), (0xFE20, 0xFE2F), (0x101FD, 0x101FD), (0x102E0, 0x102E0),
    (0x10A38, 0x10A3A), (0x10A3F, 0x10A3F), (0x10AE5, 0x10AE6), (0x10D6A, 0x10D6D),
    (0x10EFD, 0x10EFF), (0x10F46, 0x10F50), (0x10F82, 0x10F85), (0x11046, 0x11046),
    (0x11070, 0x11070), (0x1107F, 0x1107F), (0x110B9, 0x110BA), (0x11133, 0x11134),
    (0x11173, 0x11173), (0x111C0, 0x111C0), (0x111C9, 0x111CC), (0x11235, 0x11236),
    (0x112E9, 0x112EA), (0x1133B, 0x1133C), (0x1134D, 0x1134D), (0x11366, 0x1136C),
    (0x11370, 0x11374), (0x113CE, 0x113D0), (0x113D2, 0x113D2), (0x113E1, 0x113E2),
    (0x11442, 0x11442), (0x11446, 0x11446), (0x1145E, 0x1145E), (0x114C2, 0x114C3),
    (0x115BF, 0x115C0), (0x1163F, 0x1163F), (0x116B6, 0x116B7), (0x1172B, 0x1172B),
    (0x11839, 0x1183A), (0x1193D, 0x1193E), (0x11943, 0x11943), (0x119E0, 0x119E0),
    (0x11A33, 0x11A34), (0x11A47, 0x11A47), (0x11A98, 0x11A99), (0x11C3F, 0x11C3F),
    (0x11D42, 0x11D42), (0x11D44, 0x11D45), (0x11D97, 0x11D97), (0x11F41, 0x11F42),
    (0x11F5A, 0x11F5A), (0x13440, 0x13440), (0x13447, 0x13455), (0x1612F, 0x1612F),
    (0x16AF0, 0x16AF4), (0x16B30, 0x16B36), (0x16FE4, 0x16FE4), (0x1BC9D, 0x1BC9D),
    (0x1CF00, 0x1CF2D), (0x1CF30, 0x1CF46), (0x1D165, 0x1D169), (0x1D16D, 0x1D172),
    (0x1D17B, 0x1D182), (0x1D185, 0x1D18B), (0x1D1AA, 0x1D1AD), (0x1D242, 0x1D244),
    (0x1DA00, 0x1DA36), (0x1DA3B, 0x1DA6C), (0x1DA75, 0x1DA75), (0x1DA84, 0x1DA84),
    (0x1DA9B, 0x1DA9F), (0x1DAA1, 0x1DAAF), (0x1E130, 0x1E136), (0x1E2AE, 0x1E2AE),
    (0x1E2EC, 0x1E2EF), (0x1E4EC, 0x1E4EF), (0x1E5EE, 0x1E5EF), (0x1E8D0, 0x1E8D6),
    (0x1E944, 0x1E946), (0x1E948, 0x1E94A), (0xE0100, 0xE01EF),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trigger_menu::Items;

    fn rule(text: &str) -> Trigger<&'static str> {
        Trigger::new(text, Items::Data(Vec::new()))
    }

    fn mention() -> Trigger<&'static str> {
        rule("@")
    }

    fn command() -> Trigger<&'static str> {
        Trigger {
            boundary: Boundary::Start,
            ..rule("/")
        }
    }

    fn found(text: &str, triggers: &[Trigger<&'static str>], offset: usize) -> Option<String> {
        let found = find_match(text, offset, triggers)?;
        let m = found.matched;
        Some(format!("{}{}@{}", m.trigger, m.query, m.start))
    }

    fn at(text: &str) -> Option<String> {
        found(text, &[mention()], 0)
    }

    #[test]
    fn matches_the_trigger_before_the_caret() {
        let cases = [
            ("@", "@@0"),
            ("@al", "@al@0"),
            ("hi @al", "@al@3"),
            ("hi @José", "@José@3"),
            ("hi @山田", "@山田@3"),
            ("@mañana", "@mañana@0"),
            ("(@al", "@al@1"),
            ("[@al", "@al@1"),
            ("\"@al", "@al@1"),
            ("\u{FFFC}@al", "@al@3"),
            ("line\n@al", "@al@5"),
            ("a.b-c_d @x.y-z_w", "@x.y-z_w@8"),
        ];
        for (text, expected) in cases {
            assert_eq!(at(text).as_deref(), Some(expected), "{text:?}");
        }
    }

    #[test]
    fn matches_nothing_for_text_that_is_no_query() {
        for text in ["mail@al", "@ al", "@al ", "@al\n", "@a!b", "hello", ""] {
            assert_eq!(at(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_nearest_trigger_before_the_caret_wins() {
        assert_eq!(at("@ann @bo").as_deref(), Some("@bo@5"));
    }

    #[test]
    fn a_full_width_trigger_matches_and_its_query_starts_three_bytes_on() {
        assert_eq!(at("＠al").as_deref(), Some("@al@0"));
        assert_eq!(found("x ／m", &[rule("/")], 0).as_deref(), Some("/m@2"));
        let full = find_match("＠al", 0, &[mention()]).unwrap();
        assert_eq!(
            (full.matched.start, full.query_start, full.matched.end),
            (0, 3, 5)
        );
    }

    #[test]
    fn boundary_start_matches_at_the_fields_first_byte_only() {
        assert_eq!(found("/mod", &[command()], 0).as_deref(), Some("/mod@0"));
        assert_eq!(found(" /mod", &[command()], 0), None);
        assert_eq!(found("a /mod", &[command()], 0), None);
    }

    #[test]
    fn boundary_line_matches_at_the_start_of_any_line() {
        let line = Trigger {
            boundary: Boundary::Line,
            ..rule("/")
        };
        assert_eq!(
            found("one\n/x", std::slice::from_ref(&line), 0).as_deref(),
            Some("/x@4")
        );
        assert_eq!(found("one /x", &[line], 0), None);
    }

    #[test]
    fn boundary_anywhere_matches_mid_word() {
        let anywhere = Trigger {
            boundary: Boundary::Anywhere,
            ..mention()
        };
        assert_eq!(found("mail@al", &[anywhere], 0).as_deref(), Some("@al@4"));
    }

    #[test]
    fn spaces_allow_phrases_and_a_number_caps_the_words() {
        let phrases = Trigger {
            spaces: Spaces::Yes,
            ..mention()
        };
        let two = Trigger {
            spaces: Spaces::Words(2),
            ..mention()
        };
        let phrases = std::slice::from_ref(&phrases);
        let two = std::slice::from_ref(&two);
        assert_eq!(
            found("@next wed", phrases, 0).as_deref(),
            Some("@next wed@0")
        );
        assert_eq!(found("@next ", phrases, 0).as_deref(), Some("@next @0"));
        assert_eq!(found("@a  b", phrases, 0), None);
        assert_eq!(found("@a b", two, 0).as_deref(), Some("@a b@0"));
        assert_eq!(found("@a b ", two, 0).as_deref(), Some("@a b @0"));
        assert_eq!(found("@a b c", two, 0), None);
    }

    #[test]
    fn zero_words_takes_no_query_and_no_space() {
        let none = Trigger {
            spaces: Spaces::Words(0),
            ..mention()
        };
        assert!(!valid_query("", &none));
        assert!(!valid_query("a", &none));
    }

    #[test]
    fn a_multi_character_trigger_matches() {
        assert_eq!(
            found("see [[Page", &[rule("[[")], 0).as_deref(),
            Some("[[Page@4")
        );
    }

    #[test]
    fn triggers_with_pattern_characters_match_literally() {
        let lower = Trigger {
            query_chars: QueryChars::Custom(|c| c.is_ascii_lowercase()),
            ..rule("-")
        };
        assert_eq!(found("x ]a", &[rule("]")], 0).as_deref(), Some("]a@2"));
        assert_eq!(found("x -a", &[lower], 0).as_deref(), Some("-a@2"));
        assert_eq!(found("x .*a", &[rule(".*")], 0).as_deref(), Some(".*a@2"));
    }

    #[test]
    fn a_custom_predicate_tests_every_char_the_same() {
        let lower = Trigger {
            query_chars: QueryChars::Custom(|c| c.is_ascii_lowercase()),
            ..rule("#")
        };
        let lower = std::slice::from_ref(&lower);
        assert_eq!(found("#abc", lower, 0).as_deref(), Some("#abc@0"));
        assert_eq!(found("#abc", lower, 0).as_deref(), Some("#abc@0"));
    }

    #[test]
    fn max_length_ends_a_long_query_in_utf16_units() {
        let three = Trigger {
            max_length: 3,
            ..mention()
        };
        let three = std::slice::from_ref(&three);
        assert_eq!(found("@abcd", three, 0), None);
        assert_eq!(found("@abc", three, 0).as_deref(), Some("@abc@0"));
        assert_eq!(found("@ééé", three, 0).as_deref(), Some("@ééé@0"));
    }

    #[test]
    fn the_offset_says_where_the_text_starts_and_a_char_before_it_is_unknown() {
        assert_eq!(found(" @al", &[mention()], 10).as_deref(), Some("@al@11"));
        assert_eq!(found("@al", &[mention()], 10), None);
    }

    #[test]
    fn an_object_replacement_reads_as_a_token_and_ends_a_query() {
        assert_eq!(at("@al\u{FFFC}b"), None);
    }

    #[test]
    fn reports_which_trigger_matched() {
        let found = find_match("hi /x", 0, &[mention(), rule("/")]).unwrap();
        assert_eq!(found.trigger, 1);
    }

    #[test]
    fn an_empty_query_is_valid() {
        assert!(valid_query("", &mention()));
    }

    #[test]
    fn a_token_stand_in_ends_any_query_and_opens_a_word_boundary() {
        let any = Trigger {
            query_chars: QueryChars::Custom(|_| true),
            ..mention()
        };
        for text in ["@a\u{FFFC}", "@a\0", "@a\0\0", "@\0"] {
            assert_eq!(found(text, std::slice::from_ref(&any), 0), None, "{text:?}");
        }
        assert!(!valid_query("a\0", &any));
        assert!(at_boundary("\0@", 1, 0, Boundary::Word));
        assert_eq!(found("\0@a", &[any], 0).as_deref(), Some("@a@1"));
    }

    #[test]
    fn a_word_trigger_needs_a_space_or_an_opener_before_it() {
        assert!(at_boundary("a @", 2, 0, Boundary::Word));
        assert!(!at_boundary("a@", 1, 0, Boundary::Word));
        assert!(at_boundary("a\u{3000}@", 4, 0, Boundary::Word));
        assert!(at_boundary("a\u{FEFF}@", 4, 0, Boundary::Word));
        assert!(!at_boundary("a\u{85}@", 3, 0, Boundary::Word));
        assert!(at_boundary("［@", 3, 0, Boundary::Word));
    }

    #[test]
    fn look_behind_covers_the_longest_query_and_trigger_and_the_boundary_char() {
        let long = Trigger {
            max_length: 80,
            ..rule("[[")
        };
        assert_eq!(look_behind(&[mention(), long]), 83);
    }

    #[test]
    fn full_width_triggers_read_as_ascii() {
        let read: String = "＠＃／＋：［".chars().map(full_width_to_ascii).collect();
        assert_eq!(read, "@#/+:[");
    }

    #[test]
    fn the_default_query_chars_are_letters_numbers_marks_and_three_more() {
        for c in [
            'a', 'É', '山', '٣', 'Ⅻ', '½', '_', '-', '.', '\u{301}', '\u{E49}', '\u{94D}',
        ] {
            assert!(default_query_char(c), "{c:?}");
        }
        for c in [
            '!', ' ', '@', '/', 'Ⓐ', '🄰', '🅐', '🅰', '😀', '\u{200D}', '\u{FFFC}',
        ] {
            assert!(!default_query_char(c), "{c:?}");
        }
    }

    #[test]
    fn a_char_outside_the_basic_plane_stops_the_scan_as_vercels_code_units_do() {
        assert!(valid_query("𝒜", &mention()));
        assert_eq!(at("@𝒜"), None);
        assert_eq!(at("@a𠀀"), None);
        let any = Trigger {
            query_chars: QueryChars::Custom(|c| !c.is_whitespace()),
            ..mention()
        };
        assert_eq!(found("@😀", &[any], 0).as_deref(), Some("@😀@0"));
    }

    #[test]
    fn the_window_keeps_whole_chars_within_the_limit() {
        assert_eq!(window_start("ab😀c", 7, 3), 2);
        assert_eq!(window_start("ab😀c", 7, 2), 6);
        assert_eq!(window_start("abc", 3, 10), 0);
    }

    fn dismissed() -> Dismissed {
        Dismissed {
            trigger: "@".into(),
            start: 3,
            trigger_end: 4,
        }
    }

    fn span(d: Option<Dismissed>) -> Option<(usize, usize)> {
        d.map(|d| (d.start, d.trigger_end))
    }

    #[test]
    fn an_edit_before_a_dismissed_match_shifts_it() {
        assert_eq!(span(map_dismissed(dismissed(), &(0..0), 2)), Some((5, 6)));
        assert_eq!(span(map_dismissed(dismissed(), &(0..2), 0)), Some((1, 2)));
        assert_eq!(span(map_dismissed(dismissed(), &(1..3), 5)), Some((6, 7)));
    }

    #[test]
    fn an_edit_in_its_query_or_after_it_leaves_it() {
        assert_eq!(map_dismissed(dismissed(), &(4..4), 3), Some(dismissed()));
        assert_eq!(map_dismissed(dismissed(), &(5..6), 0), Some(dismissed()));
        assert_eq!(map_dismissed(dismissed(), &(10..12), 5), Some(dismissed()));
    }

    #[test]
    fn deleting_or_replacing_the_trigger_clears_it() {
        assert_eq!(map_dismissed(dismissed(), &(3..4), 0), None);
        assert_eq!(map_dismissed(dismissed(), &(2..4), 1), None);
    }

    #[test]
    fn the_default_query_chars_follow_unicode_17() {
        assert_eq!(char::UNICODE_VERSION, (17, 0, 0));
    }

    #[test]
    fn each_char_in_the_window_is_tested_once_per_trigger() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static TESTS: AtomicUsize = AtomicUsize::new(0);
        fn counted(c: char) -> bool {
            TESTS.fetch_add(1, Ordering::Relaxed);
            c == 'a'
        }
        let trigger = Trigger {
            boundary: Boundary::Start,
            query_chars: QueryChars::Custom(counted),
            max_length: 10_000,
            ..rule("a")
        };
        let text = "a".repeat(10_000);
        let found = find_match(&text, 0, std::slice::from_ref(&trigger));
        assert_eq!(found.map(|found| found.matched.start), Some(0));
        assert_eq!(TESTS.load(Ordering::Relaxed), 10_000);
    }
}
