use std::num::NonZeroU32;

use rune::{Cx, El, Tx, row, text};
use rune_ui_behaviors::testing::{NumberInputPattern, Pattern};
use rune_ui_behaviors::{NumberInput, NumberInputState, lens};
use ui_behaviors::NumberInput as Model;
use ui_behaviors::number::{Grid, Separators};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Config {
    name: &'static str,
    min: f64,
    max: f64,
    step: f64,
    initial: f64,
    large: u32,
    separators: (char, Option<char>),
    text: fn(f64) -> String,
}

fn fixed_with_groups(value: f64, decimals: usize, point: char, group: char) -> String {
    let plain = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut out = String::new();
    if value < 0.0 && plain.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        out.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(group);
        }
        out.push(digit);
    }
    if decimals > 0 {
        out.push(point);
        out.push_str(fraction);
    }
    out
}

fn whole(v: f64) -> String {
    fixed_with_groups(v, 0, '.', ',')
}

fn cents(v: f64) -> String {
    fixed_with_groups(v, 2, '.', ',')
}

fn german_cents(v: f64) -> String {
    fixed_with_groups(v, 2, ',', '.')
}

const QUANTITY: Config = Config {
    name: "Quantity",
    min: 1.0,
    max: 99.0,
    step: 1.0,
    initial: 1.0,
    large: 10,
    separators: ('.', Some(',')),
    text: whole,
};

const AMOUNT: Config = Config {
    name: "Amount",
    min: 0.0,
    max: 5000.0,
    step: 0.01,
    initial: 1234.5,
    large: 100,
    separators: ('.', Some(',')),
    text: cents,
};

pub struct NumberInputStory {
    config: Config,
    input: NumberInputState,
    changes: usize,
    commits: usize,
    committed: Option<f64>,
    slot: Slot,
}

staged!(NumberInputStory);

fn with(config: Config) -> NumberInputStory {
    let grid = Grid::new(config.min, config.max, config.step).expect("a grid");
    let separators =
        Separators::new(config.separators.0, config.separators.1).expect("readable separators");
    let model = Model::new(grid, separators, config.initial)
        .expect("a number")
        .with_large_step(NonZeroU32::new(config.large).expect("a large step"));
    NumberInputStory {
        config,
        input: NumberInputState::new(model),
        changes: 0,
        commits: 0,
        committed: None,
        slot: Slot::default(),
    }
}

fn stepper(p: Pal, sign: &'static str) -> impl Fn(&NumberInputStory, bool) -> El {
    move |_, disabled| {
        row()
            .w(28.0)
            .h(look::CONTROL)
            .center()
            .radius(look::RADIUS)
            .fill(p.surface)
            .outline(1.0, 0.0, p.line)
            .hover(p.hover)
            .press(p.press)
            .child(
                text(sign)
                    .font(look::STRONG)
                    .color(if disabled { p.faint } else { p.text }),
            )
    }
}

fn input(p: Pal, name: &str) -> NumberInput<NumberInputStory> {
    let lower = name.to_lowercase();
    NumberInput::new("number", lens!(NumberInputStory => input))
        .field(move |_, field| {
            field
                .w(140.0)
                .h(look::CONTROL)
                .px(8.0)
                .radius(look::RADIUS)
                .fill(p.sunken)
                .color(p.text)
                .focus_within_ring(2.0, 0.0, p.accent)
        })
        .text_style(look::BODY)
        .increment(format!("Increase {lower}"), stepper(p, "+"))
        .decrement(format!("Decrease {lower}"), stepper(p, "−"))
        .on_change(|s: &mut NumberInputStory, _, _: &mut Tx| s.changes += 1)
        .on_commit(|s: &mut NumberInputStory, value, _: &mut Tx| {
            s.commits += 1;
            s.committed = Some(value);
        })
}

fn view(s: &NumberInputStory, cx: &mut Cx<NumberInputStory>) -> El {
    let p = look::pal(cx);
    let c = &s.config;
    let parts = input(p, c.name).view(s, cx, c.name);
    let value = (c.text)(s.input.model().value());
    look::page(p, "Number input", "Up and Down step, Shift with them and the Page keys take the large step, Home and End go to the ends. Typing changes the value while it reads as a number in range, Enter or Tab commits it, and Escape puts back an uncommitted edit. Hold a stepper to repeat.")
        .child(row().child(look::stop::<NumberInputStory>(p, "before", "Before")))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(look::label(p, c.name))
                .child(parts.decrement)
                .child(parts.field)
                .child(parts.increment)
                .child(look::caption(p, &format!("Value {value}")).w(160.0)),
        )
        .child(row().child(look::stop::<NumberInputStory>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Changes", s.changes))
                .child(look::readout(p, "commits", "Commits", s.commits))
                .child(look::readout(
                    p,
                    "committed",
                    "Last commit",
                    s.committed.map_or(String::new(), |v| v.to_string()),
                )),
        )
}

fn pattern(s: &NumberInputStory) -> Pattern {
    let c = &s.config;
    let lower = c.name.to_lowercase();
    Pattern::NumberInput(Box::new(NumberInputPattern {
        field_key: "number".into(),
        name: c.name.into(),
        increment_key: "number/increment".into(),
        increment_name: format!("Increase {lower}"),
        decrement_key: "number/decrement".into(),
        decrement_name: format!("Decrease {lower}"),
        before_key: "before".into(),
        after_key: "after".into(),
        min: c.min,
        max: c.max,
        step: c.step,
        initial: c.initial,
        large_steps: c.large,
        text: c.text,
        disabled: false,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
        committed_key: "committed".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Up, "Up steps up by one"),
    Step::key(Press::Up, "Shift Up takes ten steps").shift(),
    Step::key(Press::End, "End goes to 99"),
    Step::key(Press::Home, "Home goes to 1"),
    Step::key(Press::Down, "Down at the minimum stays"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("4"), "Typing changes the value live"),
    Step::key(Press::Text("2"), "42"),
    Step::key(Press::Escape, "Escape puts back 1"),
    Step::key(Press::Tab, "Tab leaves"),
];

const CENTS: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Up, "Up adds one cent"),
    Step::key(Press::Up, "Another, exact"),
    Step::key(Press::PageDown, "Page Down takes a dollar"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("9"), "Type 9"),
    Step::key(Press::Text("9"), "99"),
    Step::key(Press::Text("9"), "999"),
    Step::key(Press::Text("9"), "9999, above the range"),
    Step::key(Press::Enter, "Enter commits 5,000.00"),
    Step::key(Press::Tab, "Tab leaves"),
];

const GERMAN: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("2"), "Type 2"),
    Step::key(Press::Text(","), "a decimal comma"),
    Step::key(Press::Text("5"), "2,5"),
    Step::key(Press::Tab, "Tab commits 2,50"),
];

pub static DEF: Def<NumberInputStory> = Def {
    path: "Inputs/Number input",
    init: || with(QUANTITY),
    view,
    poll: None,
    size: (720.0, 420.0),
    widget: "number",
    variants: &[
        Variant {
            name: "Quantity",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Amount",
            apply: |s| *s = with(AMOUNT),
            start: "before",
            script: CENTS,
            pattern: Some(pattern),
        },
        Variant {
            name: "German amount",
            apply: |s| {
                *s = with(Config {
                    separators: (',', Some('.')),
                    text: german_cents,
                    ..AMOUNT
                })
            },
            start: "before",
            script: GERMAN,
            pattern: Some(pattern),
        },
    ],
};
