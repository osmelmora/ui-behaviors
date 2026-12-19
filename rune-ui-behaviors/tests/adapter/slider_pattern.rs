use std::num::NonZeroU32;

use rune::{Cx, Direction, El, Env, Key, KeyEvent, Runtime, Tx, col, el};
use rune_ui_behaviors::testing::{
    ExpectedOrientation, ExpectedThumb, Pattern, PatternError, SliderPattern, check_pattern,
};
use rune_ui_behaviors::{Slider, SliderState, ThumbAlignment, lens};
use ui_behaviors::slider::{Grid, Steps};
use ui_behaviors::{LayoutDirection, Orientation, Slider as Model};

const NAMES: [&str; 3] = ["Low", "Middle", "High"];

#[derive(Clone)]
struct Config {
    min: f64,
    max: f64,
    step: f64,
    values: Vec<f64>,
    gap: u32,
    large: u32,
    vertical: bool,
    rtl: bool,
    inside: bool,
    /// The track's length along its axis.
    length: f32,
    disabled: bool,
}

fn config(min: f64, max: f64, step: f64, values: &[f64]) -> Config {
    Config {
        min,
        max,
        step,
        values: values.to_vec(),
        gap: 0,
        large: 10,
        vertical: false,
        rtl: false,
        inside: false,
        length: 200.0,
        disabled: false,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    VerticalOnRunesKeys,
    Crossing,
    UnguardedDisabled,
    /// Right in every way the check reaches first, but a set value reaches only `on_step`,
    /// which Rune hands a count of steps rounded half away from zero.
    SetValueAsSteps,
    /// Commits immediately on every key-down instead of waiting for key-up or blur.
    CommitOnKeyDown,
}

struct App {
    slider: SliderState,
    dir: LayoutDirection,
    vertical: bool,
    inside: bool,
    length: f32,
    broken: Option<NegativeControl>,
    hand_built: Vec<f64>,
    hand_built_key_before: Option<Vec<f64>>,
    disabled: bool,
    changes: usize,
    commits: usize,
}

fn words(value: f64) -> String {
    format!("{value:.2} units")
}

fn descriptor(inside: bool) -> Slider<App> {
    let alignment = match inside {
        true => ThumbAlignment::Edge,
        false => ThumbAlignment::Center,
    };
    Slider::new("level", lens!(App => slider))
        .thumb_alignment(alignment)
        .thumb_label(|_, t| NAMES[t.index].into())
        .value_text(|_, t| words(t.value))
        .on_change(|s: &mut App, _, _| s.changes += 1)
        .on_commit(|s: &mut App, _, _| s.commits += 1)
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, n: usize) -> El {
    el().key(key)
        .role("status")
        .label(n.to_string())
        .size(40.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let track = if s.vertical {
        el().size(20.0, s.length)
    } else {
        el().size(s.length, 20.0)
    }
    .absolute(50.0, 50.0);
    let slider = match s.broken {
        None => descriptor(s.inside).view(s, cx, "Level", s.dir, track),
        Some(broken) => hand_built(s, broken, track),
    };
    col()
        .size(500.0, 500.0)
        .child(stop("before"))
        .child(el().size(300.0, 300.0).child(slider))
        .child(stop("after"))
        .child(count("changes", s.changes))
        .child(count("commits", s.commits))
}

fn hand_built_bounds(s: &App, i: usize) -> (f64, f64) {
    let lower = i.checked_sub(1).map_or(0.0, |b| s.hand_built[b]);
    let upper = s.hand_built.get(i + 1).copied().unwrap_or(100.0);
    (lower, upper)
}

fn hand_built_to(s: &mut App, i: usize, target: f64, tx: &mut Tx, from_key: bool) {
    tx.instant();
    let (lower, upper) = match s.broken {
        Some(NegativeControl::Crossing) => (0.0, 100.0),
        _ => hand_built_bounds(s, i),
    };
    let next = target.clamp(lower, upper);
    if next != s.hand_built[i] {
        let defer = from_key && s.broken != Some(NegativeControl::CommitOnKeyDown);
        if defer && s.hand_built_key_before.is_none() {
            s.hand_built_key_before = Some(s.hand_built.clone());
        }
        s.hand_built[i] = next;
        s.changes += 1;
        if !defer {
            s.commits += 1;
        }
    }
}

fn hand_built_commit_key(s: &mut App) {
    if let Some(before) = s.hand_built_key_before.take()
        && s.hand_built != before
    {
        s.commits += 1;
    }
}

fn hand_built_key(s: &mut App, i: usize, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.logo {
        return false;
    }
    let large = if ev.mods.shift { 10.0 } else { 1.0 };
    let v = s.hand_built[i];
    let target = match ev.key {
        Key::Up | Key::Right => v + large,
        Key::Down | Key::Left => v - large,
        Key::PageUp => v + 10.0,
        Key::PageDown => v - 10.0,
        Key::Home => f64::MIN,
        Key::End => f64::MAX,
        _ => return false,
    };
    hand_built_to(s, i, target, tx, true);
    true
}

fn hand_built_key_up(s: &mut App, ev: &KeyEvent) -> bool {
    let slider_key = matches!(
        ev.key,
        Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End
    );
    if !slider_key {
        return false;
    }
    if s.hand_built_key_before.is_some() {
        hand_built_commit_key(s);
        return true;
    }
    !(ev.mods.cmd || ev.mods.ctrl || ev.mods.logo)
}

fn hand_built(s: &App, broken: NegativeControl, track: El) -> El {
    let thumbs = (0..s.hand_built.len()).map(|i| {
        let v = s.hand_built[i];
        let (lower, upper) = hand_built_bounds(s, i);
        let f = (v / 100.0) as f32;
        let (x, y) = if s.vertical {
            (2.0, (1.0 - f) * 200.0 - 8.0)
        } else {
            (f * 200.0 - 8.0, 2.0)
        };
        let thumb = el()
            .key(format!("level/thumb/{i}"))
            .size(16.0, 16.0)
            .absolute(x, y)
            .label(NAMES[i])
            .range_value(v, lower, upper)
            .range_step(1.0)
            .a11y_value(words(v))
            .orientation(if s.vertical {
                rune::Orientation::Vertical
            } else {
                rune::Orientation::Horizontal
            });
        let thumb = match broken {
            NegativeControl::VerticalOnRunesKeys => thumb
                .dir(Direction::Rtl)
                .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
                .on_key_up(|s: &mut App, ev: &KeyEvent, _: &mut Tx| hand_built_key_up(s, ev))
                .on_focus_change(|s: &mut App, focused, _: &mut Tx| {
                    if !focused {
                        hand_built_commit_key(s);
                    }
                })
                .on_step(move |s: &mut App, d, tx: &mut Tx| {
                    hand_built_to(s, i, s.hand_built[i] + f64::from(d), tx, tx.by_keys())
                })
                .on_step_limit(move |s: &mut App, end, tx: &mut Tx| {
                    hand_built_to(
                        s,
                        i,
                        if end { f64::MAX } else { f64::MIN },
                        tx,
                        tx.by_keys(),
                    )
                }),
            NegativeControl::Crossing
            | NegativeControl::UnguardedDisabled
            | NegativeControl::SetValueAsSteps
            | NegativeControl::CommitOnKeyDown => thumb
                .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| hand_built_key(s, i, ev, tx))
                .on_key_up(|s: &mut App, ev: &KeyEvent, _: &mut Tx| hand_built_key_up(s, ev))
                .on_focus_change(|s: &mut App, focused, _: &mut Tx| {
                    if !focused {
                        hand_built_commit_key(s);
                    }
                })
                .on_step(move |s: &mut App, d, tx: &mut Tx| {
                    if !tx.by_keys() {
                        hand_built_to(s, i, s.hand_built[i] + f64::from(d), tx, false);
                    }
                }),
        };
        thumb.disabled(s.disabled)
    });
    track
        .key("level")
        .role("group")
        .label("Level")
        .child(el().children(thumbs))
}

fn run(c: &Config, broken: Option<NegativeControl>, full_keyboard_access: bool) -> Runtime<App> {
    let grid = Grid::new(c.min, c.max, c.step).unwrap();
    let mut model = Model::new(grid, c.values.iter().copied())
        .unwrap()
        .with_min_gap(Steps::new(c.gap))
        .unwrap()
        .with_large_step(NonZeroU32::new(c.large).unwrap());
    if c.vertical {
        model = model.with_orientation(Orientation::Vertical);
    }
    let app = App {
        slider: SliderState::new(model),
        dir: if c.rtl {
            LayoutDirection::RightToLeft
        } else {
            LayoutDirection::LeftToRight
        },
        vertical: c.vertical,
        inside: c.inside,
        length: c.length,
        broken,
        hand_built: c.values.clone(),
        hand_built_key_before: None,
        disabled: c.disabled,
        changes: 0,
        commits: 0,
    };
    let mut rt = Runtime::new(app, view, (500.0, 500.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    if c.disabled && broken.is_none() {
        rt.update(|s, tx| descriptor(s.inside).set_disabled(s, true, tx));
    }
    rt.frame(1.0 / 60.0);
    rt
}

fn pattern(c: &Config) -> Pattern {
    Pattern::Slider(Box::new(SliderPattern {
        group_key: "level".into(),
        name: "Level".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        thumbs: c
            .values
            .iter()
            .enumerate()
            .map(|(i, &initial)| ExpectedThumb {
                key: format!("level/thumb/{i}"),
                name: NAMES[i].into(),
                initial,
                value_text: words,
            })
            .collect(),
        min: c.min,
        max: c.max,
        step: c.step,
        large_steps: c.large,
        gap_steps: c.gap,
        orientation: if c.vertical {
            ExpectedOrientation::Vertical
        } else {
            ExpectedOrientation::Horizontal
        },
        rtl: c.rtl,
        thumbs_inside: c.inside,
        disabled: c.disabled,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
    }))
}

fn passes(c: &Config) {
    for fka in [true, false] {
        let mut rt = run(c, None, fka);
        match check_pattern(&mut rt, pattern(c)) {
            Ok(report) => {
                let least = if c.disabled { 50 } else { 300 };
                assert!(
                    report.assertions > least,
                    "fka={fka}: {}",
                    report.assertions
                );
            }
            other => panic!("full keyboard access {fka}: {other:?}"),
        }
    }
}

fn fails_at(c: &Config, broken: NegativeControl, step: &str) {
    let mut rt = run(c, Some(broken), true);
    match check_pattern(&mut rt, pattern(c)) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("the broken slider passed: {other:?}"),
    }
}

#[test]
fn a_horizontal_single_thumb_left_to_right() {
    passes(&config(0.0, 100.0, 1.0, &[35.0]));
}

#[test]
fn a_horizontal_range_right_to_left_with_a_gap() {
    passes(&Config {
        gap: 2,
        rtl: true,
        ..config(0.0, 500.0, 5.0, &[100.0, 300.0])
    });
}

#[test]
fn a_vertical_single_thumb_with_a_custom_large_step_and_decimal_steps() {
    passes(&Config {
        vertical: true,
        large: 6,
        ..config(-12.0, 12.0, 0.5, &[0.0])
    });
}

#[test]
fn a_vertical_three_thumb_range_right_to_left() {
    passes(&Config {
        vertical: true,
        rtl: true,
        gap: 3,
        large: 6,
        ..config(0.0, 100.0, 1.0, &[20.0, 50.0, 80.0])
    });
}

#[test]
fn thumbs_inside_a_horizontal_track_either_way_and_a_vertical_one() {
    passes(&Config {
        inside: true,
        ..config(0.0, 100.0, 1.0, &[35.0])
    });
    passes(&Config {
        inside: true,
        rtl: true,
        gap: 2,
        ..config(0.0, 500.0, 5.0, &[100.0, 300.0])
    });
    passes(&Config {
        inside: true,
        vertical: true,
        large: 6,
        ..config(-12.0, 12.0, 0.5, &[0.0])
    });
}

#[test]
fn thumbs_inside_a_track_no_longer_than_a_thumb_pass_enabled_or_disabled() {
    for disabled in [false, true] {
        passes(&Config {
            inside: true,
            length: 10.0,
            disabled,
            ..config(0.0, 100.0, 1.0, &[35.0])
        });
    }
}

#[test]
fn thumbs_centred_on_their_values_fail_a_check_that_expects_them_inside() {
    let c = config(0.0, 100.0, 1.0, &[35.0]);
    let mut rt = run(&c, None, true);
    let inside = Config {
        inside: true,
        ..c.clone()
    };
    match check_pattern(&mut rt, pattern(&inside)) {
        Err(PatternError::Assertion { step, .. }) => {
            assert!(step.starts_with("start: Low's centre drawn"), "{step}");
        }
        other => panic!("the centred slider passed: {other:?}"),
    }
}

#[test]
fn a_track_that_ends_past_the_last_step() {
    passes(&config(1.0, 10.0, 2.0, &[3.0, 7.0]));
}

#[test]
fn a_tenth_step_right_to_left() {
    passes(&Config {
        rtl: true,
        ..config(0.0, 1.0, 0.1, &[0.3])
    });
}

#[test]
fn disabled_sliders_take_nothing_and_leave_tab() {
    passes(&Config {
        disabled: true,
        ..config(0.0, 100.0, 1.0, &[20.0, 60.0])
    });
    passes(&Config {
        disabled: true,
        vertical: true,
        ..config(0.0, 100.0, 1.0, &[50.0])
    });
}

#[test]
fn a_vertical_slider_left_on_runes_right_to_left_keys_fails() {
    let c = Config {
        vertical: true,
        rtl: true,
        ..config(0.0, 100.0, 1.0, &[50.0])
    };
    fails_at(
        &c,
        NegativeControl::VerticalOnRunesKeys,
        "Right on level/thumb/0",
    );
}

#[test]
fn thumbs_that_cross_fail() {
    fails_at(
        &config(0.0, 100.0, 1.0, &[20.0, 80.0]),
        NegativeControl::Crossing,
        "End on level/thumb/0",
    );
}

#[test]
fn a_slider_that_takes_a_set_value_as_steps_fails() {
    fails_at(
        &config(0.0, 100.0, 1.0, &[50.0]),
        NegativeControl::SetValueAsSteps,
        "AT SetValue halfway between two steps on level/thumb/0",
    );
}

#[test]
fn a_slider_that_commits_on_key_down_fails() {
    fails_at(
        &config(0.0, 100.0, 1.0, &[50.0]),
        NegativeControl::CommitOnKeyDown,
        "Up on level/thumb/0: commit callbacks",
    );
}

/// Rune refuses an assistive step on a disabled element, so a hand-built slider that doesn't
/// check its own disabled flag still takes none, and passes the disabled check.
#[test]
fn a_disabled_slider_without_its_own_guard_still_takes_no_at_steps() {
    let c = Config {
        disabled: true,
        ..config(0.0, 100.0, 1.0, &[50.0])
    };
    let mut rt = run(&c, Some(NegativeControl::UnguardedDisabled), true);
    if let Err(error) = check_pattern(&mut rt, pattern(&c)) {
        panic!("expected a pass: {error:?}");
    }
}
