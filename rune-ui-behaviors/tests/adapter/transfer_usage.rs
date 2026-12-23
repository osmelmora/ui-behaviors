use crate::common;

use std::borrow::Cow;
use std::cell::Cell;

use common::drive::{
    FRAME, center, focus, focused, listening, node, plain, read_out, space, states,
};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::{Transfer, TransferState, lens};
use ui_behaviors::reorder::{MessageKind, Reason};
use ui_behaviors::transfer::{Change, Lists};
use ui_behaviors::{Item, LayoutDirection};

const LANE: f32 = 120.0;
const PAD: f32 = 10.0;
const ITEM_HEIGHT: f32 = 40.0;

type Name = &'static str;

struct Card {
    name: Name,
    blocked: bool,
}

impl Item for Card {
    type Key = Name;
    fn key(&self) -> Name {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.blocked
    }
}

struct Column {
    id: Name,
    name: &'static str,
    cards: Vec<Card>,
}

struct Board {
    columns: Vec<Column>,
    locked: Option<Name>,
}

impl Lists for Board {
    type List = Name;
    type Items = Vec<Card>;
    fn len(&self) -> usize {
        self.columns.len()
    }
    fn list(&self, index: usize) -> Name {
        self.columns[index].id
    }
    fn items(&self, index: usize) -> &Vec<Card> {
        &self.columns[index].cards
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.columns[index].name)
    }
    fn accepts(&self, item: &Name, list: &Name) -> bool {
        let doing = self.columns.iter().find(|c| c.id == "doing").unwrap();
        let room = doing.cards.iter().filter(|c| c.name != *item).count() < 2;
        self.locked != Some(*list) && (*list != "doing" || room)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Takes,
    Refuses,
    OwnWords,
}

struct App {
    board: Board,
    transfer: TransferState<Name, Name>,
    setup: Setup,
    heard: Vec<Change<Name, Name>>,
    aside: Vec<Card>,
    selected: Vec<Name>,
}

