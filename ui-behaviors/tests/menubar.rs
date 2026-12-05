use std::num::NonZeroUsize;

use ui_behaviors::menu::{Invocation, ItemKind, Level, PointerInput, Target};
use ui_behaviors::menubar::{Input, Outcome, Press};
use ui_behaviors::popup::{
    Change, CloseReason, InitialFocus, Opener, OpeningKey, Popup, ReturnPlan, ReturnTarget,
};
use ui_behaviors::{
    Direction, Edge, Effect, Item, KeyName, KeyPress, LayoutDirection, MenuItem, Menubar, Mods,
    Orientation, Point, Rect,
};

use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Profile,
}

#[derive(Clone, Debug)]
struct Entry {
    key: &'static str,
    kind: ItemKind<Group>,
    enabled: bool,
    sub: Vec<Entry>,
}

impl Item for Entry {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.key
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

impl MenuItem for Entry {
    type Group = Group;
    fn kind(&self) -> ItemKind<Group> {
        self.kind.clone()
    }
    fn submenu(&self) -> Option<&Vec<Entry>> {
        Some(&self.sub)
    }
}

fn leaf(key: &'static str) -> Entry {
    Entry {
        key,
        kind: ItemKind::Action,
        enabled: true,
        sub: Vec::new(),
    }
}

fn menu(key: &'static str, sub: Vec<Entry>) -> Entry {
    Entry {
        kind: ItemKind::Submenu,
        sub,
        ..leaf(key)
    }
}

fn disabled(entry: Entry) -> Entry {
    Entry {
        enabled: false,
        ..entry
    }
}

fn checkbox(key: &'static str) -> Entry {
    Entry {
        kind: ItemKind::Checkbox,
        ..leaf(key)
    }
}

fn radio(key: &'static str) -> Entry {
    Entry {
        kind: ItemKind::Radio {
            group: Group::Profile,
        },
        ..leaf(key)
    }
}

fn bar() -> Vec<Entry> {
    vec![
        menu(
            "File",
            vec![
                leaf("New Tab"),
                leaf("New Window"),
                menu("Share", vec![leaf("Email link"), leaf("Messages")]),
                leaf("Print…"),
            ],
        ),
        menu(
            "Edit",
            vec![leaf("Undo"), disabled(leaf("Redo")), leaf("Cut")],
        ),
        menu(
            "View",
            vec![leaf("Show bookmarks"), checkbox("Show full URLs")],
        ),
        menu(
            "Profiles",
            vec![radio("Hollis"), radio("Inès"), radio("Kofi")],
        ),
        disabled(menu("Help", vec![leaf("About")])),
    ]
}

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

type Bar = Menubar<&'static str, Group>;
type Out = Outcome<&'static str, Group>;

struct Run {
    rows: Vec<Entry>,
    bar: Bar,
    popup: Popup,
    dir: LayoutDirection,
}

impl Run {
    fn new(bar: Bar) -> Self {
        Run {
            rows: self::bar(),
            bar,
            popup: Popup::new(Bar::policy()),
            dir: Ltr,
        }
    }

    fn on(&mut self, item: &'static str, key: KeyName<'static>) -> Out {
        self.on_with(item, key, Mods::default())
    }

    fn on_with(&mut self, item: &'static str, key: KeyName<'static>, mods: Mods) -> Out {
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        };
        self.bar
            .on_bar_key(&self.rows, &mut self.popup, &item, &press, self.dir)
    }

    fn in_menu(&mut self, level: &'static str, key: KeyName<'static>) -> Out {
        self.in_menu_with(level, key, Mods::default())
    }

    fn in_menu_with(&mut self, level: &'static str, key: KeyName<'static>, mods: Mods) -> Out {
        self.in_menu_at(level, key, mods, 0.0)
    }

