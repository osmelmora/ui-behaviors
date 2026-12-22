use std::num::NonZeroUsize;

use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{RowHeight, VirtualListbox, VirtualState, lens};
use ui_behaviors::listbox::Input;
use ui_behaviors::{
    ActivationSelection, Direction, Edge, Item, Listbox, Navigation, NavigationSelection,
};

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
    assert_eq!(rt.state.files.list().query(rt.clock), "r");
    let typed_at = rt.clock;
    while rt.clock - typed_at <= 1.0 {
        rt.frame(0.25);
    }
    assert_eq!(
        rt.state.files.list().next_wake(),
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

fn announced(tree: &Value) -> String {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == "status" && n.get("key").is_none())
        .and_then(|n| n["name"].as_str())
        .unwrap_or("")
        .trim_end_matches('\u{200B}')
        .to_owned()
}

#[test]
fn apply_scrolls_announces_and_arms_typeahead_wake() {
    let mut rt = app();
    let mut changed = false;
    rt.update(|s, tx| {
        changed = files().apply(
            s,
            Input::Activate {
                key: RHUBARB,
                gesture: ActivationSelection::Replace,
            },
            tx,
        );
    });
    assert!(changed);
    let tree = settle(&mut rt);
    assert_eq!(
        rt.state.files.list().selected(&rt.state.rows),
        vec![RHUBARB as usize]
    );
    assert_eq!(announced(&tree), "1 selected");
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    let [_, top, _, height] = bounds(listbox);
    let [_, y, _, h] = bounds(option(&tree, RHUBARB));
    assert!(
        y >= top && y + h <= top + height,
        "apply scrolls the activated row into view: row at {y}, listbox {top}..{}",
        top + height
    );

    // Wheel away while unfocused; prove RHUBARB actually left the viewport, then Tab reveals it.
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, 2_000.0);
        rt.frame(1.0 / 60.0);
    }
    let away = settle(&mut rt);
    let listbox = nodes(&away)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    assert_eq!(
        listbox["activeDescendant"],
        format!("files/active/{RHUBARB}"),
        "wheel actually scrolled RHUBARB out of view"
    );
    press(&mut rt, Key::Tab, PLAIN);
    let tree = settle(&mut rt);
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    assert_eq!(
        listbox["activeDescendant"],
        format!("files/row/{RHUBARB}"),
        "Tab restored RHUBARB in the virtual stack"
    );
    let [_, top, _, height] = bounds(listbox);
    let [_, y, _, h] = bounds(option(&tree, RHUBARB));
    assert!(
        y >= top && y + h <= top + height,
        "Tab scrolls the active row back into view: row at {y}, listbox {top}..{}",
        top + height
    );

    // SelectAll, Clear, and a no-op Clear / missing key.
    rt.update(|s, tx| changed = files().apply(s, Input::SelectAll, tx));
    assert!(changed);
    let tree = settle(&mut rt);
    assert_eq!(
        rt.state.files.list().selected(&rt.state.rows).len(),
        ROWS as usize
    );
    assert_eq!(announced(&tree), format!("{ROWS} selected"));

    rt.update(|s, tx| changed = files().apply(s, Input::Clear, tx));
    assert!(changed);
    let tree = settle(&mut rt);
    assert!(rt.state.files.list().selected(&rt.state.rows).is_empty());
    assert_eq!(announced(&tree), "0 selected");

    rt.update(|s, tx| changed = files().apply(s, Input::Clear, tx));
    assert!(!changed, "clearing an empty selection changes nothing");

    rt.update(|s, tx| {
        changed = files().apply(
            s,
            Input::Activate {
                key: ROWS + 1,
                gesture: ActivationSelection::Replace,
            },
            tx,
        );
    });
    assert!(!changed, "an absent key changes nothing");

    // Input::Type arms the wake itself (verified with poll disabled) and poll later clears it.
    rt.poll = None;
    let now = rt.clock;
    rt.update(|s, tx| changed = files().apply(s, Input::Type("r".into(), now), tx));
    rt.frame(0.0);
    assert!(changed);
    assert_eq!(rt.state.files.list().query(rt.clock), "r");
    let due = rt.state.files.list().next_wake().expect("typeahead wake");
    assert_eq!(
        rt.wake_deadline(),
        Some(due),
        "apply itself scheduled the typeahead wake"
    );
    rt.poll = Some(poll);
    while rt.clock - now <= 1.0 {
        rt.frame(0.25);
    }
    assert_eq!(rt.state.files.list().next_wake(), None);
}

