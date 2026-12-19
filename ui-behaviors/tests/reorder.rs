use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::num::NonZeroUsize;

use ui_behaviors::drag::DragEnd;
use ui_behaviors::reorder::{
    Commit, Layout, Message, MessageKind, Outcome, Reason, Reorder, columns_of, drop_index,
    grid_drop_index, moved_to,
};
use ui_behaviors::{Collection, Item, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};
use MessageKind::*;

#[derive(Clone, Debug)]
struct Row {
    key: &'static str,
    disabled: bool,
}

impl Item for Row {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.key
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
}

fn rows(keys: &[&'static str]) -> Vec<Row> {
    keys.iter()
        .map(|&key| Row {
            key,
            disabled: false,
        })
        .collect()
}

fn keys(rows: &[Row]) -> Vec<&'static str> {
    rows.iter().map(|r| r.key).collect()
}

fn apply(rows: &mut Vec<Row>, commit: &Commit<&'static str>) {
    let old = std::mem::take(rows);
    for key in &commit.order {
        rows.push(old.iter().find(|r| r.key == *key).unwrap().clone());
    }
}

fn said(
    kind: MessageKind,
    key: &'static str,
    count: usize,
    at: (usize, usize),
) -> Message<&'static str> {
    Message {
        kind,
        key,
        count,
        position: at.0,
        total: at.1,
    }
}

const ONE: NonZeroUsize = NonZeroUsize::MIN;

fn alone(_: &&'static str) -> Vec<&'static str> {
    Vec::new()
}

struct List {
    rows: Vec<Row>,
    reorder: Reorder<&'static str>,
    group: Vec<&'static str>,
}

impl List {
    fn new(keys: &[&'static str], layout: Layout) -> Self {
        List {
            rows: rows(keys),
            reorder: Reorder::new(layout),
            group: Vec::new(),
        }
    }

    fn press(&mut self, on: &'static str, key: KeyName<'static>) -> Outcome<&'static str> {
        self.key_with(on, key, Mods::NONE, Ltr, ONE)
    }

    fn key_with(
        &mut self,
        on: &'static str,
        key: KeyName<'static>,
        mods: Mods,
        dir: LayoutDirection,
        columns: NonZeroUsize,
    ) -> Outcome<&'static str> {
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        };
        let out = self
            .reorder
            .on_key(&self.rows, &on, &press, dir, columns, |_| {
                self.group.clone()
            });
        if let Some(commit) = &out.commit {
            apply(&mut self.rows, commit);
        }
        out
    }

    fn shown(&self) -> Vec<&'static str> {
        self.reorder.order(&self.rows)
    }
}

fn stacked<'a>(order: &'a [&'static str]) -> impl Fn(&&'static str) -> Option<Rect> + 'a {
    move |key| {
        let at = order.iter().position(|k| k == key)? as f64;
        Some(Rect::new(0.0, at * 40.0, 100.0, 40.0))
    }
}

fn tiled<'a>(
    order: &'a [&'static str],
    columns: usize,
) -> impl Fn(&&'static str) -> Option<Rect> + 'a {
    move |key| {
        let at = order.iter().position(|k| k == key)?;
        let (x, y) = ((at % columns) as f64 * 100.0, (at / columns) as f64 * 40.0);
        Some(Rect::new(x, y, 100.0, 40.0))
    }
}

#[test]
fn space_picks_an_item_up_arrows_move_it_and_space_drops_it_in_one_commit() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    let out = list.press("b", KeyName::Space);
    assert!(out.handled);
    assert_eq!(out.said, Some(said(Grab, "b", 1, (2, 4))));
    let moving = list.reorder.moving(&list.rows).unwrap();
    assert_eq!((moving.key, moving.pointer), ("b", false));
    let out = list.press("b", KeyName::Down);
    assert_eq!(out.said, Some(said(Move, "b", 1, (3, 4))));
    assert_eq!(
        out.focus,
        Some("b"),
        "focus stays on the item the list moved"
    );
    list.press("b", KeyName::Down);
    assert_eq!(list.shown(), ["a", "c", "d", "b"]);
    assert_eq!(
        keys(&list.rows),
        ["a", "b", "c", "d"],
        "nothing commits until the drop"
    );
    let out = list.press("b", KeyName::Space);
    let commit = out.commit.unwrap();
    assert_eq!(commit.order, ["a", "c", "d", "b"]);
    assert_eq!(commit.reason, Reason::Key);
    assert_eq!(commit.landed, said(Drop, "b", 1, (4, 4)));
    assert_eq!(commit.refused, Some(said(Cancel, "b", 1, (2, 4))));
    assert_eq!(out.said, None, "the commit carries what is said");
    assert_eq!(keys(&list.rows), ["a", "c", "d", "b"]);
    assert_eq!(list.reorder.moving(&list.rows), None);
}

