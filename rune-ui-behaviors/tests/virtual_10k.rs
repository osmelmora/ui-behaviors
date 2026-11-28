use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, text};
use rune_ui_behaviors::{RowHeight, VirtualListbox, VirtualState, lens};
use serde_json::Value;
use ui_behaviors::{Item, Listbox};

const ROWS: u32 = 10_000;
const ROW_HEIGHT: f32 = 28.0;
const RHUBARB: u32 = 5_000;

struct Row {
    id: u32,
    label: String,
}

impl Item for Row {
    type Key = u32;
    fn key(&self) -> u32 {
        self.id
    }
    fn label(&self) -> &str {
        &self.label
    }
}

struct App {
    rows: Vec<Row>,
    files: VirtualState<u32>,
}

fn files() -> VirtualListbox<App, Vec<Row>> {
    VirtualListbox::new(
        "files",
        lens!(App => rows, files),
        RowHeight::fixed(ROW_HEIGHT).unwrap(),
    )
    .row(|_, row| text(row.label.to_string()).h(ROW_HEIGHT))
    .revision(|_| 0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col().child(files().view(s, cx, col().size(300.0, 10.0 * ROW_HEIGHT), "Files"))
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    files().poll(s, now, tx)
}

fn label(id: u32) -> String {
    if id == RHUBARB {
        format!("Rhubarb {id}")
    } else {
        format!("Item {id}")
    }
}

fn app() -> Runtime<App> {
    let rows = (0..ROWS)
        .map(|id| Row {
            id,
            label: label(id),
        })
        .collect();
    let state = App {
        rows,
        files: Listbox::multi(false).into(),
    };
    let mut rt = Runtime::new(state, view, (320.0, 300.0), Env::default());
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt
}

fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(v);
    for child in v["children"].as_array().into_iter().flatten() {
        walk(child, out);
    }
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    walk(tree, &mut out);
    out
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn press(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
}

fn settle(rt: &mut Runtime<App>) -> Value {
    let mut tree = rt.accessibility_json();
    for _ in 0..12 {
        rt.frame(1.0 / 60.0);
        let next = rt.accessibility_json();
        if next == tree {
            return next;
        }
        tree = next;
    }
    panic!("accessibility tree did not settle in 12 frames");
}

fn check(rt: &mut Runtime<App>, step: &str, active: u32, selected: &[u32]) {
    let tree = settle(rt);
    let all = nodes(&tree);
    let listboxes: Vec<_> = all.iter().filter(|n| n["name"] == "Files").collect();
    assert_eq!(listboxes.len(), 1, "{step}: one listbox named Files");
    let listbox = listboxes[0];
    assert!(
        states(listbox).contains(&"focused"),
        "{step}: the listbox keeps focus"
    );
    let options: Vec<_> = all
        .iter()
        .filter(|n| n["role"] == "list-box-option")
        .collect();
    let named: Vec<_> = options
        .iter()
        .filter(|n| n["name"] == label(active).as_str())
        .collect();
    assert_eq!(named.len(), 1, "{step}: the active row is mounted once");
    assert_eq!(
        listbox["activeDescendant"], named[0]["key"],
        "{step}: activeDescendant names the active row"
    );
    assert!(
        options.len() < 100,
        "{step}: {} options mounted, not 10 000",
        options.len()
    );
    for option in &options {
        let name = option["name"].as_str().unwrap();
        let id: u32 = name.rsplit(' ').next().unwrap().parse().unwrap();
        let want = if selected.contains(&id) {
            "selected"
        } else {
            "unselected"
        };
        assert!(states(option).contains(&want), "{step}: {name} is {want}");
    }
    let focused: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.focused)
        .filter_map(|e| e.key)
        .collect();
    assert_eq!(
        focused,
        [listbox["key"].as_str().unwrap()],
        "{step}: one focused element"
    );
}

const PLAIN: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};

