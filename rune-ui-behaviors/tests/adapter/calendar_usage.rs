use crate::common;

use std::num::NonZeroU8;

use common::drive::{FRAME, center, click, focused, has, node, plain, rect, settle, states};
use rune::rune_a11y::{Action, Node};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, row};
use rune_ui_behaviors::ui_behaviors::calendar::{Config, Mode, RangeRules, Refused, Value};
use rune_ui_behaviors::ui_behaviors::date::{Date, Month, Weekday};
use rune_ui_behaviors::ui_behaviors::{self, LayoutDirection};
use rune_ui_behaviors::{Calendar, CalendarState, lens};

struct App {
    calendar: CalendarState,
    changes: Vec<Value>,
    months: Vec<Month>,
    picks: usize,
    app_keys: usize,
    /// Rune's web focus, where an element with a press takes focus unless it says otherwise.
    web: bool,
    /// The adapter's own look for days, blanks and headers.
    stock: bool,
}

fn d(year: u16, month: u8, day: u8) -> Date {
    Date::new(i32::from(year), u32::from(month), u32::from(day)).unwrap()
}

fn m(year: u16, month: u8) -> Month {
    Month::new(i32::from(year), u32::from(month)).unwrap()
}

fn weekend(date: Date) -> bool {
    matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
}

fn calendar() -> Calendar<App> {
    Calendar::new("cal", lens!(App => calendar))
        .day(|_, day| {
            el().size(32.0, 24.0)
                .child(rune::text(day.date.day().to_string()))
        })
        .blank(|_| el().size(32.0, 24.0))
        .today(|_| Some(d(2026, 10, 16)))
        .unavailable(|_, date| weekend(date) && date.of_month() == m(2026, 11))
        .on_change(|s: &mut App, value: &Value, _: &mut Tx| s.changes.push(value.clone()))
        .on_month(|s: &mut App, month: Month, _: &mut Tx| s.months.push(month))
        .on_pick(|s: &mut App, _: &mut Tx| s.picks += 1)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.web {
        cx.web_focus();
    }
    let calendar = if s.stock {
        Calendar::new("cal", lens!(App => calendar))
    } else {
        calendar()
    };
    let parts = calendar.view(s, cx, LayoutDirection::LeftToRight);
    col()
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            if ev.key == Key::Tab {
                return false;
            }
            s.app_keys += 1;
            true
        })
        .child(el().key("before").focusable(true).size(32.0, 24.0))
        .child(
            row()
                .child(parts.previous)
                .child(parts.heading)
                .child(parts.next),
        )
        .child(row().children(parts.grids))
        .child(el().key("after").focusable(true).size(32.0, 24.0))
}

fn app(config: Config, value: Value) -> Runtime<App> {
    app_with(config, value, false, false)
}