    fn in_menu_at(
        &mut self,
        level: &'static str,
        key: KeyName<'static>,
        mods: Mods,
        now: f64,
    ) -> Out {
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now,
        };
        let level = Level::Sub(level);
        self.bar
            .on_menu_key(&self.rows, &mut self.popup, &level, &press, PAGE, self.dir)
    }

    fn press(&mut self, item: &'static str) -> Out {
        self.press_at(item, 0.0)
    }

    fn press_at(&mut self, item: &'static str, now: f64) -> Out {
        let how = Press::Pointer { now };
        self.bar.press(&self.rows, &mut self.popup, &item, how)
    }

    fn assist(&mut self, item: &'static str) -> Out {
        self.bar
            .press(&self.rows, &mut self.popup, &item, Press::Assistive)
    }

    fn release(&mut self, over: Option<&'static str>, now: f64) -> Out {
        self.bar
            .release(&self.rows, &mut self.popup, over.as_ref(), now)
    }

    fn apply(&mut self, input: Input<&'static str>) -> Out {
        self.bar.apply(&self.rows, &mut self.popup, input)
    }

    fn over(&mut self, row: &'static str, at: Point, now: f64) -> Out {
        let input = PointerInput::Over { row, at };
        self.bar.pointer(&self.rows, &mut self.popup, input, now)
    }

    fn left(&mut self, row: &'static str, now: f64) -> Out {
        let input = PointerInput::Left(row);
        self.bar.pointer(&self.rows, &mut self.popup, input, now)
    }

    fn tick(&mut self, now: f64) -> Out {
        self.bar.tick(&self.rows, &mut self.popup, now)
    }

    fn open(&self) -> Option<&'static str> {
        let i = self.bar.open_item(&self.rows, &self.popup)?;
        Some(self.rows[i].key)
    }

    fn stop(&self) -> Option<&'static str> {
        Some(self.rows[self.bar.stop(&self.rows)?].key)
    }

    fn highlights(&self) -> Vec<Option<&'static str>> {
        self.bar
            .levels(&self.rows, &self.popup)
            .iter()
            .map(|level| level.active.map(|i| level.rows[i].key))
            .collect()
    }

    fn return_plan(&self, out: &Out, by_keys: bool) -> Option<(ReturnPlan, &'static str)> {
        let Some(Change::Closed { opened_by, reason }) = out.popup else {
            return None;
        };
        Some((
            Bar::policy().return_plan(opened_by, reason, by_keys),
            out.trigger?,
        ))
    }
}

fn focus(target: Target<&'static str>, visible: bool) -> Effect<Target<&'static str>> {
    Effect::Focus { target, visible }
}

fn focused(out: &Out) -> Vec<(Target<&'static str>, bool)> {
    out.effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Focus { target, visible } => Some((target.clone(), *visible)),
            _ => None,
        })
        .collect()
}

