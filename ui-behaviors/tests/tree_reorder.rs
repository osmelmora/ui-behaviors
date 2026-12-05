use ui_behaviors::drag::DragEnd;
use ui_behaviors::reorder::{MessageKind, Reason};
use ui_behaviors::tree_reorder::{
    Commit, Message, NestedItem, Outcome, Row, Shown, TreeReorder, depth_range, moved_rows,
    subtree_end,
};
use ui_behaviors::{Item, KeyName, KeyPress, LayoutDirection, Mods, Point, Rect};

use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};
use MessageKind::*;

#[derive(Clone, Debug)]
struct Note {
    key: &'static str,
    depth: usize,
    disabled: bool,
    collapsed: bool,
}

impl Item for Note {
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

impl NestedItem for Note {
    fn depth(&self) -> usize {
        self.depth
    }
    fn collapsed(&self) -> bool {
        self.collapsed
    }
}

fn rows_from_outline(text: &'static str) -> Vec<Row<&'static str>> {
    text.trim()
        .lines()
        .map(|line| Row {
            key: line.trim(),
            depth: (line.len() - line.trim_start().len()) / 2,
        })
        .collect()
}

fn outline_of(rows: &[Row<&'static str>]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .map(|r| format!("{}{}", "  ".repeat(r.depth), r.key))
        .collect();
    lines.join("\n")
}

fn note(key: &'static str, depth: usize) -> Note {
    Note {
        key,
        depth,
        disabled: false,
        collapsed: false,
    }
}

fn notes_of(rows: &[Row<&'static str>]) -> Vec<Note> {
    rows.iter().map(|r| note(r.key, r.depth)).collect()
}

const ROW_HEIGHT: f64 = 20.0;

const NOTES: &str = "
inbox
projects
  site
    copy
  app
archive
";

fn said(
    kind: MessageKind,
    key: &'static str,
    parent: Option<&'static str>,
    level: usize,
    at: (usize, usize),
) -> Message<&'static str> {
    Message {
        kind,
        key,
        parent,
        level,
        position: at.0,
        total: at.1,
    }
}

struct Tree {
    rows: Vec<Note>,
    reorder: TreeReorder<&'static str>,
}

impl Tree {
    fn new(text: &'static str) -> Self {
        Tree {
            rows: notes_of(&rows_from_outline(text)),
            reorder: TreeReorder::new(),
        }
    }

    fn with(mut self, f: impl FnOnce(&mut Note), key: &str) -> Self {
        f(self.rows.iter_mut().find(|n| n.key == key).unwrap());
        self
    }

    fn press(&mut self, on: &'static str, key: KeyName<'static>) -> Outcome<&'static str> {
        self.key_with(on, key, Mods::NONE, Ltr)
    }

    fn key_with(
        &mut self,
        on: &'static str,
        key: KeyName<'static>,
        mods: Mods,
        dir: LayoutDirection,
    ) -> Outcome<&'static str> {
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        };
        let out = self.reorder.on_key(&self.rows, &on, &press, dir);
        self.take(&out);
        out
    }

    fn take(&mut self, out: &Outcome<&'static str>) {
        if let Some(commit) = &out.commit {
            self.apply(commit);
        }
    }

    fn apply(&mut self, commit: &Commit<&'static str>) {
        let old = std::mem::take(&mut self.rows);
        for row in &commit.rows {
            let note = old.iter().find(|n| n.key == row.key).unwrap();
            self.rows.push(Note {
                depth: row.depth,
                ..note.clone()
            });
        }
    }

    fn shown(&self) -> String {
        outline_of(&self.reorder.rows(&self.rows))
    }

    fn app(&self) -> String {
        let rows: Vec<Row<&str>> = (self.rows.iter())
            .map(|n| Row {
                key: n.key,
                depth: n.depth,
            })
            .collect();
        outline_of(&rows)
    }

