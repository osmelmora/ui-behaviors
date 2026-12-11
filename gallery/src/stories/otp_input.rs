use std::num::NonZeroU8;

use rune::{Cx, Direction, El, Tx, el, row, text};
use rune_ui_behaviors::testing::{OtpInputPattern, Pattern};
use rune_ui_behaviors::{OtpInput, OtpInputState, OtpSlotView, lens};
use ui_behaviors::LayoutDirection;
use ui_behaviors::otp::{Charset, Otp};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// A code the story's checker types and pastes, another unlike it in every slot, a character
/// the charset refuses, and words around the code that a paste brings.
#[derive(Clone, Copy)]
pub struct Config {
    charset: Charset,
    code: &'static str,
    other: &'static str,
    refused: char,
    prose: &'static str,
    dir: LayoutDirection,
}

const DIGITS: Config = Config {
    charset: Charset::Digits,
    code: "123456",
    other: "654321",
    refused: 'a',
    prose: "Your code is 123456",
    dir: LayoutDirection::LeftToRight,
};

const ALPHANUMERIC: Config = Config {
    charset: Charset::Alphanumeric,
    code: "A1B2C3D4",
    other: "x9y8z7w6",
    refused: '!',
    prose: "Your code is A1B2C3D4.",
    dir: LayoutDirection::LeftToRight,
};

const RIGHT_TO_LEFT: Config = Config {
    dir: LayoutDirection::RightToLeft,
    ..DIGITS
};

const NAME: &str = "Verification code";

pub struct OtpInputStory {
    config: Config,
    input: OtpInputState,
    changes: usize,
    completes: usize,
    completed: Option<String>,
    slot: Slot,
}

staged!(OtpInputStory);

fn with(config: Config) -> OtpInputStory {
    let length = u8::try_from(config.code.chars().count()).expect("a short code");
    let length = NonZeroU8::new(length).expect("a code");
    OtpInputStory {
        config,
        input: OtpInputState::new(Otp::new(length, config.charset, "")),
        changes: 0,
        completes: 0,
        completed: None,
        slot: Slot::default(),
    }
}

/// One slot: a box with its character, outlined in the accent while typing goes there, with a
/// caret drawn while it's that empty slot.
fn slot(p: Pal) -> impl Fn(&OtpInputStory, &OtpSlotView) -> El {
    move |_, slot| {
        let shown = slot.char.map_or(String::new(), String::from);
        let ink = if slot.disabled { p.faint } else { p.text };
        let (width, edge) = match slot.active {
            true => (2.0, p.accent),
            false => (1.0, p.line),
        };
        let mut drawn = row()
            .w(40.0)
            .h(48.0)
            .center()
            .radius(look::RADIUS)
            .fill(p.sunken)
            .outline(width, 0.0, edge)
            .child(text(shown).font(look::TITLE).color(ink));
        if slot.fake_caret {
            drawn = drawn.child(el().w(1.5).h(20.0).fill(p.text));
        }
        drawn
    }
}

fn input(p: Pal) -> OtpInput<OtpInputStory> {
    OtpInput::new("otp", lens!(OtpInputStory => input))
        .slot(slot(p))
        .slots(|_, row| row.gap(8.0))
        .on_change(|s: &mut OtpInputStory, _, _: &mut Tx| s.changes += 1)
        .on_complete(|s: &mut OtpInputStory, code, _: &mut Tx| {
            s.completes += 1;
            s.completed = Some(code.to_owned());
        })
}

