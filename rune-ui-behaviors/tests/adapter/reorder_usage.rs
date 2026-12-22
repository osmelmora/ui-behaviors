use crate::common;

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use common::drive::{
    FRAME, center, focus, focused, listening, node, plain, read_out, rect, space, states,
};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::{Reorder, ReorderState, lens};
use ui_behaviors::reorder::{Layout, MessageKind, Reason};
use ui_behaviors::{Item, LayoutDirection, Reorder as Model};

const ITEM_WIDTH: f32 = 100.0;
const ITEM_HEIGHT: f32 = 40.0;
const LIST_WIDTH: f32 = 300.0;

struct Task {
    name: &'static str,
    pinned: bool,
}

impl Item for Task {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.pinned
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Takes,
    Refuses,
    Groups,
    OwnWords,
    MixedWidths,
    WholeItem,
    WatchesFocus,
}

struct App {
    tasks: Vec<Task>,
    reorder: ReorderState<&'static str>,
    setup: Setup,
    heard: Vec<(Vec<&'static str>, Reason)>,
    selection: Vec<&'static str>,
    group_reads: Cell<usize>,
    group_saw_press: Cell<Option<bool>>,
    group_fails: Cell<bool>,
    keys_past_the_list: usize,
    focus_seen: Vec<bool>,
}

fn width(setup: Setup, key: &str) -> f32 {
    match (setup, key) {
        (Setup::MixedWidths, "a" | "b") => 160.0,
        (Setup::MixedWidths, "f") => 100.0,
        (Setup::MixedWidths, _) => 70.0,
        _ => ITEM_WIDTH,
    }
}

fn list(setup: Setup) -> Reorder<App, Vec<Task>> {
    let list = Reorder::new("tasks", lens!(App => tasks, reorder))
        .item(move |_, item, handle| {
            let item = row()
                .size(width(setup, item.key), ITEM_HEIGHT)
                .child(handle)
                .child(text(item.label.to_string()));
            match setup {
                Setup::WatchesFocus => item.on_focus_within_change(|s: &mut App, inside, _| {
                    s.focus_seen.push(inside);
                }),
                _ => item,
            }
        })
        .on_reorder(|s: &mut App, order, reason, _: &mut Tx| {
            s.heard.push((order.clone(), reason));
            if s.setup == Setup::Refuses {
                return false;
            }
            s.tasks
                .sort_by_key(|t| order.iter().position(|k| *k == t.name));
            true
        });
    match setup {
        Setup::Groups => list.group(|s: &App, key| {
            assert!(!s.group_fails.get(), "the app's group failed");
            s.group_reads.set(s.group_reads.get() + 1);
            let press = s.reorder.model().drag_id().is_some();
            s.group_saw_press.set(Some(press));
            match s.selection.contains(key) {
                true => s.selection.clone(),
                false => vec![*key],
            }
        }),
        Setup::OwnWords => list.message(|_, message, label| match message.kind {
            MessageKind::Move => format!("{label}, track {}.", message.position),
            _ => format!("{label} {:?}", message.kind),
        }),
        Setup::WholeItem => list.drag_whole_item(),
        Setup::Takes | Setup::Refuses | Setup::MixedWidths | Setup::WatchesFocus => list,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col()
        .size(LIST_WIDTH, 400.0)
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.keys_past_the_list += 1;
            false
        })
        .child(list(s.setup).view(s, cx, "Tasks", LayoutDirection::LeftToRight))
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run(setup: Setup, layout: Layout) -> Runtime<App> {
    run_in(view, setup, layout)
}

fn run_in(view: fn(&App, &mut Cx<App>) -> El, setup: Setup, layout: Layout) -> Runtime<App> {
    let app = App {
        tasks: ["a", "b", "c", "d", "e", "f"]
            .map(|name| Task {
                name,
                pinned: false,
            })
            .into(),
        reorder: ReorderState::new(Model::new(layout)),
        setup,
        heard: Vec::new(),
        selection: vec!["a", "c"],
        group_reads: Cell::new(0),
        group_saw_press: Cell::new(None),
        group_fails: Cell::new(false),
        keys_past_the_list: 0,
        focus_seen: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (LIST_WIDTH, 400.0), Env::default());
    tick(&mut rt);
    rt
}

fn tick(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

fn said(rt: &Runtime<App>) -> String {
    fn find(v: &Value) -> Option<String> {
        if v["role"] == "status" && v.get("key").is_none() {
            return v["name"]
                .as_str()
                .map(|s| s.trim_end_matches('\u{200B}').to_owned());
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&rt.accessibility_json()).unwrap_or_default()
}

fn order(rt: &Runtime<App>) -> Vec<&'static str> {
    rt.state.tasks.iter().map(|t| t.name).collect()
}

fn shown(rt: &Runtime<App>) -> Vec<&'static str> {
    rt.state.reorder.model().order(&rt.state.tasks)
}

fn listed(rt: &Runtime<App>) -> Vec<String> {
    (node(rt, "tasks")["children"]
        .as_array()
        .into_iter()
        .flatten())
    .filter(|n| n["role"] == "list-item")
    .map(|n| n["name"].as_str().unwrap_or_default().to_owned())
    .collect()
}

fn press(rt: &mut Runtime<App>, key: &str) -> (f32, f32) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    tick(rt);
    (x, y)
}