fn board() -> Transfer<App, Board> {
    Transfer::new("board", lens!(App => board, transfer))
        .item(|_, item, handle| {
            let look = row()
                .size(LANE - 2.0 * PAD, ITEM_HEIGHT)
                .child(handle)
                .child(text(item.label.to_string()));
            match (item.preview, item.moving) {
                (true, _) => look.child(el().key(format!("copy of {}", item.count))),
                (false, true) => look.description(format!("moving {}", item.count)),
                (false, false) => look,
            }
        })
        .group(|s: &App, key| match s.selected.contains(key) {
            true => s.selected.clone(),
            false => Vec::new(),
        })
        .list(|_, _, list| col().padding(PAD).child(list.size(LANE - 2.0 * PAD, 300.0)))
        .on_transfer(|s: &mut App, change, _: &mut Tx| {
            s.heard.push(change.clone());
            if s.setup == Setup::Refuses {
                return false;
            }
            let mut cards: Vec<Card> = (s.board.columns.iter_mut())
                .flat_map(|c| std::mem::take(&mut c.cards))
                .collect();
            for (column, (_, keys)) in s.board.columns.iter_mut().zip(&change.lists) {
                for key in keys {
                    let at = cards.iter().position(|c| c.name == *key).unwrap();
                    column.cards.push(cards.remove(at));
                }
            }
            true
        })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let board = match s.setup {
        Setup::OwnWords => board().message(|_, message, label, list| match message.kind {
            MessageKind::Drop => format!("{label} is in {list} now."),
            _ => format!("{label} {:?}", message.kind),
        }),
        Setup::Takes | Setup::Refuses => board(),
    };
    col()
        .size(400.0, 400.0)
        .child(board.view(s, cx, LayoutDirection::LeftToRight))
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn cards(names: &[Name]) -> Vec<Card> {
    (names.iter())
        .map(|&name| Card {
            name,
            blocked: name == "Billing",
        })
        .collect()
}

fn run(setup: Setup) -> Runtime<App> {
    run_with(setup, view)
}

fn run_with(setup: Setup, view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let columns = vec![
        Column {
            id: "todo",
            name: "To do",
            cards: cards(&["Search", "Billing", "Login"]),
        },
        Column {
            id: "doing",
            name: "Doing",
            cards: cards(&["Docs"]),
        },
        Column {
            id: "done",
            name: "Done",
            cards: cards(&["Icons"]),
        },
    ];
    let app = App {
        board: Board {
            columns,
            locked: None,
        },
        transfer: TransferState::default(),
        setup,
        heard: Vec::new(),
        aside: Vec::new(),
        selected: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 400.0), Env::default());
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

fn read(rt: &Runtime<App>) -> Vec<(String, Vec<String>)> {
    fn walk(v: &Value, out: &mut Vec<(String, Vec<String>)>) {
        if v["role"] == "list" {
            let items = (v["children"].as_array().into_iter().flatten())
                .filter(|c| c["role"] == "list-item")
                .map(|c| c["name"].as_str().unwrap_or_default().to_owned())
                .collect();
            out.push((v["name"].as_str().unwrap_or_default().to_owned(), items));
            return;
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn held(rt: &Runtime<App>) -> Vec<Vec<Name>> {
    (rt.state.board.columns.iter())
        .map(|c| c.cards.iter().map(|card| card.name).collect())
        .collect()
}

fn lists(read: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    (read.iter())
        .map(|(name, items)| {
            (
                name.to_string(),
                items.iter().map(|i| i.to_string()).collect(),
            )
        })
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
fn right_moves_a_card_to_the_next_list_and_the_drop_hands_the_app_one_change() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    assert_eq!(said(&rt), "Picked up Search, To do, position 1 of 3.");
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Search, Doing, position 1 of 2.");
    assert_eq!(focused(&rt), "board/handle/Search(ring)");
    let expected = lists(&[
        ("To do", &["Billing", "Login"]),
        ("Doing", &["Search", "Docs"]),
        ("Done", &["Icons"]),
    ]);
    assert_eq!(read(&rt), expected, "the lists show the draft");
    assert!(rt.state.heard.is_empty(), "nothing commits before the drop");
    space(&mut rt);
    let change = Change {
        lists: vec![
            ("todo", vec!["Billing", "Login"]),
            ("doing", vec!["Search", "Docs"]),
            ("done", vec!["Icons"]),
        ],
        key: "Search",
        from: "todo",
        moved: vec![("Search", "todo")],
        to: "doing",
        index: 0,
        reason: Reason::Key,
    };
    assert_eq!(rt.state.heard, [change]);
    assert_eq!(
        held(&rt),
        [
            vec!["Billing", "Login"],
            vec!["Search", "Docs"],
            vec!["Icons"]
        ]
    );
    assert_eq!(said(&rt), "Dropped Search in Doing, position 1 of 2.");
    assert_eq!(focused(&rt), "board/handle/Search(ring)");
}

#[test]
fn a_drop_the_app_refuses_keeps_its_lists_and_says_the_card_moved_back() {
    let mut rt = run(Setup::Refuses);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    space(&mut rt);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(held(&rt)[0], ["Search", "Billing", "Login"]);
    assert_eq!(read(&rt)[0].1, ["Search", "Billing", "Login"]);
    assert_eq!(said(&rt), "Moved Search back to To do, position 1 of 3.");
}

#[test]
fn a_full_list_is_passed_over_and_a_blocked_card_stays() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    space(&mut rt);
    focus(&mut rt, "board/handle/Login");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Login, Done, position 2 of 2.");
    plain(&mut rt, Key::Escape);
    focus(&mut rt, "board/handle/Billing");
    let before = said(&rt);
    space(&mut rt);
    assert_eq!(said(&rt), before, "Billing can't be picked up");
    let handle = node(&rt, "board/handle/Billing");
    assert!(states(&handle).contains(&"disabled"));
    assert!(!actions(&handle).contains(&"click"));
}

#[test]
fn the_apps_words_replace_vercels() {
    let mut rt = run(Setup::OwnWords);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    assert_eq!(said(&rt), "Search Grab");
    plain(&mut rt, Key::Right);
    space(&mut rt);
    assert_eq!(said(&rt), "Search is in Doing now.");
}

#[test]
fn a_drag_moves_a_card_to_the_list_under_the_pointer_below_the_middles_it_passed() {
    let mut rt = run(Setup::Takes);
    let (x, y) = press(&mut rt, "board/handle/Login");
    let (dx, dy) = center(&rt, "board/row/Docs");
    move_to(&mut rt, dx, dy + 1.0);
    assert_eq!(said(&rt), "Login, Doing, position 2 of 2.");
    assert_eq!(read(&rt)[1].1, ["Docs", "Login"]);
    assert_eq!(
        focused(&rt),
        "board/handle/Login",
        "focus follows, without the ring"
    );
    let copy = common::drive::rect(&rt, "board/preview");
    assert_eq!(
        (copy[0], copy[1]),
        (PAD + dx - x, PAD + 2.0 * ITEM_HEIGHT + dy + 1.0 - y)
    );
    assert!(common::drive::find(&rt.accessibility_json(), "board/preview").is_none());
    release(&mut rt, dx, dy + 1.0);
    assert_eq!(rt.state.heard[0].reason, Reason::Drag);
    assert_eq!(held(&rt)[1], ["Docs", "Login"]);
    assert_eq!(said(&rt), "Dropped Login in Doing, position 2 of 2.");
    assert!(!common::drive::mounted(&rt, "board/preview"));
}

#[test]
fn a_drag_over_the_gap_goes_to_the_nearest_list() {
    let mut rt = run(Setup::Takes);
    let (_, y) = press(&mut rt, "board/handle/Search");
    move_to(&mut rt, LANE + PAD / 2.0, y);
    assert_eq!(said(&rt), "Search, Doing, position 1 of 2.");
    move_to(&mut rt, LANE - PAD / 2.0 - 1.0, y);
    assert_eq!(said(&rt), "Search, To do, position 1 of 3.");
}

#[test]
fn a_drag_over_a_full_list_leaves_the_card_where_the_last_move_showed_it() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    space(&mut rt);
    let (_, y) = press(&mut rt, "board/handle/Login");
    move_to(&mut rt, 2.0 * LANE + LANE / 2.0, y);
    assert_eq!(said(&rt), "Login, Done, position 2 of 2.");
    move_to(&mut rt, LANE + LANE / 2.0, y);
    assert_eq!(said(&rt), "Login, Done, position 2 of 2.", "Doing is full");
    release(&mut rt, LANE + LANE / 2.0, y);
    assert_eq!(held(&rt)[2], ["Icons", "Login"]);
}

#[test]
fn an_assistive_click_on_a_handle_focuses_it_and_does_what_space_does() {
    let mut rt = run(Setup::Takes);
    let took = rt.accessibility_action("board/handle/Login", Action::Click, None);
    assert!(took);
    tick(&mut rt);
    assert_eq!(said(&rt), "Picked up Login, To do, position 3 of 3.");
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Login, Doing, position 2 of 2.");
}

/// Login is up and moved to Doing, with focus on its handle there.
fn holding_login_in_doing() -> Runtime<App> {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Login");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Login, Doing, position 2 of 2.");
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
    rt
}

#[test]
fn focus_on_another_control_puts_a_keyboard_card_back_in_its_list_and_stays_there() {
    let mut rt = holding_login_in_doing();
    focus(&mut rt, "after");
    tick(&mut rt);
    assert_eq!(said(&rt), "Moved Login back to To do, position 3 of 3.");
    assert_eq!(
        read(&rt),
        lists(&[
            ("To do", &["Search", "Billing", "Login"]),
            ("Doing", &["Docs"]),
            ("Done", &["Icons"]),
        ])
    );
    assert_eq!(focused(&rt), "after(ring)");
    assert!(rt.state.heard.is_empty(), "nothing dropped");
}

#[test]
fn another_cards_handle_puts_the_first_card_back_and_picks_up_its_own() {
    for by_click in [false, true] {
        let mut rt = holding_login_in_doing();
        let mut link = listening(&mut rt);
        read_out(&mut rt, &mut link);
        if by_click {
            assert!(rt.accessibility_action("board/handle/Docs", Action::Click, None));
            tick(&mut rt);
        } else {
            focus(&mut rt, "board/handle/Docs");
            space(&mut rt);
        }
        assert!(rt.state.heard.is_empty(), "nothing dropped");
        assert_eq!(
            read_out(&mut rt, &mut link),
            [
                "Moved Login back to To do, position 3 of 3.",
                "Picked up Docs, Doing, position 1 of 1."
            ]
        );
        assert_eq!(focused(&rt), "board/handle/Docs(ring)");
        assert_eq!(held(&rt)[0], ["Search", "Billing", "Login"]);
    }
}

#[test]
fn a_press_on_another_cards_handle_puts_the_first_card_back_and_drags_nothing() {
    let mut rt = holding_login_in_doing();
    press(&mut rt, "board/handle/Docs");
    let (x, y) = center(&rt, "board/row/Icons");
    move_to(&mut rt, x, y);
    assert_eq!(said(&rt), "Moved Login back to To do, position 3 of 3.");
    assert_eq!(
        read(&rt),
        lists(&[
            ("To do", &["Search", "Billing", "Login"]),
            ("Doing", &["Docs"]),
            ("Done", &["Icons"]),
        ])
    );
    release(&mut rt, x, y);
    assert!(
        rt.state.heard.is_empty(),
        "the lists moved under that press"
    );
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_drop_the_card_under_the_pointer() {
    let mut rt = run(Setup::Takes);
    let (x, y) = center(&rt, "board/handle/Search");
    let (dx, dy) = center(&rt, "board/row/Docs");
    let mut link = common::drive::listening(&mut rt);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(dx, dy);
    rt.pointer_up(dx, dy);
    tick(&mut rt);
    assert_eq!(held(&rt)[1], ["Search", "Docs"]);
    // Rune reads every announcement in turn: the move's words, then the drop's. Rune `272a23c`
    // read only the last in a frame.
    let heard = [
        "Search, Doing, position 1 of 2.",
        "Dropped Search in Doing, position 1 of 2.",
    ];
    assert_eq!(common::drive::read_out(&mut rt, &mut link), heard);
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
fn a_second_move_in_the_frame_hit_tests_the_cards_where_the_first_move_put_them() {
    for one_frame in [false, true] {
        let mut rt = run(Setup::Takes);
        let (x, y) = center(&rt, "board/handle/Search");
        let (_, billing) = center(&rt, "board/row/Billing");
        let first_card = common::drive::rect(&rt, "board/row/Search");
        let below_first_card = first_card[1] + first_card[3] + 5.0;
        let path = [(x, y), (x, billing + 5.0), (x, below_first_card)];
        drag_along(&mut rt, one_frame, &path);
        assert_eq!(
            held(&rt)[0],
            ["Billing", "Search", "Login"],
            "one frame: {one_frame}"
        );
    }
}

fn in_a_popover(s: &App, cx: &mut Cx<App>) -> El {
    let board =
        board().list(|_, _, list| col().padding(PAD).child(list.size(LANE - 2.0 * PAD, 150.0)));
    let page = col()
        .min_h(680.0)
        .child(el().size(380.0, 300.0).min_h(300.0))
        .child(el().key("trigger").size(40.0, 20.0).min_h(20.0));
    let scroll = (col().size(400.0, 400.0))
        .scroll(rune::ScrollSpec::default())
        .child(page);
    let popover = (col().size(3.0 * LANE, 170.0))
        .anchored("trigger", rune::Side::Top, rune::Align::Start, 0.0)
        .raise()
        .child(board.view(s, cx, LayoutDirection::LeftToRight));
    col().size(400.0, 400.0).child(scroll).child(popover)
}

#[test]
fn a_one_frame_drag_in_a_popover_a_scroll_flipped_lands_under_the_pointer() {
    for one_frame in [false, true] {
        let mut rt = run_with(Setup::Takes, in_a_popover);
        let top = |rt: &Runtime<App>, key| common::drive::rect(rt, key)[1];
        assert!(top(&rt, "board/row/Docs") < top(&rt, "trigger"));
        rt.pointer_move(390.0, 50.0);
        tick(&mut rt);
        for _ in 0..5 {
            rt.wheel(390.0, 50.0, -50.0);
            tick(&mut rt);
        }
        let flipped = top(&rt, "board/row/Docs") > top(&rt, "trigger");
        assert!(flipped, "the scroll flipped the popover below its trigger");
        let (x, y) = center(&rt, "board/handle/Login");
        let (dx, dy) = center(&rt, "board/row/Docs");
        drag_along(&mut rt, one_frame, &[(x, y), (dx, dy - 8.0)]);
        assert_eq!(held(&rt)[1], ["Login", "Docs"], "one frame: {one_frame}");
    }
}

#[test]
fn a_card_the_app_removes_before_a_redraw_gives_its_rect_to_no_other_card() {
    let mut rt = run(Setup::Takes);
    let (x, _) = press(&mut rt, "board/handle/Search");
    let (_, billing) = center(&rt, "board/row/Billing");
    let (_, login) = center(&rt, "board/row/Login");
    rt.update(|s, _| {
        let todo = &mut s.board.columns[0].cards;
        todo.retain(|card| card.name != "Billing");
    });
    assert_eq!(center(&rt, "board/row/Login").1, login, "no build ran");
    let short_of_login = (billing + login) / 2.0;
    rt.pointer_move(x, short_of_login);
    rt.pointer_up(x, short_of_login);
    tick(&mut rt);
    assert!(
        rt.state.heard.is_empty(),
        "the pointer passed no drawn card's middle"
    );
}

fn scrolling(s: &App, cx: &mut Cx<App>) -> El {
    let board = board()
        .item(|_, item, handle| {
            row()
                .size(100.0, ITEM_HEIGHT)
                .min_h(ITEM_HEIGHT)
                .child(handle)
                .child(text(item.label.to_string()))
        })
        .list(|_, lane, list| {
            let list = list.size(100.0, 110.0);
            match *lane.key {
                "done" => list.scroll(rune::ScrollSpec::default()),
                _ => list,
            }
        });
    row()
        .key("page")
        .size(400.0, 400.0)
        .scroll_x()
        .child(el().size(200.0, 400.0))
        .child(board.view(s, cx, LayoutDirection::LeftToRight))
        .child(el().size(400.0, 400.0))
}

fn more_done(rt: &mut Runtime<App>) {
    rt.update(|s, _| {
        let more = cards(&["Tests", "Logs", "Theme", "Fonts", "Colors"]);
        s.board.columns[2].cards.extend(more);
    });
    tick(rt);
}

/// The scrolling board, with the page scrolled 150 points and Done holding six cards scrolled to
/// its end, and a point over Done's viewport below the middle of its last card.
fn scrolled_to_the_ends() -> (Runtime<App>, f32, f32) {
    let mut rt = run_with(Setup::Takes, scrolling);
    more_done(&mut rt);
    rt.update(|_, tx| tx.scroll_to_instant("page", 150.0, 0.0));
    tick(&mut rt);
    let todo = common::drive::rect(&rt, "board/list/todo");
    let done = common::drive::rect(&rt, "board/list/done");
    assert_eq!(
        (todo[0], done[0]),
        (50.0, 250.0),
        "the page scrolled 150 points"
    );
    let (x, y) = (done[0] + 50.0, done[1] + 100.0);
    rt.pointer_move(x, y);
    rt.wheel(x, y, -180.0);
    for _ in 0..60 {
        rt.frame(FRAME);
    }
    let last = common::drive::rect(&rt, "board/row/Colors");
    assert_eq!(
        last[1],
        done[1] + 70.0,
        "Done scrolled to its end, 130 points"
    );
    assert_eq!(common::drive::rect(&rt, "board/list/todo")[0], 50.0);
    (rt, x, y)
}

#[test]
fn a_drop_over_a_scrolled_list_lands_in_it_wherever_the_page_and_the_list_are_scrolled() {
    let (mut rt, x, y) = scrolled_to_the_ends();
    let (sx, sy) = center(&rt, "board/handle/Search");
    rt.pointer_move(sx, sy);
    rt.pointer_down(sx, sy);
    tick(&mut rt);
    move_to(&mut rt, x, y);
    release(&mut rt, x, y);
    let change = rt.state.heard.first().map(|c| (c.to, c.index));
    assert_eq!(
        change,
        Some(("done", 6)),
        "the drop lands at the end of Done"
    );
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_over_a_scrolled_list_land_in_it() {
    let (mut rt, x, y) = scrolled_to_the_ends();
    let (sx, sy) = center(&rt, "board/handle/Search");
    rt.pointer_move(sx, sy);
    rt.pointer_down(sx, sy);
    rt.pointer_move(x, y);
    rt.pointer_up(x, y);
    tick(&mut rt);
    let change = rt.state.heard.first().map(|c| (c.to, c.index));
    assert_eq!(
        change,
        Some(("done", 6)),
        "the drop lands at the end of Done"
    );
}

thread_local! {
    static BUILDS: Cell<usize> = const { Cell::new(0) };
}

fn counted(s: &App, cx: &mut Cx<App>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    scrolling(s, cx)
}

#[test]
fn scrolling_a_list_of_an_idle_board_runs_no_view() {
    let mut rt = run_with(Setup::Takes, counted);
    more_done(&mut rt);
    rt.update(|_, tx| tx.scroll_to_instant("page", 150.0, 0.0));
    tick(&mut rt);
    let done = common::drive::rect(&rt, "board/list/done");
    let (x, y) = (done[0] + 50.0, done[1] + 50.0);
    rt.pointer_move(x, y);
    tick(&mut rt);
    let top = common::drive::rect(&rt, "board/row/Icons")[1];
    BUILDS.set(0);
    for _ in 0..12 {
        rt.wheel(x, y, -10.0);
        rt.frame(FRAME);
    }
    let scrolled = top - common::drive::rect(&rt, "board/row/Icons")[1];
    assert_eq!(scrolled, 120.0, "each frame's wheel scrolls Done");
    assert_eq!(BUILDS.get(), 0, "views run while Done scrolls");
}

#[test]
fn a_list_that_stops_taking_the_moved_card_ends_the_move_for_good() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(read(&rt)[1].1, ["Search", "Docs"]);
    rt.update(|s, _| s.board.locked = Some("doing"));
    tick(&mut rt);
    assert_eq!(read(&rt)[0].1, ["Search", "Billing", "Login"]);
    assert!(!rt.state.transfer.model().is_active());
    rt.update(|s, _| s.board.locked = None);
    tick(&mut rt);
    assert_eq!(read(&rt)[1].1, ["Docs"], "the move doesn't come back");
    focus(&mut rt, "board/handle/Search");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.heard.is_empty());
    assert_eq!(said(&rt), "Picked up Search, To do, position 1 of 3.");

    let mut rt = run(Setup::Takes);
    let (_, y) = press(&mut rt, "board/handle/Search");
    let (x, _) = center(&rt, "board/row/Docs");
    move_to(&mut rt, x, y);
    assert_eq!(read(&rt)[1].1, ["Search", "Docs"]);
    rt.update(|s, _| s.board.locked = Some("doing"));
    tick(&mut rt);
    release(&mut rt, x, y);
    assert!(rt.state.heard.is_empty());
    assert_eq!(held(&rt)[0], ["Search", "Billing", "Login"]);
}

#[test]
fn a_moved_card_the_app_removes_and_restores_doesnt_bring_its_move_back() {
    let mut rt = run(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    let search = std::cell::Cell::new(None);
    rt.update(|s, _| search.set(Some(s.board.columns[0].cards.remove(0))));
    tick(&mut rt);
    rt.update(|s, _| s.board.columns[0].cards.insert(0, search.take().unwrap()));
    tick(&mut rt);
    assert_eq!(read(&rt)[1].1, ["Docs"]);
    focus(&mut rt, "board/handle/Search");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.heard.is_empty(), "Enter picks Search up again");
    assert_eq!(said(&rt), "Picked up Search, To do, position 1 of 3.");
}

fn churning(s: &App, cx: &mut Cx<App>) -> El {
    let done = s.board.columns[2].cards.len();
    col()
        .child(
            el().key(format!("remove-{done}"))
                .on_mount(|s: &mut App, _: &mut Tx| {
                    let search = s.board.columns[0].cards.remove(0);
                    s.aside.push(search);
                }),
        )
        .child(view(s, cx))
        .child(
            el().key(format!("restore-{done}"))
                .on_mount(|s: &mut App, _: &mut Tx| {
                    let search = s.aside.pop().unwrap();
                    s.board.columns[0].cards.insert(0, search);
                }),
        )
}

#[test]
fn a_moved_card_the_app_removes_and_restores_in_one_frame_keeps_its_move() {
    let mut rt = run_with(Setup::Takes, churning);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    rt.update(|s, _| s.board.columns[2].cards.extend(cards(&["Notes"])));
    tick(&mut rt);
    assert_eq!(held(&rt)[0], ["Search", "Billing", "Login"]);
    assert_eq!(read(&rt)[1].1, ["Search", "Docs"], "the move goes on");
    space(&mut rt);
    let change = rt.state.heard.first().map(|c| (c.to, c.index));
    assert_eq!(change, Some(("doing", 0)));
}

#[test]
fn a_press_runs_the_view_once() {
    let mut rt = run_with(Setup::Takes, counted);
    let (x, y) = center(&rt, "board/handle/Search");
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

fn moving_marks(rt: &Runtime<App>) -> Vec<(String, String)> {
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        if let Some(marked) = v["description"].as_str() {
            let name = v["name"].as_str().unwrap_or_default();
            out.push((name.to_owned(), marked.to_owned()));
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn marked(names: &[&str], count: usize) -> Vec<(String, String)> {
    let mark = format!("moving {count}");
    (names.iter())
        .map(|n| (n.to_string(), mark.clone()))
        .collect()
}

/// Login, Billing and Icons are selected, and Doing takes no card.
fn selecting(setup: Setup) -> Runtime<App> {
    let mut rt = run(setup);
    rt.state.selected = vec!["Billing", "Login", "Icons"];
    rt.state.board.locked = Some("doing");
    tick(&mut rt);
    rt
}

#[test]
fn space_on_a_selected_card_gathers_the_selection_and_the_keys_carry_it_as_one_block() {
    let mut rt = selecting(Setup::Takes);
    focus(&mut rt, "board/handle/Login");
    space(&mut rt);
    assert_eq!(said(&rt), "Picked up 2 items, To do, position 3 of 4.");
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
    let gathered = lists(&[
        ("To do", &["Search", "Billing", "Login", "Icons"]),
        ("Doing", &["Docs"]),
        ("Done", &[]),
    ]);
    assert_eq!(read(&rt), gathered, "the blocked card stays behind");
    assert_eq!(moving_marks(&rt), marked(&["Login", "Icons"], 2));
    plain(&mut rt, Key::Up);
    assert_eq!(said(&rt), "2 items, To do, position 2 of 4.");
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "2 items, Done, position 1 of 2.", "past Doing");
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
    assert!(rt.state.heard.is_empty(), "nothing commits before the drop");
    space(&mut rt);
    let lists = vec![
        ("todo", vec!["Search", "Billing"]),
        ("doing", vec!["Docs"]),
        ("done", vec!["Login", "Icons"]),
    ];
    let change = Change {
        lists: lists.clone(),
        key: "Login",
        from: "todo",
        moved: vec![("Login", "todo"), ("Icons", "done")],
        to: "done",
        index: 0,
        reason: Reason::Key,
    };
    assert_eq!(rt.state.heard, [change]);
    assert_eq!(
        held(&rt),
        lists.into_iter().map(|(_, l)| l).collect::<Vec<_>>()
    );
    assert_eq!(said(&rt), "Dropped 2 items in Done, position 1 of 2.");
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
    assert!(moving_marks(&rt).is_empty());
}

#[test]
fn a_group_the_app_refuses_goes_back_and_says_so() {
    let mut rt = selecting(Setup::Refuses);
    focus(&mut rt, "board/handle/Login");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    space(&mut rt);
    assert_eq!(rt.state.heard.len(), 1);
    assert_eq!(said(&rt), "Moved 2 items back to To do, position 3 of 3.");
    let start = lists(&[
        ("To do", &["Search", "Billing", "Login"]),
        ("Doing", &["Docs"]),
        ("Done", &["Icons"]),
    ]);
    assert_eq!(read(&rt), start);
    assert_eq!(focused(&rt), "board/handle/Login(ring)");
}

#[test]
fn a_card_outside_the_selection_moves_alone() {
    let mut rt = selecting(Setup::Takes);
    focus(&mut rt, "board/handle/Search");
    space(&mut rt);
    assert_eq!(said(&rt), "Picked up Search, To do, position 1 of 3.");
    assert_eq!(moving_marks(&rt), marked(&["Search"], 1));
}

#[test]
fn a_drag_of_a_selected_card_carries_the_selection_and_its_copy_counts_it() {
    let mut rt = selecting(Setup::Takes);
    press(&mut rt, "board/handle/Icons");
    let (x, y) = center(&rt, "board/row/Search");
    move_to(&mut rt, x, y + 2.0);
    assert_eq!(said(&rt), "2 items, To do, position 3 of 4.");
    let copies: Vec<String> = (rt.elements().into_iter())
        .filter_map(|e| e.key.filter(|k| k.starts_with("copy of")))
        .collect();
    assert_eq!(copies, ["copy of 2"]);
    assert_eq!(
        read(&rt),
        lists(&[
            ("To do", &["Search", "Login", "Icons", "Billing"]),
            ("Doing", &["Docs"]),
            ("Done", &[]),
        ])
    );
    release(&mut rt, x, y + 2.0);
    let change = rt.state.heard.pop().unwrap();
    assert_eq!(
        (change.key, change.from, change.to),
        ("Icons", "done", "todo")
    );
    assert_eq!(change.moved, [("Login", "todo"), ("Icons", "done")]);
    assert_eq!(said(&rt), "Dropped 2 items in To do, position 3 of 4.");
}

#[test]
fn tab_puts_a_card_held_by_keys_back_and_goes_on() {
    let mut rt = holding_login_in_doing();
    plain(&mut rt, Key::Tab);
    assert_eq!(said(&rt), "Moved Login back to To do, position 3 of 3.");
    assert_eq!(
        read(&rt),
        lists(&[
            ("To do", &["Search", "Billing", "Login"]),
            ("Doing", &["Docs"]),
            ("Done", &["Icons"]),
        ])
    );
    assert_eq!(focused(&rt), "board/handle/Icons(ring)");
    assert!(rt.state.heard.is_empty());
}
