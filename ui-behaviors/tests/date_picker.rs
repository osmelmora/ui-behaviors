//! Ported from the test names in vercel-labs/ui's `packages/core/test/date-picker.test.ts`, with
//! the rulings of the pickers design review. vercel's tests of the page's language, controlled
//! values, forms, the hidden inputs and fieldsets have nothing to port: those features are left
//! out or the adapter's. Its parts' tests (the trigger's name, Clear's focus) are the adapter's.

use ui_behaviors::calendar::{Calendar, Config, Days, Mode, RangeRules, Refused, Value};
use ui_behaviors::date::{Date, FieldOrder, Month, Weekday, format_numeric, parse_numeric};
use ui_behaviors::date_picker::{InputKey, ModeError, Outcome};
use ui_behaviors::{DatePicker, KeyName, KeyPress, LayoutDirection, Mods};

fn d(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

fn m(year: i32, month: u32) -> Month {
    Month::new(year, month).unwrap()
}

/// vercel's tests run on Sunday weeks in October 2026, with today the 16th.
fn config(mode: Mode) -> Config {
    Config {
        mode,
        week_start: Weekday::Sunday,
        ..Config::default()
    }
}

fn single_config() -> Config {
    config(Mode::Single {
        deselectable: false,
    })
}

fn range_config(rules: RangeRules) -> Config {
    config(Mode::Range(rules))
}

fn picker(config: Config, value: Value) -> DatePicker {
    DatePicker::new(Calendar::new(config, value, m(2026, 10)).unwrap()).unwrap()
}

fn single(value: Option<Date>) -> DatePicker {
    picker(single_config(), Value::Single(value))
}

fn range(value: Option<(Date, Date)>) -> DatePicker {
    picker(range_config(RangeRules::default()), Value::Range(value))
}

fn nothing(_: Date) -> bool {
    false
}

fn today() -> Days<'static> {
    Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &nothing,
    }
}

fn iso(text: &str) -> Option<Date> {
    Date::parse_iso(text.trim())
}

/// Types `text` in the start field (`end` false) or the end field and commits it, as a blur does.
fn type_in(p: &mut DatePicker, end: bool, text: &str, days: &Days<'_>) -> Outcome {
    p.set_text(end, text);
    p.commit(end, &iso, days)
}

/// What a field shows, ISO dates for the app's words.
fn shown(p: &DatePicker, end: bool) -> String {
    match p.text(end) {
        Some(text) => text.to_owned(),
        None => p.date_at(end).map(|d| d.to_string()).unwrap_or_default(),
    }
}

fn key(name: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key: name,
        mods,
        repeat: false,
        now: 0.0,
    }
}

const ALT: Mods = Mods {
    alt: true,
    ..Mods::NONE
};

#[test]
fn a_typed_date_becomes_the_value_on_commit_and_the_calendar_turns_to_it() {
    let mut p = single(None);
    let out = type_in(&mut p, false, "2026-10-20", &today());
    assert_eq!(out.value, Some(Value::Single(Some(d(2026, 10, 20)))));
    assert_eq!(shown(&p, false), "2026-10-20");
    assert_eq!(p.text(false), None);

    let out = type_in(&mut p, false, " 2026-12-03 ", &today());
    assert_eq!(p.calendar().value(), &Value::Single(Some(d(2026, 12, 3))));
    assert_eq!(out.month, Some(m(2026, 12)));
    assert_eq!(p.calendar().month(), m(2026, 12));
}

#[test]
fn typed_text_changes_nothing_until_it_commits() {
    let mut p = single(Some(d(2026, 10, 16)));
    p.set_text(false, "2026-10-2");
    assert_eq!(p.text(false), Some("2026-10-2"));
    assert_eq!(p.calendar().value(), &Value::Single(Some(d(2026, 10, 16))));
    assert!(!p.invalid(false));
    // The other field has no typed text: a commit there does nothing.
    assert_eq!(p.commit(true, &iso, &today()), Outcome::default());
}

