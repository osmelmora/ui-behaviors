use crate::common;

use std::collections::HashSet;

use common::drive::{FRAME, SHIFT, center, focused, node, plain, rect, states};
use rune::rune_a11y::Action as Ak;
use rune::{
    Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, PhysicalInput, Runtime, ScrollSpec, TextEdit,
    TextStyle, TouchPhase, Tx, col, el, row, text, text_input,
};

const W: f32 = 40.0;
const H: f32 = 20.0;
const CLICK_SLOP: f32 = 3.0;

/// What a drag reads of the cell under its pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At(usize, usize);

#[derive(Clone, Copy, Default, PartialEq)]
enum Group {
    #[default]
    None,
    EachRow,
    Grid,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Look {
    Text,
    #[default]
    Hidden,
    Focusable {
        inert: bool,
    },
}

#[derive(Default)]
struct Rig {
    rows: usize,
    columns: usize,
    active: (usize, usize),
    selected: HashSet<(usize, usize)>,
    disabled: HashSet<(usize, usize)>,
    group: Group,
    consume: bool,
    scrolls: bool,
    look: Look,
    drags: bool,
    /// The cell that holds a text field in place of its look, as the cell being edited does.
    field: Option<(usize, usize)>,
    edit: TextEdit,
    /// The cell with the field keeps focus in it at a press.
    preserve: bool,
    doubles: bool,
    log: Vec<String>,
}

fn cell_key((r, c): (usize, usize)) -> String {
    format!("c{r}-{c}")
}

fn cell(s: &Rig, at: (usize, usize)) -> El {
    let key = cell_key(at);
    let mut cell = el()
        .key(key.clone())
        .role("gridcell")
        .label(key.clone())
        .row_index(at.0 + 1)
        .column_index(at.1 + 1)
        .data(At(at.0, at.1))
        .size(W, H);
    if s.field == Some(at) {
        let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("field")
            .label("Edit")
            .size(W / 2.0, H)
            .on_edit(|s: &mut Rig| &mut s.edit)
            .on_focus_change(|s: &mut Rig, focused, _: &mut Tx| {
                s.log.push(format!("field focused={focused}"));
            });
        return cell.child(field).preserve_focus_on_press(s.preserve);
    }
    cell = match s.look {
        Look::Text => cell.child(text(key.clone())),
        Look::Hidden => cell.child(el().a11y_hidden().size(W, H).child(text(key.clone()))),
        Look::Focusable { inert } => {
            let look = el()
                .key(format!("look-{key}"))
                .focusable(true)
                .a11y_hidden()
                .size(W, H);
            cell.child(if inert { look.inert() } else { look })
        }
    };
    if s.group != Group::None {
        cell = cell.focus_selected(s.selected.contains(&at));
    }
    if s.disabled.contains(&at) {
        return cell.disabled(true);
    }
    let pressed = key.clone();
    let mut cell = cell.on_press(move |s: &mut Rig, tx: &mut Tx| {
        s.log.push(format!(
            "press {pressed} shift={} focused={:?}",
            tx.mods().shift,
            tx.focused()
        ));
    });
    if s.doubles {
        let pressed = key.clone();
        cell = cell.on_double_press(move |s: &mut Rig, tx: &mut Tx| {
            s.log
                .push(format!("double {pressed} focused={:?}", tx.focused()));
        });
    }
    if !s.drags {
        return cell;
    }
    cell.click_slop(CLICK_SLOP).touch_drag_axis(true).on_drag(
        move |s: &mut Rig, d: &mut Drag, tx: &mut Tx| {
            let phase = match (d.phase, d.cancelled()) {
                (Phase::Down, _) => "down",
                (Phase::Move, _) => "move",
                (Phase::Up, false) => "up",
                (Phase::Up, true) => "cancelled",
            };
            s.log.push(format!("{phase} {key}"));
            if d.phase == Phase::Move {
                let [x, y] = d.window_point();
                tx.element_at_in("grid", x, y, |s: &mut Rig, hit, _| {
                    let over = hit.as_ref().and_then(|hit| hit.data::<At>());
                    s.log.push(format!("over {over:?}"));
                });
            }
        },
    )
}

fn grid_row(s: &Rig, r: usize) -> El {
    let mut line = row()
        .key(format!("r{r}"))
        .role("row")
        .row_index(r + 1)
        .children((0..s.columns).map(|c| cell(s, (r, c))));
    if s.group == Group::EachRow {
        line = line.focus_group();
    }
    line
}

fn on_key(s: &mut Rig, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.log
        .push(format!("key {:?} shift={}", ev.key, ev.mods.shift));
    if !s.consume {
        return false;
    }
    let (r, c) = s.active;
    s.active = match ev.key {
        Key::Right => (r, (c + 1).min(s.columns - 1)),
        Key::Left => (r, c.saturating_sub(1)),
        Key::Down => ((r + 1).min(s.rows - 1), c),
        Key::Up => (r.saturating_sub(1), c),
        Key::End => (s.rows - 1, s.columns - 1),
        Key::Home => (0, 0),
        _ => return false,
    };
    tx.scroll_into_view_in("grid", cell_key(s.active));
    true
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let mut host = col()
        .key("grid")
        .role("grid")
        .label("Seats")
        .multiselectable(true)
        .row_count(s.rows)
        .column_count(s.columns)
        .focusable(true)
        .active_descendant(cell_key(s.active))
        .on_key(on_key)
        .w(W * s.columns as f32)
        .child(col().children((0..s.rows).map(|r| grid_row(s, r))));
    if s.scrolls {
        host = host.h(5.0 * H).scroll(ScrollSpec {
            stick_bottom: false,
        });
    }
    if s.group == Group::Grid {
        host = host.focus_group();
    }
    col()
        .on_secondary_press(|s: &mut Rig, _, _| s.log.push("menu".into()))
        .children([
            el().key("before").focusable(true).size(40.0, 20.0),
            host,
            el().key("after").focusable(true).size(40.0, 20.0),
        ])
}

fn rig(setup: impl FnOnce(&mut Rig)) -> Runtime<Rig> {
    let mut s = Rig {
        rows: 3,
        columns: 3,
        consume: true,
        ..Rig::default()
    };
    setup(&mut s);
    let mut rt = Runtime::new(s, view, (320.0, 400.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn tab_in(rt: &mut Runtime<Rig>) {
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(rt, Key::Tab);
}

fn drain(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn click(rt: &mut Runtime<Rig>, key: &str, held: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(held));
    rt.frame(FRAME);
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.frame(FRAME);
}

fn children(v: &rune::rune_json::Value) -> Vec<String> {
    v["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            format!(
                "{} {}",
                c["role"].as_str().unwrap_or("-"),
                c["key"].as_str().unwrap_or("-")
            )
        })
        .collect()
}

#[test]
fn a_grid_reads_its_counts_rows_and_cells_with_their_indexes() {
    let rt = rig(|s| s.look = Look::Text);
    let grid = node(&rt, "grid");
    assert_eq!(grid["role"], "grid");
    assert_eq!(grid["name"], "Seats");
    assert_eq!(
        (&grid["rowCount"], &grid["columnCount"]),
        (&3.into(), &3.into())
    );
    assert!(states(&grid).contains(&"multiselectable"));
    assert_eq!(
        children(&grid),
        ["row r0", "row r1", "row r2"],
        "the unkeyed column between the grid and its rows adds no node"
    );
    let r1 = node(&rt, "r1");
    assert_eq!(r1["rowIndex"], 2, "the JSON reads the 1-based index set");
    assert_eq!(
        children(&r1),
        ["grid-cell c1-0", "grid-cell c1-1", "grid-cell c1-2"]
    );
    let cell = node(&rt, "c1-2");
    assert_eq!(
        (&cell["name"], &cell["rowIndex"], &cell["columnIndex"]),
        (&"c1-2".into(), &2.into(), &3.into())
    );
    assert_eq!(
        children(&cell),
        ["label -"],
        "a grid cell keeps its text as a label node, where a button's text would merge"
    );
    let hidden = rig(|_| {});
    assert!(
        node(&hidden, "c1-2")["children"]
            .as_array()
            .is_none_or(|c| c.is_empty()),
        "an a11y-hidden look leaves the cell one node named by its label"
    );
}

#[test]
fn a_focus_group_on_each_row_reads_cells_selected_or_unselected_and_rows_no_state() {
    let selected = |s: &mut Rig| {
        s.selected.insert((1, 1));
    };
    let each_row = rig(|s| {
        selected(s);
        s.group = Group::EachRow;
    });
    assert!(states(&node(&each_row, "c1-1")).contains(&"selected"));
    assert!(states(&node(&each_row, "c1-0")).contains(&"unselected"));
    assert!(states(&node(&each_row, "c0-0")).contains(&"unselected"));
    for r in ["r0", "r1"] {
        let st = states(&node(&each_row, r)).join(" ");
        assert!(
            !st.contains("selected"),
            "{r} is in no group, so it carries no selected state: {st}"
        );
    }
    let whole = rig(|s| {
        selected(s);
        s.group = Group::Grid;
    });
    assert!(
        states(&node(&whole, "r0")).contains(&"unselected"),
        "a group on the grid makes its rows read unselected"
    );
    let plain_host = rig(selected);
    for key in ["c1-1", "c1-0", "r1"] {
        let st = states(&node(&plain_host, key)).join(" ");
        assert!(!st.contains("selected"), "{key} without a group: {st}");
    }
}

#[test]
fn an_active_descendant_two_levels_down_names_a_cell_and_focus_stays_on_the_grid() {
    let mut rt = rig(|s| s.group = Group::EachRow);
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "grid(ring)", "Tab focuses the grid");
    assert_eq!(node(&rt, "grid")["activeDescendant"], "c0-0");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "grid(ring)",
        "the keys keep focus on the grid"
    );
    assert_eq!(node(&rt, "grid")["activeDescendant"], "c1-1");
    assert!(
        !states(&node(&rt, "c1-1")).contains(&"focused"),
        "the grid is the focused node, not the cell"
    );
}