#[test]
fn tab_entry_recomputes_cursor_after_unfocused_apply_while_focused_keeps_it() {
    struct Page {
        rows: Vec<Row>,
        files: VirtualState<u32>,
    }
    fn list() -> VirtualListbox<Page, Vec<Row>> {
        VirtualListbox::new(
            "files",
            lens!(Page => rows, files),
            RowHeight::fixed(ROW_HEIGHT).unwrap(),
        )
        .row(|_, row| text(row.label.to_string()).h(ROW_HEIGHT))
        .revision(|_| 0)
    }
    fn page_view(s: &Page, cx: &mut Cx<Page>) -> El {
        col()
            .child(
                el().key("before")
                    .role("button")
                    .label("Before")
                    .focusable(true)
                    .size(60.0, 20.0),
            )
            .child(list().view(s, cx, col().size(300.0, 10.0 * ROW_HEIGHT), "Files"))
            .child(
                el().key("after")
                    .role("button")
                    .label("After")
                    .focusable(true)
                    .size(60.0, 20.0),
            )
    }
    fn make() -> Runtime<Page> {
        let rows = (0..ROWS)
            .map(|id| Row {
                id,
                label: label(id),
            })
            .collect();
        let mut rt = Runtime::new(
            Page {
                rows,
                files: Listbox::multi(false).into(),
            },
            page_view,
            (320.0, 360.0),
            Env::default(),
        );
        rt.set_full_keyboard_access(true);
        rt.poll = Some(|s, now, tx| list().poll(s, now, tx));
        rt.frame(0.0);
        rt
    }
    fn active_id(rt: &mut Runtime<Page>) -> u32 {
        let mut tree = rt.accessibility_json();
        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
            let next = rt.accessibility_json();
            if next == tree {
                break;
            }
            tree = next;
        }
        let all = nodes(&tree);
        let listbox = all.iter().find(|n| n["name"] == "Files").unwrap();
        let key = listbox["activeDescendant"].as_str().unwrap();
        let opt = all.iter().find(|n| n["key"] == key).unwrap();
        opt["name"]
            .as_str()
            .unwrap()
            .rsplit(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }
    fn focus_before(rt: &mut Runtime<Page>) {
        rt.update(|_, tx| tx.focus("before", true));
        rt.frame(1.0 / 60.0);
    }

    // Activate(RHUBARB) -> Clear -> Tab must land on row 0, not RHUBARB.
    let mut rt = make();
    focus_before(&mut rt);
    rt.update(|s, tx| {
        list().apply(
            s,
            Input::Activate {
                key: RHUBARB,
                gesture: ActivationSelection::Replace,
            },
            tx,
        );
        list().apply(s, Input::Clear, tx);
    });
    rt.frame(1.0 / 60.0);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: PLAIN,
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(active_id(&mut rt), 0, "empty selection enters on first row");

    // Toggle 3 on, toggle RHUBARB on then off -> Tab must land on selected row 3.
    focus_before(&mut rt);
    rt.update(|s, tx| {
        for key in [3, RHUBARB, RHUBARB] {
            list().apply(
                s,
                Input::Activate {
                    key,
                    gesture: ActivationSelection::Toggle,
                },
                tx,
            );
        }
    });
    rt.frame(1.0 / 60.0);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: PLAIN,
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(active_id(&mut rt), 3, "enters on first selected row");

    // Navigate(Preserve) while unfocused -> Tab still lands on first selected row 3.
    focus_before(&mut rt);
    rt.update(|s, tx| {
        list().apply(
            s,
            Input::Navigate {
                to: Navigation::To(RHUBARB),
                selection: NavigationSelection::Preserve,
            },
            tx,
        );
    });
    rt.frame(1.0 / 60.0);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: PLAIN,
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(active_id(&mut rt), 3);

    // While focused, SelectAll and Clear keep the active cursor stable on row 5.
    rt.key(KeyEvent {
        key: Key::Down,
        mods: PLAIN,
    });
    rt.key(KeyEvent {
        key: Key::Down,
        mods: PLAIN,
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(active_id(&mut rt), 5);
    rt.update(|s, tx| {
        list().apply(s, Input::SelectAll, tx);
        list().apply(s, Input::Clear, tx);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(
        active_id(&mut rt),
        5,
        "selection changes while focused keep the cursor put"
    );

    // Pointer click on row 2 while unfocused activates and selects row 2.
    let mut rt = make();
    focus_before(&mut rt);
    let tree = rt.accessibility_json();
    let [x, y, w, h] = bounds(option(&tree, 2));
    let (px, py) = (x + CLICK_NEAR_RIGHT_EDGE * w, y + 0.5 * h);
    rt.pointer_move(px, py);
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(1.0 / 60.0);
    assert_eq!(active_id(&mut rt), 2);
    assert_eq!(rt.state.files.list().selected(&rt.state.rows), vec![2]);
}

#[test]
fn updating_mounted_state_in_place_keeps_order_scroll_anchor_and_oversized_stride() {
    let mut rt = app();
    press(&mut rt, Key::Tab, PLAIN);
    press(&mut rt, Key::Down, PLAIN);
    settle(&mut rt);

    // Policy update while row 1 is visible: reading order must stay sorted (not pinned to end).
    rt.update(|s, _| {
        s.files.set_edge(Edge::Clamp);
    });
    settle(&mut rt);
    let order = reading_order(&rt);
    assert_eq!(order.active_descendant, Some(1));
    assert!(
        in_order(&order.ids),
        "set_edge kept row 1 in reading order: {:?}",
        order.ids
    );

    // Wheel row 1 out of view, replace model in place: row 1 stays mounted as active descendant.
    for _ in 0..20 {
        rt.wheel(150.0, 140.0, -2_000.0);
        rt.frame(1.0 / 60.0);
    }
    settle(&mut rt);
    rt.update(|s, _| {
        let next = s.files.list().clone().with_edge(Edge::Wrap);
        s.files.replace(next);
    });
    check(&mut rt, "replace while active row is scrolled away", 1, &[]);

    // Oversized programmatic page stride lands on the last row without panicking.
    let mut changed = false;
    rt.update(|s, tx| {
        changed = files().apply(
            s,
            Input::Navigate {
                to: Navigation::Page {
                    direction: Direction::Forward,
                    stride: NonZeroUsize::MAX,
                },
                selection: NavigationSelection::Preserve,
            },
            tx,
        );
    });
    assert!(changed);
    check(&mut rt, "oversized page stride", ROWS - 1, &[]);
}

#[test]
fn clearing_selection_keeps_cursor_when_focused_while_empty_and_in_place_update_keeps_anchor() {
    struct Dynamic {
        rows: Vec<Row>,
        version: u64,
        files: VirtualState<u32>,
    }
    fn dyn_list() -> VirtualListbox<Dynamic, Vec<Row>> {
        VirtualListbox::new(
            "files",
            lens!(Dynamic => rows, files),
            RowHeight::fixed(ROW_HEIGHT).unwrap(),
        )
        .row(|_, row| text(row.label.to_string()).h(ROW_HEIGHT))
        .revision(|s| s.version)
    }
    fn dyn_view(s: &Dynamic, cx: &mut Cx<Dynamic>) -> El {
        col().child(dyn_list().view(s, cx, col().size(300.0, 10.0 * ROW_HEIGHT), "Files"))
    }
    let mut rt = Runtime::new(
        Dynamic {
            rows: Vec::new(),
            version: 0,
            files: Listbox::multi(false).into(),
        },
        dyn_view,
        (320.0, 300.0),
        Env::default(),
    );
    rt.poll = Some(|s, now, tx| dyn_list().poll(s, now, tx));
    rt.frame(0.0);

    // Focus while empty, then load rows 1 and 2, SelectAll, prepend row 0, and Clear.
    rt.update(|_, tx| tx.focus("files", true));
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        s.rows = vec![
            Row {
                id: 1,
                label: label(1),
            },
            Row {
                id: 2,
                label: label(2),
            },
        ];
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        dyn_list().apply(s, Input::SelectAll, tx);
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        s.rows.insert(
            0,
            Row {
                id: 0,
                label: label(0),
            },
        );
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        dyn_list().apply(s, Input::Clear, tx);
    });
    rt.frame(1.0 / 60.0);

    let tree = rt.accessibility_json();
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    assert_eq!(
        listbox["activeDescendant"], "files/row/1",
        "clearing selection while focused kept the cursor on row 1"
    );

    // Activate row 2, empty while focused, reload [3, 4], SelectAll, prepend 0, Clear:
    // cursor settles onto the reloaded row and stays on it across prepend and Clear.
    rt.update(|s, tx| {
        s.rows = vec![
            Row {
                id: 1,
                label: label(1),
            },
            Row {
                id: 2,
                label: label(2),
            },
        ];
        s.version += 1;
        dyn_list().apply(
            s,
            Input::Activate {
                key: 2,
                gesture: ActivationSelection::Replace,
            },
            tx,
        );
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        s.rows.clear();
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        s.rows = vec![
            Row {
                id: 3,
                label: label(3),
            },
            Row {
                id: 4,
                label: label(4),
            },
        ];
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    let before_clear = listbox["activeDescendant"].as_str().unwrap().to_owned();
    rt.update(|s, tx| {
        dyn_list().apply(s, Input::SelectAll, tx);
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        s.rows.insert(
            0,
            Row {
                id: 0,
                label: label(0),
            },
        );
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        dyn_list().apply(s, Input::Clear, tx);
    });
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    let listbox = nodes(&tree)
        .into_iter()
        .find(|n| n["name"] == "Files")
        .unwrap();
    assert_eq!(
        listbox["activeDescendant"], before_clear,
        "empty reload + SelectAll + prepend + Clear kept the settled cursor"
    );

    // Prepending rows alongside an in-place policy update preserves Rune's scroll anchoring.
    rt.update(|s, _| {
        s.rows = (10..200)
            .map(|id| Row {
                id,
                label: label(id),
            })
            .collect();
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        dyn_list().apply(
            s,
            Input::Navigate {
                to: Navigation::To(60),
                selection: NavigationSelection::Preserve,
            },
            tx,
        );
    });
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    let before = bounds(option(&rt.accessibility_json(), 60))[1];
    rt.update(|s, _| {
        let prepend = (0..10).map(|id| Row {
            id,
            label: label(id),
        });
        s.rows.splice(0..0, prepend);
        s.version += 1;
        s.files.set_edge(Edge::Clamp);
    });
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let after = bounds(option(&rt.accessibility_json(), 60))[1];
    assert!(
        (after - before).abs() < 1.0,
        "set_edge + prepend preserved scroll anchoring: before={before}, after={after}"
    );

    // Focusing while empty then loading row 7: both apply(Clear) and poll report true when
    // settling stores the cursor, and false on an immediate repeat.
    for via_poll in [false, true] {
        let mut rt = Runtime::new(
            Dynamic {
                rows: Vec::new(),
                version: 0,
                files: Listbox::multi(false).into(),
            },
            dyn_view,
            (320.0, 300.0),
            Env::default(),
        );
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("files", true));
        rt.frame(1.0 / 60.0);
        rt.update(|s, _| {
            s.rows = vec![Row {
                id: 7,
                label: label(7),
            }];
            s.version += 1;
        });
        rt.frame(1.0 / 60.0);
        let mut first = false;
        let mut second = true;
        rt.update(|s, tx| {
            if via_poll {
                first = dyn_list().poll(s, tx.clock(), tx);
                second = dyn_list().poll(s, tx.clock(), tx);
            } else {
                first = dyn_list().apply(s, Input::Clear, tx);
                second = dyn_list().apply(s, Input::Clear, tx);
            }
        });
        assert!(
            first,
            "via_poll={via_poll}: settling the cursor reports true"
        );
        assert!(!second, "via_poll={via_poll}: repeat is idempotent");
        rt.update(|s, _| {
            s.rows.insert(
                0,
                Row {
                    id: 6,
                    label: label(6),
                },
            );
            s.version += 1;
        });
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_json();
        let listbox = nodes(&tree)
            .into_iter()
            .find(|n| n["name"] == "Files")
            .unwrap();
        assert_eq!(listbox["activeDescendant"], "files/row/7");
    }
}

const HEADER_EVERY: u32 = 100;

static KIND_READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Grouped;

impl ui_behaviors::Collection for Grouped {
    type Key = u32;
    fn len(&self) -> usize {
        ROWS as usize
    }
    fn key(&self, index: usize) -> u32 {
        index as u32
    }
    fn label(&self, index: usize) -> std::borrow::Cow<'_, str> {
        format!("Row {index}").into()
    }
    fn row_kind(&self, index: usize) -> ui_behaviors::RowKind {
        KIND_READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match index as u32 % HEADER_EVERY {
            0 => ui_behaviors::RowKind::GroupHeader,
            _ => ui_behaviors::RowKind::Choice,
        }
    }
    fn index_of(&self, key: &u32) -> Option<usize> {
        (*key < ROWS).then_some(*key as usize)
    }
}

struct Sections {
    rows: Grouped,
    list: VirtualState<u32>,
}

fn sections() -> VirtualListbox<Sections, Grouped> {
    VirtualListbox::new(
        "rows",
        lens!(Sections => rows, list),
        RowHeight::fixed(ROW_HEIGHT).unwrap(),
    )
    .row(|_, row| text(row.label.to_string()).h(ROW_HEIGHT))
    .revision(|_| 0)
}

#[test]
fn a_frame_of_ten_thousand_grouped_rows_reads_only_the_rows_it_builds() {
    fn view(s: &Sections, cx: &mut Cx<Sections>) -> El {
        let host = col().size(300.0, 10.0 * ROW_HEIGHT);
        col().child(sections().view(s, cx, host, "Rows"))
    }
    fn state_is_shared_between_threads<T: Send + Sync>() {}
    state_is_shared_between_threads::<VirtualState<u32>>();
    let app = Sections {
        rows: Grouped,
        list: Listbox::single(false).into(),
    };
    let mut rt = Runtime::new(app, view, (320.0, 300.0), Env::default());
    rt.poll = Some(|s: &mut Sections, now, tx: &mut Tx| sections().poll(s, now, tx));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("rows", true));
    rt.frame(1.0 / 60.0);
    rt.key(KeyEvent {
        key: Key::End,
        mods: PLAIN,
    });
    let frames = 30;
    KIND_READS.store(0, std::sync::atomic::Ordering::Relaxed);
    for _ in 0..frames {
        rt.key(KeyEvent {
            key: Key::Up,
            mods: PLAIN,
        });
        rt.frame(1.0 / 60.0);
    }
    let reads = KIND_READS.load(std::sync::atomic::Ordering::Relaxed);
    assert!(
        reads < frames * 200,
        "{reads} kinds read in {frames} frames over {ROWS} rows"
    );
    let tree = rt.accessibility_json();
    let all = nodes(&tree);
    let row = |name: &str| {
        all.iter()
            .find(|n| n["name"] == name && n["role"] == "list-box-option")
            .copied()
    };
    let options_through = |index: u32| u64::from(index + 1 - (index / HEADER_EVERY + 1));
    let active_index = ROWS - 1 - frames as u32;
    let active = row(&format!("Row {active_index}")).expect("thirty rows up from the last");
    assert_eq!(active["position"], options_through(active_index));
    let size = all
        .iter()
        .filter_map(|n| n["setSize"].as_u64())
        .collect::<Vec<_>>();
    let options = options_through(ROWS - 1);
    assert!(size.iter().all(|&s| s == options), "{size:?}");
}
