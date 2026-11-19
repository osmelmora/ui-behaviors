mod common;

use behaviors::menu::Input;
use behaviors::popup::Opener;
use behaviors::safe_area::Point;
use common::drive::{
    FRAME, SHIFT, click, focus, focused, hover, key, mounted, node, plain, rect, settle, states,
    wheel_scrolls,
};
use common::menus::{ACTIVE_MARK_PREFIX, App, AreaIn, SIZE, edit, files, forty_rows, runtime};
use rune::{Key, Mods, Runtime};

fn with_area() -> Runtime<App> {
    runtime(App {
        area: Some(AreaIn::Page),
        ..App::default()
    })
}

fn right_click(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

const BELOW_THE_AREAS_BUTTONS: f32 = 30.0;

fn in_area(rt: &Runtime<App>, dx: f32) -> (f32, f32) {
    let [x, y, _, h] = rect(rt, "files");
    (x + dx, y + h - BELOW_THE_AREAS_BUTTONS)
}

fn menu_corner(rt: &Runtime<App>) -> (f32, f32) {
    let [x, y, _, _] = rect(rt, "files-popup");
    (x, y)
}

fn close_to((x, y): (f32, f32), (to_x, to_y): (f32, f32)) -> bool {
    (x - to_x).abs() <= 1.0 && (y - to_y).abs() <= 1.0
}

fn active(rt: &Runtime<App>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key?.strip_prefix(ACTIVE_MARK_PREFIX).map(str::to_owned))
        .collect()
}

#[test]
fn a_right_click_opens_the_menu_at_the_pointer_with_focus_on_the_menu_itself() {
    let mut rt = with_area();
    focus(&mut rt, "before");
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);

    assert_eq!(focused(&rt), "files-popup", "no item, no ring");
    assert!(close_to(menu_corner(&rt), at), "{:?}", menu_corner(&rt));
    assert!(active(&rt).is_empty());
    let menu = node(&rt, "files-popup");
    assert_eq!(menu["role"], "menu");
    assert_eq!(menu["name"], "File actions");
    assert!(states(&menu).contains(&"modal"), "{menu:#}");

    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "files/row/New(ring)");
    plain(&mut rt, Key::Escape);
    assert!(!mounted(&rt, "files-popup"));
    assert_eq!(focused(&rt), "before", "what held focus before the open");
}

#[test]
fn a_right_click_with_nothing_focused_leaves_nothing_focused_after_the_menu_closes() {
    let mut rt = with_area();
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    assert_eq!(focused(&rt), "files-popup");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "", "a right-click never focused the area");
}

#[test]
fn the_menu_key_and_shift_f10_open_on_the_first_item_at_the_focused_elements_bottom_left() {
    for (opener, mods) in [
        (Key::ContextMenu, Mods::default()),
        (Key::Function(10), SHIFT),
    ] {
        let mut rt = with_area();
        focus(&mut rt, "second");
        let [x, y, _, h] = rect(&rt, "second");
        key(&mut rt, opener.clone(), mods);

        assert_eq!(focused(&rt), "files/row/New(ring)", "{opener:?}");
        assert!(
            close_to(menu_corner(&rt), (x, y + h)),
            "{:?}",
            menu_corner(&rt)
        );
        assert_eq!(active(&rt), ["New"]);

        plain(&mut rt, Key::Escape);
        assert!(!mounted(&rt, "files-popup"));
        assert_eq!(focused(&rt), "second(ring)");
    }
}

#[test]
fn right_to_left_the_keyboard_opens_the_menu_under_the_focused_element_at_its_right_edge() {
    for (opener, mods) in [
        (Key::ContextMenu, Mods::default()),
        (Key::Function(10), SHIFT),
    ] {
        let mut rt = runtime(App {
            area: Some(AreaIn::Page),
            rtl: true,
            ..App::default()
        });
        focus(&mut rt, "second");
        let [x, y, w, h] = rect(&rt, "second");
        key(&mut rt, opener.clone(), mods);

        assert_eq!(focused(&rt), "files/row/New(ring)", "{opener:?}");
        let [menu_x, menu_y, menu_w, _] = rect(&rt, "files-popup");
        assert!(
            close_to((menu_x + menu_w, menu_y), (x + w, y + h)),
            "{opener:?}: the menu at {:?}, the element at {:?}",
            [menu_x, menu_y, menu_w],
            [x, y, w, h]
        );
    }
}