#[test]
fn a_day_first_reader_reads_and_writes_day_first() {
    let reference = d(2026, 10, 16);
    let read = |text: &str| parse_numeric(text, FieldOrder::Dmy, reference);
    let mut p = single(None);
    p.set_text(false, "3.12.2026");
    let _ = p.commit(false, &read, &today());
    let value = p.date_at(false).unwrap();
    assert_eq!(value, d(2026, 12, 3));
    assert_eq!(format_numeric(value, FieldOrder::Dmy, '.'), "03.12.2026");
}

#[test]
fn text_that_isnt_a_pickable_date_stays_as_typed_and_reads_invalid_until_its_fixed() {
    let unavailable = |date: Date| date == d(2026, 10, 24);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let bounded = Config {
        max: Some(d(2026, 10, 31)),
        ..single_config()
    };
    let mut p = picker(bounded, Value::Single(Some(d(2026, 10, 16))));
    for text in ["2026-13-45", "2026-11-02", "2026-10-24", "nope"] {
        let out = type_in(&mut p, false, text, &days);
        assert_eq!(out, Outcome::default(), "{text}");
        assert_eq!(p.text(false), Some(text));
        assert!(p.invalid(false) && p.any_invalid(), "{text}");
        assert_eq!(p.calendar().value(), &Value::Single(Some(d(2026, 10, 16))));
    }
    // Typing again keeps the field invalid until the text commits.
    p.set_text(false, "2026-10-2");
    assert!(p.invalid(false));
    let _ = type_in(&mut p, false, "2026-10-23", &days);
    assert!(!p.invalid(false));
    assert_eq!(p.calendar().value(), &Value::Single(Some(d(2026, 10, 23))));
}

#[test]
fn a_new_value_from_elsewhere_leaves_typed_text_behind() {
    let mut p = single(None);
    let _ = type_in(&mut p, false, "nope", &today());
    assert!(p.invalid(false));
    let out = p
        .set_value(Value::Single(Some(d(2026, 11, 5))), &today())
        .unwrap();
    assert_eq!(out.month, Some(m(2026, 11)));
    assert_eq!(shown(&p, false), "2026-11-05");
    assert!(!p.invalid(false));

    // A pick in the calendar leaves it behind too.
    p.set_text(false, "2026-11-0");
    let _ = p.calendar_mut().press(d(2026, 11, 9), &today());
    assert_eq!(p.text(false), None);
    assert_eq!(shown(&p, false), "2026-11-09");
    // Text typed after the change is typed over the new value.
    p.set_text(false, "2026-11-1");
    assert_eq!(p.text(false), Some("2026-11-1"));
}

#[test]
fn clearing_the_text_clears_the_value() {
    for text in ["", "   "] {
        let mut p = single(Some(d(2026, 10, 16)));
        let out = type_in(&mut p, false, text, &today());
        assert_eq!(out.value, Some(Value::Single(None)));
        assert_eq!(shown(&p, false), "");
        assert!(!p.invalid(false));
    }
}

#[test]
fn a_pick_closes_the_popup_unless_close_on_select_is_off() {
    let mut p = single(None);
    assert!(p.close_on_select());
    let out = p.calendar_mut().press(d(2026, 10, 20), &today());
    assert!(p.closes_after(&out));
    assert_eq!(shown(&p, false), "2026-10-20");
    // Picking the selected date again counts as a pick.
    let again = p.calendar_mut().press(d(2026, 10, 20), &today());
    assert_eq!(again.value, None);
    assert!(p.closes_after(&again));

    p.set_close_on_select(false);
    let out = p.calendar_mut().press(d(2026, 10, 21), &today());
    assert!(!p.closes_after(&out));
}