#[test]
fn enter_picks_up_and_drops_too_and_a_drop_in_place_commits_nothing() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    assert!(list.press("a", KeyName::Enter).handled);
    let out = list.press("a", KeyName::Enter);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Drop, "a", 1, (1, 3))));
    assert_eq!(out.focus, Some("a"));
}

#[test]
fn home_and_end_move_the_item_to_either_end_and_arrows_stop_there() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.press("c", KeyName::Space);
    list.press("c", KeyName::Home);
    assert_eq!(list.shown(), ["c", "a", "b", "d"]);
    let out = list.press("c", KeyName::Up);
    assert!(
        out.handled && out.said.is_none(),
        "already first: nothing to say"
    );
    list.press("c", KeyName::End);
    assert_eq!(list.shown(), ["a", "b", "d", "c"]);
}

#[test]
fn escape_puts_the_item_back_and_changes_nothing() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.press("a", KeyName::Space);
    list.press("a", KeyName::Down);
    let out = list.press("a", KeyName::Escape);
    assert!(out.handled);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Cancel, "a", 1, (1, 4))));
    assert_eq!(out.focus, Some("a"));
    assert_eq!(list.shown(), ["a", "b", "c", "d"]);
    assert!(!list.reorder.is_active());
}

#[test]
fn tab_puts_the_item_back_and_lets_focus_move_on() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    list.press("a", KeyName::Space);
    list.press("a", KeyName::Down);
    let out = list.press("a", KeyName::Tab);
    assert!(!out.handled, "Tab goes on to move focus");
    assert_eq!(out.said, Some(said(Cancel, "a", 1, (1, 3))));
    assert_eq!(out.focus, None);
    assert_eq!(list.shown(), ["a", "b", "c"]);
}

#[test]
fn focus_that_leaves_puts_a_keyboard_item_back_and_asks_for_no_focus() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    assert_eq!(list.reorder.focus_left(&list.rows), Outcome::default());
    list.press("a", KeyName::Space);
    list.press("a", KeyName::End);
    let out = list.reorder.focus_left(&list.rows);
    assert_eq!(out.said, Some(said(Cancel, "a", 1, (1, 3))));
    assert_eq!((out.commit, out.focus), (None, None));
    assert_eq!(list.shown(), ["a", "b", "c"]);
    let next = list.press("b", KeyName::Space);
    assert_eq!(next.said, Some(said(Grab, "b", 1, (2, 3))));
}

#[test]
fn focus_that_leaves_lets_a_pointer_keep_its_drag() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    let press = list.reorder.press(&list.rows, &"a", Point::new(10.0, 10.0));
    let (id, at) = (press.id.unwrap(), Point::new(10.0, 70.0));
    let rect = stacked(&["a", "b", "c"]);
    (list.reorder).drag_to(&list.rows, id, at, Ltr, rect, alone);
    assert_eq!(list.shown(), ["b", "a", "c"]);
    assert_eq!(list.reorder.focus_left(&list.rows), Outcome::default());
    assert_eq!(list.shown(), ["b", "a", "c"]);
}

