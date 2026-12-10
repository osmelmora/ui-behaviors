use crate::common;

use common::drive::{
    FRAME, SHIFT, click, focus, focused, has, hover, key, mounted, node, plain, rect, settle,
    space, states, wheel_scrolls,
};
use common::menus::{ACTIVE_MARK_PREFIX, App, SIZE, entry, forty_rows, leaf, runtime};
use rune::{Key, Runtime};
use ui_behaviors::safe_area::{EDGE_PAD, in_triangle};
use ui_behaviors::{Point, Rect};

const JUST_PAST_OPEN_DELAY: f64 = 0.1005;

fn opened_by_keyboard(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    focus(&mut rt, "edit");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "edit/row/New(ring)");
    rt
}

fn opened_by_press(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    click(&mut rt, "edit");
    assert_eq!(focused(&rt), "edit-popup");
    rt
}

fn keys(rt: &mut Runtime<App>, keys: &[Key]) {
    for key in keys {
        plain(rt, key.clone());
    }
}

fn active(rt: &Runtime<App>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key?.strip_prefix(ACTIVE_MARK_PREFIX).map(str::to_owned))
        .collect()
}

fn move_to(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.frame(FRAME);
}

fn hover_open(rt: &mut Runtime<App>, row: &str) {
    hover(rt, &format!("edit/row/{row}"));
    rt.frame(JUST_PAST_OPEN_DELAY);
    settle(rt);
    assert!(mounted(rt, &format!("edit/sub/{row}")), "{row} opened");
}

#[test]
fn the_forward_arrow_enter_and_space_open_a_submenu_on_its_first_enabled_item() {
    for opening in ["Right", "Enter", "Space"] {
        let mut rt = opened_by_keyboard(App::default());
        plain(&mut rt, Key::Down);
        let row = node(&rt, "edit/row/Share");
        assert_eq!(row["role"], "menu-item");
        assert!(states(&row).contains(&"collapsed"), "{row:#}");
        assert!(!has(&rt, "edit/sub/Share"));

        match opening {
            "Right" => plain(&mut rt, Key::Right),
            "Enter" => plain(&mut rt, Key::Enter),
            _ => space(&mut rt),
        }
        assert_eq!(focused(&rt), "edit/row/Mail(ring)", "{opening}");
        let (row, submenu) = (node(&rt, "edit/row/Share"), node(&rt, "edit/sub/Share"));
        assert!(states(&row).contains(&"expanded"), "{row:#}");
        assert_eq!(submenu["role"], "menu");
        assert_eq!(submenu["name"], "Share", "named by its row");
        assert_eq!(node(&rt, "edit-popup")["role"], "menu");
        assert_eq!(active(&rt), ["Share", "Mail"], "one highlight per level");

        plain(&mut rt, Key::Up);
        assert_eq!(
            focused(&rt),
            "edit/row/Chat(ring)",
            "a disabled item is visited"
        );
        assert!(states(&node(&rt, "edit/row/Chat")).contains(&"disabled"));
    }
}

#[test]
fn a_submenu_whose_items_are_all_disabled_takes_focus_itself() {
    let mut rt = opened_by_keyboard(App::default());
    keys(&mut rt, &[Key::End, Key::Up, Key::Right]);
    assert_eq!(focused(&rt), "edit/sub/Empty(ring)");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "edit/row/Gone(ring)");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "edit/row/Empty(ring)");
}

#[test]
fn a_disabled_submenu_item_takes_focus_and_never_opens() {
    let mut rt = opened_by_keyboard(App::default());
    keys(&mut rt, &[Key::Down, Key::Down, Key::Down]);
    assert_eq!(focused(&rt), "edit/row/Locked(ring)");
    keys(&mut rt, &[Key::Right, Key::Enter]);
    space(&mut rt);
    click(&mut rt, "edit/row/Locked");
    rt.frame(0.2);
    settle(&mut rt);
    assert!(!mounted(&rt, "edit/sub/Locked"));
    assert!(mounted(&rt, "edit-popup"));
}

