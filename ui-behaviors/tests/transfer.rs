use std::borrow::Cow;

use ui_behaviors::drag::DragEnd;
use ui_behaviors::reorder::{MessageKind, Reason};
use ui_behaviors::transfer::{Change, Commit, Lists, Message, Outcome, Transfer};
use ui_behaviors::{Item, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};
use MessageKind::*;

type Key = &'static str;
type Shown = Vec<(Key, Vec<Key>)>;

#[derive(Clone, Debug)]
struct Card {
    name: Key,
    blocked: bool,
}

impl Item for Card {
    type Key = Key;
    fn key(&self) -> Key {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.blocked
    }
}

#[derive(Clone, Debug)]
struct Column {
    id: Key,
    cards: Vec<Card>,
}

#[derive(Clone, Debug)]
struct Board {
    columns: Vec<Column>,
    limit: Option<(Key, usize)>,
}

impl Lists for Board {
    type List = Key;
    type Items = Vec<Card>;
    fn len(&self) -> usize {
        self.columns.len()
    }
    fn list(&self, index: usize) -> Key {
        self.columns[index].id
    }
    fn items(&self, index: usize) -> &Vec<Card> {
        &self.columns[index].cards
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.columns[index].id)
    }
    fn accepts(&self, item: &Key, list: &Key) -> bool {
        let Some((full, most)) = self.limit.filter(|(full, _)| full == list) else {
            return true;
        };
        let column = self.columns.iter().find(|c| c.id == full).unwrap();
        column.cards.iter().filter(|c| c.name != *item).count() < most
    }
}

fn board(columns: &[(Key, &[Key])], blocked: &[Key]) -> Board {
    let columns = columns
        .iter()
        .map(|&(id, names)| Column {
            id,
            cards: names
                .iter()
                .map(|&name| Card {
                    name,
                    blocked: blocked.contains(&name),
                })
                .collect(),
        })
        .collect();
    Board {
        columns,
        limit: None,
    }
}

fn packing() -> Board {
    board(
        &[
            ("closet", &["Jacket", "Boots", "Scarf"]),
            ("bag", &["Passport", "Charger"]),
        ],
        &[],
    )
}

fn kanban() -> Board {
    let mut board = board(
        &[
            ("todo", &["Search", "Billing", "Login"]),
            ("doing", &["Docs"]),
            ("done", &["Icons"]),
        ],
        &["Billing"],
    );
    board.limit = Some(("doing", 2));
    board
}

fn lists_of(board: &Board) -> Shown {
    (board.columns.iter())
        .map(|c| (c.id, c.cards.iter().map(|card| card.name).collect()))
        .collect()
}

fn apply(board: &mut Board, change: &Change<Key, Key>) {
    let cards: Vec<Card> = (board.columns.iter())
        .flat_map(|c| c.cards.iter().cloned())
        .collect();
    board.columns = (change.lists.iter())
        .map(|(id, names)| Column {
            id,
            cards: names
                .iter()
                .map(|name| cards.iter().find(|c| c.name == *name).unwrap().clone())
                .collect(),
        })
        .collect();
}

fn said(kind: MessageKind, key: Key, list: Key, at: (usize, usize)) -> Message<Key, Key> {
    Message {
        kind,
        key,
        list,
        position: at.0,
        total: at.1,
    }
}