fn move_to(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    tick(rt);
}

fn release(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_up(x, y);
    tick(rt);
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn a_drop_the_app_takes_reorders_its_rows_once_with_the_reason() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    focus(&mut rt, "tasks/handle/a");
    space(&mut rt);
    plain(&mut rt, Key::Down);
    assert!(rt.state.heard.is_empty(), "nothing commits before the drop");
    space(&mut rt);
    assert_eq!(
        rt.state.heard,
        [(vec!["b", "a", "c", "d", "e", "f"], Reason::Key)]
    );
    assert_eq!(order(&rt), ["b", "a", "c", "d", "e", "f"]);
    assert_eq!(said(&rt), "Dropped a at position 2 of 6.");
    assert_eq!(focused(&rt), "tasks/handle/a(ring)");
}

#[test]
fn a_drop_the_app_refuses_keeps_the_order_and_says_the_item_moved_back() {
    let mut rt = run(Setup::Refuses, Layout::Vertical);
    focus(&mut rt, "tasks/handle/a");
    space(&mut rt);
    plain(&mut rt, Key::Down);
    space(&mut rt);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(order(&rt), ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(
        shown(&rt),
        order(&rt),
        "the list shows the app's order again"
    );
    assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
}

#[test]
fn a_group_moves_as_one_block_and_says_how_many_items_move() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    focus(&mut rt, "tasks/handle/c");
    space(&mut rt);
    assert_eq!(said(&rt), "Picked up 2 items, position 3 of 6.");
    assert_eq!(
        focused(&rt),
        "tasks/handle/c(ring)",
        "focus follows the gathered item"
    );
    plain(&mut rt, Key::End);
    space(&mut rt);
    assert_eq!(order(&rt), ["b", "d", "e", "f", "a", "c"]);
    assert_eq!(said(&rt), "Dropped 2 items at position 6 of 6.");
}

#[test]
fn the_apps_words_replace_vercels() {
    let mut rt = run(Setup::OwnWords, Layout::Vertical);
    focus(&mut rt, "tasks/handle/b");
    space(&mut rt);
    assert_eq!(said(&rt), "b Grab");
    plain(&mut rt, Key::Home);
    assert_eq!(said(&rt), "b, track 1.");
}

#[test]
fn in_a_grid_down_moves_an_item_a_row_of_the_drawn_columns() {
    let mut rt = run(Setup::Takes, Layout::Grid);
    focus(&mut rt, "tasks/handle/a");
    space(&mut rt);
    plain(&mut rt, Key::Down);
    space(&mut rt);
    assert_eq!(order(&rt), ["b", "c", "d", "a", "e", "f"]);
}

#[test]
fn a_release_in_a_grid_of_mixed_widths_drops_where_the_last_move_showed_it() {
    let mut rt = run(Setup::MixedWidths, Layout::Grid);
    press(&mut rt, "tasks/handle/a");
    move_to(&mut rt, 201.0, 41.0);
    let shown = shown(&rt);
    assert_eq!(shown, ["b", "c", "a", "d", "e", "f"]);
    release(&mut rt, 201.0, 41.0);
    assert_eq!(rt.state.heard, [(shown, Reason::Drag)]);
}

#[test]
fn a_press_released_within_the_threshold_drags_nothing() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    let (x, y) = press(&mut rt, "tasks/handle/a");
    move_to(&mut rt, x, y + 2.0);
    release(&mut rt, x, y + 2.0);
    assert!(rt.state.heard.is_empty());
    assert_eq!(said(&rt), "");
}