#[test]
fn arrows_are_left_to_the_list_until_an_item_is_picked_up() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    assert_eq!(list.press("a", KeyName::Down), Outcome::default());
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let out = list.key_with("a", KeyName::Space, primary, Ltr, ONE);
    assert_eq!(out, Outcome::default(), "a modified Space picks nothing up");
}

#[test]
fn other_keys_are_swallowed_while_an_item_is_up() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.press("a", KeyName::Space);
    let out = list.press("a", KeyName::Right);
    assert!(out.handled && out.said.is_none());
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let out = list.key_with("a", KeyName::Down, primary, Ltr, ONE);
    assert!(out.handled && out.said.is_none());
    assert!(list.press("a", KeyName::Text("x")).handled);
    assert_eq!(list.shown(), ["a", "b", "c", "d"]);
}

#[test]
fn a_horizontal_list_moves_with_left_and_right_swapped_right_to_left() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Horizontal);
    list.key_with("a", KeyName::Space, Mods::NONE, Rtl, ONE);
    list.key_with("a", KeyName::Left, Mods::NONE, Rtl, ONE);
    assert_eq!(list.shown(), ["b", "a", "c", "d"]);
    list.key_with("a", KeyName::Down, Mods::NONE, Rtl, ONE);
    assert_eq!(
        list.shown(),
        ["b", "a", "c", "d"],
        "Down is no step in a row"
    );
}

#[test]
fn a_disabled_item_cant_be_picked_up_but_others_move_past_it() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    list.rows[1].disabled = true;
    assert_eq!(list.press("b", KeyName::Space), Outcome::default());
    assert_eq!(list.reorder.moving(&list.rows), None);
    list.press("a", KeyName::Space);
    list.press("a", KeyName::Down);
    list.press("a", KeyName::Space);
    assert_eq!(keys(&list.rows), ["b", "a", "c"]);
}

#[test]
fn move_item_commits_at_once_like_move_to_top() {
    let list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    let commit = list.reorder.move_item(&list.rows, &"c", 0).unwrap();
    assert_eq!(commit.order, ["c", "a", "b", "d"]);
    assert_eq!(commit.reason, Reason::Code);
    assert_eq!(commit.landed, said(Drop, "c", 1, (1, 4)));
    assert_eq!(commit.refused, None);
    let moved = rows(&["c", "a", "b", "d"]);
    assert_eq!(list.reorder.move_item(&moved, &"c", 0), None);
}

#[test]
fn a_drag_past_the_threshold_picks_the_item_up_reorders_by_middles_and_drops_in_one_commit() {
    let mut rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 21.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(out, Outcome::default(), "within the threshold");
    assert_eq!(reorder.moving(&rows), None);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 105.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(out.said, Some(said(Move, "a", 1, (3, 4))));
    assert_eq!(out.focus, None, "a pointer moves no focus");
    let moving = reorder.moving(&rows).unwrap();
    assert_eq!((moving.key, moving.pointer), ("a", true));
    assert_eq!(moving.order, ["b", "c", "a", "d"]);
    let out = reorder.end(&rows, id, DragEnd::Commit);
    let commit = out.commit.unwrap();
    assert_eq!(
        (commit.order.as_slice(), commit.reason),
        (&["b", "c", "a", "d"][..], Reason::Drag)
    );
    apply(&mut rows, &commit);
    assert_eq!(reorder.moving(&rows), None);
    assert!(!reorder.is_active());
}

#[test]
fn a_drag_that_starts_says_the_pickup_when_it_moves_nothing() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 30.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(out.said, Some(said(Grab, "a", 1, (1, 4))));
}

#[test]
fn a_press_that_doesnt_move_is_a_click_and_changes_nothing() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    assert!(reorder.is_active());
    assert_eq!(reorder.end(&rows, id, DragEnd::Commit), Outcome::default());
    assert!(!reorder.is_active());
}