fn app_with(config: Config, value: Value, web: bool, stock: bool) -> Runtime<App> {
    let model = ui_behaviors::Calendar::new(config, value, m(2026, 10)).unwrap();
    let s = App {
        calendar: CalendarState::new(model),
        changes: Vec::new(),
        months: Vec::new(),
        picks: 0,
        app_keys: 0,
        web,
        stock,
    };
    let mut rt = Runtime::new(s, view, (900.0, 600.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn single() -> Runtime<App> {
    app(Config::default(), Value::Single(None))
}

fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    common::drive::key(rt, key, mods);
}

fn said(rt: &Runtime<App>) -> String {
    fn status(v: &rune::rune_json::Value) -> Option<String> {
        if v["role"] == "status" && v.get("key").is_none() {
            return v["name"].as_str().map(str::to_owned);
        }
        v["children"].as_array()?.iter().find_map(status)
    }
    status(&rt.accessibility_json())
        .unwrap_or_default()
        .trim_end_matches('\u{200B}')
        .to_owned()
}

#[test]
fn the_grid_reads_its_month_weekdays_and_days() {
    let rt = single();
    let grid = node(&rt, "cal/grid/2026-10");
    assert_eq!(
        (grid["role"].as_str(), grid["name"].as_str()),
        (Some("grid"), Some("October 2026"))
    );
    let rows = grid["children"].as_array().unwrap();
    let headers: Vec<_> = rows[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| (h["role"].as_str().unwrap(), h["name"].as_str().unwrap()))
        .collect();
    assert_eq!(headers[0], ("column-header", "Monday"));
    assert_eq!(headers[6], ("column-header", "Sunday"));
    let first = &rows[1]["children"].as_array().unwrap()[0];
    assert_eq!(first["name"], "Monday, September 28, 2026");
    assert!(
        states(first).is_empty(),
        "an outside day reads no selected state: {first}"
    );
    let today = node(&rt, "cal/d/2026-10-16");
    assert_eq!(today["name"], "Friday, October 16, 2026");
    assert_eq!(today["current"], "date");
    assert_eq!(states(&today), ["unselected"]);
    assert_eq!(node(&rt, "cal/heading")["name"], "October 2026");
    assert_eq!(node(&rt, "cal/previous")["name"], "Previous month");
    assert_eq!(node(&rt, "cal/next")["name"], "Next month");
    assert!(
        !has(&rt, "cal/d/2026-11-02"),
        "October's grid leaves November's days out"
    );
}

#[test]
fn tab_enters_on_today_and_enter_picks_calling_back() {
    let mut rt = single();
    rt.update(|_, tx| tx.focus("cal/next", true));
    rt.frame(FRAME);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "cal/d/2026-10-16(ring)");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "cal/d/2026-10-17(ring)");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.changes, [Value::Single(Some(d(2026, 10, 17)))]);
    assert_eq!(
        states(&node(&rt, "cal/d/2026-10-17")),
        ["focused", "selected"]
    );
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)", "the grid is one Tab stop");
    key(&mut rt, Key::Tab, common::drive::SHIFT);
    assert_eq!(focused(&rt), "cal/d/2026-10-17(ring)");
    assert_eq!(rt.state.app_keys, 0);
}

