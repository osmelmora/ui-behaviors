use crate::common;

use std::collections::HashSet;

use common::drive::{FRAME, SHIFT, center, focused, node, plain, rect, states};
use rune::accesskit::Action as Ak;
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, ScrollSpec, Tx, col, el, row, text,
};

const W: f32 = 40.0;
const H: f32 = 20.0;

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
        .size(W, H);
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
    cell.on_press(move |s: &mut Rig, tx: &mut Tx| {
        s.log.push(format!(
            "press {key} shift={} focused={:?}",
            tx.mods().shift,
            tx.focused()
        ));
    })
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
    col().children([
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

fn children(v: &serde_json::Value) -> Vec<String> {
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
