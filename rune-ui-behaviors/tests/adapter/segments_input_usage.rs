//! `DateInput` and `TimeInput` driven through Rune: what the segments show, where focus is and
//! what the app hears after each key, commit, paste, press and assistive action.

use crate::common;

use common::drive::*;
use rune::rune_a11y::{Action, ActionData};
use rune::{Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, Transition, col, el, text as label};
use rune_ui_behaviors::{
    DateInput, Layer, Popover, SegmentWords, SegmentsInputState, TimeInput, Window, lens, window,
};
use ui_behaviors::Overlays;
use ui_behaviors::date::{Date, FieldOrder};
use ui_behaviors::segments::{Clock, Layout, Precision, Segments, Unit};
use ui_behaviors::time::Time;

const WINDOW: Window<App> = window!(App => overlays);

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

struct App {
    overlays: Overlays,
    due: SegmentsInputState<Date>,
    at: SegmentsInputState<Time>,
    rtl: bool,
    /// The date is in a popover, and not on the page.
    in_popover: bool,
    spanish: bool,
    /// A changed time sends focus to the button after it.
    leaves: bool,
    heard: Vec<String>,
}

fn d(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).expect("a date")
}

fn due(s: &App) -> DateInput<App> {
    let input = DateInput::new("due", lens!(App => due))
        .label("Due date")
        .today(|_| Some(d(2026, 10, 16)))
        .segment(|_, view, field| match view.unit {
            Unit::Year => field.size(40.0, 24.0),
            _ => field.size(24.0, 24.0),
        })
        .literal(|_, literal| el().size(16.0, 24.0).child(label(literal)))
        .root(|_, row| row.px(20.0).py(10.0))
        .on_change(|s: &mut App, value, _| {
            let value = value.map_or("none".to_owned(), |date| date.to_string());
            s.heard.push(format!("due {value}"));
        });
    match s.spanish {
        true => input.words(SegmentWords {
            unit: |_, unit| format!("{unit:?} en español"),
            empty: |_| "Vacío".to_owned(),
            placeholder: |_, unit| match unit {
                Unit::Year => "aaaa".to_owned(),
                Unit::Month => "mm".to_owned(),
                _ => "dd".to_owned(),
            },
        }),
        false => input,
    }
}

fn at() -> TimeInput<App> {
    TimeInput::new("at", lens!(App => at))
        .segment(|_, _, field| field.size(24.0, 24.0))
        .on_change(|s: &mut App, value, tx| {
            let value = value.map_or("none".to_owned(), |time| time.to_string());
            s.heard.push(format!("at {value}"));
            if s.leaves {
                tx.focus("after", false);
            }
        })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let mut page = col().size(400.0, 300.0).child(button("before"));
    page = match s.in_popover {
        true => page.child(
            Popover::new("picker", WINDOW)
                .transition(Transition::none())
                .trigger(|_, _| button("picker"))
                .surface(|_| col().size(240.0, 80.0))
                .view(s, cx, "Pick a date", &mut layer, |s, cx, layer| {
                    due(s).view(s, cx, layer)
                }),
        ),
        false => page.child(due(s).view(s, cx, &layer)),
    };
    let page = page
        .child(at().view(s, cx, &layer))
        .child(button("after"))
        .child(
            button("submit")
                .default_button()
                .on_press(|s: &mut App| s.heard.push("submit".to_owned())),
        );
    layer
        .mount(page)
        .unwrap_or_else(|error| label(error.to_string()).key("mount-error"))
}

fn twelve() -> Clock {
    Clock::Twelve {
        am: "AM".into(),
        pm: "PM".into(),
    }
}

fn rig(value: Option<Date>, setup: impl FnOnce(&mut App)) -> Runtime<App> {
    let mut app = App {
        overlays: Overlays::new(),
        due: SegmentsInputState::new(Segments::new(Layout::date(FieldOrder::Mdy, "/"), value)),
        at: SegmentsInputState::new(Segments::new(
            Layout::time(twelve(), Precision::Minute),
            Time::new(14, 30, 0),
        )),
        rtl: false,
        in_popover: false,
        spanish: false,
        leaves: false,
        heard: Vec::new(),
    };
    setup(&mut app);
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn at_segment(value: Option<Date>, key: &'static str) -> Runtime<App> {
    let mut rt = rig(value, |_| {});
    focus(&mut rt, key);
    rt
}

fn christmas() -> Option<Date> {
    Date::new(2026, 12, 25)
}

/// What the segments read, in the order the layout draws them.
fn shown(rt: &Runtime<App>) -> [String; 3] {
    ["due/month", "due/day", "due/year"].map(|key| value(rt, key))
}

fn value(rt: &Runtime<App>, key: &str) -> String {
    node(rt, key)["value"].as_str().unwrap_or("").to_owned()
}

fn heard(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.heard)
}

