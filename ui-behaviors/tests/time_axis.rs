use ui_behaviors::time_axis::{Tick, TimeRange, duration_text};

fn range(start: f64, end: f64) -> TimeRange {
    TimeRange::new(start, end).unwrap_or_else(|| panic!("{start} to {end}"))
}

fn times(start: f64, end: f64, most: usize) -> Vec<f64> {
    let ticks = range(start, end).ticks(most);
    ticks.into_iter().map(|tick| tick.at).collect()
}

fn texts(start: f64, end: f64, most: usize) -> Vec<String> {
    let ticks = range(start, end).ticks(most);
    ticks.into_iter().map(|tick| tick.text).collect()
}

#[test]
fn a_range_is_finite_and_never_ends_before_it_starts() {
    let r = range(-5.0, 20.0);
    assert_eq!((r.start(), r.end()), (-5.0, 20.0));
    assert!(TimeRange::new(3.0, 3.0).is_some());
    assert_eq!(TimeRange::new(3.0, 2.0), None);
    for (start, end) in [
        (f64::NAN, 1.0),
        (0.0, f64::NAN),
        (0.0, f64::INFINITY),
        (f64::NEG_INFINITY, 0.0),
        (f64::INFINITY, f64::INFINITY),
        // Both are finite, and the time between them isn't.
        (f64::MIN, f64::MAX),
    ] {
        assert_eq!(TimeRange::new(start, end), None, "{start} to {end}");
    }
}

#[test]
fn a_covering_range_runs_from_the_earliest_start_to_the_latest_end() {
    // The last span starts last and ends before the one above it.
    let spans = [
        (100.0, 200.0),
        (40.0, 10.0),
        (600.0, 1400.0),
        (900.0, 300.0),
    ];
    assert_eq!(TimeRange::covering(spans), Some(range(40.0, 2000.0)));
    assert_eq!(TimeRange::covering([]), None);
    // A negative duration ends a span where it starts.
    let backwards = [(0.0, 50.0), (80.0, -70.0)];
    assert_eq!(TimeRange::covering(backwards), Some(range(0.0, 80.0)));
    let broken = [
        (f64::NAN, 10.0),
        (5.0, f64::NAN),
        (7.0, f64::INFINITY),
        (f64::NEG_INFINITY, 1.0),
    ];
    assert_eq!(TimeRange::covering(broken), None);
    let one_real = broken.into_iter().chain([(20.0, 10.0)]);
    assert_eq!(TimeRange::covering(one_real), Some(range(20.0, 30.0)));
}

#[test]
fn a_time_falls_between_0_at_the_start_and_1_at_the_end() {
    let r = range(500.0, 1500.0);
    for (at, fraction) in [
        (500.0, 0.0),
        (750.0, 0.25),
        (1500.0, 1.0),
        (499.0, 0.0),
        (1501.0, 1.0),
        (f64::NEG_INFINITY, 0.0),
        (f64::INFINITY, 1.0),
        (f64::NAN, 0.0),
    ] {
        assert_eq!(r.fraction(at), fraction, "{at}");
    }
}

#[test]
fn a_bar_covers_the_part_of_its_span_that_is_in_the_range() {
    assert_eq!(range(0.0, 2000.0).place(500.0, 500.0), (0.25, 0.25));
    let r = range(500.0, 1500.0);
    // Past the start, past the end, and past both.
    assert_eq!(r.place(0.0, 1000.0), (0.0, 0.5));
    assert_eq!(r.place(1250.0, 1000.0), (0.75, 0.25));
    assert_eq!(r.place(0.0, 5000.0), (0.0, 1.0));
    // All before the range, and all after it.
    assert_eq!(r.place(0.0, 100.0), (0.0, 0.0));
    assert_eq!(r.place(3000.0, 10.0), (1.0, 0.0));
    // No duration, and a negative one.
    assert_eq!(r.place(1000.0, 0.0), (0.5, 0.0));
    assert_eq!(r.place(1000.0, -300.0), (0.5, 0.0));
}

#[test]
fn a_range_with_no_length_puts_everything_at_its_start() {
    let r = range(1250.0, 1250.0);
    for at in [0.0, 1250.0, 9000.0] {
        assert_eq!(r.fraction(at), 0.0, "{at}");
    }
    assert_eq!(r.place(1250.0, 400.0), (0.0, 0.0));
    let ticks: Vec<(f64, f64, String)> = (r.ticks(6).into_iter())
        .map(
            |Tick {
                 at, fraction, text, ..
             }| (at, fraction, text),
        )
        .collect();
    assert_eq!(ticks, [(1250.0, 0.0, "1.25 sec".to_owned())]);
    assert_eq!(r.ticks(0), []);
}