#[test]
fn tab_visits_the_grid_once_each_way() {
    let mut rt = rig(|s| s.group = Group::EachRow);
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "grid(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    common::drive::key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "grid(ring)");
    common::drive::key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn an_inert_look_keeps_its_focusable_element_out_of_tab_and_passes_a_press_to_the_cell() {
    let mut rt = rig(|s| s.look = Look::Focusable { inert: false });
    tab_in(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(
        focused(&rt),
        "look-c0-0(ring)",
        "an a11y-hidden look still takes Tab"
    );
    let mut rt = rig(|s| s.look = Look::Focusable { inert: true });
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "grid(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    drain(&mut rt);
    click(&mut rt, "look-c1-1", Mods::default());
    assert_eq!(
        drain(&mut rt),
        ["press c1-1 shift=false focused=Some(\"grid\")"]
    );
}

#[test]
fn the_grids_on_key_sees_every_key_and_row_groups_move_nothing_it_passes() {
    let mut rt = rig(|s| {
        s.group = Group::EachRow;
        s.consume = false;
    });
    tab_in(&mut rt);
    drain(&mut rt);
    for k in [
        Key::Home,
        Key::End,
        Key::PageDown,
        Key::Down,
        Key::Right,
        Key::Text(" ".into()),
    ] {
        plain(&mut rt, k);
    }
    common::drive::key(&mut rt, Key::Text(" ".into()), SHIFT);
    assert_eq!(
        drain(&mut rt),
        [
            "key Home shift=false",
            "key End shift=false",
            "key PageDown shift=false",
            "key Down shift=false",
            "key Right shift=false",
            "key Text(\" \") shift=false",
            "key Text(\" \") shift=true",
        ]
    );
    assert_eq!(
        focused(&rt),
        "grid(ring)",
        "no cell takes focus: Rune core finds no focusable item to move to"
    );
    assert_eq!(node(&rt, "grid")["activeDescendant"], "c0-0");
}

#[test]
fn a_press_on_a_cell_focuses_the_grid_and_runs_the_cells_press_with_shift() {
    let mut rt = rig(|s| s.group = Group::EachRow);
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    click(&mut rt, "c1-1", Mods::default());
    click(&mut rt, "c2-2", SHIFT);
    assert_eq!(
        drain(&mut rt),
        [
            "press c1-1 shift=false focused=Some(\"grid\")",
            "press c2-2 shift=true focused=Some(\"grid\")",
        ],
        "pointer down focused the grid, the focusable ancestor, before the press ran"
    );
    assert_eq!(focused(&rt), "grid", "a pointer press shows no ring");
}

#[test]
fn a_disabled_cell_reads_disabled_offers_no_click_and_a_press_on_it_only_focuses_the_grid() {
    let mut rt = rig(|s| {
        s.group = Group::EachRow;
        s.disabled.insert((0, 1));
    });
    let disabled = node(&rt, "c0-1");
    assert!(states(&disabled).contains(&"disabled"));
    assert!(
        !disabled["actions"].to_string().contains("click"),
        "{disabled}"
    );
    assert!(
        node(&rt, "c0-0")["actions"].to_string().contains("click"),
        "an enabled cell with a press offers Click"
    );
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    click(&mut rt, "c0-1", Mods::default());
    assert!(
        drain(&mut rt).is_empty(),
        "no press reaches a disabled cell"
    );
    assert_eq!(focused(&rt), "grid");
    assert!(!rt.accessibility_action("c0-1", Ak::Click, None));
}

#[test]
fn an_assistive_click_runs_a_cells_press_and_moves_no_focus() {
    let mut rt = rig(|s| s.group = Group::EachRow);
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("c2-0", Ak::Click, None));
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        ["press c2-0 shift=false focused=Some(\"before\")"]
    );
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn scroll_into_view_in_the_grid_reveals_a_cell_inside_a_row() {
    let mut rt = rig(|s| {
        s.rows = 30;
        s.group = Group::EachRow;
        s.scrolls = true;
    });
    tab_in(&mut rt);
    plain(&mut rt, Key::End);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    let view = rect(&rt, "grid");
    let last = rect(&rt, "c29-2");
    assert!(
        last[1] >= view[1] - 0.5 && last[1] + last[3] <= view[1] + view[3] + 0.5,
        "c29-2 at {last:?} shows inside the grid at {view:?}"
    );
}

#[test]
fn pointer_down_focuses_the_grid_and_the_cells_press_runs_on_release() {
    let mut rt = rig(|s| s.group = Group::EachRow);
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    let (x, y) = center(&rt, "c1-1");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "grid");
    assert!(drain(&mut rt).is_empty(), "no press yet");
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        ["press c1-1 shift=false focused=Some(\"grid\")"]
    );
}