#[test]
fn with_no_room_below_the_keyboard_opens_the_menu_above_the_focused_element_not_over_it() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Scroller),
        ..App::default()
    });
    focus(&mut rt, "second");
    let [x, y, _, h] = rect(&rt, "second");
    key(&mut rt, Key::ContextMenu, Mods::default());

    let [menu_x, menu_y, _, menu_h] = rect(&rt, "files-popup");
    assert!(y + h + menu_h > SIZE.1, "no room under the element at {y}");
    assert!(
        close_to((menu_x, menu_y + menu_h), (x, y)),
        "the menu's bottom is the element's top: {:?}",
        [menu_x, menu_y, menu_h]
    );
}

#[test]
fn a_right_click_inside_the_area_while_open_moves_the_menu_there_in_one_frame() {
    for animated in [false, true] {
        let mut rt = runtime(App {
            area: Some(AreaIn::Page),
            animated,
            ..App::default()
        });
        focus(&mut rt, "before");
        let first = in_area(&rt, 40.0);
        right_click(&mut rt, first);
        rt.frame(1.0);
        plain(&mut rt, Key::Down);
        plain(&mut rt, Key::Down);
        plain(&mut rt, Key::Right);
        assert_eq!(focused(&rt), "files/row/Mail(ring)");

        let second = in_area(&rt, 250.0);
        rt.secondary_down(second.0, second.1);
        rt.secondary_up(second.0, second.1);
        rt.frame(FRAME);
        assert!(
            close_to(menu_corner(&rt), second),
            "animated {animated}: {:?}",
            menu_corner(&rt)
        );
        rt.frame(FRAME);
        rt.frame(1.0);
        assert!(!mounted(&rt, "files/sub/Share"), "it opened afresh");
        assert_eq!(focused(&rt), "files-popup");
        assert!(active(&rt).is_empty());

        plain(&mut rt, Key::Escape);
        assert_eq!(
            focused(&rt),
            "before",
            "the first open's restore target holds"
        );
    }
}

#[test]
fn a_menu_reopened_while_it_is_still_leaving_opens_at_the_new_point_at_once() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        animated: true,
        ..App::default()
    });
    let first = in_area(&rt, 40.0);
    right_click(&mut rt, first);
    rt.frame(1.0);
    rt.key(rune::KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);

    let second = in_area(&rt, 250.0);
    rt.secondary_down(second.0, second.1);
    rt.secondary_up(second.0, second.1);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(close_to(menu_corner(&rt), second), "{:?}", menu_corner(&rt));
}

#[test]
fn a_right_click_over_the_open_menu_does_nothing() {
    let mut rt = with_area();
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    let before = menu_corner(&rt);

    for over in ["files/row/Export", "files/row/Mail"] {
        let [x, y, w, h] = rect(&rt, over);
        right_click(&mut rt, (x + w / 2.0, y + h / 2.0));
        assert_eq!(menu_corner(&rt), before, "over {over}");
        assert!(mounted(&rt, "files/sub/Share"));
    }
}

#[test]
fn the_wheel_scrolls_a_long_context_menu() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        entries: forty_rows(),
        ..App::default()
    });
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    settle(&mut rt);
    let scrolled = wheel_scrolls(&mut rt, "files-popup", "files/row/Row 0");
    assert!(scrolled > 50.0, "the menu scrolled by {scrolled}");
}

#[test]
fn a_right_click_or_a_press_anywhere_else_closes_the_menu_and_reaches_nothing() {
    for button in ["secondary", "primary"] {
        let mut rt = with_area();
        focus(&mut rt, "before");
        let at = in_area(&rt, 40.0);
        right_click(&mut rt, at);
        assert!(mounted(&rt, "files-popup"));

        let [x, y, w, h] = rect(&rt, "outside");
        let outside = (x + w / 2.0, y + h / 2.0);
        match button {
            "secondary" => right_click(&mut rt, outside),
            _ => {
                rt.pointer_down(outside.0, outside.1);
                rt.pointer_up(outside.0, outside.1);
                settle(&mut rt);
            }
        }
        assert!(!mounted(&rt, "files-popup"), "{button}");
        assert_eq!(
            rt.state.outside_presses, 0,
            "the {button} press reached nothing"
        );
        assert_eq!(focused(&rt), "before");
    }
}

