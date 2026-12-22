use crate::common;

use std::cell::Cell;

use common::drive::{
    FRAME, center, focus, focused, listening, node, plain, read_out, space, states,
};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::{TreeReorder, TreeReorderState, lens};
use ui_behaviors::reorder::Reason;
use ui_behaviors::tree_reorder::NestedItem;
use ui_behaviors::{Item, LayoutDirection, TreeReorder as Model};

#[derive(Clone)]
struct Page {
    name: &'static str,
    depth: usize,
    locked: bool,
    folded: bool,
}

impl Item for Page {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

impl NestedItem for Page {
    fn depth(&self) -> usize {
        self.depth
    }
    fn collapsed(&self) -> bool {
        self.folded
    }
}

type Moved = (&'static str, Option<&'static str>, usize, Reason);

struct App {
    pages: Vec<Page>,
    state: TreeReorderState<&'static str>,
    dir: LayoutDirection,
    refuse: bool,
    words: bool,
    moves: Vec<Moved>,
}

const INDENT: f32 = 20.0;

fn page(name: &'static str, depth: usize) -> Page {
    Page {
        name,
        depth,
        locked: false,
        folded: false,
    }
}

fn tree(words: bool) -> TreeReorder<App, Vec<Page>> {
    let tree = TreeReorder::new("pages", lens!(App => pages, state))
        .row(|_, view, handle| {
            row()
                .size(240.0, 24.0)
                .pl(INDENT * (view.level - 1) as f32)
                .child(handle)
                .child(text(view.label.to_string()))
        })
        .on_move(|s: &mut App, commit, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.moves
                .push((commit.key, commit.parent, commit.index, commit.reason));
            let old = std::mem::take(&mut s.pages);
            for r in &commit.rows {
                let was = old.iter().find(|p| p.name == r.key).unwrap();
                s.pages.push(Page {
                    depth: r.depth,
                    ..was.clone()
                });
            }
            true
        });
    match words {
        true => tree.message(|_, message, label, parent| {
            format!("{label} is at level {} under {parent:?}", message.level)
        }),
        false => tree,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col()
        .size(400.0, 400.0)
        .child(el().key("before").focusable(true).size(10.0, 10.0))
        .child(tree(s.words).view(s, cx, "Pages", s.dir))
        .child(el().key("after").focusable(true).size(10.0, 10.0))
}

fn run(pages: Vec<Page>, model: Model<&'static str>) -> Runtime<App> {
    run_in(view, pages, model)
}

fn run_in(
    view: fn(&App, &mut Cx<App>) -> El,
    pages: Vec<Page>,
    model: Model<&'static str>,
) -> Runtime<App> {
    let app = App {
        pages,
        state: TreeReorderState::new(model),
        dir: LayoutDirection::LeftToRight,
        refuse: false,
        words: false,
        moves: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 400.0), Env::default());
    tick(&mut rt);
    rt
}

fn pages(outline: &'static str) -> Vec<Page> {
    (outline.lines())
        .filter(|line| !line.trim().is_empty())
        .map(|line| page(line.trim(), (line.len() - line.trim_start().len()) / 2))
        .collect()
}

