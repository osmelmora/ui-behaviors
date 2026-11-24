mod common;

use std::cell::Cell;
use std::collections::HashSet;

use behaviors::tree::{Announce, Input, Kind, LoadRequest, PressedBy};
use behaviors::{KeyName, KeyPress, LayoutDirection, Tree as Pure};
use behaviors_rune::testing::{
    AppCollapse, ExpectedTreeItem, ExpectedTreeSelection, LazyBranch, MissingSemantics, Pattern,
    PatternError, PatternReport, TreePattern, UnsupportedProperty, check_pattern,
};
use behaviors_rune::{RowHeight, Tree, TreeState, lens};
use common::drive::FRAME;
use common::tree::{Files, Parsed, parse};
use rune::{Cx, El, Env, Key, KeyEvent, LiveRegion, Runtime, ScrollSpec, Tx, col, el, text};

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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Break {
    #[default]
    Nothing,
    NoPoll,
    NextRowAfterCollapse,
    OkWithoutChildren,
    StepsIntoEveryLanding,
}

#[derive(Clone, Copy)]
struct Fx {
    says: bool,
    dir: LayoutDirection,
    broken: Break,
    /// The tree's height: 400 shows every row, 100 shows five.
    height: f32,
}

struct App {
    files: Files,
    sidebar: TreeState<String>,
    fx: Fx,
    loads: Vec<LoadRequest<String>>,
    actions: usize,
    app_keys: usize,
    shown_keys: Cell<usize>,
}

fn sidebar(fx: Fx) -> Tree<App, Files> {
    Tree::new(
        "food",
        lens!(App => files, sidebar),
        RowHeight::fixed(20.0).unwrap(),
    )
    .row(|_, r| {
        rune::row()
            .pl(12.0 * (r.level - 1) as f32)
            .child(r.indicator(el().key(format!("chevron/{}", r.key)).size(16.0, 16.0)))
            .child(text(r.label.to_string()))
    })
    .on_load(|s: &mut App, load, _| s.loads.push(load))
    .on_action(|s: &mut App, _, _| s.actions += 1)
    .announce_disclosure(fx.says)
}

fn end_load(s: &mut App, ok: bool, tx: &mut Tx) {
    let Some(load) = s.loads.last().cloned() else {
        return;
    };
    let listed = if s.fx.broken == Break::OkWithoutChildren {
        Vec::new()
    } else {
        LAZY.map(str::to_owned).to_vec()
    };
    let result: Result<Vec<String>, ()> = if ok { Ok(listed) } else { Err(()) };
    sidebar(s.fx).complete_load(
        s,
        load.id,
        result,
        |s: &mut App, key: &String, children: Vec<String>| {
            if !children.is_empty() {
                s.files.list(key, &children);
            }
        },
        tx,
    );
    if ok && s.fx.broken == Break::StepsIntoEveryLanding {
        sidebar(s.fx).apply(s, Input::Reveal(LAZY[0].to_owned()), tx);
    }
}

fn counters(actions: usize, app_keys: usize, loads: usize) -> [El; 3] {
    [
        el().key("actions")
            .label(actions.to_string())
            .size(10.0, 10.0),
        el().key("app-keys")
            .label(app_keys.to_string())
            .size(10.0, 10.0),
        el().key("loads").label(loads.to_string()).size(10.0, 10.0),
    ]
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    s.shown_keys.set(s.app_keys);
    let tree = sidebar(s.fx).view(s, cx, col().size(240.0, s.fx.height), "Food", s.fx.dir);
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
                    let fx = s.fx;
                    sidebar(fx).apply(s, Input::Collapse("Vegetables".into()), tx);
                    if fx.broken == Break::NextRowAfterCollapse {
                        sidebar(fx).apply(s, Input::Reveal("Locked".into()), tx);
                    }
                }),
        ])
        .children(counters(s.actions, s.app_keys, s.loads.len()))
}