/// Presses the middle of `from` and moves the pointer by each of `steps` from there.
fn drag(rt: &mut Runtime<Rig>, from: &str, steps: &[(f32, f32)]) -> (f32, f32) {
    let (x, y) = center(rt, from);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    let mut at = (x, y);
    for (dx, dy) in steps {
        at = (x + dx, y + dy);
        rt.pointer_move(at.0, at.1);
        rt.frame(FRAME);
    }
    at
}

#[test]
fn a_drag_reads_the_cell_under_its_pointer_through_an_inert_look_and_none_outside_the_grid() {
    let mut rt = rig(|s| {
        s.look = Look::Focusable { inert: true };
        s.drags = true;
        s.disabled.insert((1, 2));
    });
    let steps = [(0.0, H), (2.0 * W, H), (0.0, 3.0 * H), (-W, 0.0)];
    let (x, y) = drag(&mut rt, "c0-0", &steps);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(
        drain(&mut rt),
        [
            "down c0-0",
            "move c0-0",
            "over Some(At(1, 0))",
            "move c0-0",
            "over Some(At(1, 2))",
            "move c0-0",
            "over None",
            "move c0-0",
            "over None",
            "up c0-0",
        ],
        "the pressed cell hears every move, one over a disabled cell too"
    );
}

#[test]
fn a_press_that_travels_past_the_cells_click_slop_along_either_axis_runs_no_press() {
    for (travel, presses) in [
        ((CLICK_SLOP, CLICK_SLOP), true),
        ((CLICK_SLOP + 0.5, 0.0), false),
        ((0.0, -CLICK_SLOP - 0.5), false),
    ] {
        let mut rt = rig(|s| s.drags = true);
        let (x, y) = drag(&mut rt, "c1-1", &[travel, (0.0, 0.0)]);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        let log = drain(&mut rt);
        assert_eq!(
            log.iter().any(|said| said.starts_with("press")),
            presses,
            "{travel:?}, though the pointer came back: {log:?}"
        );
    }
}