    fn laid_out(&self) -> impl Fn(&&'static str) -> Option<Rect> + use<> {
        let order: Vec<&'static str> = (self.reorder.shown(&self.rows).into_iter())
            .map(|s| s.key)
            .collect();
        move |key| {
            let at = order.iter().position(|k| k == key)? as f64;
            Some(Rect::new(0.0, at * ROW_HEIGHT, 200.0, ROW_HEIGHT))
        }
    }
}

#[test]
fn subtree_end_reads_where_an_item_and_the_rows_under_it_end() {
    let notes = rows_from_outline(NOTES);
    assert_eq!(subtree_end(&notes, 1), 5);
    assert_eq!(subtree_end(&notes, 0), 1);
}

#[test]
fn shown_rows_read_their_level_place_among_siblings_and_expanded_state() {
    let tree = Tree::new(NOTES);
    let shown = tree.reorder.shown(&tree.rows);
    let read: Vec<(&str, usize, usize, usize, Option<bool>)> = (shown.iter())
        .map(|s| (s.key, s.level, s.position, s.set_size, s.expanded))
        .collect();
    assert_eq!(
        read,
        [
            ("inbox", 1, 1, 3, None),
            ("projects", 1, 2, 3, Some(true)),
            ("site", 2, 1, 2, Some(true)),
            ("copy", 3, 1, 1, None),
            ("app", 2, 2, 2, None),
            ("archive", 1, 3, 3, None),
        ]
    );
}

#[test]
fn depth_range_keeps_the_row_below_with_its_parent() {
    assert_eq!(depth_range(Some(1), Some(0), None), 0..=2);
    assert_eq!(depth_range(Some(1), Some(2), None), 2..=2);
    assert_eq!(depth_range(None, Some(0), None), 0..=0);
    assert_eq!(depth_range(Some(3), None, Some(1)), 0..=1);
}

#[test]
fn moved_rows_moves_an_item_with_its_children_shifting_their_depths() {
    let notes = rows_from_outline(NOTES);
    let moved = moved_rows(&notes, &"site", Some(&"inbox"), 0).unwrap();
    let expected = "
site
  copy
inbox
projects
  app
archive
";
    assert_eq!(outline_of(&moved), outline_of(&rows_from_outline(expected)));
    assert_eq!(moved_rows(&notes, &"app", Some(&"archive"), 1), None);
}

#[test]
fn up_and_down_move_an_item_and_its_children_and_space_drops_it_in_one_commit() {
    let mut tree = Tree::new(NOTES);
    let out = tree.press("site", KeyName::Space);
    assert!(out.handled);
    assert_eq!(
        out.said,
        Some(said(Grab, "site", Some("projects"), 2, (1, 2)))
    );
    let moving = tree.reorder.moving(&tree.rows).unwrap();
    assert_eq!((moving.keys, moving.pointer), (vec!["site", "copy"], false));
    let out = tree.press("site", KeyName::Down);
    assert_eq!(
        out.said,
        Some(said(Move, "site", Some("projects"), 2, (2, 2)))
    );
    assert_eq!(out.focus, Some("site"), "focus stays on the moved item");
    let past_app = "
inbox
projects
  app
  site
    copy
archive
";
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(past_app)));
    assert_eq!(
        tree.app(),
        outline_of(&rows_from_outline(NOTES)),
        "nothing commits yet"
    );
    let out = tree.press("site", KeyName::Space);
    let commit = out.commit.unwrap();
    assert_eq!(
        (commit.reason, commit.key, commit.parent, commit.index),
        (Reason::Key, "site", Some("projects"), 1)
    );
    assert_eq!(
        commit.landed,
        said(Drop, "site", Some("projects"), 2, (2, 2))
    );
    assert_eq!(
        commit.refused,
        Some(said(Cancel, "site", Some("projects"), 2, (1, 2)))
    );
    assert_eq!(out.said, None, "the commit carries what is said");
    assert_eq!(out.focus, Some("site"));
    assert_eq!(tree.app(), outline_of(&rows_from_outline(past_app)));
    assert_eq!(tree.reorder.moving(&tree.rows), None);
}