fn pattern(selection: ExpectedTreeSelection, rtl: bool, expand_on_press: bool) -> TreePattern {
    let Parsed { files, expanded } = parse(SPEC);
    TreePattern {
        tree_key: "food".into(),
        name: "Food".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: items(&files, &expanded, &files.roots),
        selection,
        rtl,
        expand_on_press,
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

fn app(tree: Pure<String>, fx: Fx) -> Runtime<App> {
    let Parsed { files, expanded } = parse(SPEC);
    let state = App {
        files,
        sidebar: tree.with_expanded(expanded).into(),
        fx,
        loads: Vec::new(),
        actions: 0,
        app_keys: 0,
        shown_keys: Cell::new(0),
    };
    let mut rt = Runtime::new(state, view, (320.0, 700.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx: &mut Tx| {
        let counted = s.app_keys != s.shown_keys.get();
        let tree = s.fx.broken != Break::NoPoll && sidebar(s.fx).poll(s, now, tx);
        counted || tree
    });
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

const FX: Fx = Fx {
    says: true,
    dir: LayoutDirection::LeftToRight,
    broken: Break::Nothing,
    height: 400.0,
};

const SHORT: f32 = 100.0;

fn report(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected the unsupported list, got {other:?}"),
    }
}

fn sibling_gaps(report: &PatternReport) -> Vec<(String, String)> {
    report
        .unsupported
        .iter()
        .filter(|u| u.semantics == MissingSemantics::SiblingPosition)
        .map(|u| (u.node_key.clone().unwrap_or_default(), u.expected.clone()))
        .collect()
}

fn semantics(report: &PatternReport) -> Vec<MissingSemantics> {
    let mut kinds: Vec<MissingSemantics> = Vec::new();
    for u in &report.unsupported {
        if !kinds.contains(&u.semantics) {
            kinds.push(u.semantics);
        }
    }
    kinds
}

fn passes(
    selection: ExpectedTreeSelection,
    tree: Pure<String>,
    fx: Fx,
    expand_on_press: bool,
) -> PatternReport {
    let mut rt = app(tree, fx);
    let rtl = fx.dir == LayoutDirection::RightToLeft;
    let mut p = pattern(selection, rtl, expand_on_press);
    p.announces_disclosure = fx.says;
    report(check_pattern(&mut rt, Pattern::Tree(Box::new(p))))
}

fn expected_gaps() -> Vec<(String, String)> {
    [
        ("Fruits", "1 of 6"),
        ("Apple", "1 of 3"),
        ("Banana", "2 of 3"),
        ("Bitter melon", "3 of 3"),
        ("Nuts", "2 of 6"),
        ("Vegetables", "3 of 6"),
        ("Leafy", "1 of 2"),
        ("Kale", "1 of 2"),
        ("Chard", "2 of 2"),
        ("Roots", "2 of 2"),
        ("Locked", "4 of 6"),
        ("Remote", "5 of 6"),
        ("Zucchini", "6 of 6"),
        ("Tree nuts", "1 of 2"),
        ("Almond", "1 of 2"),
        ("Cashew", "2 of 2"),
        ("Peanut", "2 of 2"),
        ("Doc 1", "1 of 2"),
        ("Doc 2", "2 of 2"),
    ]
    .iter()
    .map(|(k, e)| (format!("food/row/{k}"), (*e).to_owned()))
    .collect()
}

fn assert_gaps(report: &PatternReport) {
    let mut seen = sibling_gaps(report);
    let mut want = expected_gaps();
    seen.sort();
    want.sort();
    assert_eq!(seen, want);
}

#[test]
fn single_manual_left_to_right() {
    let report = passes(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        Pure::single(false),
        FX,
        true,
    );
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
    assert_gaps(&report);
    assert!(report.assertions > 500, "{} assertions", report.assertions);
}

#[test]
fn single_automatic_right_to_left() {
    let fx = Fx {
        dir: LayoutDirection::RightToLeft,
        ..FX
    };
    let report = passes(
        ExpectedTreeSelection::Single {
            follows_focus: true,
        },
        Pure::single(true),
        fx,
        true,
    );
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
    assert_gaps(&report);
}

#[test]
fn multiple() {
    let report = passes(ExpectedTreeSelection::Multiple, Pure::multiple(), FX, true);
    assert_eq!(
        semantics(&report),
        [
            MissingSemantics::Multiselectable,
            MissingSemantics::SiblingPosition
        ]
    );
    assert!(report.unsupported.contains(&UnsupportedProperty {
        node_key: Some("food".into()),
        semantics: MissingSemantics::Multiselectable,
        expected: "true".into(),
    }));
    assert_gaps(&report);
}

#[test]
fn none() {
    let report = passes(ExpectedTreeSelection::None, Pure::none(), FX, true);
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
    assert_gaps(&report);
}

#[test]
fn expand_on_press_off() {
    let report = passes(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        Pure::single(false).with_expand_on_press(false),
        FX,
        false,
    );
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
}

#[test]
fn without_disclosure_words() {
    let fx = Fx { says: false, ..FX };
    let report = passes(ExpectedTreeSelection::Multiple, Pure::multiple(), fx, true);
    assert_eq!(
        semantics(&report),
        [
            MissingSemantics::Multiselectable,
            MissingSemantics::SiblingPosition
        ]
    );
}

#[test]
fn a_tree_taller_than_its_view_passes_in_every_selection_mode() {
    let fx = Fx {
        height: SHORT,
        ..FX
    };
    for (selection, tree) in [
        (
            ExpectedTreeSelection::Single {
                follows_focus: false,
            },
            Pure::single(false),
        ),
        (
            ExpectedTreeSelection::Single {
                follows_focus: true,
            },
            Pure::single(true),
        ),
        (ExpectedTreeSelection::Multiple, Pure::multiple()),
        (ExpectedTreeSelection::None, Pure::none()),
    ] {
        let report = passes(selection, tree, fx, true);
        assert!(
            semantics(&report).contains(&MissingSemantics::SiblingPosition),
            "{selection:?}"
        );
    }
}

fn fails_at(result: Result<PatternReport, PatternError>) -> String {
    match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected an assertion to fail, got {other:?}"),
    }
}

fn broken(broken: Break, tree: Pure<String>, p: impl FnOnce(&mut TreePattern)) -> String {
    let fx = Fx { broken, ..FX };
    let mut rt = app(tree, fx);
    let mut pattern = pattern(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        false,
        true,
    );
    p(&mut pattern);
    fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(pattern))))
}

