use crate::common;

use std::cell::Cell;
use std::num::NonZeroUsize;

use common::combobox::announced;
use common::drive::{FRAME, SHIFT, center, focused, key, node, plain, rect, states};
use rune::accesskit::Action as Ak;
use rune::{
    Cx, DragAutoScroll, El, Env, Key, Mods, PhysicalInput, Runtime, ScrollSpec, TouchPhase, col,
    el, text,
};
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

fn cell_key(name: &str) -> String {
    format!("seats/cell/{name}")
}

fn frames(rt: &mut Runtime<App>, count: usize) {
    for _ in 0..count {
        rt.frame(FRAME);
    }
}

fn hold(rt: &mut Runtime<App>, held: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(held));
    rt.frame(FRAME);
}

fn move_to(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    frames(rt, 2);
}

fn press_down(rt: &mut Runtime<App>, name: &str) -> (f32, f32) {
    let (x, y) = center(rt, &cell_key(name));
    move_to(rt, (x, y));
    rt.pointer_down(x, y);
    frames(rt, 2);
    (x, y)
}

fn drag_over(rt: &mut Runtime<App>, name: &str) -> (f32, f32) {
    let to = center(rt, &cell_key(name));
    move_to(rt, to);
    to
}

fn release(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_up(x, y);
    frames(rt, 2);
}

#[test]
fn a_drag_selects_to_the_cell_under_the_pointer_and_nothing_back_on_the_pressed_cell() {
    let mut rt = multiple();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    let silence = announced(&rt);
    press_down(&mut rt, "A2");
    assert_eq!(active(&rt), "A1", "the press alone changes no cell");
    drag_over(&mut rt, "B2");
    assert_eq!((active(&rt), selected(&rt)), ("A2".into(), vec!["A2"]));
    drag_over(&mut rt, "C3");
    let to_c3 = ["A2", "A3", "B3", "C2", "C3"];
    assert_eq!(selected(&rt), to_c3, "B2 is taken");
    assert_eq!(cell_states(&rt, "C3"), ["selected"]);
    drag_over(&mut rt, "A2");
    assert!(selected(&rt).is_empty());
    let at = drag_over(&mut rt, "C3");
    release(&mut rt, at);
    assert_eq!(selected(&rt), to_c3, "released");
    assert_eq!(
        (active(&rt), focused(&rt)),
        ("A2".to_owned(), "seats".to_owned())
    );
    assert_eq!(announced(&rt), silence, "a drag says nothing");
    key(&mut rt, Key::Right, SHIFT);
    assert_eq!(
        announced(&rt),
        "3 rows by 3 columns selected",
        "Shift goes on from where the drag ended"
    );
}

#[test]
fn a_drag_outside_the_grid_keeps_its_range_and_goes_on_where_it_comes_back() {
    let mut rt = multiple();
    press_down(&mut rt, "B3");
    move_to(&mut rt, (300.0, 5.0));
    assert_eq!(
        (active(&rt), selected(&rt).len()),
        ("B3".to_owned(), 0),
        "a first move that jumps out of the grid still starts the drag"
    );
    drag_over(&mut rt, "C4");
    move_to(&mut rt, (300.0, 200.0));
    assert_eq!(selected(&rt), ["B3", "B4", "C3", "C4"]);
    let at = drag_over(&mut rt, "A4");
    assert_eq!(selected(&rt), ["A3", "A4", "B3", "B4"]);
    release(&mut rt, at);
    drag_over(&mut rt, "C1");
    assert_eq!(selected(&rt).len(), 4, "the pointer is up");
}

#[test]
fn a_press_that_slides_within_its_cell_does_what_a_press_does() {
    let mut rt = multiple();
    click(&mut rt, "A1", Mods::default());
    click(&mut rt, "A4", SHIFT);
    let (x, y) = press_down(&mut rt, "C2");
    move_to(&mut rt, (x + 6.0, y));
    release(&mut rt, (x + 6.0, y));
    assert_eq!((active(&rt), selected(&rt).len()), ("C2".to_owned(), 0));
    hold(&mut rt, SHIFT);
    let (x, y) = press_down(&mut rt, "B3");
    move_to(&mut rt, (x, y + 6.0));
    let to_b3 = ["B3", "C2", "C3"];
    assert_eq!((active(&rt), selected(&rt)), ("C2".into(), to_b3.into()));
    let at = drag_over(&mut rt, "A4");
    release(&mut rt, at);
    hold(&mut rt, Mods::default());
    assert_eq!(
        (active(&rt), selected(&rt)),
        ("C2".into(), to_b3.into()),
        "with Shift it stays on the cell it pressed"
    );
}