fn stroke(key: KeyName<'static>, mods: Mods) -> KeyPress<'static> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

struct Desk {
    board: Board,
    transfer: Transfer<Key, Key>,
}

impl Desk {
    fn new(board: Board) -> Self {
        Desk {
            board,
            transfer: Transfer::new(),
        }
    }

    fn key(&mut self, on: Key, key: KeyName<'static>) -> Outcome<Key, Key> {
        self.key_with(on, key, Mods::NONE, Ltr)
    }

    fn key_with(
        &mut self,
        on: Key,
        key: KeyName<'static>,
        mods: Mods,
        dir: LayoutDirection,
    ) -> Outcome<Key, Key> {
        let out = self
            .transfer
            .on_key(&self.board, &on, &stroke(key, mods), dir);
        if let Some(commit) = &out.commit {
            apply(&mut self.board, &commit.change);
        }
        out
    }

    fn shown(&self) -> Shown {
        self.transfer.shown(&self.board)
    }

    fn lists(&self) -> Shown {
        lists_of(&self.board)
    }

    fn column(&mut self, id: Key) -> &mut Vec<Card> {
        let column = self.board.columns.iter_mut().find(|c| c.id == id);
        &mut column.unwrap().cards
    }
}

const LANE: f64 = 120.0;
const ROW: f64 = 40.0;

fn lanes(shown: &Shown) -> impl Fn(&Key) -> Option<Rect> + '_ {
    move |list| {
        let at = shown.iter().position(|(id, _)| id == list)? as f64;
        Some(Rect::new(at * LANE, 0.0, 100.0, 300.0))
    }
}

fn cards(shown: &Shown) -> impl Fn(&Key) -> Option<Rect> + '_ {
    move |key| {
        let (lane, row) = (shown.iter().enumerate())
            .find_map(|(lane, (_, keys))| Some((lane, keys.iter().position(|k| k == key)?)))?;
        Some(Rect::new(lane as f64 * LANE, row as f64 * ROW, 100.0, ROW))
    }
}

fn drag(desk: &mut Desk, id: ui_behaviors::DragId, x: f64, y: f64) -> Outcome<Key, Key> {
    let shown = desk.shown();
    let at = Point::new(x, y);
    (desk.transfer).drag_to(&desk.board, id, at, lanes(&shown), cards(&shown))
}

fn press(desk: &mut Desk, on: Key, x: f64, y: f64) -> ui_behaviors::DragId {
    let pressed = desk.transfer.press(&desk.board, &on, Point::new(x, y));
    pressed.id.unwrap()
}

fn end(desk: &mut Desk, id: ui_behaviors::DragId, end: DragEnd) -> Outcome<Key, Key> {
    let out = desk.transfer.end(&desk.board, id, end);
    if let Some(commit) = &out.commit {
        apply(&mut desk.board, &commit.change);
    }
    out
}

#[test]
fn space_picks_an_item_up_right_moves_it_to_the_next_list_and_space_drops_it_in_one_commit() {
    let mut desk = Desk::new(packing());
    let out = desk.key("Scarf", KeyName::Space);
    assert!(out.handled);
    assert_eq!(out.said, Some(said(Grab, "Scarf", "closet", (3, 3))));
    let out = desk.key("Scarf", KeyName::Right);
    assert!(out.handled);
    assert_eq!(out.said, Some(said(Move, "Scarf", "bag", (3, 3))));
    assert_eq!(out.focus, Some("Scarf"));
    let moved = vec![
        ("closet", vec!["Jacket", "Boots"]),
        ("bag", vec!["Passport", "Charger", "Scarf"]),
    ];
    assert_eq!(desk.shown(), moved);
    assert_eq!(desk.lists(), lists_of(&packing()), "only the drop commits");
    let out = desk.key("Scarf", KeyName::Space);
    assert_eq!(out.said, None);
    assert_eq!(out.focus, Some("Scarf"));
    let expected = Commit {
        change: Change {
            lists: moved.clone(),
            key: "Scarf",
            from: "closet",
            to: "bag",
            index: 2,
            reason: Reason::Key,
        },
        landed: said(Drop, "Scarf", "bag", (3, 3)),
        refused: Some(said(Cancel, "Scarf", "closet", (3, 3))),
    };
    assert_eq!(out.commit, Some(expected));
    assert_eq!(desk.lists(), moved);
    assert_eq!(desk.transfer.moving(&desk.board), None);
}

