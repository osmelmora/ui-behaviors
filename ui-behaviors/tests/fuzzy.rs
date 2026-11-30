use ui_behaviors::fuzzy::{ranges, score};

#[test]
fn the_whole_text_beats_a_prefix_a_word_a_substring_and_letters_in_order() {
    let labels = [
        "Set",
        "Settings",
        "Quick setup",
        "Assets",
        "Show emoji teams",
    ];
    let scores = labels.map(|label| score(label, "set"));
    for (pair, scored) in labels.windows(2).zip(scores.windows(2)) {
        let (Some(better), Some(worse)) = (scored[0], scored[1]) else {
            panic!("every label matches \"set\": {labels:?} scored {scores:?}");
        };
        assert!(
            better > worse,
            "{:?} ({better}) ranks above {:?} ({worse})",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn each_kind_of_match_scores_by_vercels_rules() {
    let cases = [
        ("the same text, ignoring case", "Set", "SET", 1.0),
        (
            "a prefix: 0.9 and 0.09 of the share it covers",
            "Settings",
            "set",
            0.9 + 0.09 * 3.0 / 8.0,
        ),
        (
            "a word start: 0.75 and the share",
            "Quick setup",
            "set",
            0.75 + 0.09 * 3.0 / 11.0,
        ),
        (
            "anywhere else: 0.6 and the share",
            "Assets",
            "set",
            0.6 + 0.09 * 3.0 / 6.0,
        ),
        (
            "letters in order: 0.1 and 0.4 of the bonuses over two per letter, two word starts",
            "Git push",
            "gp",
            0.1 + 0.4 * 2.0 / 4.0,
        ),
        (
            "letters in order, one word start",
            "Grep",
            "gp",
            0.1 + 0.4 * 1.0 / 4.0,
        ),
        (
            "letters in order, a word start and a run",
            "Grape",
            "gap",
            0.1 + 0.4 * 2.0 / 6.0,
        ),
        (
            "a space in the text only separates words: two word starts and two runs",
            "git push",
            "git ps",
            0.1 + 0.4 * 4.0 / 10.0,
        ),
        (
            "the label and the text are trimmed",
            "  Apple ",
            " apple",
            1.0,
        ),
        (
            "the share counts characters, not bytes",
            "Crème brûlée",
            "brûl",
            0.75 + 0.09 * 4.0 / 12.0,
        ),
    ];
    for (rule, label, query, expected) in cases {
        assert_eq!(score(label, query), Some(expected), "{rule}");
    }
}

#[test]
fn a_label_without_the_texts_characters_in_order_does_not_match() {
    for (label, query) in [
        ("Calendar", "xyz"),
        ("Calendar", "rac"),
        ("", "a"),
        ("  ", "a"),
    ] {
        assert_eq!(score(label, query), None, "{query:?} in {label:?}");
        assert_eq!(ranges(label, query), [], "{query:?} in {label:?}");
    }
}

#[test]
fn case_is_ignored_and_accents_count() {
    let upper = score("Éclair", "ÉCL").expect("a prefix");
    assert!(upper > 0.9, "vercel: case is ignored ({upper})");
    assert_eq!(score("Éclair", "ecl"), None, "unlike vercel, é is not e");
    assert_eq!(score("Łódź", "lodz"), None, "unlike vercel, ł is not l");
}

#[test]
fn text_that_is_empty_or_only_spaces_matches_every_label_and_marks_nothing() {
    for query in ["", "   "] {
        for label in ["Apple", "", "  "] {
            assert_eq!(score(label, query), Some(1.0), "{query:?} on {label:?}");
            assert_eq!(ranges(label, query), [], "{query:?} on {label:?}");
        }
    }
}

#[test]
fn ranges_mark_the_text_where_it_starts_a_word_else_each_letter_with_neighbors_joined() {
    struct Case {
        rule: &'static str,
        label: &'static str,
        query: &'static str,
        marked: &'static [(usize, usize)],
    }
    let cases = [
        Case {
            rule: "vercel: the text at a word start",
            label: "Git push",
            query: "pu",
            marked: &[(4, 6)],
        },
        Case {
            rule: "vercel: each letter in order",
            label: "Git push",
            query: "gp",
            marked: &[(0, 1), (4, 5)],
        },
        Case {
            rule: "vercel: neighbors are joined",
            label: "Git push",
            query: "gits",
            marked: &[(0, 3), (6, 7)],
        },
        Case {
            rule: "the first place the text starts a word",
            label: "Cab ab",
            query: "ab",
            marked: &[(4, 6)],
        },
        Case {
            rule: "the first place, where it starts no word",
            label: "Cabab",
            query: "ab",
            marked: &[(1, 3)],
        },
        Case {
            rule: "a space inside the text is marked where the text appears whole",
            label: "git push",
            query: "t p",
            marked: &[(2, 5)],
        },
        Case {
            rule: "bytes, for accented letters",
            label: "Crème brûlée",
            query: "brûl",
            marked: &[(7, 12)],
        },
        Case {
            rule: "an emoji is four bytes",
            label: "a🍐b",
            query: "🍐b",
            marked: &[(1, 6)],
        },
        Case {
            rule: "İ is marked whole when its lowercase i matches",
            label: "İstanbul",
            query: "ist",
            marked: &[(0, 4)],
        },
        Case {
            rule: "the label is not trimmed",
            label: "  Apple",
            query: "apple",
            marked: &[(2, 7)],
        },
    ];
    for case in cases {
        let marked: Vec<(usize, usize)> = ranges(case.label, case.query)
            .into_iter()
            .map(|range| (range.start, range.end))
            .collect();
        assert_eq!(marked, case.marked, "{}", case.rule);
    }
}

#[test]
fn vercels_scorer_and_ranges_agree() {
    for (label, query) in [("Git push", "gp"), ("Settings", "set"), ("Łódź", "lodz")] {
        assert_eq!(
            score(label, query).is_some(),
            !ranges(label, query).is_empty(),
            "{query:?} in {label:?}"
        );
    }
}

const ALPHABET: [char; 20] = [
    'a', 'b', 'c', 'A', 'B', 'e', 'é', 'É', 'ß', 'ω', 'Ω', '日', '🍐', 'İ', ' ', ' ', '-', '/',
    '.', '\t',
];

const ROUNDS: usize = 4000;

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn text(&mut self, most: usize) -> String {
        let len = self.below(most + 1);
        (0..len)
            .map(|_| ALPHABET[self.below(ALPHABET.len())])
            .collect()
    }

    fn query_for(&mut self, label: &str) -> String {
        let chars: Vec<char> = label.chars().collect();
        match self.below(3) {
            0 => self.text(4),
            1 => {
                let start = self.below(chars.len() + 1);
                let end = start + self.below(chars.len() - start + 1);
                chars[start..end].iter().collect()
            }
            _ => chars.into_iter().filter(|_| self.below(3) == 0).collect(),
        }
    }
}

fn lower(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn prefixes(text: &str) -> impl Iterator<Item = &str> {
    (0..=text.len())
        .filter(|&end| text.is_char_boundary(end))
        .map(|end| &text[..end])
}

#[test]
fn a_prefix_of_a_label_always_matches_it_as_a_prefix_or_the_whole() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..ROUNDS {
        let label = random.text(12);
        for prefix in prefixes(&label) {
            let scored = score(&label, prefix);
            let floor = if prefix.trim().is_empty() { 1.0 } else { 0.9 };
            assert!(
                scored.is_some_and(|s| s >= floor),
                "{prefix:?} of {label:?} scored {scored:?}, under {floor}"
            );
        }
    }
}

#[test]
fn the_ranges_spell_the_text_in_order_on_character_boundaries() {
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    let mut marked_any = 0;
    for _ in 0..ROUNDS {
        let label = random.text(12);
        let query = random.query_for(&label);
        let found = ranges(&label, &query);
        if found.is_empty() {
            continue;
        }
        marked_any += 1;
        for range in &found {
            assert!(
                range.start < range.end && label.get(range.clone()).is_some(),
                "{range:?} is no run of whole characters of {label:?} for {query:?}"
            );
        }
        for pair in found.windows(2) {
            assert!(
                pair[0].end < pair[1].start,
                "{found:?} is in order with no neighbors left apart, for {query:?} in {label:?}"
            );
        }
        let marked = lower(&found.iter().map(|r| &label[r.clone()]).collect::<String>());
        let typed = lower(query.trim());
        let letters: String = typed.chars().filter(|&c| c != ' ').collect();
        if label.contains('İ') {
            let mut rest = marked.chars();
            assert!(
                letters.chars().all(|c| rest.any(|m| m == c)),
                "{marked:?} holds {letters:?} in order, for {query:?} in {label:?}"
            );
        } else {
            assert!(
                marked == typed || marked == letters,
                "{marked:?} spells {typed:?} or its letters, in {label:?}"
            );
        }
    }
    assert!(
        marked_any > ROUNDS / 4,
        "a quarter of the rounds match: {marked_any} of {ROUNDS}"
    );
}

#[test]
fn a_label_matches_exactly_when_its_ranges_mark_something() {
    let mut random = Xorshift(0xd1b5_4a32_d192_ed03);
    for _ in 0..ROUNDS {
        let label = random.text(12);
        let query = random.query_for(&label);
        if query.trim().is_empty() {
            continue;
        }
        assert_eq!(
            score(&label, &query).is_some(),
            !ranges(&label, &query).is_empty(),
            "{query:?} in {label:?}"
        );
    }
}

#[test]
fn typing_more_never_brings_back_a_label_that_shorter_text_did_not_match() {
    let mut random = Xorshift(0x94d0_49bb_1331_11eb);
    for _ in 0..ROUNDS {
        let label = random.text(12);
        let query = random.query_for(&label);
        if score(&label, &query).is_none() {
            continue;
        }
        for prefix in prefixes(&query) {
            assert!(
                score(&label, prefix).is_some(),
                "{query:?} matches {label:?}, so its prefix {prefix:?} does"
            );
        }
    }
}

#[test]
fn every_label_that_holds_the_text_ignoring_case_matches_it_at_a_substrings_score_or_better() {
    let mut random = Xorshift(0xbf58_476d_1ce4_e5b9);
    for _ in 0..ROUNDS {
        let label = random.text(12);
        let query = random.query_for(&label);
        if !lower(&label).contains(&lower(query.trim())) {
            continue;
        }
        let scored = score(&label, &query);
        assert!(
            scored.is_some_and(|s| s >= 0.6),
            "{query:?} in {label:?} scored {scored:?}"
        );
    }
}

#[test]
fn a_score_is_above_0_and_reaches_1_only_for_the_same_text() {
    let mut random = Xorshift(0x6a09_e667_f3bc_c909);
    for _ in 0..ROUNDS {
        let label = random.text(12);
        let query = random.query_for(&label);
        let Some(scored) = score(&label, &query) else {
            continue;
        };
        assert!(
            scored > 0.0 && scored <= 1.0,
            "{query:?} in {label:?} scored {scored}"
        );
        let same = query.trim().is_empty() || lower(label.trim()) == lower(query.trim());
        assert_eq!(
            scored == 1.0,
            same,
            "{query:?} in {label:?} scored {scored}"
        );
    }
}
