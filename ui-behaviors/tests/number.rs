use ui_behaviors::number::{
    self, Arrows, Grid, GridError, Move, Separators, Size, decimals_of, step_from_key,
};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods, Orientation};

fn grid(min: f64, max: f64, step: f64) -> Grid {
    Grid::new(min, max, step).unwrap()
}

fn separators(decimal: char, group: Option<char>) -> Separators {
    Separators::new(decimal, group).unwrap()
}

fn english() -> Separators {
    separators('.', Some(','))
}

fn german() -> Separators {
    separators(',', Some('.'))
}

#[test]
fn decimals_count_the_places_a_value_is_written_with() {
    for (value, places) in [
        (1.0, 0),
        (100.0, 0),
        (0.0, 0),
        (-0.0, 0),
        (0.25, 2),
        (-0.125, 3),
        (1234.5, 1),
        (1e-7, 7),
        (1.5e-7, 8),
        (0.1 + 0.2, 17),
    ] {
        assert_eq!(decimals_of(value), places, "{value}");
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(decimals_of(value), 0, "{value}");
    }
}

#[test]
fn a_grid_refuses_bounds_and_steps_it_cannot_count_exactly() {
    for (min, max, step, error) in [
        (f64::NAN, 1.0, 1.0, GridError::NonFinite),
        (0.0, f64::INFINITY, 1.0, GridError::NonFinite),
        (0.0, 1.0, f64::NEG_INFINITY, GridError::NonFinite),
        (-f64::MAX, f64::MAX, 1e300, GridError::NonFinite),
        (0.0, 1.0, 0.0, GridError::NonPositiveStep),
        (0.0, 1.0, -0.1, GridError::NonPositiveStep),
        (1.0, 0.0, 0.1, GridError::ReversedRange),
        (0.0, 2_147_483_648.0, 1.0, GridError::TooManySteps),
        (1e-30, 1e30, 1e20, GridError::UnresolvableStep),
        (1e16, 1e16 + 4.0, 1.0, GridError::StepBelowPrecision),
    ] {
        assert_eq!(
            Grid::new(min, max, step),
            Err(error),
            "{min}..{max} by {step}"
        );
    }
    assert_eq!(grid(0.0, 2_147_483_647.0, 1.0).steps(), i32::MAX as u32);
}

#[test]
fn a_grid_ends_on_the_last_step_at_or_below_max() {
    for (min, max, step, steps, end, decimals) in [
        (0.0, 100.0, 3.0, 33, 99.0, 0),
        (1.0, 10.0, 2.0, 4, 9.0, 0),
        (0.0, 0.3, 0.1, 3, 0.3, 1),
        (-5.0, -1.0, 3.0, 1, -2.0, 0),
        (0.05, 1.0, 0.1, 9, 0.95, 2),
        (-12.0, 12.0, 0.25, 96, 12.0, 2),
    ] {
        let g = grid(min, max, step);
        assert_eq!(
            (g.steps(), g.end(), g.decimals()),
            (steps, end, decimals),
            "{min}..{max} by {step}"
        );
        assert_eq!((g.min(), g.max(), g.step()), (min, max, step));
    }
}

#[test]
fn snapping_lands_on_the_nearest_step_without_float_noise() {
    for (min, max, step, value, snapped) in [
        (0.0, 1.0, 0.1, 0.30000000000000004, 0.3),
        (1.0, 100.0, 5.0, 7.0, 6.0),
        (-10.0, 10.0, 0.5, -3.4, -3.5),
        (0.0, 100.0, 3.0, 100.0, 99.0),
        (0.0, 1.0, 0.1, 0.15, 0.2),
        (0.0, 1.0, 0.1, 0.149_99, 0.1),
        (-12.0, 12.0, 0.5, -0.25, 0.0),
        (-12.0, 12.0, 0.5, -0.2500001, -0.5),
        (0.0, 1.0, 0.1, -5.0, 0.0),
        (0.0, 1.0, 0.1, 7.0, 1.0),
    ] {
        assert_eq!(
            grid(min, max, step).snap(value),
            snapped,
            "{value} on {min}..{max} by {step}"
        );
    }
}

