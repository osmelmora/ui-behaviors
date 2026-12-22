use rune::rune_a11y::AriaCurrent;
use rune::rune_json::Value;
use rune::{
    Align, Current, Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, Side, Transition, Tx,
    col, el, row,
};

const FRAME: f64 = 1.0 / 60.0;
const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};

#[derive(Default)]
struct S {
    rtl: bool,
    left: f32,
    moves: Vec<(f32, f32)>,
    hovers: Vec<bool>,
    laid_out: Vec<[f32; 4]>,
    heard: Vec<(String, Option<String>)>,
    pressed: usize,
    /// The key of the link that carries `Current::Page`.
    current: &'static str,
}

fn stop(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 20.0)
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let current = |link: El, key: &str| match s.current == key {
        true => link.current(Current::Page),
        false => link,
    };
    let trigger = stop("products")
        .on_pointer_move_local(|s: &mut S, ev, _: &mut Tx| s.moves.push((ev.window_x, ev.window_y)))
        .on_hover_change(|s: &mut S, inside: bool, _: &mut Tx| s.hovers.push(inside))
        .on_key(|_: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Function(2) {
                return false;
            }
            tx.send_key(KeyEvent {
                key: Key::Tab,
                mods: PLAIN,
            });
            true
        });
    let pricing = el()
        .key("pricing")
        .role("link")
        .label("Pricing")
        .focusable(true)
        .size(60.0, 20.0)
        .press_on_return()
        .on_press(|s: &mut S| s.pressed += 1)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false);
    let pricing = current(pricing, "pricing");
    let analytics = el()
        .key("panel/analytics")
        .role("link")
        .label("Analytics")
        .focusable(true)
        .size(80.0, 20.0);
    let analytics = current(analytics, "panel/analytics");
    let stops = |key: &str| col().key(key).role("presentation");
    let panel = col()
        .key("panel")
        .size(200.0, 100.0)
        .focusable(true)
        .tab_index(-1)
        .transition(Transition::none())
        .anchored_fit("products", Side::Bottom, Align::End, 4.0)
        .raise()
        .on_layout_tx(|s: &mut S, rect: [f32; 4], _: &mut Tx| s.laid_out.push(rect))
        .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let focused = tx.focused().map(str::to_owned);
            s.heard.push((format!("{:?}", ev.key), focused));
            false
        })
        .child(stops("panel-stops").child(analytics));
    let empty = el()
        .key("empty")
        .size(60.0, 20.0)
        .focusable(true)
        .tab_index(-1)
        .transition(Transition::none())
        .anchored_fit("pricing", Side::Bottom, Align::Start, 4.0)
        .raise()
        .child(stops("empty-stops"));
    let item = |children: [El; 2]| el().role("listitem").children(children);
    let list = row()
        .role("list")
        .gap(20.0)
        .child(item([trigger, panel]))
        .child(item([pricing, empty]));
    let nav = el().key("nav").role("navigation").label("Main").child(list);
    let page = col()
        .key("page")
        .w_full()
        .h_full()
        .pt(20.0)
        .pl(s.left)
        .gap(20.0)
        .child(stop("before"))
        .child(nav)
        .child(stop("last"));
    let beside = el()
        .key("beside")
        .size(120.0, 60.0)
        .transition(Transition::none())
        .anchored_fit("pricing", Side::Right, Align::Start, 4.0);
    let start = el()
        .key("start")
        .size(150.0, 40.0)
        .transition(Transition::none())
        .anchored_fit("products", Side::Bottom, Align::Start, 4.0);
    let root = el()
        .key("root")
        .w_full()
        .h_full()
        .child(page)
        .child(beside)
        .child(start);
    match s.rtl {
        true => root.dir(Direction::Rtl),
        false => root,
    }
}

fn runtime(rtl: bool) -> Runtime<S> {
    runtime_at(rtl, 300.0)
}

