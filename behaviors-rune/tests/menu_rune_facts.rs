mod common;

use common::drive::{FRAME, TIMER_FRAME};
use rune::{
    Align, Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, Side, Transition, Tx,
    col, el,
};

const WINDOW: (f32, f32) = (400.0, 300.0);

fn focused<S: 'static>(rt: &Runtime<S>) -> String {
    rt.elements()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| {
            format!(
                "{}{}",
                e.key.unwrap_or_default(),
                if e.focus_visible { "(ring)" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn rect<S: 'static>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

fn inside([x, y, _, _]: [f32; 4]) -> (f32, f32) {
    (x + 10.0, y + 10.0)
}

fn key<S: 'static>(rt: &mut Runtime<S>, key: Key, shift: bool) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    });
    rt.frame(FRAME);
}

fn click<S: 'static>(rt: &mut Runtime<S>, (x, y): (f32, f32)) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

fn click_on<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    let at = inside(rect(rt, key));
    click(rt, at);
}

fn right_click<S: 'static>(rt: &mut Runtime<S>, (x, y): (f32, f32)) {
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(FRAME);
}

fn ax_states<S: 'static>(rt: &Runtime<S>, key: &str) -> String {
    fn find<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let tree = rt.accessibility_json();
    find(&tree, key).unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .to_string()
}

#[derive(Default)]
struct Menus {
    gap: f32,
    observer: bool,
    root_rtl: bool,
    sub_rtl: bool,
    log: Vec<String>,
    layouts: Vec<(&'static str, [f32; 4])>,
}

fn row(key: &'static str) -> El {
    el().key(key)
        .role("menuitem")
        .label(key)
        .focusable(true)
        .size(100.0, 20.0)
        .on_hover_change(move |s: &mut Menus, inside, tx| {
            s.log.push(format!("hover {key} {inside}"));
            if inside {
                tx.focus(key, false);
            }
        })
        .on_pointer_move_local(move |s: &mut Menus, p, _| {
            s.log
                .push(format!("over {key} ({}, {})", p.window_x, p.window_y));
        })
        .on_press(move |s: &mut Menus| s.log.push(format!("press {key}")))
}

fn menus_view(s: &Menus, _: &mut Cx<Menus>) -> El {
    let trigger = el()
        .key("trigger")
        .role("button")
        .label("Menu")
        .focusable(true)
        .size(80.0, 20.0)
        .absolute(150.0, 10.0);
    let page = el()
        .key("page")
        .role("button")
        .label("Page")
        .focusable(true)
        .size(60.0, 30.0)
        .absolute(20.0, 200.0)
        .on_pointer_move(|s: &mut Menus, _| s.log.push("page move".into()))
        .on_press(|s: &mut Menus| s.log.push("press page".into()));
    let menu = col()
        .key("menu")
        .role("menu")
        .label("Menu")
        .focus_group()
        .anchored("trigger", Side::Bottom, Align::Start, 4.0)
        .transition(Transition::none())
        .modal(true, |s: &mut Menus| s.log.push("dismiss".into()))
        .on_key(|s: &mut Menus, ev: &KeyEvent, _| {
            s.log.push(format!("menu key {:?}", ev.key));
            false
        })
        .on_pointer_move_local(|s: &mut Menus, p, _| {
            s.log
                .push(format!("menu move ({}, {})", p.window_x, p.window_y));
        })
        .child(row("mi-0"))
        .child(row("mi-more"))
        .child(row("mi-2"));
    let sub = col()
        .key("sub")
        .role("menu")
        .label("More")
        .focus_group()
        .anchored("mi-more", Side::Right, Align::Start, s.gap)
        .transition(Transition::none())
        .on_layout_tx(|s: &mut Menus, r, _| s.layouts.push(("sub", r)))
        .on_pointer_move_local(|s: &mut Menus, p, _| {
            s.log.push(format!(
                "sub move local ({}, {}) window ({}, {})",
                p.x, p.y, p.window_x, p.window_y
            ));
        })
        .child(row("si-0"))
        .child(row("si-1"));
    let sub = if s.sub_rtl {
        sub.dir(Direction::Rtl)
    } else {
        sub
    };
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .on_pointer_move(|s: &mut Menus, _| s.log.push("root move".into()))
        .child(trigger)
        .child(page)
        .child(menu)
        .child(sub);
    if s.observer {
        root = root.child(
            el().key("observer")
                .absolute(0.0, 0.0)
                .size(WINDOW.0, WINDOW.1)
                .on_pointer_move_local(|s: &mut Menus, p, _| {
                    s.log
                        .push(format!("observer ({}, {})", p.window_x, p.window_y));
                }),
        );
    }
    if s.root_rtl {
        root = root.dir(Direction::Rtl);
    }
    root
}

fn menus(s: Menus) -> Runtime<Menus> {
    let mut rt = Runtime::new(s, menus_view, WINDOW, Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.state.log.clear();
    rt
}

fn move_to(rt: &mut Runtime<Menus>, (x, y): (f32, f32)) -> Vec<String> {
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    std::mem::take(&mut rt.state.log)
}

fn hover(rt: &mut Runtime<Menus>, key: &str) -> Vec<String> {
    let at = inside(rect(rt, key));
    move_to(rt, at)
}

fn moves(log: &[String]) -> Vec<&String> {
    log.iter().filter(|line| line.contains("move")).collect()
}

#[test]
fn a_plain_row_focused_from_its_hover_report_takes_focus_that_frame_with_no_ring() {
    let mut rt = menus(Menus::default());
    assert_eq!(focused(&rt), "mi-0", "the modal opens on its first row");

    let (x, y) = inside(rect(&rt, "mi-2"));
    rt.pointer_move(x, y);
    assert_eq!(focused(&rt), "mi-0", "a pointer move alone only queues");
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "mi-2", "focus lands in the move's frame");

    let before = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("mi-0"));
    hover(&mut rt, "mi-0");
    let after = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("mi-0"));
    let (before, after) = (before.unwrap(), after.unwrap());
    assert!(after.focused && !after.focus_visible);
    assert_eq!(before.fill, after.fill, "Rune paints nothing on the row");
    let states = ax_states(&rt, "mi-0");
    assert!(states.contains("\"focused\""), "{states}");
    assert!(!states.contains("selected"), "{states}");
}