fn view(s: &OtpInputStory, cx: &mut Cx<OtpInputStory>) -> El {
    let p = look::pal(cx);
    let c = &s.config;
    let dir = match c.dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    };
    let completed = s.completed.as_deref().unwrap_or("none yet");
    look::page(p, "OTP input", "Type or paste a one-time code. Typing fills the slots in order and refuses what the code can't hold. Left and Right select a slot to retype, Home and End go to the ends, and Backspace deletes and keeps the caret. A paste of the whole code fills every slot, dashes and spaces dropped, and undo takes it back.")
        .dir(dir)
        .child(row().child(look::stop::<OtpInputStory>(p, "before", "Before")))
        .child(look::label(p, NAME))
        .child(row().child(input(p).view(s, cx, c.dir)))
        .child(look::caption(p, &format!("Last completed code: {completed}")))
        .child(row().child(look::stop::<OtpInputStory>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Changes", s.changes))
                .child(look::readout(p, "completes", "Completions", s.completes)),
        )
}

fn pattern(s: &OtpInputStory) -> Pattern {
    let c = &s.config;
    let slots = c.code.chars().count();
    Pattern::OtpInput(Box::new(OtpInputPattern {
        field_key: "otp".into(),
        name: NAME.into(),
        slot_keys: (0..slots).map(|i| format!("otp/slot/{i}")).collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        direction: c.dir,
        initial: String::new(),
        code: c.code.into(),
        other: c.other.into(),
        refused: c.refused,
        prose: c.prose.into(),
        disabled: false,
        read_only: false,
        changes_key: "changes".into(),
        completes_key: "completes".into(),
    }))
}

const DIGITS_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the code"),
    Step::key(Press::Text("4"), "Type 4"),
    Step::key(Press::Text("a"), "A letter is refused"),
    Step::key(Press::Text("8"), "8"),
    Step::key(Press::Text("2"), "2"),
    Step::key(Press::Text("9"), "9"),
    Step::key(Press::Left, "Left selects the 9"),
    Step::key(Press::Text("7"), "Typing replaces it"),
    Step::key(Press::Text("1"), "1"),
    Step::key(Press::Text("5"), "5 fills the code"),
    Step::key(Press::Home, "Home selects the first slot"),
    Step::key(Press::Text("3"), "Typing over it completes a new code"),
    Step::key(Press::Backspace, "Backspace deletes it and keeps the caret"),
    Step::key(Press::Tab, "Tab leaves"),
];

const ALPHANUMERIC_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the code"),
    Step::key(Press::Text("A"), "Type A"),
    Step::key(Press::Text("7"), "7"),
    Step::key(Press::Text("-"), "A dash adds nothing"),
    Step::key(Press::Text("b"), "b"),
    Step::key(Press::Text("3"), "3"),
    Step::key(Press::Text("X"), "X"),
    Step::key(Press::Text("9"), "9"),
    Step::key(Press::Text("k"), "k"),
    Step::key(Press::Text("2"), "2 fills the code"),
    Step::key(Press::Left, "Left selects the k"),
    Step::key(Press::Text("Q"), "Typing Q completes a new code"),
    Step::key(Press::Tab, "Tab leaves"),
];

const RIGHT_TO_LEFT_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the code"),
    Step::key(Press::Text("1"), "Type 1, in the rightmost slot"),
    Step::key(Press::Text("2"), "2"),
    Step::key(Press::Text("3"), "3"),
    Step::key(Press::Text("4"), "4"),
    Step::key(Press::Right, "Right selects the 4"),
    Step::key(Press::Text("9"), "Typing replaces it"),
    Step::key(Press::End, "End goes after the code"),
    Step::key(Press::Text("5"), "5"),
    Step::key(Press::Text("6"), "6 fills the code"),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DEF: Def<OtpInputStory> = Def {
    path: "Inputs/OTP input",
    init: || with(DIGITS),
    view,
    poll: None,
    size: (720.0, 420.0),
    widget: "otp",
    variants: &[
        Variant {
            name: "Digits",
            apply: |_| {},
            start: "before",
            script: DIGITS_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Alphanumeric",
            apply: |s| *s = with(ALPHANUMERIC),
            start: "before",
            script: ALPHANUMERIC_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| *s = with(RIGHT_TO_LEFT),
            start: "before",
            script: RIGHT_TO_LEFT_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