fn item(key: &'static str) -> Target<&'static str> {
    Target::Item(key)
}

const SHIFT: Mods = Mods {
    shift: true,
    primary: false,
    alt: false,
    secondary: false,
};

#[test]
fn tab_enters_on_the_first_enabled_item_then_on_the_item_used_last() {
    let mut run = Run::new(Bar::new());
    assert_eq!(run.stop(), Some("File"));
    run.bar.focused(&run.rows, &"Edit");
    assert_eq!(run.stop(), Some("Edit"));
    run.bar.focused(&run.rows, &"Help");
    assert_eq!(run.stop(), Some("Help"), "a disabled item takes focus");
    run.bar.focused(&run.rows, &"Undo");
    assert_eq!(run.stop(), Some("Help"), "a menu item is no bar item");

    let mut run = Run::new(Bar::new());
    run.rows[0].enabled = false;
    assert_eq!(run.stop(), Some("Edit"));
    let _ = run.apply(Input::SetDisabled(true));
    assert_eq!(
        run.stop(),
        Some("File"),
        "in a disabled bar every item claims the stop, so the first does"
    );
}

#[test]
fn the_arrows_along_the_bar_move_focus_and_wrap_and_home_goes_to_the_first() {
    let mut run = Run::new(Bar::new());
    let out = run.on("File", KeyName::Right);
    assert_eq!(
        out.effects,
        [
            focus(item("Edit"), true),
            Effect::Reveal {
                target: item("Edit")
            }
        ]
    );
    assert!(out.consume);
    assert_eq!(run.stop(), Some("Edit"));
    assert_eq!(
        focused(&run.on("Edit", KeyName::Left)),
        [(item("File"), true)]
    );
    assert_eq!(
        focused(&run.on("File", KeyName::Left)),
        [(item("Help"), true)],
        "Left from the first wraps to the last, a disabled item included"
    );
    assert_eq!(
        focused(&run.on("Help", KeyName::Home)),
        [(item("File"), true)]
    );
    assert_eq!(
        focused(&run.on("File", KeyName::End)),
        [(item("Help"), true)]
    );
    assert_eq!(run.open(), None, "moving along the bar opens nothing");
    let out = run.on("File", KeyName::Up);
    assert!(out.consume, "Up opens the menu");
}

#[test]
fn with_a_clamped_edge_the_arrows_stop_at_the_ends() {
    let mut run = Run::new(Bar::new().with_edge(Edge::Clamp));
    let out = run.on("File", KeyName::Left);
    assert!(out.consume);
    assert_eq!(out.effects, []);
}

#[test]
fn right_to_left_left_moves_to_the_next_item_and_right_to_the_previous() {
    let mut run = Run::new(Bar::new());
    run.dir = Rtl;
    assert_eq!(
        focused(&run.on("File", KeyName::Left)),
        [(item("Edit"), true)]
    );
    assert_eq!(
        focused(&run.on("Edit", KeyName::Right)),
        [(item("File"), true)]
    );
}

#[test]
fn a_shifted_arrow_moves_nothing_and_opens_nothing() {
    let mut run = Run::new(Bar::new());
    let out = run.on_with("File", KeyName::Right, SHIFT);
    assert!(!out.consume);
    let out = run.on_with("File", KeyName::Down, SHIFT);
    assert!(!out.consume);
    assert_eq!(run.open(), None);
}

#[test]
fn down_enter_and_space_open_the_menu_on_its_first_item_and_up_on_its_last() {
    for (key, opening, first) in [
        (KeyName::Down, OpeningKey::Down, "New Tab"),
        (KeyName::Enter, OpeningKey::Enter, "New Tab"),
        (KeyName::Space, OpeningKey::Space, "New Tab"),
        (KeyName::Up, OpeningKey::Up, "Print…"),
    ] {
        let mut run = Run::new(Bar::new());
        let out = run.on("File", key);
        assert_eq!(run.open(), Some("File"), "{key:?}");
        assert_eq!(
            out.popup,
            Some(Change::Opened {
                by: Opener::Keyboard(opening),
                focus: match key {
                    KeyName::Up => InitialFocus::Last,
                    _ => InitialFocus::First,
                },
                visible: true,
            }),
            "{key:?}"
        );
        assert_eq!(focused(&out), [(item(first), true)], "{key:?}");
        assert_eq!(run.highlights(), [Some(first)], "{key:?}");
    }
}

#[test]
fn a_disabled_item_takes_focus_and_opens_nothing() {
    let mut run = Run::new(Bar::new());
    for key in [KeyName::Down, KeyName::Enter, KeyName::Space, KeyName::Up] {
        let out = run.on("Help", key);
        assert!(
            out.consume,
            "{key:?} does nothing, and no default button sees it"
        );
        assert_eq!(out.effects, []);
        assert_eq!(run.open(), None);
    }
    let out = run.press("Help");
    assert_eq!(out.popup, None);
    assert_eq!(run.open(), None);
}

#[test]
fn a_disabled_bar_moves_focus_and_opens_nothing() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Down);
    let out = run.apply(Input::SetDisabled(true));
    assert_eq!(
        out.popup,
        Some(Change::Closed {
            opened_by: Opener::Keyboard(OpeningKey::Down),
            reason: CloseReason::Disabled
        })
    );
    assert!(run.bar.disabled());
    assert!(run.bar.item_disabled(&run.rows, 0));
    let _ = run.on("File", KeyName::Down);
    assert_eq!(run.open(), None);
    assert_eq!(
        focused(&run.on("File", KeyName::Right)),
        [(item("Edit"), true)]
    );
    let _ = run.press("Edit");
    let _ = run.apply(Input::Open {
        item: "Edit",
        by: Opener::Programmatic,
    });
    assert_eq!(run.open(), None);
}

#[test]
fn in_a_vertical_bar_up_and_down_move_and_the_arrow_toward_the_menu_opens_it() {
    let mut run = Run::new(Bar::new().with_orientation(Orientation::Vertical));
    assert_eq!(
        focused(&run.on("File", KeyName::Down)),
        [(item("Edit"), true)]
    );
    assert_eq!(
        focused(&run.on("Edit", KeyName::Up)),
        [(item("File"), true)]
    );
    assert!(!run.on("Edit", KeyName::Left).consume);
    let out = run.on("Edit", KeyName::Right);
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(focused(&out), [(item("Undo"), true)]);

    let mut run = Run::new(Bar::new().with_orientation(Orientation::Vertical));
    run.dir = Rtl;
    assert!(!run.on("File", KeyName::Right).consume);
    let _ = run.on("File", KeyName::Left);
    assert_eq!(
        run.open(),
        Some("File"),
        "right to left the menu opens to the left"
    );
}

