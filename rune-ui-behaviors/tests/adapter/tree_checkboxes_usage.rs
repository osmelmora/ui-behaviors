use crate::common;

use common::drive::{FRAME, center, click, focused, plain, space, states};
use common::tree::{Files, Parsed, parse};
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{RowHeight, Tree, TreeState, lens};
use ui_behaviors::Tree as Pure;
use ui_behaviors::tree::Input;
use ui_behaviors::{Coverage, LayoutDirection};

const FOOD: &str = "
Fruits+
  Apple
  Banana
  !Bitter melon
Vegetables+
  Leafy+
    Kale
    Chard
  Roots
    Beet
Nuts
  Peanut
";

struct App {
    files: Files,
    sidebar: TreeState<String>,
    actions: usize,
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
            .child(
                r.checkbox(
                    el().key(format!("box/{}", r.key))
                        .size(16.0, 16.0)
                        .child(text(mark)),
                ),
            )
            .child(text(r.label.to_string()))
    })
    .on_action(|s: &mut App, _, _| s.actions += 1)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let tree = sidebar().view(
        s,
        cx,
        col().size(240.0, 300.0),
        "Food",
        LayoutDirection::LeftToRight,
    );
    col().children([el().key("before").focusable(true).size(40.0, 20.0), tree])
}

fn app(tree: Pure<String>) -> Runtime<App> {
    let Parsed { files, expanded } = parse(FOOD);
    let state = App {
        files,
        sidebar: tree.with_expanded(expanded).into(),
        actions: 0,
    };
    let mut rt = Runtime::new(state, view, (320.0, 400.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx: &mut Tx| sidebar().poll(s, now, tx));
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn checkable(checked: &[&str]) -> Runtime<App> {
    app(Pure::none().with_checkboxes(checked.iter().map(|k| (*k).to_owned())))
}

fn row(rt: &Runtime<App>, name: &str) -> Value {
    let tree = rt.accessibility_json();
    let host = common::drive::find(&tree, "food")
        .expect("the tree")
        .clone();
    host["children"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("a row named {name}"))
        .clone()
}

fn checked_state(rt: &Runtime<App>, name: &str) -> Vec<String> {
    let row = row(rt, name);
    states(&row)
        .into_iter()
        .filter(|s| ["checked", "unchecked", "mixed"].contains(s))
        .map(str::to_owned)
        .collect()
}

fn tab_in(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(rt, Key::Tab);
}

#[test]
fn every_row_reads_checked_unchecked_or_mixed() {
    let rt = checkable(&["Leafy"]);
    for (name, expected) in [
        ("Fruits", "unchecked"),
        ("Apple", "unchecked"),
        ("Vegetables", "mixed"),
        ("Leafy", "checked"),
        ("Kale", "checked"),
        ("Chard", "checked"),
        ("Roots", "unchecked"),
        ("Nuts", "unchecked"),
    ] {
        assert_eq!(checked_state(&rt, name), [expected], "{name}");
    }
}

#[test]
fn space_checks_the_active_row_and_every_enabled_leaf_under_it() {
    let mut rt = checkable(&[]);
    tab_in(&mut rt);
    space(&mut rt);
    assert_eq!(
        checked_state(&rt, "Fruits"),
        ["mixed"],
        "Bitter melon is disabled"
    );
    assert_eq!(checked_state(&rt, "Apple"), ["checked"]);
    assert_eq!(checked_state(&rt, "Banana"), ["checked"]);
    assert_eq!(checked_state(&rt, "Bitter melon"), ["unchecked"]);
    assert_eq!(
        rt.state.sidebar.tree().checked(&rt.state.files),
        ["Apple", "Banana"]
    );
    space(&mut rt);
    assert_eq!(checked_state(&rt, "Fruits"), ["unchecked"]);
    assert_eq!(rt.state.actions, 0);
}

#[test]
fn checking_a_collapsed_branch_checks_its_hidden_leaf() {
    let mut rt = checkable(&[]);
    rt.update(|s, tx| {
        sidebar().apply(s, Input::Check("Nuts".into()), tx);
    });
    rt.frame(FRAME);
    assert_eq!(checked_state(&rt, "Nuts"), ["checked"]);
    assert_eq!(rt.state.sidebar.tree().checked(&rt.state.files), ["Peanut"]);
}

#[test]
fn a_press_on_the_checkbox_checks_and_focuses_without_selecting_or_acting() {
    let mut rt = app(Pure::single(false).with_checkboxes(Vec::<String>::new()));
    click(&mut rt, "box/Kale");
    rt.frame(FRAME);
    assert_eq!(checked_state(&rt, "Kale"), ["checked"]);
    assert_eq!(checked_state(&rt, "Leafy"), ["mixed"]);
    assert_eq!(focused(&rt), "food");
    assert_eq!(rt.state.actions, 0);
    assert!(
        !states(&row(&rt, "Kale")).contains(&"selected"),
        "the checkbox selects nothing"
    );
    let tree = rt.accessibility_json();
    let host = common::drive::find(&tree, "food").unwrap();
    assert_eq!(host["activeDescendant"], "food/row/Kale");
}

#[test]
fn without_checkboxes_rows_read_no_checked_state_and_a_box_press_is_the_rows() {
    let mut rt = app(Pure::single(false));
    assert_eq!(checked_state(&rt, "Kale"), Vec::<String>::new());
    let at = center(&rt, "box/Kale");
    rt.pointer_move(at.0, at.1);
    rt.frame(FRAME);
    rt.pointer_down(at.0, at.1);
    rt.pointer_up(at.0, at.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(states(&row(&rt, "Kale")).contains(&"selected"));
    assert_eq!(rt.state.actions, 1);
    assert_eq!(checked_state(&rt, "Kale"), Vec::<String>::new());
}

#[test]
fn the_app_sets_the_checked_keys_and_reads_the_checked_leaves() {
    let mut rt = checkable(&["Apple"]);
    rt.update(|s, tx| {
        sidebar().apply(s, Input::SetChecked(vec!["Vegetables".into()]), tx);
    });
    rt.frame(FRAME);
    assert_eq!(checked_state(&rt, "Apple"), ["unchecked"]);
    assert_eq!(checked_state(&rt, "Vegetables"), ["checked"]);
    assert_eq!(
        rt.state.sidebar.tree().checked(&rt.state.files),
        ["Kale", "Chard", "Beet"]
    );
}