#[test]
fn alt_down_in_a_field_opens_the_popup_and_enter_commits() {
    let p = single(None);
    let enter = key(KeyName::Enter, Mods::NONE);
    let alt_down = key(KeyName::Down, ALT);
    assert_eq!(p.input_key(&enter, false), InputKey::Commit);
    assert_eq!(p.input_key(&enter, true), InputKey::Commit);
    assert_eq!(p.input_key(&alt_down, false), InputKey::Open);
    assert_eq!(p.input_key(&alt_down, true), InputKey::Pass);
    assert_eq!(
        p.input_key(&key(KeyName::Down, Mods::NONE), false),
        InputKey::Pass
    );
    assert_eq!(
        p.input_key(&key(KeyName::Escape, Mods::NONE), true),
        InputKey::Pass
    );

    let mut disabled = single(None);
    disabled.calendar_mut().set_disabled(true);
    assert_eq!(disabled.input_key(&enter, false), InputKey::Pass);
    assert_eq!(disabled.input_key(&alt_down, false), InputKey::Pass);
}

#[test]
fn a_range_takes_each_end_from_its_own_field_and_waits_for_both() {
    let mut p = range(None);
    assert!(p.is_range());
    let out = type_in(&mut p, false, "2026-10-20", &today());
    assert_eq!(out.value, None);
    assert!(out.anchor_changed);
    assert_eq!(p.calendar().value(), &Value::Range(None));
    assert_eq!(shown(&p, false), "2026-10-20");
    assert_eq!(shown(&p, true), "");
    // The calendar waits for the end too.
    assert_eq!(p.calendar().anchor(), Some(d(2026, 10, 20)));
    assert!(p.calendar().day(d(2026, 10, 20), &today()).range_start);

    let out = type_in(&mut p, true, "2026-10-23", &today());
    let both = Value::Range(Some((d(2026, 10, 20), d(2026, 10, 23))));
    assert_eq!(out.value, Some(both.clone()));
    assert!(out.anchor_changed);
    assert_eq!(p.calendar().value(), &both);
    assert_eq!(p.calendar().anchor(), None);
    assert_eq!(
        (shown(&p, false), shown(&p, true)),
        ("2026-10-20".into(), "2026-10-23".into())
    );
}

#[test]
fn a_lone_end_waits_in_its_field_without_a_start_in_the_calendar() {
    let mut p = range(None);
    let _ = type_in(&mut p, true, "2026-10-23", &today());
    assert_eq!(p.calendar().value(), &Value::Range(None));
    assert_eq!(p.calendar().anchor(), None);
    assert_eq!(
        (shown(&p, false), shown(&p, true)),
        (String::new(), "2026-10-23".into())
    );
    assert_eq!(p.date_at(true), Some(d(2026, 10, 23)));

    let _ = type_in(&mut p, false, "2026-10-20", &today());
    assert_eq!(
        p.calendar().value(),
        &Value::Range(Some((d(2026, 10, 20), d(2026, 10, 23))))
    );
}

#[test]
fn both_fields_emptied_clear_the_range() {
    let mut p = range(Some((d(2026, 10, 20), d(2026, 10, 23))));
    let _ = type_in(&mut p, false, "", &today());
    // The end still holds its date: it waits alone.
    assert_eq!(p.calendar().value(), &Value::Range(None));
    assert_eq!(shown(&p, true), "2026-10-23");
    let out = type_in(&mut p, true, "", &today());
    assert_eq!(out.value, None);
    assert_eq!(
        (shown(&p, false), shown(&p, true)),
        (String::new(), String::new())
    );
    assert_eq!(p.calendar().anchor(), None);
}

/// vercel's "a date it holds that people can't pick is invalid and blocks its form".
#[test]
fn a_date_the_value_holds_that_cant_be_picked_counts_until_the_value_leaves_it() {
    let sold_out = |date: Date| date == d(2026, 10, 24);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &sold_out,
    };
    let mut p = single(Some(d(2026, 10, 24)));
    assert!(p.holds_blocked(false, &days) && !p.holds_blocked(true, &days));
    assert!(!p.any_invalid(), "no text was typed");
    assert!(
        !p.holds_blocked(false, &today()),
        "the day can be picked again"
    );
    let _ = p.set_value(Value::Single(Some(d(2026, 10, 23))), &days);
    assert!(!p.holds_blocked(false, &days));

    for (min, max) in [(Some(d(2026, 10, 17)), None), (None, Some(d(2026, 10, 15)))] {
        let bounds = Config {
            min,
            max,
            ..single_config()
        };
        let p = picker(bounds, Value::Single(Some(d(2026, 10, 16))));
        assert!(p.holds_blocked(false, &today()), "{min:?} to {max:?}");
    }
}