#[test]
fn left_and_right_take_an_item_out_a_level_and_in_one_as_far_as_the_rows_around_it_allow() {
    let mut tree = Tree::new(NOTES);
    tree.press("app", KeyName::Space);
    let out = tree.press("app", KeyName::Left);
    assert_eq!(out.said, Some(said(Move, "app", None, 1, (3, 4))));
    assert!(
        tree.shown()
            .contains("projects\n  site\n    copy\napp\narchive")
    );
    let out = tree.press("app", KeyName::Left);
    assert!(
        out.handled && out.said.is_none(),
        "already at the top level"
    );
    tree.press("app", KeyName::Right);
    tree.press("app", KeyName::Right);
    let out = tree.press("app", KeyName::Right);
    assert_eq!(out.said, Some(said(Move, "app", Some("copy"), 4, (1, 1))));
    assert!(
        tree.shown().contains("    copy\n      app\narchive"),
        "a child of copy and no deeper"
    );
    let out = tree.press("app", KeyName::Escape);
    assert_eq!(
        out.said,
        Some(said(Cancel, "app", Some("projects"), 2, (2, 2)))
    );
    assert_eq!(out.focus, Some("app"));
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(NOTES)));
}

#[test]
fn right_to_left_left_takes_an_item_in_a_level_and_right_out_one() {
    let mut tree = Tree::new(NOTES);
    tree.key_with("archive", KeyName::Space, Mods::NONE, Rtl);
    tree.key_with("archive", KeyName::Left, Mods::NONE, Rtl);
    assert!(tree.shown().contains("  app\n  archive"));
    tree.key_with("archive", KeyName::Right, Mods::NONE, Rtl);
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(NOTES)));
}

#[test]
fn an_item_never_takes_anothers_children_above_a_deeper_row_it_goes_in_as_deep() {
    let mut tree = Tree::new(NOTES);
    tree.press("inbox", KeyName::Space);
    tree.press("inbox", KeyName::Down);
    assert!(tree.shown().contains("projects\n  inbox\n  site"));
    tree.press("inbox", KeyName::Down);
    assert!(tree.shown().contains("  site\n    inbox\n    copy"));
    let out = tree.press("inbox", KeyName::Left);
    assert!(out.said.is_none());
    assert!(tree.shown().contains("  site\n    inbox\n    copy"));
}

#[test]
fn moving_through_a_deeper_branch_comes_back_out_at_the_depth_it_aimed_for() {
    let mut tree = Tree::new(NOTES);
    tree.press("inbox", KeyName::Space);
    for _ in 0..5 {
        tree.press("inbox", KeyName::Down);
    }
    let expected = "
projects
  site
    copy
  app
archive
inbox
";
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(expected)));
}

#[test]
fn home_and_end_move_an_item_to_either_end_at_the_depth_it_aims_for() {
    let mut tree = Tree::new(NOTES);
    tree.press("app", KeyName::Space);
    let out = tree.press("app", KeyName::Home);
    assert_eq!(out.said, Some(said(Move, "app", None, 1, (1, 4))));
    assert!(tree.shown().starts_with("app\ninbox"));
    let out = tree.press("app", KeyName::Up);
    assert!(out.handled && out.said.is_none(), "already first");
    let out = tree.press("app", KeyName::End);
    assert_eq!(
        out.said,
        Some(said(Move, "app", Some("archive"), 2, (1, 1)))
    );
    assert!(tree.shown().ends_with("archive\n  app"));
}