#[test]
fn enter_picks_up_and_drops_too_and_a_drop_in_place_commits_nothing() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Enter);
    let out = desk.key("Boots", KeyName::Enter);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Drop, "Boots", "closet", (2, 3))));
    assert_eq!(out.focus, Some("Boots"));
    assert!(!desk.transfer.is_active());
}

#[test]
fn up_and_down_move_the_item_in_its_list_and_stay_put_at_either_end() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    let out = desk.key("Boots", KeyName::Up);
    assert_eq!(out.said, Some(said(Move, "Boots", "closet", (1, 3))));
    let out = desk.key("Boots", KeyName::Up);
    assert_eq!((out.handled, out.said), (true, None), "Up at the top");
    desk.key("Boots", KeyName::Down);
    let out = desk.key("Boots", KeyName::Down);
    assert_eq!(out.said, Some(said(Move, "Boots", "closet", (3, 3))));
    let out = desk.key("Boots", KeyName::Down);
    assert_eq!((out.handled, out.said), (true, None), "Down at the bottom");
    assert_eq!(desk.shown()[0].1, ["Jacket", "Scarf", "Boots"]);
}

#[test]
fn home_and_end_move_the_item_to_either_end_of_its_list() {
    let mut desk = Desk::new(packing());
    desk.key("Jacket", KeyName::Space);
    let out = desk.key("Jacket", KeyName::End);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (3, 3))));
    assert_eq!(desk.shown()[0].1, ["Boots", "Scarf", "Jacket"]);
    let out = desk.key("Jacket", KeyName::Home);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (1, 3))));
}

#[test]
fn left_and_right_keep_the_items_place_or_take_the_end_of_a_shorter_list() {
    let mut desk = Desk::new(packing());
    desk.key("Jacket", KeyName::Space);
    let out = desk.key("Jacket", KeyName::Right);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 3))));
    let mut desk = Desk::new(kanban());
    desk.key("Login", KeyName::Space);
    let out = desk.key("Login", KeyName::Right);
    assert_eq!(out.said, Some(said(Move, "Login", "doing", (2, 2))));
    assert_eq!(desk.shown()[1].1, ["Docs", "Login"]);
}

#[test]
fn right_from_the_last_list_and_left_from_the_first_stay_put() {
    let mut desk = Desk::new(packing());
    desk.key("Jacket", KeyName::Space);
    let out = desk.key("Jacket", KeyName::Left);
    assert_eq!((out.handled, out.said), (true, None));
    desk.key("Jacket", KeyName::Right);
    let out = desk.key("Jacket", KeyName::Right);
    assert_eq!((out.handled, out.said), (true, None));
    assert_eq!(desk.shown()[1].1, ["Jacket", "Passport", "Charger"]);
}

#[test]
fn right_to_left_swaps_left_and_right() {
    let mut desk = Desk::new(packing());
    desk.key_with("Jacket", KeyName::Space, Mods::NONE, Rtl);
    let out = desk.key_with("Jacket", KeyName::Left, Mods::NONE, Rtl);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 3))));
    let out = desk.key_with("Jacket", KeyName::Right, Mods::NONE, Rtl);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (1, 3))));
}

#[test]
fn left_and_right_with_alt_command_or_control_move_nothing_but_up_and_down_still_move() {
    let mut desk = Desk::new(packing());
    desk.key("Jacket", KeyName::Space);
    for mods in [
        Mods {
            alt: true,
            ..Mods::NONE
        },
        Mods {
            primary: true,
            ..Mods::NONE
        },
        Mods {
            secondary: true,
            ..Mods::NONE
        },
    ] {
        let out = desk.key_with("Jacket", KeyName::Right, mods, Ltr);
        assert_eq!((out.handled, out.said), (true, None), "{mods:?}");
    }
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let out = desk.key_with("Jacket", KeyName::Down, primary, Ltr);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (2, 3))));
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    let out = desk.key_with("Jacket", KeyName::Right, shift, Ltr);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (2, 3))));
}