#[test]
fn a_cancelled_drag_puts_the_item_back() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 105.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    let out = reorder.end(&rows, id, DragEnd::Cancel);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Cancel, "a", 1, (1, 4))));
    assert_eq!(out.focus, None);
    assert_eq!(reorder.order(&rows), ["a", "b", "c", "d"]);
}

#[test]
fn keys_are_swallowed_while_a_pointer_drags() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 105.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    let space = KeyPress {
        key: KeyName::Space,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    };
    let out = reorder.on_key(&rows, &"a", &space, Ltr, ONE, alone);
    assert!(out.handled && out.commit.is_none() && out.said.is_none());
}

#[test]
fn a_press_while_the_keyboard_holds_an_item_starts_nothing() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    list.press("a", KeyName::Space);
    let pressed = list.reorder.press(&list.rows, &"b", Point::new(0.0, 50.0));
    assert_eq!(pressed.id, None);
}

#[test]
fn a_new_press_ends_the_drag_that_missed_its_release_without_committing_it() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let first = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        first,
        Point::new(10.0, 105.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    let pressed = reorder.press(&rows, &"b", Point::new(10.0, 60.0));
    assert_eq!(pressed.outcome.said, Some(said(Cancel, "a", 1, (1, 4))));
    assert_eq!(pressed.outcome.commit, None);
    let second = pressed.id.unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        second,
        Point::new(10.0, 145.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(reorder.moving(&rows).unwrap().key, "b");
    assert_eq!(
        reorder.drag_to(
            &rows,
            first,
            Point::new(0.0, 0.0),
            Ltr,
            stacked(&shown),
            alone
        ),
        Outcome::default()
    );
}

#[test]
fn a_drag_of_a_disabled_item_ends_its_press() {
    let mut rows = rows(&["a", "b", "c"]);
    rows[0].disabled = true;
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 105.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(out, Outcome::default());
    assert!(!reorder.is_active());
}

#[test]
fn drop_index_counts_the_middles_the_pointer_has_passed_backwards_right_to_left() {
    assert_eq!(drop_index(&[20.0, 60.0, 100.0], 70.0, false), 2);
    assert_eq!(drop_index(&[20.0, 60.0, 100.0], 0.0, false), 0);
    assert_eq!(drop_index(&[300.0, 200.0, 100.0], 150.0, true), 2);
}

#[test]
fn moved_to_is_none_when_the_item_is_already_there() {
    let order = ["a", "b", "c"];
    assert_eq!(moved_to(&order, &["a"], 0), None);
    assert_eq!(moved_to(&order, &["a"], 5), Some(vec!["b", "c", "a"]));
}

#[test]
fn moved_to_moves_several_keys_as_one_block_in_list_order() {
    let order = ["a", "b", "c", "d", "e"];
    assert_eq!(
        moved_to(&order, &["d", "b"], 0),
        Some(vec!["b", "d", "a", "c", "e"])
    );
    assert_eq!(
        moved_to(&order, &["a", "c"], 3),
        Some(vec!["b", "d", "e", "a", "c"])
    );
    assert_eq!(moved_to(&["a", "b", "c"], &["b", "c"], 1), None);
}

#[test]
fn grid_drop_index_goes_after_rows_above_the_pointer_and_the_passed_middles_on_its_row() {
    let rects: Vec<Rect> = (0..6)
        .map(|i| Rect::new((i % 3) as f64 * 100.0, (i / 3) as f64 * 40.0, 100.0, 40.0))
        .collect();
    let at = |x, y| Point::new(x, y);
    assert_eq!(grid_drop_index(&rects, at(10.0, 10.0), false), 0);
    assert_eq!(grid_drop_index(&rects, at(160.0, 10.0), false), 2);
    assert_eq!(grid_drop_index(&rects, at(10.0, 50.0), false), 3);
    assert_eq!(grid_drop_index(&rects, at(290.0, 70.0), false), 6);
    assert_eq!(grid_drop_index(&rects, at(0.0, 200.0), false), 6);
    assert_eq!(grid_drop_index(&rects, at(140.0, 10.0), true), 2);
}

#[test]
fn columns_of_counts_the_items_on_the_first_row() {
    let n = |n| NonZeroUsize::new(n).unwrap();
    assert_eq!(columns_of(&[0.0, 0.0, 0.0, 40.0, 40.0]), n(3));
    assert_eq!(columns_of(&[0.0, 40.0, 80.0]), n(1));
    assert_eq!(columns_of(&[]), n(1));
}

const SIX: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

#[test]
fn picking_up_a_grouped_item_gathers_the_group_where_it_is_and_moves_it_as_one_block() {
    let mut list = List::new(&SIX, Layout::Vertical);
    list.group = vec!["b", "e"];
    let out = list.press("e", KeyName::Space);
    assert_eq!(
        out.focus,
        Some("e"),
        "gathering moves the item, so focus follows it"
    );
    let moving = list.reorder.moving(&list.rows).unwrap();
    assert_eq!((moving.key, moving.keys.as_slice()), ("e", &["b", "e"][..]));
    assert_eq!(moving.order, ["a", "c", "d", "b", "e", "f"]);
    list.press("e", KeyName::Down);
    let out = list.press("e", KeyName::Space);
    assert_eq!(out.commit.unwrap().order, ["a", "c", "d", "f", "b", "e"]);
}

#[test]
fn escape_puts_the_whole_group_back_where_each_item_was() {
    let mut list = List::new(&SIX, Layout::Vertical);
    list.group = vec!["a", "f"];
    list.press("a", KeyName::Space);
    list.press("a", KeyName::Down);
    list.press("a", KeyName::Escape);
    assert_eq!(list.shown(), SIX);
}

#[test]
fn messages_count_the_items_that_move_together() {
    let mut list = List::new(&SIX, Layout::Vertical);
    list.group = vec!["a", "c"];
    let out = list.press("a", KeyName::Space);
    assert_eq!(out.said, Some(said(Grab, "a", 2, (1, 6))));
}

#[test]
fn a_disabled_item_in_the_group_stays_behind() {
    let mut list = List::new(&SIX, Layout::Vertical);
    list.rows[2].disabled = true;
    list.group = vec!["a", "c", "d"];
    list.press("a", KeyName::Space);
    assert_eq!(list.reorder.moving(&list.rows).unwrap().keys, ["a", "d"]);
}

#[test]
fn in_a_grid_left_and_right_move_by_one_up_and_down_by_a_row_and_a_row_past_either_end_stays_put() {
    let mut list = List::new(&SIX, Layout::Grid);
    let three = NonZeroUsize::new(3).unwrap();
    let key = |list: &mut List, key| list.key_with("a", key, Mods::NONE, Ltr, three);
    key(&mut list, KeyName::Space);
    key(&mut list, KeyName::Down);
    assert_eq!(list.shown(), ["b", "c", "d", "a", "e", "f"]);
    let out = key(&mut list, KeyName::Down);
    assert!(out.handled && out.said.is_none());
    assert_eq!(list.shown(), ["b", "c", "d", "a", "e", "f"]);
    key(&mut list, KeyName::Right);
    assert_eq!(list.shown(), ["b", "c", "d", "e", "a", "f"]);
    key(&mut list, KeyName::Up);
    assert_eq!(list.shown(), ["b", "a", "c", "d", "e", "f"]);
}

#[test]
fn a_grid_drag_finds_its_place_by_rows_then_by_the_middles_on_the_pointers_row() {
    let rows = rows(&SIX);
    let mut reorder = Reorder::new(Layout::Grid);
    let id = reorder
        .press(&rows, &"a", Point::new(50.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        id,
        Point::new(160.0, 60.0),
        Ltr,
        tiled(&shown, 3),
        alone,
    );
    let commit = reorder.end(&rows, id, DragEnd::Commit).commit.unwrap();
    assert_eq!(commit.order, ["b", "c", "d", "e", "a", "f"]);
}

#[test]
fn an_item_the_app_removes_mid_drag_stays_removed_when_the_drag_drops() {
    let mut rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"a", Point::new(10.0, 20.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        id,
        Point::new(10.0, 65.0),
        Ltr,
        stacked(&shown),
        alone,
    );
    assert_eq!(reorder.order(&rows), ["b", "a", "c", "d"]);
    rows.pop();
    let commit = reorder.end(&rows, id, DragEnd::Commit).commit.unwrap();
    assert_eq!(commit.order, ["b", "a", "c"]);
}

#[test]
fn an_order_the_app_changes_mid_move_stays_when_the_item_drops_where_it_was() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    list.press("a", KeyName::Space);
    list.rows = rows(&["b", "a", "c"]);
    assert_eq!(list.shown(), ["b", "a", "c"]);
    let out = list.reorder.drop_item(&list.rows);
    assert_eq!(out.commit, None);
}

#[test]
fn an_order_the_app_changes_mid_move_keeps_the_moved_item_where_the_user_put_it() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.press("a", KeyName::Space);
    list.reorder.move_to(&list.rows, 1);
    list.rows = rows(&["d", "c", "b", "a", "e"]);
    let commit = list.reorder.drop_item(&list.rows).commit.unwrap();
    assert_eq!(commit.order, ["d", "a", "c", "b", "e"]);
}