#[test]
fn steps_add_exactly_however_many_are_taken() {
    let tenths = grid(0.0, 1.0, 0.1);
    let mut value = 0.0;
    for _ in 0..3 {
        value = tenths.step_by(value, 1);
    }
    assert_eq!(value, 0.3, "not 0.30000000000000004");
    for _ in 0..4 {
        value = tenths.step_by(value, 1);
    }
    assert_eq!(value, 0.7);
    assert_eq!(grid(0.0, 1.0, 1e-7).step_by(0.0, 1), 1e-7);

    let cents = grid(98_765_432_100.0, 98_765_432_200.0, 0.01);
    assert_eq!(cents.snap(98_765_432_101.23), 98_765_432_101.23);
    assert_eq!(cents.step_by(98_765_432_101.23, 1), 98_765_432_101.24);
    assert_eq!(cents.step_by(98_765_432_101.23, -123), 98_765_432_100.0);
}

#[test]
fn every_value_the_grid_makes_reads_back_as_its_own_step() {
    let fifths = grid(1e15, 1e15 + 1.0, 0.2);
    let ticks = [
        1e15,
        1e15 + 0.25,
        1e15 + 0.375,
        1e15 + 0.625,
        1e15 + 0.75,
        1e15 + 1.0,
    ];
    for (k, &tick) in ticks.iter().enumerate() {
        assert_eq!(
            fifths.step_by(fifths.min(), k as i64),
            tick,
            "the f64 nearest 1e15 + 0.2 × {k}"
        );
        assert_eq!(fifths.snap(tick), tick, "{tick} snaps to itself");
        assert_eq!(fifths.step_by(tick, 0), tick, "{tick} by 0");
        assert_eq!(
            fifths.step_by(tick, -1),
            ticks[k.saturating_sub(1)],
            "{tick} by -1"
        );
        assert_eq!(
            fifths.step_by(tick, 1),
            ticks[(k + 1).min(5)],
            "{tick} by 1"
        );
    }
}

#[test]
fn a_grid_from_zero_to_the_largest_f64_has_its_two_values() {
    let whole = grid(0.0, f64::MAX, f64::MAX);
    assert_eq!((whole.steps(), whole.end()), (1, f64::MAX));
    assert_eq!(whole.step_by(0.0, 1), f64::MAX);
    assert_eq!(whole.snap(1e308), f64::MAX);
    assert_eq!(grid(-f64::MAX, 0.0, f64::MAX).step_by(0.0, -1), -f64::MAX);
}

#[test]
fn a_value_off_the_grid_takes_its_first_step_to_the_grid_value_beside_it() {
    let ones = grid(0.0, 10.0, 1.0);
    for (value, steps, landed) in [
        (1.5, 1, 2.0),
        (1.5, -1, 1.0),
        (1.5, 3, 4.0),
        (2.5, -2, 1.0),
        (1.5, 0, 2.0),
        (2.0, 1, 3.0),
        (2.0, 0, 2.0),
        (10.0, 1, 10.0),
        (0.0, -1, 0.0),
    ] {
        assert_eq!(ones.step_by(value, steps), landed, "{value} by {steps}");
    }
}

#[test]
fn a_value_beyond_an_end_counts_its_steps_from_where_it_is() {
    let ones = grid(0.0, 10.0, 1.0);
    for (value, steps, landed) in [
        (-3.0, 1, 0.0),
        (-3.0, 5, 2.0),
        (-3.5, 4, 0.0),
        (-3.5, 5, 1.0),
        (12.0, -1, 10.0),
        (12.0, -5, 7.0),
        (1e300, -1, 10.0),
    ] {
        assert_eq!(ones.step_by(value, steps), landed, "{value} by {steps}");
    }
}

