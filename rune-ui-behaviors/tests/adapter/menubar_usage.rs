use crate::common;

use common::drive::{
    FRAME, SHIFT, center, click, focus, focused, has, hover, node, plain, rect, states,
};
use common::menubar::{App, ITEM, clamped, disabled, editor, leaf, runtime, vertical};
use rune::rune_json::Value;
use rune::{Key, Runtime};

fn item(name: &str) -> String {
    format!("editor/row/{name}")
}

fn menu(name: &str) -> String {
    format!("editor/sub/{name}")
}

fn open_menus(rt: &Runtime<App>) -> Vec<String> {
    fn walk(n: &Value, out: &mut Vec<String>) {
        if n["role"] == "menu" {
            out.push(n["name"].as_str().unwrap_or_default().to_owned());
        }
        for child in n["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn expanded(rt: &Runtime<App>, name: &str) -> bool {
    states(&node(rt, &item(name))).contains(&"expanded")
}

fn enter(rt: &mut Runtime<App>) {
    focus(rt, "before");
    plain(rt, Key::Tab);
    assert_eq!(focused(rt), format!("{}(ring)", item("File")));
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

#[test]
fn the_bar_is_a_named_menubar_of_menu_items_that_open_menus() {
    let rt = runtime(App::default());
    let bar = node(&rt, "editor");
    assert_eq!(bar["role"], "menu-bar");
    assert_eq!(bar["name"], "Editor");
    assert_eq!(bar["orientation"], "horizontal");
    let file = node(&rt, &item("File"));
    assert_eq!(file["role"], "menu-item");
    assert_eq!(file["name"], "File");
    assert_eq!(file["hasPopup"], "menu");
    assert!(states(&file).contains(&"collapsed"));
    assert_eq!(file["position"], 1);
    assert_eq!(node(&rt, &item("Help"))["position"], 5);
    assert!(states(&node(&rt, &item("Help"))).contains(&"disabled"));
}

#[test]
fn the_bar_is_one_tab_stop_that_comes_back_to_the_item_used_last() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after(ring)");
    common::drive::key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), format!("{}(ring)", item("File")));
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
    plain(&mut rt, Key::Tab);
    common::drive::key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
}

#[test]
fn left_and_right_move_along_the_bar_and_home_goes_to_the_first() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    for (key, to) in [
        (Key::Right, "Edit"),
        (Key::Right, "View"),
        (Key::Left, "Edit"),
        (Key::Home, "File"),
        (Key::Left, "Help"),
        (Key::End, "Help"),
    ] {
        plain(&mut rt, key.clone());
        assert_eq!(focused(&rt), format!("{}(ring)", item(to)), "{key:?}");
    }
    assert_eq!(open_menus(&rt), Vec::<String>::new());
}

#[test]
fn with_a_clamped_edge_left_on_the_first_item_stays() {
    let mut rt = runtime(App::new(clamped()));
    enter(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), format!("{}(ring)", item("File")));
}

#[test]
fn down_enter_and_space_open_a_menu_on_its_first_item_and_escape_returns_to_its_item() {
    for key in [Key::Down, Key::Enter, Key::Text(" ".into())] {
        let mut rt = runtime(App::default());
        enter(&mut rt);
        plain(&mut rt, key.clone());
        assert_eq!(open_menus(&rt), ["File"], "{key:?}");
        assert_eq!(
            focused(&rt),
            format!("{}(ring)", item("New Tab")),
            "{key:?}"
        );
        assert!(expanded(&rt, "File"), "{key:?}");
        let file = node(&rt, &item("File"));
        let controls: Vec<&str> = file["controls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(controls, [menu("File")], "{key:?}");
        plain(&mut rt, Key::Escape);
        assert_eq!(open_menus(&rt), Vec::<String>::new(), "{key:?}");
        assert_eq!(focused(&rt), format!("{}(ring)", item("File")), "{key:?}");
    }
}

#[test]
fn up_opens_a_menu_on_its_last_item() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Up);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Print…")));
}

