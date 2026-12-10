use crate::common;

use std::num::NonZeroUsize;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, focused, key, node, plain, states};
use rune::accesskit::Action as Ak;
use rune::{Cx, El, Env, Key, Mods, PhysicalInput, Runtime, col, el, text};
use rune_ui_behaviors::{Grid, lens};
use ui_behaviors::{Collection, Grid as Pure, Item, LayoutDirection, Rectangular};

struct Seat {
    name: &'static str,
    taken: bool,
}

impl Item for Seat {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.taken
    }
}

struct Seats {
    seats: Vec<Seat>,
    columns: NonZeroUsize,
}

impl Collection for Seats {
    type Key = &'static str;
    fn len(&self) -> usize {
        self.seats.len()
    }
    fn key(&self, index: usize) -> &'static str {
        self.seats.key(index)
    }
    fn label(&self, index: usize) -> std::borrow::Cow<'_, str> {
        self.seats.label(index)
    }
    fn disabled(&self, index: usize) -> bool {
        self.seats.disabled(index)
    }
}

struct App {
    seats: Seats,
    grid: Pure<&'static str>,
    dir: LayoutDirection,
}

fn seats() -> Seats {
    let names = [
        "A1", "A2", "A3", "A4", "B1", "B2", "B3", "B4", "C1", "C2", "C3", "C4",
    ];
    Seats {
        seats: names
            .into_iter()
            .map(|name| Seat {
                name,
                taken: name == "B2",
            })
            .collect(),
        columns: NonZeroUsize::new(4).unwrap(),
    }
}

fn grid() -> Grid<App, Seats> {
    Grid::new("seats", lens!(App => seats, grid), |s: &Seats| s.columns)
        .page_rows(NonZeroUsize::new(2).unwrap())
        .cell(|_, cell| text(cell.label.to_string()).size(40.0, 20.0))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        grid().view(s, cx, col(), "Seats", s.dir),
        el().key("after").focusable(true).size(40.0, 20.0),
    ])
}

fn app(grid: Pure<&'static str>, dir: LayoutDirection) -> Runtime<App> {
    let s = App {
        seats: seats(),
        grid,
        dir,
    };
    let mut rt = Runtime::new(s, view, (320.0, 240.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn multiple() -> Runtime<App> {
    app(Pure::multiple(), LayoutDirection::LeftToRight)
}

fn tab_in(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(rt, Key::Tab);
}

fn active(rt: &Runtime<App>) -> String {
    node(rt, "seats")["activeDescendant"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches("seats/cell/")
        .to_owned()
}

fn selected(rt: &Runtime<App>) -> Vec<&'static str> {
    let seats = &rt.state.seats;
    let grid = Rectangular::new(seats, seats.columns).unwrap();
    rt.state.grid.selection(&grid).selected_keys(&grid)
}

fn cell_states(rt: &Runtime<App>, name: &str) -> Vec<String> {
    states(&node(rt, &format!("seats/cell/{name}")))
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn click(rt: &mut Runtime<App>, name: &str, held: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(held));
    rt.frame(FRAME);
    let (x, y) = center(rt, &format!("seats/cell/{name}"));
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.frame(FRAME);
}

const CMD: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: true,
    logo: cfg!(target_os = "macos"),
};
const MAC_CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
    cmd: false,
    logo: false,
};

#[test]
fn the_grid_is_one_tab_stop_that_comes_back_to_its_active_cell() {
    let mut rt = multiple();
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "seats(ring)");
    assert_eq!(active(&rt), "A1");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Down);
    assert_eq!(
        active(&rt),
        "C2",
        "Down from A2 passes over the taken B2 to C2"
    );
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "seats(ring)");
    assert_eq!(active(&rt), "C2", "focus comes back to the cell it left");
}

