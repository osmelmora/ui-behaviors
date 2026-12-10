use std::num::NonZeroU8;

use rune::{Cx, Direction, El, Env, Runtime, col, el, text};
use rune_ui_behaviors::testing::{OtpInputPattern, Pattern, PatternError, check_pattern};
use rune_ui_behaviors::{OtpInput, OtpInputState, lens};
use ui_behaviors::LayoutDirection;
use ui_behaviors::otp::{Charset, Otp};

const SLOTS: [&str; 8] = [
    "code/slot/0",
    "code/slot/1",
    "code/slot/2",
    "code/slot/3",
    "code/slot/4",
    "code/slot/5",
    "code/slot/6",
    "code/slot/7",
];

#[derive(Clone, Copy)]
struct Config {
    charset: Charset,
    initial: &'static str,
    code: &'static str,
    other: &'static str,
    refused: char,
    prose: &'static str,
    direction: LayoutDirection,
    disabled: bool,
    read_only: bool,
}

const DIGITS: Config = Config {
    charset: Charset::Digits,
    initial: "",
    code: "123456",
    other: "654321",
    refused: 'a',
    prose: "Your code is 123456",
    direction: LayoutDirection::LeftToRight,
    disabled: false,
    read_only: false,
};

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    /// The field is named by its code, so its name changes as the code does.
    NameFromCode,
    /// The app hears only the first completion.
    CompleteOnce,
    /// The adapter is told left to right under a right-to-left layout, its slots still drawn
    /// right to left.
    DirectionLost,
    /// The app writes every code short of full back into the field, which puts the caret after
    /// it.
    CaretToEnd,
    /// The slots are laid out right to left in a left-to-right code.
    SlotsReversed,
    /// The slots draw nothing, and an unkeyed text beside the field reads the code.
    CodeLeaked,
    /// A text on the page, outside the widget, reads the code and nothing else.
    CodeEchoed,
    /// The slots draw nothing.
    SlotsBlank,
}

struct App {
    input: OtpInputState,
    direction: LayoutDirection,
    broken: Option<NegativeControl>,
    changes: usize,
    completes: usize,
}