#[test]
fn right_in_an_open_menu_opens_the_next_menu_and_left_the_previous_one() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert_eq!(open_menus(&rt), ["Edit"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Undo")));
    assert!(expanded(&rt, "Edit") && !expanded(&rt, "File"));
    plain(&mut rt, Key::Left);
    assert_eq!(open_menus(&rt), ["File"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("New Tab")));
    plain(&mut rt, Key::Left);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(
        focused(&rt),
        format!("{}(ring)", item("Help")),
        "the disabled item takes focus and opens nothing"
    );
}

#[test]
fn right_on_a_submenu_item_opens_it_and_on_an_item_in_it_moves_to_the_next_menu() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert_eq!(open_menus(&rt), ["File", "Share"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Email link")));
    plain(&mut rt, Key::Left);
    assert_eq!(open_menus(&rt), ["File"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Share")));
    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Right);
    assert_eq!(open_menus(&rt), ["Edit"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Undo")));
}

#[test]
fn tab_and_shift_tab_in_an_open_menu_close_it_and_leave_the_bar() {
    for (mods, lands) in [
        (common::drive::SHIFT, "before"),
        (rune::Mods::default(), "after"),
    ] {
        let mut rt = runtime(App::default());
        enter(&mut rt);
        plain(&mut rt, Key::Right);
        plain(&mut rt, Key::Down);
        common::drive::key(&mut rt, Key::Tab, mods);
        assert_eq!(open_menus(&rt), Vec::<String>::new());
        assert_eq!(focused(&rt), format!("{lands}(ring)"));
    }
}

#[test]
fn choosing_an_item_runs_it_closes_the_menu_and_focuses_its_item() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["New Window"]);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), format!("{}(ring)", item("File")));
}

#[test]
fn a_press_opens_a_menu_on_the_menu_itself_and_a_press_on_its_item_closes_it() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    assert_eq!(open_menus(&rt), ["File"]);
    assert_eq!(focused(&rt), menu("File"));
    click(&mut rt, &item("File"));
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), item("File"));
}

#[test]
fn while_a_menu_is_open_the_pointer_on_another_item_opens_its_menu() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    hover(&mut rt, &item("View"));
    settle(&mut rt);
    assert_eq!(open_menus(&rt), ["View"]);
    assert_eq!(focused(&rt), menu("View"));
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Show bookmarks")));
}

#[test]
fn pressing_the_item_whose_menu_the_pointer_opened_keeps_it_open_with_focus_in_it() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    click(&mut rt, &item("Edit"));
    assert_eq!(open_menus(&rt), ["Edit"]);
    assert_eq!(focused(&rt), menu("Edit"));
    click(&mut rt, &item("Edit"));
    assert_eq!(open_menus(&rt), Vec::<String>::new());
}

#[test]
fn the_pointer_on_a_disabled_item_closes_the_menu_and_the_next_item_opens_its_own() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    hover(&mut rt, &item("Help"));
    settle(&mut rt);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), item("Help"));
    hover(&mut rt, &item("View"));
    settle(&mut rt);
    assert_eq!(open_menus(&rt), ["View"]);
}

#[test]
fn the_pointer_opens_nothing_while_every_menu_is_closed() {
    let mut rt = runtime(App::default());
    hover(&mut rt, &item("File"));
    hover(&mut rt, &item("Edit"));
    settle(&mut rt);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
}

#[test]
fn a_press_outside_closes_the_menu_and_reaches_nothing() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    assert!(
        !has(&rt, "outside"),
        "the page is hidden while the bar is modal"
    );
    let at = {
        let mut closed = runtime(App::default());
        closed.frame(FRAME);
        center(&closed, "outside")
    };
    rt.pointer_move(at.0, at.1);
    rt.frame(FRAME);
    rt.pointer_down(at.0, at.1);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(rt.state.outside_presses, 0);
    click(&mut rt, "outside");
    assert_eq!(rt.state.outside_presses, 1);
}

#[test]
fn crossing_another_item_on_the_way_to_the_open_menu_keeps_the_menu_and_resting_switches() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("File"));
    let [x, y, w, h] = common::drive::rect(&rt, &item("File"));
    rt.pointer_move(x + w - 6.0, y + 6.0);
    rt.frame(FRAME);
    let edit = common::drive::rect(&rt, &item("Edit"));
    rt.pointer_move(edit[0] + 8.0, edit[1] + edit[3] - 4.0);
    rt.frame(FRAME);
    assert_eq!(open_menus(&rt), ["File"], "heading down to File's menu");
    assert_eq!(h, ITEM.1);
    rt.frame(0.11);
    settle(&mut rt);
    assert_eq!(open_menus(&rt), ["Edit"], "the crossing rested out");
}