#[test]
fn a_list_that_refuses_the_item_is_passed_over_by_left_and_right() {
    let mut desk = Desk::new(kanban());
    let commit = (desk.transfer)
        .move_item(&desk.board, &"Login", &"done", 0)
        .unwrap();
    apply(&mut desk.board, &commit.change);
    desk.key("Search", KeyName::Space);
    desk.key("Search", KeyName::Right);
    let out = desk.key("Search", KeyName::Space);
    assert_eq!(out.commit.unwrap().change.to, "doing");
    assert_eq!(desk.lists()[1].1, ["Search", "Docs"]);
    desk.key("Login", KeyName::Space);
    let out = desk.key("Login", KeyName::Left);
    assert_eq!(out.said, Some(said(Move, "Login", "todo", (1, 2))));
    desk.key("Login", KeyName::Space);
    assert_eq!(desk.lists()[0].1, ["Login", "Billing"]);
}

#[test]
fn a_list_that_refuses_with_none_past_it_leaves_the_item_where_it_is() {
    let mut board = packing();
    board.limit = Some(("bag", 2));
    let mut desk = Desk::new(board);
    desk.key("Jacket", KeyName::Space);
    let out = desk.key("Jacket", KeyName::Right);
    assert_eq!((out.handled, out.said), (true, None));
    assert_eq!(desk.shown(), lists_of(&packing()));
}

#[test]
fn a_disabled_item_cant_be_picked_up_and_others_move_past_it() {
    let mut desk = Desk::new(kanban());
    let out = desk.key("Billing", KeyName::Space);
    assert_eq!(out, Outcome::default());
    assert!(!desk.transfer.is_active());
    desk.key("Login", KeyName::Space);
    let out = desk.key("Login", KeyName::Up);
    assert_eq!(out.said, Some(said(Move, "Login", "todo", (2, 3))));
}

#[test]
fn escape_puts_the_item_back_and_changes_nothing() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    let out = desk.key("Boots", KeyName::Escape);
    assert!(out.handled);
    assert_eq!(out.said, Some(said(Cancel, "Boots", "closet", (2, 3))));
    assert_eq!((out.commit, out.focus), (None, Some("Boots")));
    assert_eq!(desk.shown(), lists_of(&packing()));
}

#[test]
fn tab_puts_the_item_back_and_lets_focus_move_on() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    let out = desk.key("Boots", KeyName::Tab);
    assert!(!out.handled);
    assert_eq!(out.said, Some(said(Cancel, "Boots", "closet", (2, 3))));
    assert_eq!(out.focus, None);
    assert!(!desk.transfer.is_active());
}

#[test]
fn focus_that_leaves_puts_a_keyboard_item_back_in_its_list_and_asks_for_no_focus() {
    let mut desk = Desk::new(packing());
    assert_eq!(desk.transfer.focus_left(&desk.board), Outcome::default());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    let out = desk.transfer.focus_left(&desk.board);
    assert_eq!(out.said, Some(said(Cancel, "Boots", "closet", (2, 3))));
    assert_eq!((out.commit, out.focus), (None, None));
    assert_eq!(desk.shown(), lists_of(&packing()));
    let next = desk.key("Scarf", KeyName::Space);
    assert_eq!(next.said, Some(said(Grab, "Scarf", "closet", (3, 3))));
}

#[test]
fn focus_that_leaves_lets_a_pointer_keep_its_drag() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Boots", 50.0, 60.0);
    drag(&mut desk, id, 150.0, 60.0);
    let dragged = desk.shown();
    assert_ne!(dragged, lists_of(&packing()), "the drag moved it");
    assert_eq!(desk.transfer.focus_left(&desk.board), Outcome::default());
    assert_eq!(desk.shown(), dragged);
}