fn docs() -> Vec<Page> {
    pages(
        "
Guides
  Install
  Forms
Reference
  Hooks
Changelog
",
    )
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

fn outline(rt: &Runtime<App>) -> Vec<(&'static str, usize)> {
    rt.state.pages.iter().map(|p| (p.name, p.depth)).collect()
}

#[derive(Debug, PartialEq)]
struct TreeItem {
    name: String,
    level: u64,
    position: u64,
    set_size: u64,
}

fn item(name: &str, level: u64, position: u64, set_size: u64) -> TreeItem {
    TreeItem {
        name: name.to_owned(),
        level,
        position,
        set_size,
    }
}

fn read(rt: &Runtime<App>) -> Vec<TreeItem> {
    let tree = node(rt, "pages");
    (tree["children"].as_array().into_iter().flatten())
        .filter(|n| n["role"] == "tree-item")
        .map(|n| TreeItem {
            name: n["name"].as_str().unwrap_or_default().to_owned(),
            level: n["level"].as_u64().unwrap_or_default(),
            position: n["position"].as_u64().unwrap_or_default(),
            set_size: n["setSize"].as_u64().unwrap_or_default(),
        })
        .collect()
}

fn names(rt: &Runtime<App>) -> Vec<String> {
    read(rt).into_iter().map(|item| item.name).collect()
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

#[test]
fn a_drop_the_app_takes_changes_its_rows_once_with_the_new_parent_and_place() {
    let mut rt = run(docs(), Model::new());
    focus(&mut rt, "pages/handle/Changelog");
    space(&mut rt);
    assert_eq!(said(&rt), "Picked up Changelog, level 1, position 3 of 3.");
    plain(&mut rt, Key::Up);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 1 of 2.",
        "above Hooks it goes in as deep as Hooks"
    );
    plain(&mut rt, Key::Left);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 1 of 2.",
        "out a level, Reference would lose Hooks to it"
    );
    plain(&mut rt, Key::Up);
    assert_eq!(said(&rt), "Changelog, level 1, position 2 of 3.");
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Changelog, level 2 in Guides, position 3 of 3.");
    assert!(rt.state.moves.is_empty(), "nothing moves before the drop");
    space(&mut rt);
    assert_eq!(
        rt.state.moves,
        [("Changelog", Some("Guides"), 2, Reason::Key)]
    );
    assert_eq!(
        said(&rt),
        "Dropped Changelog at level 2 in Guides, position 3 of 3."
    );
    assert_eq!(
        outline(&rt),
        [
            ("Guides", 0),
            ("Install", 1),
            ("Forms", 1),
            ("Changelog", 1),
            ("Reference", 0),
            ("Hooks", 1)
        ]
    );
    assert_eq!(focused(&rt), "pages/handle/Changelog(ring)");
}

#[test]
fn every_row_reads_its_level_place_among_its_siblings_and_their_count_as_it_moves() {
    let mut rt = run(docs(), Model::new());
    assert_eq!(
        read(&rt),
        [
            item("Guides", 1, 1, 3),
            item("Install", 2, 1, 2),
            item("Forms", 2, 2, 2),
            item("Reference", 1, 2, 3),
            item("Hooks", 2, 1, 1),
            item("Changelog", 1, 3, 3),
        ]
    );
    focus(&mut rt, "pages/handle/Install");
    space(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    assert_eq!(
        read(&rt),
        [
            item("Guides", 1, 1, 4),
            item("Forms", 2, 1, 1),
            item("Reference", 1, 2, 4),
            item("Hooks", 2, 1, 1),
            item("Install", 1, 3, 4),
            item("Changelog", 1, 4, 4),
        ],
        "the draft's levels and places, before the drop"
    );
}

#[test]
fn a_branch_reads_expanded_a_collapsed_one_hides_its_rows_and_a_leaf_neither() {
    let mut pages = docs();
    pages[3].folded = true;
    let rt = run(pages, Model::new());
    assert_eq!(
        names(&rt),
        ["Guides", "Install", "Forms", "Reference", "Changelog"]
    );
    let read = |key: &str| {
        let n = node(&rt, key);
        (states(&n).into_iter())
            .filter(|s| *s == "expanded" || *s == "collapsed")
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(read("pages/row/Guides"), ["expanded"]);
    assert_eq!(read("pages/row/Reference"), ["collapsed"]);
    assert!(read("pages/row/Changelog").is_empty());
}

#[test]
fn an_item_moved_into_a_collapsed_row_shows_after_its_hidden_children() {
    let mut pages = docs();
    pages[3].folded = true;
    let mut rt = run(pages, Model::new());
    focus(&mut rt, "pages/handle/Changelog");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 2 of 2."
    );
    assert_eq!(
        names(&rt),
        ["Guides", "Install", "Forms", "Reference", "Changelog"],
        "Hooks stays hidden, and the moving item shows"
    );
    assert_eq!(focused(&rt), "pages/handle/Changelog(ring)");
    space(&mut rt);
    assert_eq!(
        rt.state.moves,
        [("Changelog", Some("Reference"), 1, Reason::Key)]
    );
    assert_eq!(names(&rt), ["Guides", "Install", "Forms", "Reference"]);
    assert_eq!(
        focused(&rt),
        "pages/handle/Reference(ring)",
        "dropped under a collapsed row, its handle goes, and focus goes to the handle before it"
    );
}

#[test]
fn a_drop_the_app_refuses_keeps_its_rows_and_says_the_item_moved_back() {
    let mut rt = run(docs(), Model::new());
    rt.state.refuse = true;
    focus(&mut rt, "pages/handle/Forms");
    space(&mut rt);
    plain(&mut rt, Key::Up);
    space(&mut rt);
    assert_eq!(
        said(&rt),
        "Moved Forms back to level 2 in Guides, position 2 of 2."
    );
    assert_eq!(outline(&rt), outline(&run(docs(), Model::new())));
    assert_eq!(names(&rt)[1..3], ["Install", "Forms"]);
}

#[test]
fn the_maximum_depth_counts_the_rows_under_an_item() {
    let mut rt = run(docs(), Model::new().with_max_depth(1));
    focus(&mut rt, "pages/handle/Reference");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    assert_eq!(
        said(&rt),
        "Picked up Reference, level 1, position 2 of 3.",
        "Hooks would go a third level deep, so Reference stays"
    );
    plain(&mut rt, Key::Escape);
    focus(&mut rt, "pages/handle/Changelog");
    space(&mut rt);
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 2 of 2."
    );
}