#[test]
fn checkbox_and_radio_items_read_their_state_in_a_bars_menu() {
    let mut rt = runtime(App::default());
    click(&mut rt, &item("Profiles"));
    let ines = node(&rt, &item("Inès"));
    assert_eq!(ines["role"], "menu-item-radio");
    assert!(states(&ines).contains(&"checked"));
    click(&mut rt, &item("Kofi"));
    assert_eq!(rt.state.log, ["Kofi"]);
    assert!(states(&node(&rt, &item("Kofi"))).contains(&"checked"));
    assert!(states(&node(&rt, &item("Inès"))).contains(&"unchecked"));
}

#[test]
fn right_to_left_left_moves_to_the_next_item() {
    let mut rt = runtime(App {
        rtl: true,
        ..App::default()
    });
    enter(&mut rt);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), format!("{}(ring)", item("File")));
}

#[test]
fn a_vertical_bar_moves_on_up_and_down_and_opens_its_menu_beside_the_item() {
    let mut rt = runtime(App::new(vertical()));
    assert_eq!(node(&rt, "editor")["orientation"], "vertical");
    enter(&mut rt);
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Undo")));
    let [mx, ..] = common::drive::rect(&rt, &menu("Edit"));
    let [ix, _, iw, _] = common::drive::rect(&rt, &item("Edit"));
    assert!(
        mx >= ix + iw - 1.0,
        "the menu at {mx} starts past the item's end {}",
        ix + iw
    );
    plain(&mut rt, Key::Left);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
}

#[test]
fn a_disabled_bar_keeps_its_tab_stop_and_opens_nothing() {
    let mut rt = runtime(App::default());
    rt.update(|s, tx| {
        rune_ui_behaviors::Menubar::dispatch(
            &common::menubar::editor(),
            s,
            ui_behaviors::menubar::Input::SetDisabled(true),
            tx,
        )
    });
    rt.frame(FRAME);
    enter(&mut rt);
    assert!(states(&node(&rt, &item("File"))).contains(&"disabled"));
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), format!("{}(ring)", item("Edit")));
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    click(&mut rt, &item("View"));
    assert_eq!(open_menus(&rt), Vec::<String>::new());
}

#[test]
fn typing_a_letter_focuses_the_next_item_that_starts_with_it() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    common::drive::typed(&mut rt, "p");
    assert_eq!(focused(&rt), format!("{}(ring)", item("Profiles")));
}

#[test]
fn focus_moves_to_the_bars_tab_stop() {
    let mut rt = runtime(App::default());
    focus(&mut rt, "after");
    rt.update(|s, tx| {
        common::menubar::editor().focus(s, tx);
    });
    rt.frame(FRAME);
    assert_eq!(focused(&rt), format!("{}(ring)", item("File")));
}

#[test]
fn space_while_typing_in_a_menu_adds_to_the_search() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Enter);
    for letter in ["n", "e", "w"] {
        common::drive::typed(&mut rt, letter);
    }
    common::drive::space(&mut rt);
    assert_eq!(
        rt.state.log,
        Vec::<String>::new(),
        "\"new \" matches New Tab"
    );
    assert_eq!(open_menus(&rt), ["File"]);
    assert_eq!(focused(&rt), format!("{}(ring)", item("New Tab")));
}

fn press_and_hold_onto(rt: &mut Runtime<App>, to: &str) -> (f32, f32) {
    hover(rt, &item("File"));
    let (x, y) = center(rt, &item("File"));
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert_eq!(open_menus(rt), ["File"], "it opens as the button goes down");
    rt.frame(0.25);
    let (x, y) = center(rt, to);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    (x, y)
}

#[test]
fn a_press_held_on_an_item_and_released_over_a_menu_item_runs_it() {
    let mut rt = runtime(App::default());
    let (x, y) = press_and_hold_onto(&mut rt, &item("New Tab"));
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.log, ["New Tab"]);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), item("File"));
}