#[test]
fn a_drag_gathers_its_group_before_it_finds_the_place() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    let (x, _) = press(&mut rt, "tasks/handle/c");
    move_to(&mut rt, x, ITEM_HEIGHT);
    release(&mut rt, x, ITEM_HEIGHT);
    assert_eq!(
        rt.state.heard,
        [(vec!["b", "a", "c", "d", "e", "f"], Reason::Drag)]
    );
}

#[test]
fn a_key_reads_the_group_once_when_it_picks_the_item_up() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    focus(&mut rt, "tasks/handle/a");
    plain(&mut rt, Key::Down);
    assert_eq!(rt.state.group_reads.get(), 0);
    space(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Escape);
    assert_eq!(rt.state.group_reads.get(), 1);
}

#[test]
fn a_drag_reads_the_group_once_when_it_crosses_the_threshold() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    rt.update(|s, _| s.selection.clear());
    let (x, y) = press(&mut rt, "tasks/handle/a");
    rt.update(|s, _| s.selection = vec!["a", "c"]);
    tick(&mut rt);
    move_to(&mut rt, x, y + 90.0);
    move_to(&mut rt, x, y + 130.0);
    let moving = rt.state.reorder.model().moving(&rt.state.tasks).unwrap();
    assert_eq!(moving.keys, ["a", "c"]);
    assert_eq!(rt.state.group_reads.get(), 1);
}

#[test]
fn an_assistive_click_on_a_handle_does_what_space_does() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    assert!(actions(&node(&rt, "tasks/handle/a")).contains(&"click"));
    assert!(rt.accessibility_action("tasks/handle/a", Action::Click, None));
    tick(&mut rt);
    assert_eq!(said(&rt), "Picked up a, position 1 of 6.");
    assert!(rt.accessibility_action("tasks/handle/a", Action::Click, None));
    tick(&mut rt);
    assert_eq!(said(&rt), "Dropped a at position 1 of 6.");
    assert_eq!(shown(&rt), order(&rt));
}

#[test]
fn an_assistive_click_focuses_the_handle_so_the_arrows_move_its_item() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    focus(&mut rt, "after");
    assert!(rt.accessibility_action("tasks/handle/a", Action::Click, None));
    tick(&mut rt);
    assert_eq!(focused(&rt), "tasks/handle/a(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(shown(&rt), ["b", "a", "c", "d", "e", "f"]);
}

/// Item a is up and moved last, with focus on its handle.
fn holding_a_last(setup: Setup) -> Runtime<App> {
    let mut rt = run(setup, Layout::Vertical);
    focus(&mut rt, "tasks/handle/a");
    space(&mut rt);
    plain(&mut rt, Key::End);
    assert_eq!(said(&rt), "a, position 6 of 6.");
    rt
}

fn press_blank_space(rt: &mut Runtime<App>) {
    rt.pointer_move(LIST_WIDTH - 5.0, 395.0);
    rt.pointer_down(LIST_WIDTH - 5.0, 395.0);
    release(rt, LIST_WIDTH - 5.0, 395.0);
}

#[test]
fn focus_on_another_control_puts_a_keyboard_item_back_and_stays_there() {
    let mut rt = holding_a_last(Setup::Takes);
    focus(&mut rt, "after");
    tick(&mut rt);
    assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
    assert_eq!(listed(&rt), ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(rt.state.heard.is_empty(), "nothing dropped");
}

#[test]
fn focus_on_another_items_handle_puts_the_first_back_and_space_picks_up_its_own() {
    for after_a_blank_press in [false, true] {
        let mut rt = holding_a_last(Setup::Takes);
        if after_a_blank_press {
            press_blank_space(&mut rt);
            assert_eq!(focused(&rt), "");
            assert_eq!(listed(&rt), ["b", "c", "d", "e", "f", "a"], "a stays up");
        }
        focus(&mut rt, "tasks/handle/b");
        tick(&mut rt);
        assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
        space(&mut rt);
        assert_eq!(said(&rt), "Picked up b, position 2 of 6.");
        assert_eq!(listed(&rt), ["a", "b", "c", "d", "e", "f"]);
        assert!(rt.state.heard.is_empty(), "nothing dropped");
    }
}

#[test]
fn a_press_on_another_items_handle_puts_the_first_back_and_the_next_press_drags() {
    let mut rt = holding_a_last(Setup::Takes);
    let (x, y) = press(&mut rt, "tasks/handle/b");
    assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
    assert_eq!(focused(&rt), "tasks/handle/b");
    move_to(&mut rt, x, y + 3.0 * ITEM_HEIGHT);
    assert_eq!(listed(&rt), ["a", "b", "c", "d", "e", "f"]);
    release(&mut rt, x, y + 3.0 * ITEM_HEIGHT);
    assert!(rt.state.heard.is_empty(), "the list moved under that press");
    rt.settle_all();
    tick(&mut rt);
    let (x, _) = press(&mut rt, "tasks/handle/b");
    let past_c = center(&rt, "tasks/row/c").1 + 1.0;
    move_to(&mut rt, x, past_c);
    release(&mut rt, x, past_c);
    assert_eq!(order(&rt), ["a", "c", "b", "d", "e", "f"]);
}

#[test]
fn only_the_press_that_moved_focus_drags_nothing_however_soon_the_next_comes() {
    let mut rt = holding_a_last(Setup::Takes);
    let at = rt.clock();
    for drags in [false, true] {
        let (x, y) = center(&rt, "tasks/handle/b");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.reorder.model().drag_id().is_some(), drags);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
    }
    assert_eq!(rt.clock(), at);
}