#[test]
fn a_value_far_past_an_end_steps_from_where_it_is_then_clamps() {
    let up = grid(1e-16, 9e20, 4e20);
    for (value, steps, landed) in [
        (1e30, -10, 8e20),
        (1e30, -2_499_999_999, 4e20),
        (1e30, -2_500_000_000, 1e-16),
        (2.1e21, -4, 8e20),
        (2.1e21, -5, 4e20),
    ] {
        assert_eq!(up.step_by(value, steps), landed, "{value} by {steps}");
    }
    let down = grid(-9e20, -1e-16, 4e20);
    for (value, steps, landed) in [(-1e30, 10, -9e20), (-2.3e21, 4, -9e20), (-2.3e21, 5, -5e20)] {
        assert_eq!(down.step_by(value, steps), landed, "{value} by {steps}");
    }
}

#[test]
fn float_noise_from_outside_is_off_the_grid_until_snapped() {
    let tenths = grid(0.0, 1.0, 0.1);
    let noisy = 0.1 + 0.2;
    assert_eq!(tenths.step_by(noisy, -1), 0.3, "just above 0.3");
    assert_eq!(tenths.step_by(noisy, 1), 0.4);
    assert_eq!(tenths.step_by(tenths.snap(noisy), -1), 0.2);
}

#[test]
fn values_that_are_not_finite_never_panic() {
    let halves = grid(0.0, 10.0, 0.5);
    assert!(halves.snap(f64::NAN).is_nan());
    assert_eq!(halves.snap(f64::INFINITY), 10.0);
    assert_eq!(halves.snap(f64::NEG_INFINITY), 0.0);
    assert!(halves.step_by(f64::NAN, 1).is_nan());
    assert_eq!(halves.step_by(f64::INFINITY, -1), 10.0);
    assert_eq!(halves.step_by(f64::INFINITY, i64::MIN), 10.0);
    assert_eq!(halves.step_by(f64::NEG_INFINITY, 1), 0.0);
    assert_eq!(halves.step_by(f64::NEG_INFINITY, i64::MAX), 0.0);
    assert_eq!(halves.step_by(5.0, i64::MAX), 10.0);
    assert_eq!(halves.step_by(5.0, i64::MIN), 0.0);
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(number::format(value, 2, english()), "", "{value}");
    }
}

#[test]
fn format_writes_fixed_decimals_with_the_separators() {
    let plain = separators('.', None);
    for (value, decimals, separators, text) in [
        (1234.5, 1, english(), "1,234.5"),
        (1234.5, 1, german(), "1.234,5"),
        (1234.5, 2, english(), "1,234.50"),
        (-1234.5, 1, english(), "-1,234.5"),
        (5.0, 2, english(), "5.00"),
        (0.0001, 4, english(), "0.0001"),
        (123.0, 0, english(), "123"),
        (1000.0, 0, english(), "1,000"),
        (1_234_567.0, 0, plain, "1234567"),
        (1e21, 0, english(), "1,000,000,000,000,000,000,000"),
        (0.0, 3, german(), "0,000"),
    ] {
        assert_eq!(
            number::format(value, decimals, separators),
            text,
            "{value} to {decimals}"
        );
    }
}

#[test]
fn format_rounds_the_written_digits_half_away_from_zero() {
    for (value, decimals, text) in [
        (1.23456, 3, "1.235"),
        (1234.5, 0, "1,235"),
        (0.125, 2, "0.13"),
        (-2.5, 0, "-3"),
        (1.005, 2, "1.01"),
        (0.994, 2, "0.99"),
        (0.995, 2, "1.00"),
        (999.96, 1, "1,000.0"),
        (9.5, 0, "10"),
        (0.04, 1, "0.0"),
        (0.05, 1, "0.1"),
        (1e-7, 2, "0.00"),
        (-0.001, 1, "0.0"),
        (-0.0, 0, "0"),
    ] {
        assert_eq!(
            number::format(value, decimals, english()),
            text,
            "{value} to {decimals}"
        );
    }
}

#[test]
fn parse_reads_plain_and_grouped_numbers() {
    for (text, value) in [
        ("1234.5", 1234.5),
        ("1,234.5", 1234.5),
        ("-.5", -0.5),
        ("+5", 5.0),
        (" 42 ", 42.0),
        ("1.", 1.0),
        ("007", 7.0),
        ("- 1,2", -12.0),
    ] {
        assert_eq!(number::parse(text, english()), Some(value), "{text:?}");
    }
    for text in [
        "",
        " ",
        "-",
        ".",
        "abc",
        "1.2.3",
        "1e5",
        "inf",
        "NaN",
        "1-",
        "(5)",
        "--1",
        "+-1",
        "1,234.98,7654",
    ] {
        assert_eq!(number::parse(text, english()), None, "{text:?}");
    }
    assert_eq!(number::parse("1.234,5", german()), Some(1234.5));
    assert_eq!(number::parse("1,5.3", german()), None);
    assert_eq!(number::parse(&"9".repeat(400), english()), None);
}