#[test]
fn escape_ends_a_drag_with_its_range_and_drops_the_range_the_next_time() {
    let mut rt = multiple();
    press_down(&mut rt, "A3");
    drag_over(&mut rt, "B4");
    plain(&mut rt, Key::Escape);
    assert!(!rt.state.grid.dragging());
    let at = drag_over(&mut rt, "C1");
    release(&mut rt, at);
    assert_eq!(selected(&rt), ["A3", "A4", "B3", "B4"]);
    plain(&mut rt, Key::Escape);
    assert!(selected(&rt).is_empty());
}

#[test]
fn a_drag_ends_when_the_app_removes_or_disables_the_pressed_cell() {
    let remove: fn(&mut App) = |s| s.seats.seats.truncate(8);
    let disable: fn(&mut App) = |s| s.seats.seats[10].taken = true;
    for (change, left) in [(remove, vec![]), (disable, vec!["B3", "B4", "C4"])] {
        let mut rt = multiple();
        press_down(&mut rt, "C3");
        drag_over(&mut rt, "B4");
        rt.update(|s, _| change(s));
        frames(&mut rt, 2);
        assert!(!rt.state.grid.dragging());
        let at = drag_over(&mut rt, "A1");
        assert_eq!(selected(&rt), left);
        release(&mut rt, at);
        assert_eq!(selected(&rt), left);
    }
}

#[test]
fn a_drag_over_a_cell_the_app_removes_in_the_same_frame_keeps_its_range() {
    let mut rt = multiple();
    press_down(&mut rt, "A1");
    let at = drag_over(&mut rt, "B1");
    let (x, y) = center(&rt, &cell_key("C4"));
    rt.update(|s, _| s.seats.seats.truncate(8));
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    assert_eq!(selected(&rt), ["A1", "B1"]);
    release(&mut rt, at);
    assert_eq!(selected(&rt), ["A1", "B1"]);
}

#[test]
fn a_drag_over_cells_the_app_sorts_in_the_same_frame_selects_to_the_one_drawn_under_the_pointer() {
    let mut rt = multiple();
    press_down(&mut rt, "A1");
    let (x, y) = center(&rt, &cell_key("A2"));
    rt.update(|s, _| s.seats.seats.swap(1, 10));
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    let seats = &rt.state.seats.seats;
    assert_eq!((seats[1].name, seats[10].name), ("C3", "A2"));
    assert_eq!(range(&rt), Some([0, 0, 2, 2]));
}

#[test]
fn a_press_on_a_grid_put_back_from_the_middle_of_a_drag_waits_for_its_own_drag() {
    let mut rt = multiple();
    press_down(&mut rt, "A1");
    let at = drag_over(&mut rt, "A3");
    let saved = rt.state.grid.clone();
    release(&mut rt, at);
    rt.update(|s, _| s.grid = saved);
    press_down(&mut rt, "C1");
    assert!(!rt.state.grid.dragging());
    assert_eq!(active(&rt), "A1");
    assert_eq!(selected(&rt), ["A1", "A2", "A3"]);
}

#[test]
fn no_drag_starts_on_a_taken_seat_or_in_a_grid_without_selection() {
    let mut rt = multiple();
    press_down(&mut rt, "B2");
    let at = drag_over(&mut rt, "C4");
    assert_eq!((active(&rt), selected(&rt).len()), ("A1".to_owned(), 0));
    release(&mut rt, at);
    let mut rt = app(Pure::none(), LayoutDirection::LeftToRight);
    press_down(&mut rt, "A2");
    let at = drag_over(&mut rt, "C4");
    assert!(!rt.state.grid.dragging());
    release(&mut rt, at);
    assert_eq!(active(&rt), "A1");
}

#[test]
fn a_right_to_left_drag_selects_the_cells_it_passes() {
    let mut rt = app(Pure::multiple(), LayoutDirection::RightToLeft);
    let (x, _) = press_down(&mut rt, "A2");
    let at = drag_over(&mut rt, "B4");
    assert!(at.0 < x, "B4 is to the left of A2");
    release(&mut rt, at);
    assert_eq!(selected(&rt), ["A2", "A3", "A4", "B3", "B4"]);
}

thread_local! {
    static VIEWS: Cell<usize> = const { Cell::new(0) };
}

fn counted(s: &App, cx: &mut Cx<App>) -> El {
    VIEWS.set(VIEWS.get() + 1);
    view(s, cx)
}