#[test]
fn right_to_left_left_moves_an_item_in_a_level() {
    let mut rt = run(docs(), Model::new());
    rt.state.dir = LayoutDirection::RightToLeft;
    tick(&mut rt);
    focus(&mut rt, "pages/handle/Changelog");
    space(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 2 of 2."
    );
    plain(&mut rt, Key::Right);
    assert_eq!(said(&rt), "Changelog, level 1, position 3 of 3.");
}

#[test]
fn a_drag_goes_in_a_level_for_every_indent_sideways_and_a_release_drops_it_there() {
    let mut rt = run(docs(), Model::new().with_indent(f64::from(INDENT)));
    let (x, _) = press(&mut rt, "pages/handle/Changelog");
    let [_, top, _, h] = common::drive::rect(&rt, "pages/row/Hooks");
    move_to(&mut rt, x + INDENT, top + h / 2.0 - 1.0);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 1 of 2.",
        "above Hooks' middle, one indent in"
    );
    move_to(&mut rt, x + 2.0 * INDENT, top + h / 2.0 - 1.0);
    assert_eq!(
        said(&rt),
        "Changelog, level 2 in Reference, position 1 of 2.",
        "the row below holds it at Hooks' level"
    );
    release(&mut rt, x + 2.0 * INDENT, top + h / 2.0 - 1.0);
    assert_eq!(
        rt.state.moves,
        [("Changelog", Some("Reference"), 0, Reason::Drag)]
    );
    assert_eq!(focused(&rt), "pages/handle/Changelog");
}

#[test]
fn a_press_released_within_the_threshold_drags_nothing() {
    let mut rt = run(docs(), Model::new());
    let (x, y) = press(&mut rt, "pages/handle/Install");
    move_to(&mut rt, x + 2.0, y);
    release(&mut rt, x + 2.0, y);
    assert!(rt.state.moves.is_empty());
    assert_eq!(said(&rt), "");
}