#[test]
fn escape_in_the_menu_closes_it_and_focus_goes_back_to_its_item_with_the_ring() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("Edit", KeyName::Enter);
    let out = run.in_menu("Edit", KeyName::Escape);
    assert!(out.consume);
    assert_eq!(run.open(), None);
    assert_eq!(
        run.return_plan(&out, true),
        Some((
            ReturnPlan {
                target: ReturnTarget::Trigger,
                visible: true
            },
            "Edit"
        ))
    );
}

#[test]
fn the_arrows_in_an_open_menu_open_the_next_and_previous_items_menus() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Down);
    let out = run.in_menu("File", KeyName::Right);
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(focused(&out), [(item("Undo"), true)]);
    assert!(
        matches!(out.popup, Some(Change::Opened { .. })),
        "the switch reports the open"
    );
    assert_eq!(run.stop(), Some("Edit"));
    let out = run.in_menu("Edit", KeyName::Left);
    assert_eq!(run.open(), Some("File"));
    assert_eq!(focused(&out), [(item("New Tab"), true)]);
    let _ = run.in_menu("File", KeyName::Escape);
    let out = run.on("File", KeyName::Escape);
    assert!(!out.consume, "Escape on a bar item passes");
}

#[test]
fn moving_from_an_open_menu_to_a_disabled_item_closes_it_and_focuses_the_item() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Down);
    let out = run.in_menu("File", KeyName::Left);
    assert_eq!(run.open(), None);
    assert_eq!(focused(&out), [(item("Help"), true)]);
    assert_eq!(
        run.return_plan(&out, true).map(|(plan, _)| plan.target),
        Some(ReturnTarget::None),
        "the item takes focus itself"
    );
    assert_eq!(run.stop(), Some("Help"));
}

#[test]
fn a_submenu_opens_on_the_arrow_and_an_item_in_it_moves_to_the_next_menu() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Down);
    for _ in 0..2 {
        let _ = run.in_menu("File", KeyName::Down);
    }
    assert_eq!(run.highlights(), [Some("Share")]);
    let out = run.in_menu("File", KeyName::Right);
    assert_eq!(focused(&out), [(item("Email link"), true)]);
    assert_eq!(run.highlights(), [Some("Share"), Some("Email link")]);
    let out = run.in_menu("Share", KeyName::Left);
    assert_eq!(focused(&out), [(item("Share"), true)]);
    assert_eq!(run.open(), Some("File"), "Left in a submenu closes only it");

    let _ = run.in_menu("File", KeyName::Right);
    let out = run.in_menu("Share", KeyName::Right);
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(focused(&out), [(item("Undo"), true)]);
    assert_eq!(run.highlights(), [Some("Undo")]);
}

#[test]
fn in_a_vertical_bar_the_arrow_back_closes_the_menu_and_the_other_does_nothing_more() {
    let mut run = Run::new(Bar::new().with_orientation(Orientation::Vertical));
    let _ = run.on("File", KeyName::Right);
    let out = run.in_menu("File", KeyName::Right);
    assert!(!out.consume);
    assert_eq!(run.open(), Some("File"));
    let out = run.in_menu("File", KeyName::Left);
    assert_eq!(run.open(), None);
    assert_eq!(
        out.popup,
        Some(Change::Closed {
            opened_by: Opener::Keyboard(OpeningKey::Down),
            reason: CloseReason::Escape
        })
    );
    assert_eq!(out.trigger, Some("File"));
}

#[test]
fn tab_and_shift_tab_in_an_open_menu_close_it_and_move_on() {
    for (mods, direction) in [
        (Mods::default(), Direction::Forward),
        (SHIFT, Direction::Backward),
    ] {
        let mut run = Run::new(Bar::new());
        let _ = run.on("Edit", KeyName::Down);
        let out = run.in_menu_with("Edit", KeyName::Tab, mods);
        assert_eq!(run.open(), None);
        assert_eq!(
            run.return_plan(&out, true),
            Some((
                ReturnPlan {
                    target: ReturnTarget::ContinueTab(direction),
                    visible: true
                },
                "Edit"
            ))
        );
    }
}

#[test]
fn choosing_an_action_runs_it_closes_the_menu_and_returns_focus_to_its_item() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Down);
    let _ = run.in_menu("File", KeyName::Down);
    let out = run.in_menu("File", KeyName::Enter);
    assert_eq!(out.invocation, Some(Invocation::Action("New Window")));
    assert_eq!(run.open(), None);
    assert_eq!(
        run.return_plan(&out, true)
            .map(|(plan, trigger)| (plan.target, trigger)),
        Some((ReturnTarget::UnlessMoved, "File"))
    );
}