#[test]
fn the_backward_arrow_and_escape_close_one_level_at_a_time_down_to_three_deep() {
    for closing in [Key::Left, Key::Escape] {
        let mut rt = opened_by_keyboard(App::default());
        keys(
            &mut rt,
            &[
                Key::Down,
                Key::Right,
                Key::Down,
                Key::Right,
                Key::End,
                Key::Right,
            ],
        );
        assert_eq!(focused(&rt), "edit/row/Leaf(ring)");
        for menu in [
            "edit-popup",
            "edit/sub/Share",
            "edit/sub/More",
            "edit/sub/Deep",
        ] {
            assert_eq!(node(&rt, menu)["role"], "menu", "{menu}");
        }
        assert_eq!(active(&rt), ["Share", "More", "Deep", "Leaf"]);

        plain(&mut rt, closing.clone());
        assert_eq!(focused(&rt), "edit/row/Deep(ring)");
        assert!(!mounted(&rt, "edit/sub/Deep") && mounted(&rt, "edit/sub/More"));
        plain(&mut rt, closing.clone());
        assert_eq!(focused(&rt), "edit/row/More(ring)");
        plain(&mut rt, closing.clone());
        assert_eq!(focused(&rt), "edit/row/Share(ring)");
        assert!(!mounted(&rt, "edit/sub/Share") && mounted(&rt, "edit-popup"));

        if closing == Key::Left {
            plain(&mut rt, Key::Left);
            assert!(
                mounted(&rt, "edit-popup"),
                "Left in the root is not the menu's"
            );
        }
        plain(&mut rt, Key::Escape);
        assert!(!mounted(&rt, "edit-popup"));
        assert_eq!(focused(&rt), "edit(ring)");
    }
}

#[test]
fn tab_two_levels_down_closes_the_whole_menu_and_moves_on_from_the_trigger() {
    for (mods, lands) in [
        (rune::Mods::default(), "after(ring)"),
        (SHIFT, "before(ring)"),
    ] {
        let mut rt = opened_by_keyboard(App::default());
        keys(&mut rt, &[Key::Down, Key::Right, Key::Down, Key::Right]);
        assert_eq!(focused(&rt), "edit/row/Wrap(ring)");
        key(&mut rt, Key::Tab, mods);
        settle(&mut rt);
        assert!(!mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));
        assert_eq!(focused(&rt), lands);
    }
}

#[test]
fn an_action_two_levels_down_closes_the_whole_menu_and_a_checkable_item_keeps_it_open() {
    let mut rt = opened_by_keyboard(App::default());
    keys(&mut rt, &[Key::Down, Key::Right, Key::Down, Key::Right]);
    space(&mut rt);
    assert_eq!(rt.state.log, ["Wrap"]);
    assert!(states(&node(&rt, "edit/row/Wrap")).contains(&"checked"));
    assert!(
        mounted(&rt, "edit/sub/More"),
        "a checkbox keeps the menu open"
    );

    keys(&mut rt, &[Key::End, Key::Right, Key::Enter]);
    assert_eq!(rt.state.log, ["Wrap", "Leaf"]);
    for menu in [
        "edit-popup",
        "edit/sub/Share",
        "edit/sub/More",
        "edit/sub/Deep",
    ] {
        assert!(!mounted(&rt, menu), "{menu}");
    }
    assert_eq!(focused(&rt), "edit(ring)");
}