#[test]
fn rows_and_cells_read_their_roles_indexes_and_states() {
    let rt = multiple();
    let grid = node(&rt, "seats");
    assert_eq!(
        (
            &grid["role"],
            &grid["name"],
            &grid["rowCount"],
            &grid["columnCount"]
        ),
        (&"grid".into(), &"Seats".into(), &3.into(), &4.into())
    );
    assert!(states(&grid).contains(&"multiselectable"));
    let rows: Vec<String> = grid["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{} {} {}", r["role"], r["key"], r["rowIndex"]))
        .collect();
    assert_eq!(
        rows,
        [
            "\"row\" \"seats/row/A1\" 1",
            "\"row\" \"seats/row/B1\" 2",
            "\"row\" \"seats/row/C1\" 3",
        ]
    );
    let b3 = node(&rt, "seats/cell/B3");
    assert_eq!(
        (
            &b3["role"],
            &b3["name"],
            &b3["rowIndex"],
            &b3["columnIndex"]
        ),
        (&"grid-cell".into(), &"B3".into(), &2.into(), &3.into())
    );
    assert!(
        b3["children"].as_array().is_none_or(|c| c.is_empty()),
        "the kit's look is hidden: {b3}"
    );
    assert_eq!(cell_states(&rt, "B3"), ["unselected"]);
    assert_eq!(cell_states(&rt, "B2"), ["disabled", "unselected"]);
    assert!(states(&node(&rt, "seats/row/B1")).is_empty());
}

#[test]
fn without_selection_cells_read_no_selected_state() {
    let rt = app(Pure::none(), LayoutDirection::LeftToRight);
    assert!(!states(&node(&rt, "seats")).contains(&"multiselectable"));
    assert!(cell_states(&rt, "A1").is_empty());
}

#[test]
fn keys_move_the_active_cell_in_two_dimensions() {
    let mut rt = multiple();
    tab_in(&mut rt);
    let mut path = Vec::new();
    for (k, mods) in [
        (Key::Down, Mods::default()),
        (Key::Right, Mods::default()),
        (Key::End, Mods::default()),
        (Key::PageDown, Mods::default()),
        (Key::Home, CMD),
        (Key::End, CMD),
        (Key::Home, Mods::default()),
    ] {
        key(&mut rt, k, mods);
        path.push(active(&rt));
    }
    assert_eq!(path, ["B1", "B3", "B4", "C4", "A1", "C4", "C1"]);
    assert_eq!(focused(&rt), "seats(ring)");
}