#[test]
fn a_group_the_app_reverses_mid_move_stays_where_the_user_put_it() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.group = vec!["a", "b"];
    list.press("a", KeyName::Space);
    list.reorder.move_to(&list.rows, 1);
    list.rows = rows(&["b", "a", "c", "d"]);
    let commit = list.reorder.drop_item(&list.rows).commit.unwrap();
    assert_eq!(commit.order, ["c", "b", "a", "d"]);
}

#[test]
fn a_picked_up_item_the_app_removes_ends_the_move() {
    let mut list = List::new(&["a", "b", "c"], Layout::Vertical);
    list.press("a", KeyName::Space);
    list.rows = rows(&["b", "c"]);
    assert_eq!(list.reorder.moving(&list.rows), None);
    assert_eq!(list.press("b", KeyName::Down), Outcome::default());
}

#[test]
fn an_item_the_app_removes_then_puts_back_starts_no_move() {
    let mut list = List::new(&["a", "b", "c", "d"], Layout::Vertical);
    list.press("d", KeyName::Space);
    list.press("d", KeyName::Home);
    let d = list.rows.pop().unwrap();
    list.reorder.rebase(&list.rows);
    list.rows.push(d);
    list.reorder.rebase(&list.rows);
    assert_eq!(list.reorder.moving(&list.rows), None);
    assert_eq!(list.shown(), ["a", "b", "c", "d"]);
    let out = list.press("d", KeyName::Enter);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Grab, "d", 1, (4, 4))));
}