#[test]
fn right_to_left_the_arrows_swap_and_a_submenu_opens_to_its_rows_left() {
    let mut rt = opened_by_keyboard(App {
        rtl: true,
        ..App::default()
    });
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Right);
    assert!(!mounted(&rt, "edit/sub/Share"), "Right opens nothing here");
    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "edit/row/Mail(ring)");

    let (row, submenu) = (rect(&rt, "edit/row/Share"), rect(&rt, "edit/sub/Share"));
    assert_eq!(
        submenu[0] + submenu[2],
        row[0],
        "its right edge on the row's left"
    );

    plain(&mut rt, Key::Left);
    assert_eq!(focused(&rt), "edit/row/Mail(ring)", "Mail opens nothing");
    plain(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "edit/row/Share(ring)");
    assert!(!mounted(&rt, "edit/sub/Share"));

    let ltr = opened_by_keyboard(App::default());
    let mut ltr = ltr;
    keys(&mut ltr, &[Key::Down, Key::Right]);
    let (row, submenu) = (rect(&ltr, "edit/row/Share"), rect(&ltr, "edit/sub/Share"));
    assert_eq!(
        submenu[0],
        row[0] + row[2],
        "left to right it opens rightward"
    );
}

#[test]
fn hovering_an_item_highlights_and_focuses_it_with_no_ring() {
    let mut rt = opened_by_press(App::default());
    assert!(active(&rt).is_empty());
    hover(&mut rt, "edit/row/Quit");
    assert_eq!(focused(&rt), "edit/row/Quit");
    assert_eq!(active(&rt), ["Quit"]);

    hover(&mut rt, "edit/row/Locked");
    assert_eq!(focused(&rt), "edit/row/Locked", "a disabled item too");
    plain(&mut rt, Key::Down);
    assert_eq!(
        focused(&rt),
        "edit/row/Empty(ring)",
        "the arrows go on from it"
    );
}

#[test]
fn resting_the_pointer_on_a_submenu_item_opens_it_after_100_ms_with_focus_on_the_item() {
    let mut rt = opened_by_press(App::default());
    hover(&mut rt, "edit/row/Share");
    assert_eq!(focused(&rt), "edit/row/Share");

    rt.frame(0.0995);
    assert!(!mounted(&rt, "edit/sub/Share"), "closed at 99.5 ms");
    rt.frame(0.001);
    rt.frame(FRAME);
    assert!(
        mounted(&rt, "edit/sub/Share"),
        "open by 100.5 ms and a frame"
    );
    assert_eq!(focused(&rt), "edit/row/Share", "focus stays on the item");
    assert!(states(&node(&rt, "edit/row/Share")).contains(&"expanded"));
    assert_eq!(active(&rt), ["Share"]);

    plain(&mut rt, Key::Right);
    assert_eq!(
        focused(&rt),
        "edit/row/Mail(ring)",
        "then the arrow moves into it"
    );
}

#[test]
fn a_submenu_opens_100_ms_after_the_pointer_comes_to_rest_not_after_its_first_move() {
    let mut rt = opened_by_press(App::default());
    let [x, y, _, h] = rect(&rt, "edit/row/Share");
    for step in 0..8 {
        rt.pointer_move(x + 10.0 + 2.0 * step as f32, y + h / 2.0);
        rt.frame(0.03);
        assert!(
            !mounted(&rt, "edit/sub/Share"),
            "the pointer has been moving over Share for {} ms",
            30 * (step + 1)
        );
    }

    rt.frame(0.0995);
    assert!(!mounted(&rt, "edit/sub/Share"), "at rest for 99.5 ms");
    rt.frame(0.001);
    rt.frame(FRAME);
    assert!(mounted(&rt, "edit/sub/Share"));
    assert_eq!(focused(&rt), "edit/row/Share");
}

#[test]
fn one_long_frame_past_the_delay_opens_the_submenu_within_that_frame() {
    let mut rt = opened_by_press(App::default());
    hover(&mut rt, "edit/row/Share");
    rt.frame(1.0);
    assert!(mounted(&rt, "edit/sub/Share"));
}

#[test]
fn leaving_a_submenu_item_before_the_delay_opens_nothing() {
    let mut rt = opened_by_press(App::default());
    hover(&mut rt, "edit/row/Share");
    rt.frame(0.05);
    hover(&mut rt, "edit/row/New");
    rt.frame(0.2);
    settle(&mut rt);
    assert!(!mounted(&rt, "edit/sub/Share"));
    assert_eq!(active(&rt), ["New"]);
}