#[test]
fn each_end_of_a_range_counts_for_its_own_field_even_while_a_new_range_waits_for_its_end() {
    let sold_out = |date: Date| [24, 28].contains(&date.day());
    let days = Days {
        today: None,
        unavailable: &sold_out,
    };
    let mut p = range(Some((d(2026, 10, 20), d(2026, 10, 24))));
    let counts = |p: &DatePicker| [p.holds_blocked(false, &days), p.holds_blocked(true, &days)];
    assert_eq!(counts(&p), [false, true]);
    let _ = p.calendar_mut().press(d(2026, 10, 5), &days);
    assert_eq!(
        p.date_at(false),
        Some(d(2026, 10, 5)),
        "the new start waits"
    );
    assert_eq!(counts(&p), [false, true]);
    let _ = p.calendar_mut().press(d(2026, 10, 9), &days);
    assert_eq!(counts(&p), [false, false]);
}

#[test]
fn a_range_end_before_its_start_or_against_the_rules_is_invalid() {
    let rules = RangeRules {
        max_days: Some(5),
        ..RangeRules::default()
    };
    let start = Value::Range(Some((d(2026, 10, 20), d(2026, 10, 23))));
    let mut p = picker(range_config(rules), start.clone());
    for text in ["2026-10-10", "2026-10-30"] {
        let _ = type_in(&mut p, true, text, &today());
        assert!(p.invalid(true), "{text}");
        assert!(!p.invalid(false));
        assert_eq!(shown(&p, true), text);
        assert_eq!(p.calendar().value(), &start);
    }
    let _ = type_in(&mut p, true, "2026-10-22", &today());
    assert!(!p.invalid(true));
    assert_eq!(
        p.calendar().value(),
        &Value::Range(Some((d(2026, 10, 20), d(2026, 10, 22))))
    );
}

#[test]
fn a_lone_start_keeps_the_end_fields_unreadable_text_and_its_invalid_mark() {
    let mut p = range(None);
    let _ = type_in(&mut p, true, "nope", &today());
    assert!(p.invalid(true));
    let _ = type_in(&mut p, false, "2026-10-20", &today());
    assert_eq!(p.calendar().anchor(), Some(d(2026, 10, 20)));
    assert_eq!(p.text(true), Some("nope"));
    assert!(p.invalid(true));
    assert!(!p.invalid(false));
}

#[test]
fn a_date_that_cant_be_picked_in_the_other_field_counts_as_unreadable() {
    let unavailable = |date: Date| date == d(2026, 10, 24);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let mut p = range(None);
    p.set_text(true, "2026-10-24");
    let _ = type_in(&mut p, false, "2026-10-20", &days);
    // The start waits, and the end's text stays as typed for its own commit to mark.
    assert_eq!(p.calendar().anchor(), Some(d(2026, 10, 20)));
    assert_eq!(p.text(true), Some("2026-10-24"));
    assert!(!p.invalid(true));
    let _ = p.commit(true, &iso, &days);
    assert!(p.invalid(true));
}

#[test]
fn picking_a_range_in_the_calendar_shows_its_start_in_the_start_field_while_the_end_is_picked() {
    let mut p = range(None);
    let out = p.calendar_mut().press(d(2026, 10, 12), &today());
    assert!(!p.closes_after(&out));
    assert_eq!(
        (shown(&p, false), shown(&p, true)),
        ("2026-10-12".into(), String::new())
    );
    let out = p.calendar_mut().press(d(2026, 10, 14), &today());
    assert!(p.closes_after(&out));
    assert_eq!(
        (shown(&p, false), shown(&p, true)),
        ("2026-10-12".into(), "2026-10-14".into())
    );
}

