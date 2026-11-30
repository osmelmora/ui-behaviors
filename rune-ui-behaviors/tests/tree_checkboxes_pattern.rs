mod common;

use std::cell::Cell;

use common::drive::FRAME;
use common::tree::{Files, Parsed, parse};
use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    AppCollapse, CheckboxMarks, CheckboxTreePattern, ExpectedTreeItem, ExpectedTreeSelection,
    LazyBranch, Pattern, PatternError, PatternReport, TreePattern, check_pattern,
};
use rune_ui_behaviors::{RowHeight, Tree, TreeState, lens};
use ui_behaviors::tree::{Input, Kind, LoadRequest};
use ui_behaviors::{Coverage, LayoutDirection, Tree as Pure};

const SPEC: &str = "
Fruits
  Apple
  Banana
  !Bitter melon
Nuts
  Tree nuts
    Almond
    Cashew
  Peanut
Vegetables+
  Leafy+
    Kale
    Chard
  Roots
    Beet
!Locked
  Key
Remote?
Zucchini
";

const LAZY: [&str; 2] = ["Doc 1", "Doc 2"];
const CHECKED_BRANCH: &str = "Leafy";
const CHECKED_DISABLED_LEAF: &str = "Bitter melon";
const CHECKED: [&str; 2] = [CHECKED_BRANCH, CHECKED_DISABLED_LEAF];

struct App {
    files: Files,
    sidebar: TreeState<String>,
    dir: LayoutDirection,
    height: f32,
    loads: Vec<LoadRequest<String>>,
    actions: usize,
    app_keys: usize,
    shown_keys: Cell<usize>,
}

fn sidebar() -> Tree<App, Files> {
    Tree::new(
        "food",
        lens!(App => files, sidebar),
        RowHeight::fixed(20.0).unwrap(),
    )
    .row(|_, r| {
        let mark = match r.checked {
            Some(Coverage::All) => "x",
            Some(Coverage::Partial) => "-",
            _ => " ",
        };
        rune::row()
            .pl(12.0 * (r.level - 1) as f32)
            .child(r.indicator(el().key(format!("chevron/{}", r.key)).size(16.0, 16.0)))
            .child(
                // Rune leaves focus alone on the pointer's press, so only the tree's press
                // handler can move it to the tree.
                r.checkbox(
                    el().key(format!("box/{}", r.key))
                        .preserve_focus_on_press(true)
                        .size(16.0, 16.0)
                        .child(text(mark)),
                ),
            )
            .child(text(r.label.to_string()))
    })
    .on_load(|s: &mut App, load, _| s.loads.push(load))
    .on_action(|s: &mut App, _, _| s.actions += 1)
    .announce_disclosure(true)
}

fn end_load(s: &mut App, ok: bool, tx: &mut Tx) {
    let Some(load) = s.loads.last().cloned() else {
        return;
    };
    let listed = LAZY.map(str::to_owned).to_vec();
    let result: Result<Vec<String>, ()> = if ok { Ok(listed) } else { Err(()) };
    sidebar().complete_load(
        s,
        load.id,
        result,
        |s: &mut App, key: &String, children: Vec<String>| s.files.list(key, &children),
        tx,
    );
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.shown_keys.set(s.app_keys);
    let tree = sidebar().view(s, cx, col().size(240.0, s.height), "Food", s.dir);
    col()
        .children([
            el().key("before").focusable(true).size(40.0, 20.0),
            col()
                .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                })
                .child(tree),
            el().key("after").focusable(true).size(40.0, 20.0),
            el().key("succeed")
                .role("button")
                .label("Succeed")
                .size(20.0, 10.0)
                .on_press_tx(|s: &mut App, tx: &mut Tx| end_load(s, true, tx)),
            el().key("fail")
                .role("button")
                .label("Fail")
                .size(20.0, 10.0)
                .on_press_tx(|s: &mut App, tx: &mut Tx| end_load(s, false, tx)),
            el().key("unload")
                .role("button")
                .label("Unload")
                .size(20.0, 10.0)
                .on_press(|s: &mut App| {
                    let remote = s.files.nodes.get_mut("Remote").unwrap();
                    remote.kind = Kind::Unloaded;
                    for child in std::mem::take(&mut remote.children) {
                        s.files.nodes.remove(&child);
                    }
                }),
            el().key("collapse")
                .role("button")
                .label("Collapse")
                .size(20.0, 10.0)
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    sidebar().apply(s, Input::Collapse("Vegetables".into()), tx);
                }),
        ])
        .children([
            el().key("actions")
                .label(s.actions.to_string())
                .size(10.0, 10.0),
            el().key("app-keys")
                .label(s.app_keys.to_string())
                .size(10.0, 10.0),
            el().key("loads")
                .label(s.loads.len().to_string())
                .size(10.0, 10.0),
        ])
}