fn type_all(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        typed(rt, &c.to_string());
    }
}

fn ime(rt: &mut Runtime<App>, event: Ime) {
    rt.ime(event);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn compose(rt: &mut Runtime<App>, text: &str) {
    ime(rt, Ime::Preedit(text.into(), None, Vec::new()));
}

fn paste(rt: &mut Runtime<App>, text: &str) {
    rt.paste(text);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn act(rt: &mut Runtime<App>, key: &str, action: Action, data: Option<ActionData>) {
    assert!(rt.accessibility_action(key, action, data), "{action:?}");
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn press_at(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn typing_a_date_moves_through_the_segments_and_reports_it_once() {
    let mut rt = at_segment(None, "due/month");
    type_all(&mut rt, "1225");
    assert_eq!(shown(&rt), ["12", "25", ""]);
    assert_eq!(focused(&rt), "due/year(ring)");
    type_all(&mut rt, "2026");
    assert_eq!(shown(&rt), ["12", "25", "2026"]);
    assert_eq!(heard(&mut rt), ["due 2026-12-25"]);
    assert_eq!(rt.state.due.model().value(), christmas());
}

#[test]
fn a_digit_typed_twice_is_both_digits_by_key_and_by_an_input_methods_commit() {
    let mut rt = at_segment(None, "due/month");
    type_all(&mut rt, "11");
    assert_eq!(shown(&rt), ["11", "", ""]);
    assert_eq!(focused(&rt), "due/day(ring)");

    let mut rt = at_segment(None, "due/month");
    ime(&mut rt, Ime::Commit("1".into()));
    assert_eq!(shown(&rt), ["1", "", ""]);
    ime(&mut rt, Ime::Commit("1".into()));
    assert_eq!(shown(&rt), ["11", "", ""]);
    assert_eq!(focused(&rt), "due/day(ring)", "the ring stays");

    let mut rt = rig(None, |_| {});
    click(&mut rt, "due/month");
    ime(&mut rt, Ime::Commit("4".into()));
    assert_eq!(focused(&rt), "due/day", "no ring after a press");
}

#[test]
fn a_digit_over_a_filled_segment_starts_it_over_wherever_the_caret_was_put() {
    let mut rt = rig(christmas(), |_| {});
    let [x, y, ..] = rect(&rt, "due/year");
    press_at(&mut rt, x + 2.0, y + 12.0);
    assert_eq!(focused(&rt), "due/year");
    type_all(&mut rt, "2");
    assert_eq!(value(&rt, "due/year"), "2");
    let all = KeyEvent {
        key: Key::Command('a'),
        mods: CMD,
    };
    rt.key(all);
    rt.frame(FRAME);
    type_all(&mut rt, "027");
    assert_eq!(shown(&rt), ["12", "25", "2027"]);
    assert_eq!(heard(&mut rt), ["due 2027-12-25"]);
}

#[test]
fn an_input_method_commits_full_width_digits_whole_and_the_segment_waits_for_them() {
    let mut rt = at_segment(christmas(), "due/year");
    compose(&mut rt, "２０２７");
    assert_eq!(rt.state.due.model().value(), christmas());
    plain(&mut rt, Key::Up);
    assert_eq!(
        rt.state.due.model().value(),
        christmas(),
        "a key while composing is the input method's"
    );
    assert!(heard(&mut rt).is_empty());

    let mut rt = at_segment(christmas(), "due/year");
    compose(&mut rt, "２０２７");
    ime(&mut rt, Ime::Commit("２０２７".into()));
    assert_eq!(shown(&rt), ["12", "25", "2027"]);
    assert_eq!(heard(&mut rt), ["due 2027-12-25"]);
}

#[test]
fn a_press_while_composing_types_what_was_composed() {
    for (pressed, then) in [
        ("due/month", ["05", "02", ""]),
        ("at/minute", ["", "02", ""]),
    ] {
        let mut rt = at_segment(None, "due/day");
        compose(&mut rt, "2");
        assert_eq!(rt.state.due.model().segment(Unit::Day).unwrap().text, "");
        click(&mut rt, pressed);
        assert_eq!(shown(&rt), ["", "02", ""], "{pressed}");
        assert_eq!(focused(&rt), pressed);
        typed(&mut rt, "5");
        assert_eq!(shown(&rt), then, "the model followed to {pressed}");
    }
}

#[test]
fn a_paste_in_any_segment_fills_them_all_and_junk_changes_nothing() {
    for text in ["2026-12-25", "12/25/2026", " 12/25/26 "] {
        let mut rt = at_segment(None, "due/day");
        paste(&mut rt, text);
        assert_eq!(shown(&rt), ["12", "25", "2026"], "{text}");
        assert_eq!(heard(&mut rt), ["due 2026-12-25"], "{text}");
    }
    let mut rt = at_segment(christmas(), "due/day");
    for text in ["next Friday", "14:30", "2026-12-25"] {
        paste(&mut rt, text);
        assert_eq!(shown(&rt), ["12", "25", "2026"], "{text}");
    }
    assert!(heard(&mut rt).is_empty());

    let mut rt = at_segment(None, "at/minute");
    paste(&mut rt, "09:05");
    assert_eq!(heard(&mut rt), ["at 09:05:00"]);
    assert_eq!(value(&rt, "at/day-period"), "AM");
}

#[test]
fn text_dropped_on_a_segment_changes_nothing_and_typing_goes_on_after_it() {
    let mut rt = at_segment(christmas(), "due/year");
    let [x, y, w, h] = rect(&rt, "due/month");
    for at in [x + 1.0, x + w - 1.0] {
        rt.drop_text("9", Some((at, y + h / 2.0)));
        settle(&mut rt);
        assert_eq!(shown(&rt), ["12", "25", "2026"]);
        assert!(heard(&mut rt).is_empty());
    }
    assert_eq!(focused(&rt), "due/month");
    type_all(&mut rt, "11");
    assert_eq!(heard(&mut rt), ["due 2026-11-25"]);
}

#[test]
fn assistive_technology_sets_a_segment_as_text_and_as_a_number_and_steps_it() {
    let mut rt = rig(None, |_| {});
    focus(&mut rt, "before");
    let month = Some(ActionData::Value("4".into()));
    act(&mut rt, "due/month", Action::SetValue, month);
    assert_eq!(shown(&rt), ["04", "", ""]);
    let seven = Some(ActionData::NumericValue(7.0));
    act(&mut rt, "due/day", Action::SetValue, seven);
    assert_eq!(shown(&rt), ["04", "07", ""]);
    act(&mut rt, "due/year", Action::Increment, None);
    assert_eq!(shown(&rt), ["04", "07", "2026"], "from today");
    act(&mut rt, "due/year", Action::Decrement, None);
    assert_eq!(shown(&rt), ["04", "07", "2025"]);
    let whole = Some(ActionData::Value("12252026".into()));
    act(&mut rt, "due/month", Action::SetValue, whole);
    assert_eq!(shown(&rt), ["12", "25", "2026"], "dictated whole");
    assert_eq!(
        heard(&mut rt),
        ["due 2026-04-07", "due 2025-04-07", "due 2026-12-25"]
    );
}

#[test]
fn a_key_steps_a_segment_once() {
    let mut rt = at_segment(christmas(), "due/day");
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::PageDown);
    plain(&mut rt, Key::Home);
    assert_eq!(
        heard(&mut rt),
        ["due 2026-12-26", "due 2026-12-19", "due 2026-12-01"]
    );
}

#[test]
fn enter_reports_the_digits_being_typed_and_then_presses_the_default_button() {
    let mut rt = at_segment(None, "at/hour");
    typed(&mut rt, "1");
    assert!(heard(&mut rt).is_empty(), "another digit could follow");
    plain(&mut rt, Key::Enter);
    assert_eq!(heard(&mut rt), ["at 13:30:00", "submit"]);
    assert_eq!(value(&rt, "at/hour"), "01");
}

#[test]
fn escape_in_a_popover_closes_it() {
    let mut rt = rig(christmas(), |s| s.in_popover = true);
    click(&mut rt, "picker");
    settle(&mut rt);
    focus(&mut rt, "due/day");
    typed(&mut rt, "3");
    plain(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!has(&rt, "due/day"), "closed");
    assert_eq!(heard(&mut rt), ["due 2026-12-03"], "what was typed stands");
}

#[test]
fn the_apps_changes_show_in_the_segments_and_call_nothing_back() {
    let mut rt = at_segment(None, "due/month");
    typed(&mut rt, "1");
    rt.update(|s, _| due(s).update(s, |model| model.set_value(christmas())));
    rt.frame(FRAME);
    assert_eq!(shown(&rt), ["12", "25", "2026"]);
    rt.update(|s, tx| {
        tx.instant();
        due(s).update(s, |model| {
            model.set_layout(Layout::date(FieldOrder::Dmy, "."))
        });
    });
    rt.frame(FRAME);
    let x = |key| rect(&rt, key)[0];
    assert!(x("due/day") < x("due/month"), "the day first");
    assert!(heard(&mut rt).is_empty());
    typed(&mut rt, "4");
    assert_eq!(heard(&mut rt), ["due 2026-04-25"]);
}

#[test]
fn a_segment_the_layout_shows_again_leaves_focus_where_it_went() {
    let mut rt = at_segment(None, "at/day-period");
    let show = |rt: &mut Runtime<App>, clock| {
        rt.update(|s, _| {
            at().update(s, |model| {
                model.set_layout(Layout::time(clock, Precision::Minute))
            });
        });
        settle(rt);
    };
    show(&mut rt, Clock::TwentyFour);
    assert!(!has(&rt, "at/day-period"));
    focus(&mut rt, "after");
    show(&mut rt, twelve());
    assert_eq!(value(&rt, "at/day-period"), "PM");
    assert_eq!(focused(&rt), "after(ring)");
    let period = rt.state.at.model().segment(Unit::DayPeriod).unwrap();
    assert!(!period.focused, "nor does the kit paint it focused");
}

#[test]
fn undo_takes_nothing_out_of_a_segment() {
    let undo = |rt: &mut Runtime<App>| key(rt, Key::Command('z'), CMD);
    let mut rt = at_segment(None, "due/month");
    typed(&mut rt, "1");
    undo(&mut rt);
    assert_eq!(shown(&rt), ["1", "", ""]);
    typed(&mut rt, "1");
    plain(&mut rt, Key::Left);
    undo(&mut rt);
    assert_eq!(shown(&rt), ["11", "", ""]);
    paste(&mut rt, "2026-12-25");
    undo(&mut rt);
    assert_eq!(shown(&rt), ["12", "25", "2026"]);
}

#[test]
fn a_press_beside_the_segments_focuses_the_nearest_without_the_ring() {
    let mut rt = rig(None, |_| {});
    let [left, top, width, height] = rect(&rt, "due");
    let [month_left, _, month_width, _] = rect(&rt, "due/month");
    assert_eq!(left + 20.0, month_left, "the box is padded");
    for (x, segment) in [
        (left + 2.0, "due/month"),
        (month_left + month_width + 2.0, "due/month"),
        (month_left + month_width + 14.0, "due/day"),
        (left + width - 2.0, "due/year"),
    ] {
        focus(&mut rt, "before");
        press_at(&mut rt, x, top + height / 2.0);
        assert_eq!(focused(&rt), segment, "at {x}");
    }
    press_at(&mut rt, left + width - 2.0, top + 2.0);
    assert_eq!(focused(&rt), "due/year", "on the box's edge");

    focus(&mut rt, "before");
    act(&mut rt, "due", Action::Click, None);
    assert_eq!(focused(&rt), "due/month", "Click without a point");
}

#[test]
fn right_to_left_swaps_the_arrows_and_the_segments() {
    let mut rt = rig(christmas(), |s| s.rtl = true);
    let x = |rt: &Runtime<App>, key| rect(rt, key)[0];
    assert!(x(&rt, "due/month") > x(&rt, "due/day"));
    let [left, top, ..] = rect(&rt, "due");
    press_at(&mut rt, left + 2.0, top + 2.0);
    assert_eq!(focused(&rt), "due/year", "the last is on the left");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "due/day(ring)");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "due/year(ring)");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "due/year(ring)", "it stops at the end");
}