#[test]
fn tab_closes_the_menu_and_moves_on_from_what_held_focus_before() {
    for (mods, lands) in [(Mods::default(), "second(ring)"), (SHIFT, "outside(ring)")] {
        let mut rt = with_area();
        focus(&mut rt, "first");
        let at = in_area(&rt, 40.0);
        right_click(&mut rt, at);
        key(&mut rt, Key::Tab, mods);
        settle(&mut rt);
        assert!(!mounted(&rt, "files-popup"));
        assert_eq!(focused(&rt), lands);
    }
}

#[test]
fn an_action_closes_the_menu_and_focus_goes_back_unless_the_action_moved_it() {
    for (asks, lands) in [(None, "first(ring)"), (Some("after"), "after(ring)")] {
        let mut rt = runtime(App {
            area: Some(AreaIn::Page),
            invoke_focuses: asks,
            ..App::default()
        });
        focus(&mut rt, "first");
        key(&mut rt, Key::ContextMenu, Mods::default());
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert_eq!(rt.state.log, ["New"]);
        assert!(!mounted(&rt, "files-popup"));
        assert_eq!(focused(&rt), lands);
    }
}

#[test]
fn submenus_open_in_a_context_menu_by_keys_and_by_hover() {
    let mut rt = with_area();
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "files/row/Mail(ring)");
    assert_eq!(node(&rt, "files/sub/Share")["name"], "Share");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "files/row/Share(ring)");

    hover(&mut rt, "files/row/Export");
    rt.frame(0.0995);
    assert!(!mounted(&rt, "files/sub/Export"));
    rt.frame(0.001);
    rt.frame(FRAME);
    assert!(mounted(&rt, "files/sub/Export"));
    assert_eq!(focused(&rt), "files/row/Export");

    click(&mut rt, "files/row/PDF");
    assert_eq!(rt.state.log, ["PDF"]);
    assert!(!mounted(&rt, "files-popup") && !mounted(&rt, "files/sub/Export"));
}

#[test]
fn near_the_windows_far_corner_the_menu_stays_inside_the_window() {
    let mut rt = with_area();
    let corner = (SIZE.0 - 12.0, SIZE.1 - 12.0);
    rt.update(move |s, tx| {
        let at = Point {
            x: corner.0,
            y: corner.1,
        };
        files().dispatch(s, Input::OpenAt(Opener::Press, at), tx);
    });
    settle(&mut rt);
    let [x, y, w, h] = rect(&rt, "files-popup");
    assert!(
        x >= 8.0 && y >= 8.0 && x + w <= SIZE.0 - 8.0 && y + h <= SIZE.1 - 8.0,
        "{:?}",
        [x, y, w, h]
    );
}

#[test]
fn right_to_left_the_menu_opens_toward_the_points_left_and_still_at_the_point() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Page),
        rtl: true,
        ..App::default()
    });
    let [x, y, w, h] = rect(&rt, "files");
    let at = (x + w - 20.0, y + h - 30.0);
    right_click(&mut rt, at);
    let [menu_x, menu_y, menu_w, _] = rect(&rt, "files-popup");
    assert!(
        close_to((menu_x + menu_w, menu_y), at),
        "its right edge is at the point: {:?}",
        [menu_x, menu_y, menu_w]
    );

    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "files/row/Mail(ring)", "Left opens a submenu");
    let (row, submenu) = (rect(&rt, "files/row/Share"), rect(&rt, "files/sub/Share"));
    assert!(submenu[0] + submenu[2] <= row[0] + 1.0, "to the row's left");
}