/// The host forgets the active row itself when focus leaves, so re-entry no longer needs the
/// tree's poll, and nothing in the check does. The poll still expires a typeahead query and
/// keeps a row the app's data hid recovered, which the check doesn't reach yet.
#[test]
fn an_app_that_forgets_poll_still_passes_the_check() {
    let fx = Fx {
        broken: Break::NoPoll,
        ..FX
    };
    let mut rt = app(Pure::single(false), fx);
    let pattern = pattern(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        false,
        true,
    );
    match check_pattern(&mut rt, Pattern::Tree(Box::new(pattern))) {
        Err(PatternError::UnsupportedSemantics(report)) => assert!(
            report
                .unsupported
                .iter()
                .all(|u| u.semantics == MissingSemantics::SiblingPosition),
            "{report:?}"
        ),
        other => panic!("expected only sibling position to be missing: {other:?}"),
    }
}

#[test]
fn an_app_that_steps_into_a_load_landing_while_focus_is_elsewhere_fails() {
    let step = broken(Break::StepsIntoEveryLanding, Pure::single(false), |_| {});
    assert_eq!(
        step,
        "lazy: the load lands while focus is elsewhere and takes no focus: focus and its ring"
    );
}

#[test]
fn a_collapse_that_moves_focus_to_an_unrelated_row_fails() {
    let step = broken(Break::NextRowAfterCollapse, Pure::single(false), |_| {});
    assert!(step.starts_with("collapse_with_focus_inside"), "{step}");
    assert!(step.ends_with("the active row"), "{step}");
}

#[test]
fn a_loader_reporting_ok_without_children_fails_lazy() {
    let step = broken(Break::OkWithoutChildren, Pure::single(false), |_| {});
    assert!(step.starts_with("lazy: the load lands"), "{step}");
}

#[test]
fn a_tree_without_expand_on_press_fails_a_pattern_expecting_it() {
    let step = broken(
        Break::Nothing,
        Pure::single(false).with_expand_on_press(false),
        |_| {},
    );
    assert!(
        step.starts_with("selection_by_key: Enter on a branch"),
        "{step}"
    );
}

#[test]
fn a_tree_that_never_says_expanded_fails_a_pattern_expecting_the_words() {
    let fx = Fx { says: false, ..FX };
    let mut rt = app(Pure::single(false), fx);
    let p = pattern(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        false,
        true,
    );
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(step, "right_and_left: Right expands: what was said");
}

#[derive(Default)]
struct Plain {
    files: Files,
    tree: Pure<String>,
    star_passes: bool,
    selects_disabled: bool,
    sibling_numbers: bool,
    leaves_out: Option<&'static str>,
    height: f32,
    disabled_marked_selected: HashSet<String>,
    actions: usize,
    app_keys: usize,
    shown_keys: Cell<usize>,
}