#[test]
fn page_down_turns_the_month_focuses_its_day_and_says_the_heading() {
    let mut rt = single();
    rt.update(|s, tx| {
        calendar().focus(s, d(2026, 10, 31), tx);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "cal/d/2026-10-31(ring)");
    rt.key(KeyEvent {
        key: Key::PageDown,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(
        focused(&rt),
        "cal/d/2026-11-30(ring)",
        "in the frame the month mounts"
    );
    rt.frame(FRAME);
    assert_eq!(said(&rt), "November 2026");
    assert_eq!(rt.state.months, [m(2026, 11)]);
    let unavailable = node(&rt, "cal/d/2026-11-29");
    assert_eq!(states(&unavailable), ["disabled", "unselected"]);
    plain(&mut rt, Key::Left);
    assert_eq!(
        focused(&rt),
        "cal/d/2026-11-29(ring)",
        "an unavailable day takes focus"
    );
    plain(&mut rt, Key::Enter);
    assert!(rt.state.changes.is_empty(), "and can't be picked");
}

#[test]
fn a_key_with_command_control_or_alt_reaches_the_app() {
    let mut rt = single();
    rt.update(|s, tx| {
        calendar().focus(s, d(2026, 10, 16), tx);
    });
    rt.frame(FRAME);
    for mods in [
        Mods {
            cmd: true,
            ..Mods::default()
        },
        Mods {
            ctrl: true,
            ..Mods::default()
        },
        Mods {
            alt: true,
            ..Mods::default()
        },
    ] {
        key(&mut rt, Key::Right, mods);
    }
    assert_eq!(rt.state.app_keys, 3);
    assert_eq!(focused(&rt), "cal/d/2026-10-16(ring)");
}

#[test]
fn a_press_on_another_months_day_picks_it_and_turns_to_it() {
    let mut rt = single();
    click(&mut rt, "cal/d/2026-09-28");
    assert_eq!(rt.state.changes, [Value::Single(Some(d(2026, 9, 28)))]);
    assert_eq!(rt.state.months, [m(2026, 9)]);
    assert_eq!(focused(&rt), "cal/d/2026-09-28", "without the ring");
    assert_eq!(node(&rt, "cal/heading")["name"], "September 2026");
}

#[test]
fn a_press_past_max_keeps_focus_and_previous_and_next_stop_at_the_bounds() {
    let config = Config {
        min: Some(d(2026, 10, 5)),
        max: Some(d(2026, 10, 28)),
        ..Config::default()
    };
    let mut rt = app(config, Value::Single(None));
    rt.update(|s, tx| {
        calendar().focus(s, d(2026, 10, 16), tx);
    });
    rt.frame(FRAME);
    click(&mut rt, "cal/d/2026-10-30");
    assert_eq!(
        focused(&rt),
        "cal/d/2026-10-16",
        "focus stays, and the pointer hides the ring"
    );
    assert!(rt.state.changes.is_empty());
    let past = node(&rt, "cal/d/2026-10-30");
    assert_eq!(states(&past), ["disabled", "unselected"]);
    for button in ["cal/previous", "cal/next"] {
        assert_eq!(states(&node(&rt, button)), ["disabled"], "{button}");
    }
    click(&mut rt, "cal/next");
    assert!(rt.state.months.is_empty());
    assert_eq!(
        focused(&rt),
        "cal/next",
        "a disabled button still takes focus from a press"
    );
}

#[test]
fn the_apps_own_changes_call_nothing_back() {
    let mut rt = app(
        Config {
            mode: Mode::Range(RangeRules {
                max_days: Some(5),
                ..RangeRules::default()
            }),
            months: NonZeroU8::new(2).unwrap(),
            ..Config::default()
        },
        Value::Range(None),
    );
    let mut results = Vec::new();
    rt.update(|s, tx| {
        let c = calendar();
        results.push(c.set_value(s, Value::Range(Some((d(2026, 10, 1), d(2026, 10, 9))))));
        results.push(c.set_value(s, Value::Single(Some(d(2026, 10, 1)))));
        results.push(c.set_range(s, Some(d(2026, 11, 7)), None));
        results.push(c.set_range(s, Some(d(2026, 10, 12)), None));
        c.set_month(s, m(2026, 12));
        assert!(c.focus(s, d(2026, 10, 14), tx));
    });
    assert_eq!(
        results,
        [
            Err(Refused::RangeRules),
            Err(Refused::ValueForAnotherMode),
            Err(Refused::Blocked(d(2026, 11, 7))),
            Ok(()),
        ]
    );
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "cal/d/2026-10-14(ring)");
    assert!(rt.state.changes.is_empty() && rt.state.months.is_empty());
    assert_eq!(rt.state.calendar.model().anchor(), Some(d(2026, 10, 12)));
    let multiselectable = node(&rt, "cal/grid/2026-10");
    assert!(
        states(&multiselectable).contains(&"multiselectable"),
        "{multiselectable}"
    );
    plain(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.changes,
        [Value::Range(Some((d(2026, 10, 12), d(2026, 10, 14))))]
    );
    rt.update(|s, _| {
        calendar().set_disabled(s, true);
    });
    rt.frame(FRAME);
    let day = node(&rt, "cal/d/2026-10-20");
    assert!(states(&day).contains(&"disabled"));
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.focusable && e.key.as_deref().is_some_and(|k| k.starts_with("cal/d/")))
    );
}