#[test]
fn a_context_menu_in_a_dialog_closes_alone_on_escape() {
    let mut rt = runtime(App {
        area: Some(AreaIn::Dialog),
        ..App::default()
    });
    click(&mut rt, "settings");
    settle(&mut rt);
    assert!(mounted(&rt, "settings-popup"));
    focus(&mut rt, "second");

    key(&mut rt, Key::ContextMenu, Mods::default());
    assert_eq!(focused(&rt), "files/row/New(ring)");
    let [x, y, _, h] = rect(&rt, "second");
    assert!(
        close_to(menu_corner(&rt), (x, y + h)),
        "{:?}",
        menu_corner(&rt)
    );

    plain(&mut rt, Key::Escape);
    assert!(!mounted(&rt, "files-popup"));
    assert!(mounted(&rt, "settings-popup"), "the dialog stays");
    assert_eq!(focused(&rt), "second(ring)");

    let at = in_area(&rt, 200.0);
    right_click(&mut rt, at);
    assert!(close_to(menu_corner(&rt), at));
    plain(&mut rt, Key::Escape);
    assert!(mounted(&rt, "settings-popup"));
}

#[test]
fn opening_one_menu_closes_the_other_so_one_menu_is_open_in_a_window() {
    let mut rt = with_area();
    focus(&mut rt, "edit");
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert!(mounted(&rt, "edit-popup") && mounted(&rt, "edit/sub/Share"));

    let at = in_area(&rt, 40.0);
    rt.update(move |s, tx| {
        let at = Point { x: at.0, y: at.1 };
        files().dispatch(s, Input::OpenAt(Opener::Press, at), tx);
    });
    settle(&mut rt);
    assert!(!mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));
    assert!(mounted(&rt, "files-popup"));
    assert!(
        active(&rt).is_empty(),
        "nothing of the first menu shows in it"
    );

    rt.update(|s, tx| edit(s).dispatch(s, Input::Open(Opener::Press), tx));
    settle(&mut rt);
    assert!(mounted(&rt, "edit-popup") && !mounted(&rt, "files-popup"));
    assert!(!mounted(&rt, "edit/sub/Share"), "and it opened afresh");
}

#[test]
fn a_right_click_while_a_menu_buttons_menu_is_open_does_nothing() {
    let mut rt = with_area();
    click(&mut rt, "edit");
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    assert!(mounted(&rt, "edit-popup") && !mounted(&rt, "files-popup"));
}

#[test]
fn a_disabled_context_menu_does_not_open() {
    let mut rt = with_area();
    rt.update(|s, tx| files().dispatch(s, Input::SetDisabled(true), tx));
    rt.frame(FRAME);
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    assert!(!mounted(&rt, "files-popup"));
}

fn in_a_page_scrolled_by_100() -> Runtime<App> {
    let mut rt = runtime(App {
        area: Some(AreaIn::Scroller),
        ..App::default()
    });
    let unscrolled = rect(&rt, "files");
    let [x, y, _, _] = rect(&rt, "scroller");
    rt.wheel(x + 20.0, y + 20.0, -100.0);
    settle(&mut rt);
    let shows_at = rect(&rt, "files");
    assert!(
        (shows_at[1] - (unscrolled[1] - 100.0)).abs() < 1.0,
        "{shows_at:?}"
    );
    rt
}

#[test]
fn in_a_scrolled_page_a_right_click_inside_the_area_moves_the_open_menu_there() {
    let mut rt = in_a_page_scrolled_by_100();
    let [x, y, _, _] = rect(&rt, "files");
    let first = (x + 40.0, y + 10.0);
    right_click(&mut rt, first);
    assert!(close_to(menu_corner(&rt), first), "{:?}", menu_corner(&rt));

    let second = (x + 250.0, y + 30.0);
    right_click(&mut rt, second);
    assert!(mounted(&rt, "files-popup"), "inside the area as it shows");
    assert!(close_to(menu_corner(&rt), second), "{:?}", menu_corner(&rt));
}

#[test]
fn in_a_scrolled_page_a_right_click_below_the_area_closes_the_open_menu() {
    let mut rt = in_a_page_scrolled_by_100();
    let [x, y, _, h] = rect(&rt, "files");
    right_click(&mut rt, (x + 200.0, y + 10.0));
    assert!(mounted(&rt, "files-popup"));

    let below_the_area_as_it_shows = (x + 20.0, y + h + 20.0);
    right_click(&mut rt, below_the_area_as_it_shows);
    assert!(!mounted(&rt, "files-popup"));
}