#[test]
fn a_disabled_input_takes_no_focus_and_disabling_it_reports_what_was_typed() {
    let mut rt = at_segment(christmas(), "due/day");
    typed(&mut rt, "3");
    rt.update(|s, tx| due(s).set_disabled(s, true, tx));
    settle(&mut rt);
    assert_eq!(heard(&mut rt), ["due 2026-12-03"]);
    assert!(!rt.state.due.model().segment(Unit::Day).unwrap().focused);
    let [left, top, ..] = rect(&rt, "due");
    focus(&mut rt, "before");
    press_at(&mut rt, left + 2.0, top + 2.0);
    click(&mut rt, "due/day");
    assert!(!focused(&rt).starts_with("due"), "{}", focused(&rt));
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "at/hour(ring)");
    for key in ["due/month", "due/day", "due/year"] {
        assert!(states(&node(&rt, key)).contains(&"disabled"), "{key}");
    }
    rt.update(|s, tx| due(s).set_disabled(s, false, tx));
    rt.frame(FRAME);
    focus(&mut rt, "due/day");
    typed(&mut rt, "4");
    assert_eq!(heard(&mut rt), ["due 2026-12-04"]);
}

#[test]
fn a_read_only_input_takes_focus_and_the_arrows_and_no_change() {
    let mut rt = rig(christmas(), |_| {});
    rt.update(|s, _| due(s).update(s, |model| model.set_read_only(true)));
    rt.frame(FRAME);
    let [left, top, ..] = rect(&rt, "due");
    press_at(&mut rt, left + 2.0, top + 2.0);
    assert_eq!(focused(&rt), "due/month", "a press beside the segments");
    for k in [Key::Up, Key::Home, Key::Backspace, Key::Delete] {
        plain(&mut rt, k);
    }
    typed(&mut rt, "4");
    ime(&mut rt, Ime::Commit("4".into()));
    paste(&mut rt, "2027-01-01");
    rt.accessibility_action("due/month", Action::Increment, None);
    rt.frame(FRAME);
    assert_eq!(shown(&rt), ["12", "25", "2026"]);
    assert!(heard(&mut rt).is_empty());
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "due/day(ring)");
    assert!(states(&node(&rt, "due/day")).contains(&"read-only"));
}

