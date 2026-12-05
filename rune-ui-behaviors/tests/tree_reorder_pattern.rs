use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedTreeReorderRow, Pattern, TreeReorderPattern, check_pattern,
};
use rune_ui_behaviors::{TreeReorder, TreeReorderState, lens};
use ui_behaviors::tree_reorder::NestedItem;
use ui_behaviors::{Item, LayoutDirection, TreeReorder as Model};

const FRAME: f64 = 1.0 / 60.0;
const INDENT: f32 = 20.0;
const MAX_DEPTH: usize = 2;

#[derive(Clone, Copy)]
struct Note {
    name: &'static str,
    depth: usize,
    enabled: bool,
    folded: bool,
}

const fn note(name: &'static str, depth: usize) -> Note {
    Note {
        name,
        depth,
        enabled: true,
        folded: false,
    }
}

const DISABLED_COLLAPSED_AND_TWO_DEEP: [Note; 11] = [
    note("inbox", 0),
    note("projects", 0),
    note("site", 1),
    note("copy", 2),
    Note {
        enabled: false,
        ..note("app", 1)
    },
    Note {
        folded: true,
        ..note("drafts", 0)
    },
    note("memo", 1),
    note("later", 0),
    note("someday", 1),
    note("maybe", 2),
    note("archive", 0),
];

impl Item for Note {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

impl NestedItem for Note {
    fn depth(&self) -> usize {
        self.depth
    }
    fn collapsed(&self) -> bool {
        self.folded
    }
}

struct App {
    notes: Vec<Note>,
    state: TreeReorderState<&'static str>,
    dir: LayoutDirection,
    refuse: bool,
}

fn tree() -> TreeReorder<App, Vec<Note>> {
    TreeReorder::new("notes", lens!(App => notes, state))
        .row(|_, view, handle| {
            row()
                .size(240.0, 24.0)
                .pl(INDENT * (view.level - 1) as f32)
                .gap(8.0)
                .child(handle)
                .child(text(view.label.to_string()))
        })
        .on_move(|s: &mut App, commit, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            let old = std::mem::take(&mut s.notes);
            for r in &commit.rows {
                let was = old.iter().find(|n| n.name == r.key).unwrap();
                s.notes.push(Note {
                    depth: r.depth,
                    ..*was
                });
            }
            true
        })
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let lines: Vec<String> = (s.notes.iter())
        .map(|n| format!("{}{}", "  ".repeat(n.depth), n.name))
        .collect();
    col()
        .size(600.0, 500.0)
        .child(stop("before"))
        .child(tree().view(s, cx, "Notes", s.dir))
        .child(stop("after"))
        .child(el().key("outline").role("status").label(lines.join("\n")))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse drops")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
}

fn run(dir: LayoutDirection) -> Runtime<App> {
    let model = Model::new()
        .with_indent(f64::from(INDENT))
        .with_max_depth(MAX_DEPTH);
    let app = App {
        notes: DISABLED_COLLAPSED_AND_TWO_DEEP.into(),
        state: TreeReorderState::new(model),
        dir,
        refuse: false,
    };
    let mut rt = Runtime::new(app, view, (600.0, 500.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(rtl: bool) -> TreeReorderPattern {
    TreeReorderPattern {
        tree_key: "notes".into(),
        name: "Notes".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        rows: DISABLED_COLLAPSED_AND_TWO_DEEP
            .iter()
            .map(|note| ExpectedTreeReorderRow {
                key: format!("notes/row/{}", note.name),
                name: note.name.into(),
                handle_key: format!("notes/handle/{}", note.name),
                handle_name: format!("Reorder {}", note.name),
                depth: note.depth,
                enabled: note.enabled,
                collapsed: note.folded,
            })
            .collect(),
        max_depth: Some(MAX_DEPTH),
        indent: INDENT,
        rtl,
        outline_key: "outline".into(),
        refuse_key: "refuse".into(),
        preview_key: "notes/preview".into(),
    }
}

#[test]
fn a_tree_left_to_right_passes() {
    let mut rt = run(LayoutDirection::LeftToRight);
    let p = pattern(false);
    let report = check_pattern(&mut rt, Pattern::TreeReorder(Box::new(p))).unwrap();
    assert!(report.assertions > 1000, "{report:?}");
}

#[test]
fn a_tree_right_to_left_passes() {
    let mut rt = run(LayoutDirection::RightToLeft);
    let p = pattern(true);
    check_pattern(&mut rt, Pattern::TreeReorder(Box::new(p))).unwrap();
}