#[test]
fn a_held_press_released_on_its_item_or_off_the_bar_and_menu_runs_nothing() {
    let mut rt = runtime(App::default());
    let (x, y) = press_and_hold_onto(&mut rt, &item("File"));
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(open_menus(&rt), ["File"]);
    assert_eq!(focused(&rt), menu("File"));

    let mut rt = runtime(App::default());
    let _ = press_and_hold_onto(&mut rt, &item("New Tab"));
    let (x, y) = center(&rt, "outside");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    hover(&mut rt, &item("New Window"));
    settle(&mut rt);
    assert_eq!(
        rt.state.log,
        Vec::<String>::new(),
        "the release on the page"
    );
    assert_eq!(open_menus(&rt), ["File"]);

    let mut rt = runtime(App::default());
    let (x, y) = press_and_hold_onto(&mut rt, &item("New Tab"));
    rt.cancel_pointer();
    settle(&mut rt);
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.log, Vec::<String>::new(), "a cancelled press");
    assert_eq!(open_menus(&rt), ["File"]);
}

#[test]
fn a_held_press_runs_the_item_it_comes_up_over_wherever_the_pointer_last_moved() {
    let mut rt = runtime(App::default());
    let (x, y) = press_and_hold_onto(&mut rt, &item("New Tab"));
    rt.pointer_up(x + 1.0, y);
    settle(&mut rt);
    assert_eq!(rt.state.log, ["New Tab"], "a point from the last move");
    assert_eq!(open_menus(&rt), Vec::<String>::new());

    let mut rt = runtime(App::default());
    let _ = press_and_hold_onto(&mut rt, &item("File"));
    let (x, y) = center(&rt, &item("New Tab"));
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.log, ["New Tab"], "no move over it before");
    assert_eq!(open_menus(&rt), Vec::<String>::new());
}

#[test]
fn a_held_press_runs_its_item_with_the_frames_clock_and_focus_as_a_key_does() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Enter);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["New Tab"], "a key");
    let (_, by_key) = rt.state.invoked_with.clone().unwrap();
    assert_eq!(by_key, Some(item("New Tab")), "a key");

    let mut rt = runtime(App::default());
    let (x, y) = press_and_hold_onto(&mut rt, &item("New Tab"));
    let mut before = 0.0;
    rt.update(|_, tx| before = tx.clock());
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.log, ["New Tab"], "a release");
    let (clock, by_release) = rt.state.invoked_with.clone().unwrap();
    assert!(before >= 0.25 && clock >= before, "{clock} after {before}");
    assert_eq!(by_release, by_key, "a release");
}

#[test]
fn assistive_technologys_click_and_expand_open_a_menu_on_its_first_item() {
    use rune::rune_a11y::Action;
    for action in [Action::Click, Action::Expand] {
        let mut rt = runtime(App::default());
        enter(&mut rt);
        assert!(rt.accessibility_action(&item("File"), action, None));
        settle(&mut rt);
        assert_eq!(open_menus(&rt), ["File"], "{action:?}");
        assert_eq!(
            focused(&rt),
            format!("{}(ring)", item("New Tab")),
            "{action:?}"
        );
    }
}

#[test]
fn assistive_technologys_click_and_expand_land_where_enter_does_on_a_disabled_first_item() {
    use rune::rune_a11y::Action;
    let opened = |open: &dyn Fn(&mut Runtime<App>)| {
        let mut app = App::default();
        app.rows[0].sub.insert(0, disabled(leaf("Unavailable")));
        let mut rt = runtime(app);
        enter(&mut rt);
        open(&mut rt);
        settle(&mut rt);
        assert_eq!(open_menus(&rt), ["File"]);
        focused(&rt)
    };
    let by_enter = opened(&|rt| plain(rt, Key::Enter));
    assert_eq!(by_enter, format!("{}(ring)", item("Unavailable")));
    for action in [Action::Click, Action::Expand] {
        let by_action = opened(&|rt| assert!(rt.accessibility_action(&item("File"), action, None)));
        assert_eq!(by_action, by_enter, "{action:?}");
    }
}