#[test]
fn rows_under_a_collapsed_item_are_skipped_and_moving_into_it_goes_after_its_children() {
    let mut tree = Tree::new(NOTES).with(|n| n.collapsed = true, "projects");
    tree.press("inbox", KeyName::Space);
    tree.press("inbox", KeyName::Down);
    let out = tree.press("inbox", KeyName::Right);
    assert_eq!(
        out.said,
        Some(said(Move, "inbox", Some("projects"), 2, (3, 3)))
    );
    let expected = "
projects
  site
    copy
  app
  inbox
archive
";
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(expected)));
    let shown: Vec<(&str, usize, Option<bool>)> = (tree.reorder.shown(&tree.rows).iter())
        .map(|s| (s.key, s.level, s.expanded))
        .collect();
    assert_eq!(
        shown,
        [
            ("projects", 1, Some(false)),
            ("inbox", 2, None),
            ("archive", 1, None)
        ],
        "the moving item shows under its collapsed parent, its hidden siblings don't"
    );
    let out = tree.press("inbox", KeyName::Space);
    assert_eq!(out.commit.unwrap().parent, Some("projects"));
    assert_eq!(tree.app(), outline_of(&rows_from_outline(expected)));
    let shown: Vec<&str> = (tree.reorder.shown(&tree.rows).into_iter())
        .map(|s| s.key)
        .collect();
    assert_eq!(
        shown,
        ["projects", "archive"],
        "dropped, it hides with the rest"
    );
}

#[test]
fn max_depth_caps_how_deep_an_item_goes() {
    let mut tree = Tree::new(NOTES);
    tree.reorder = TreeReorder::new().with_max_depth(1);
    tree.press("archive", KeyName::Space);
    tree.press("archive", KeyName::Right);
    let out = tree.press("archive", KeyName::Right);
    assert!(out.handled && out.said.is_none());
    assert!(tree.shown().contains("  app\n  archive"));
}

#[test]
fn max_depth_counts_the_rows_under_an_item_too() {
    let mut tree = Tree::new(NOTES);
    tree.reorder = TreeReorder::new().with_max_depth(2);
    tree.press("site", KeyName::Space);
    tree.press("site", KeyName::Down);
    tree.press("site", KeyName::Right);
    assert!(tree.shown().contains("  app\n  site\n    copy"));
    tree.press("site", KeyName::Escape);
    let commit = (tree.reorder)
        .move_item(&tree.rows, &"site", Some(&"archive"), 2)
        .unwrap();
    tree.apply(&commit);
    assert!(tree.app().contains("  app\n  site\n    copy\narchive"));
}

#[test]
fn move_item_commits_at_once_and_says_the_new_parent() {
    let tree = Tree::new(NOTES);
    let commit = (tree.reorder)
        .move_item(&tree.rows, &"archive", Some(&"site"), 1)
        .unwrap();
    assert_eq!(
        (commit.reason, commit.parent, commit.index),
        (Reason::Code, Some("projects"), 0)
    );
    assert_eq!(
        commit.landed,
        said(Drop, "archive", Some("projects"), 2, (1, 3))
    );
    assert_eq!(
        commit.refused, None,
        "vercel says nothing for a refused move from code"
    );
    let none = (tree.reorder).move_item(&tree.rows, &"projects", Some(&"copy"), 0);
    assert_eq!(none, None, "no row goes before a row under it");
}

#[test]
fn tab_puts_the_item_back_and_lets_focus_move_on() {
    let mut tree = Tree::new(NOTES);
    tree.press("inbox", KeyName::Space);
    tree.press("inbox", KeyName::Down);
    let out = tree.press("inbox", KeyName::Tab);
    assert!(!out.handled);
    assert_eq!(out.said, Some(said(Cancel, "inbox", None, 1, (1, 3))));
    assert_eq!(out.focus, None);
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(NOTES)));
}