#[test]
fn a_disabled_menu_item_takes_focus_and_does_nothing() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("Edit", KeyName::Down);
    let _ = run.in_menu("Edit", KeyName::Down);
    assert_eq!(run.highlights(), [Some("Redo")]);
    let out = run.in_menu("Edit", KeyName::Enter);
    assert_eq!(out.invocation, None);
    assert_eq!(run.open(), Some("Edit"));
}

#[test]
fn checkbox_and_radio_items_keep_their_state_across_the_bar() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("View", KeyName::Up);
    let out = run.in_menu("View", KeyName::Enter);
    assert_eq!(
        out.invocation,
        Some(Invocation::Checkbox {
            key: "Show full URLs",
            checked: true
        })
    );
    assert_eq!(run.open(), Some("View"), "a checkbox keeps the menu open");
    let _ = run.apply(Input::SetRadio { key: "Inès" });
    assert_eq!(
        run.bar.menu().radio(&run.rows, &Group::Profile),
        Some(&"Inès")
    );
    let view = &run.rows[2].sub;
    assert_eq!(run.bar.menu().checked(view, 1), Some(true));
}

#[test]
fn a_press_opens_on_the_menu_itself_and_a_press_on_its_item_closes_it() {
    let mut run = Run::new(Bar::new());
    let out = run.press("File");
    assert_eq!(run.open(), Some("File"));
    assert_eq!(focused(&out), [(Target::Submenu("File"), false)]);
    assert_eq!(run.highlights(), [None]);
    assert_eq!(run.stop(), Some("File"));
    let out = run.press("File");
    assert_eq!(run.open(), None);
    assert_eq!(
        run.return_plan(&out, false),
        Some((
            ReturnPlan {
                target: ReturnTarget::Trigger,
                visible: false
            },
            "File"
        ))
    );
}

#[test]
fn a_press_on_another_item_switches_menus() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let out = run.press("View");
    assert_eq!(run.open(), Some("View"));
    assert_eq!(focused(&out), [(Target::Submenu("View"), false)]);
}

const AT: Point = Point { x: 10.0, y: 10.0 };

#[test]
fn the_pointer_opens_nothing_while_every_menu_is_closed() {
    let mut run = Run::new(Bar::new());
    let _ = run.over("File", AT, 0.0);
    let out = run.over("Edit", AT, 0.1);
    assert_eq!(out, Outcome::from_nothing());
    assert_eq!(run.open(), None);
}

#[test]
fn while_a_menu_is_open_the_pointer_on_another_item_opens_its_menu_at_once() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.over("File", AT, 0.0);
    let out = run.over("View", AT, 0.01);
    assert_eq!(run.open(), Some("View"));
    assert_eq!(focused(&out), [(Target::Submenu("View"), false)]);
    assert!(matches!(
        out.popup,
        Some(Change::Opened {
            by: Opener::Hover,
            visible: false,
            ..
        })
    ));
    let out = run.in_menu("View", KeyName::Down);
    assert_eq!(focused(&out), [(item("Show bookmarks"), true)]);
}

#[test]
fn pressing_the_item_whose_menu_the_pointer_opened_keeps_it_open_then_closes_it() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.over("Edit", AT, 0.0);
    let out = run.press("Edit");
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(out.popup, None);
    assert_eq!(focused(&out), [(Target::Submenu("Edit"), false)]);
    let _ = run.press("Edit");
    assert_eq!(run.open(), None);
}

#[test]
fn the_pointer_on_a_disabled_item_closes_the_menu_and_the_next_item_opens_its_own() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let out = run.over("Help", AT, 0.0);
    assert_eq!(run.open(), None);
    assert_eq!(focused(&out), [(item("Help"), false)]);
    let out = run.over("View", AT, 0.1);
    assert_eq!(run.open(), Some("View"), "the bar stayed in menu mode");
    assert_eq!(focused(&out), [(Target::Submenu("View"), false)]);
}

#[test]
fn escape_and_focus_leaving_the_disabled_item_end_menu_mode() {
    for end in ["Escape", "blur"] {
        let mut run = Run::new(Bar::new());
        let _ = run.press("File");
        let _ = run.over("Help", AT, 0.0);
        match end {
            "Escape" => {
                let _ = run.on("Help", KeyName::Escape);
            }
            _ => run.bar.blurred(&"Help"),
        }
        let _ = run.over("View", AT, 0.1);
        assert_eq!(run.open(), None, "{end}");
    }
}