#[test]
fn parse_reads_the_separators_people_type() {
    let french = separators(',', Some('\u{202F}'));
    for text in ["1\u{202F}234,5", "1 234,5", "1\u{A0}234,5", "1234,5"] {
        assert_eq!(number::parse(text, french), Some(1234.5), "{text:?}");
    }
    assert_eq!(
        number::parse("12.5", french),
        Some(12.5),
        "a point where it doesn't group"
    );
    let swiss = separators('.', Some('\u{2019}'));
    for text in ["1\u{2019}234.5", "1'234.5"] {
        assert_eq!(number::parse(text, swiss), Some(1234.5), "{text:?}");
    }
    for (text, value) in [
        ("１２", 12.0),
        ("１２．５", 12.5),
        ("１，２３４", 1234.0),
        ("－１２", -12.0),
        ("＋１２", 12.0),
        ("\u{2212}12", -12.0),
        ("\u{2013}12", -12.0),
    ] {
        assert_eq!(number::parse(text, english()), Some(value), "{text:?}");
    }
}

#[test]
fn parse_skips_the_marks_intl_writes_in_right_to_left_text() {
    let embeddings_and_overrides = '\u{202A}'..='\u{202E}';
    let isolates = '\u{2066}'..='\u{2069}';
    let marks = ['\u{FEFF}', '\u{200E}', '\u{200F}', '\u{061C}'];
    for mark in marks
        .into_iter()
        .chain(embeddings_and_overrides)
        .chain(isolates)
    {
        let text = format!("{mark}-1{mark},234{mark}.5{mark}");
        assert_eq!(number::parse(&text, english()), Some(-1234.5), "{text:?}");
        assert!(number::is_partial(&text, english(), true), "{text:?}");
    }
}

#[test]
fn a_minus_zero_parses_to_zero_without_a_sign() {
    for text in ["-0", "\u{FE63}0", "-0.000", "-.0"] {
        let value = number::parse(text, english());
        assert_eq!(value.map(f64::to_bits), Some(0f64.to_bits()), "{text:?}");
    }
    assert_eq!(number::parse("-0.5", english()), Some(-0.5));
}

#[test]
fn is_partial_accepts_what_could_still_become_a_number() {
    for text in ["", "-", "+", ".", "1.", "-.", "1,", "1,234.5", "\u{2212}"] {
        assert!(number::is_partial(text, english(), true), "{text:?}");
    }
    for text in ["1a", "1.5,", "1.2.", "--", "1-", "$1"] {
        assert!(!number::is_partial(text, english(), true), "{text:?}");
    }
    for text in ["-", "-1", "\u{2212}", "－１"] {
        assert!(!number::is_partial(text, english(), false), "{text:?}");
    }
    assert!(number::is_partial("1", english(), false));
}

#[test]
fn separators_that_parse_could_not_read_back_are_refused() {
    for (decimal, group) in [
        ('.', Some('.')),
        (',', Some(',')),
        ('1', None),
        ('.', Some('0')),
        ('-', None),
        ('.', Some('+')),
        ('.', Some('\u{2212}')),
        ('.', Some('\u{2013}')),
        ('\u{FE62}', None),
        ('\u{FF0E}', None),
        (' ', None),
        ('\u{200F}', None),
        ('\u{A0}', Some('\u{202F}')),
        ('\'', Some('\u{2019}')),
    ] {
        assert_eq!(
            Separators::new(decimal, group),
            None,
            "{decimal:?} and {group:?}"
        );
    }
    for (decimal, group) in [
        ('.', Some(',')),
        (',', Some('.')),
        (',', Some(' ')),
        (',', Some('\u{202F}')),
        ('.', Some('\u{2019}')),
        ('.', None),
        ('\u{66B}', Some('\u{66C}')),
    ] {
        let s = Separators::new(decimal, group).expect("readable separators");
        assert_eq!((s.decimal(), s.group()), (decimal, group));
    }
}

