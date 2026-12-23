use crate::common;

use std::time::{Duration, Instant};

use common::drive::{FRAME, SHIFT, center, find, focused, key, plain, typed};
use common::tree::{App, Config, active_descendant, sidebar};
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime, Tx};
use ui_behaviors::tree::{Input, Kind};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Tree as Pure};

const FOLDERS: usize = 100;
const FILES: usize = 100;
const VISIBLE: usize = FOLDERS * (FILES + 1);
const CMD: Mods = Mods {
    shift: false,
    ctrl: !cfg!(target_os = "macos"),
    alt: false,
    cmd: true,
    logo: cfg!(target_os = "macos"),
};

fn folder(f: usize) -> String {
    format!("Folder {f:02}")
}

fn file(f: usize, i: usize) -> String {
    if (f, i) == (60, 50) {
        "Rhubarb".to_owned()
    } else {
        format!("File {f:02}.{i:02}")
    }
}

fn big() -> Runtime<App> {
    let cfg = Config {
        rows_in_view: 10,
        ..Config::default()
    };
    let open = (0..FOLDERS).map(folder);
    let mut rt = common::tree::app("", Pure::multiple().with_expanded(open), cfg);
    rt.update(|s, _| {
        for f in 0..FOLDERS {
            s.files.add(None, &folder(f), Kind::Branch);
            for i in 0..FILES {
                s.files.add(Some(&folder(f)), &file(f, i), Kind::Leaf);
            }
        }
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt
}

fn tree_items(v: &Value, out: &mut usize) {
    if v["role"] == "tree-item" {
        *out += 1;
    }
    for c in v["children"].as_array().into_iter().flatten() {
        tree_items(c, out);
    }
}

fn selected(rt: &Runtime<App>) -> usize {
    rt.state.sidebar.tree().selected(&rt.state.files).len()
}

fn assert_focused_and_mounted(rt: &mut Runtime<App>, step: &str, expect: &str) {
    let mut tree = rt.accessibility_json();
    for _ in 0..12 {
        rt.frame(FRAME);
        let next = rt.accessibility_json();
        if next == tree {
            break;
        }
        tree = next;
    }
    assert_eq!(
        focused(rt),
        "sidebar(ring)",
        "{step}: focus stays on the tree"
    );
    let host = find(&tree, "sidebar").expect("the tree");
    let ad = host["activeDescendant"]
        .as_str()
        .expect("an active descendant");
    let mut named = 0;
    fn count(v: &Value, key: &str, n: &mut usize) {
        if v["key"] == key {
            *n += 1;
        }
        for c in v["children"].as_array().into_iter().flatten() {
            count(c, key, n);
        }
    }
    count(host, ad, &mut named);
    assert_eq!(named, 1, "{step}: {ad} is mounted once");
    assert_eq!(active_descendant(rt), expect, "{step}");
    let mut mounted = 0;
    tree_items(host, &mut mounted);
    assert!(mounted < 100, "{step}: {mounted} rows mounted");
}

#[test]
fn a_ten_thousand_row_tree_stays_usable() {
    let mut rt = big();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(&mut rt, Key::Tab);
    assert_focused_and_mounted(&mut rt, "Tab", "Folder 00");
    plain(&mut rt, Key::Down);
    assert_focused_and_mounted(&mut rt, "Down", "File 00.00");
    plain(&mut rt, Key::End);
    assert_focused_and_mounted(&mut rt, "End", "File 99.99");
    rt.frame(1.5);
    typed(&mut rt, "r");
    assert_focused_and_mounted(&mut rt, "typing r wraps to the one Rhubarb", "Rhubarb");
    plain(&mut rt, Key::Left);
    assert_focused_and_mounted(&mut rt, "Left goes to its folder, 51 rows up", "Folder 60");
    plain(&mut rt, Key::Left);
    assert_focused_and_mounted(&mut rt, "Left collapses it", "Folder 60");
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_focused_and_mounted(
        &mut rt,
        "Right, Right: back into its first file",
        "File 60.00",
    );
    key(&mut rt, Key::Down, SHIFT);
    key(&mut rt, Key::Down, SHIFT);
    assert_focused_and_mounted(&mut rt, "Shift+Down twice", "File 60.02");
    assert_eq!(selected(&rt), 3);
    key(&mut rt, Key::Command('a'), CMD);
    assert_focused_and_mounted(&mut rt, "⌘A", "File 60.02");
    assert_eq!(selected(&rt), VISIBLE);
    key(&mut rt, Key::Command('a'), CMD);
    assert_eq!(selected(&rt), 0, "⌘A again: none");
    key(&mut rt, Key::Text("*".into()), Mods::default());
    assert_focused_and_mounted(&mut rt, "`*` on a file: nothing to open", "File 60.02");
    rt.update(|s, tx| {
        sidebar(s.cfg).apply(s, Input::Collapse(folder(60)), tx);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_focused_and_mounted(
        &mut rt,
        "the app collapses the active row's folder",
        "Folder 60",
    );
    let (x, y) = center(&rt, "sidebar");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.wheel(x, y, -4000.0);
    for _ in 0..20 {
        rt.frame(FRAME);
    }
    assert_focused_and_mounted(&mut rt, "a wheel scrolls the active row away", "Folder 60");
    plain(&mut rt, Key::Down);
    assert_focused_and_mounted(&mut rt, "and a key moves on from it", "Folder 61");
}

struct Reads {
    listed: usize,
    other: usize,
    took: Duration,
}

fn reads(rt: &mut Runtime<App>, input: impl FnOnce(&mut Runtime<App>)) -> Reads {
    rt.state.files.reset();
    let started = Instant::now();
    input(rt);
    let took = started.elapsed();
    Reads {
        listed: rt.state.files.children_calls.get(),
        other: rt.state.files.other_calls.get(),
        took,
    }
}

fn on_key(
    tree: &mut Pure<String>,
    files: &common::tree::Files,
    key: KeyName<'static>,
    mods: ui_behaviors::Mods,
) {
    let press = KeyPress {
        key,
        mods,
        repeat: false,
        now: 50.0,
    };
    let _ = tree.on_key(files, &press, LayoutDirection::LeftToRight);
}

#[test]
fn the_work_per_call_stays_linear_in_the_visible_rows() {
    let mut rt = big();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Down);
    let v = VISIBLE + 1;
    let mut report = Vec::new();
    let Reads {
        listed,
        other,
        took,
    } = reads(&mut rt, |rt| {
        rt.update(|_, _: &mut Tx| {});
        rt.frame(FRAME);
    });
    report.push(format!(
        "a view: {listed} children, {other} other reads, {took:?}"
    ));
    assert!(listed <= v, "a view lists each open branch once: {listed}");
    assert!(
        other <= 3 * v,
        "a view reads each row a bounded number of times: {other}"
    );
    let plain_mods = ui_behaviors::Mods::default();
    let shift = ui_behaviors::Mods {
        shift: true,
        ..plain_mods
    };
    let primary = ui_behaviors::Mods {
        primary: true,
        ..plain_mods
    };
    let mut pure = rt.state.sidebar.tree().clone();
    for (name, key, mods) in [
        ("Down", KeyName::Down, plain_mods),
        ("Left to the folder", KeyName::Left, plain_mods),
        ("Left collapsing it", KeyName::Left, plain_mods),
        ("Right expanding it", KeyName::Right, plain_mods),
        ("Right into it", KeyName::Right, plain_mods),
        ("Shift+End", KeyName::End, shift),
        ("⌘A", KeyName::Shortcut('a'), primary),
        ("Space", KeyName::Space, plain_mods),
        ("typing z", KeyName::Text("z"), plain_mods),
        ("`*`", KeyName::Text("*"), plain_mods),
    ] {
        let Reads {
            listed,
            other,
            took,
        } = reads(&mut rt, |rt| on_key(&mut pure, &rt.state.files, key, mods));
        report.push(format!(
            "{name}: {listed} children, {other} other reads, {took:?}"
        ));
        assert!(listed > 0, "{name}: the measurement saw the walk");
        assert!(listed <= 3 * v, "{name}: {listed} children calls");
        assert!(other <= 6 * v, "{name}: {other} other reads");
    }
    let Reads {
        listed,
        other,
        took,
    } = reads(&mut rt, |rt| plain(rt, Key::Down));
    report.push(format!(
        "Down through Rune, with its frames: {listed} children, {other} other reads, {took:?}"
    ));
    assert!(listed <= 4 * v && other <= 12 * v);
    on_key(&mut pure, &rt.state.files, KeyName::Home, plain_mods);
    on_key(&mut pure, &rt.state.files, KeyName::Shortcut('a'), primary);
    for f in 1..FOLDERS {
        let _ = pure.apply(&rt.state.files, Input::Collapse(folder(f)));
    }
    let hidden = (FOLDERS - 1) * FILES;
    let shown = FOLDERS + FILES + 1;
    let Reads {
        listed,
        other,
        took,
    } = reads(&mut rt, |rt| {
        on_key(&mut pure, &rt.state.files, KeyName::Space, plain_mods)
    });
    report.push(format!(
        "Space with {hidden} hidden selected rows: {listed} children, {other} other reads, \
         {took:?}"
    ));
    assert!(listed <= 3 * shown, "{listed}");
    assert!(
        other <= 6 * shown + 3 * hidden,
        "counting hidden rows is O(depth) each: {other}"
    );
    rt.update(|s, _| s.sidebar.replace(pure));
    rt.frame(FRAME);
    let Reads {
        listed,
        other,
        took,
    } = reads(&mut rt, |rt| {
        rt.update(|s, tx| {
            sidebar(s.cfg).poll(s, 100.0, tx);
        });
    });
    report.push(format!(
        "poll: {listed} children, {other} other reads, {took:?}"
    ));
    assert!(
        listed <= 1,
        "poll never walks: a top-level active row reads the top level once: {listed}"
    );
    assert!(other <= 8, "poll reads O(depth): {other}");
    for line in report {
        println!("{line}");
    }
}

fn settled(rt: &mut Runtime<App>) -> Value {
    let mut tree = rt.accessibility_json();
    for _ in 0..12 {
        rt.frame(FRAME);
        let next = rt.accessibility_json();
        if next == tree {
            break;
        }
        tree = next;
    }
    tree
}

/// The active row's key, position and set size, as assistive technology reads them.
fn place_of_active(tree: &Value) -> (String, Value, Value) {
    let host = find(tree, "sidebar").expect("the tree");
    let key = host["activeDescendant"].as_str().expect("an active row");
    let row = find(tree, key).expect("the active row is mounted");
    (
        key.to_owned(),
        row["position"].clone(),
        row["setSize"].clone(),
    )
}

#[test]
fn the_active_row_scrolled_away_keeps_its_place_among_its_siblings() {
    let mut rt = big();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    let (key, position, size) = place_of_active(&settled(&mut rt));
    assert_eq!(key, "sidebar/row/File 00.01");
    assert_eq!(
        (&position, &size),
        (&Value::from(2), &Value::from(FILES)),
        "the second of its folder's files"
    );
    let (x, y) = center(&rt, "sidebar");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.wheel(x, y, -4000.0);
    for _ in 0..20 {
        rt.frame(FRAME);
    }
    let (key, pinned, pinned_size) = place_of_active(&settled(&mut rt));
    assert_eq!(key, "sidebar/active/File 00.01", "the pinned copy");
    assert_eq!(
        (pinned, pinned_size),
        (position, size),
        "the same place among its siblings"
    );
}

/// Commits one key makes, through the frames after it.
fn commits(rt: &mut Runtime<App>, k: Key, mods: Mods) -> u64 {
    let before = rune::commit_generation();
    key(rt, k, mods);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    rune::commit_generation() - before
}

#[test]
fn keys_the_tree_takes_that_change_nothing_commit_no_view() {
    let mut rt = big();
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    plain(&mut rt, Key::Tab);
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt.check_live_only(false);
    let plain_mods = Mods::default();
    for (name, k) in [
        ("Up on the first row", Key::Up),
        ("Home on the first row", Key::Home),
        ("`*` with every sibling open", Key::Text("*".into())),
    ] {
        assert_eq!(commits(&mut rt, k, plain_mods), 0, "{name}");
    }
    assert!(
        commits(&mut rt, Key::Down, plain_mods) > 0,
        "a move still commits"
    );
    rt.check_live_only(true);
    for _ in 0..20 {
        rt.frame(FRAME);
    }
    plain(&mut rt, Key::Up);
    plain(&mut rt, Key::Up);
    assert_eq!(
        rt.live_only_warnings(),
        &[] as &[String],
        "the view built nothing else"
    );
}