#[test]
fn keys_are_left_to_the_list_until_an_item_is_picked_up_then_swallowed() {
    let mut desk = Desk::new(packing());
    assert_eq!(desk.key("Boots", KeyName::Right), Outcome::default());
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let out = desk.key_with("Boots", KeyName::Space, primary, Ltr);
    assert_eq!(out, Outcome::default());
    desk.key("Boots", KeyName::Space);
    for key in [KeyName::Text("a"), KeyName::PageDown] {
        let out = desk.key("Boots", key);
        assert_eq!((out.handled, out.said), (true, None), "{key:?}");
    }
}

#[test]
fn move_item_commits_at_once_like_the_move_to_done_button() {
    let desk = Desk::new(kanban());
    let commit = (desk.transfer).move_item(&desk.board, &"Login", &"done", 0);
    let expected = Commit {
        change: Change {
            lists: vec![
                ("todo", vec!["Search", "Billing"]),
                ("doing", vec!["Docs"]),
                ("done", vec!["Login", "Icons"]),
            ],
            key: "Login",
            from: "todo",
            to: "done",
            index: 0,
            reason: Reason::Code,
        },
        landed: said(Drop, "Login", "done", (1, 2)),
        refused: None,
    };
    assert_eq!(commit, Some(expected));
}

#[test]
fn move_item_refuses_a_list_that_doesnt_take_the_item_or_isnt_there_or_a_move_to_where_it_is() {
    let mut board = kanban();
    board.limit = Some(("doing", 1));
    let desk = Desk::new(board);
    let to = |key: Key, list: Key, index: usize| {
        (desk.transfer)
            .move_item(&desk.board, &key, &list, index)
            .map(|commit| commit.change.to)
    };
    assert_eq!(to("Search", "doing", 0), None);
    assert_eq!(to("Search", "attic", 0), None);
    assert_eq!(to("Search", "todo", 0), None);
    assert_eq!(
        to("Billing", "done", 0),
        Some("done"),
        "a disabled item too"
    );
    let commit = (desk.transfer).move_item(&desk.board, &"Search", &"todo", 6);
    let change = commit.unwrap().change;
    assert_eq!(
        (change.to, change.index),
        ("todo", 2),
        "where it lands, not 6"
    );
}

#[test]
fn grab_move_to_drop_and_cancel_stage_a_move_from_code() {
    let mut desk = Desk::new(packing());
    let out = desk.transfer.grab(&desk.board, &"Boots");
    assert_eq!(out.said, Some(said(Grab, "Boots", "closet", (2, 3))));
    let out = desk.transfer.move_to(&desk.board, &"bag", 0);
    assert_eq!(out.said, Some(said(Move, "Boots", "bag", (1, 3))));
    let out = desk.transfer.move_to(&desk.board, &"bag", 0);
    assert_eq!(out, Outcome::default(), "already there");
    let out = desk.transfer.move_to(&desk.board, &"attic", 0);
    assert_eq!(out, Outcome::default(), "no such list");
    let out = desk.transfer.drop_item(&desk.board);
    let change = out.commit.unwrap().change;
    assert_eq!(
        (change.to, change.index, change.reason),
        ("bag", 0, Reason::Key)
    );
    desk.transfer.grab(&desk.board, &"Jacket");
    desk.transfer.move_to(&desk.board, &"bag", 0);
    let out = desk.transfer.cancel(&desk.board);
    assert_eq!(out.said, Some(said(Cancel, "Jacket", "closet", (1, 3))));
}

#[test]
fn only_a_key_is_handled_and_a_move_from_code_leaves_handled_false() {
    let mut desk = Desk::new(packing());
    let staged = |out: Outcome<Key, Key>| (out.handled, out.said.map(|m| m.kind));
    let out = desk.transfer.grab(&desk.board, &"Boots");
    assert_eq!(staged(out), (false, Some(Grab)));
    let out = desk.transfer.move_to(&desk.board, &"bag", 0);
    assert_eq!(staged(out), (false, Some(Move)));
    let out = desk.transfer.cancel(&desk.board);
    assert_eq!(staged(out), (false, Some(Cancel)));
    desk.transfer.grab(&desk.board, &"Boots");
    desk.transfer.move_to(&desk.board, &"bag", 0);
    let out = desk.transfer.drop_item(&desk.board);
    assert_eq!((out.handled, out.commit.is_some()), (false, true));
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let out = drag(&mut desk, id, 170.0, 10.0);
    assert_eq!(staged(out), (false, Some(Move)));
    let out = end(&mut desk, id, DragEnd::Commit);
    assert_eq!((out.handled, out.commit.is_some()), (false, true));
    let out = desk.key("Boots", KeyName::Space);
    assert_eq!(staged(out), (true, Some(Grab)));
}

