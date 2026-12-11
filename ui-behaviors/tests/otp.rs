//! vercel's `otp-input.test.ts`, by its test names, through the model's public API, and the
//! edits its specs drive.

use std::num::NonZeroU8;

use ui_behaviors::otp::{Charset, Edit, EditKind, Otp, Slot};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

fn code(length: u8, charset: Charset, value: &str) -> Otp {
    Otp::new(NonZeroU8::new(length).unwrap(), charset, value)
}

fn digits(length: u8, value: &str) -> Otp {
    code(length, Charset::Digits, value)
}

/// A focused code of `length` digits holding `value`, with `selection` as the field's: the
/// selection focus makes, a slot a press selects, or a real selection.
fn at(length: u8, value: &str, selection: (usize, usize)) -> Otp {
    let mut otp = digits(length, value);
    otp.focus();
    if selection != otp.selection() {
        if selection.1 == selection.0 + 1 {
            let _ = otp.pressed(selection.0);
        } else {
            let _ = otp.selection_moved(selection);
        }
    }
    assert_eq!(otp.selection(), selection, "the selection to start from");
    otp
}

fn press(key: KeyName<'_>) -> KeyPress<'_> {
    KeyPress {
        key,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    }
}

fn key(otp: &mut Otp, key: KeyName<'_>, dir: LayoutDirection) -> Option<(usize, usize)> {
    otp.on_key(&press(key), dir)
}

/// Types `text` as an editor does: over the selection, with the caret after it.
fn type_text(otp: &mut Otp, text: &str) -> Edit {
    let chars: Vec<char> = otp.value().chars().collect();
    let (start, end) = otp.selection();
    let mut typed: String = chars[..start].iter().collect();
    typed.push_str(text);
    typed.extend(&chars[end..]);
    let caret = start + text.chars().count();
    otp.edited(&typed, (caret, caret), EditKind::Input)
}

/// Backspace as an editor does: the selection, or the character before the caret.
fn backspace(otp: &mut Otp) -> Edit {
    let _ = key(otp, KeyName::Backspace, LTR);
    let chars: Vec<char> = otp.value().chars().collect();
    let (start, end) = otp.selection();
    let start = if start == end { start - 1 } else { start };
    let mut typed: String = chars[..start].iter().collect();
    typed.extend(&chars[end..]);
    otp.edited(&typed, (start, start), EditKind::Input)
}

fn slot(char: Option<char>, active: bool) -> (Option<char>, bool, bool) {
    (char, active, active && char.is_none())
}

fn read(slots: &[Slot]) -> Vec<(Option<char>, bool, bool)> {
    slots
        .iter()
        .map(|s| (s.char, s.active, s.fake_caret))
        .collect()
}

mod input_otp_patterns {
    use super::*;

    #[test]
    fn accepts_characters_by_preset() {
        let fits = |text: &str, charset: Charset| text.chars().all(|c| charset.accepts(c));
        assert!(fits("123", Charset::Digits));
        assert!(!fits("12a", Charset::Digits));
        assert!(fits("abC", Charset::Letters));
        assert!(fits("a1B2", Charset::Alphanumeric));
        assert!(!fits("a-1", Charset::Alphanumeric));
        assert!(!fits("é", Charset::Letters), "the presets take ASCII only");
    }

    #[test]
    fn tests_each_character_against_a_custom_charset() {
        let hex = Charset::Custom(|c| c.is_ascii_hexdigit());
        let mut otp = code(4, hex, "BEEG");
        assert_eq!(otp.value(), "BEE");
        assert!(type_text(&mut otp, "F").completed);
        assert_eq!(otp.value(), "BEEF");
    }

    #[test]
    fn drops_spaces_and_dashes_from_a_paste_and_ignores_one_with_anything_else() {
        for (paste, after) in [
            (" 123-456 ", "123456"),
            ("123 456", "123456"),
            ("123\u{2013}456", "123456"),
            ("123\u{00A0}456", "123456"),
        ] {
            let mut otp = at(6, "", (0, 0));
            assert!(otp.pasted(paste).completed, "{paste:?}");
            assert_eq!(otp.value(), after, "{paste:?}");
        }
        for paste in ["Your code is 123456", "   ", ""] {
            let mut otp = at(6, "12", (2, 2));
            assert_eq!(otp.pasted(paste), Edit::default(), "{paste:?}");
            assert_eq!(otp.value(), "12", "{paste:?}");
        }
    }

    #[test]
    fn reads_full_width_forms_as_ascii() {
        let mut otp = at(6, "", (0, 0));
        assert!(otp.pasted("１２３ ４５６").completed);
        assert_eq!(otp.value(), "123456");
        let mut letters = code(4, Charset::Alphanumeric, "");
        letters.focus();
        assert!(letters.pasted("Ａｂ１２").completed);
        assert_eq!(letters.value(), "Ab12");
    }

    /// vercel's "reads another script's digits as plain ones": with no NFKC, only full-width
    /// forms are read as ASCII (decision D5).
    #[test]
    fn leaves_another_scripts_digits_as_they_are() {
        let mut otp = at(6, "", (0, 0));
        assert_eq!(otp.pasted("٤٨٢٩١٣"), Edit::default());
        assert_eq!(otp.value(), "");
        let arabic = Charset::Custom(|c| ('٠'..='٩').contains(&c));
        let mut otp = code(3, arabic, "");
        otp.focus();
        assert!(otp.pasted("٤٨٢").completed);
        assert_eq!(otp.value(), "٤٨٢");
    }
}

mod input_otp_editing {
    use super::*;

    #[test]
    fn inserts_over_the_selection_cut_to_the_length() {
        let mut otp = at(6, "12", (2, 2));
        let _ = otp.pasted("34");
        assert_eq!(otp.value(), "1234");
        let mut otp = at(6, "123456", (2, 3));
        let _ = otp.pasted("9");
        assert_eq!(otp.value(), "129456");
        let mut otp = at(6, "1234", (4, 4));
        let _ = otp.pasted("5678");
        assert_eq!(otp.value(), "123456");
    }

    #[test]
    fn a_whole_code_replaces_the_value_wherever_the_caret_is() {
        let mut otp = at(6, "12", (0, 1));
        let edit = otp.pasted("654321");
        assert_eq!(otp.value(), "654321");
        assert_eq!(
            edit,
            Edit {
                rewrite: true,
                select: Some((5, 6)),
                changed: true,
                completed: true,
            }
        );
    }

    #[test]
    fn a_whole_code_an_input_method_commits_over_a_slot_replaces_the_code() {
        let mut otp = at(6, "123456", (2, 3));
        assert_eq!(
            otp.edited("12", (2, 2), EditKind::Composing),
            Edit::default(),
            "composing"
        );
        let edit = otp.edited("12654321456", (8, 8), EditKind::Input);
        assert_eq!(otp.value(), "654321");
        assert!(edit.rewrite && edit.changed && edit.completed);
        assert_eq!(edit.select, Some((5, 6)));
    }

    #[test]
    fn a_whole_code_that_starts_like_the_code_around_it_stays_whole() {
        let mut otp = at(6, "123456", (5, 6));
        let edit = otp.edited("12345123456", (11, 11), EditKind::Input);
        assert_eq!(otp.value(), "123456");
        assert!(!edit.changed && edit.rewrite);
        let mut otp = at(6, "123456", (3, 4));
        let _ = otp.edited("12345678956", (9, 9), EditKind::Input);
        assert_eq!(otp.value(), "456789");
    }

    #[test]
    fn a_refused_insertion_puts_back_the_code_and_the_selection() {
        let mut otp = at(6, "123456", (2, 3));
        let edit = type_text(&mut otp, "a");
        assert_eq!(
            edit,
            Edit {
                rewrite: true,
                select: Some((2, 3)),
                changed: false,
                completed: false,
            }
        );
        assert_eq!((otp.value(), otp.selection()), ("123456", (2, 3)));
    }

    #[test]
    fn a_full_width_character_typed_becomes_ascii() {
        let mut otp = at(6, "12", (2, 2));
        let edit = type_text(&mut otp, "３");
        assert!(edit.rewrite && edit.changed);
        assert_eq!((otp.value(), edit.select), ("123", Some((3, 3))));
    }

    #[test]
    fn an_insertion_past_the_length_is_cut() {
        let mut otp = at(6, "12345", (5, 5));
        let edit = type_text(&mut otp, "67");
        assert!(edit.rewrite && edit.completed);
        assert_eq!((otp.value(), edit.select), ("123456", Some((5, 6))));
    }

    #[test]
    fn a_composition_changes_nothing_until_it_commits() {
        let mut otp = at(6, "12", (2, 2));
        assert_eq!(
            otp.edited("12３", (3, 3), EditKind::Composing),
            Edit::default()
        );
        assert_eq!(otp.value(), "12");
        let edit = otp.edited("12３", (3, 3), EditKind::Input);
        assert_eq!((otp.value(), edit.rewrite), ("123", true));
    }

    #[test]
    fn a_composition_that_leaves_the_text_alone_keeps_the_selection() {
        let mut otp = at(6, "1234", (4, 4));
        let _ = otp.pressed(0);
        let edit = otp.edited("1234", (2, 2), EditKind::Composing);
        assert_eq!((edit.select, otp.selection()), (None, (0, 1)));
    }

    /// vercel reads an `input` event's whole value when it replaces the whole text, as
    /// `insertReplacementText` and autofill do.
    #[test]
    fn a_whole_value_write_is_read_whole_wherever_the_caret_was() {
        let mut otp = at(6, "12", (2, 2));
        let edit = otp.edited("12-345678", (9, 9), EditKind::Whole);
        assert_eq!(otp.value(), "123456");
        assert_eq!(
            edit,
            Edit {
                rewrite: true,
                select: Some((5, 6)),
                changed: true,
                completed: true,
            }
        );
        let edit = otp.edited("12a", (3, 3), EditKind::Whole);
        assert!(edit.rewrite && !edit.changed);
        assert_eq!(otp.value(), "123456");
    }

    #[test]
    fn one_typed_character_goes_in_when_the_charset_takes_it_even_a_dash() {
        let mut otp = code(6, Charset::Custom(|c| c == '-'), "");
        otp.focus();
        let edit = type_text(&mut otp, "-");
        assert!(edit.changed && !edit.rewrite);
        assert_eq!(otp.value(), "-");
        assert_eq!(
            otp.pasted("-"),
            Edit::default(),
            "a paste still drops dashes"
        );
        assert_eq!(otp.value(), "-");
        assert!(otp.takes('-') && !otp.takes('1'));
        assert!(digits(6, "").takes('３') && !digits(6, "").takes('-'));
    }

    #[test]
    fn an_undo_keeps_the_caret_it_puts_back() {
        let mut otp = at(6, "987654", (5, 6));
        let edit = otp.edited("134", (1, 1), EditKind::Undo);
        assert!(edit.changed && !edit.rewrite && edit.select.is_none());
        assert_eq!((otp.value(), otp.selection()), ("134", (1, 1)));
        let edit = otp.edited("987654", (6, 6), EditKind::Input);
        assert_eq!((otp.value(), edit.select), ("987654", Some((5, 6))));
        let _ = otp.edited("134", (1, 1), EditKind::Undo);
        assert_eq!((otp.value(), otp.selection()), ("134", (1, 1)));
        let _ = otp.edited("123456", (6, 6), EditKind::Undo);
        assert_eq!(
            otp.selection(),
            (5, 6),
            "a caret after a full code selects its last slot"
        );
    }

    #[test]
    fn a_read_only_or_disabled_code_puts_back_every_edit_and_paste() {
        for read_only in [true, false] {
            let mut otp = at(6, "12", (2, 2));
            match read_only {
                true => otp.set_read_only(true),
                false => otp.set_disabled(true),
            }
            let edit = type_text(&mut otp, "3");
            assert!(edit.rewrite && !edit.changed);
            assert_eq!(otp.pasted("3456"), Edit::default());
            assert_eq!(otp.value(), "12");
        }
    }

    #[test]
    fn every_change_to_a_full_code_completes_it() {
        let mut otp = at(4, "123", (3, 3));
        assert!(type_text(&mut otp, "4").completed);
        assert_eq!(otp.selection(), (3, 4));
        let edit = type_text(&mut otp, "9");
        assert!(edit.changed && edit.completed, "{edit:?}");
        assert_eq!(otp.value(), "1239");
        assert!(otp.pasted("5678").completed, "a full code over another");
        assert!(!otp.pasted("5678").completed, "the same code again");
    }
}

mod input_otp_selection {
    use super::*;

    #[test]
    fn a_caret_after_the_code_while_it_isnt_full_stays_to_take_the_next_character() {
        let mut otp = at(6, "123", (3, 3));
        assert_eq!(otp.selection_moved((3, 3)), None);
        assert_eq!(otp.selection(), (3, 3));
    }

    #[test]
    fn a_caret_inside_the_code_selects_the_character_after_it() {
        let mut otp = at(6, "123", (3, 3));
        assert_eq!(otp.selection_moved((0, 0)), Some((0, 1)));
        let mut otp = at(6, "1234", (1, 2));
        assert_eq!(otp.selection_moved((2, 2)), Some((2, 3)));
    }

    #[test]
    fn arrow_left_from_a_selected_slot_selects_the_one_before_it() {
        let mut otp = at(6, "123456", (3, 4));
        assert_eq!(otp.selection_moved((3, 3)), Some((2, 3)));
    }

    #[test]
    fn arrow_left_from_the_empty_slot_at_the_end_selects_the_last_character() {
        let mut otp = at(6, "1234", (4, 4));
        assert_eq!(otp.selection_moved((3, 3)), Some((3, 4)));
    }

    #[test]
    fn a_caret_at_the_end_of_a_full_code_selects_its_last_character() {
        let mut otp = at(6, "123456", (0, 1));
        assert_eq!(otp.selection_moved((6, 6)), Some((5, 6)));
    }

    #[test]
    fn a_real_selection_stays() {
        let mut otp = at(6, "123456", (5, 6));
        assert_eq!(otp.selection_moved((0, 6)), None);
        assert_eq!(otp.selection(), (0, 6));
    }

    #[test]
    fn focus_goes_after_the_code_or_onto_its_last_character_when_full() {
        assert_eq!(digits(6, "12").focus(), (2, 2));
        assert_eq!(digits(6, "123456").focus(), (5, 6));
    }

    #[test]
    fn a_press_selects_that_slots_character_or_the_slot_after_the_code() {
        assert_eq!(at(6, "1234", (4, 4)).pressed(1), Some((1, 2)));
        assert_eq!(at(6, "1234", (4, 4)).pressed(5), Some((4, 4)));
        let mut disabled = at(6, "1234", (4, 4));
        disabled.set_disabled(true);
        assert_eq!(disabled.pressed(1), None);
    }

    #[test]
    fn a_deletion_keeps_the_caret_where_the_character_was() {
        let mut otp = at(6, "123456", (2, 3));
        let edit = backspace(&mut otp);
        assert!(edit.changed && !edit.rewrite && edit.select.is_none());
        assert_eq!((otp.value(), otp.selection()), ("12456", (2, 2)));
        let edit = type_text(&mut otp, "9");
        assert_eq!(otp.value(), "129456");
        assert_eq!(edit.select, Some((3, 4)));
    }

    #[test]
    fn a_controlled_code_keeps_the_caret_where_a_character_was_deleted_or_typed() {
        let mut otp = at(6, "", (0, 0));
        for digit in ["4", "8", "2", "9"] {
            let _ = type_text(&mut otp, digit);
        }
        let _ = key(&mut otp, KeyName::Left, LTR);
        let _ = key(&mut otp, KeyName::Left, LTR);
        let _ = backspace(&mut otp);
        assert_eq!((otp.value(), otp.selection()), ("489", (2, 2)));
        let _ = type_text(&mut otp, "7");
        assert_eq!((otp.value(), otp.selection()), ("4879", (3, 4)));
    }
}

mod input_otp_keys {
    use super::*;

    #[test]
    fn arrows_move_a_slot_at_a_time_and_past_the_code_to_the_empty_slot_after_it() {
        for (from, key_name, to) in [
            ((2, 3), KeyName::Left, (1, 2)),
            ((4, 4), KeyName::Left, (3, 4)),
            ((0, 1), KeyName::Left, (0, 1)),
            ((1, 2), KeyName::Right, (2, 3)),
            ((3, 4), KeyName::Right, (4, 4)),
        ] {
            let mut otp = at(6, "1234", from);
            assert_eq!(otp.selection(), from);
            assert_eq!(
                key(&mut otp, key_name, LTR),
                Some(to),
                "{key_name:?} from {from:?}"
            );
        }
    }

    #[test]
    fn right_to_left_the_arrows_swap() {
        let mut otp = at(6, "1234", (1, 2));
        assert_eq!(key(&mut otp, KeyName::Left, RTL), Some((2, 3)));
        let mut otp = at(6, "1234", (1, 2));
        assert_eq!(key(&mut otp, KeyName::Right, RTL), Some((0, 1)));
    }

    #[test]
    fn home_selects_the_first_character_and_end_the_slot_after_the_code() {
        assert_eq!(
            key(&mut at(6, "123", (3, 3)), KeyName::Home, LTR),
            Some((0, 1))
        );
        assert_eq!(
            key(&mut at(6, "123", (0, 1)), KeyName::End, LTR),
            Some((3, 3))
        );
        assert_eq!(
            key(&mut at(6, "123456", (0, 1)), KeyName::End, LTR),
            Some((5, 6))
        );
        assert_eq!(
            key(&mut at(6, "", (0, 0)), KeyName::Home, LTR),
            Some((0, 0))
        );
    }

    #[test]
    fn other_keys_are_left_to_the_editor() {
        let mut otp = at(6, "1234", (1, 2));
        assert_eq!(key(&mut otp, KeyName::Up, LTR), None);
        assert_eq!(key(&mut otp, KeyName::Text("1"), LTR), None);
        let shifted = KeyPress {
            mods: Mods {
                shift: true,
                ..Mods::NONE
            },
            ..press(KeyName::Left)
        };
        assert_eq!(
            otp.on_key(&shifted, LTR),
            None,
            "a modifier extends natively"
        );
        assert_eq!(otp.selection(), (1, 2));
    }
}

mod input_otp_slots {
    use super::*;

    #[test]
    fn render_characters_and_the_active_slot_with_a_caret_while_empty() {
        let otp = at(4, "12", (2, 2));
        assert_eq!(
            read(&otp.slots()),
            [
                slot(Some('1'), false),
                slot(Some('2'), false),
                slot(None, true),
                slot(None, false),
            ]
        );
    }

    #[test]
    fn a_selected_character_is_active_without_a_caret() {
        let otp = at(4, "1234", (1, 2));
        assert_eq!(read(&otp.slots())[1], slot(Some('2'), true));
    }

    #[test]
    fn nothing_is_active_without_focus() {
        let mut otp = at(2, "", (0, 0));
        otp.blur();
        assert!(otp.slots().iter().all(|s| !s.active));
        assert!(digits(2, "").slots().iter().all(|s| !s.active));
    }
}

mod input_otp {
    use super::*;

    #[test]
    fn keeps_a_default_value_to_what_fits_the_pattern_and_the_length() {
        assert_eq!(digits(6, "12a3456789").value(), "123456");
    }

    #[test]
    fn asks_for_a_numeric_keyboard_for_digits_only() {
        assert!(Charset::Digits.numeric());
        assert!(!Charset::Alphanumeric.numeric());
        assert!(!Charset::Custom(|c| c.is_ascii_digit()).numeric());
    }

    #[test]
    fn the_apps_code_is_kept_to_what_fits_and_moves_the_selection_after_it() {
        let mut otp = at(4, "", (0, 0));
        otp.set_value("12 34");
        assert_eq!((otp.value(), otp.selection()), ("1234", (3, 4)));
        assert!(otp.is_complete());
        otp.set_value("9");
        assert_eq!((otp.value(), otp.selection()), ("9", (1, 1)));
    }
}