fn press(ev: &KeyEvent, now: f64) -> Option<KeyPress<'_>> {
    let key = match &ev.key {
        Key::Up => KeyName::Up,
        Key::Down => KeyName::Down,
        Key::Left => KeyName::Left,
        Key::Right => KeyName::Right,
        Key::Home => KeyName::Home,
        Key::End => KeyName::End,
        Key::PageUp => KeyName::PageUp,
        Key::PageDown => KeyName::PageDown,
        Key::Enter => KeyName::Enter,
        Key::Escape => KeyName::Escape,
        Key::Tab => KeyName::Tab,
        Key::Text(t) if t == " " => KeyName::Space,
        Key::Text(t) => KeyName::Text(t),
        Key::Command(c) => KeyName::Shortcut(*c),
        _ => return None,
    };
    let mods = behaviors::Mods {
        shift: ev.mods.shift,
        primary: ev.mods.cmd,
        alt: ev.mods.alt,
    };
    Some(KeyPress {
        key,
        mods,
        repeat: false,
        now,
    })
}

fn carry(s: &mut Plain, out: behaviors::tree::Outcome<String>, tx: &mut Tx) {
    if out.focus {
        tx.focus("plain", false);
    }
    if let Some(key) = &out.reveal {
        tx.scroll_into_view_in("plain", format!("plain/{key}"));
    }
    let words: Vec<String> = out
        .announce
        .iter()
        .filter_map(|a| match a {
            Announce::SelectedCount(n) => Some(format!("{n} selected")),
            _ => None,
        })
        .collect();
    if !words.is_empty() {
        tx.announce(words.join(". "), LiveRegion::Polite);
    }
    if out.action.is_some() {
        s.actions += 1;
    }
}

fn plain_key(s: &mut Plain, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(p) = press(ev, tx.clock()) else {
        return false;
    };
    let rows = s.tree.rows(&s.files);
    let active = rows.active().and_then(|i| rows.get(i)).cloned();
    if s.selects_disabled
        && p.key == KeyName::Space
        && let Some(row) = active.filter(|r| r.disabled())
    {
        s.disabled_marked_selected.insert(row.key().clone());
        return true;
    }
    let out = s.tree.on_key(&s.files, &p, LayoutDirection::LeftToRight);
    let handled = out.handled;
    carry(s, out, tx);
    handled && !(s.star_passes && p.key == KeyName::Text("*"))
}

fn plain_apply(s: &mut Plain, input: Input<String>, tx: &mut Tx) {
    let out = s.tree.apply(&s.files, input);
    carry(s, out, tx);
}

fn plain_view(s: &Plain, _: &mut Cx<Plain>) -> El {
    s.shown_keys.set(s.app_keys);
    let rows = s.tree.rows(&s.files);
    let active = rows
        .active()
        .and_then(|i| rows.get(i))
        .map(|r| format!("plain/{}", r.key()));
    let count = rows.len();
    let shown = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| s.leaves_out != Some(r.key().as_str()));
    let items = shown.map(|(i, r)| {
        let key = r.key().clone();
        let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
        let mut item = el()
            .key(format!("plain/{key}"))
            .role("treeitem")
            .label(key.clone())
            .level(r.level())
            .w_full()
            .h(20.0)
            .focus_selected(r.selected() || s.disabled_marked_selected.contains(&key))
            .on_press_tx(move |s: &mut Plain, tx: &mut Tx| {
                plain_apply(
                    s,
                    Input::Press {
                        key: k1.clone(),
                        by: PressedBy::Assistive,
                    },
                    tx,
                )
            })
            .child(
                rune::row()
                    .w_full()
                    .h(20.0)
                    .a11y_hidden()
                    .on_press_tx(move |s: &mut Plain, tx: &mut Tx| {
                        let mods = behaviors::Mods {
                            shift: tx.mods().shift,
                            primary: tx.mods().cmd,
                            alt: tx.mods().alt,
                        };
                        plain_apply(
                            s,
                            Input::Press {
                                key: k2.clone(),
                                by: PressedBy::Pointer(mods),
                            },
                            tx,
                        )
                    })
                    .child(
                        el().key(format!("plain-chevron/{key}"))
                            .size(16.0, 16.0)
                            .on_press_tx(move |s: &mut Plain, tx: &mut Tx| {
                                let deep = tx.mods().alt;
                                plain_apply(
                                    s,
                                    Input::Disclose {
                                        key: k3.clone(),
                                        deep,
                                    },
                                    tx,
                                )
                            }),
                    )
                    .child(text(key.clone())),
            );
        if let Some(open) = r.disclosure().expanded() {
            item = item.expanded(open);
        }
        if r.disabled() {
            item = item.disabled(true);
        }
        if s.sibling_numbers {
            item.position_in_set(r.position(), r.set_size())
        } else {
            item.position_in_set(i + 1, count)
        }
    });
    let mut host = col()
        .key("plain")
        .role("tree")
        .label("Food")
        .focusable(true)
        .focus_group()
        .size(240.0, s.height)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_key(plain_key)
        .child(col().w_full().instant_changes().children(items));
    if let Some(key) = active {
        host = host.active_descendant(key);
    }
    col()
        .children([
            el().key("before").focusable(true).size(40.0, 20.0),
            col()
                .on_key(|s: &mut Plain, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                })
                .child(host),
            el().key("after").focusable(true).size(40.0, 20.0),
        ])
        .children(counters(s.actions, s.app_keys, 0))
}