#[test]
fn an_assistive_click_on_a_handle_focuses_it_and_picks_its_item_up() {
    let mut rt = run(docs(), Model::new());
    focus(&mut rt, "before");
    assert!(rt.accessibility_action("pages/handle/Forms", Ak::Click, None));
    tick(&mut rt);
    assert_eq!(focused(&rt), "pages/handle/Forms(ring)");
    assert_eq!(
        said(&rt),
        "Picked up Forms, level 2 in Guides, position 2 of 2."
    );
    plain(&mut rt, Key::Up);
    assert_eq!(said(&rt), "Forms, level 2 in Guides, position 1 of 2.");
}

#[test]
fn a_disabled_rows_handle_reads_as_disabled_takes_no_click_and_picks_nothing_up() {
    let mut pages = docs();
    pages[0].locked = true;
    let mut rt = run(pages, Model::new());
    let handle = node(&rt, "pages/handle/Guides");
    assert!(states(&handle).contains(&"disabled"));
    assert!(!handle["actions"].to_string().contains("click"));
    focus(&mut rt, "pages/handle/Guides");
    space(&mut rt);
    plain(&mut rt, Key::Down);
    assert_eq!(said(&rt), "");
    assert!(rt.state.moves.is_empty());
}

#[test]
fn the_apps_words_replace_vercels() {
    let mut rt = run(docs(), Model::new());
    rt.state.words = true;
    tick(&mut rt);
    focus(&mut rt, "pages/handle/Hooks");
    space(&mut rt);
    assert_eq!(said(&rt), "Hooks is at level 2 under Some(\"Reference\")");
}

#[test]
fn an_item_the_app_removes_ends_its_move_and_put_back_starts_none() {
    let mut rt = run(pages("A\nB\nC\nD"), Model::new());
    focus(&mut rt, "pages/handle/D");
    space(&mut rt);
    plain(&mut rt, Key::Home);
    assert_eq!(names(&rt), ["D", "A", "B", "C"]);
    rt.update(|s, _| {
        s.pages.pop();
    });
    tick(&mut rt);
    assert_eq!(names(&rt), ["A", "B", "C"]);
    rt.update(|s, _| s.pages.push(page("D", 0)));
    tick(&mut rt);
    assert_eq!(names(&rt), ["A", "B", "C", "D"]);
    focus(&mut rt, "pages/handle/D");
    plain(&mut rt, Key::Enter);
    assert!(rt.state.moves.is_empty());
    assert_eq!(said(&rt), "Picked up D, level 1, position 4 of 4.");
}

#[test]
fn a_move_stays_before_the_row_the_tree_last_showed_after_it() {
    let mut rt = run(pages("A\nB\nC\nD"), Model::new());
    focus(&mut rt, "pages/handle/D");
    space(&mut rt);
    plain(&mut rt, Key::Home);
    rt.update(|s, _| {
        s.pages.remove(0);
    });
    tick(&mut rt);
    assert_eq!(names(&rt), ["D", "B", "C"]);
    rt.update(|s, _| s.pages.push(page("A", 0)));
    tick(&mut rt);
    assert_eq!(names(&rt), ["D", "B", "C", "A"], "B, not A, follows D now");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.moves, [("D", None, 0, Reason::Key)]);
    assert_eq!(outline(&rt), [("D", 0), ("B", 0), ("C", 0), ("A", 0)]);
    assert_eq!(said(&rt), "Dropped D at level 1, position 1 of 4.");
}

/// Takes C out before the tree mounts and puts it back after, in the frame the row count
/// changes, so every build draws C.
fn churning(s: &App, cx: &mut Cx<App>) -> El {
    let count = s.pages.len();
    col()
        .size(400.0, 400.0)
        .child(
            el().key(format!("take/{count}"))
                .on_mount(|s: &mut App, _: &mut Tx| s.pages.retain(|p| p.name != "C")),
        )
        .child(tree(false).view(s, cx, "Pages", s.dir))
        .child(
            el().key(format!("put-back/{count}"))
                .on_mount(|s: &mut App, _: &mut Tx| s.pages.insert(2, page("C", 0))),
        )
}