#[test]
fn right_to_left_swaps_left_and_right() {
    let mut rt = app(Pure::none(), LayoutDirection::RightToLeft);
    tab_in(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(active(&rt), "A2");
    let a1 = common::drive::rect(&rt, "seats/cell/A1");
    let a2 = common::drive::rect(&rt, "seats/cell/A2");
    assert!(a2[0] < a1[0], "A2 sits left of A1: {a2:?} {a1:?}");
}

#[test]
fn shift_keys_select_a_rectangle_and_say_its_size() {
    let mut rt = multiple();
    tab_in(&mut rt);
    plain(&mut rt, Key::Right);
    key(&mut rt, Key::Right, SHIFT);
    assert_eq!(announced(&rt), "1 row by 2 columns selected");
    key(&mut rt, Key::Down, SHIFT);
    assert_eq!(announced(&rt), "2 rows by 2 columns selected");
    assert_eq!(selected(&rt), ["A2", "A3", "B3"], "B2 is taken");
    assert_eq!(active(&rt), "A2", "focus stays on the anchor");
    assert_eq!(cell_states(&rt, "B3"), ["selected"]);
    assert_eq!(cell_states(&rt, "B2"), ["disabled", "unselected"]);
    key(&mut rt, Key::Escape, Mods::default());
    assert_eq!(announced(&rt), "1 cell selected");
    assert!(selected(&rt).is_empty());
    key(&mut rt, Key::Text(" ".into()), SHIFT);
    assert_eq!(announced(&rt), "1 row by 4 columns selected");
}

#[test]
fn control_a_on_macos_and_the_primary_modifier_select_every_cell() {
    let mut rt = multiple();
    tab_in(&mut rt);
    let mac = cfg!(target_os = "macos");
    key(
        &mut rt,
        if mac {
            Key::Text("a".into())
        } else {
            Key::Command('a')
        },
        if mac { MAC_CTRL } else { CMD },
    );
    assert_eq!(announced(&rt), "3 rows by 4 columns selected");
    assert_eq!(selected(&rt).len(), 11);
}

#[test]
fn a_press_makes_a_cell_active_and_shift_press_selects_to_it() {
    let mut rt = multiple();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    click(&mut rt, "B3", Mods::default());
    assert_eq!(
        focused(&rt),
        "seats",
        "a press focuses the grid without the ring"
    );
    assert_eq!(active(&rt), "B3");
    click(&mut rt, "C4", SHIFT);
    assert_eq!(active(&rt), "B3");
    assert_eq!(selected(&rt), ["B3", "B4", "C3", "C4"]);
    click(&mut rt, "B2", Mods::default());
    assert_eq!(
        (active(&rt), selected(&rt).len()),
        ("B3".to_owned(), 4),
        "a press on a taken seat changes no cell state"
    );
    assert_eq!(focused(&rt), "seats");
}

#[test]
fn an_assistive_click_makes_a_cell_active_and_focuses_the_grid() {
    let mut rt = multiple();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    assert!(rt.accessibility_action("seats/cell/C1", Ak::Click, None));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(active(&rt), "C1");
    assert_eq!(focused(&rt), "seats");
    assert!(!rt.accessibility_action("seats/cell/B2", Ak::Click, None));
}

#[test]
fn a_cell_the_app_moves_stays_active_at_its_new_place() {
    let mut rt = multiple();
    tab_in(&mut rt);
    plain(&mut rt, Key::Right);
    rt.update(|s, _| s.seats.seats.reverse());
    rt.frame(FRAME);
    assert_eq!(active(&rt), "A2");
    plain(&mut rt, Key::Up);
    assert_eq!(
        active(&rt),
        "C2",
        "A2 is in the last row now, and Up passes over the taken B2 to C2"
    );
}

#[test]
fn control_alone_with_home_and_end_reaches_the_grids_corners() {
    let mut rt = multiple();
    tab_in(&mut rt);
    plain(&mut rt, Key::Down);
    key(&mut rt, Key::End, MAC_CTRL);
    assert_eq!(active(&rt), "C4");
    key(&mut rt, Key::Home, MAC_CTRL);
    assert_eq!(active(&rt), "A1");
    key(
        &mut rt,
        Key::Down,
        Mods {
            shift: true,
            ..MAC_CTRL
        },
    );
    assert_eq!(announced(&rt), "3 rows by 1 column selected");
}

#[test]
fn a_range_reads_the_cells_between_its_corners_after_the_app_moves_cells() {
    let mut rt = multiple();
    tab_in(&mut rt);
    key(&mut rt, Key::Right, SHIFT);
    key(&mut rt, Key::Down, SHIFT);
    rt.update(|s, _| s.seats.seats.swap(1, 11));
    rt.frame(FRAME);
    assert_eq!(
        ["A1", "C4", "B1", "A2"].map(|name| cell_states(&rt, name)),
        [["selected"], ["selected"], ["selected"], ["unselected"]],
        "C4 sits where A2 was, inside the rectangle from A1 to B2"
    );
    assert_eq!(selected(&rt), ["A1", "C4", "B1"]);
}

fn focusable_looks(s: &App, cx: &mut Cx<App>) -> El {
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        grid()
            .cell(|_, cell| {
                el().key(format!("look-{}", cell.label))
                    .focusable(true)
                    .size(40.0, 20.0)
            })
            .view(s, cx, col(), "Seats", s.dir),
        el().key("after").focusable(true).size(40.0, 20.0),
    ])
}

#[test]
fn a_focusable_element_in_a_cells_look_adds_no_tab_stop_and_its_press_is_the_cells() {
    let s = App {
        seats: seats(),
        grid: Pure::multiple(),
        dir: LayoutDirection::LeftToRight,
    };
    let mut rt = Runtime::new(s, focusable_looks, (320.0, 240.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    tab_in(&mut rt);
    assert_eq!(focused(&rt), "seats(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    let (x, y) = center(&rt, "look-B3");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        (active(&rt), focused(&rt)),
        ("B3".to_owned(), "seats".to_owned())
    );
}