fn items(files: &Files, expanded: &[String], names: &[String]) -> Vec<ExpectedTreeItem> {
    names
        .iter()
        .map(|name| {
            let node = &files.nodes[name];
            let item = match node.kind {
                Kind::Leaf => ExpectedTreeItem::leaf(name),
                Kind::Branch | Kind::Unloaded => ExpectedTreeItem::branch(
                    name,
                    expanded.contains(name),
                    items(files, expanded, &node.children),
                ),
            };
            if node.disabled { item.disabled() } else { item }
        })
        .collect()
}

fn food() -> Parsed {
    parse(SPEC)
}

fn food_with_an_empty_folder() -> Parsed {
    let mut parsed = parse(&SPEC.replace("\n    Almond\n    Cashew", ""));
    parsed.files.nodes.get_mut("Tree nuts").unwrap().kind = Kind::Branch;
    parsed
}

fn tree_pattern(fixture: fn() -> Parsed, rtl: bool) -> TreePattern {
    let Parsed { files, expanded } = fixture();
    TreePattern {
        tree_key: "food".into(),
        name: "Food".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: items(&files, &expanded, &files.roots),
        selection: ExpectedTreeSelection::None,
        rtl,
        expand_on_press: true,
        announces_disclosure: true,
        indicator_prefix: "chevron/".into(),
        lazy: Some(LazyBranch {
            name: "Remote".into(),
            succeed_key: "succeed".into(),
            fail_key: "fail".into(),
            loads_key: "loads".into(),
            unload_key: "unload".into(),
            children: LAZY.map(str::to_owned).to_vec(),
        }),
        app_collapse: Some(AppCollapse {
            button_key: "collapse".into(),
            collapses: "Vegetables".into(),
        }),
        actions_key: "actions".into(),
        app_keys_key: "app-keys".into(),
    }
}

fn pattern(fixture: fn() -> Parsed, rtl: bool) -> Pattern {
    Pattern::CheckboxTree(Box::new(CheckboxTreePattern {
        tree: tree_pattern(fixture, rtl),
        checked: CHECKED.map(str::to_owned).to_vec(),
        checkbox_prefix: "box/".into(),
        marks: CheckboxMarks {
            checked: "x".into(),
            mixed: "-".into(),
            unchecked: " ".into(),
        },
    }))
}

fn app(fixture: fn() -> Parsed, dir: LayoutDirection, height: f32) -> Runtime<App> {
    let Parsed { files, expanded } = fixture();
    let tree = Pure::none()
        .with_expanded(expanded)
        .with_checkboxes(CHECKED.map(str::to_owned));
    let state = App {
        files,
        sidebar: tree.into(),
        dir,
        height,
        loads: Vec::new(),
        actions: 0,
        app_keys: 0,
        shown_keys: Cell::new(0),
    };
    let mut rt = Runtime::new(state, view, (320.0, 700.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx: &mut Tx| {
        let counted = s.app_keys != s.shown_keys.get();
        sidebar().poll(s, now, tx) || counted
    });
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn passes(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Ok(report) => report,
        other => panic!("expected every check to pass, got {other:?}"),
    }
}

#[test]
fn a_checkbox_tree_passes() {
    let mut rt = app(food, LayoutDirection::LeftToRight, 400.0);
    let report = passes(check_pattern(&mut rt, pattern(food, false)));
    assert!(report.assertions > 500, "{} assertions", report.assertions);
    assert_eq!(
        rt.state.sidebar.tree().checked(&rt.state.files),
        ["Bitter melon", "Kale", "Chard", "Doc 2"],
        "what the check left checked"
    );
}

#[test]
fn a_checkbox_tree_passes_right_to_left_in_a_view_shorter_than_its_rows() {
    let mut rt = app(food, LayoutDirection::RightToLeft, 100.0);
    passes(check_pattern(&mut rt, pattern(food, true)));
}

#[test]
fn a_checkbox_tree_with_an_empty_folder_passes() {
    let mut rt = app(
        food_with_an_empty_folder,
        LayoutDirection::LeftToRight,
        400.0,
    );
    passes(check_pattern(
        &mut rt,
        pattern(food_with_an_empty_folder, false),
    ));
}

#[test]
fn a_tree_pattern_without_checkboxes_fails_a_tree_that_draws_them() {
    let mut rt = app(food, LayoutDirection::LeftToRight, 400.0);
    let p = Pattern::Tree(Box::new(tree_pattern(food, false)));
    match check_pattern(&mut rt, p) {
        Err(PatternError::Assertion { step, .. }) => {
            assert_eq!(step, "start: Fruits: checkbox");
        }
        other => panic!("expected an assertion to fail, got {other:?}"),
    }
}