#[test]
fn an_assistive_click_on_another_handle_puts_the_first_item_back_and_picks_up_its_own() {
    let mut rt = holding_a_last(Setup::Takes);
    let mut link = listening(&mut rt);
    read_out(&mut rt, &mut link);
    assert!(rt.accessibility_action("tasks/handle/b", Action::Click, None));
    tick(&mut rt);
    assert!(rt.state.heard.is_empty(), "nothing dropped");
    assert_eq!(
        read_out(&mut rt, &mut link),
        [
            "Moved a back to position 1 of 6.",
            "Picked up b, position 2 of 6."
        ]
    );
    assert_eq!(focused(&rt), "tasks/handle/b(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(listed(&rt), ["a", "c", "b", "d", "e", "f"]);
}

#[test]
fn focus_that_leaves_during_a_drag_leaves_the_drag_going() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    let (x, _) = press(&mut rt, "tasks/handle/a");
    let past_b = center(&rt, "tasks/row/b").1 + 1.0;
    move_to(&mut rt, x, past_b);
    assert_eq!(listed(&rt)[..2], ["b", "a"]);
    focus(&mut rt, "after");
    tick(&mut rt);
    assert_eq!(listed(&rt)[..2], ["b", "a"]);
    release(&mut rt, x, past_b);
    assert_eq!(order(&rt), ["b", "a", "c", "d", "e", "f"]);
}

#[test]
fn the_apps_own_focus_handler_on_an_item_still_runs() {
    let mut rt = holding_a_last(Setup::WatchesFocus);
    rt.state.focus_seen.clear();
    focus(&mut rt, "after");
    assert_eq!(rt.state.focus_seen, [false]);
    tick(&mut rt);
    assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
}

#[test]
fn the_group_reads_the_open_press_in_the_apps_state() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    press(&mut rt, "tasks/handle/a");
    space(&mut rt);
    assert_eq!(
        rt.state.group_saw_press.get(),
        Some(true),
        "a key during a press"
    );
    let mut rt = run(Setup::Groups, Layout::Vertical);
    let (x, y) = press(&mut rt, "tasks/handle/a");
    move_to(&mut rt, x, y + 20.0);
    assert_eq!(
        rt.state.group_saw_press.get(),
        Some(true),
        "a drag past the threshold"
    );
}

#[test]
fn a_group_that_panics_leaves_the_reorder_as_it_was() {
    let mut rt = run(Setup::Groups, Layout::Vertical);
    let (x, y) = press(&mut rt, "tasks/handle/a");
    let id = rt.state.reorder.model().drag_id();
    assert!(id.is_some());
    rt.state.group_fails.set(true);
    rt.pointer_move(x, y + 20.0);
    let frame = catch_unwind(AssertUnwindSafe(|| rt.frame(FRAME)));
    assert!(frame.is_err());
    assert_eq!(rt.state.reorder.model().drag_id(), id);
    assert_eq!(rt.state.reorder.model().moving(&rt.state.tasks), None);
}

#[test]
fn a_whole_item_drag_starts_on_its_handle_too() {
    let mut rt = run(Setup::WholeItem, Layout::Vertical);
    let (x, _) = press(&mut rt, "tasks/handle/a");
    let (_, y) = center(&rt, "tasks/row/b");
    move_to(&mut rt, x, y + 1.0);
    release(&mut rt, x, y + 1.0);
    assert_eq!(
        rt.state.heard,
        [(vec!["b", "a", "c", "d", "e", "f"], Reason::Drag)]
    );
}