#[test]
fn a_range_start_dropped_in_the_calendar_leaves_the_typed_start_behind() {
    // The rulings' Escape twice after a range start: the first Escape drops the start, and the
    // field shows no stale date.
    let mut p = range(None);
    let _ = type_in(&mut p, false, "2026-10-20", &today());
    assert_eq!(shown(&p, false), "2026-10-20");
    let esc = key(KeyName::Escape, Mods::NONE);
    let ltr = LayoutDirection::LeftToRight;
    let on = d(2026, 10, 20);
    let out = p.calendar_mut().on_key(on, &esc, ltr, &today());
    assert!(out.handled && out.anchor_changed);
    assert_eq!(shown(&p, false), "");
    assert_eq!(p.text(false), None);
    // The second Escape is not the calendar's: it closes the popup.
    assert!(!p.calendar_mut().on_key(on, &esc, ltr, &today()).handled);
}

#[test]
fn presets_select_their_value_and_close_and_clear_clears_it() {
    let mut p = single(None);
    let christmas = Value::Single(Some(d(2026, 12, 25)));
    assert!(p.can_pick(&christmas, &today()));
    assert!(!p.holds(&christmas));
    let out = p.pick(christmas.clone(), &today()).unwrap();
    assert_eq!(out.value, Some(christmas.clone()));
    assert_eq!(out.month, Some(m(2026, 12)));
    assert!(out.close);
    assert!(p.holds(&christmas));

    let out = p.clear(&today()).unwrap();
    assert_eq!(out.value, Some(Value::Single(None)));
    assert!(!out.close);
    assert!(!p.holds(&christmas));

    p.set_close_on_select(false);
    assert!(!p.pick(christmas, &today()).unwrap().close);
}

#[test]
fn a_preset_drops_a_waiting_start_and_typed_text() {
    let mut p = range(None);
    p.set_text(true, "nope");
    let _ = type_in(&mut p, false, "2026-10-20", &today());
    let week = Value::Range(Some((d(2026, 11, 7), d(2026, 11, 1))));
    let out = p.pick(week, &today()).unwrap();
    let ordered = Value::Range(Some((d(2026, 11, 1), d(2026, 11, 7))));
    assert_eq!(out.value, Some(ordered.clone()));
    assert!(out.anchor_changed);
    assert_eq!(p.calendar().anchor(), None);
    assert_eq!(p.text(true), None);
    assert!(p.holds(&Value::Range(Some((d(2026, 11, 7), d(2026, 11, 1))))));
    assert!(p.holds(&ordered));
    assert!(!p.holds(&Value::Single(Some(d(2026, 11, 1)))));
}

#[test]
fn a_preset_with_a_date_that_cant_be_picked_is_refused() {
    let christmas = Value::Single(Some(d(2026, 12, 25)));
    let bounded = Config {
        max: Some(d(2026, 11, 30)),
        ..single_config()
    };
    let mut p = picker(bounded, Value::Single(None));
    assert!(!p.can_pick(&christmas, &today()));
    assert_eq!(
        p.pick(christmas.clone(), &today()),
        Err(Refused::Blocked(d(2026, 12, 25)))
    );
    assert_eq!(p.calendar().value(), &Value::Single(None));

    let unavailable = |date: Date| date == d(2026, 12, 25);
    let days = Days {
        today: None,
        unavailable: &unavailable,
    };
    let mut p = single(None);
    assert!(!p.can_pick(&christmas, &days));
    assert!(p.pick(christmas, &days).is_err());
    assert_eq!(p.calendar().value(), &Value::Single(None));
}

#[test]
fn a_range_preset_the_rules_refuse_is_refused() {
    let rules = RangeRules {
        max_days: Some(7),
        ..RangeRules::default()
    };
    let mut p = picker(range_config(rules), Value::Range(None));
    let fortnight = Value::Range(Some((d(2026, 10, 1), d(2026, 10, 14))));
    assert!(!p.can_pick(&fortnight, &today()));
    assert_eq!(p.pick(fortnight, &today()), Err(Refused::RangeRules));
    assert_eq!(p.calendar().value(), &Value::Range(None));
}

