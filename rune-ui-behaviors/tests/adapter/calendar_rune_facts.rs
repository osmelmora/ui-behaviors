//! What Rune at beb1ab7 does with the elements a calendar builds: days with real roving focus
//! in rows of a grid. Each test is one fact the Calendar adapter rests on.

use crate::common;

use common::drive::{FRAME, SHIFT, center, focused, node, plain, rect, states};
use rune::accesskit::{Action as Ak, Role};
use rune::{Current, Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, row, text};

const W: f32 = 40.0;
const H: f32 = 24.0;

#[derive(Default)]
struct Rig {
    turned: bool,
    preserve: bool,
    no_press: bool,
    rtl: bool,
    log: Vec<String>,
}

fn day(key: &'static str) -> El {
    el().key(key)
        .role("gridcell")
        .label(key)
        .size(W, H)
        .focusable(true)
        .tab_index(-1)
        .on_key(move |s: &mut Rig, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods.ctrl || ev.mods.cmd {
                return false;
            }
            s.log.push(format!("key {key} {:?}", ev.key));
            if ev.key == Key::PageDown {
                s.turned = true;
                tx.focus("february-27", true);
                return true;
            }
            false
        })
}

fn outside(s: &Rig) -> El {
    let outside = el()
        .key("outside")
        .role("gridcell")
        .label("outside")
        .size(W, H)
        .preserve_focus_on_press(s.preserve);
    if s.no_press {
        return outside;
    }
    outside.on_press(|s: &mut Rig| s.log.push("press outside".to_owned()))
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let header = row()
        .role("row")
        .children(["Monday", "Tuesday"].map(|long| {
            text(&long[..3])
                .key(format!("h-{long}"))
                .role("columnheader")
                .label(long)
                .size(W, H)
        }));
    let week = if s.turned {
        row().role("row").child(day("february-27").tab_index(0))
    } else {
        row().role("row").children([
            day("first").current(Current::Date).a11y_selected(false),
            day("stop").tab_index(0).a11y_selected(true),
            day("unavailable")
                .aria_disabled(true)
                .on_press(|s: &mut Rig| s.log.push("press unavailable".to_owned())),
            outside(s),
        ])
    };
    let grid = col()
        .key("grid")
        .role("grid")
        .label("January 2027")
        .dir(if s.rtl {
            Direction::Rtl
        } else {
            Direction::Ltr
        })
        .child(header)
        .child(week);
    col()
        .key("app")
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push(format!("app {:?}", ev.key));
            ev.key != Key::Tab
        })
        .children([
            el().key("before").focusable(true).size(W, H),
            grid,
            el().key("after").focusable(true).size(W, H),
        ])
}