fn key(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};
const ALT: Mods = Mods {
    alt: true,
    ..Mods::NONE
};

const fn all(orientation: Orientation, dir: LayoutDirection) -> Arrows {
    Arrows::All { orientation, dir }
}

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

#[test]
fn keys_map_to_moves_as_the_aria_patterns_list_them() {
    let horizontal = all(Orientation::Horizontal, LTR);
    let both = Mods {
        shift: true,
        alt: true,
        ..Mods::NONE
    };
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let secondary = Mods {
        secondary: true,
        ..Mods::NONE
    };
    for (name, mods, expected) in [
        (KeyName::Up, Mods::NONE, Some(Move::Up(Size::Step))),
        (KeyName::Right, Mods::NONE, Some(Move::Up(Size::Step))),
        (KeyName::Down, Mods::NONE, Some(Move::Down(Size::Step))),
        (KeyName::Left, Mods::NONE, Some(Move::Down(Size::Step))),
        (KeyName::PageUp, Mods::NONE, Some(Move::Up(Size::Large))),
        (KeyName::PageDown, Mods::NONE, Some(Move::Down(Size::Large))),
        (KeyName::Home, Mods::NONE, Some(Move::Min)),
        (KeyName::End, Mods::NONE, Some(Move::Max)),
        (KeyName::Left, SHIFT, Some(Move::Down(Size::Large))),
        (KeyName::Down, ALT, Some(Move::Down(Size::Small))),
        (KeyName::Up, both, Some(Move::Up(Size::Large))),
        (KeyName::Home, SHIFT, Some(Move::Min)),
        (KeyName::PageUp, ALT, Some(Move::Up(Size::Large))),
        (KeyName::Up, primary, None),
        (KeyName::Up, secondary, None),
        (KeyName::Home, primary, None),
        (KeyName::Enter, Mods::NONE, None),
        (KeyName::Tab, Mods::NONE, None),
        (KeyName::Text("a"), Mods::NONE, None),
    ] {
        assert_eq!(
            step_from_key(&key(name, mods), horizontal),
            expected,
            "{name:?} with {mods:?}"
        );
    }
}

#[test]
fn right_to_left_swaps_left_and_right_only_on_a_horizontal_control() {
    for (arrows, name, expected) in [
        (
            all(Orientation::Horizontal, RTL),
            KeyName::Right,
            Move::Down(Size::Step),
        ),
        (
            all(Orientation::Horizontal, RTL),
            KeyName::Left,
            Move::Up(Size::Step),
        ),
        (
            all(Orientation::Horizontal, RTL),
            KeyName::Up,
            Move::Up(Size::Step),
        ),
        (
            all(Orientation::Vertical, RTL),
            KeyName::Right,
            Move::Up(Size::Step),
        ),
        (
            all(Orientation::Vertical, RTL),
            KeyName::Left,
            Move::Down(Size::Step),
        ),
        (
            all(Orientation::Vertical, LTR),
            KeyName::Right,
            Move::Up(Size::Step),
        ),
    ] {
        assert_eq!(
            step_from_key(&key(name, Mods::NONE), arrows),
            Some(expected),
            "{name:?} on {arrows:?}"
        );
    }
}

#[test]
fn a_spin_button_leaves_left_and_right_to_the_caret() {
    for (name, expected) in [
        (KeyName::Left, None),
        (KeyName::Right, None),
        (KeyName::Up, Some(Move::Up(Size::Step))),
        (KeyName::Down, Some(Move::Down(Size::Step))),
        (KeyName::Home, Some(Move::Min)),
        (KeyName::PageDown, Some(Move::Down(Size::Large))),
    ] {
        assert_eq!(
            step_from_key(&key(name, Mods::NONE), Arrows::UpDown),
            expected,
            "{name:?}"
        );
    }
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn within(&mut self, low: i64, high: i64) -> i64 {
        low + self.below((high - low + 1) as u64) as i64
    }
}