#[test]
fn ticks_fall_on_round_times_with_space_for_their_text() {
    assert_eq!(times(0.0, 2000.0, 6), [0.0, 500.0, 1000.0, 1500.0]);
    assert_eq!(times(0.0, 1.0, 6), [0.0, 0.2, 0.4, 0.6, 0.8]);
    assert_eq!(times(120.0, 980.0, 4), [200.0, 400.0, 600.0]);
    // 800 has no step of 200 after it.
    assert_eq!(times(0.0, 820.0, 6), [0.0, 200.0, 400.0, 600.0]);
    assert_eq!(times(0.0, 920.0, 6), [0.0, 200.0, 400.0, 600.0]);
    assert_eq!(times(0.0, 1000.0, 6), [0.0, 200.0, 400.0, 600.0, 800.0]);
    // Nine times 0.1 is short of 0.9 when it adds up step by step.
    assert_eq!(times(0.6, 1.1, 5), [0.6, 0.7, 0.8, 0.9, 1.0]);
    // The range starts on a tick, which 0.07 / 0.01 puts just past it.
    assert_eq!(times(0.07, 0.11, 3), [0.07, 0.08, 0.09]);
    // Sums that start just past 0.3 and end just short of 0.8.
    assert_eq!(times(0.1 + 0.2, 0.75, 4), [0.3, 0.4, 0.5, 0.6]);
    assert_eq!(times(0.0, 0.1 + 0.7, 4), [0.0, 0.2, 0.4, 0.6]);
    // Times before 0, such as those before a page was ready.
    assert_eq!(times(-500.0, 500.0, 4), [-400.0, -200.0, 0.0, 200.0]);
}

#[test]
fn a_range_with_space_for_one_round_time_shows_it_alone() {
    assert_eq!(times(120.0, 980.0, 2), [500.0]);
    assert_eq!(times(2010.0, 5900.0, 1), [4000.0]);
    // Steps of 5, and neither 0 nor 5 is in the range.
    assert_eq!(times(0.5, 4.52, 1), []);
    assert_eq!(times(0.0, 10.0, 0), []);
}

#[test]
fn every_tick_of_an_axis_reads_in_one_unit() {
    assert_eq!(
        texts(0.0, 1000.0, 6),
        ["0 sec", "0.2 sec", "0.4 sec", "0.6 sec", "0.8 sec"]
    );
    assert_eq!(texts(0.0, 900.0, 4), ["0 ms", "200 ms", "400 ms", "600 ms"]);
    assert_eq!(
        texts(-500.0, 500.0, 4),
        ["-400 ms", "-200 ms", "0 ms", "200 ms"]
    );
    // Round as they read, and not 50,000 ms apart.
    assert_eq!(
        texts(0.0, 300_000.0, 6),
        ["0 min", "1 min", "2 min", "3 min", "4 min"]
    );
    assert_eq!(times(0.0, 300_000.0, 6)[1..3], [60_000.0, 120_000.0]);
    assert_eq!(
        texts(0.0, 90_000_000.0, 3),
        ["0 min", "500 min", "1,000 min"]
    );
}

#[test]
fn ticks_a_step_apart_read_differently_however_late_the_range() {
    assert_eq!(
        texts(5000.0, 5004.0, 6),
        ["5 sec", "5.001 sec", "5.002 sec", "5.003 sec"]
    );
    assert_eq!(
        texts(120_000.0, 120_050.0, 6),
        ["2 min", "2.0002 min", "2.0004 min", "2.0006 min"]
    );
    // 50 microseconds, ten minutes in.
    assert_eq!(
        texts(600_000.0, 600_000.05, 6),
        [
            "10 min",
            "10.0000002 min",
            "10.0000004 min",
            "10.0000006 min"
        ]
    );
}

#[test]
fn a_range_too_late_for_an_f64_to_tell_its_steps_apart_has_one_tick() {
    // The next `f64` after this one is 0.125 later, and a step would be 0.12.
    assert_eq!(times(1e15, 1e15 + 0.5, 6), [1e15]);
    assert_eq!(times(1.0, 1f64.next_up(), 6), [1.0]);
    // However many ticks an app allows, this ends.
    assert_eq!(times(-10.0, (-10f64).next_up(), usize::MAX), [-10.0]);
    assert_eq!(times(0.0, 1000.0, usize::MAX), [0.0]);
}