#[test]
fn arrows_go_on_from_a_hover_focused_row_and_a_still_pointer_never_pulls_focus_back() {
    let mut rt = menus(Menus::default());
    hover(&mut rt, "mi-more");
    assert_eq!(focused(&rt), "mi-more");

    key(&mut rt, Key::Down, false);
    assert_eq!(focused(&rt), "mi-2(ring)", "Down moves at once");
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "mi-2(ring)");

    rt.state.log.clear();
    click_on(&mut rt, "mi-more");
    assert!(rt.state.log.contains(&"press mi-more".to_string()));
}

#[test]
fn pointer_moves_reach_only_surfaces_inside_the_modal_and_nothing_in_the_gap() {
    let mut rt = menus(Menus {
        gap: 4.0,
        ..Menus::default()
    });
    let (menu, more, sub) = (rect(&rt, "menu"), rect(&rt, "mi-more"), rect(&rt, "sub"));
    assert_eq!(sub[0], more[0] + more[2] + 4.0);

    let (x, y) = inside(more);
    let over_row = move_to(&mut rt, (x, y));
    assert_eq!(moves(&over_row), [&format!("menu move ({x}, {y})")]);

    let (x, y) = (sub[0] + 8.0, sub[1] + 6.0);
    let over_sub = move_to(&mut rt, (x, y));
    assert_eq!(
        moves(&over_sub),
        [&format!("sub move local (8, 6) window ({x}, {y})")],
        "only the surface under the pointer, in window points"
    );

    let in_gap = move_to(&mut rt, (sub[0] - 2.0, sub[1] + 6.0));
    assert!(moves(&in_gap).is_empty(), "{in_gap:?}");

    let over_page = hover(&mut rt, "page");
    assert!(moves(&over_page).is_empty(), "{over_page:?}");

    let below = move_to(&mut rt, (menu[0] + 10.0, menu[1] + menu[3] + 30.0));
    assert!(moves(&below).is_empty(), "the root is inert too: {below:?}");
}

#[test]
fn a_surfaces_layout_report_and_pointer_points_share_window_coordinates() {
    let mut rt = menus(Menus {
        gap: 4.0,
        observer: true,
        ..Menus::default()
    });
    let sub = rect(&rt, "sub");
    assert_eq!(rt.state.layouts.last(), Some(&("sub", sub)));

    let corner = (sub[0], sub[1]);
    let log = move_to(&mut rt, corner);
    assert!(
        log.contains(&format!(
            "sub move local (0, 0) window ({}, {})",
            corner.0, corner.1
        )),
        "{log:?}"
    );
    assert!(log.contains(&format!("observer ({}, {})", corner.0, corner.1)));
}

#[test]
fn a_move_only_observer_after_the_submenu_sees_every_move_and_takes_no_press_or_hover() {
    let mut rt = menus(Menus {
        gap: 4.0,
        observer: true,
        ..Menus::default()
    });
    let sub = rect(&rt, "sub");
    let spots = [
        ("a row", inside(rect(&rt, "mi-0"))),
        ("the gap", (sub[0] - 2.0, sub[1] + 6.0)),
        ("the submenu", inside(rect(&rt, "si-1"))),
        ("the page", inside(rect(&rt, "page"))),
        ("nothing", (300.0, 250.0)),
    ];
    for (what, (x, y)) in spots {
        let log = move_to(&mut rt, (x, y));
        assert!(
            log.contains(&format!("observer ({x}, {y})")),
            "over {what}: {log:?}"
        );
    }

    let log = hover(&mut rt, "mi-2");
    assert!(log.contains(&"hover mi-2 true".to_string()), "{log:?}");
    assert_eq!(focused(&rt), "mi-2");

    click_on(&mut rt, "si-0");
    assert!(rt.state.log.contains(&"press si-0".to_string()));

    rt.state.log.clear();
    click(&mut rt, (300.0, 250.0));
    let log = &rt.state.log;
    assert!(log.contains(&"dismiss".to_string()), "{log:?}");
    assert!(!log.iter().any(|line| line.starts_with("press")), "{log:?}");
}