const FILE_MENU: Rect = Rect {
    x: 10.0,
    y: 24.0,
    w: 160.0,
    h: 120.0,
};

#[test]
fn crossing_another_item_on_the_way_to_the_open_menu_keeps_the_menu() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.apply(Input::LaidOut {
        level: Level::Sub("File"),
        rect: FILE_MENU,
    });
    let _ = run.over("File", Point { x: 44.0, y: 18.0 }, 0.0);
    let _ = run.left("File", 0.01);
    let out = run.over("Edit", Point { x: 50.0, y: 20.0 }, 0.02);
    assert_eq!(run.open(), Some("File"));
    assert!(!out.changed);
    assert_eq!(run.bar.next_wake(&run.popup), Some(0.02 + 0.3));
    let out = run.bar.pointer(
        &run.rows,
        &mut run.popup,
        PointerInput::Moved(Point { x: 52.0, y: 30.0 }),
        0.03,
    );
    assert!(!out.changed);
    assert_eq!(run.bar.next_wake(&run.popup), None, "the pointer arrived");
}

#[test]
fn resting_on_another_item_on_the_way_to_the_open_menu_switches_to_it() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.apply(Input::LaidOut {
        level: Level::Sub("File"),
        rect: FILE_MENU,
    });
    let _ = run.over("File", Point { x: 44.0, y: 18.0 }, 0.0);
    let _ = run.left("File", 0.01);
    let _ = run.over("Edit", Point { x: 50.0, y: 20.0 }, 0.02);
    let wake = run.bar.next_wake(&run.popup).expect("the crossing's rest");
    assert_eq!(run.tick(wake - 0.001).effects, []);
    assert_eq!(run.open(), Some("File"));
    let out = run.tick(wake);
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(focused(&out), [(Target::Submenu("Edit"), false)]);
}

#[test]
fn a_move_that_leaves_the_crossing_switches_to_the_item_under_it() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.apply(Input::LaidOut {
        level: Level::Sub("File"),
        rect: FILE_MENU,
    });
    let _ = run.over("File", Point { x: 44.0, y: 18.0 }, 0.0);
    let _ = run.left("File", 0.01);
    let _ = run.over("Edit", Point { x: 50.0, y: 20.0 }, 0.02);
    let _ = run.over("Edit", Point { x: 80.0, y: 17.0 }, 0.03);
    assert_eq!(run.open(), Some("Edit"), "it backed off along the bar");
}

#[test]
fn typing_a_letter_focuses_the_next_item_that_starts_with_it() {
    let mut run = Run::new(Bar::new());
    let out = run.on("File", KeyName::Text("p"));
    assert_eq!(focused(&out), [(item("Profiles"), true)]);
    assert!(!run.on("File", KeyName::Text("z")).consume);
    let _ = run.on("File", KeyName::Down);
    let out = run.on("File", KeyName::Text("v"));
    assert_eq!(
        run.open(),
        Some("View"),
        "from an item whose menu is open the next one opens"
    );
    assert_eq!(focused(&out), [(item("Show bookmarks"), true)]);
}

#[test]
fn an_arrow_on_an_item_whose_menu_is_open_opens_the_next_items_menu() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let out = run.on("File", KeyName::Right);
    assert_eq!(run.open(), Some("Edit"));
    assert_eq!(focused(&out), [(item("Undo"), true)]);
}

#[test]
fn tab_on_an_item_while_its_menu_is_open_closes_it_and_moves_on() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let out = run.on("File", KeyName::Tab);
    assert_eq!(run.open(), None);
    assert_eq!(
        run.return_plan(&out, true).map(|(plan, _)| plan.target),
        Some(ReturnTarget::ContinueTab(Direction::Forward))
    );
    assert!(
        !run.on("File", KeyName::Tab).consume,
        "a closed bar leaves Tab"
    );
}

#[test]
fn an_open_menu_whose_item_leaves_the_rows_closes_at_the_next_call() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("Edit");
    run.rows.remove(1);
    assert_eq!(run.open(), None);
    assert!(run.popup.is_open());
    let out = run.tick(1.0);
    assert!(!run.popup.is_open());
    assert_eq!(
        out.popup,
        Some(Change::Closed {
            opened_by: Opener::Press,
            reason: CloseReason::TriggerGone
        })
    );
}