#[test]
fn a_drag_moves_the_item_to_the_list_under_the_pointer_after_the_middles_it_is_below() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Boots", 50.0, 60.0);
    let out = drag(&mut desk, id, 50.0, 61.0);
    assert_eq!(out, Outcome::default(), "within the threshold");
    assert_eq!(desk.transfer.moving(&desk.board), None);
    let out = drag(&mut desk, id, 170.0, 270.0);
    assert_eq!(out.said, Some(said(Move, "Boots", "bag", (3, 3))));
    assert_eq!(out.focus, None, "a pointer moves no focus");
    let moving = desk.transfer.moving(&desk.board).unwrap();
    assert_eq!(
        (moving.key, moving.from, moving.pointer),
        ("Boots", "closet", true)
    );
    let out = end(&mut desk, id, DragEnd::Commit);
    let commit = out.commit.unwrap();
    assert_eq!(commit.change.reason, Reason::Drag);
    assert_eq!(commit.landed, said(Drop, "Boots", "bag", (3, 3)));
    assert_eq!(
        commit.refused,
        Some(said(Cancel, "Boots", "closet", (2, 3)))
    );
    assert_eq!(desk.lists()[1].1, ["Passport", "Charger", "Boots"]);
    assert!(!desk.transfer.is_active());
}

#[test]
fn a_drag_over_the_gap_goes_to_the_nearest_list_and_the_first_of_two_as_near() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let out = drag(&mut desk, id, 115.0, 20.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 3))));
    let out = drag(&mut desk, id, 110.0, 20.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (1, 3))));
    let out = drag(&mut desk, id, 115.0, 20.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 3))));
    let out = drag(&mut desk, id, 105.0, 100.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (3, 3))));
}

#[test]
fn a_drag_into_an_empty_list_puts_the_item_in_it() {
    let mut desk = Desk::new(board(&[("closet", &["Jacket"]), ("bag", &[])], &[]));
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let out = drag(&mut desk, id, 170.0, 150.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 1))));
    end(&mut desk, id, DragEnd::Commit);
    assert_eq!(desk.lists(), [("closet", vec![]), ("bag", vec!["Jacket"])]);
}

#[test]
fn a_drag_over_a_list_that_refuses_leaves_the_item_where_the_last_move_showed_it() {
    let mut board = packing();
    board.limit = Some(("bag", 2));
    let mut desk = Desk::new(board);
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let out = drag(&mut desk, id, 50.0, 100.0);
    assert_eq!(out.said, Some(said(Move, "Jacket", "closet", (2, 3))));
    let out = drag(&mut desk, id, 170.0, 270.0);
    assert_eq!(out, Outcome::default());
    let out = end(&mut desk, id, DragEnd::Commit);
    let change = out.commit.unwrap().change;
    assert_eq!((change.to, change.index), ("closet", 1));
    assert_eq!(desk.lists()[0].1, ["Boots", "Jacket", "Scarf"]);
}

#[test]
fn a_press_that_doesnt_travel_the_threshold_is_a_click_and_changes_nothing() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    drag(&mut desk, id, 52.0, 20.0);
    assert_eq!(end(&mut desk, id, DragEnd::Commit), Outcome::default());
    assert!(!desk.transfer.is_active());
    assert_eq!(desk.lists(), lists_of(&packing()));
}