#[test]
fn a_pinned_tasks_handle_reads_as_disabled_and_takes_no_click() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    rt.update(|s, _| s.tasks[3].pinned = true);
    tick(&mut rt);
    let pinned = node(&rt, "tasks/handle/d");
    assert!(states(&pinned).contains(&"disabled"), "{pinned}");
    assert!(!actions(&pinned).contains(&"click"), "{pinned}");
    assert!(!rt.accessibility_action("tasks/handle/d", Action::Click, None));
    assert!(!states(&node(&rt, "tasks/handle/c")).contains(&"disabled"));
    focus(&mut rt, "tasks/handle/d");
    assert_eq!(focused(&rt), "tasks/handle/d(ring)", "it stays a Tab stop");
}

#[test]
fn a_key_the_list_doesnt_know_stays_with_it_while_an_item_is_up() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    focus(&mut rt, "tasks/handle/a");
    plain(&mut rt, Key::Function(13));
    assert_eq!(rt.state.keys_past_the_list, 1, "before a pickup it passes");
    space(&mut rt);
    plain(&mut rt, Key::Function(13));
    assert_eq!(rt.state.keys_past_the_list, 1);
}

#[test]
fn a_moved_item_the_app_removes_and_restores_doesnt_bring_its_move_back() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    focus(&mut rt, "tasks/handle/f");
    space(&mut rt);
    plain(&mut rt, Key::Home);
    assert_eq!(listed(&rt), ["f", "a", "b", "c", "d", "e"]);
    let f = Cell::new(None);
    rt.update(|s, _| f.set(s.tasks.pop()));
    tick(&mut rt);
    rt.update(|s, _| s.tasks.extend(f.take()));
    tick(&mut rt);
    assert_eq!(listed(&rt), ["a", "b", "c", "d", "e", "f"]);
    focus(&mut rt, "tasks/handle/f");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.heard.is_empty(), "Enter picks f up again");
    assert_eq!(said(&rt), "Picked up f, position 6 of 6.");
}

#[test]
fn a_move_stays_before_the_item_the_list_last_showed_after_it() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    focus(&mut rt, "tasks/handle/f");
    space(&mut rt);
    for _ in 0..3 {
        plain(&mut rt, Key::Up);
    }
    assert_eq!(listed(&rt), ["a", "b", "f", "c", "d", "e"]);
    let a = Cell::new(None);
    rt.update(|s, _| a.set(Some(s.tasks.remove(0))));
    tick(&mut rt);
    assert_eq!(listed(&rt), ["b", "f", "c", "d", "e"]);
    rt.update(|s, _| s.tasks.extend(a.take()));
    tick(&mut rt);
    assert_eq!(
        listed(&rt),
        ["b", "f", "c", "d", "e", "a"],
        "f stays before c"
    );
    plain(&mut rt, Key::Enter);
    let dropped = vec!["b", "f", "c", "d", "e", "a"];
    assert_eq!(rt.state.heard, [(dropped, Reason::Key)]);
    assert_eq!(said(&rt), "Dropped f at position 2 of 6.");
}

fn takes_c_out_and_back(s: &App, cx: &mut Cx<App>) -> El {
    let count = s.tasks.len();
    col()
        .child(
            el().key(format!("take/{count}"))
                .on_mount(|s: &mut App, _: &mut Tx| s.tasks.retain(|t| t.name != "c")),
        )
        .child(view(s, cx))
        .child(
            el().key(format!("put-back/{count}"))
                .on_mount(|s: &mut App, _: &mut Tx| {
                    let c = Task {
                        name: "c",
                        pinned: false,
                    };
                    s.tasks.insert(2, c);
                }),
        )
}