#[test]
fn ten_thousand_rows_keep_the_active_row_mounted_and_announced() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    check(&mut rt, "Tab", 0, &[]);
    press(&mut rt, Key::Down, PLAIN);
    check(&mut rt, "Down", 1, &[]);
    press(&mut rt, Key::End, PLAIN);
    check(&mut rt, "End", ROWS - 1, &[]);
    press(&mut rt, Key::Text("r".into()), PLAIN);
    check(&mut rt, "typing r wraps to the one r row", RHUBARB, &[]);
    press(&mut rt, Key::Down, SHIFT);
    check(&mut rt, "Shift+Down", RHUBARB + 1, &[RHUBARB, RHUBARB + 1]);
    press(&mut rt, Key::PageDown, PLAIN);
    check(
        &mut rt,
        "PageDown moves nine rows",
        RHUBARB + 10,
        &[RHUBARB, RHUBARB + 1],
    );
    press(&mut rt, Key::Text(" ".into()), PLAIN);
    check(
        &mut rt,
        "Space toggles the active row once",
        RHUBARB + 10,
        &[RHUBARB, RHUBARB + 1, RHUBARB + 10],
    );
}

#[test]
fn poll_clears_the_typeahead_query_after_the_timeout() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    press(&mut rt, Key::Text("r".into()), PLAIN);
    assert_eq!(rt.state.files.list.query(rt.clock), "r");
    let typed_at = rt.clock;
    while rt.clock - typed_at <= 1.0 {
        rt.frame(0.25);
    }
    assert_eq!(
        rt.state.files.list.next_wake(),
        None,
        "poll ticked the query away"
    );
    press(&mut rt, Key::Text("i".into()), PLAIN);
    check(
        &mut rt,
        "a fresh i cycles on from Rhubarb",
        RHUBARB + 1,
        &[],
    );
}

fn option(tree: &Value, id: u32) -> &Value {
    let named: Vec<_> = nodes(tree)
        .into_iter()
        .filter(|n| n["role"] == "list-box-option" && n["name"] == label(id).as_str())
        .collect();
    assert_eq!(named.len(), 1, "one option named {}", label(id));
    named[0]
}

fn bounds(v: &Value) -> [f32; 4] {
    let b: Vec<f32> = v["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    [b[0], b[1], b[2], b[3]]
}

const CLICK_NEAR_RIGHT_EDGE: f32 = 0.9;

fn click_row(rt: &mut Runtime<App>, id: u32) {
    let tree = rt.accessibility_json();
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    let [x, y, w, h] = bounds(listbox);
    let row_y = y + (id as f32 + 0.5) * ROW_HEIGHT;
    assert!(
        row_y < y + h,
        "row {id} is drawn inside the unscrolled listbox"
    );
    let (px, py) = (x + CLICK_NEAR_RIGHT_EDGE * w, row_y);
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(1.0 / 60.0);
}

#[test]
fn wheel_scrolling_the_active_row_away_keeps_its_active_descendant() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    check(&mut rt, "Tab", 0, &[]);
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, -2_000.0);
        rt.frame(1.0 / 60.0);
    }
    check(&mut rt, "after wheel-scrolling 40 000 points down", 0, &[]);
    press(&mut rt, Key::Down, PLAIN);
    check(&mut rt, "Down moves on from the scrolled-away row", 1, &[]);
    let tree = settle(&mut rt);
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    let [_, top, _, height] = bounds(listbox);
    let [_, y, _, h] = bounds(option(&tree, 1));
    assert!(
        y >= top && y + h <= top + height,
        "Down scrolls the new active row back into view: row at {y}, listbox {top}..{}",
        top + height
    );
}

#[test]
fn clicking_a_row_activates_and_toggles_the_row_under_the_pointer() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    for _ in 0..3 {
        press(&mut rt, Key::Down, PLAIN);
    }
    check(&mut rt, "three Downs", 3, &[]);
    click_row(&mut rt, 0);
    check(&mut rt, "clicking row 0 after keyboard moves", 0, &[0]);
    click_row(&mut rt, 1);
    check(&mut rt, "clicking row 1 keeps row 0", 1, &[0, 1]);
    press(&mut rt, Key::Down, PLAIN);
    press(&mut rt, Key::Down, PLAIN);
    check(&mut rt, "two more Downs", 3, &[0, 1]);
    click_row(&mut rt, 3);
    check(&mut rt, "clicking the active row", 3, &[0, 1, 3]);
    click_row(&mut rt, 0);
    check(&mut rt, "clicking row 0 again", 0, &[1, 3]);
}