#[test]
fn keys_are_the_trees_only_while_an_item_is_up() {
    let mut tree = Tree::new(NOTES);
    assert!(!tree.press("inbox", KeyName::Down).handled);
    assert!(!tree.press("inbox", KeyName::Right).handled);
    let primary = Mods {
        primary: true,
        ..Mods::NONE
    };
    let out = tree.key_with("inbox", KeyName::Space, primary, Ltr);
    assert!(!out.handled, "⌘ with Space picks nothing up");
    tree.press("inbox", KeyName::Space);
    for key in [KeyName::PageDown, KeyName::Text("a")] {
        let out = tree.press("inbox", key);
        assert!(out.handled && out.said.is_none());
    }
    let out = tree.key_with("inbox", KeyName::Down, primary, Ltr);
    assert!(
        out.handled && out.said.is_none(),
        "⌘ with an arrow moves nothing"
    );
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(NOTES)));
}

#[test]
fn a_disabled_item_cant_be_picked_up_but_others_move_past_it() {
    let mut tree = Tree::new(NOTES).with(|n| n.disabled = true, "inbox");
    let out = tree.press("inbox", KeyName::Space);
    assert!(!out.handled && out.said.is_none());
    assert_eq!(tree.reorder.moving(&tree.rows), None);
    tree.press("projects", KeyName::Space);
    let out = tree.press("projects", KeyName::Up);
    assert_eq!(out.said, Some(said(Move, "projects", None, 1, (1, 3))));
}

#[test]
fn a_drag_moves_by_the_rows_middles_and_goes_in_a_level_for_every_indent_sideways() {
    let mut tree = Tree::new(NOTES);
    let pressed = tree
        .reorder
        .press(&tree.rows, &"archive", Point::new(10.0, 110.0));
    let id = pressed.id.unwrap();
    let rect = tree.laid_out();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(58.0, 85.0), Ltr, rect);
    assert_eq!(
        out.said,
        Some(said(Move, "archive", Some("site"), 3, (2, 2))),
        "up past copy's middle (70) but not app's (90), two indents right: a child of site"
    );
    assert!(tree.shown().contains("    copy\n    archive\n  app"));
    let rect = tree.laid_out();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(34.0, 85.0), Ltr, rect);
    assert_eq!(
        out.said,
        Some(said(Move, "archive", Some("projects"), 2, (2, 3)))
    );
    assert!(tree.shown().contains("    copy\n  archive\n  app"));
    let out = tree.reorder.end(&tree.rows, id, DragEnd::Commit);
    assert_eq!(out.focus, None, "a pointer drop leaves focus where it is");
    let commit = out.commit.unwrap();
    assert_eq!(
        (commit.reason, commit.key, commit.parent, commit.index),
        (Reason::Drag, "archive", Some("projects"), 1)
    );
}

#[test]
fn a_drag_right_to_left_goes_in_a_level_for_every_indent_to_the_left() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"archive", Point::new(100.0, 110.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    (tree.reorder).drag_to(&tree.rows, id, Point::new(76.0, 115.0), Rtl, rect);
    assert!(tree.shown().contains("  app\n  archive"));
}

#[test]
fn the_pickup_is_said_when_the_first_move_places_nothing_new() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 15.0), Ltr, rect);
    assert_eq!(out.said, Some(said(Grab, "inbox", None, 1, (1, 3))));
}

#[test]
fn escape_during_a_drag_puts_the_rows_back() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 90.0), Ltr, rect);
    let out = tree.reorder.end(&tree.rows, id, DragEnd::Cancel);
    assert_eq!(out.said, Some(said(Cancel, "inbox", None, 1, (1, 3))));
    assert_eq!(out.commit, None);
    assert_eq!(
        tree.reorder.end(&tree.rows, id, DragEnd::Commit).commit,
        None
    );
    assert_eq!(tree.reorder.moving(&tree.rows), None);
}

#[test]
fn a_press_that_doesnt_travel_the_threshold_is_a_click_and_changes_nothing() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 12.0), Ltr, rect);
    assert_eq!(out.said, None);
    assert_eq!(tree.reorder.moving(&tree.rows), None);
    let out = tree.reorder.end(&tree.rows, id, DragEnd::Commit);
    assert_eq!((out.said, out.commit), (None, None));
}

