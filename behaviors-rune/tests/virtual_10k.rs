use behaviors::{Item, Listbox};
use behaviors_rune::{RowHeight, VirtualListbox, lens};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, text};
use serde_json::Value;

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
    list: Listbox<u32>,
}

fn files() -> VirtualListbox<App, Vec<Row>> {
    VirtualListbox::new(
        "files",
        lens!(App => rows, list),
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
        list: Listbox::multi(false),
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
    assert_eq!(rt.state.list.query(rt.clock), "r");
    let typed_at = rt.clock;
    while rt.clock - typed_at <= 1.0 {
        rt.frame(0.25);
    }
    assert_eq!(
        rt.state.list.next_wake(),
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

#[test]
#[ignore = "known gap: wheel-scrolling the active row out of the mounted window leaves \
            active_descendant dangling; Rune drops the relation and this slice keeps no \
            retained active option"]
fn wheel_scrolling_the_active_row_away_keeps_its_active_descendant() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    check(&mut rt, "Tab", 0, &[]);
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, -2_000.0);
        rt.frame(1.0 / 60.0);
    }
    check(&mut rt, "after wheel-scrolling 40 000 points down", 0, &[]);
}