#[test]
fn a_change_no_view_shows_leaves_the_move_as_it_is() {
    let mut rt = run_in(takes_c_out_and_back, Setup::Takes, Layout::Vertical);
    focus(&mut rt, "tasks/handle/c");
    space(&mut rt);
    plain(&mut rt, Key::Home);
    let g = Task {
        name: "g",
        pinned: false,
    };
    rt.update(|s, _| s.tasks.push(g));
    tick(&mut rt);
    assert_eq!(listed(&rt), ["c", "a", "b", "d", "e", "f", "g"]);
    plain(&mut rt, Key::Enter);
    let dropped = vec!["c", "a", "b", "d", "e", "f", "g"];
    assert_eq!(rt.state.heard, [(dropped, Reason::Key)]);
    assert_eq!(said(&rt), "Dropped c at position 1 of 7.");
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_drop_the_item_under_the_pointer() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    let (x, y) = center(&rt, "tasks/handle/a");
    let (_, c) = center(&rt, "tasks/row/c");
    let past_c = c + ITEM_HEIGHT / 4.0;
    let mut link = listening(&mut rt);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x, past_c);
    rt.pointer_up(x, past_c);
    tick(&mut rt);
    let dropped = vec!["b", "c", "a", "d", "e", "f"];
    assert_eq!(rt.state.heard, [(dropped, Reason::Drag)]);
    // Rune reads every announcement in turn: the move's words, then the drop's. Rune `272a23c`
    // read only the last in a frame.
    let heard = ["a, position 3 of 6.", "Dropped a at position 3 of 6."];
    assert_eq!(read_out(&mut rt, &mut link), heard);
}

fn drag_along(rt: &mut Runtime<App>, one_frame: bool, path: &[(f32, f32)]) {
    let (&(x, y), moves) = path.split_first().unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    for &(x, y) in moves {
        if !one_frame {
            tick(rt);
        }
        rt.pointer_move(x, y);
    }
    let &(x, y) = path.last().unwrap();
    rt.pointer_up(x, y);
    tick(rt);
}