#[test]
fn a_drag_of_a_disabled_item_moves_nothing() {
    let mut tree = Tree::new(NOTES).with(|n| n.disabled = true, "inbox");
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 90.0), Ltr, rect);
    assert_eq!(out.said, None);
    assert!(!tree.reorder.is_active(), "the press ends");
}

#[test]
fn keys_are_swallowed_while_a_pointer_drags_and_a_press_while_the_keyboard_holds_starts_nothing() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 30.0), Ltr, rect);
    let out = tree.press("inbox", KeyName::Down);
    assert!(out.handled && out.said.is_none());
    tree.reorder.end(&tree.rows, id, DragEnd::Cancel);
    tree.press("inbox", KeyName::Space);
    let pressed = tree
        .reorder
        .press(&tree.rows, &"app", Point::new(10.0, 90.0));
    assert_eq!(pressed.id, None);
}

#[test]
fn a_new_press_ends_the_drag_that_missed_its_release_without_committing_it() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 90.0), Ltr, rect);
    let pressed = tree
        .reorder
        .press(&tree.rows, &"app", Point::new(10.0, 90.0));
    assert!(pressed.id.is_some());
    assert_eq!(
        pressed.outcome.said,
        Some(said(Cancel, "inbox", None, 1, (1, 3)))
    );
    assert_eq!(tree.shown(), outline_of(&rows_from_outline(NOTES)));
}

#[test]
fn a_row_with_no_rect_shifts_none_of_the_measured_ones() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"inbox", Point::new(10.0, 10.0))
        .id)
        .unwrap();
    let laid = tree.laid_out();
    let rect = move |key: &&'static str| (*key != "site").then(|| laid(key)).flatten();
    let out = (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 75.0), Ltr, rect);
    assert_eq!(
        out.said,
        Some(said(Move, "inbox", Some("projects"), 2, (2, 3))),
        "past copy's middle (70) and not app's: after copy, which site with no rect doesn't shift"
    );
}

#[test]
fn a_row_dropped_where_it_was_keeps_the_apps_rows() {
    let mut tree = Tree::new(NOTES);
    tree.reorder.grab(&tree.rows, &"site");
    tree.rows.retain(|n| n.key != "inbox");
    let next = tree.app();
    assert_eq!(tree.shown(), next);
    let out = tree.reorder.drop_item(&tree.rows);
    assert_eq!(out.commit, None);
    assert_eq!(
        out.said,
        Some(said(Drop, "site", Some("projects"), 2, (1, 2)))
    );
}

#[test]
fn a_moved_row_lands_where_the_user_put_it_among_the_apps_rows() {
    let mut tree = Tree::new(NOTES);
    tree.reorder.grab(&tree.rows, &"app");
    tree.reorder.place(&tree.rows, 0, 0);
    tree.rows = notes_of(&rows_from_outline(
        "
inbox
projects
  site
  app
archive
todo
",
    ));
    let commit = tree.reorder.drop_item(&tree.rows).commit.unwrap();
    let expected = "
app
inbox
projects
  site
archive
todo
";
    assert_eq!(
        outline_of(&commit.rows),
        outline_of(&rows_from_outline(expected))
    );
}

#[test]
fn a_row_the_app_deletes_ends_the_move() {
    let mut tree = Tree::new(NOTES);
    tree.reorder.grab(&tree.rows, &"site");
    tree.reorder.place(&tree.rows, 0, 0);
    tree.rows.retain(|n| n.key != "site" && n.key != "copy");
    assert_eq!(tree.reorder.moving(&tree.rows), None);
    let out = tree.reorder.drop_item(&tree.rows);
    assert_eq!((out.said, out.commit), (None, None));
}