fn descriptor(s: &App) -> OtpInput<App> {
    let input = OtpInput::new("code", lens!(App => input))
        .slot(|s: &App, slot| {
            let shown = match s.broken {
                Some(NegativeControl::CodeLeaked | NegativeControl::SlotsBlank) => String::new(),
                _ => slot.char.map_or(String::new(), String::from),
            };
            el().size(32.0, 40.0).child(text(shown))
        })
        .slots(|s: &App, row| match s.broken {
            Some(NegativeControl::SlotsReversed | NegativeControl::DirectionLost) => {
                row.gap(8.0).dir(Direction::Rtl)
            }
            _ => row.gap(8.0),
        })
        .label("One-time code")
        .on_change(|s: &mut App, code, _| {
            s.changes += 1;
            let length = s.input.model().length();
            if s.broken == Some(NegativeControl::CaretToEnd) && code.chars().count() < length {
                descriptor(s).set_value(s, code);
            }
        })
        .on_complete(|s: &mut App, _, _| {
            if s.broken != Some(NegativeControl::CompleteOnce) || s.completes == 0 {
                s.completes += 1;
            }
        });
    match s.broken {
        Some(NegativeControl::NameFromCode) => {
            input.label(format!("Code {}", s.input.model().value()))
        }
        _ => input,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
}

fn readout(key: &'static str, count: usize) -> El {
    el().key(key)
        .role("status")
        .label(count.to_string())
        .size(40.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let told = match s.broken {
        Some(NegativeControl::DirectionLost) => LayoutDirection::LeftToRight,
        _ => s.direction,
    };
    let page = col()
        .size(400.0, 300.0)
        .child(stop("before"))
        .child(match s.broken {
            Some(NegativeControl::CodeLeaked) => {
                let leak = format!("Duplicate code:{}", s.input.model().value());
                descriptor(s).view(s, cx, told).child(text(leak))
            }
            _ => descriptor(s).view(s, cx, told),
        })
        .child(stop("after"))
        .child(readout("changes", s.changes))
        .child(readout("completes", s.completes))
        .child(match s.broken {
            Some(NegativeControl::CodeEchoed) => text(s.input.model().value()),
            _ => el(),
        });
    match s.direction {
        LayoutDirection::LeftToRight => page,
        LayoutDirection::RightToLeft => page.dir(Direction::Rtl),
    }
}

fn length(c: &Config) -> usize {
    c.code.chars().count()
}

fn run(c: &Config, broken: Option<NegativeControl>) -> Runtime<App> {
    let length = NonZeroU8::new(length(c) as u8).unwrap();
    let app = App {
        input: OtpInputState::new(Otp::new(length, c.charset, c.initial)),
        direction: c.direction,
        broken,
        changes: 0,
        completes: 0,
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    let (disabled, read_only) = (c.disabled, c.read_only);
    rt.update(move |s, _| {
        descriptor(s).set_disabled(s, disabled);
        descriptor(s).set_read_only(s, read_only);
    });
    rt.frame(1.0 / 60.0);
    rt
}

fn pattern(c: &Config) -> Pattern {
    Pattern::OtpInput(Box::new(OtpInputPattern {
        field_key: "code".into(),
        name: "One-time code".into(),
        slot_keys: SLOTS[..length(c)].iter().map(|&k| k.into()).collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        direction: c.direction,
        initial: c.initial.into(),
        code: c.code.into(),
        other: c.other.into(),
        refused: c.refused,
        prose: c.prose.into(),
        disabled: c.disabled,
        read_only: c.read_only,
        changes_key: "changes".into(),
        completes_key: "completes".into(),
    }))
}

fn passes(c: &Config) {
    let mut rt = run(c, None);
    match check_pattern(&mut rt, pattern(c)) {
        Ok(report) => {
            let least = if c.disabled || c.read_only { 30 } else { 150 };
            assert!(report.assertions > least, "{}", report.assertions);
        }
        other => panic!("{other:?}"),
    }
}

fn fails_at(c: &Config, broken: NegativeControl, step: &str) {
    let mut rt = run(c, Some(broken));
    match check_pattern(&mut rt, pattern(c)) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("the broken code input passed: {other:?}"),
    }
}

#[test]
fn six_digits() {
    passes(&DIGITS);
}

#[test]
fn eight_letters_and_digits_cleared_from_a_start() {
    passes(&Config {
        charset: Charset::Alphanumeric,
        initial: "AB",
        code: "A1B2C3D4",
        other: "x9y8z7w6",
        refused: '!',
        prose: "Your code is A1B2C3D4.",
        ..DIGITS
    });
}

#[test]
fn six_digits_right_to_left() {
    passes(&Config {
        direction: LayoutDirection::RightToLeft,
        ..DIGITS
    });
}

#[test]
fn a_read_only_code_takes_focus_and_the_arrows_only() {
    passes(&Config {
        initial: "12",
        read_only: true,
        ..DIGITS
    });
}

#[test]
fn a_disabled_code_takes_nothing_and_leaves_tab() {
    passes(&Config {
        initial: "12",
        disabled: true,
        ..DIGITS
    });
}

#[test]
fn a_field_named_by_its_code_fails() {
    fails_at(
        &DIGITS,
        NegativeControl::NameFromCode,
        "start: the field's role, name",
    );
}

#[test]
fn a_completion_heard_once_fails_when_one_full_code_replaces_another() {
    fails_at(
        &DIGITS,
        NegativeControl::CompleteOnce,
        "typing the last character completes a new code: complete callbacks",
    );
}

#[test]
fn arrows_not_swapped_right_to_left_fail() {
    fails_at(
        &Config {
            direction: LayoutDirection::RightToLeft,
            ..DIGITS
        },
        NegativeControl::DirectionLost,
        "Right selects the slot before: the field's selection",
    );
}

#[test]
fn a_caret_moved_after_the_code_by_a_deletion_in_the_middle_fails() {
    fails_at(
        &DIGITS,
        NegativeControl::CaretToEnd,
        "Backspace in the middle deletes the character and keeps the caret there: the field's \
         selection",
    );
}

#[test]
fn slots_drawn_against_the_direction_fail() {
    fails_at(
        &DIGITS,
        NegativeControl::SlotsReversed,
        "start: slots drawn in order",
    );
}

#[test]
fn a_code_read_twice_with_blank_slots_fails() {
    fails_at(
        &DIGITS,
        NegativeControl::CodeLeaked,
        "start: the widget reads one node, the field",
    );
}

#[test]
fn a_code_echoed_outside_the_widget_fails() {
    fails_at(
        &DIGITS,
        NegativeControl::CodeEchoed,
        "typing character 3 of the code: no other node reads the code",
    );
}

#[test]
fn slots_that_draw_nothing_fail() {
    fails_at(
        &DIGITS,
        NegativeControl::SlotsBlank,
        "typing character 1 of the code: the slots draw the code",
    );
}