#[test]
fn a_change_no_view_shows_leaves_the_move_as_it_is() {
    let mut rt = run_in(churning, pages("A\nB\nC"), Model::new());
    focus(&mut rt, "pages/handle/C");
    space(&mut rt);
    plain(&mut rt, Key::Home);
    rt.update(|s, _| s.pages.push(page("D", 0)));
    tick(&mut rt);
    assert_eq!(names(&rt), ["C", "A", "B", "D"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.moves, [("C", None, 0, Reason::Key)]);
    assert_eq!(outline(&rt), [("C", 0), ("A", 0), ("B", 0), ("D", 0)]);
    assert_eq!(said(&rt), "Dropped C at level 1, position 1 of 4.");
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_drop_the_item_under_the_pointer() {
    let mut rt = run(pages("A\nB\nC\nD"), Model::new());
    let (x, y) = center(&rt, "pages/handle/A");
    let (_, c) = center(&rt, "pages/row/C");
    let past_c = c + 6.0;
    let mut link = common::drive::listening(&mut rt);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x, past_c);
    rt.pointer_up(x, past_c);
    tick(&mut rt);
    assert_eq!(rt.state.moves, [("A", None, 2, Reason::Drag)]);
    assert_eq!(outline(&rt), [("B", 0), ("C", 0), ("A", 0), ("D", 0)]);
    // Rune reads every announcement in turn: the move's words, then the drop's. Rune `272a23c`
    // read only the last in a frame.
    let heard = [
        "A, level 1, position 3 of 4.",
        "Dropped A at level 1, position 3 of 4.",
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
fn a_second_move_in_the_frame_hit_tests_the_rows_where_the_first_move_put_them() {
    for one_frame in [false, true] {
        let mut rt = run(pages("A\nB\nC\nD"), Model::new());
        let (x, y) = center(&rt, "pages/handle/A");
        let (_, b) = center(&rt, "pages/row/B");
        let first_row = common::drive::rect(&rt, "pages/row/A");
        let below_first_row = first_row[1] + first_row[3] + 4.0;
        let path = [(x, y), (x, b + 4.0), (x, below_first_row)];
        drag_along(&mut rt, one_frame, &path);
        assert_eq!(
            rt.state.moves,
            [("A", None, 1, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

fn in_a_popover(s: &App, cx: &mut Cx<App>) -> El {
    let tree = tree(s.words).row(|_, view, handle| {
        row()
            .size(160.0, 40.0)
            .min_h(40.0)
            .child(handle)
            .child(text(view.label.to_string()))
    });
    let page = col()
        .min_h(680.0)
        .child(el().size(360.0, 300.0).min_h(300.0))
        .child(el().key("trigger").size(40.0, 20.0).min_h(20.0));
    let scroll = (col().size(380.0, 400.0))
        .scroll(rune::ScrollSpec::default())
        .child(page);
    let popover = (col().size(170.0, 240.0))
        .anchored("trigger", rune::Side::Top, rune::Align::Start, 0.0)
        .raise()
        .child(tree.view(s, cx, "Pages", s.dir));
    col().size(400.0, 400.0).child(scroll).child(popover)
}

#[test]
fn a_one_frame_drag_in_a_popover_a_scroll_flipped_lands_under_the_pointer() {
    for one_frame in [false, true] {
        let mut rt = run_in(in_a_popover, pages("A\nB\nC\nD\nE\nF"), Model::new());
        let top = |rt: &Runtime<App>, key| common::drive::rect(rt, key)[1];
        assert!(top(&rt, "pages/row/A") < top(&rt, "trigger"));
        rt.pointer_move(220.0, 140.0);
        tick(&mut rt);
        for _ in 0..5 {
            rt.wheel(220.0, 140.0, -50.0);
            tick(&mut rt);
        }
        let flipped = top(&rt, "pages/row/A") > top(&rt, "trigger");
        assert!(flipped, "the scroll flipped the popover below its trigger");
        let (x, y) = center(&rt, "pages/handle/A");
        let (_, c) = center(&rt, "pages/row/C");
        drag_along(&mut rt, one_frame, &[(x, y), (x, c + 8.0)]);
        assert_eq!(
            rt.state.moves,
            [("A", None, 2, Reason::Drag)],
            "one frame: {one_frame}"
        );
    }
}

#[test]
fn a_row_the_app_hides_before_a_redraw_gives_its_rect_to_no_other_row() {
    let mut rt = run(pages("A\nParent\n  Child\nZ"), Model::new());
    let (x, _) = press(&mut rt, "pages/handle/A");
    let (_, child) = center(&rt, "pages/row/Child");
    let (_, z) = center(&rt, "pages/row/Z");
    rt.update(|s, _| s.pages[1].folded = true);
    assert_eq!(center(&rt, "pages/row/Z").1, z, "no build ran");
    let short_of_z = (child + z) / 2.0;
    rt.pointer_move(x, short_of_z);
    rt.pointer_up(x, short_of_z);
    tick(&mut rt);
    assert_eq!(
        rt.state.moves,
        [("A", None, 1, Reason::Drag)],
        "A lands before Z, which the pointer didn't pass"
    );
}

thread_local! {
    static BUILDS: Cell<usize> = const { Cell::new(0) };
}

fn scrolling(s: &App, cx: &mut Cx<App>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    let tree = tree(s.words).row(|_, view, handle| {
        row()
            .size(240.0, 24.0)
            .min_h(24.0)
            .child(handle)
            .child(text(view.label.to_string()))
    });
    let page = col()
        .key("page")
        .size(400.0, 60.0)
        .scroll(rune::ScrollSpec::default())
        .child(tree.view(s, cx, "Pages", s.dir));
    col().child(page)
}

fn counted(s: &App, cx: &mut Cx<App>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    view(s, cx)
}

#[test]
fn a_press_runs_the_view_once() {
    let mut rt = run_in(counted, pages("A\nB\nC\nD"), Model::new());
    let (x, y) = center(&rt, "pages/handle/A");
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

#[test]
fn scrolling_an_idle_tree_runs_no_view() {
    let mut rt = run_in(scrolling, docs(), Model::new());
    let (x, y) = center(&rt, "page");
    rt.pointer_move(x, y);
    tick(&mut rt);
    let top = common::drive::rect(&rt, "pages/row/Guides")[1];
    BUILDS.set(0);
    for _ in 0..5 {
        rt.wheel(x, y, -10.0);
        rt.frame(FRAME);
    }
    let scrolled = top - common::drive::rect(&rt, "pages/row/Guides")[1];
    assert_eq!(scrolled, 50.0, "each frame's wheel scrolls the tree");
    assert_eq!(BUILDS.get(), 0, "views run while the tree scrolls");
}

#[test]
fn what_a_reader_hears_names_the_level_the_tree_shows() {
    let mut rows = pages("A\n  B\n    C\nD\nE");
    rows[2].locked = true;
    rows[4].folded = true;
    let mut rt = run(rows, Model::new().with_max_depth(3));
    rt.state.dir = LayoutDirection::RightToLeft;
    tick(&mut rt);
    focus(&mut rt, "pages/handle/D");
    space(&mut rt);
    rt.update(|s, _| {
        s.pages[4].depth = 1;
        s.pages.push(page("F", 2));
    });
    tick(&mut rt);
    plain(&mut rt, Key::Up);
    assert_eq!(said(&rt), "D, level 2 in A, position 1 of 2.");
    rt.update(|s, _| s.pages[0].folded = true);
    tick(&mut rt);
    for key in [Key::Right, Key::Down] {
        plain(&mut rt, key.clone());
        let level = node(&rt, "pages/row/D")["level"].as_u64();
        assert_eq!(level, Some(1), "{key:?}");
        assert_eq!(said(&rt), "D, level 1, position 2 of 2.", "{key:?}");
    }
}

#[test]
fn a_held_row_stays_under_the_parent_the_app_moves() {
    let mut rt = run(pages("A\nB\n  C\nD"), Model::new());
    focus(&mut rt, "pages/handle/A");
    space(&mut rt);
    for key in [Key::Down, Key::Down, Key::Right] {
        plain(&mut rt, key);
    }
    assert_eq!(said(&rt), "A, level 2 in B, position 2 of 2.");
    rt.update(|s, _| s.pages = pages("A\nD\nB\n  C"));
    tick(&mut rt);
    assert_eq!(names(&rt), ["D", "B", "C", "A"]);
    space(&mut rt);
    assert_eq!(outline(&rt), [("D", 0), ("B", 0), ("C", 1), ("A", 1)]);
    assert_eq!(said(&rt), "Dropped A at level 2 in B, position 2 of 2.");
}

/// A is up and moved last, with focus on its handle.
fn holding_a_last() -> Runtime<App> {
    let mut rt = run(pages("A\nB\n  C\nD"), Model::new());
    focus(&mut rt, "pages/handle/A");
    space(&mut rt);
    plain(&mut rt, Key::End);
    assert_eq!(said(&rt), "A, level 1, position 3 of 3.");
    rt
}

#[test]
fn focus_on_another_control_puts_a_keyboard_row_back_and_stays_there() {
    let mut rt = holding_a_last();
    focus(&mut rt, "after");
    tick(&mut rt);
    assert_eq!(said(&rt), "Moved A back to level 1, position 1 of 3.");
    assert_eq!(names(&rt), ["A", "B", "C", "D"]);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(rt.state.moves.is_empty(), "nothing dropped");
}

#[test]
fn tab_puts_a_keyboard_row_back_and_moves_on() {
    let mut rt = holding_a_last();
    plain(&mut rt, Key::Tab);
    assert_eq!(said(&rt), "Moved A back to level 1, position 1 of 3.");
    assert_eq!(names(&rt), ["A", "B", "C", "D"]);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(rt.state.moves.is_empty(), "nothing dropped");
}

#[test]
fn another_rows_handle_puts_the_first_row_back_and_picks_up_its_own() {
    for by_click in [false, true] {
        let mut rt = holding_a_last();
        let mut link = listening(&mut rt);
        read_out(&mut rt, &mut link);
        if by_click {
            assert!(rt.accessibility_action("pages/handle/B", Ak::Click, None));
            tick(&mut rt);
        } else {
            focus(&mut rt, "pages/handle/B");
            space(&mut rt);
        }
        assert!(rt.state.moves.is_empty(), "nothing dropped");
        assert_eq!(
            read_out(&mut rt, &mut link),
            [
                "Moved A back to level 1, position 1 of 3.",
                "Picked up B, level 1, position 2 of 3."
            ]
        );
        assert_eq!(names(&rt), ["A", "B", "C", "D"]);
        assert_eq!(focused(&rt), "pages/handle/B(ring)");
    }
}

#[test]
fn a_press_on_another_rows_handle_puts_the_first_row_back_and_drags_nothing() {
    let mut rt = holding_a_last();
    let (x, _) = press(&mut rt, "pages/handle/B");
    let past_d = center(&rt, "pages/row/D").1 + 50.0;
    move_to(&mut rt, x, past_d);
    assert_eq!(said(&rt), "Moved A back to level 1, position 1 of 3.");
    assert_eq!(names(&rt), ["A", "B", "C", "D"]);
    release(&mut rt, x, past_d);
    assert!(rt.state.moves.is_empty(), "the rows moved under that press");
}

#[test]
fn shift_tab_puts_a_row_held_by_keys_back_and_goes_on() {
    let mut rt = holding_a_last();
    common::drive::key(&mut rt, Key::Tab, common::drive::SHIFT);
    assert_eq!(said(&rt), "Moved A back to level 1, position 1 of 3.");
    assert_eq!(names(&rt), ["A", "B", "C", "D"]);
    assert_eq!(focused(&rt), "pages/handle/D(ring)");
    assert!(rt.state.moves.is_empty());
}