#[test]
fn a_press_on_the_bar_beside_its_items_closes_the_menu_and_reaches_nothing() {
    let mut rt = runtime(App::default());
    enter(&mut rt);
    plain(&mut rt, Key::Enter);
    let [x, y, w, h] = rect(&rt, "editor");
    let [help_x, _, help_w, _] = rect(&rt, &item("Help"));
    let (at_x, at_y) = ((help_x + help_w + x + w) / 2.0, y + h / 2.0);
    rt.pointer_move(at_x, at_y);
    rt.frame(FRAME);
    rt.pointer_down(at_x, at_y);
    rt.pointer_up(at_x, at_y);
    settle(&mut rt);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt), item("File"));
    assert_eq!(rt.state.outside_presses, 0);
}

#[test]
fn a_menu_the_app_opens_gives_focus_back_to_the_control_focused_then() {
    use ui_behaviors::menubar::Input;
    use ui_behaviors::popup::{CloseReason, Opener};
    for close in ["Escape", "the app", "Tab"] {
        let mut rt = runtime(App::default());
        focus(&mut rt, "before");
        rt.update(|s, tx| {
            let open = Input::Open {
                item: "File",
                by: Opener::Programmatic,
            };
            common::menubar::editor().dispatch(s, open, tx);
        });
        settle(&mut rt);
        assert_eq!(focused(&rt), item("New Tab"), "{close}");
        match close {
            "Escape" => plain(&mut rt, Key::Escape),
            "Tab" => plain(&mut rt, Key::Tab),
            _ => {
                rt.update(|s, tx| {
                    let close = Input::Close(CloseReason::Programmatic);
                    common::menubar::editor().dispatch(s, close, tx);
                });
                settle(&mut rt);
            }
        }
        assert_eq!(open_menus(&rt), Vec::<String>::new(), "{close}");
        let expected = match close {
            "Tab" => "after(ring)",
            _ => "before",
        };
        assert_eq!(focused(&rt), expected, "{close}");
    }
}

#[test]
fn a_menu_the_app_opens_gives_focus_back_to_a_control_keyed_under_the_bars_scope() {
    use ui_behaviors::menubar::Input;
    use ui_behaviors::popup::Opener;
    let control = "editor/toolbar/format";
    let mut rt = runtime(App {
        toolbar: true,
        ..App::default()
    });
    focus(&mut rt, control);
    rt.update(|s, tx| {
        let open = Input::Open {
            item: "Edit",
            by: Opener::Programmatic,
        };
        editor().dispatch(s, open, tx);
    });
    settle(&mut rt);
    assert_eq!(open_menus(&rt), ["Edit"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(open_menus(&rt), Vec::<String>::new());
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), control);
}

#[test]
fn a_menu_the_app_opens_gives_focus_to_its_item_when_the_control_focused_then_is_gone() {
    use ui_behaviors::menubar::Input;
    use ui_behaviors::popup::Opener;
    let cases = [
        ("a row of the menu it replaced", "Edit", "View"),
        ("a row of the menu it opened again", "File", "Edit"),
        ("an item the app removed", "Edit", "Profiles"),
        ("a control the app removed", "Edit", "View"),
    ];
    for (gone, open, next) in cases {
        let mut rt = runtime(App {
            spare: true,
            ..App::default()
        });
        match gone {
            "an item the app removed" => focus(&mut rt, "editor/row/View"),
            "a control the app removed" => focus(&mut rt, "spare"),
            _ => {
                enter(&mut rt);
                plain(&mut rt, Key::Enter);
            }
        }
        rt.update(|s, tx| {
            let input = Input::Open {
                item: open,
                by: Opener::Programmatic,
            };
            editor().dispatch(s, input, tx);
        });
        settle(&mut rt);
        rt.update(|s, _| {
            s.spare = false;
            if gone == "an item the app removed" {
                s.rows.retain(|row| row.name != "View");
            }
        });
        settle(&mut rt);
        plain(&mut rt, Key::Escape);
        assert_eq!(open_menus(&rt), Vec::<String>::new(), "{gone}");
        let back = focused(&rt);
        assert_eq!(back.trim_end_matches("(ring)"), item(open), "{gone}");
        plain(&mut rt, Key::Right);
        assert_eq!(focused(&rt), format!("{}(ring)", item(next)), "{gone}");
    }
}