fn runtime_at(rtl: bool, left: f32) -> Runtime<S> {
    let state = S {
        rtl,
        left,
        ..S::default()
    };
    let mut rt = Runtime::new(state, view, (640.0, 400.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect
}

fn focused(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn focus(rt: &mut Runtime<S>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
}

/// A key, and the frame a key it makes a handler send arrives in.
fn key(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn node<'t>(tree: &'t Value, key: &str) -> Option<&'t Value> {
    if tree["key"] == key {
        return Some(tree);
    }
    let children = tree["children"].as_array()?;
    children.iter().find_map(|child| node(child, key))
}

/// Each node that says it is current, with its key and how.
fn currents(tree: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Some(how) = tree["current"].as_str() {
        let key = tree["key"].as_str().unwrap_or_default();
        found.push((key.to_owned(), how.to_owned()));
    }
    for child in tree["children"].as_array().into_iter().flatten() {
        found.extend(currents(child));
    }
    found
}

fn aria_current(rt: &Runtime<S>, key: &str) -> Option<AriaCurrent> {
    let tree = rt.accessibility_tree();
    let (_, node) = (tree.nodes.iter())
        .find(|(_, n)| n.author_id() == Some(key))
        .unwrap_or_else(|| panic!("no AccessKit node keyed {key:?}"));
    node.aria_current()
}

fn roles(tree: &Value) -> Vec<String> {
    let children = tree["children"].as_array().into_iter().flatten();
    children
        .map(|child| child["role"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_navigation_landmark_reads_its_name_and_holds_a_list_of_list_items_around_its_controls() {
    let rt = runtime(false);
    let tree = rt.accessibility_json();
    let nav = node(&tree, "nav").expect("the navigation node");
    assert_eq!(nav["role"], "navigation");
    assert_eq!(nav["name"], "Main");
    assert_eq!(roles(nav), ["list"]);
    let list = &nav["children"][0];
    assert_eq!(roles(list), ["list-item", "list-item"]);
    assert_eq!(roles(&list["children"][0]), ["button", "group"]);
    assert_eq!(roles(&list["children"][1]), ["link", "group"]);
    let link = node(&tree, "pricing").expect("the link");
    assert_eq!(link["name"], "Pricing");
}

#[test]
fn the_current_page_reads_on_its_link_alone_and_moves_to_a_panel_link_in_one_frame() {
    let mut rt = runtime(false);
    assert_eq!(currents(&rt.accessibility_json()), []);
    rt.update(|s, _| s.current = "pricing");
    rt.frame(FRAME);
    let page = |key: &str| vec![(key.to_owned(), "page".to_owned())];
    assert_eq!(currents(&rt.accessibility_json()), page("pricing"));
    assert_eq!(aria_current(&rt, "pricing"), Some(AriaCurrent::Page));
    assert_eq!(aria_current(&rt, "panel/analytics"), None);

    rt.update(|s, _| s.current = "panel/analytics");
    rt.frame(FRAME);
    assert_eq!(currents(&rt.accessibility_json()), page("panel/analytics"));
    assert_eq!(aria_current(&rt, "pricing"), None);
    assert_eq!(
        aria_current(&rt, "panel/analytics"),
        Some(AriaCurrent::Page)
    );
}

#[test]
fn a_raised_anchored_panel_reads_in_its_list_item_and_draws_and_takes_the_pointer_above_the_page() {
    let rt = runtime(false);
    let tree = rt.accessibility_json();
    let item = &node(&tree, "nav").expect("the navigation node")["children"][0]["children"][0];
    assert_eq!(
        roles(&item["children"][1]),
        ["link"],
        "a presentation box adds no node"
    );
    assert_eq!(
        node(item, "panel/analytics").map(|n| &n["name"]),
        Some(&"Analytics".into())
    );
    let [px, py, pw, ph] = rect(&rt, "panel");
    let [lx, ly, lw, lh] = rect(&rt, "last");
    let (x, y) = (lx + lw / 2.0, ly + lh / 2.0);
    assert!(
        x > px + 80.0 && x < px + pw && y > py + 20.0 && y < py + ph,
        "the page's next stop lies under the panel, past its link"
    );
    let hit = rt.element_at(x, y).and_then(|p| p.key().map(str::to_owned));
    assert_eq!(hit.as_deref(), Some("panel"));
}

#[test]
fn tab_runs_through_a_raised_anchored_panel_where_the_tree_has_it() {
    let mut rt = runtime(false);
    focus(&mut rt, "products");
    let mut path = Vec::new();
    for mods in [PLAIN, PLAIN, SHIFT, SHIFT] {
        key(&mut rt, Key::Tab, mods);
        path.push(focused(&rt));
    }
    let path: Vec<Option<&str>> = path.iter().map(Option::as_deref).collect();
    assert_eq!(
        path,
        [
            Some("panel/analytics"),
            Some("pricing"),
            Some("panel/analytics"),
            Some("products"),
        ]
    );
}

#[test]
fn focusing_an_unfocusable_keyed_box_focuses_its_first_focusable_element_or_nothing() {
    let mut rt = runtime(false);
    focus(&mut rt, "products");
    focus(&mut rt, "panel-stops");
    assert_eq!(focused(&rt).as_deref(), Some("panel/analytics"));
    focus(&mut rt, "pricing");
    focus(&mut rt, "empty-stops");
    assert_eq!(focused(&rt).as_deref(), Some("pricing"));
}

#[test]
fn a_press_on_the_background_of_a_focusable_panel_focuses_it() {
    let mut rt = runtime(false);
    focus(&mut rt, "panel/analytics");
    let [px, py, pw, ph] = rect(&rt, "panel");
    let (x, y) = (px + pw - 10.0, py + ph - 10.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("panel"));
}

#[test]
fn a_key_on_a_focused_link_reaches_the_surface_around_it_which_names_the_link_by_its_key() {
    let mut rt = runtime(false);
    focus(&mut rt, "panel/analytics");
    key(&mut rt, Key::Down, PLAIN);
    let heard = std::mem::take(&mut rt.state.heard);
    assert_eq!(
        heard,
        [("Down".to_owned(), Some("panel/analytics".to_owned()))]
    );
}

#[test]
fn return_on_a_link_whose_key_handler_passes_it_presses_the_link() {
    let mut rt = runtime(false);
    focus(&mut rt, "pricing");
    key(&mut rt, Key::Enter, PLAIN);
    assert_eq!(rt.state.pressed, 1);
}

#[test]
fn pointer_moves_over_a_trigger_arrive_in_window_points_and_leaving_it_says_so_that_frame() {
    let mut rt = runtime(false);
    let [x, y, w, h] = rect(&rt, "products");
    let inside = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(inside.0, inside.1);
    rt.frame(FRAME);
    assert_eq!(rt.state.moves, [inside]);
    assert_eq!(rt.state.hovers, [true]);
    rt.pointer_move(x + w / 2.0, y + h + 30.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.moves, [inside], "a move off it isn't its move");
    assert_eq!(rt.state.hovers, [true, false]);
}

#[test]
fn an_anchored_surface_reports_where_it_is_laid_out_in_window_points() {
    let rt = runtime(false);
    let panel = rect(&rt, "panel");
    assert_eq!(rt.state.laid_out.last(), Some(&panel));
    let [px, py, pw, _] = panel;
    let [tx, ty, tw, th] = rect(&rt, "products");
    assert_eq!(py, ty + th + 4.0, "below the trigger, 4 points away");
    assert_eq!(px + pw, tx + tw, "Align::End lines the right edges up");
}

#[test]
fn align_end_with_no_room_before_the_anchor_lines_the_start_edges_up_instead() {
    let rt = runtime_at(false, 40.0);
    let [px, _, pw, _] = rect(&rt, "panel");
    let [tx, _, tw, _] = rect(&rt, "products");
    assert!(
        pw > tx + tw,
        "the panel is wider than the room left of the trigger's end"
    );
    assert_eq!(px, tx);
}

#[test]
fn a_sent_key_arrives_in_the_frame_after_its_handler() {
    let mut rt = runtime(false);
    focus(&mut rt, "products");
    rt.key(KeyEvent {
        key: Key::Function(2),
        mods: PLAIN,
    });
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("products"));
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("panel/analytics"));
}

#[test]
fn side_and_align_are_logical_and_mirror_right_to_left() {
    for rtl in [false, true] {
        let rt = runtime(rtl);
        let [bx, by, bw, _] = rect(&rt, "beside");
        let [ax, ay, aw, _] = rect(&rt, "pricing");
        let [sx, sy, sw, _] = rect(&rt, "start");
        let [px, _, pw, _] = rect(&rt, "panel");
        let [tx, ty, tw, th] = rect(&rt, "products");
        assert_eq!(by, ay, "rtl {rtl}");
        assert_eq!(sy, ty + th + 4.0, "rtl {rtl}");
        match rtl {
            false => {
                assert_eq!(bx, ax + aw + 4.0, "Side::Right is right of it");
                assert_eq!(sx, tx, "Align::Start lines the left edges up");
                assert_eq!(px + pw, tx + tw, "Align::End lines the right edges up");
            }
            true => {
                assert_eq!(bx + bw, ax - 4.0, "Side::Right is left of it");
                assert_eq!(sx + sw, tx + tw, "Align::Start lines the right edges up");
                assert_eq!(px, tx, "Align::End lines the left edges up");
            }
        }
    }
}