#[test]
fn moving_off_the_menu_before_the_delay_opens_nothing() {
    let mut rt = opened_by_press(App::default());
    hover(&mut rt, "edit/row/Share");
    rt.frame(0.05);
    move_to(&mut rt, (600.0, 380.0));
    rt.frame(0.2);
    settle(&mut rt);
    assert!(!mounted(&rt, "edit/sub/Share"));
    assert_eq!(active(&rt), ["Share"], "the highlight stays where it was");
}

#[test]
fn a_hover_that_was_pending_when_the_menu_closed_never_opens_anything() {
    for close in ["Escape", "window blur"] {
        let mut rt = opened_by_press(App::default());
        rt.window_focus(true);
        hover(&mut rt, "edit/row/Share");
        rt.frame(0.05);
        match close {
            "Escape" => plain(&mut rt, Key::Escape),
            _ => {
                rt.window_focus(false);
                settle(&mut rt);
            }
        }
        assert!(!mounted(&rt, "edit-popup"), "{close}");
        rt.frame(0.3);
        settle(&mut rt);
        assert!(!mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));

        rt.window_focus(true);
        focus(&mut rt, "edit");
        plain(&mut rt, Key::Down);
        rt.frame(0.3);
        settle(&mut rt);
        assert!(mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));
    }
}

#[test]
fn hovering_another_submenu_item_closes_the_open_one_and_opens_its_own_after_the_delay() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Export");
    hover(&mut rt, "edit/row/Share");
    assert!(
        mounted(&rt, "edit/sub/Export"),
        "the first point off Export's row is the crossing's apex, which holds"
    );
    let [x, y, _, _] = rect(&rt, "edit/row/Share");
    move_to(&mut rt, (x + 4.0, y + 4.0));
    assert!(
        !mounted(&rt, "edit/sub/Export"),
        "the next move is away from Export's submenu"
    );
    assert!(!mounted(&rt, "edit/sub/Share"));
    assert_eq!(active(&rt), ["Share"]);
    rt.frame(JUST_PAST_OPEN_DELAY);
    settle(&mut rt);
    assert!(mounted(&rt, "edit/sub/Share"));
}

struct CrossingPath {
    leaves: (f32, f32),
    heads_there: (f32, f32),
    turns_back: (f32, f32),
    off_the_menus: (f32, f32),
    comes_back_closer: (f32, f32),
}

fn crossing(rt: &Runtime<App>) -> CrossingPath {
    let (share, export) = (rect(rt, "edit/row/Share"), rect(rt, "edit/row/Export"));
    let submenu = rect(rt, "edit/sub/Share");
    let opens_rightward = submenu[0] >= share[0] + share[2] / 2.0;
    let near = match opens_rightward {
        true => submenu[0],
        false => submenu[0] + submenu[2],
    };
    let toward =
        |fraction: f32| share[0] + share[2] / 2.0 + (near - share[0] - share[2] / 2.0) * fraction;
    let crossing = CrossingPath {
        leaves: (toward(0.0), export[1] + 1.0),
        heads_there: (toward(0.6), export[1] + export[3] / 2.0),
        turns_back: (toward(0.2), export[1] + export[3] / 2.0),
        off_the_menus: (toward(0.3), SIZE.1 - 10.0),
        comes_back_closer: (toward(0.7), export[1] + export[3] / 2.0),
    };
    let point = |(x, y): (f32, f32)| Point::from_f32([x, y]);
    let inside = |rect: [f32; 4], (x, y): (f32, f32)| {
        x > rect[0] && x < rect[0] + rect[2] && y > rect[1] && y < rect[1] + rect[3]
    };
    let over_export = [
        crossing.leaves,
        crossing.heads_there,
        crossing.turns_back,
        crossing.comes_back_closer,
    ];
    for at in over_export {
        assert!(inside(export, at), "{at:?} is over Export {export:?}");
        assert!(!inside(share, at) && !inside(submenu, at), "{at:?}");
    }
    let area = Rect::from_xywh_f32(submenu);
    let in_the_area = |at| {
        in_triangle(
            point(crossing.leaves),
            Point::new(f64::from(near), area.y - EDGE_PAD),
            Point::new(f64::from(near), area.bottom() + EDGE_PAD),
            point(at),
        )
    };
    for at in [crossing.heads_there, crossing.comes_back_closer] {
        assert!(in_the_area(at), "{at:?} heads for the submenu {submenu:?}");
    }
    let menus = [rect(rt, "edit-popup"), submenu];
    assert!(
        !in_the_area(crossing.off_the_menus)
            && menus
                .iter()
                .all(|menu| !inside(*menu, crossing.off_the_menus)),
        "{:?} is off the menus and out of the area",
        crossing.off_the_menus
    );
    crossing
}