#[test]
fn the_observer_hears_a_move_before_the_row_under_it_reports_its_hover() {
    let mut rt = menus(Menus {
        observer: true,
        ..Menus::default()
    });
    hover(&mut rt, "mi-0");
    let (x, y) = inside(rect(&rt, "mi-2"));
    let log = move_to(&mut rt, (x, y));
    let at = |line: &str| {
        log.iter()
            .position(|l| l == line)
            .unwrap_or_else(|| panic!("no {line:?} in {log:?}"))
    };
    let moved = at(&format!("observer ({x}, {y})"));
    assert!(moved < at("hover mi-0 false"), "{log:?}");
    assert!(moved < at("hover mi-2 true"), "{log:?}");
}

#[test]
fn a_row_hears_each_move_over_it_before_any_hover_report_that_move_caused() {
    for observer in [false, true] {
        let mut rt = menus(Menus {
            observer,
            ..Menus::default()
        });
        hover(&mut rt, "mi-0");
        let (x, y) = inside(rect(&rt, "mi-2"));
        let log = move_to(&mut rt, (x, y));
        let at = |line: &str| {
            log.iter()
                .position(|l| l == line)
                .unwrap_or_else(|| panic!("no {line:?} in {log:?}"))
        };
        let moved_over = at(&format!("over mi-2 ({x}, {y})"));
        assert!(moved_over < at("hover mi-0 false"), "{log:?}");
        assert!(moved_over < at("hover mi-2 true"), "{log:?}");
        assert!(!log.iter().any(|l| l.starts_with("over mi-0")), "{log:?}");

        let within = move_to(&mut rt, (x + 3.0, y));
        assert!(within.contains(&format!("over mi-2 ({}, {y})", x + 3.0)));
        assert!(!within.iter().any(|l| l.starts_with("hover")), "{within:?}");
    }
}

#[test]
fn a_right_to_left_root_or_submenu_mirrors_the_submenus_side_and_keys_stay_physical() {
    let rt = menus(Menus::default());
    let (trigger, menu) = (rect(&rt, "trigger"), rect(&rt, "menu"));
    let (more, sub) = (rect(&rt, "mi-more"), rect(&rt, "sub"));
    assert_eq!(menu[0], trigger[0]);
    assert_eq!(
        sub[0],
        more[0] + more[2],
        "left to right it opens rightward"
    );

    let mut rt = menus(Menus {
        root_rtl: true,
        ..Menus::default()
    });
    let (trigger, menu) = (rect(&rt, "trigger"), rect(&rt, "menu"));
    let (more, sub) = (rect(&rt, "mi-more"), rect(&rt, "sub"));
    assert_eq!(trigger[0], WINDOW.0 - 150.0 - trigger[2]);
    assert_eq!(menu[0] + menu[2], trigger[0] + trigger[2]);
    assert_eq!(sub[0] + sub[2], more[0], "right to left it opens leftward");

    key(&mut rt, Key::Right, false);
    key(&mut rt, Key::Left, false);
    assert_eq!(rt.state.log, ["menu key Right", "menu key Left"]);

    let rt = menus(Menus {
        sub_rtl: true,
        ..Menus::default()
    });
    let (more, sub) = (rect(&rt, "mi-more"), rect(&rt, "sub"));
    assert_eq!(sub[0] + sub[2], more[0], "the overlay's own flow decides");
}