#[test]
fn on_pick_hears_a_pick_that_completes_a_value_even_one_that_changes_nothing() {
    let mut rt = single();
    click(&mut rt, "cal/d/2026-10-20");
    assert_eq!((rt.state.changes.len(), rt.state.picks), (1, 1));
    click(&mut rt, "cal/d/2026-10-20");
    assert_eq!(
        (rt.state.changes.len(), rt.state.picks),
        (1, 2),
        "the same date again"
    );
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Enter);
    assert_eq!((rt.state.changes.len(), rt.state.picks), (2, 3));
    // An unavailable day picks nothing.
    rt.update(|s, _| calendar().set_month(s, m(2026, 11)));
    rt.frame(FRAME);
    click(&mut rt, "cal/d/2026-11-07");
    assert_eq!(rt.state.picks, 3);

    let mut rt = app(
        Config {
            mode: Mode::Range(RangeRules::default()),
            ..Config::default()
        },
        Value::Range(None),
    );
    click(&mut rt, "cal/d/2026-10-12");
    assert_eq!(rt.state.picks, 0, "a range's start completes nothing");
    click(&mut rt, "cal/d/2026-10-14");
    assert_eq!(rt.state.picks, 1);
    // The app's own calls hear nothing.
    rt.update(|s, _| {
        let _ = calendar().set_value(s, Value::Range(Some((d(2026, 10, 1), d(2026, 10, 2)))));
    });
    assert_eq!(rt.state.picks, 1);
}

#[test]
fn reset_focus_forgets_the_day_focused_last_and_names_the_tab_stop() {
    let mut rt = app(Config::default(), Value::Single(Some(d(2026, 10, 20))));
    click(&mut rt, "cal/d/2026-10-22");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "cal/d/2026-10-23(ring)");
    let mut stop = None;
    rt.update(|s, _| stop = calendar().reset_focus(s));
    assert_eq!(
        stop.as_deref(),
        Some("cal/d/2026-10-22"),
        "the selected date"
    );
    assert_eq!(rt.state.calendar.model().focused(), None);

    let mut rt = single();
    rt.update(|s, _| stop = calendar().reset_focus(s));
    assert_eq!(stop.as_deref(), Some("cal/d/2026-10-16"), "today");
    rt.update(|s, _| calendar().set_disabled(s, true));
    rt.update(|s, _| stop = calendar().reset_focus(s));
    assert_eq!(stop, None);
}

fn named(rt: &Runtime<App>, label: &str) -> Node {
    rt.accessibility_tree()
        .nodes
        .into_iter()
        .find_map(|(_, n)| (n.label() == Some(label)).then_some(n))
        .unwrap_or_else(|| panic!("no node named {label}"))
}

#[test]
fn with_web_focus_or_without_tab_reaches_the_stop_and_a_day_that_takes_no_focus_offers_none() {
    for web in [false, true] {
        let config = Config {
            min: Some(d(2026, 10, 4)),
            ..Config::default()
        };
        let mut rt = app_with(config, Value::Single(None), web, false);
        rt.update(|_, tx| tx.focus("cal/next", true));
        settle(&mut rt);
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "cal/d/2026-10-16(ring)", "web focus {web}");
        for label in ["Monday, September 28, 2026", "Thursday, October 1, 2026"] {
            assert!(
                !named(&rt, label).supports_action(Action::Focus),
                "web focus {web}: {label}"
            );
        }
        rt.update(|s, _| calendar().set_disabled(s, true));
        settle(&mut rt);
        let today = named(&rt, "Friday, October 16, 2026");
        assert!(!today.supports_action(Action::Focus), "web focus {web}");
    }
}

#[test]
fn a_week_with_blanks_keeps_each_day_in_its_weekdays_column() {
    let config = Config {
        show_outside_days: false,
        ..Config::default()
    };
    let rt = app(config, Value::Single(None));
    let grid = named(&rt, "October 2026");
    assert_eq!((grid.row_count(), grid.column_count()), (Some(6), Some(7)));
    let thursday = named(&rt, "Thursday");
    assert_eq!(
        (thursday.row_index(), thursday.column_index()),
        (Some(0), Some(3))
    );
    let first_week = [
        ("Thursday, October 1, 2026", 3),
        ("Friday, October 2, 2026", 4),
        ("Saturday, October 3, 2026", 5),
        ("Sunday, October 4, 2026", 6),
    ];
    for (label, column) in first_week {
        let day = named(&rt, label);
        assert_eq!(
            (day.row_index(), day.column_index()),
            (Some(1), Some(column)),
            "{label}"
        );
    }
    let last = named(&rt, "Saturday, October 31, 2026");
    assert_eq!((last.row_index(), last.column_index()), (Some(5), Some(5)));
}