fn share_holds(rt: &Runtime<App>) {
    assert!(mounted(rt, "edit/sub/Share"));
    assert_eq!(active(rt), ["Share"]);
    assert_eq!(focused(rt), "edit/row/Share");
}

fn export_took_over(rt: &Runtime<App>) {
    assert!(!mounted(rt, "edit/sub/Share"));
    assert_eq!(active(rt), ["Export"]);
    assert_eq!(focused(rt), "edit/row/Export");
}

#[test]
fn a_pointer_crossing_a_sibling_on_its_way_to_the_open_submenu_changes_nothing() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Share");
    let path = crossing(&rt);

    move_to(&mut rt, path.leaves);
    share_holds(&rt);
    move_to(&mut rt, path.heads_there);
    share_holds(&rt);

    hover(&mut rt, "edit/row/Mail");
    assert!(mounted(&rt, "edit/sub/Share"));
    assert_eq!(active(&rt), ["Share", "Mail"]);
    assert_eq!(focused(&rt), "edit/row/Mail");
    rt.frame(0.5);
    settle(&mut rt);
    assert_eq!(
        active(&rt),
        ["Share", "Mail"],
        "nothing is left to rest out"
    );
}

#[test]
fn a_crossing_that_turns_back_hands_the_highlight_to_the_sibling_at_once() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Share");
    let path = crossing(&rt);
    move_to(&mut rt, path.leaves);
    move_to(&mut rt, path.heads_there);
    share_holds(&rt);

    move_to(&mut rt, path.turns_back);
    export_took_over(&rt);
    rt.frame(JUST_PAST_OPEN_DELAY);
    settle(&mut rt);
    assert!(mounted(&rt, "edit/sub/Export"), "Export then opens its own");
}

#[test]
fn a_crossing_that_slips_off_the_menus_still_holds_when_the_pointer_comes_back_closer() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Share");
    let path = crossing(&rt);
    move_to(&mut rt, path.leaves);
    move_to(&mut rt, path.heads_there);
    move_to(&mut rt, path.off_the_menus);
    share_holds(&rt);

    move_to(&mut rt, path.comes_back_closer);
    share_holds(&rt);

    move_to(&mut rt, path.turns_back);
    export_took_over(&rt);
}

#[test]
fn a_crossing_that_rests_300_ms_gives_up_to_the_sibling_under_the_pointer() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Share");
    let path = crossing(&rt);
    move_to(&mut rt, path.leaves);
    move_to(&mut rt, path.heads_there);

    rt.frame(0.2995);
    share_holds(&rt);
    rt.frame(0.001);
    rt.frame(FRAME);
    export_took_over(&rt);
}

#[test]
fn a_submenu_that_flips_to_the_other_side_is_crossed_to_the_same_way() {
    let mut rt = opened_by_press(App {
        indent: SIZE.0 - 160.0,
        ..App::default()
    });
    hover_open(&mut rt, "Share");
    let (row, submenu) = (rect(&rt, "edit/row/Share"), rect(&rt, "edit/sub/Share"));
    assert!(
        submenu[0] + submenu[2] <= row[0] + 1.0,
        "no room on the right: {submenu:?}"
    );

    let path = crossing(&rt);
    move_to(&mut rt, path.leaves);
    move_to(&mut rt, path.heads_there);
    share_holds(&rt);
    move_to(&mut rt, path.turns_back);
    export_took_over(&rt);
}