fn decimal(units: i64, places: u32) -> f64 {
    format!("{units}e-{places}").parse().unwrap()
}

struct Walk {
    grid: Grid,
    min_units: i64,
    step_units: i64,
    places: u32,
    steps: i64,
}

const USUAL_STEPS: [(u32, i64); 4] = [(1, 1), (2, 25), (7, 1), (0, 3)];

impl Walk {
    fn random(random: &mut Xorshift) -> Walk {
        let (places, step_units) = match USUAL_STEPS.get(random.below(8) as usize) {
            Some(&usual) => usual,
            None => (random.below(8) as u32, random.within(1, 2000)),
        };
        let reach =
            [10, 1_000, 1_000_000, 1_000_000_000, 1_000_000_000_000][random.below(5) as usize];
        let min_units = random.within(-reach, reach);
        let steps = random.within(0, 400);
        let past_end = random.within(0, step_units - 1);
        let max_units = min_units + steps * step_units + past_end;
        let grid = Grid::new(
            decimal(min_units, places),
            decimal(max_units, places),
            decimal(step_units, places),
        )
        .unwrap();
        Walk {
            grid,
            min_units,
            step_units,
            places,
            steps,
        }
    }

    fn value(&self, k: i64) -> f64 {
        decimal(self.min_units + k * self.step_units, self.places)
    }
}

#[test]
fn a_walk_stays_on_the_decimal_grid_values_after_any_number_of_steps() {
    let mut random = Xorshift(0x2545_f491_4f6c_dd1d);
    for _ in 0..2000 {
        let walk = Walk::random(&mut random);
        let g = &walk.grid;
        assert_eq!(i64::from(g.steps()), walk.steps, "{g:?}");
        assert_eq!(g.end(), walk.value(walk.steps), "{g:?}");
        let mut k = random.within(0, walk.steps);
        let mut value = g.step_by(g.min(), k);
        for _ in 0..30 {
            assert_eq!(value, walk.value(k), "step {k} of {g:?}");
            assert_eq!(g.snap(value), value, "step {k} of {g:?} snaps to itself");
            assert!(
                decimals_of(value) <= g.decimals(),
                "{value} shows no float noise on {g:?}"
            );
            let steps = random.within(-40, 40);
            value = g.step_by(value, steps);
            k = (k + steps).clamp(0, walk.steps);
        }
    }
}

#[test]
fn stepping_up_then_down_returns_to_the_start() {
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2000 {
        let walk = Walk::random(&mut random);
        let g = &walk.grid;
        let k = random.within(0, walk.steps);
        let steps = random.within(-k, walk.steps - k);
        let start = g.step_by(g.min(), k);
        let there = g.step_by(start, steps);
        assert_eq!(
            g.step_by(there, -steps),
            start,
            "{steps} from step {k} of {g:?}"
        );
    }
}

#[test]
fn a_formatted_value_on_the_grid_parses_back_to_itself() {
    let pool = [
        '.', ',', '\'', '\u{2019}', ' ', '\u{A0}', '\u{202F}', '\u{66B}', '\u{66C}', '_', 'x', '-',
        '1', '\u{FF0C}', '\u{200F}',
    ];
    let mut random = Xorshift(0xd1b5_4a32_d192_ed03);
    let mut formatted = 0;
    while formatted < 2000 {
        let decimal_char = pool[random.below(pool.len() as u64) as usize];
        let group = match random.below(pool.len() as u64 + 1) as usize {
            i if i == pool.len() => None,
            i => Some(pool[i]),
        };
        let Some(separators) = Separators::new(decimal_char, group) else {
            continue;
        };
        let walk = Walk::random(&mut random);
        let k = random.within(0, walk.steps);
        let value = walk.grid.step_by(walk.grid.min(), k);
        let text = number::format(value, walk.grid.decimals(), separators);
        assert!(
            number::is_partial(&text, separators, true),
            "{text:?} with {separators:?}"
        );
        assert_eq!(
            number::parse(&text, separators),
            Some(value),
            "{text:?} with {separators:?}"
        );
        formatted += 1;
    }
}