#[test]
fn a_day_the_months_turn_under_a_resting_pointer_takes_no_preview_from_the_keyboard() {
    // November's unavailable weekends may sit inside the range, so only the preview decides.
    let rules = RangeRules {
        allow_unavailable: true,
        ..RangeRules::default()
    };
    let config = Config {
        mode: Mode::Range(rules),
        ..Config::default()
    };
    let mut rt = app(config, Value::Range(None));
    rt.update(|_, tx| tx.focus("cal/d/2026-10-16", true));
    settle(&mut rt);
    plain(&mut rt, Key::Enter);
    let (x, y) = center(&rt, "cal/d/2026-10-23");
    rt.pointer_move(x, y);
    settle(&mut rt);
    let hover = |rt: &mut Runtime<App>| {
        let mut at = None;
        rt.update(|s, _| at = s.calendar.model().hover_date());
        at
    };
    assert_eq!(
        hover(&mut rt),
        Some(d(2026, 10, 23)),
        "the moving pointer previews"
    );
    plain(&mut rt, Key::PageDown);
    assert_eq!(focused(&rt), "cal/d/2026-11-16(ring)");
    assert_eq!(
        hover(&mut rt),
        Some(d(2026, 11, 16)),
        "the keyboard's preview"
    );
    let resting: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            let [ex, ey, w, h] = e.rect;
            !e.exiting
                && e.key.as_deref().is_some_and(|k| k.starts_with("cal/d/"))
                && (ex..ex + w).contains(&x)
                && (ey..ey + h).contains(&y)
        })
        .filter_map(|e| e.key)
        .collect();
    assert!(!resting.is_empty(), "a day lies under the resting pointer");
    for key in &resting {
        assert_eq!(states(&node(&rt, key)), ["unselected"], "{key}");
    }
    let away = center(&rt, "before");
    rt.pointer_move(away.0, away.1);
    settle(&mut rt);
    assert_eq!(hover(&mut rt), Some(d(2026, 11, 16)));

    // The pointer moving onto a day previews to it, and leaving it goes back to focus.
    let (x, y) = center(&rt, "cal/d/2026-11-18");
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(hover(&mut rt), Some(d(2026, 11, 18)));
    assert_eq!(states(&node(&rt, "cal/d/2026-11-18")), ["selected"]);
    rt.pointer_move(away.0, away.1);
    settle(&mut rt);
    assert_eq!(hover(&mut rt), Some(d(2026, 11, 16)));
    assert_eq!(states(&node(&rt, "cal/d/2026-11-18")), ["unselected"]);
}

#[test]
fn the_default_look_puts_each_day_under_its_weekday() {
    let rt = app_with(Config::default(), Value::Single(None), false, true);
    let header = |name: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.role == "columnheader" && e.label.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no header {name}"))
            .rect
    };
    let names = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    for day in 1..=31 {
        let date = d(2026, 10, day);
        let [hx, _, hw, _] = header(names[(date.weekday().index() + 6) % 7]);
        let [x, _, w, _] = rect(&rt, &format!("cal/d/{date}"));
        let middle = x + w / 2.0;
        assert!(
            hx <= middle && middle <= hx + hw,
            "{date}: {middle} in {hx}..{}",
            hx + hw
        );
        assert!(
            (w - hw).abs() < 0.5,
            "{date}: {w} wide under a header {hw} wide"
        );
    }
}