#[test]
fn escape_cancels_a_drag_and_reaches_no_key_handler_until_the_next_one() {
    let mut rt = rig(|s| s.drags = true);
    tab_in(&mut rt);
    drain(&mut rt);
    drag(&mut rt, "c1-1", &[(W, 0.0)]);
    drain(&mut rt);
    plain(&mut rt, Key::Escape);
    assert_eq!(drain(&mut rt), ["cancelled c1-1"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(drain(&mut rt), ["key Escape shift=false"]);
}

#[test]
fn a_pressed_cell_that_turns_disabled_or_leaves_hears_one_cancelled_up() {
    let disable: fn(&mut Rig) = |s| {
        s.disabled.insert((2, 2));
    };
    let remove: fn(&mut Rig) = |s| s.rows = 2;
    for (name, change) in [("disabled", disable), ("gone", remove)] {
        let mut rt = rig(|s| s.drags = true);
        let (x, y) = drag(&mut rt, "c2-2", &[(-W, 0.0)]);
        drain(&mut rt);
        rt.update(|s, _| change(s));
        rt.frame(FRAME);
        rt.pointer_move(x - W, y);
        rt.frame(FRAME);
        rt.pointer_up(x - W, y);
        rt.frame(FRAME);
        assert_eq!(drain(&mut rt), ["cancelled c2-2"], "{name}");
    }
}

/// Puts a finger on the middle of `on`, moves it by `(dx, dy)` in ten steps and lifts it.
fn swipe(rt: &mut Runtime<Rig>, on: &str, (dx, dy): (f32, f32)) {
    let (x, y) = center(rt, on);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for i in 1..=10 {
        let part = i as f32 / 10.0;
        let time = f64::from(i) * FRAME;
        rt.touch(1, TouchPhase::Moved, x + dx * part, y + dy * part, time);
        rt.frame(FRAME);
    }
    rt.touch(1, TouchPhase::Ended, x + dx, y + dy, 11.0 * FRAME);
    rt.frame(FRAME);
}

#[test]
fn a_finger_that_first_moves_sideways_drags_and_one_that_moves_up_scrolls_the_grid() {
    let scrolls = |s: &mut Rig| {
        s.rows = 30;
        s.scrolls = true;
        s.drags = true;
    };
    let mut rt = rig(scrolls);
    let top = rect(&rt, "c0-0")[1];
    swipe(&mut rt, "c2-0", (2.0 * W, 0.0));
    let log = drain(&mut rt);
    assert_eq!(log.first().unwrap(), "down c2-0");
    assert!(log.contains(&"over Some(At(2, 2))".into()), "{log:?}");
    assert_eq!(log.last().unwrap(), "up c2-0");
    assert_eq!(rect(&rt, "c0-0")[1], top, "the grid holds still");

    let mut rt = rig(scrolls);
    swipe(&mut rt, "c4-0", (0.0, -3.0 * H));
    assert_eq!(drain(&mut rt), ["down c4-0", "cancelled c4-0"]);
    assert!(top - rect(&rt, "c0-0")[1] >= 2.0 * H, "the grid scrolls");
}

#[test]
fn a_finger_held_on_a_cell_that_drags_opens_no_menu_around_the_grid_and_a_right_click_does() {
    for drags in [false, true] {
        let mut rt = rig(|s| s.drags = drags);
        let (x, y) = center(&rt, "c1-1");
        rt.touch(1, TouchPhase::Started, x, y, 0.0);
        for _ in 0..60 {
            rt.frame(FRAME);
        }
        let held = drain(&mut rt).contains(&"menu".into());
        assert_eq!(held, !drags, "held, the cell's drag is {drags}");
        let mut rt = rig(|s| s.drags = drags);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(FRAME);
        assert_eq!(drain(&mut rt), ["menu"], "the cell's drag is {drags}");
    }
}

/// A grid's host beside selectable text, in a root that takes pastes.
#[derive(Default)]
struct Board {
    consumes: bool,
    log: Vec<String>,
}

fn board_view(_: &Board, _: &mut Cx<Board>) -> El {
    let host = el()
        .key("grid")
        .role("grid")
        .label("Seats")
        .focusable(true)
        .size(W, H)
        .on_key(|s: &mut Board, ev: &KeyEvent, tx: &mut Tx| {
            let Key::Command(c) = ev.key else {
                return false;
            };
            s.log.push(format!("key {c}"));
            if s.consumes && c == 'v' {
                tx.read_clipboard(|s: &mut Board, content, _| {
                    s.log.push(format!("read {:?}", content.text()));
                });
            }
            s.consumes
        });
    let locked = el()
        .key("locked")
        .role("gridcell")
        .label("Total")
        .read_only(true)
        .size(W, H)
        .on_press(|_: &mut Board| {});
    col()
        .on_paste(|s: &mut Board, text, _| s.log.push(format!("root paste {text:?}")))
        .children([host, locked, text("Some words").selectable(true)])
}

fn board() -> (Runtime<Board>, rune::clipboard::MemoryClipboard) {
    let mut rt = Runtime::new(Board::default(), board_view, (320.0, 200.0), Env::default());
    let clipboard = rune::clipboard::memory();
    clipboard.set_text("1\t2");
    rt.use_clipboard(&clipboard);
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("grid", true));
    rt.frame(FRAME);
    (rt, clipboard)
}

const PRIMARY: Mods = Mods {
    cmd: true,
    logo: cfg!(target_os = "macos"),
    ctrl: !cfg!(target_os = "macos"),
    shift: false,
    alt: false,
};

#[test]
fn the_grids_on_key_hears_the_clipboard_keys_before_runes_own_copy_and_the_roots_paste() {
    for consumes in [false, true] {
        let (mut rt, clipboard) = board();
        // ⌘A, which the grid passes, selects the words, so that Rune has text of its own to copy.
        common::drive::key(&mut rt, Key::Command('a'), PRIMARY);
        rt.state.consumes = consumes;
        for c in ['c', 'x', 'v'] {
            common::drive::key(&mut rt, Key::Command(c), PRIMARY);
        }
        rt.frame(FRAME);
        let copied = clipboard.text().map(|text| text.to_string());
        let log = std::mem::take(&mut rt.state.log);
        let (copied_want, last) = match consumes {
            false => ("Some words", "root paste \"Some words\""),
            true => ("1\t2", "read \"1\\t2\""),
        };
        assert_eq!(copied.as_deref(), Some(copied_want), "consumes: {consumes}");
        assert_eq!(
            log,
            ["key a", "key c", "key x", "key v", last],
            "consumes: {consumes}"
        );
    }
}

#[test]
fn the_clipboard_answers_a_key_handler_after_the_keys_of_the_same_frame() {
    let (mut rt, _clipboard) = board();
    rt.state.consumes = true;
    for c in ['v', 'c'] {
        rt.key(KeyEvent {
            key: Key::Command(c),
            mods: PRIMARY,
        });
    }
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["key v", "key c"]);
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["key v", "key c", "read \"1\\t2\""]);
}