fn plain(spec: &str, setup: impl FnOnce(&mut Plain)) -> (Runtime<Plain>, TreePattern) {
    let Parsed { files, expanded } = parse(spec);
    let items = items(&files, &expanded, &files.roots);
    let mut s = Plain {
        files,
        tree: Pure::single(false).with_expanded(expanded),
        height: 400.0,
        ..Plain::default()
    };
    setup(&mut s);
    let mut rt = Runtime::new(s, plain_view, (320.0, 700.0), Env::default());
    rt.poll = Some(|s: &mut Plain, now, tx: &mut Tx| {
        let mut changed = s.tree.tick(now) || s.app_keys != s.shown_keys.get();
        changed |= if tx.focused() == Some("plain") {
            s.tree.settle(&s.files)
        } else {
            s.tree.focus_left()
        };
        changed
    });
    rt.frame(0.0);
    rt.frame(FRAME);
    let mut p = pattern(
        ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        false,
        true,
    );
    p.tree_key = "plain".into();
    p.items = items;
    p.indicator_prefix = "plain-chevron/".into();
    p.announces_disclosure = false;
    p.lazy = None;
    p.app_collapse = None;
    (rt, p)
}

fn eager() -> String {
    SPEC.replace("Remote?\n", "")
}

#[test]
fn the_hand_built_tree_passes_until_its_fault() {
    let (mut rt, p) = plain(&eager(), |_| {});
    let report = report(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
}

#[test]
fn the_hand_built_tree_passes_in_a_view_shorter_than_its_rows() {
    let (mut rt, p) = plain(&eager(), |s| s.height = SHORT);
    let report = report(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(semantics(&report), [MissingSemantics::SiblingPosition]);
}

#[test]
fn a_tree_that_leaves_out_its_last_row_fails() {
    let (mut rt, p) = plain(&eager(), |s| s.leaves_out = Some("Zucchini"));
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(
        step,
        "start: Locked, the last row mounted, reaches the bottom of the view"
    );
}

#[test]
fn a_tree_that_leaves_out_a_row_between_two_fails() {
    let (mut rt, p) = plain(&eager(), |s| s.leaves_out = Some("Kale"));
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(step, "start: the tree's rows, in order");
}

#[test]
fn a_plain_rune_tree_that_leaves_star_unconsumed_fails_at_star() {
    let (mut rt, p) = plain(&eager(), |s| s.star_passes = true);
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(
        step,
        "star: `*` expands the siblings, moves nothing, is consumed: app-keys"
    );
}

#[test]
fn a_tree_that_selects_a_disabled_row_fails() {
    let (mut rt, p) = plain(&eager(), |s| s.selects_disabled = true);
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert_eq!(
        step,
        "disabled: Space on a disabled row selects and runs nothing: Locked: selected"
    );
}

/// Since anomalyco/rune#533, each row keeps its own set size, so rows numbered among their
/// siblings read right, and nothing is left unsupported.
#[test]
fn a_tree_whose_rows_count_among_their_siblings_passes_in_full() {
    let (mut rt, p) = plain(&eager(), |s| s.sibling_numbers = true);
    match check_pattern(&mut rt, Pattern::Tree(Box::new(p))) {
        Ok(report) => assert_eq!(report.unsupported, vec![]),
        other => panic!("expected a full pass: {other:?}"),
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_multiple_tree_that_ignores_macos_control_a_fails() {
    let (mut rt, mut p) = plain(&eager(), |s| {
        s.tree = Pure::multiple().with_expanded(parse(&eager()).expanded);
    });
    p.selection = ExpectedTreeSelection::Multiple;
    let step = fails_at(check_pattern(&mut rt, Pattern::Tree(Box::new(p))));
    assert!(
        step.starts_with("selection_by_key: Control+A selects every row"),
        "the hand-built tree reads Control+A as typeahead: {step}"
    );
}