#[test]
fn a_press_on_a_submenu_item_opens_it_and_keeps_focus_and_a_second_press_keeps_it_open() {
    let mut rt = opened_by_press(App::default());
    click(&mut rt, "edit/row/Share");
    assert!(mounted(&rt, "edit/sub/Share"));
    assert_eq!(focused(&rt), "edit/row/Share");
    assert!(rt.state.log.is_empty(), "a submenu item invokes nothing");

    click(&mut rt, "edit/row/Share");
    assert!(mounted(&rt, "edit/sub/Share"));

    click(&mut rt, "edit/row/Mail");
    assert_eq!(rt.state.log, ["Mail"]);
    assert!(!mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));
    assert_eq!(focused(&rt), "edit");
}

#[test]
fn escape_in_the_root_closes_a_submenu_the_pointer_opened_with_the_menu() {
    let mut rt = opened_by_press(App::default());
    hover_open(&mut rt, "Share");
    plain(&mut rt, Key::Escape);
    assert!(!mounted(&rt, "edit-popup") && !mounted(&rt, "edit/sub/Share"));
    assert_eq!(focused(&rt), "edit");
}

#[test]
fn a_press_outside_and_a_window_blur_close_every_level() {
    for close in ["outside press", "window blur"] {
        let mut rt = opened_by_keyboard(App::default());
        rt.window_focus(true);
        keys(&mut rt, &[Key::Down, Key::Right, Key::Down, Key::Right]);
        assert!(mounted(&rt, "edit/sub/More"));
        match close {
            "outside press" => {
                rt.pointer_down(600.0, 380.0);
                rt.pointer_up(600.0, 380.0);
            }
            _ => rt.window_focus(false),
        }
        settle(&mut rt);
        for menu in ["edit-popup", "edit/sub/Share", "edit/sub/More"] {
            assert!(!mounted(&rt, menu), "{menu} after {close}");
        }
    }
}

#[test]
fn a_menu_in_a_popover_keeps_the_popover_open_while_focus_is_in_a_submenu() {
    let mut rt = runtime(App {
        in_popover: true,
        ..App::default()
    });
    click(&mut rt, "tools");
    settle(&mut rt);
    assert!(mounted(&rt, "tools-popup"));
    click(&mut rt, "edit");
    keys(&mut rt, &[Key::Down, Key::Down, Key::Right]);
    assert_eq!(focused(&rt), "edit/row/Mail(ring)");
    settle(&mut rt);
    assert!(mounted(&rt, "tools-popup"));

    keys(&mut rt, &[Key::Left, Key::Escape]);
    settle(&mut rt);
    assert_eq!(focused(&rt), "edit");
    assert!(
        mounted(&rt, "tools-popup"),
        "focus came back to the trigger inside it"
    );
}

#[test]
fn a_pointer_move_that_changes_nothing_does_not_run_the_view_again() {
    let mut rt = opened_by_press(App::default());
    hover(&mut rt, "edit/row/New");
    let [x, y, _, _] = rect(&rt, "edit/row/New");
    let before = rt.state.views.get();
    for step in 1..6 {
        move_to(&mut rt, (x + 2.0 * step as f32, y + 2.0));
    }
    move_to(&mut rt, (600.0, 380.0));
    assert_eq!(
        rt.state.views.get(),
        before,
        "moves inside a row, then off the menu"
    );

    hover(&mut rt, "edit/row/Quit");
    assert!(rt.state.views.get() > before, "a new highlight does");
}