#[test]
fn moving_the_active_row_draws_each_row_once() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    press(&mut rt, Key::Down, PLAIN);
    for id in [0, 1] {
        let drawn = rt
            .elements()
            .into_iter()
            .filter(|e| e.label.as_deref() == Some(label(id).as_str()) && e.opacity > 0.01)
            .count();
        assert_eq!(
            drawn,
            1,
            "one frame after Down, {} is drawn once",
            label(id)
        );
    }
}

struct ReadingOrder {
    ids: Vec<u32>,
    active_descendant: Option<u32>,
}

fn reading_order(rt: &Runtime<App>) -> ReadingOrder {
    let tree = rt.accessibility_json();
    let all = nodes(&tree);
    let listbox = all.iter().find(|n| n["name"] == "Files").unwrap();
    let options: Vec<_> = all
        .iter()
        .filter(|n| n["role"] == "list-box-option")
        .collect();
    let id = |n: &Value| -> u32 {
        let name = n["name"].as_str().unwrap();
        name.rsplit(' ').next().unwrap().parse().unwrap()
    };
    let named = options
        .iter()
        .find(|n| n["key"] == listbox["activeDescendant"])
        .map(|n| id(n));
    ReadingOrder {
        ids: options.iter().map(|n| id(n)).collect(),
        active_descendant: named,
    }
}

fn in_order(ids: &[u32]) -> bool {
    ids.windows(2).all(|w| w[0] < w[1])
}

#[test]
fn options_read_in_order_while_the_active_row_is_in_view() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    settle(&mut rt);
    for (step, key, active) in [
        ("Down", Key::Down, 1),
        ("Down again", Key::Down, 2),
        ("a third Down", Key::Down, 3),
        ("Up", Key::Up, 2),
        ("End", Key::End, ROWS - 1),
        ("Up from the end", Key::Up, ROWS - 2),
    ] {
        let lands_out_of_view = key == Key::End;
        press(&mut rt, key, PLAIN);
        if lands_out_of_view {
            settle(&mut rt);
        }
        let ReadingOrder {
            ids,
            active_descendant: named,
        } = reading_order(&rt);
        assert!(
            in_order(&ids),
            "after {step}, options read in order: {ids:?}"
        );
        assert_eq!(
            named,
            Some(active),
            "after {step}, activeDescendant names row {active}"
        );
    }
}

#[test]
fn moving_on_from_a_scrolled_away_row_brings_its_option_back_in_order() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    settle(&mut rt);
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, -2_000.0);
        rt.frame(1.0 / 60.0);
    }
    settle(&mut rt);
    rt.key(KeyEvent {
        key: Key::Down,
        mods: PLAIN,
    });
    for frame in 1.. {
        rt.frame(1.0 / 60.0);
        let ReadingOrder {
            ids,
            active_descendant: named,
        } = reading_order(&rt);
        assert_eq!(
            named,
            Some(1),
            "{frame} frames after Down, activeDescendant names row 1"
        );
        if in_order(&ids) {
            break;
        }
        assert!(
            frame < 4,
            "{frame} frames after Down, options still read {ids:?}"
        );
    }
}

/// The active option's position and the set size it reads: its own, else its container's.
fn active_place(tree: &Value) -> (Value, Value) {
    fn find_parent<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        let kids = v["children"].as_array()?;
        if kids.iter().any(|c| c["key"] == key) {
            return Some(v);
        }
        kids.iter().find_map(|c| find_parent(c, key))
    }
    let listbox = nodes(tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    let key = listbox["activeDescendant"].as_str().unwrap();
    let option = nodes(tree).into_iter().find(|n| n["key"] == key).unwrap();
    let size = match &option["setSize"] {
        Value::Null => find_parent(tree, key).unwrap()["setSize"].clone(),
        own => own.clone(),
    };
    (option["position"].clone(), size)
}

#[test]
fn the_active_row_scrolled_away_reads_the_same_place_in_the_set() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    press(&mut rt, Key::Down, PLAIN);
    let in_view = active_place(&settle(&mut rt));
    assert_eq!(in_view, (Value::from(2), Value::from(10_000)));
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, -2_000.0);
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(
        active_place(&settle(&mut rt)),
        in_view,
        "the pinned copy reads the same position and set size"
    );
}