#[derive(Default)]
struct Context {
    menu: Option<(f32, f32)>,
    rtl: bool,
    area_focusable: bool,
    handler_focuses_area: bool,
    action_moves_focus: bool,
    observer: Option<Observer>,
    log: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Observer {
    SecondaryOnly,
    WithPress,
}

const AREA: [f32; 4] = [120.0, 100.0, 150.0, 90.0];

fn context_view(s: &Context, _: &mut Cx<Context>) -> El {
    let button = |key: &'static str| el().key(key).focusable(true).size(70.0, 25.0);
    let handler_focuses_area = s.handler_focuses_area;
    let area = el()
        .key("area")
        .absolute(AREA[0], AREA[1])
        .unmirrored()
        .size(AREA[2], AREA[3])
        .focusable(s.area_focusable)
        .on_secondary_press(move |s: &mut Context, p, tx| {
            s.log
                .push(format!("area ({}, {}) by_keys={}", p.x, p.y, tx.by_keys()));
            s.menu = Some((p.x, p.y));
            let by_keys = tx.by_keys();
            let to = match (handler_focuses_area, by_keys) {
                (true, _) => "area",
                (false, true) => "item",
                (false, false) => "ctx",
            };
            tx.focus(to, by_keys);
            tx.instant();
        })
        .on_press(|s: &mut Context| s.log.push("press area".into()))
        .child(button("area-child").size(50.0, 25.0));
    let mut root = col()
        .w_full()
        .h_full()
        .on_secondary_press(|s: &mut Context, _, _| s.log.push("root secondary".into()))
        .child(button("before"))
        .child(area)
        .child(button("after"));
    if let Some((x, y)) = s.menu {
        let point = el()
            .key("point")
            .absolute(x, y)
            .unmirrored()
            .size(0.0, 0.0)
            .transition(Transition::none());
        let menu = col()
            .key("ctx")
            .role("menu")
            .focus_group()
            .focusable(true)
            .tab_index(-1)
            .transition(Transition::none())
            .anchored_fit("point", Side::Bottom, Align::Start, 0.0)
            .modal(true, |s: &mut Context| {
                s.log.push("dismiss".into());
                s.menu = None;
            })
            .on_key(|s: &mut Context, ev: &KeyEvent, tx| match ev.key {
                Key::Tab => {
                    s.menu = None;
                    tx.send_key(KeyEvent {
                        key: Key::Tab,
                        mods: ev.mods,
                    });
                    true
                }
                Key::Enter if s.action_moves_focus => {
                    s.menu = None;
                    tx.focus("after", true);
                    true
                }
                _ => false,
            })
            .child(
                el().key("item")
                    .role("menuitem")
                    .focusable(true)
                    .size(80.0, 25.0),
            );
        root = root.child(point).child(menu);
        if let Some(observer) = s.observer {
            let seen = el()
                .key("observer")
                .absolute(0.0, 0.0)
                .size(WINDOW.0, WINDOW.1)
                .on_secondary_press(|s: &mut Context, p, tx| {
                    s.log.push(format!("observer ({}, {})", p.x, p.y));
                    s.menu = Some((p.x, p.y));
                    tx.instant();
                });
            root = root.child(match observer {
                Observer::SecondaryOnly => seen,
                Observer::WithPress => {
                    seen.on_press(|s: &mut Context| s.log.push("press observer".into()))
                }
            });
        }
    }
    if s.rtl {
        root = root.dir(Direction::Rtl);
    }
    root
}

fn context(s: Context) -> Runtime<Context> {
    let mut rt = Runtime::new(s, context_view, WINDOW, Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn focus(rt: &mut Runtime<Context>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
}

const IN_AREA: (f32, f32) = (160.0, 140.0);

#[test]
fn by_keys_tells_the_menu_key_and_shift_f10_from_a_right_click() {
    let mut rt = context(Context::default());
    focus(&mut rt, "area-child");
    let child = rect(&rt, "area-child");
    let bottom_left = format!("({}, {})", child[0], child[1] + child[3]);

    right_click(&mut rt, IN_AREA);
    assert_eq!(
        rt.state.log,
        [format!("area ({}, {}) by_keys=false", IN_AREA.0, IN_AREA.1)]
    );
    assert_eq!(focused(&rt), "ctx");
    key(&mut rt, Key::Escape, false);
    assert_eq!(focused(&rt), "area-child", "the ring went with the press");

    for (opener, shift) in [(Key::ContextMenu, false), (Key::Function(10), true)] {
        focus(&mut rt, "area-child");
        rt.state.log.clear();
        key(&mut rt, opener, shift);
        assert_eq!(
            rt.state.log,
            [format!("area {bottom_left} by_keys=true")],
            "the focused element's bottom-left, heard by its ancestor"
        );
        assert_eq!(focused(&rt), "item(ring)");
        key(&mut rt, Key::Escape, false);
        assert_eq!(focused(&rt), "area-child(ring)");
    }
}

#[test]
fn the_modal_restores_the_focus_it_found_and_a_right_click_alone_moves_none() {
    let mut rt = context(Context::default());
    focus(&mut rt, "before");
    right_click(&mut rt, IN_AREA);
    key(&mut rt, Key::Escape, false);
    assert_eq!(focused(&rt), "before");

    let mut rt = context(Context::default());
    right_click(&mut rt, IN_AREA);
    key(&mut rt, Key::Escape, false);
    assert_eq!(focused(&rt), "", "nothing was focused, so nothing is");

    let mut rt = context(Context {
        handler_focuses_area: true,
        ..Context::default()
    });
    focus(&mut rt, "before");
    right_click(&mut rt, IN_AREA);
    key(&mut rt, Key::Escape, false);
    assert_eq!(
        focused(&rt),
        "area-child",
        "focus asked of an unfocusable area went to the first stop inside it"
    );
}

#[test]
fn an_area_the_opening_handler_focused_becomes_the_restore_target() {
    for dismiss in ["Escape", "outside press"] {
        let mut rt = context(Context {
            area_focusable: true,
            handler_focuses_area: true,
            ..Context::default()
        });
        focus(&mut rt, "before");
        right_click(&mut rt, IN_AREA);
        assert_eq!(focused(&rt), "item", "the modal then took focus itself");
        match dismiss {
            "Escape" => key(&mut rt, Key::Escape, false),
            _ => click(&mut rt, (20.0, 280.0)),
        }
        assert!(rt.state.menu.is_none());
        assert_eq!(focused(&rt), "area", "after {dismiss}");
    }
}

#[test]
fn native_context_restore_precedes_deferred_tab_in_both_directions() {
    for (shift, lands) in [(false, "area-child(ring)"), (true, "after(ring)")] {
        let mut rt = context(Context::default());
        focus(&mut rt, "before");
        right_click(&mut rt, IN_AREA);
        assert_eq!(focused(&rt), "ctx");
        key(&mut rt, Key::Tab, shift);
        rt.frame(FRAME);
        assert!(rt.state.menu.is_none());
        assert_eq!(
            focused(&rt),
            lands,
            "Tab moved on from the restored element"
        );
    }
}

#[test]
fn explicit_action_focus_wins_over_native_modal_restore() {
    let mut rt = context(Context {
        action_moves_focus: true,
        ..Context::default()
    });
    focus(&mut rt, "before");
    right_click(&mut rt, IN_AREA);
    key(&mut rt, Key::Down, false);
    key(&mut rt, Key::Enter, false);
    rt.frame(FRAME);
    assert!(rt.state.menu.is_none());
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn physical_point_anchor_stays_at_pointer_in_rtl_and_menu_still_clamps() {
    let rt = context(Context {
        menu: Some((100.0, 100.0)),
        ..Context::default()
    });
    assert_eq!(rect(&rt, "ctx")[..2], [100.0, 100.0]);

    let rt = context(Context {
        menu: Some((100.0, 100.0)),
        rtl: true,
        ..Context::default()
    });
    assert_eq!(rect(&rt, "point")[..2], [100.0, 100.0]);
    let menu = rect(&rt, "ctx");
    assert_eq!(menu[0] + menu[2], 100.0, "it opens leftward from the point");
    assert_eq!(menu[1], 100.0);

    for rtl in [false, true] {
        let rt = context(Context {
            menu: Some((390.0, 290.0)),
            rtl,
            ..Context::default()
        });
        assert_eq!(rect(&rt, "point")[..2], [390.0, 290.0]);
        let [x, y, w, h] = rect(&rt, "ctx");
        assert!(
            x >= 8.0 && y >= 8.0 && x + w <= WINDOW.0 - 8.0 && y + h <= WINDOW.1 - 8.0,
            "rtl {rtl}: {:?}",
            [x, y, w, h]
        );
    }
}

#[test]
fn a_right_click_elsewhere_reaches_no_handler_while_the_modal_is_open() {
    let mut rt = context(Context::default());
    right_click(&mut rt, IN_AREA);
    rt.state.log.clear();

    right_click(&mut rt, (300.0, 250.0));
    right_click(&mut rt, (AREA[0] + 5.0, AREA[1] + AREA[3] - 5.0));
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
    assert_eq!(rt.state.menu, Some(IN_AREA));

    click(&mut rt, (300.0, 250.0));
    assert_eq!(rt.state.log, ["dismiss"]);
}

#[test]
fn a_secondary_only_observer_after_the_modal_sees_every_right_click_and_moves_the_menu() {
    let mut rt = context(Context {
        observer: Some(Observer::SecondaryOnly),
        ..Context::default()
    });
    focus(&mut rt, "before");
    right_click(&mut rt, IN_AREA);
    rt.state.log.clear();

    let elsewhere = (AREA[0] + 5.0, AREA[1] + AREA[3] - 5.0);
    right_click(&mut rt, elsewhere);
    assert_eq!(
        rt.state.log,
        [format!("observer ({}, {})", elsewhere.0, elsewhere.1)]
    );
    assert_eq!(
        rect(&rt, "ctx")[..2],
        [elsewhere.0, elsewhere.1],
        "the menu moved in that frame"
    );
    assert_eq!(focused(&rt), "ctx", "the modal stayed mounted");

    rt.state.log.clear();
    let over_menu = inside(rect(&rt, "item"));
    right_click(&mut rt, over_menu);
    assert_eq!(
        rt.state.log,
        [format!("observer ({}, {})", over_menu.0, over_menu.1)],
        "it covers the menu too, so its handler tells the menu's rect apart"
    );

    rt.state.log.clear();
    click(&mut rt, (20.0, 280.0));
    assert_eq!(rt.state.log, ["dismiss"], "a left press reaches nothing");
    assert_eq!(focused(&rt), "before");
}

#[test]
fn an_observer_with_a_press_handler_swallows_the_outside_press() {
    let mut rt = context(Context {
        observer: Some(Observer::WithPress),
        ..Context::default()
    });
    right_click(&mut rt, IN_AREA);
    rt.state.log.clear();
    click(&mut rt, (20.0, 280.0));
    assert_eq!(rt.state.log, ["press observer"]);
    assert!(rt.state.menu.is_some(), "nothing dismissed the menu");
}

#[derive(Default)]
struct Ticks {
    due: Option<f64>,
    rearm: Option<f64>,
    rung: u64,
    rang_at: Vec<f64>,
    ticked_at: Vec<(u64, f64)>,
    menu_x: f32,
}

fn ticks_view(s: &Ticks, _: &mut Cx<Ticks>) -> El {
    let trigger = el()
        .key("trigger")
        .focusable(true)
        .size(80.0, 20.0)
        .absolute(s.menu_x, 10.0);
    let mut menu = col()
        .key("menu")
        .role("menu")
        .focus_group()
        .transition(Transition::none())
        .anchored("trigger", Side::Bottom, Align::Start, 4.0)
        .modal(true, |_: &mut Ticks| {})
        .child(
            el().key("mi-0")
                .role("menuitem")
                .focusable(true)
                .size(100.0, 20.0),
        );
    if s.rung > 0 {
        menu = menu.child(
            el().key(format!("menu/tick/{}", s.rung))
                .size(0.0, 0.0)
                .a11y_hidden()
                .transition(Transition::none())
                .on_layout_tx(|s: &mut Ticks, _, tx| s.ticked_at.push((s.rung, tx.clock()))),
        );
    }
    col().w_full().h_full().child(trigger).child(menu)
}

fn ticks_poll(s: &mut Ticks, now: f64, tx: &mut Tx) -> bool {
    match s.due {
        Some(due) if now >= due => {
            s.due = None;
            s.rung += 1;
            s.rang_at.push(now);
            if let Some(after) = s.rearm {
                tx.wake_at(now + after);
            }
            true
        }
        Some(due) => {
            tx.wake_at(due);
            false
        }
        None => false,
    }
}

fn ticks(s: Ticks) -> Runtime<Ticks> {
    let mut rt = Runtime::new(
        Ticks { menu_x: 10.0, ..s },
        ticks_view,
        WINDOW,
        Env::default(),
    );
    rt.poll = Some(ticks_poll);
    rt.frame(0.0);
    rt
}

const DUE: f64 = 0.5;
const REARM: f64 = 0.001;

fn one<T: Copy + std::fmt::Debug>(all: &[T]) -> T {
    let [only] = all[..] else {
        panic!("exactly one: {all:?}")
    };
    only
}

#[test]
fn a_tick_that_poll_rings_and_rearms_is_answered_one_timer_frame_after_the_ring() {
    let mut rt = ticks(Ticks {
        due: Some(DUE),
        rearm: Some(REARM),
        ..Ticks::default()
    });
    rt.frame(1.0);

    let rang = one(&rt.state.rang_at);
    let (ring, ticked) = one(&rt.state.ticked_at);
    println!("due {DUE}, rang at {rang}, ticked at {ticked}");
    assert_eq!(ring, 1);
    assert!(rang >= DUE, "never before it is due");
    assert!(rang <= DUE + TIMER_FRAME, "rung within a timer frame");
    assert!(ticked > rang, "the report is the frame after the ring");
    assert!(ticked <= rang + TIMER_FRAME + 1e-9, "{ticked}");
}

#[test]
fn without_the_rearm_the_answer_waits_for_the_end_of_a_long_frame() {
    let mut rt = ticks(Ticks {
        due: Some(DUE),
        ..Ticks::default()
    });
    rt.frame(1.0);

    let rang = one(&rt.state.rang_at);
    let (_, ticked) = one(&rt.state.ticked_at);
    println!("due {DUE}, rang at {rang}, ticked at {ticked}");
    assert!(rang <= DUE + TIMER_FRAME);
    assert!(ticked >= 1.0, "half a second late: {ticked}");
}

#[test]
fn stepped_frame_by_frame_a_tick_is_answered_the_frame_after_its_due_time_and_never_before() {
    let mut rt = ticks(Ticks {
        due: Some(0.1),
        rearm: Some(REARM),
        ..Ticks::default()
    });
    rt.frame(0.099);
    assert!(rt.state.rang_at.is_empty(), "not at 99 ms");
    rt.frame(0.001);
    assert_eq!(one(&rt.state.rang_at), 0.1);
    assert!(rt.state.ticked_at.is_empty(), "the answer waits a frame");
    rt.frame(FRAME);
    let (_, ticked) = one(&rt.state.ticked_at);
    assert!(ticked <= 0.1 + FRAME + 1e-9, "{ticked}");

    for _ in 0..5 {
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.ticked_at.len(), 1, "once per ring");
}

#[test]
fn a_tick_element_that_moves_with_its_menu_answers_again_for_the_same_ring() {
    let mut rt = ticks(Ticks {
        due: Some(0.1),
        rearm: Some(REARM),
        ..Ticks::default()
    });
    rt.frame(0.2);
    rt.frame(FRAME);
    assert_eq!(rt.state.ticked_at.len(), 1);

    rt.update(|s, _| s.menu_x = 60.0);
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    let rings: Vec<u64> = rt.state.ticked_at.iter().map(|(ring, _)| *ring).collect();
    assert_eq!(
        rings,
        [1, 1],
        "so whatever a tick runs has to be repeatable"
    );
}

/// A long modal menu that scrolls, opened at the point of a right-click, with a long submenu
/// beside its second row and an element that hears right-clicks across the whole window.
#[derive(Default)]
struct Wheel {
    menu: Option<(f32, f32)>,
    hears: RightClicks,
    pointer_is_over: [bool; 2],
    log: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum RightClicks {
    #[default]
    Unheard,
    HeardByAnElementMountedLast,
    HeardOnlyWhileThePointerIsOffTheMenus,
    HeardBelowRaisedMenus,
}

fn long_menu(key: &'static str, level: usize, hears: RightClicks) -> El {
    let rows = (0..40).map(move |i| {
        el().key(format!("{key}/{i}"))
            .focusable(true)
            .size(100.0, 20.0)
            .on_pointer_move_local(|_: &mut Wheel, _, tx| tx.live_only())
    });
    let menu = col()
        .key(key)
        .role("menu")
        .focus_group()
        .focusable(true)
        .tab_index(-1)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .max_h(120.0)
        .transition(Transition::none())
        .children(rows);
    match hears {
        RightClicks::HeardOnlyWhileThePointerIsOffTheMenus => {
            menu.on_hover_change(move |s: &mut Wheel, inside, _| s.pointer_is_over[level] = inside)
        }
        RightClicks::HeardBelowRaisedMenus => menu.raise(),
        RightClicks::Unheard | RightClicks::HeardByAnElementMountedLast => menu,
    }
}

fn wheel_view(s: &Wheel, _: &mut Cx<Wheel>) -> El {
    let area = el()
        .key("area")
        .absolute(0.0, 0.0)
        .size(WINDOW.0, WINDOW.1)
        .on_secondary_press(|s: &mut Wheel, p, tx| {
            s.menu = Some((p.x, p.y));
            tx.focus("ctx", false);
        });
    let root = col().w_full().h_full().child(area);
    let Some((x, y)) = s.menu else {
        return root;
    };
    let point = el()
        .key("point")
        .absolute(x, y)
        .size(0.0, 0.0)
        .transition(Transition::none());
    let menu = long_menu("ctx", 0, s.hears)
        .anchored_fit("point", Side::Bottom, Align::Start, 0.0)
        .modal(true, |s: &mut Wheel| {
            s.log.push("dismiss".into());
            s.menu = None;
        });
    let sub = long_menu("sub", 1, s.hears).anchored_fit("ctx/1", Side::Right, Align::Start, 0.0);
    let root = root.child(point).child(menu).child(sub);
    let observer = el()
        .key("observer")
        .absolute(0.0, 0.0)
        .size(WINDOW.0, WINDOW.1)
        .transition(Transition::none())
        .on_secondary_press(|s: &mut Wheel, p, _| {
            s.log.push(format!("observer ({}, {})", p.x, p.y));
        });
    match s.hears {
        RightClicks::Unheard => root,
        RightClicks::HeardOnlyWhileThePointerIsOffTheMenus if s.pointer_is_over.contains(&true) => {
            root
        }
        RightClicks::HeardByAnElementMountedLast
        | RightClicks::HeardOnlyWhileThePointerIsOffTheMenus
        | RightClicks::HeardBelowRaisedMenus => root.child(observer),
    }
}

fn long_menu_opened_at(hears: RightClicks, at: (f32, f32)) -> Runtime<Wheel> {
    let app = Wheel {
        hears,
        ..Wheel::default()
    };
    let mut rt = Runtime::new(app, wheel_view, WINDOW, Env::default());
    rt.frame(0.0);
    rt.pointer_move(at.0, at.1);
    rt.frame(FRAME);
    right_click(&mut rt, at);
    rt.frame(FRAME);
    rt.frame(FRAME);
    rt.state.log.clear();
    rt
}

fn wheel(rt: &mut Runtime<Wheel>, (x, y): (f32, f32)) {
    rt.wheel(x, y, -60.0);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
}

fn scrolled_by(rt: &Runtime<Wheel>, menu: &str) -> f32 {
    rect(rt, menu)[1] - rect(rt, &format!("{menu}/0"))[1]
}

const OFF_THE_MENUS: (f32, f32) = (300.0, 250.0);

#[test]
fn an_element_that_covers_the_window_and_is_mounted_after_a_menu_takes_the_wheel_over_it() {
    for (hears, scrolls) in [
        (RightClicks::Unheard, 60.0),
        (RightClicks::HeardByAnElementMountedLast, 0.0),
    ] {
        let mut rt = long_menu_opened_at(hears, (100.0, 50.0));
        let over_the_menu = inside(rect(&rt, "ctx"));
        rt.pointer_move(over_the_menu.0, over_the_menu.1);
        rt.frame(FRAME);
        wheel(&mut rt, over_the_menu);
        assert_eq!(scrolled_by(&rt, "ctx"), scrolls, "{hears:?}");
    }
}

#[test]
fn an_observer_unmounted_while_the_pointer_is_over_a_menu_lets_the_wheel_through_after_a_move() {
    let mut rt = long_menu_opened_at(
        RightClicks::HeardOnlyWhileThePointerIsOffTheMenus,
        (100.0, 50.0),
    );
    assert_eq!(
        rt.state.pointer_is_over,
        [true, false],
        "a menu that opens under a resting pointer reports its hover with no move"
    );
    for menu in ["ctx", "sub"] {
        let over = inside(rect(&rt, menu));
        rt.pointer_move(over.0, over.1);
        rt.frame(FRAME);
        wheel(&mut rt, over);
        assert_eq!(scrolled_by(&rt, menu), 60.0, "{menu}");
        right_click(&mut rt, over);
        assert!(rt.state.log.is_empty(), "over {menu}: {:?}", rt.state.log);
    }
    rt.pointer_move(OFF_THE_MENUS.0, OFF_THE_MENUS.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
    right_click(&mut rt, OFF_THE_MENUS);
    assert_eq!(rt.state.log, ["observer (300, 250)"]);
}

#[test]
fn that_observer_still_covers_a_menu_for_a_press_or_a_wheel_that_no_move_came_before() {
    let below_the_window_room = (100.0, 280.0);
    let mut rt = long_menu_opened_at(
        RightClicks::HeardOnlyWhileThePointerIsOffTheMenus,
        below_the_window_room,
    );
    let menu = rect(&rt, "ctx");
    assert_eq!(menu[1] + menu[3], 280.0, "the menu flipped above the point");
    assert_eq!(
        rt.state.pointer_is_over,
        [false, false],
        "the pointer rests on the menu's bottom edge, which is outside it"
    );

    let over_the_menu = inside(menu);
    right_click(&mut rt, over_the_menu);
    assert_eq!(
        rt.state.log,
        [format!(
            "observer ({}, {})",
            over_the_menu.0, over_the_menu.1
        )],
        "hover follows moves only, so the observer is still mounted over the menu"
    );
    wheel(&mut rt, over_the_menu);
    assert_eq!(scrolled_by(&rt, "ctx"), 0.0);
}

#[test]
fn raised_menus_take_the_wheel_and_the_pointer_above_an_observer_mounted_after_them() {
    let mut rt = long_menu_opened_at(RightClicks::HeardBelowRaisedMenus, (100.0, 50.0));
    assert_eq!(rect(&rt, "ctx")[..2], [100.0, 50.0], "still at its anchor");
    let (menu, sub) = (rect(&rt, "ctx"), rect(&rt, "sub"));
    assert_eq!(
        sub[0],
        menu[0] + menu[2],
        "the submenu still beside its row"
    );

    for menu in ["ctx", "sub"] {
        let over = inside(rect(&rt, menu));
        wheel(&mut rt, over);
        assert_eq!(scrolled_by(&rt, menu), 60.0, "{menu}, with no move first");
        right_click(&mut rt, over);
        assert!(rt.state.log.is_empty(), "over {menu}: {:?}", rt.state.log);
    }

    right_click(&mut rt, OFF_THE_MENUS);
    assert_eq!(rt.state.log, ["observer (300, 250)"]);
    rt.state.log.clear();
    click(&mut rt, OFF_THE_MENUS);
    assert_eq!(rt.state.log, ["dismiss"], "a left press still dismisses");
}

/// Content 120 points tall inside a scroll view 48 points tall.
#[derive(Default)]
struct Clipped {
    laid_out: Option<[f32; 4]>,
    drawn: Option<[f32; 4]>,
    right_clicks: usize,
}

fn clipped_view(_: &Clipped, _: &mut Cx<Clipped>) -> El {
    let content = el()
        .key("content")
        .size(300.0, 120.0)
        .on_layout(|s: &mut Clipped, rect| s.laid_out = Some(rect))
        .on_drawn_layout(|s: &mut Clipped, rect| s.drawn = Some(rect))
        .on_secondary_press(|s: &mut Clipped, _, _| s.right_clicks += 1);
    let scroll_view = col()
        .key("scroll-view")
        .absolute(20.0, 20.0)
        .size(300.0, 48.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content);
    col().w_full().h_full().child(scroll_view)
}

#[test]
fn no_layout_report_clips_an_element_to_its_scroll_view_though_its_presses_are_clipped() {
    let mut rt = Runtime::new(Clipped::default(), clipped_view, WINDOW, Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    let whole = [20.0, 20.0, 300.0, 120.0];
    assert_eq!(rt.state.laid_out, Some(whole));
    assert_eq!(rt.state.drawn, Some(whole));
    assert_eq!(rect(&rt, "content"), whole);

    right_click(&mut rt, (30.0, 30.0));
    assert_eq!(rt.state.right_clicks, 1);
    let below_the_scroll_view = (30.0, 100.0);
    right_click(&mut rt, below_the_scroll_view);
    assert_eq!(rt.state.right_clicks, 1, "the hidden part takes no press");
}

#[test]
fn a_drawn_layout_report_follows_a_scroll_and_cx_layout_does_not() {
    #[derive(Default)]
    struct Scrolled {
        drawn: Option<[f32; 4]>,
        read_in_the_view: Option<[f32; 4]>,
    }
    fn view(_: &Scrolled, cx: &mut Cx<Scrolled>) -> El {
        let read = cx.layout("content");
        let content = el().key("content").size(300.0, 120.0).on_drawn_layout(
            move |s: &mut Scrolled, rect| {
                s.drawn = Some(rect);
                s.read_in_the_view = read;
            },
        );
        let scroll_view = col()
            .key("scroll-view")
            .absolute(20.0, 20.0)
            .size(300.0, 100.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(el().size(10.0, 80.0))
            .child(content)
            .child(el().size(10.0, 400.0));
        col().w_full().h_full().child(scroll_view)
    }
    let mut rt = Runtime::new(Scrolled::default(), view, WINDOW, Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.drawn, Some([20.0, 100.0, 300.0, 120.0]));

    rt.wheel(30.0, 30.0, -50.0);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.drawn, Some([20.0, 50.0, 300.0, 120.0]));
    assert_eq!(rect(&rt, "content"), [20.0, 50.0, 300.0, 120.0]);
    assert_eq!(
        rt.state.read_in_the_view,
        Some([20.0, 100.0, 300.0, 120.0]),
        "`Cx::layout` is where layout put it, before scrolling"
    );
}