#[test]
fn a_rebase_keeps_the_block_before_the_item_the_last_rebase_showed_after_it() {
    let mut list = List::new(&["a", "b", "c", "d", "e"], Layout::Vertical);
    list.press("e", KeyName::Space);
    list.reorder.move_to(&list.rows, 2);
    assert_eq!(list.shown(), ["a", "b", "e", "c", "d"]);
    let a = list.rows.remove(0);
    list.reorder.rebase(&list.rows);
    assert_eq!(list.shown(), ["b", "e", "c", "d"]);
    list.rows.push(a);
    list.reorder.rebase(&list.rows);
    assert_eq!(list.shown(), ["b", "e", "c", "d", "a"], "e stays before c");
    let commit = list.press("e", KeyName::Enter).commit.unwrap();
    assert_eq!(commit.order, ["b", "e", "c", "d", "a"]);
}

#[test]
fn a_drag_gathers_its_group_before_its_first_hit_test() {
    let mut rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder
        .press(&rows, &"c", Point::new(8.0, 88.0))
        .id
        .unwrap();
    let shown = reorder.order(&rows);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(8.0, 40.0),
        Ltr,
        stacked(&shown),
        |_| vec!["a", "c"],
    );
    assert_eq!(out.said, Some(said(Grab, "c", 2, (3, 4))));
    assert_eq!(reorder.order(&rows), ["b", "a", "c", "d"]);
    let commit = reorder.end(&rows, id, DragEnd::Commit).commit.unwrap();
    assert_eq!(commit.order, ["b", "a", "c", "d"]);
    apply(&mut rows, &commit);
}