#[test]
fn a_dragged_item_and_the_rows_under_it_read_as_dragging() {
    let mut tree = Tree::new(NOTES);
    let id = (tree
        .reorder
        .press(&tree.rows, &"site", Point::new(10.0, 50.0))
        .id)
        .unwrap();
    let rect = tree.laid_out();
    (tree.reorder).drag_to(&tree.rows, id, Point::new(10.0, 55.0), Ltr, rect);
    let read: Vec<(&str, bool, bool)> = (tree.reorder.shown(&tree.rows).into_iter())
        .map(|s: Shown<&str>| (s.key, s.moving, s.dragging))
        .collect();
    assert_eq!(
        read,
        [
            ("inbox", false, false),
            ("projects", false, false),
            ("site", true, true),
            ("copy", true, true),
            ("app", false, false),
            ("archive", false, false),
        ]
    );
}

#[test]
fn a_rebase_keeps_the_block_before_the_row_the_last_rebase_showed_after_it() {
    let mut tree = Tree::new("a\nb\nc\nd");
    tree.press("d", KeyName::Space);
    tree.press("d", KeyName::Home);
    tree.rows.retain(|n| n.key != "a");
    tree.reorder.rebase(&tree.rows);
    assert_eq!(tree.shown(), "d\nb\nc");
    tree.rows.push(note("a", 0));
    tree.reorder.rebase(&tree.rows);
    assert_eq!(tree.shown(), "d\nb\nc\na", "b, not a, follows d now");
    let commit = tree.press("d", KeyName::Enter).commit.unwrap();
    assert_eq!((commit.parent, commit.index), (None, 0));
    assert_eq!(outline_of(&commit.rows), "d\nb\nc\na");
}

#[test]
fn an_item_the_app_removes_then_puts_back_starts_no_move() {
    let mut tree = Tree::new("a\nb\nc\nd");
    tree.press("d", KeyName::Space);
    tree.press("d", KeyName::Home);
    let d = tree.rows.pop().unwrap();
    tree.reorder.rebase(&tree.rows);
    tree.rows.push(d);
    tree.reorder.rebase(&tree.rows);
    assert_eq!(tree.reorder.moving(&tree.rows), None);
    assert_eq!(tree.shown(), "a\nb\nc\nd");
    let out = tree.press("d", KeyName::Enter);
    assert_eq!(out.commit, None);
    assert_eq!(out.said, Some(said(Grab, "d", None, 1, (4, 4))));
}

#[test]
fn a_step_the_rebase_undoes_says_nothing_rather_than_a_level_the_tree_doesnt_show() {
    let mut tree = Tree::new("a\n  b\n    c\nd\ne")
        .with(|n| n.disabled = true, "c")
        .with(|n| n.collapsed = true, "e");
    tree.reorder = TreeReorder::new().with_max_depth(3);
    tree.key_with("d", KeyName::Space, Mods::NONE, Rtl);
    tree.rows[4].depth = 1;
    tree.rows.push(note("f", 2));
    let up = tree.key_with("d", KeyName::Up, Mods::NONE, Rtl);
    assert_eq!(up.said, Some(said(Move, "d", Some("a"), 2, (2, 2))));
    let stays = "a\n  b\n  d\n    e\n      f\n    c";
    assert_eq!(
        tree.shown(),
        stays,
        "the maximum depth holds d above c, so c goes under d"
    );
    tree.rows[0].collapsed = true;
    for key in [KeyName::Right, KeyName::Down] {
        let out = tree.key_with("d", key, Mods::NONE, Rtl);
        assert!(out.handled);
        assert_eq!(out.said, None, "{key:?}: the rebase keeps c under d");
        assert_eq!(tree.shown(), stays);
    }
}

#[test]
fn move_item_fits_a_depth_past_i64_without_wrapping() {
    let tree = Tree::new("a\nb");
    let commit = (tree.reorder)
        .move_item(&tree.rows, &"b", None, usize::MAX)
        .unwrap();
    assert_eq!((commit.parent, commit.index), (Some("a"), 0));
    assert_eq!(outline_of(&commit.rows), "a\n  b");
}