#[test]
fn a_read_only_cell_reads_read_only_and_takes_a_press() {
    let (rt, _clipboard) = board();
    let cell = node(&rt, "locked");
    assert_eq!(states(&cell), ["read-only"]);
    let actions = cell["actions"].as_array().unwrap();
    assert!(actions.contains(&"click".into()), "{actions:?}");
}

/// A grid whose middle cell holds a focused field, as the cell being edited does, with the log
/// empty.
fn editing_a_cell(preserve: bool) -> Runtime<Rig> {
    let mut rt = rig(|s| {
        s.look = Look::Text;
        s.field = Some((1, 1));
        s.edit = TextEdit::new("Ada");
        s.preserve = preserve;
    });
    rt.update(|_, tx| tx.focus("field", true));
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "field(ring)");
    drain(&mut rt);
    rt
}

#[test]
fn a_field_in_a_cell_reads_as_its_own_node_inside_it_and_is_the_tab_stop_after_the_grid() {
    let mut rt = rig(|s| {
        s.look = Look::Text;
        s.field = Some((1, 1));
    });
    let cell = node(&rt, "c1-1");
    assert_eq!(
        (&cell["role"], &cell["name"]),
        (&"grid-cell".into(), &"c1-1".into())
    );
    assert_eq!(children(&cell), ["text-input field"]);
    assert_eq!(node(&rt, "field")["name"], "Edit");
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "grid(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "field(ring)");
}