#[test]
fn an_input_that_cant_change_offers_assistive_technology_no_change() {
    let offered = |rt: &Runtime<App>| {
        let node = node(rt, "due/month");
        let actions = node["actions"]
            .as_array()
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        ["increment", "decrement", "set-value", "focus"]
            .map(|action| actions.iter().any(|offered| offered == action))
    };
    let mut rt = rig(christmas(), |_| {});
    assert_eq!(offered(&rt), [true; 4]);
    rt.update(|s, _| due(s).update(s, |model| model.set_read_only(true)));
    rt.frame(FRAME);
    assert_eq!(offered(&rt), [false, false, false, true], "read-only");
    let range = rune::rune_json::json!([12.0, 1.0, 12.0, null]);
    assert_eq!(node(&rt, "due/month")["range"], range);
    rt.update(|s, _| due(s).update(s, |model| model.set_read_only(false)));
    rt.frame(FRAME);
    assert_eq!(offered(&rt), [true; 4]);
}

#[test]
fn a_value_past_the_bounds_stays_and_every_segment_reads_invalid() {
    let mut rt = at_segment(christmas(), "due/year");
    rt.update(|s, _| {
        due(s).update(s, |model| model.set_bounds(None, Some(d(2027, 6, 30))));
    });
    rt.frame(FRAME);
    let invalid = |rt: &Runtime<App>| {
        ["due/month", "due/day", "due/year"].map(|key| states(&node(rt, key)).contains(&"invalid"))
    };
    assert_eq!(invalid(&rt), [false; 3]);
    plain(&mut rt, Key::Up);
    assert_eq!(shown(&rt), ["12", "25", "2027"]);
    assert_eq!(heard(&mut rt), ["due 2027-12-25"]);
    assert_eq!(invalid(&rt), [true; 3]);
}