#[test]
fn a_second_move_in_the_frame_hit_tests_the_items_where_the_first_move_put_them() {
    for one_frame in [false, true] {
        let mut rt = run(Setup::Takes, Layout::Vertical);
        let (x, y) = center(&rt, "tasks/handle/a");
        let (_, b) = center(&rt, "tasks/row/b");
        let first_row = rect(&rt, "tasks/row/a");
        let below_first_row = first_row[1] + first_row[3] + 5.0;
        let path = [(x, y), (x, b + 5.0), (x, below_first_row)];
        drag_along(&mut rt, one_frame, &path);
        let dropped = vec!["b", "a", "c", "d", "e", "f"];
        assert_eq!(
            rt.state.heard,
            [(dropped, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

#[test]
fn a_second_move_in_the_frame_leaves_a_gathered_group_where_the_first_put_it() {
    for one_frame in [false, true] {
        let mut rt = run(Setup::Groups, Layout::Vertical);
        let (x, y) = center(&rt, "tasks/handle/a");
        let (_, b) = center(&rt, "tasks/row/b");
        let path = [(x, y), (x, b + 5.0), (x + 1.0, b + 5.0)];
        drag_along(&mut rt, one_frame, &path);
        let dropped = vec!["a", "c", "b", "d", "e", "f"];
        assert_eq!(
            rt.state.heard,
            [(dropped, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

fn in_a_popover(s: &App, cx: &mut Cx<App>) -> El {
    let list = list(s.setup).item(|_, item, handle| {
        row()
            .size(ITEM_WIDTH, ITEM_HEIGHT)
            .min_h(ITEM_HEIGHT)
            .child(handle)
            .child(text(item.label.to_string()))
    });
    let page = col()
        .min_h(680.0)
        .child(el().size(260.0, 300.0).min_h(300.0))
        .child(el().key("trigger").size(40.0, 20.0).min_h(20.0));
    let scroll = (col().size(280.0, 400.0))
        .scroll(rune::ScrollSpec::default())
        .child(page);
    let popover = (col().size(110.0, 240.0))
        .anchored("trigger", rune::Side::Top, rune::Align::Start, 0.0)
        .raise()
        .child(list.view(s, cx, "Tasks", LayoutDirection::LeftToRight));
    col().size(LIST_WIDTH, 400.0).child(scroll).child(popover)
}

#[test]
fn a_one_frame_drag_in_a_popover_a_scroll_flipped_lands_under_the_pointer() {
    for one_frame in [false, true] {
        let mut rt = run_in(in_a_popover, Setup::Takes, Layout::Vertical);
        let top = |rt: &Runtime<App>, key| rect(rt, key)[1];
        assert!(top(&rt, "tasks/row/a") < top(&rt, "trigger"));
        rt.pointer_move(220.0, 140.0);
        tick(&mut rt);
        for _ in 0..5 {
            rt.wheel(220.0, 140.0, -50.0);
            tick(&mut rt);
        }
        let flipped = top(&rt, "tasks/row/a") > top(&rt, "trigger");
        assert!(flipped, "the scroll flipped the popover below its trigger");
        let (x, y) = center(&rt, "tasks/handle/a");
        let (_, c) = center(&rt, "tasks/row/c");
        drag_along(&mut rt, one_frame, &[(x, y), (x, c + 8.0)]);
        let dropped = vec!["b", "c", "a", "d", "e", "f"];
        assert_eq!(
            rt.state.heard,
            [(dropped, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

#[test]
fn a_press_that_finds_no_rect_for_the_list_drags_nothing_in_its_frame() {
    fn rekeyed(s: &App, cx: &mut Cx<App>) -> El {
        let list = list(s.setup).view(s, cx, "Tasks", LayoutDirection::LeftToRight);
        col().size(LIST_WIDTH, 400.0).child(list.key("elsewhere"))
    }
    let mut rt = run_in(rekeyed, Setup::Takes, Layout::Vertical);
    let (x, y) = center(&rt, "tasks/handle/a");
    let (_, c) = center(&rt, "tasks/row/c");
    drag_along(&mut rt, true, &[(x, y), (x, c + 8.0)]);
    assert!(rt.state.heard.is_empty());
    assert_eq!(order(&rt), ["a", "b", "c", "d", "e", "f"]);
}

#[test]
fn a_row_the_app_removes_before_a_redraw_gives_its_rect_to_no_other_row() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    let (x, _) = press(&mut rt, "tasks/handle/a");
    let (_, b) = center(&rt, "tasks/row/b");
    let (_, c) = center(&rt, "tasks/row/c");
    rt.update(|s, _| {
        s.tasks.remove(1);
    });
    assert_eq!(center(&rt, "tasks/row/c").1, c, "no build ran");
    let short_of_c = (b + c) / 2.0;
    rt.pointer_move(x, short_of_c);
    rt.pointer_up(x, short_of_c);
    tick(&mut rt);
    assert!(
        rt.state.heard.is_empty(),
        "the pointer passed no drawn row's middle"
    );
}

#[test]
fn a_row_the_app_adds_before_a_redraw_has_no_rect_until_a_build_reads_one() {
    let mut rt = run(Setup::Takes, Layout::Vertical);
    let (x, _) = press(&mut rt, "tasks/handle/a");
    let (_, b) = center(&rt, "tasks/row/b");
    let (_, c) = center(&rt, "tasks/row/c");
    let g = Task {
        name: "g",
        pinned: false,
    };
    rt.update(|s, _| s.tasks.insert(1, g));
    let past_b = (b + c) / 2.0;
    rt.pointer_move(x, past_b);
    rt.pointer_up(x, past_b);
    tick(&mut rt);
    let dropped = vec!["g", "b", "a", "c", "d", "e", "f"];
    assert_eq!(rt.state.heard, [(dropped, Reason::Drag)]);
}

fn scrolled_with_a_scaled_row(s: &App, cx: &mut Cx<App>) -> El {
    let list = list(s.setup).item(|_, item, handle| {
        let row = row()
            .size(ITEM_WIDTH, ITEM_HEIGHT)
            .min_h(ITEM_HEIGHT)
            .child(handle)
            .child(text(item.label.to_string()));
        match *item.key {
            "c" => row.scale(1.05),
            _ => row,
        }
    });
    let list = list.view(s, cx, "Tasks", LayoutDirection::LeftToRight);
    col().child(
        list.size(LIST_WIDTH, 130.0)
            .scroll(rune::ScrollSpec::default()),
    )
}

#[test]
fn a_rows_own_scale_leaves_a_one_frame_drag_in_a_scrolled_list_where_it_lands() {
    for one_frame in [false, true] {
        let mut rt = run_in(scrolled_with_a_scaled_row, Setup::Takes, Layout::Vertical);
        rt.update(|_, tx| tx.scroll_to_instant("tasks", 0.0, 36.0));
        tick(&mut rt);
        let elements = rt.elements();
        let info = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key));
        let (list, row) = (info("tasks").unwrap(), info("tasks/row/c").unwrap());
        assert_eq!((list.scale, row.scale, row.scrolled[1]), (1.0, 1.05, 36.0));
        let (x, y) = center(&rt, "tasks/handle/b");
        let (_, c) = center(&rt, "tasks/row/c");
        drag_along(&mut rt, one_frame, &[(x, y), (x, c + 8.0)]);
        let dropped = vec!["a", "c", "b", "d", "e", "f"];
        assert_eq!(
            rt.state.heard,
            [(dropped, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

thread_local! {
    static BUILDS: Cell<usize> = const { Cell::new(0) };
}

fn counted(s: &App, cx: &mut Cx<App>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    view(s, cx)
}

fn scrolling(s: &App, cx: &mut Cx<App>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    let list = list(s.setup).item(|_, item, handle| {
        row()
            .size(ITEM_WIDTH, ITEM_HEIGHT)
            .min_h(ITEM_HEIGHT)
            .child(handle)
            .child(text(item.label.to_string()))
    });
    let page = col()
        .key("page")
        .size(LIST_WIDTH, 100.0)
        .scroll(rune::ScrollSpec::default())
        .child(list.view(s, cx, "Tasks", LayoutDirection::LeftToRight));
    col().child(page)
}

#[test]
fn scrolling_an_idle_list_runs_no_view() {
    let mut rt = run_in(scrolling, Setup::Takes, Layout::Vertical);
    let (x, y) = center(&rt, "page");
    rt.pointer_move(x, y);
    tick(&mut rt);
    let top = rect(&rt, "tasks/row/a")[1];
    BUILDS.set(0);
    for _ in 0..5 {
        rt.wheel(x, y, -10.0);
        rt.frame(FRAME);
    }
    let scrolled = top - rect(&rt, "tasks/row/a")[1];
    assert_eq!(scrolled, 50.0, "each frame's wheel scrolls the list");
    assert_eq!(BUILDS.get(), 0, "views run while the list scrolls");
}

#[test]
fn focus_the_app_moves_into_an_idle_list_runs_the_view_once() {
    let mut rt = run_in(scrolling, Setup::Takes, Layout::Vertical);
    rt.check_live_only(false);
    BUILDS.set(0);
    focus(&mut rt, "tasks/handle/a");
    assert_eq!(focused(&rt), "tasks/handle/a(ring)");
    assert_eq!(BUILDS.get(), 1);
}

#[test]
fn a_press_runs_the_view_once() {
    let mut rt = run_in(counted, Setup::Takes, Layout::Vertical);
    let (x, y) = center(&rt, "tasks/handle/a");
    rt.pointer_move(x, y);
    tick(&mut rt);
    BUILDS.set(0);
    rt.pointer_down(x, y);
    tick(&mut rt);
    assert_eq!(
        BUILDS.get(),
        1,
        "the last frame answers the first reads of the rects"
    );
}

thread_local! {
    static COMPARED: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Eq)]
struct CountedKey(usize);

impl std::hash::Hash for CountedKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for CountedKey {
    fn eq(&self, other: &Self) -> bool {
        COMPARED.with(|n| n.set(n.get() + 1));
        self.0 == other.0
    }
}

impl std::fmt::Display for CountedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

struct Numbered(CountedKey);

impl Item for Numbered {
    type Key = CountedKey;
    fn key(&self) -> CountedKey {
        self.0
    }
    fn label(&self) -> &str {
        "Item"
    }
}

struct Many {
    rows: Vec<Numbered>,
    reorder: ReorderState<CountedKey>,
}

fn many(s: &Many, cx: &mut Cx<Many>) -> El {
    Reorder::new("many", lens!(Many => rows, reorder))
        .group(|s: &Many, _| s.rows.iter().map(Item::key).collect())
        .item(|_, _, handle| row().size(ITEM_WIDTH, 30.0).child(handle))
        .view(s, cx, "Many", LayoutDirection::LeftToRight)
}

fn comparisons_in_a_grouped_drag_frame(n: usize) -> usize {
    let app = Many {
        rows: (0..n).map(|i| Numbered(CountedKey(i))).collect(),
        reorder: ReorderState::new(Model::default()),
    };
    let mut rt = Runtime::new(app, many, (LIST_WIDTH, 300.0), Env::default());
    rt.frame(FRAME);
    let (x, y) = center(&rt, "many/handle/0");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    COMPARED.with(|n| n.set(0));
    rt.pointer_move(x, y + 5.0);
    rt.frame(FRAME);
    COMPARED.with(Cell::get)
}

#[test]
fn a_drag_frame_grows_linearly_with_the_group() {
    let small = comparisons_in_a_grouped_drag_frame(512);
    let large = comparisons_in_a_grouped_drag_frame(1024);
    assert!(large < 3 * small, "{small} comparisons, then {large}");
}

#[test]
fn tab_puts_an_item_held_by_keys_back_and_goes_on() {
    let mut rt = holding_a_last(Setup::Takes);
    plain(&mut rt, Key::Tab);
    assert_eq!(said(&rt), "Moved a back to position 1 of 6.");
    assert_eq!(listed(&rt), ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(rt.state.heard.is_empty());
}