#[test]
fn the_default_item_renderer_fills_the_active_item_and_no_other() {
    let mut rt = opened_by_keyboard(App {
        default_item: true,
        ..App::default()
    });
    let fill = |rt: &Runtime<App>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element keyed {key}"))
            .fill
    };
    rt.frame(1.0);
    let (active, plain_row) = (fill(&rt, "edit/row/New"), fill(&rt, "edit/row/Share"));
    assert!(
        active.a > 0.0 && plain_row.a == 0.0,
        "{active:?} {plain_row:?}"
    );

    plain(&mut rt, Key::Down);
    rt.frame(1.0);
    assert_eq!(fill(&rt, "edit/row/Share"), active);
    assert_eq!(fill(&rt, "edit/row/New"), plain_row);
}

#[test]
fn a_row_far_down_a_long_submenu_is_scrolled_into_view() {
    let mut entries = common::menus::entries();
    entries.push(entry("Long", forty_rows()));
    let mut rt = opened_by_keyboard(App {
        entries,
        ..App::default()
    });
    keys(&mut rt, &[Key::End, Key::Right, Key::End]);
    for _ in 0..30 {
        rt.frame(FRAME);
    }
    assert_eq!(focused(&rt), "edit/row/Row 39(ring)");
    let bounds = |key: &str| -> Vec<f64> {
        node(&rt, key)["bounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let (submenu, row) = (bounds("edit/sub/Long"), bounds("edit/row/Row 39"));
    assert!(
        submenu[3] <= f64::from(SIZE.1),
        "the submenu is bounded by the window: {submenu:?}"
    );
    assert!(
        row[1] >= submenu[1] && row[1] + row[3] <= submenu[1] + submenu[3],
        "the row at {row:?} shows inside the submenu at {submenu:?}"
    );
}

#[test]
fn the_wheel_scrolls_a_long_menu() {
    let mut rt = runtime(App {
        entries: forty_rows(),
        ..App::default()
    });
    click(&mut rt, "edit");
    settle(&mut rt);
    let scrolled = wheel_scrolls(&mut rt, "edit-popup", "edit/row/Row 0");
    assert!(scrolled > 50.0, "the menu scrolled by {scrolled}");
}

#[test]
fn the_wheel_scrolls_a_long_submenu() {
    let mut entries = common::menus::entries();
    entries.push(entry("Long", forty_rows()));
    let mut rt = opened_by_keyboard(App {
        entries,
        ..App::default()
    });
    keys(&mut rt, &[Key::End, Key::Right]);
    settle(&mut rt);
    let scrolled = wheel_scrolls(&mut rt, "edit/sub/Long", "edit/row/Row 0");
    assert!(scrolled > 50.0, "the submenu scrolled by {scrolled}");
}

#[test]
#[should_panic(expected = "menu \"edit\" has two rows keyed \"edit/row/New\"")]
fn two_rows_with_one_key_in_the_open_levels_stop_the_mount() {
    let mut entries = common::menus::entries();
    entries[1].sub.push(leaf("New"));
    let mut rt = opened_by_keyboard(App {
        entries,
        ..App::default()
    });
    keys(&mut rt, &[Key::Down, Key::Right]);
}

#[test]
fn space_while_typing_in_a_menu_buttons_menu_adds_to_the_search() {
    let entries = vec![leaf("New Tab"), leaf("New Window"), leaf("Print")];
    let mut rt = runtime(App {
        entries,
        ..App::default()
    });
    focus(&mut rt, "edit");
    plain(&mut rt, Key::Down);
    for letter in ["n", "e", "w"] {
        common::drive::typed(&mut rt, letter);
    }
    space(&mut rt);
    assert!(has(&rt, "edit-popup"), "\"new \" matches New Tab");
    assert_eq!(rt.state.log, Vec::<String>::new());
    assert_eq!(focused(&rt), "edit/row/New Tab(ring)");
    common::drive::typed(&mut rt, "w");
    space(&mut rt);
    assert_eq!(rt.state.log, ["New Window"], "\"new w \" matches nothing");
    assert!(!has(&rt, "edit-popup"));
}