#[test]
fn the_app_cant_set_a_value_that_cant_be_picked() {
    let unavailable = |date: Date| date == d(2026, 10, 24);
    let days = Days {
        today: Some(d(2026, 10, 16)),
        unavailable: &unavailable,
    };
    let bounded = Config {
        max: Some(d(2026, 11, 30)),
        ..single_config()
    };
    let mut p = picker(bounded, Value::Single(None));
    for date in [d(2026, 12, 25), d(2026, 10, 24)] {
        assert!(p.set_value(Value::Single(Some(date)), &days).is_err());
    }
    assert_eq!(
        p.set_value(Value::Range(None), &days),
        Err(Refused::ValueForAnotherMode)
    );
    assert_eq!(p.calendar().value(), &Value::Single(None));
    assert!(
        p.set_value(Value::Single(Some(d(2026, 10, 23))), &days)
            .is_ok()
    );

    let rules = RangeRules {
        min_days: Some(3),
        ..RangeRules::default()
    };
    let mut p = picker(range_config(rules), Value::Range(None));
    let short = Value::Range(Some((d(2026, 10, 20), d(2026, 10, 21))));
    assert_eq!(p.set_value(short, &today()), Err(Refused::RangeRules));
    let long = Value::Range(Some((d(2026, 10, 20), d(2026, 10, 22))));
    assert!(p.set_value(long, &today()).is_ok());
}

#[test]
fn a_disabled_or_read_only_picker_picks_nothing() {
    let christmas = Value::Single(Some(d(2026, 12, 25)));
    for (lock, refused) in [(0, Refused::Disabled), (1, Refused::ReadOnly)] {
        let mut p = single(Some(d(2026, 10, 16)));
        if lock == 0 {
            p.calendar_mut().set_disabled(true);
        } else {
            p.calendar_mut().set_read_only(true);
        }
        assert!(!p.can_pick(&christmas, &today()));
        assert_eq!(p.pick(christmas.clone(), &today()), Err(refused));
        assert_eq!(p.clear(&today()), Err(refused));
        let _ = type_in(&mut p, false, "2026-10-20", &today());
        assert!(p.invalid(false));
        assert_eq!(p.calendar().value(), &Value::Single(Some(d(2026, 10, 16))));
    }
}

#[test]
fn opening_shows_the_selected_month_forgets_the_last_focus_and_names_the_tab_stop() {
    let mut p = single(Some(d(2026, 12, 25)));
    let _ = p.calendar_mut().set_month(m(2027, 3));
    p.calendar_mut().focus_landed(d(2027, 3, 9));
    let out = p.open(&iso, &today());
    assert_eq!(out.month, Some(m(2026, 12)));
    assert_eq!(out.focus, Some(d(2026, 12, 25)));
    assert_eq!(p.calendar().focused(), None);
    assert_eq!(out.value, None);
}

#[test]
fn opening_with_nothing_selected_goes_back_to_the_first_month_and_today_or_the_first_day() {
    let mut p = single(None);
    let _ = p.calendar_mut().set_month(m(2027, 3));
    p.calendar_mut().focus_landed(d(2027, 3, 9));
    let out = p.open(&iso, &today());
    assert_eq!(out.month, Some(m(2026, 10)));
    assert_eq!(out.focus, Some(d(2026, 10, 16)));

    let no_today = Days {
        today: None,
        unavailable: &nothing,
    };
    let out = p.open(&iso, &no_today);
    assert_eq!(out.month, None);
    assert_eq!(out.focus, Some(d(2026, 10, 1)));
}