#[test]
fn a_drag_builds_the_view_again_only_where_it_reaches_another_cell() {
    let s = App {
        seats: seats(),
        grid: Pure::multiple(),
        dir: LayoutDirection::LeftToRight,
    };
    let mut rt = Runtime::new(s, counted, (320.0, 240.0), Env::default());
    rt.check_live_only(false);
    frames(&mut rt, 2);
    press_down(&mut rt, "A1");
    let (x, y) = drag_over(&mut rt, "B3");
    let before = VIEWS.get();
    for step in 1..=8 {
        move_to(&mut rt, (x + step as f32, y));
    }
    assert_eq!(VIEWS.get(), before, "over B3 all along");
    drag_over(&mut rt, "B4");
    assert!(VIEWS.get() > before);
}

const ROW_H: f32 = 20.0;
const ROWS_SHOWN: f32 = 10.0;
const TALL_ROWS: usize = 40;

/// Cells named by row and column: `r0c0` to `r39c2`.
fn tall() -> Seats {
    let name = |i: usize| format!("r{}c{}", i / 3, i % 3).leak();
    Seats {
        seats: (0..TALL_ROWS * 3)
            .map(|i| Seat {
                name: name(i),
                taken: false,
            })
            .collect(),
        columns: NonZeroUsize::new(3).unwrap(),
    }
}

fn tall_view(s: &App, cx: &mut Cx<App>) -> El {
    let edges = DragAutoScroll::default().on_pointer_drag(s.grid.dragging());
    let host = col()
        .h(ROW_H * ROWS_SHOWN)
        .scroll(ScrollSpec::default())
        .scroll_drag_auto_scroll(edges);
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        grid().view(s, cx, host, "Seats", s.dir),
    ])
}

fn scrolling() -> Runtime<App> {
    let s = App {
        seats: tall(),
        grid: Pure::multiple(),
        dir: LayoutDirection::LeftToRight,
    };
    let mut rt = Runtime::new(s, tall_view, (320.0, 260.0), Env::default());
    frames(&mut rt, 2);
    rt
}

fn scrolled(rt: &Runtime<App>) -> f32 {
    rect(rt, "seats")[1] - rect(rt, "seats/cell/r0c0")[1]
}

/// The rows and columns the range covers.
fn range(rt: &Runtime<App>) -> Option<[usize; 4]> {
    let seats = &rt.state.seats;
    let grid = Rectangular::new(seats, seats.columns).unwrap();
    let b = rt.state.grid.range(&grid)?;
    Some([b.top, b.left, b.bottom, b.right])
}

/// The row drawn at window height `y`.
fn row_at(rt: &Runtime<App>, y: f32) -> usize {
    ((y - rect(rt, "seats")[1] + scrolled(rt)) / ROW_H) as usize
}

#[test]
fn a_drag_held_near_the_edge_scrolls_the_grid_and_selects_what_comes_under_the_pointer() {
    let mut rt = scrolling();
    let (x, y) = press_down(&mut rt, "r4c1");
    let (far_x, _) = drag_over(&mut rt, "r5c2");
    let near = rect(&rt, "seats")[1] + ROW_H * ROWS_SHOWN - 6.0;
    move_to(&mut rt, (far_x, near));
    frames(&mut rt, 30);
    let held = scrolled(&rt);
    assert!(held > 100.0, "a still pointer scrolled {held}");
    let [top, left, bottom, right] = range(&rt).unwrap();
    assert_eq!((top, left, right), (4, 1, 2));
    assert!(bottom.abs_diff(row_at(&rt, near)) <= 1, "to row {bottom}");
    move_to(&mut rt, (x, y));
    frames(&mut rt, 10);
    let settled = scrolled(&rt);
    let under = row_at(&rt, y);
    assert_eq!(range(&rt), Some([4, 1, under, 1]), "under the pointer");
    release(&mut rt, (x, y));
    move_to(&mut rt, (x, near));
    frames(&mut rt, 20);
    assert_eq!(scrolled(&rt), settled, "released, the edge scrolls nothing");
    assert_eq!(range(&rt), Some([4, 1, under, 1]));
}

#[test]
fn a_click_that_shakes_near_the_edge_scrolls_nothing_and_selects_one_cell() {
    for (held, expected) in [(Mods::default(), None), (SHIFT, Some([2, 0, 9, 1]))] {
        let mut rt = scrolling();
        click(&mut rt, "r2c0", Mods::default());
        hold(&mut rt, held);
        let (x, y) = press_down(&mut rt, "r9c1");
        for travel in [1.0, 3.0] {
            move_to(&mut rt, (x, y + travel));
            frames(&mut rt, 20);
        }
        assert_eq!(scrolled(&rt), 0.0, "held, Shift {}", held.shift);
        release(&mut rt, (x, y + 3.0));
        assert_eq!(scrolled(&rt), 0.0, "released, Shift {}", held.shift);
        assert_eq!(range(&rt), expected);
        let on = if held.shift { "r2c0" } else { "r9c1" };
        assert_eq!(active(&rt), on);
    }
}