#[test]
fn a_cancelled_drag_puts_the_item_back() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    drag(&mut desk, id, 170.0, 20.0);
    let out = end(&mut desk, id, DragEnd::Cancel);
    assert_eq!(out.said, Some(said(Cancel, "Jacket", "closet", (1, 3))));
    assert_eq!((out.commit, out.focus), (None, None));
    assert_eq!(desk.lists(), lists_of(&packing()));
}

#[test]
fn keys_are_swallowed_while_a_pointer_drags() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    drag(&mut desk, id, 170.0, 20.0);
    for key in [KeyName::Right, KeyName::Space, KeyName::Escape] {
        let out = desk.key("Jacket", key);
        assert_eq!((out.handled, out.said, out.commit), (true, None, None));
    }
    assert!(desk.transfer.moving(&desk.board).unwrap().pointer);
}

#[test]
fn a_press_while_the_keyboard_holds_an_item_starts_nothing() {
    let mut desk = Desk::new(packing());
    desk.key("Jacket", KeyName::Space);
    let pressed = desk
        .transfer
        .press(&desk.board, &"Boots", Point::new(50.0, 60.0));
    assert_eq!(pressed.id, None);
}

#[test]
fn a_new_press_ends_the_drag_that_missed_its_release_without_committing_it() {
    let mut desk = Desk::new(packing());
    let old = press(&mut desk, "Jacket", 50.0, 20.0);
    drag(&mut desk, old, 170.0, 20.0);
    let pressed = desk
        .transfer
        .press(&desk.board, &"Boots", Point::new(50.0, 60.0));
    assert!(pressed.id.is_some());
    let expected = said(Cancel, "Jacket", "closet", (1, 3));
    assert_eq!(pressed.outcome.said, Some(expected));
    assert_eq!(desk.transfer.moving(&desk.board), None);
    assert_eq!(end(&mut desk, old, DragEnd::Commit), Outcome::default());
}

#[test]
fn a_drag_of_a_disabled_item_ends_its_press() {
    let mut desk = Desk::new(kanban());
    let id = press(&mut desk, "Billing", 50.0, 60.0);
    assert_eq!(drag(&mut desk, id, 170.0, 60.0), Outcome::default());
    assert!(!desk.transfer.is_active());
}

#[test]
fn lists_the_app_changes_before_the_user_moves_the_item_are_the_draft() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    let hat = Card {
        name: "Hat",
        blocked: false,
    };
    desk.column("closet").insert(0, hat);
    assert_eq!(desk.shown(), desk.lists());
    let boots = desk.column("closet").remove(2);
    desk.column("bag").push(boots);
    let moving = desk.transfer.moving(&desk.board).unwrap();
    assert_eq!((moving.from, moving.lists), ("bag", desk.lists()));
    let out = desk.key("Boots", KeyName::Escape);
    assert_eq!(out.said, Some(said(Cancel, "Boots", "bag", (3, 3))));
}

#[test]
fn lists_the_app_changes_after_the_user_moved_the_item_keep_it_in_its_list_after_as_many() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    assert_eq!(desk.shown()[1].1, ["Passport", "Boots", "Charger"]);
    let map = Card {
        name: "Map",
        blocked: false,
    };
    desk.column("bag").insert(0, map);
    assert_eq!(desk.shown()[1].1, ["Map", "Boots", "Passport", "Charger"]);
    desk.column("bag").remove(1);
    assert_eq!(desk.shown()[1].1, ["Boots", "Map", "Charger"]);
    let out = desk.key("Boots", KeyName::Space);
    assert_eq!(out.commit.unwrap().change.from, "closet");
}

#[test]
fn a_picked_up_item_the_app_removes_ends_the_move() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    desk.column("closet").remove(1);
    assert_eq!(desk.transfer.moving(&desk.board), None);
    assert_eq!(desk.key("Boots", KeyName::Right), Outcome::default());
}