#[test]
fn a_bar_item_is_no_menu_item_to_activate() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let out = run.apply(Input::Activate("Edit"));
    assert!(!out.consume);
    assert_eq!(run.open(), Some("File"));
    let out = run.apply(Input::Activate("New Tab"));
    assert_eq!(out.invocation, Some(Invocation::Action("New Tab")));
    assert_eq!(out.trigger, Some("File"));
}

trait Nothing {
    fn from_nothing() -> Self;
}

impl Nothing for Out {
    fn from_nothing() -> Self {
        Outcome {
            consume: false,
            changed: false,
            checks_changed: false,
            invocation: None,
            popup: None,
            trigger: None,
            opened_from: None,
            effects: Vec::new(),
        }
    }
}

#[test]
fn a_move_onto_the_next_item_reported_before_the_leave_starts_the_crossing_too() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.apply(Input::LaidOut {
        level: Level::Sub("File"),
        rect: FILE_MENU,
    });
    let _ = run.over("File", Point { x: 44.0, y: 18.0 }, 0.0);
    let _ = run.over("Edit", Point { x: 50.0, y: 20.0 }, 0.01);
    let _ = run.left("File", 0.01);
    assert_eq!(run.open(), Some("File"), "heading down to the menu");
    assert_eq!(run.bar.next_wake(&run.popup), Some(0.01 + 0.3));
}

#[test]
fn a_move_along_the_bar_from_the_open_item_switches_at_once() {
    let mut run = Run::new(Bar::new());
    let _ = run.press("File");
    let _ = run.apply(Input::LaidOut {
        level: Level::Sub("File"),
        rect: FILE_MENU,
    });
    let _ = run.over("File", Point { x: 40.0, y: 12.0 }, 0.0);
    let _ = run.over("View", Point { x: 200.0, y: 12.0 }, 0.01);
    assert_eq!(
        run.open(),
        Some("View"),
        "level with the item, away from the menu"
    );
}

#[test]
fn space_while_typing_in_a_menu_adds_to_the_search_and_activates_once_nothing_matches() {
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Enter);
    let none = Mods::default();
    for (text, now) in [("n", 0.0), ("e", 0.1), ("w", 0.2)] {
        let _ = run.in_menu_at("File", KeyName::Text(text), none, now);
    }
    let out = run.in_menu_at("File", KeyName::Space, none, 0.3);
    assert_eq!(out.invocation, None, "\"new \" matches New Tab");
    assert_eq!(run.open(), Some("File"));
    assert_eq!(run.highlights(), [Some("New Tab")]);
    let _ = run.in_menu_at("File", KeyName::Text("w"), none, 0.4);
    assert_eq!(run.highlights(), [Some("New Window")]);
    let out = run.in_menu_at("File", KeyName::Space, none, 0.5);
    assert_eq!(
        out.invocation,
        Some(Invocation::Action("New Window")),
        "\"new w \" matches nothing"
    );
    assert_eq!(run.open(), None);
}

const ON_NEW_TAB: Point = Point { x: 40.0, y: 40.0 };

#[test]
fn a_press_held_down_and_released_over_an_item_runs_it() {
    let mut run = Run::new(Bar::new());
    let _ = run.press_at("File", 0.0);
    assert_eq!(
        run.open(),
        Some("File"),
        "the press opened it as it went down"
    );
    let _ = run.over("New Tab", ON_NEW_TAB, 0.2);
    let out = run.release(Some("New Tab"), 0.25);
    assert_eq!(out.invocation, Some(Invocation::Action("New Tab")));
    assert_eq!(run.open(), None);
    assert_eq!(out.trigger, Some("File"));
}

#[test]
fn a_release_runs_the_item_it_comes_up_over_whatever_the_pointer_reported_last() {
    let mut run = Run::new(Bar::new());
    let _ = run.press_at("File", 0.0);
    let _ = run.over("New Window", ON_NEW_TAB, 0.1);
    let out = run.release(Some("New Tab"), 0.25);
    assert_eq!(out.invocation, Some(Invocation::Action("New Tab")));
    assert_eq!(run.open(), None);
}