#[test]
fn in_a_scrolled_page_a_menu_opened_with_no_point_opens_at_the_corner_the_area_shows_at() {
    let mut rt = in_a_page_scrolled_by_100();
    let [x, y, _, _] = rect(&rt, "files");
    rt.update(|s, tx| files().dispatch(s, Input::Open(Opener::Programmatic), tx));
    settle(&mut rt);
    assert!(close_to(menu_corner(&rt), (x, y)), "{:?}", menu_corner(&rt));
}

#[test]
fn a_menu_that_opens_again_within_half_a_point_still_takes_no_right_click_over_itself() {
    let mut rt = runtime(App {
        area: Some(AreaIn::WholeWindow),
        ..App::default()
    });
    let y = 120.0;
    right_click(&mut rt, (470.0, y));
    let [menu_x, _, menu_w, _] = rect(&rt, "files-popup");
    let just_past_its_right_edge = (menu_x + menu_w + 0.4, y);
    right_click(&mut rt, just_past_its_right_edge);
    let reopened = rect(&rt, "files-popup");
    assert!(
        (reopened[0] - menu_x).abs() < 0.5,
        "its right edge is at the point, under half a point from where it was: {reopened:?}"
    );

    let [x, y, w, h] = rect(&rt, "files/row/Export");
    right_click(&mut rt, (x + w / 2.0, y + h / 2.0));
    assert!(mounted(&rt, "files-popup"));
    assert_eq!(rect(&rt, "files-popup"), reopened);
}

#[test]
fn a_menu_that_opens_again_at_the_same_point_still_takes_no_right_click_over_itself() {
    let mut rt = with_area();
    let at = in_area(&rt, 40.0);
    right_click(&mut rt, at);
    let menu = rect(&rt, "files-popup");
    rt.update(move |s, tx| {
        let at = Point { x: at.0, y: at.1 };
        files().dispatch(s, Input::OpenAt(Opener::Press, at), tx);
    });
    settle(&mut rt);
    assert_eq!(rect(&rt, "files-popup"), menu);

    let [x, y, w, h] = rect(&rt, "files/row/Export");
    right_click(&mut rt, (x + w / 2.0, y + h / 2.0));
    assert!(mounted(&rt, "files-popup"));
    assert_eq!(rect(&rt, "files-popup"), menu);
}

/// A limitation. Rune reports where an element is drawn, not the part its scroll view
/// shows, so the hidden part of an area still counts as the area while the menu is open.
#[test]
fn an_area_taller_than_its_scroll_view_counts_its_hidden_part_as_inside_while_the_menu_is_open() {
    let mut rt = runtime(App {
        area: Some(AreaIn::ScrollViewShorterThanTheArea),
        ..App::default()
    });
    let (viewport, area) = (rect(&rt, "viewport"), rect(&rt, "files"));
    let in_the_hidden_part = (area[0] + 240.0, viewport[1] + viewport[3] + 20.0);
    assert!(in_the_hidden_part.1 < area[1] + area[3], "{area:?}");

    right_click(&mut rt, in_the_hidden_part);
    assert!(
        !mounted(&rt, "files-popup"),
        "closed, Rune clips the area to its scroll view"
    );

    right_click(&mut rt, (area[0] + 10.0, viewport[1] + 30.0));
    assert!(mounted(&rt, "files-popup"));
    right_click(&mut rt, in_the_hidden_part);
    assert!(
        close_to(menu_corner(&rt), in_the_hidden_part),
        "open, the menu moves there: {:?}",
        menu_corner(&rt)
    );
}

#[test]
fn a_scroll_view_that_is_itself_the_area_closes_the_menu_on_a_right_click_below_it() {
    let mut rt = runtime(App {
        area: Some(AreaIn::ItselfAScrollView),
        ..App::default()
    });
    let [x, y, _, h] = rect(&rt, "files");
    assert_eq!(h, 48.0);
    let below_the_scroll_view = (x + 240.0, y + h + 20.0);

    right_click(&mut rt, (x + 10.0, y + 30.0));
    assert!(mounted(&rt, "files-popup"));
    right_click(&mut rt, below_the_scroll_view);
    assert!(!mounted(&rt, "files-popup"));
}