#[test]
fn a_focused_fields_keys_never_reach_the_grids_on_key() {
    let mut rt = editing_a_cell(false);
    for key in [
        Key::Left,
        Key::Down,
        Key::Function(2),
        Key::Backspace,
        Key::Text("x".into()),
    ] {
        plain(&mut rt, key);
    }
    assert_eq!(drain(&mut rt), Vec::<String>::new());
    assert!(rt.state.edit.text.contains('x'), "the field took them");
}

/// The cell has no handler, so the press lands on the grid, and the cell's
/// `preserve_focus_on_press` never applies.
#[test]
fn a_press_on_a_cell_beside_its_field_focuses_the_grid_even_where_the_cell_preserves_focus() {
    for (preserve, lands) in [(true, "grid"), (false, "grid")] {
        let mut rt = editing_a_cell(preserve);
        let [x, y, w, h] = rect(&rt, "c1-1");
        let beside = (x + w * 0.75, y + h / 2.0);
        let field = rect(&rt, "field");
        assert!(
            beside.0 > field[0] + field[2],
            "{beside:?} is beside {field:?}"
        );
        rt.pointer_move(beside.0, beside.1);
        rt.frame(FRAME);
        rt.pointer_down(beside.0, beside.1);
        rt.pointer_up(beside.0, beside.1);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(
            focused(&rt).trim_end_matches("(ring)"),
            lands,
            "preserve={preserve}"
        );
    }
}

#[test]
fn a_press_on_another_cell_takes_focus_from_a_field_before_that_cells_press_runs() {
    let mut rt = editing_a_cell(false);
    click(&mut rt, "c2-2", Mods::default());
    assert_eq!(
        drain(&mut rt),
        [
            "field focused=false",
            "press c2-2 shift=false focused=Some(\"grid\")",
        ],
        "pointer down and up in one frame"
    );
}

#[test]
fn a_double_press_on_a_cell_runs_its_press_each_time_and_its_double_press_last() {
    let mut rt = rig(|s| s.doubles = true);
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    let (x, y) = center(&rt, "c0-1");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
    }
    assert_eq!(
        drain(&mut rt),
        [
            "press c0-1 shift=false focused=Some(\"grid\")",
            "press c0-1 shift=false focused=Some(\"grid\")",
            "double c0-1 focused=Some(\"grid\")",
        ]
    );
}
