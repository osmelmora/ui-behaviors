mod common;

use common::drive::{FRAME, center, focus, focused, node, plain, space, states};
use rune::accesskit::Action as Ak;
use rune::{Cx, El, Env, Key, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::{TreeReorder, TreeReorderState, lens};
use serde_json::Value;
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
    let up = "D, level 2 in A, position 2 of 2.";
    assert_eq!(said(&rt), up);
    rt.update(|s, _| s.pages[0].folded = true);
    tick(&mut rt);
    for key in [Key::Right, Key::Down] {
        plain(&mut rt, key.clone());
        let level = node(&rt, "pages/row/D")["level"].as_u64();
        assert_eq!(level, Some(2), "{key:?}");
        assert_eq!(said(&rt), up, "{key:?} says nothing new");
    }
}