#[test]
fn opening_keeps_a_selected_date_past_max_within_it() {
    // The app's max can move before its value.
    let bounded = Config {
        max: Some(d(2026, 10, 31)),
        ..single_config()
    };
    let mut p = picker(bounded, Value::Single(Some(d(2026, 11, 20))));
    let _ = p.calendar_mut().set_month(m(2027, 1));
    let out = p.open(&iso, &today());
    assert_eq!(out.month, Some(m(2026, 10)));
}

#[test]
fn opening_commits_the_text_still_typed() {
    let mut p = single(None);
    p.set_text(false, "2026-11-05");
    let out = p.open(&iso, &today());
    assert_eq!(out.value, Some(Value::Single(Some(d(2026, 11, 5)))));
    assert_eq!(out.month, Some(m(2026, 11)));
    assert_eq!(out.focus, Some(d(2026, 11, 5)));
    assert_eq!(p.text(false), None);

    // Unreadable text stays and reads invalid.
    p.set_text(false, "nope");
    let out = p.open(&iso, &today());
    assert_eq!(out.value, None);
    assert!(p.invalid(false));
    assert_eq!(out.focus, Some(d(2026, 11, 5)));
}

#[test]
fn opening_with_a_range_start_waiting_shows_its_month() {
    let mut p = range(None);
    p.set_text(false, "2027-02-10");
    let out = p.open(&iso, &today());
    assert!(out.anchor_changed);
    assert_eq!(p.calendar().month(), m(2027, 2));
    // No value: today isn't shown, so the first day is the Tab stop.
    assert_eq!(out.focus, Some(d(2027, 2, 1)));
}

#[test]
fn a_calendar_in_multiple_mode_is_refused() {
    let calendar = Calendar::new(
        config(Mode::Multiple),
        Value::Multiple(Vec::new()),
        m(2026, 10),
    );
    assert_eq!(DatePicker::new(calendar.unwrap()), Err(ModeError::Multiple));
}

#[test]
fn text_left_behind_stays_gone_when_the_app_sets_the_old_value_back() {
    let mut p = single(None);
    let _ = type_in(&mut p, false, "bad date", &today());
    assert!(p.invalid(false));
    let _ = p.set_value(Value::Single(Some(d(2026, 10, 16))), &today());
    assert_eq!((p.text(false), p.invalid(false)), (None, false));
    let _ = p.set_value(Value::Single(None), &today());
    assert_eq!((p.text(false), p.invalid(false)), (None, false));
}

#[test]
fn text_left_behind_stays_gone_when_a_pick_comes_back_to_its_date() {
    let (a, b) = (d(2026, 10, 9), d(2026, 10, 12));
    let mut p = single(Some(a));
    let _ = type_in(&mut p, false, "bad", &today());
    assert!(p.invalid(false));
    let _ = p.calendar_mut().press(b, &today());
    assert_eq!(shown(&p, false), "2026-10-12");
    let _ = p.calendar_mut().press(a, &today());
    assert_eq!(shown(&p, false), "2026-10-09");
    assert!(!p.any_invalid());
}

#[test]
fn text_typed_stays_while_focus_only_moves_in_the_calendar() {
    let mut p = single(Some(d(2026, 10, 9)));
    p.set_text(false, "2026-10-2");
    let _ = p.calendar_mut().focus(d(2026, 10, 10));
    let _ = p.calendar_mut().step(true);
    let _ = p.calendar_mut().hover(Some(d(2026, 11, 3)));
    assert_eq!(p.text(false), Some("2026-10-2"));
}

#[test]
fn a_range_given_in_reverse_shows_its_first_date_s_month() {
    let (start, end) = (d(2026, 11, 2), d(2026, 12, 8));
    for preset in [true, false] {
        let mut p = range(None);
        let value = Value::Range(Some((end, start)));
        let out = if preset {
            p.pick(value, &today())
        } else {
            p.set_value(value, &today())
        }
        .unwrap();
        assert_eq!(p.calendar().value(), &Value::Range(Some((start, end))));
        assert_eq!(
            (p.calendar().month(), out.month),
            (m(2026, 11), Some(m(2026, 11))),
            "preset {preset}"
        );
    }
}