#[test]
fn the_group_is_read_once_when_a_key_picks_the_item_up() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let reads = Cell::new(0);
    let group = |_: &&'static str| {
        reads.set(reads.get() + 1);
        vec!["a", "c"]
    };
    let key = |key| KeyPress {
        key,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    };
    reorder.on_key(&rows, &"a", &key(KeyName::Down), Ltr, ONE, group);
    assert_eq!(reads.get(), 0, "a key that picks nothing up reads no group");
    reorder.on_key(&rows, &"a", &key(KeyName::Space), Ltr, ONE, group);
    assert_eq!(reorder.moving(&rows).unwrap().keys, ["a", "c"]);
    reorder.on_key(&rows, &"a", &key(KeyName::Down), Ltr, ONE, group);
    reorder.on_key(&rows, &"a", &key(KeyName::Escape), Ltr, ONE, group);
    assert_eq!(reads.get(), 1);
}

#[test]
fn the_group_is_read_once_when_a_drag_crosses_the_threshold() {
    let rows = rows(&["a", "b", "c", "d"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let reads = Cell::new(0);
    let selection = Cell::new(vec!["a"]);
    let group = |_: &&'static str| {
        reads.set(reads.get() + 1);
        selection.take()
    };
    let id = reorder.press(&rows, &"a", Point::new(8.0, 8.0)).id.unwrap();
    let shown = reorder.order(&rows);
    reorder.drag_to(&rows, id, Point::new(8.0, 9.0), Ltr, stacked(&shown), group);
    assert_eq!(reads.get(), 0, "within the threshold");
    selection.set(vec!["a", "c"]);
    reorder.drag_to(
        &rows,
        id,
        Point::new(8.0, 12.0),
        Ltr,
        stacked(&shown),
        group,
    );
    assert_eq!(reorder.moving(&rows).unwrap().keys, ["a", "c"]);
    let shown = reorder.order(&rows);
    reorder.drag_to(
        &rows,
        id,
        Point::new(8.0, 98.0),
        Ltr,
        stacked(&shown),
        group,
    );
    assert_eq!(reads.get(), 1);
}

#[test]
fn an_item_with_no_rect_shifts_none_of_the_measured_ones() {
    let rows = rows(&["a", "b", "c", "d", "e"]);
    let mut reorder = Reorder::new(Layout::Vertical);
    let id = reorder.press(&rows, &"c", Point::new(0.0, 5.0)).id.unwrap();
    let only_d_and_e = |key: &&'static str| match *key {
        "d" => Some(Rect::new(0.0, 10.0, 20.0, 10.0)),
        "e" => Some(Rect::new(0.0, 20.0, 20.0, 10.0)),
        _ => None,
    };
    reorder.drag_to(&rows, id, Point::new(0.0, 16.0), Ltr, only_d_and_e, alone);
    assert_eq!(reorder.order(&rows), ["a", "b", "d", "c", "e"]);
    reorder.drag_to(&rows, id, Point::new(0.0, 2.0), Ltr, only_d_and_e, alone);
    assert_eq!(
        reorder.order(&rows),
        ["a", "b", "c", "d", "e"],
        "before d, it stays after a and b"
    );
    reorder.drag_to(&rows, id, Point::new(0.0, 90.0), Ltr, |_| None, alone);
    assert_eq!(reorder.order(&rows), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_row_step_past_either_end_stays_put_for_any_column_count() {
    let mut list = List::new(&SIX, Layout::Grid);
    for columns in [usize::MAX, 1 << (usize::BITS - 1), 6] {
        let columns = NonZeroUsize::new(columns).unwrap();
        list.key_with("c", KeyName::Space, Mods::NONE, Ltr, columns);
        for key in [KeyName::Up, KeyName::Down] {
            let out = list.key_with("c", key, Mods::NONE, Ltr, columns);
            assert!(out.handled && out.said.is_none());
            assert_eq!(list.shown(), SIX);
        }
        list.key_with("c", KeyName::Escape, Mods::NONE, Ltr, columns);
    }
}

struct Shared(RefCell<Vec<&'static str>>);

impl Collection for Shared {
    type Key = &'static str;
    fn len(&self) -> usize {
        self.0.borrow().len()
    }
    fn key(&self, index: usize) -> &'static str {
        self.0.borrow()[index]
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.key(index))
    }
}

fn stroke(key: KeyName<'static>) -> KeyPress<'static> {
    KeyPress {
        key,
        mods: Mods::NONE,
        repeat: false,
        now: 0.0,
    }
}

#[test]
fn a_group_that_reorders_the_rows_picks_the_item_up_where_they_put_it() {
    let rows = Shared(RefCell::new(vec!["a", "b", "c"]));
    let mut reorder = Reorder::new(Layout::Vertical);
    let swap = |_: &&'static str| {
        rows.0.borrow_mut().swap(0, 1);
        Vec::new()
    };
    let out = reorder.on_key(&rows, &"a", &stroke(KeyName::Space), Ltr, ONE, swap);
    assert_eq!(out.said, Some(said(Grab, "a", 1, (2, 3))));
    assert_eq!(reorder.moving(&rows).unwrap().keys, ["a"]);
    reorder.on_key(&rows, &"a", &stroke(KeyName::End), Ltr, ONE, alone);
    let out = reorder.on_key(&rows, &"a", &stroke(KeyName::Space), Ltr, ONE, alone);
    assert_eq!(out.commit.unwrap().order, ["b", "c", "a"]);
}

#[test]
fn a_group_that_removes_a_row_before_the_item_still_picks_the_item_up() {
    let rows = Shared(RefCell::new(vec!["b", "c", "a"]));
    let mut reorder = Reorder::new(Layout::Vertical);
    let without_b = |_: &&'static str| {
        rows.0.borrow_mut().retain(|k| *k != "b");
        Vec::new()
    };
    reorder.on_key(&rows, &"a", &stroke(KeyName::Space), Ltr, ONE, without_b);
    assert_eq!(reorder.moving(&rows).unwrap().keys, ["a"]);
    reorder.on_key(&rows, &"a", &stroke(KeyName::Home), Ltr, ONE, alone);
    let out = reorder.on_key(&rows, &"a", &stroke(KeyName::Space), Ltr, ONE, alone);
    assert_eq!(out.commit.unwrap().order, ["a", "c"]);
}

#[test]
fn a_group_that_removes_the_item_picks_nothing_up_and_ends_the_press() {
    let rows = Shared(RefCell::new(vec!["a", "b", "c"]));
    let mut reorder = Reorder::new(Layout::Vertical);
    let without_a = |_: &&'static str| {
        rows.0.borrow_mut().retain(|k| *k != "a");
        vec!["b"]
    };
    let out = reorder.on_key(&rows, &"a", &stroke(KeyName::Space), Ltr, ONE, without_a);
    assert_eq!(out, Outcome::default());
    assert_eq!(reorder.moving(&rows), None);
    rows.0.replace(vec!["a", "b", "c"]);
    let id = reorder.press(&rows, &"a", Point::new(8.0, 8.0)).id.unwrap();
    let shown = reorder.order(&rows);
    let out = reorder.drag_to(
        &rows,
        id,
        Point::new(8.0, 98.0),
        Ltr,
        stacked(&shown),
        without_a,
    );
    assert_eq!(out, Outcome::default());
    assert_eq!((reorder.moving(&rows), reorder.drag_id()), (None, None));
}