#[test]
fn a_drag_held_in_the_last_row_it_pressed_scrolls_on() {
    let mut rt = scrolling();
    let (x, y) = press_down(&mut rt, "r9c1");
    for travel in [4.0, 5.0] {
        move_to(&mut rt, (x, y + travel));
    }
    frames(&mut rt, 30);
    assert!(scrolled(&rt) > 100.0, "scrolled {}", scrolled(&rt));
    assert_eq!(range(&rt).map(|[top, ..]| top), Some(9));
}

#[test]
fn a_drag_that_scrolls_its_pressed_cell_back_under_the_pointer_scrolls_past_it() {
    let mut rt = scrolling();
    let (x, _) = press_down(&mut rt, "r6c1");
    let [_, top, _, h] = rect(&rt, "seats");
    drag_over(&mut rt, "r7c1");
    move_to(&mut rt, (x, top + h - 4.0));
    frames(&mut rt, 60);
    assert!(scrolled(&rt) > 10.0 * ROW_H, "scrolled {}", scrolled(&rt));
    move_to(&mut rt, (x, top + 4.0));
    frames(&mut rt, 180);
    assert_eq!(scrolled(&rt), 0.0);
    assert_eq!(range(&rt), Some([0, 1, 6, 1]));
}

#[test]
fn a_wheel_during_a_drag_scrolls_and_the_next_move_selects_to_the_cell_under_the_pointer() {
    let mut rt = scrolling();
    press_down(&mut rt, "r4c1");
    let (x, y) = drag_over(&mut rt, "r5c1");
    rt.wheel(x, y, -3.0 * ROW_H);
    frames(&mut rt, 30);
    assert!(scrolled(&rt) >= 2.0 * ROW_H, "scrolled {}", scrolled(&rt));
    assert_eq!(range(&rt), Some([4, 1, 5, 1]), "until it moves");
    move_to(&mut rt, (x + 1.0, y));
    assert_eq!(range(&rt), Some([4, 1, row_at(&rt, y), 1]));
}

/// A finger that goes down on the middle of `on` and moves through `to`, still down.
fn finger(rt: &mut Runtime<App>, on: &str, to: &[(f32, f32)]) {
    let (x, y) = center(rt, &cell_key(on));
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    frames(rt, 2);
    for (i, (dx, dy)) in to.iter().enumerate() {
        let time = 0.05 * (i + 1) as f64;
        rt.touch(1, TouchPhase::Moved, x + dx, y + dy, time);
        frames(rt, 3);
    }
}

#[test]
fn a_finger_that_first_moves_sideways_selects_and_scrolls_at_the_edge() {
    let mut rt = scrolling();
    finger(&mut rt, "r4c0", &[(12.0, 0.0), (40.0, 40.0)]);
    assert_eq!(range(&rt), Some([4, 0, 6, 1]));
    assert_eq!(scrolled(&rt), 0.0);
    let (x, _) = center(&rt, "seats/cell/r4c1");
    let [_, top, _, h] = rect(&rt, "seats");
    rt.touch(1, TouchPhase::Moved, x, top + h - 4.0, 0.2);
    frames(&mut rt, 30);
    assert!(scrolled(&rt) > 100.0, "scrolled {}", scrolled(&rt));
    rt.touch(1, TouchPhase::Ended, x, top + h - 4.0, 0.8);
    frames(&mut rt, 2);
    assert!(!rt.state.grid.dragging());
    assert_eq!(active(&rt), "r4c0");
}

#[test]
fn a_finger_that_first_moves_up_scrolls_and_one_that_taps_presses() {
    let mut rt = scrolling();
    finger(&mut rt, "r6c1", &[(0.0, -30.0), (40.0, -60.0)]);
    let (x, y) = center(&rt, "seats/cell/r6c1");
    rt.touch(1, TouchPhase::Ended, x, y, 0.2);
    frames(&mut rt, 2);
    assert!(scrolled(&rt) > 40.0, "scrolled {}", scrolled(&rt));
    assert_eq!((active(&rt), range(&rt)), ("r0c0".to_owned(), None));
    let mut rt = scrolling();
    finger(&mut rt, "r6c1", &[]);
    let (x, y) = center(&rt, "seats/cell/r6c1");
    rt.touch(1, TouchPhase::Ended, x, y, 0.1);
    frames(&mut rt, 2);
    assert_eq!((active(&rt), range(&rt)), ("r6c1".to_owned(), None));
}