#[test]
fn ticks_stay_in_the_longest_range_there_is() {
    for (start, end) in [(0.0, f64::MAX), (f64::MIN, 0.0)] {
        let times = times(start, end, 4);
        assert!(times.len() > 1, "{times:?}");
        assert!(
            times.iter().all(|&at| start <= at && at <= end),
            "{times:?}"
        );
    }
}

/// The milliseconds a tick's text says.
fn read(text: &str) -> f64 {
    let (number, unit) = text.split_once(' ').expect("a number and a unit");
    let size = match unit {
        "ms" => 1.0,
        "sec" => 1000.0,
        "min" => 60_000.0,
        _ => panic!("{text}"),
    };
    number.replace(',', "").parse::<f64>().expect("a number") * size
}

#[test]
fn ticks_hold_to_their_rules_over_many_ranges() {
    let starts = [
        0.0, 0.07, 3.0, 120.0, -500.0, -0.35, 999.0, 5000.0, 59_990.0, 120_000.0, 7.25e6, 1.7e12,
    ];
    let lengths = [
        0.01, 0.7, 1.0, 8.6, 50.0, 860.0, 2000.0, 12_345.0, 61_000.0, 300_000.0, 7.2e6, 9e8,
    ];
    let mut checked = 0;
    for (start, length) in starts
        .into_iter()
        .flat_map(|start| lengths.map(|length| (start, length)))
    {
        for most in 1..=12 {
            let r = range(start, start + length);
            let ticks = r.ticks(most);
            let what = format!("{start} + {length} at most {most}: {ticks:?}");
            assert!(ticks.len() <= most, "{what}");
            // The widest step for two or more ticks is shorter than the range.
            assert!(most == 1 || !ticks.is_empty(), "{what}");
            let units: Vec<&str> = (ticks.iter())
                .map(|tick| tick.text.split_once(' ').expect("a unit").1)
                .collect();
            assert!(units.windows(2).all(|pair| pair[0] == pair[1]), "{what}");
            let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * length + 1e-12 * start.abs();
            for tick in &ticks {
                let inside = r.start() <= tick.at && tick.at <= r.end();
                let edge = near(tick.at, r.start()) || near(tick.at, r.end());
                assert!(inside || edge, "{what}");
                assert_eq!(tick.fraction, r.fraction(tick.at), "{what}");
                assert!(near(read(&tick.text), tick.at), "{what}");
            }
            for pair in ticks.windows(2) {
                assert!(pair[0].at < pair[1].at, "{what}");
                assert_ne!(pair[0].text, pair[1].text, "{what}");
            }
            let [first, second, ..] = ticks.as_slice() else {
                continue;
            };
            let step = second.at - first.at;
            for (i, tick) in ticks.iter().enumerate() {
                assert!(near(tick.at, first.at + i as f64 * step), "{what}");
            }
            let last = ticks[ticks.len() - 1].at;
            assert!(
                last + step <= r.end() || near(last + step, r.end()),
                "{what}"
            );
            // 1, 2 or 5 times a power of ten, in the unit the axis reads in.
            let unit = read(&format!("1 {}", units[0]));
            let digit = format!("{:.6e}", step / unit);
            assert!(
                ["1.000000e", "2.000000e", "5.000000e"]
                    .iter()
                    .any(|round| digit.starts_with(round))
                    || step < 1e-6 * start.abs(),
                "{digit} in {what}"
            );
            checked += 1;
        }
    }
    assert!(checked > 1000, "{checked} ranges had two ticks or more");
}

#[test]
fn a_time_reads_in_milliseconds_seconds_or_minutes() {
    for (milliseconds, text) in [
        (0.0, "0 ms"),
        (2.54, "2.5 ms"),
        (9.0, "9 ms"),
        (12.5, "13 ms"),
        (340.0, "340 ms"),
        (1000.0, "1 sec"),
        (1250.0, "1.25 sec"),
        (1005.0, "1.01 sec"),
        (59_000.0, "59 sec"),
        (60_000.0, "1 min"),
        (90_000.0, "1.5 min"),
        (5_400_000.0, "90 min"),
        (72_000_000.0, "1,200 min"),
        (-1500.0, "-1.5 sec"),
        (-0.04, "0 ms"),
        (f64::NAN, ""),
        (f64::INFINITY, ""),
    ] {
        assert_eq!(duration_text(milliseconds), text, "{milliseconds}");
    }
}