#[test]
fn a_release_runs_nothing_too_soon_off_an_item_or_on_one_that_opens_nothing() {
    let cases = [
        ("too soon", "File", "New Tab", 0.15),
        ("a disabled item", "Edit", "Redo", 0.25),
        ("a submenu item", "File", "Share", 0.25),
    ];
    for (what, bar_item, row, released) in cases {
        let mut run = Run::new(Bar::new());
        let _ = run.press_at(bar_item, 0.0);
        let _ = run.over(row, ON_NEW_TAB, 0.1);
        let out = run.release(Some(row), released);
        assert_eq!(out.invocation, None, "{what}");
        assert_eq!(run.open(), Some(bar_item), "{what}");
    }
    let mut run = Run::new(Bar::new());
    let _ = run.press_at("File", 0.0);
    let _ = run.over("New Tab", ON_NEW_TAB, 0.1);
    let out = run.release(None, 0.5);
    assert_eq!(out.invocation, None, "released over no item");
    let out = run.release(Some("New Tab"), 0.6);
    assert_eq!(out.invocation, None, "the first release ended the press");
    let mut run = Run::new(Bar::new());
    let _ = run.press_at("File", 0.0);
    let _ = run.over("New Tab", ON_NEW_TAB, 0.1);
    let _ = run.left("New Tab", 0.2);
    let out = run.release(Some("New Window"), 0.3);
    assert_eq!(
        out.invocation, None,
        "released after the pointer left every item"
    );
    let _ = run.over("New Window", ON_NEW_TAB, 0.4);
    let out = run.release(Some("New Window"), 0.5);
    assert_eq!(out.invocation, None, "that release ended the press");
    let mut run = Run::new(Bar::new());
    let _ = run.press_at("File", 0.0);
    let _ = run.over("New Tab", ON_NEW_TAB, 0.1);
    let _ = run.left("New Tab", 0.2);
    let _ = run.over("New Window", ON_NEW_TAB, 0.3);
    let out = run.release(Some("New Window"), 0.4);
    assert_eq!(
        out.invocation,
        Some(Invocation::Action("New Window")),
        "back over an item before the release"
    );
    let mut run = Run::new(Bar::new());
    let _ = run.on("File", KeyName::Enter);
    let _ = run.over("New Tab", ON_NEW_TAB, 0.1);
    let out = run.release(Some("New Tab"), 0.5);
    assert_eq!(out.invocation, None, "no press opened the menu");
}

#[test]
fn assistive_technologys_press_opens_a_menu_on_its_first_item_and_closes_it() {
    let mut run = Run::new(Bar::new());
    let out = run.assist("File");
    assert_eq!(run.open(), Some("File"));
    assert_eq!(focused(&out), [(item("New Tab"), true)]);
    let out = run.assist("File");
    assert_eq!(run.open(), None);
    assert_eq!(
        out.popup.map(|change| matches!(
            change,
            Change::Closed {
                reason: CloseReason::TriggerPress,
                ..
            }
        )),
        Some(true)
    );
    assert_eq!(run.assist("Help"), Outcome::from_nothing());
}

#[test]
fn assistive_technologys_press_lands_where_enter_does_on_a_disabled_first_item() {
    let opened = |open: fn(&mut Run) -> Out| {
        let mut run = Run::new(Bar::new());
        run.rows[0].sub.insert(0, disabled(leaf("Unavailable")));
        focused(&open(&mut run))
    };
    let by_enter = opened(|run| run.on("File", KeyName::Enter));
    assert_eq!(by_enter, [(item("Unavailable"), true)]);
    assert_eq!(opened(|run| run.assist("File")), by_enter);
}

#[test]
fn a_menu_the_app_opens_from_an_element_gives_focus_back_to_it() {
    let open_from = || Input::OpenFrom {
        item: "File",
        by: Opener::Programmatic,
        element: "before".to_owned(),
    };
    let mut run = Run::new(Bar::new());
    let _ = run.apply(open_from());
    assert_eq!(run.highlights(), [Some("New Tab")]);
    let out = run.in_menu("File", KeyName::Escape);
    assert_eq!(out.trigger, Some("File"));
    assert_eq!(out.opened_from.as_deref(), Some("before"));
    let _ = run.apply(open_from());
    let out = run.apply(Input::Close(CloseReason::Programmatic));
    assert_eq!(out.opened_from.as_deref(), Some("before"));
    let _ = run.apply(open_from());
    let _ = run.in_menu("File", KeyName::Right);
    assert_eq!(run.open(), Some("Edit"));
    let out = run.in_menu("Edit", KeyName::Escape);
    assert_eq!(out.opened_from, None, "Edit's menu opened from File's");
    let _ = run.apply(Input::Open {
        item: "File",
        by: Opener::Programmatic,
    });
    let out = run.in_menu("File", KeyName::Escape);
    assert_eq!(out.opened_from, None);
}