#[test]
fn a_group_names_the_segments_and_an_empty_one_is_described_in_the_apps_words() {
    let mut rt = rig(None, |_| {});
    let group = node(&rt, "due");
    assert_eq!(group["role"], "group");
    assert_eq!(group["name"], "Due date");
    assert_eq!(node(&rt, "at")["name"], "Time", "the default name");
    let period = node(&rt, "at/day-period");
    assert_eq!(period["name"], "AM/PM");
    assert_eq!(period["value"], "PM");
    assert_eq!(
        period["range"],
        rune::rune_json::json!([1.0, 0.0, 1.0, null])
    );
    let year = node(&rt, "due/year");
    assert_eq!(year["name"], "year");
    assert_eq!(year["description"], "Empty");
    assert_eq!(year["placeholder"], "––––");
    let range = rune::rune_json::json!([null, 1.0, 9999.0, null]);
    assert_eq!(year["range"], range);

    rt.update(|s, _| s.spanish = true);
    rt.frame(FRAME);
    let year = node(&rt, "due/year");
    assert_eq!(year["name"], "Year en español");
    assert_eq!(year["description"], "Vacío");
    assert_eq!(year["placeholder"], "aaaa");
}

/// The app's handler may move focus too, and it runs last.
#[test]
fn the_change_handler_can_send_focus_elsewhere() {
    let mut rt = rig(None, |s| s.leaves = true);
    focus(&mut rt, "at/hour");
    typed(&mut rt, "9");
    assert_eq!(heard(&mut rt), ["at 21:30:00"]);
    assert_eq!(focused(&rt), "after");
}