#[test]
fn a_list_that_stops_taking_the_moved_item_ends_the_move() {
    let mut board = packing();
    board.limit = Some(("bag", 3));
    let mut desk = Desk::new(board);
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    let map = Card {
        name: "Map",
        blocked: false,
    };
    desk.column("bag").push(map);
    assert_eq!(desk.transfer.moving(&desk.board), None);
    assert_eq!(desk.key("Boots", KeyName::Space).commit, None);
}

#[test]
fn a_list_that_stops_taking_the_moved_item_with_its_items_unchanged_ends_the_move() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    desk.board.limit = Some(("bag", 2));
    assert_eq!(desk.transfer.moving(&desk.board), None);
    assert_eq!(desk.shown(), desk.lists());
    let out = desk.key("Boots", KeyName::Enter);
    assert_eq!(
        out.commit, None,
        "nothing drops into a list that refuses the item"
    );
    assert_eq!(desk.lists(), lists_of(&packing()));

    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Boots", 50.0, 60.0);
    drag(&mut desk, id, 170.0, 20.0);
    desk.board.limit = Some(("bag", 2));
    assert_eq!(end(&mut desk, id, DragEnd::Commit), Outcome::default());
    assert!(!desk.transfer.is_active());
    assert_eq!(desk.lists(), lists_of(&packing()));
}

#[test]
fn a_move_that_a_rebase_ended_stays_ended_when_the_app_undoes_its_change() {
    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    desk.board.limit = Some(("bag", 2));
    desk.transfer.rebase(&desk.board);
    desk.board.limit = None;
    assert_eq!(desk.transfer.moving(&desk.board), None);

    let mut desk = Desk::new(packing());
    desk.key("Boots", KeyName::Space);
    desk.key("Boots", KeyName::Right);
    let boots = desk.column("closet").remove(1);
    desk.transfer.rebase(&desk.board);
    desk.column("closet").insert(1, boots);
    assert_eq!(desk.transfer.moving(&desk.board), None);
    assert_eq!(desk.key("Boots", KeyName::Enter).commit, None);
}

#[test]
fn a_list_the_app_removes_under_a_dragged_item_ends_the_drag() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Boots", 50.0, 60.0);
    drag(&mut desk, id, 170.0, 20.0);
    desk.board.columns.retain(|c| c.id != "bag");
    assert_eq!(end(&mut desk, id, DragEnd::Commit), Outcome::default());
    assert!(!desk.transfer.is_active());
}

#[test]
fn an_item_with_no_rect_shifts_none_of_the_measured_ones() {
    let mut desk = Desk::new(board(
        &[
            ("closet", &["Jacket"]),
            ("bag", &["Passport", "Map", "Charger"]),
        ],
        &[],
    ));
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let laid = |key: &Key| match *key {
        "Passport" => Some(Rect::new(LANE, 0.0, 100.0, ROW)),
        "Charger" => Some(Rect::new(LANE, ROW, 100.0, ROW)),
        _ => None,
    };
    let shown = desk.shown();
    let at = Point::new(170.0, 10.0);
    let out = (desk.transfer).drag_to(&desk.board, id, at, lanes(&shown), laid);
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 4))));
    let at = Point::new(170.0, 30.0);
    let out = (desk.transfer).drag_to(&desk.board, id, at, lanes(&shown), laid);
    let between = said(Move, "Jacket", "bag", (2, 4));
    assert_eq!(
        out.said,
        Some(between),
        "it keeps its place before Map, which has no rect"
    );
}

#[test]
fn a_list_with_no_rect_takes_no_part() {
    let mut desk = Desk::new(packing());
    let id = press(&mut desk, "Jacket", 50.0, 20.0);
    let shown = desk.shown();
    let lane = lanes(&shown);
    let only_bag = |list: &Key| (*list == "bag").then(|| lane(list)).flatten();
    let at = Point::new(50.0, 10.0);
    let out = (desk.transfer).drag_to(&desk.board, id, at, only_bag, cards(&shown));
    assert_eq!(out.said, Some(said(Move, "Jacket", "bag", (1, 3))));
}
