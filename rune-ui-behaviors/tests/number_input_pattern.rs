use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row};
use rune_ui_behaviors::testing::{NumberInputPattern, Pattern, PatternError, check_pattern};
use rune_ui_behaviors::{NumberInput, NumberInputState, lens};
use ui_behaviors::NumberInput as Model;
use ui_behaviors::number::{Grid, Separators};

#[derive(Clone, Copy)]
struct Config {
    min: f64,
    max: f64,
    step: f64,
    initial: f64,
    large: u32,
    separators: (char, Option<char>),
    text: fn(f64) -> String,
    disabled: bool,
}

fn fixed_with_groups(value: f64, decimals: usize, point: char, group: Option<char>) -> String {
    let plain = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut out = String::new();
    if value < 0.0 && plain.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        out.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if let Some(group) = group
            && i > 0
            && (whole.len() - i) % 3 == 0
        {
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

fn whole(value: f64) -> String {
    fixed_with_groups(value, 0, '.', Some(','))
}

fn cents(value: f64) -> String {
    fixed_with_groups(value, 2, '.', Some(','))
}

fn german_halves(value: f64) -> String {
    fixed_with_groups(value, 1, ',', Some('.'))
}

const QUANTITY: Config = Config {
    min: 1.0,
    max: 99.0,
    step: 1.0,
    initial: 5.0,
    large: 10,
    separators: ('.', Some(',')),
    text: whole,
    disabled: false,
};

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    StepperTabStop,
    FieldKeysReplaced,
    CommitOffGrid,
}

struct App {
    input: NumberInputState,
    broken: Option<NegativeControl>,
    changes: usize,
    commits: usize,
    committed: Option<f64>,
}

fn descriptor() -> NumberInput<App> {
    NumberInput::new("amount", lens!(App => input))
        .field(|_, field| field.size(120.0, 24.0))
        .increment("Increase amount", |_, _| el().size(24.0, 24.0))
        .decrement("Decrease amount", |_, _| el().size(24.0, 24.0))
        .on_change(|s: &mut App, _, _| s.changes += 1)
        .on_commit(|s: &mut App, value, _| {
            s.commits += 1;
            s.committed = match s.broken {
                Some(NegativeControl::CommitOffGrid) => Some(value + 1e-10),
                _ => Some(value),
            };
        })
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
}

fn readout(key: &'static str, name: String) -> El {
    el().key(key).role("status").label(name).size(40.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = descriptor().view(s, cx, "Amount");
    let (mut field, mut increment) = (parts.field, parts.increment);
    match s.broken {
        Some(NegativeControl::StepperTabStop) => increment = increment.focusable(true),
        Some(NegativeControl::FieldKeysReplaced) => {
            field = field.on_input_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
        }
        Some(NegativeControl::CommitOffGrid) | None => {}
    }
    col()
        .size(400.0, 300.0)
        .child(stop("before"))
        .child(
            row()
                .gap(8.0)
                .child(parts.decrement)
                .child(field)
                .child(increment),
        )
        .child(stop("after"))
        .child(readout("changes", s.changes.to_string()))
        .child(readout("commits", s.commits.to_string()))
        .child(readout(
            "committed",
            s.committed.map_or(String::new(), |value| value.to_string()),
        ))
}

fn run(c: &Config, broken: Option<NegativeControl>) -> Runtime<App> {
    let grid = Grid::new(c.min, c.max, c.step).unwrap();
    let separators = Separators::new(c.separators.0, c.separators.1).unwrap();
    let model = Model::new(grid, separators, c.initial)
        .unwrap()
        .with_large_step(std::num::NonZeroU32::new(c.large).unwrap());
    let app = App {
        input: NumberInputState::new(model),
        broken,
        changes: 0,
        commits: 0,
        committed: None,
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    if c.disabled {
        rt.update(|s, tx| descriptor().set_disabled(s, true, tx));
    }
    rt.frame(1.0 / 60.0);
    rt
}

fn pattern(c: &Config) -> Pattern {
    Pattern::NumberInput(Box::new(NumberInputPattern {
        field_key: "amount".into(),
        name: "Amount".into(),
        increment_key: "amount/increment".into(),
        increment_name: "Increase amount".into(),
        decrement_key: "amount/decrement".into(),
        decrement_name: "Decrease amount".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        min: c.min,
        max: c.max,
        step: c.step,
        initial: c.initial,
        large_steps: c.large,
        text: c.text,
        disabled: c.disabled,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
        committed_key: "committed".into(),
    }))
}

fn passes(c: &Config) {
    let mut rt = run(c, None);
    match check_pattern(&mut rt, pattern(c)) {
        Ok(report) => {
            let least = if c.disabled { 30 } else { 400 };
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
        other => panic!("the broken number input passed: {other:?}"),
    }
}

#[test]
fn a_quantity_in_whole_steps() {
    passes(&QUANTITY);
}

#[test]
fn a_price_in_cents_with_groups_and_a_negative_minimum() {
    passes(&Config {
        min: -100.0,
        max: 5000.0,
        step: 0.01,
        initial: 1234.5,
        text: cents,
        ..QUANTITY
    });
}

#[test]
fn german_halves_whose_grid_ends_short_of_max_with_a_custom_large_step() {
    passes(&Config {
        min: 0.0,
        max: 10.2,
        step: 0.5,
        initial: 2.5,
        large: 4,
        separators: (',', Some('.')),
        text: german_halves,
        disabled: false,
    });
}

#[test]
fn a_disabled_number_input_takes_nothing_and_leaves_tab() {
    passes(&Config {
        disabled: true,
        ..QUANTITY
    });
}

#[test]
fn a_stepper_made_a_tab_stop_fails() {
    fails_at(&QUANTITY, NegativeControl::StepperTabStop, "Tab onto after");
}

#[test]
fn a_field_whose_keys_are_taken_away_fails() {
    fails_at(&QUANTITY, NegativeControl::FieldKeysReplaced, "Up");
}

#[test]
fn a_commit_just_off_the_value_that_stands_fails() {
    fails_at(
        &QUANTITY,
        NegativeControl::CommitOffGrid,
        "release Up: the last commit's value",
    );
}