fn rig(setup: impl FnOnce(&mut Rig)) -> Runtime<Rig> {
    let mut s = Rig::default();
    setup(&mut s);
    let mut rt = Runtime::new(s, view, (320.0, 240.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn focus_on(rt: &mut Runtime<Rig>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
}

fn press(rt: &mut Runtime<Rig>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn log(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

#[test]
fn f1_a_focus_request_lands_on_a_day_that_mounts_with_the_update() {
    let mut rt = rig(|_| {});
    focus_on(&mut rt, "stop");
    rt.key(KeyEvent {
        key: Key::PageDown,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "february-27(ring)", "in the first frame");
}

#[test]
fn f2_tab_enters_on_the_days_tab_stop_and_leaves_after_it() {
    let mut rt = rig(|_| {});
    focus_on(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "stop(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    common::drive::key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "stop(ring)");
}

#[test]
fn f3_an_aria_disabled_day_takes_focus_reads_disabled_and_still_runs_a_pointer_press() {
    let mut rt = rig(|_| {});
    focus_on(&mut rt, "unavailable");
    assert_eq!(focused(&rt), "unavailable(ring)");
    let n = node(&rt, "unavailable");
    assert_eq!(states(&n), ["focused", "disabled"], "{n}");
    focus_on(&mut rt, "stop");
    press(&mut rt, "unavailable");
    assert_eq!(
        log(&mut rt),
        ["press unavailable"],
        "Rune runs its press handler"
    );
    assert_eq!(
        focused(&rt),
        "unavailable",
        "and focuses it without the ring"
    );
    assert!(
        !rt.accessibility_action("unavailable", Ak::Click, None),
        "assistive technology gets no Click"
    );
    rt.frame(FRAME);
    assert!(log(&mut rt).is_empty());
}

#[test]
fn f4_a_press_on_a_day_that_takes_no_focus_keeps_focus_only_when_told_and_pressable() {
    for (preserve, no_press, after, pressed) in [
        (false, false, "", 1),
        (true, false, "stop", 1),
        (true, true, "", 0),
    ] {
        let mut rt = rig(|s| {
            s.preserve = preserve;
            s.no_press = no_press;
        });
        focus_on(&mut rt, "stop");
        press(&mut rt, "outside");
        let what = format!("preserve_focus_on_press({preserve}), no press handler {no_press}");
        assert_eq!(focused(&rt), after, "{what}");
        assert_eq!(log(&mut rt).len(), pressed, "{what}");
    }
}

#[test]
fn f5_a_focused_day_reads_its_selected_state_and_an_outside_day_none() {
    let mut rt = rig(|_| {});
    focus_on(&mut rt, "first");
    let tree = rt.accessibility_tree();
    let selected = |name: &str| {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .unwrap();
        assert_eq!(node.role(), Role::GridCell);
        node.is_selected()
    };
    assert_eq!(selected("first"), Some(false), "focused and not selected");
    assert_eq!(selected("stop"), Some(true));
    assert_eq!(selected("outside"), None);
}

#[test]
fn f6_today_reads_as_the_current_date() {
    let rt = rig(|_| {});
    assert_eq!(node(&rt, "first")["current"], "date");
    let tree = rt.accessibility_tree();
    let (_, n) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("first"))
        .unwrap();
    assert_eq!(n.aria_current(), Some(rune::accesskit::AriaCurrent::Date));
}

#[test]
fn f7_a_column_header_reads_its_label_not_its_drawn_text() {
    let rt = rig(|_| {});
    let n = node(&rt, "h-Monday");
    assert_eq!(
        (n["role"].as_str(), n["name"].as_str()),
        (Some("column-header"), Some("Monday"))
    );
}

#[test]
fn f8_a_right_to_left_grid_lays_the_first_day_out_on_the_right() {
    for rtl in [false, true] {
        let rt = rig(|s| s.rtl = rtl);
        let (first, second) = (rect(&rt, "first")[0], rect(&rt, "stop")[0]);
        assert_eq!(
            first > second,
            rtl,
            "rtl={rtl}: first x {first}, second x {second}"
        );
    }
}

#[test]
fn f9_a_key_with_control_or_command_reaches_the_apps_handler() {
    let mut rt = rig(|_| {});
    focus_on(&mut rt, "stop");
    for mods in [
        Mods {
            ctrl: true,
            ..Mods::default()
        },
        Mods {
            cmd: true,
            ..Mods::default()
        },
    ] {
        common::drive::key(&mut rt, Key::Right, mods);
        assert_eq!(log(&mut rt), ["app Right"], "{mods:?}");
    }
    plain(&mut rt, Key::Right);
    assert_eq!(
        log(&mut rt),
        ["key stop Right", "app Right"],
        "a key the day doesn't consume goes on to the app"
    );
}

#[derive(Default)]
struct Moved {
    shifted: bool,
    log: Vec<String>,
}

fn watched(key: &'static str) -> El {
    el().key(key)
        .size(W, H)
        .on_pointer_move(move |s: &mut Moved, _| s.log.push(format!("move {key}")))
        .on_hover_change(move |s: &mut Moved, now: bool, _: &mut Tx| {
            s.log
                .push(format!("{} {key}", if now { "enter" } else { "leave" }));
        })
}

/// F10: an element the layout moves under a resting pointer hears the pointer enter, but no
/// pointer move until the pointer itself moves.
#[test]
fn f10_a_layout_move_under_a_resting_pointer_is_an_enter_and_no_pointer_move() {
    fn view(s: &Moved, _: &mut Cx<Moved>) -> El {
        let gap = if s.shifted { 0.0 } else { W };
        row()
            .child(el().size(gap, H))
            .child(watched("first"))
            .child(watched("second"))
    }
    let mut rt = Runtime::new(Moved::default(), view, (400.0, 100.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    let (x, y) = center(&rt, "first");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.update(|s, tx| {
        s.log.clear();
        s.shifted = true;
        tx.instant();
    });
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    let mut log = Vec::new();
    rt.update(|s, _| log = std::mem::take(&mut s.log));
    assert!(log.contains(&"enter second".to_owned()), "{log:?}");
    assert!(!log.iter().any(|l| l.starts_with("move")), "{log:?}");
    rt.pointer_move(x + 1.0, y);
    rt.frame(FRAME);
    rt.update(|s, _| log = std::mem::take(&mut s.log));
    assert_eq!(log, ["move second"]);
}
