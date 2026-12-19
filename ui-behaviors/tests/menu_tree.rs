use std::num::NonZeroUsize;

use ui_behaviors::menu::{
    Anchor, Input, Invocation, ItemKind, Level, MenuTiming, Outcome, PointerInput, Target,
};
use ui_behaviors::overlay::{Overlays, PopupId, Within};
use ui_behaviors::popup::{Change, CloseReason, Opener, OpeningKey, OutsideTarget, Popup};
use ui_behaviors::{
    Direction, Effect, Item, KeyName, KeyPress, LayoutDirection, Menu, MenuItem, Mods, Point, Rect,
    RowKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Sort;

#[derive(Clone, Debug)]
struct Entry {
    key: &'static str,
    kind: ItemKind<Sort>,
    disabled: bool,
    sub: Vec<Entry>,
    row: RowKind,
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
        self.disabled
    }
    fn row_kind(&self) -> RowKind {
        self.row
    }
}

impl MenuItem for Entry {
    type Group = Sort;
    fn kind(&self) -> ItemKind<Sort> {
        self.kind.clone()
    }
    fn submenu(&self) -> Option<&Vec<Entry>> {
        Some(&self.sub)
    }
}

fn row(key: &'static str, sub: Vec<Entry>) -> Entry {
    let kind = match key {
        _ if !sub.is_empty() => ItemKind::Submenu,
        "Wrap" => ItemKind::Checkbox,
        "Name" | "Size" => ItemKind::Radio { group: Sort },
        _ => ItemKind::Action,
    };
    Entry {
        key,
        kind,
        disabled: false,
        sub,
        row: RowKind::Choice,
    }
}

fn disabled(entry: Entry) -> Entry {
    Entry {
        disabled: true,
        ..entry
    }
}

fn item(name: &'static str) -> Entry {
    row(name, Vec::new())
}

fn rows() -> Vec<Entry> {
    let deep = row("Deep", vec![item("Leaf")]);
    let more = row("More", vec![item("Wrap"), item("Name"), item("Size"), deep]);
    vec![
        item("New"),
        row("Share", vec![disabled(item("Chat")), item("Mail"), more]),
        row("Export", vec![item("PDF"), item("PNG")]),
        disabled(row("Locked", vec![item("Never")])),
        row(
            "Empty",
            vec![disabled(item("Gone")), disabled(item("Lost"))],
        ),
        item("Quit"),
    ]
}

type Out = Outcome<&'static str, Sort>;

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();
const ROOT: Level<&'static str> = Level::Root;
const DOWN: Opener = Opener::Keyboard(OpeningKey::Down);
const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

fn sub(trigger: &'static str) -> Level<&'static str> {
    Level::Sub(trigger)
}

const OFF_EVERY_LAID_OUT_RECT: (f64, f64) = (-1000.0, -1000.0);

struct Fixture {
    rows: Vec<Entry>,
    menu: Menu<&'static str, Sort>,
    popup: Popup,
    dir: LayoutDirection,
    hovers: f64,
}

impl Fixture {
    fn new(dir: LayoutDirection) -> Self {
        Fixture {
            rows: rows(),
            menu: Menu::new(),
            popup: Popup::new(Menu::<&'static str, Sort>::policy()),
            dir,
            hovers: 0.0,
        }
    }

    fn open_by_keyboard(dir: LayoutDirection) -> Self {
        let mut fixture = Fixture::new(dir);
        let _ = fixture.apply(Input::Open(DOWN));
        fixture
    }

    fn apply(&mut self, input: Input<&'static str>) -> Out {
        self.menu.apply(&self.rows, &mut self.popup, input)
    }

    fn press_with(&mut self, level: &Level<&'static str>, press: KeyPress<'_>) -> Out {
        self.menu
            .on_popup_key(&self.rows, &mut self.popup, level, &press, PAGE, self.dir)
    }

    fn key(&mut self, level: &Level<&'static str>, key: KeyName<'_>) -> Out {
        self.press_with(
            level,
            KeyPress {
                key,
                mods: Mods::default(),
                repeat: false,
                now: 0.0,
            },
        )
    }

    fn keys(&mut self, path: &[(Level<&'static str>, KeyName<'static>)]) -> Out {
        let mut last = None;
        for (level, key) in path {
            last = Some(self.key(level, *key));
        }
        last.expect("a key")
    }

    fn pointer(&mut self, input: PointerInput<&'static str>, now: f64) -> Out {
        self.menu.pointer(&self.rows, &mut self.popup, input, now)
    }

    fn over(&mut self, row: &'static str, x: f64, y: f64, now: f64) -> Out {
        let at = Point { x, y };
        self.pointer(PointerInput::Over { row, at }, now)
    }

    fn hover(&mut self, row: &'static str, now: f64) -> Out {
        self.hovers += 1.0;
        let (x, y) = OFF_EVERY_LAID_OUT_RECT;
        self.over(row, x - self.hovers, y, now)
    }

    fn left(&mut self, row: &'static str, now: f64) -> Out {
        self.pointer(PointerInput::Left(row), now)
    }

    fn moved(&mut self, x: f64, y: f64, now: f64) -> Out {
        self.pointer(PointerInput::Moved(Point { x, y }), now)
    }

    fn tick(&mut self, now: f64) -> Out {
        self.menu.tick(&self.rows, &self.popup, now)
    }

    fn laid_out(&mut self, level: Level<&'static str>, rect: Rect) {
        let out = self.apply(Input::LaidOut { level, rect });
        assert!(out.consume && out.effects.is_empty() && out.popup.is_none());
    }

    fn wake(&self) -> Option<f64> {
        self.menu.next_wake(&self.popup)
    }

    fn shape(&self) -> String {
        shape(&self.menu, &self.rows, &self.popup)
    }
}

fn shape(menu: &Menu<&'static str, Sort>, rows: &Vec<Entry>, popup: &Popup) -> String {
    menu.levels(rows, popup)
        .iter()
        .map(|open| {
            let level = match open.level {
                Level::Root => "root",
                Level::Sub(trigger) => trigger,
            };
            let active = open.active.map_or("-", |i| open.rows[i].key);
            let expanded = if open.expanded { ">" } else { "" };
            format!("{level}:{active}{expanded}")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn effects(out: &Out) -> Vec<String> {
    out.effects
        .iter()
        .map(|effect| match effect {
            Effect::Focus { target, visible } => {
                let ring = if *visible { " ring" } else { "" };
                match target {
                    Target::Surface => format!("focus menu{ring}"),
                    Target::Submenu(trigger) => format!("focus submenu {trigger}{ring}"),
                    Target::Item(key) => format!("focus {key}{ring}"),
                }
            }
            Effect::Reveal {
                target: Target::Item(key),
            } => format!("reveal {key}"),
            other => format!("{other:?}"),
        })
        .collect()
}

fn closed(out: &Out) -> Option<CloseReason> {
    match out.popup {
        Some(Change::Closed { reason, .. }) => Some(reason),
        _ => None,
    }
}

struct SubmenuKeys {
    into: KeyName<'static>,
    out_of: KeyName<'static>,
}

fn submenu_keys(dir: LayoutDirection) -> SubmenuKeys {
    match dir {
        LayoutDirection::LeftToRight => SubmenuKeys {
            into: KeyName::Right,
            out_of: KeyName::Left,
        },
        LayoutDirection::RightToLeft => SubmenuKeys {
            into: KeyName::Left,
            out_of: KeyName::Right,
        },
    }
}

#[test]
fn the_forward_arrow_enter_and_space_open_a_submenu_on_its_first_enabled_row() {
    for dir in [LTR, RTL] {
        for opening in [submenu_keys(dir).into, KeyName::Enter, KeyName::Space] {
            let mut menu = Fixture::open_by_keyboard(dir);
            let out = menu.keys(&[(ROOT, KeyName::Down), (ROOT, opening)]);
            assert!(out.consume, "{opening:?} {dir:?}");
            assert_eq!(effects(&out), ["focus Mail ring", "reveal Mail"]);
            assert_eq!(out.popup, None);
            assert_eq!(out.invocation, None);
            assert_eq!(menu.shape(), "root:Share> | Share:Mail");

            let up = menu.key(&sub("Share"), KeyName::Up);
            assert_eq!(effects(&up), ["focus Chat ring", "reveal Chat"]);
            assert_eq!(
                menu.shape(),
                "root:Share> | Share:Chat",
                "arrows visit a disabled row"
            );
        }
    }
}

#[test]
fn a_submenu_with_no_enabled_row_opens_with_focus_on_itself() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let out = menu.keys(&[
        (ROOT, KeyName::End),
        (ROOT, KeyName::Up),
        (ROOT, KeyName::Right),
    ]);
    assert_eq!(effects(&out), ["focus submenu Empty ring"]);
    assert_eq!(menu.shape(), "root:Empty> | Empty:-");

    let down = menu.key(&sub("Empty"), KeyName::Down);
    assert_eq!(effects(&down), ["focus Gone ring", "reveal Gone"]);
}

#[test]
fn a_disabled_submenu_row_takes_the_opening_keys_and_opens_nothing() {
    for dir in [LTR, RTL] {
        for opening in [submenu_keys(dir).into, KeyName::Enter, KeyName::Space] {
            let mut menu = Fixture::open_by_keyboard(dir);
            let out = menu.keys(&[
                (ROOT, KeyName::Down),
                (ROOT, KeyName::Down),
                (ROOT, KeyName::Down),
                (ROOT, opening),
            ]);
            assert!(out.consume, "{opening:?} {dir:?}");
            assert!(out.effects.is_empty());
            assert_eq!(menu.shape(), "root:Locked");
        }
    }
}

#[test]
fn the_inline_arrows_pass_through_where_there_is_nothing_to_open_or_close() {
    for dir in [LTR, RTL] {
        let SubmenuKeys { into, out_of } = submenu_keys(dir);
        let mut menu = Fixture::open_by_keyboard(dir);
        assert!(!menu.key(&ROOT, into).consume, "an action opens nothing");
        assert!(!menu.key(&ROOT, out_of).consume, "the root has no parent");
        assert_eq!(menu.shape(), "root:New");

        let _ = menu.keys(&[(ROOT, KeyName::Down), (ROOT, into)]);
        assert!(!menu.key(&sub("Share"), into).consume, "Mail is an action");
        assert!(
            !menu.key(&sub("Export"), out_of).consume,
            "Export isn't open"
        );
        assert_eq!(menu.shape(), "root:Share> | Share:Mail");
    }
}

#[test]
fn a_held_opening_key_is_consumed_and_opens_nothing() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.key(&ROOT, KeyName::Down);
    for key in [KeyName::Right, KeyName::Enter] {
        let out = menu.press_with(
            &ROOT,
            KeyPress {
                key,
                mods: Mods::default(),
                repeat: true,
                now: 0.0,
            },
        );
        assert!(out.consume && out.effects.is_empty());
        assert_eq!(menu.shape(), "root:Share");
    }
}

#[test]
fn the_backward_arrow_and_escape_close_one_level_and_return_to_its_row() {
    for dir in [LTR, RTL] {
        let SubmenuKeys { into, out_of } = submenu_keys(dir);
        for closing in [out_of, KeyName::Escape] {
            let mut menu = Fixture::open_by_keyboard(dir);
            let _ = menu.keys(&[
                (ROOT, KeyName::Down),
                (ROOT, into),
                (sub("Share"), KeyName::Down),
                (sub("Share"), into),
                (sub("More"), KeyName::End),
                (sub("More"), into),
            ]);
            assert_eq!(
                menu.shape(),
                "root:Share> | Share:More> | More:Deep> | Deep:Leaf",
                "three submenus deep"
            );

            let out = menu.key(&sub("Deep"), closing);
            assert!(out.consume);
            assert_eq!(out.popup, None);
            assert_eq!(effects(&out), ["focus Deep ring", "reveal Deep"]);
            assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Deep");

            let out = menu.key(&sub("Share"), closing);
            assert_eq!(effects(&out), ["focus Share ring", "reveal Share"]);
            assert_eq!(
                menu.shape(),
                "root:Share",
                "a level closes with all under it"
            );
        }
    }
}

#[test]
fn escape_in_the_root_closes_the_whole_menu_even_under_a_submenu_the_pointer_opened() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.hover("Share", 1.0);
    let _ = menu.tick(1.1);
    assert_eq!(menu.shape(), "root:Share> | Share:-");

    let out = menu.key(&ROOT, KeyName::Escape);
    assert!(out.consume);
    assert_eq!(closed(&out), Some(CloseReason::Escape));
    assert_eq!(menu.shape(), "");
}

#[test]
fn tab_at_any_depth_closes_the_whole_menu_and_moves_on() {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    for (mods, direction) in [
        (Mods::default(), Direction::Forward),
        (shift, Direction::Backward),
    ] {
        let mut menu = Fixture::open_by_keyboard(LTR);
        let _ = menu.keys(&[
            (ROOT, KeyName::Down),
            (ROOT, KeyName::Right),
            (sub("Share"), KeyName::Down),
            (sub("Share"), KeyName::Right),
        ]);
        let out = menu.press_with(
            &sub("More"),
            KeyPress {
                key: KeyName::Tab,
                mods,
                repeat: false,
                now: 0.0,
            },
        );
        assert_eq!(closed(&out), Some(CloseReason::Tab(direction)));
        assert_eq!(menu.shape(), "");
    }
}

#[test]
fn an_action_two_levels_down_closes_the_whole_menu_and_a_checkable_item_keeps_it() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.keys(&[
        (ROOT, KeyName::Down),
        (ROOT, KeyName::Right),
        (sub("Share"), KeyName::Down),
        (sub("Share"), KeyName::Right),
    ]);
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Wrap");

    let out = menu.key(&sub("More"), KeyName::Space);
    assert_eq!(
        out.invocation,
        Some(Invocation::Checkbox {
            key: "Wrap",
            checked: true
        })
    );
    assert_eq!(out.popup, None);
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Wrap");

    let out = menu.keys(&[(sub("More"), KeyName::Down), (sub("More"), KeyName::Enter)]);
    assert_eq!(
        out.invocation,
        Some(Invocation::Radio {
            key: "Name",
            group: Sort
        })
    );
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Name");

    let out = menu.keys(&[
        (sub("More"), KeyName::End),
        (sub("More"), KeyName::Right),
        (sub("Deep"), KeyName::Enter),
    ]);
    assert_eq!(out.invocation, Some(Invocation::Action("Leaf")));
    assert_eq!(closed(&out), Some(CloseReason::Selection));
    assert_eq!(menu.shape(), "");
}

#[test]
fn moving_the_highlight_off_a_row_closes_the_submenu_open_from_it() {
    let cases: [(KeyName<'static>, &str); 4] = [
        (KeyName::Down, "root:Export"),
        (KeyName::Up, "root:New"),
        (KeyName::End, "root:Quit"),
        (KeyName::Text("q"), "root:Quit"),
    ];
    for (key, shape) in cases {
        let mut menu = Fixture::open_by_keyboard(LTR);
        let _ = menu.hover("Share", 1.0);
        let _ = menu.tick(1.1);
        assert_eq!(menu.shape(), "root:Share> | Share:-");
        let _ = menu.key(&ROOT, key);
        assert_eq!(menu.shape(), shape, "{key:?}");
    }
}

#[test]
fn the_forward_arrow_on_a_row_whose_submenu_the_pointer_opened_moves_into_it() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.hover("Share", 1.0);
    let _ = menu.tick(1.1);
    let out = menu.key(&ROOT, KeyName::Right);
    assert_eq!(effects(&out), ["focus Mail ring", "reveal Mail"]);
    assert_eq!(menu.shape(), "root:Share> | Share:Mail");
}

#[test]
fn typed_text_searches_the_level_it_is_typed_in() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.keys(&[(ROOT, KeyName::Down), (ROOT, KeyName::Right)]);
    let out = menu.key(&sub("Share"), KeyName::Text("m"));
    assert_eq!(effects(&out), ["focus More ring", "reveal More"]);
    assert_eq!(menu.shape(), "root:Share> | Share:More");

    let out = menu.key(&sub("Share"), KeyName::Text("e"));
    assert!(
        out.consume && out.effects.is_empty(),
        "Export is a root row"
    );

    let out = menu.key(&ROOT, KeyName::Text("e"));
    assert_eq!(effects(&out), ["focus Export ring", "reveal Export"]);
    assert_eq!(menu.shape(), "root:Export", "the root has its own query");
}

#[test]
fn real_focus_seen_on_another_row_moves_that_levels_highlight() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.keys(&[(ROOT, KeyName::Down), (ROOT, KeyName::Right)]);

    menu.menu
        .observe_focus(&menu.rows, &menu.popup, &sub("Share"), Some(&"More"));
    assert_eq!(menu.shape(), "root:Share> | Share:More");
    menu.menu
        .observe_focus(&menu.rows, &menu.popup, &sub("Share"), None);
    assert_eq!(menu.shape(), "root:Share> | Share:-");
    menu.menu
        .observe_focus(&menu.rows, &menu.popup, &ROOT, Some(&"Share"));
    assert_eq!(
        menu.shape(),
        "root:Share> | Share:-",
        "its own row keeps it open"
    );
    menu.menu
        .observe_focus(&menu.rows, &menu.popup, &ROOT, None);
    assert_eq!(menu.shape(), "root:Share> | Share:-", "so does the surface");
    menu.menu
        .observe_focus(&menu.rows, &menu.popup, &ROOT, Some(&"Quit"));
    assert_eq!(menu.shape(), "root:Quit");
}

#[test]
fn a_pointer_that_moves_onto_a_row_highlights_and_focuses_it_at_once_with_no_ring() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let out = menu.hover("Quit", 1.0);
    assert!(out.changed);
    assert_eq!(effects(&out), ["focus Quit"]);
    assert_eq!(menu.shape(), "root:Quit");
    assert_eq!(menu.wake(), None, "an action has nothing to open");

    let out = menu.hover("Locked", 1.0);
    assert_eq!(effects(&out), ["focus Locked"]);
    assert_eq!(menu.wake(), None, "a disabled submenu row opens nothing");
}

#[test]
fn moving_on_over_the_highlighted_row_changes_nothing() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Quit", 10.0, 110.0, 1.0);
    let out = menu.over("Quit", 12.0, 110.0, 1.1);
    assert!(!out.changed && out.effects.is_empty());
    assert_eq!(menu.shape(), "root:Quit");
}

#[test]
fn a_move_over_a_row_the_keyboard_left_takes_the_highlight_back() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Quit", 10.0, 110.0, 1.0);
    let _ = menu.key(&ROOT, KeyName::Home);
    assert_eq!(menu.shape(), "root:New");

    let out = menu.over("Quit", 12.0, 110.0, 1.1);
    assert_eq!(effects(&out), ["focus Quit"]);
    assert_eq!(menu.shape(), "root:Quit");
}

#[test]
fn a_row_under_a_pointer_that_does_not_move_takes_nothing_from_the_keyboard() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Quit", 10.0, 110.0, 1.0);
    let _ = menu.key(&ROOT, KeyName::Home);

    let same_point = menu.over("Quit", 10.0, 110.0, 1.1);
    assert!(!same_point.changed && same_point.effects.is_empty());
    assert_eq!(menu.shape(), "root:New");
}

#[test]
fn a_submenu_row_opens_after_the_pointer_rested_on_it_for_the_open_delay() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let out = menu.hover("Share", 1.0);
    assert_eq!(effects(&out), ["focus Share"]);
    assert_eq!(menu.shape(), "root:Share");
    assert_eq!(menu.wake(), Some(1.1));

    let early = menu.tick(1.099);
    assert!(!early.changed);
    assert_eq!(menu.shape(), "root:Share", "closed at 99 ms");

    let due = menu.tick(1.1);
    assert!(due.changed);
    assert!(due.effects.is_empty(), "focus stays on the row");
    assert_eq!(due.popup, None);
    assert_eq!(menu.shape(), "root:Share> | Share:-", "open at 100 ms");
    assert_eq!(menu.wake(), None);

    let again = menu.tick(1.1);
    assert!(!again.changed && again.effects.is_empty());
    assert_eq!(menu.shape(), "root:Share> | Share:-");
}

fn wakes_at(menu: &Fixture, due: f64) -> bool {
    menu.wake().is_some_and(|wake| (wake - due).abs() < 1e-9)
}

#[test]
fn each_move_over_the_row_restarts_its_open_delay_and_the_same_point_again_does_not() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Share", 60.0, 30.0, 1.0);
    assert!(wakes_at(&menu, 1.1));
    let _ = menu.over("Share", 62.0, 30.0, 1.08);
    assert!(
        wakes_at(&menu, 1.18),
        "100 ms after the last move: {:?}",
        menu.wake()
    );

    let still_moving = menu.tick(1.1);
    assert!(!still_moving.changed);
    assert_eq!(
        menu.shape(),
        "root:Share",
        "closed 100 ms after the first move"
    );

    let _ = menu.over("Share", 62.0, 30.0, 1.15);
    assert!(
        wakes_at(&menu, 1.18),
        "the same point again is no move: {:?}",
        menu.wake()
    );

    let short_of_the_rest = menu.tick(1.179);
    assert!(!short_of_the_rest.changed);
    let rested = menu.tick(1.181);
    assert!(rested.changed);
    assert_eq!(menu.shape(), "root:Share> | Share:-");
}

#[test]
fn the_keyboard_starts_no_open_delay_and_the_pointer_arriving_does() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.key(&ROOT, KeyName::Down);
    assert_eq!(menu.wake(), None, "the keyboard starts no delay");
    let out = menu.hover("Share", 2.0);
    assert_eq!(
        effects(&out),
        ["focus Share"],
        "the pointer arrived: the ring goes"
    );
    assert_eq!(menu.wake(), Some(2.1));
}

#[test]
fn leaving_a_submenu_row_before_the_delay_cancels_its_open() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.hover("Share", 1.0);
    let out = menu.left("Share", 1.05);
    assert!(!out.changed && out.effects.is_empty());
    assert_eq!(menu.wake(), None);
    let _ = menu.tick(1.1);
    assert_eq!(
        menu.shape(),
        "root:Share",
        "the highlight stays where the pointer was"
    );
}

#[test]
fn moving_onto_another_submenu_row_switches_after_the_delay() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.hover("Share", 1.0);
    let _ = menu.tick(1.1);

    let _ = menu.left("Share", 2.0);
    let out = menu.hover("Export", 2.0);
    assert_eq!(effects(&out), ["focus Export"]);
    assert_eq!(
        menu.shape(),
        "root:Export",
        "the first submenu closes at once"
    );
    assert_eq!(menu.wake(), Some(2.1));
    let _ = menu.tick(2.1);
    assert_eq!(menu.shape(), "root:Export> | Export:-");
}

#[test]
fn a_press_on_a_submenu_row_opens_it_and_keeps_focus_and_a_second_press_keeps_it_open() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let out = menu.apply(Input::Activate("Share"));
    assert!(out.consume);
    assert_eq!(out.invocation, None);
    assert_eq!(effects(&out), ["focus Share"]);
    assert_eq!(menu.shape(), "root:Share> | Share:-");

    let again = menu.apply(Input::Activate("Share"));
    assert!(again.consume && again.effects.is_empty());
    assert_eq!(menu.shape(), "root:Share> | Share:-");

    let locked = menu.apply(Input::Activate("Locked"));
    assert!(locked.consume && locked.effects.is_empty());
    assert_eq!(
        menu.shape(),
        "root:Share> | Share:-",
        "a disabled row does nothing"
    );
}

#[test]
fn a_press_reaches_a_row_of_any_open_level_and_of_no_closed_one() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    assert!(
        !menu.apply(Input::Activate("Wrap")).consume,
        "More isn't open"
    );

    let _ = menu.apply(Input::Activate("Share"));
    let _ = menu.apply(Input::Activate("More"));
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:-");
    let out = menu.apply(Input::Activate("Wrap"));
    assert_eq!(
        out.invocation,
        Some(Invocation::Checkbox {
            key: "Wrap",
            checked: true
        })
    );
    assert_eq!(effects(&out), ["focus Wrap", "reveal Wrap"]);
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Wrap");

    let out = menu.apply(Input::Activate("Mail"));
    assert_eq!(out.invocation, Some(Invocation::Action("Mail")));
    assert_eq!(closed(&out), Some(CloseReason::Selection));
}

const SHARE_SUBMENU_ON_THE_RIGHT: Rect = Rect::from_xywh([104.0, 20.0, 100.0, 60.0]);
const SHARE_SUBMENU_FLIPPED_LEFT: Rect = Rect::from_xywh([-204.0, 20.0, 100.0, 60.0]);

#[derive(Clone, Copy, Debug)]
enum Side {
    Right,
    FlippedLeft,
}

impl Side {
    fn x(self, x: f64) -> f64 {
        match self {
            Side::Right => x,
            Side::FlippedLeft => -x,
        }
    }

    fn share_submenu(self) -> Rect {
        match self {
            Side::Right => SHARE_SUBMENU_ON_THE_RIGHT,
            Side::FlippedLeft => SHARE_SUBMENU_FLIPPED_LEFT,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Reported {
    SurfaceThenRow,
    RowThenSurface,
}

impl Fixture {
    fn moves_over(
        &mut self,
        row: &'static str,
        (x, y): (f64, f64),
        now: f64,
        reported: Reported,
    ) -> Vec<String> {
        let outs = match reported {
            Reported::SurfaceThenRow => [self.moved(x, y, now), self.over(row, x, y, now)],
            Reported::RowThenSurface => [self.over(row, x, y, now), self.moved(x, y, now)],
        };
        outs.iter().flat_map(effects).collect()
    }
}

fn crossing(side: Side, reported: Reported) -> Fixture {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Share", side.x(60.0), 30.0, 1.0);
    let _ = menu.tick(1.1);
    menu.laid_out(sub("Share"), side.share_submenu());

    let focus = menu.moves_over("Export", (side.x(62.0), 41.0), 2.0, reported);
    assert!(focus.is_empty(), "{side:?} {reported:?}: {focus:?}");
    let left = menu.left("Share", 2.0);
    assert!(!left.changed && left.effects.is_empty());
    assert_eq!(menu.shape(), "root:Share> | Share:-", "{side:?}");
    menu
}

#[test]
fn a_pointer_crossing_a_sibling_toward_the_open_submenu_changes_nothing() {
    for side in [Side::Right, Side::FlippedLeft] {
        for reported in [Reported::SurfaceThenRow, Reported::RowThenSurface] {
            let mut menu = crossing(side, reported);
            assert_eq!(menu.wake(), Some(2.1), "the rest timer is armed");

            let out = menu.over("Export", side.x(80.0), 50.0, 2.05);
            assert!(!out.changed && out.effects.is_empty());
            assert_eq!(menu.shape(), "root:Share> | Share:-");
            assert_eq!(menu.wake(), Some(2.15), "each move that holds re-arms it");
        }
    }
}

#[test]
fn a_move_reported_by_its_row_and_again_as_a_bare_point_comes_in_either_order() {
    for reported in [Reported::SurfaceThenRow, Reported::RowThenSurface] {
        let mut menu = crossing(Side::Right, reported);
        let focus = menu.moves_over("Export", (62.0, 55.0), 2.1, reported);
        assert_eq!(focus, ["focus Export"], "{reported:?}");
        assert_eq!(menu.shape(), "root:Export");
    }
}

#[test]
fn a_move_out_of_the_triangle_hands_the_highlight_to_the_row_under_the_pointer() {
    for side in [Side::Right, Side::FlippedLeft] {
        let mut menu = crossing(side, Reported::SurfaceThenRow);
        let out = menu.over("Export", side.x(62.0), 55.0, 2.1);
        assert!(out.changed);
        assert_eq!(effects(&out), ["focus Export"]);
        assert_eq!(menu.shape(), "root:Export", "Share's submenu closed");
        assert_eq!(menu.wake(), Some(2.2), "Export's own open delay runs");
    }
}

#[test]
fn a_move_off_the_rows_never_ends_a_crossing_nor_rearms_its_rest_timer() {
    let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
    let _ = menu.left("Export", 2.04);
    let out = menu.moved(62.0, 300.0, 2.04);
    assert!(!out.changed && out.effects.is_empty());
    assert_eq!(menu.wake(), Some(2.1), "the rest timer runs on");
    assert_eq!(menu.shape(), "root:Share> | Share:-");

    let back = menu.over("Export", 80.0, 50.0, 2.05);
    assert!(
        !back.changed && back.effects.is_empty(),
        "inside the triangle, and closer than the last move over a row"
    );
    assert_eq!(menu.shape(), "root:Share> | Share:-");
    assert_eq!(menu.wake(), Some(2.15));

    let out = menu.over("Quit", 62.0, 110.0, 2.1);
    assert_eq!(
        effects(&out),
        ["focus Quit"],
        "a sibling outside the triangle takes over"
    );
    assert_eq!(menu.shape(), "root:Quit");
}

#[test]
fn a_crossing_that_rests_for_the_rest_time_gives_up_to_the_row_under_the_pointer() {
    let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
    let _ = menu.over("Export", 80.0, 50.0, 2.05);
    assert_eq!(menu.wake(), Some(2.15));

    let early = menu.tick(2.149);
    assert!(!early.changed);
    assert_eq!(menu.shape(), "root:Share> | Share:-", "held at 99 ms");

    let due = menu.tick(2.15);
    assert!(due.changed);
    assert_eq!(effects(&due), ["focus Export"]);
    assert_eq!(menu.shape(), "root:Export", "given up at 100 ms");
    assert_eq!(menu.wake(), Some(2.25));

    let again = menu.tick(2.15);
    assert!(!again.changed && again.effects.is_empty());
}

#[test]
fn a_crossing_that_rests_out_between_rows_ends_and_the_submenu_stays() {
    let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
    let _ = menu.left("Export", 2.1);
    let out = menu.tick(5.0);
    assert!(!out.changed && out.effects.is_empty());
    assert_eq!(menu.wake(), None);
    assert_eq!(menu.shape(), "root:Share> | Share:-");
}

#[test]
fn a_move_into_the_submenu_ends_the_crossing_without_a_switch() {
    for reported in [Reported::SurfaceThenRow, Reported::RowThenSurface] {
        let mut menu = crossing(Side::Right, reported);
        let _ = menu.over("Export", 80.0, 50.0, 2.05);

        let focus = menu.moves_over("Mail", (110.0, 50.0), 2.1, reported);
        assert_eq!(focus, ["focus Mail"], "{reported:?}");
        let _ = menu.left("Export", 2.1);
        assert_eq!(menu.shape(), "root:Share> | Share:Mail");
        assert_eq!(menu.wake(), None, "no rest timer survives the arrival");

        let _ = menu.tick(10.0);
        assert_eq!(menu.shape(), "root:Share> | Share:Mail");
    }
}

#[test]
fn a_move_into_the_submenus_own_padding_ends_the_crossing_too() {
    let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
    let out = menu.moved(106.0, 22.0, 2.1);
    assert!(!out.changed && out.effects.is_empty());
    let _ = menu.left("Export", 2.1);
    assert_eq!(menu.wake(), None);
    let _ = menu.tick(10.0);
    assert_eq!(menu.shape(), "root:Share> | Share:-");
}

#[test]
fn a_move_to_where_the_pointer_already_is_does_not_rearm_the_rest_timer() {
    let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
    let _ = menu.over("Export", 80.0, 50.0, 2.05);
    let _ = menu.over("Export", 80.0, 50.0, 2.08);
    let _ = menu.moved(80.0, 50.0, 2.08);
    assert_eq!(menu.wake(), Some(2.15));
}

#[test]
fn moving_back_onto_the_open_submenus_row_keeps_it_and_ends_the_crossing() {
    for reported in [Reported::SurfaceThenRow, Reported::RowThenSurface] {
        let mut menu = crossing(Side::Right, reported);
        let focus = menu.moves_over("Share", (60.0, 30.0), 2.1, reported);
        assert_eq!(focus, ["focus Share"], "{reported:?}");
        let _ = menu.left("Export", 2.1);
        assert_eq!(
            menu.shape(),
            "root:Share> | Share:-",
            "the submenu never closed"
        );
        assert_eq!(menu.wake(), None);
    }
}

#[test]
fn leaving_a_submenus_row_straight_into_the_submenu_starts_no_crossing() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Share", 60.0, 30.0, 1.0);
    let _ = menu.tick(1.1);
    menu.laid_out(sub("Share"), Rect::from_xywh([100.0, 20.0, 100.0, 60.0]));

    let _ = menu.moved(101.0, 30.0, 2.0);
    let _ = menu.left("Share", 2.0);
    assert_eq!(menu.wake(), None);
    assert_eq!(menu.shape(), "root:Share> | Share:-");
}

#[test]
fn before_the_submenu_is_laid_out_a_sibling_takes_over_at_once() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.over("Share", 60.0, 30.0, 1.0);
    let _ = menu.tick(1.1);

    let out = menu.over("Export", 62.0, 41.0, 2.0);
    assert_eq!(effects(&out), ["focus Export"]);
    assert_eq!(menu.shape(), "root:Export");
}

#[test]
fn a_crossing_one_level_down_guards_that_levels_siblings() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.apply(Input::Activate("Share"));
    menu.laid_out(sub("Share"), Rect::from_xywh([104.0, 20.0, 100.0, 60.0]));
    let _ = menu.over("More", 150.0, 70.0, 1.0);
    let _ = menu.tick(1.1);
    menu.laid_out(sub("More"), Rect::from_xywh([208.0, 60.0, 100.0, 80.0]));
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:-");

    let held = menu.over("Mail", 160.0, 59.0, 2.0);
    let _ = menu.left("More", 2.0);
    assert!(!held.changed);
    assert_eq!(menu.shape(), "root:Share> | Share:More> | More:-");

    let gone = menu.over("Mail", 150.0, 45.0, 2.1);
    assert_eq!(effects(&gone), ["focus Mail"]);
    assert_eq!(menu.shape(), "root:Share> | Share:Mail");
}

#[test]
fn a_tick_after_the_menu_closed_or_opened_afresh_opens_nothing() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let _ = menu.hover("Share", 1.0);
    let _ = menu.apply(Input::Close(CloseReason::WindowBlur));
    assert_eq!(menu.wake(), None);
    let out = menu.tick(1.1);
    assert!(!out.changed && out.effects.is_empty() && out.popup.is_none());
    assert_eq!(menu.shape(), "");

    let _ = menu.apply(Input::Open(Opener::Press));
    let out = menu.tick(1.2);
    assert!(!out.changed);
    assert_eq!(menu.shape(), "root:-", "the old hover is not this open's");
}

#[test]
fn pointer_input_for_a_closed_menu_or_an_unknown_row_changes_nothing() {
    let mut menu = Fixture::new(LTR);
    for out in [
        menu.hover("Share", 1.0),
        menu.left("Share", 1.0),
        menu.moved(1.0, 1.0, 1.0),
        menu.tick(5.0),
    ] {
        assert!(!out.changed && out.effects.is_empty() && out.popup.is_none());
    }
    assert!(!menu.popup.is_open());

    let mut menu = Fixture::open_by_keyboard(LTR);
    let out = menu.hover("Mail", 1.0);
    assert!(!out.changed && out.effects.is_empty(), "Share isn't open");
    assert_eq!(menu.shape(), "root:New");
}

const AT: Point = Point { x: 40.0, y: 50.0 };
const MENU_KEY: Opener = Opener::Keyboard(OpeningKey::ContextMenu);

#[test]
fn a_menu_opened_at_a_point_keeps_it_and_opens_by_its_opener() {
    let mut menu = Fixture::new(LTR);
    let out = menu.apply(Input::OpenAt(Opener::Press, AT));
    assert_eq!(effects(&out), ["focus menu"]);
    assert_eq!(menu.menu.anchor(&menu.popup), Some(&Anchor::Point(AT)));
    assert_eq!(menu.shape(), "root:-");

    let mut menu = Fixture::new(LTR);
    let out = menu.apply(Input::OpenAt(MENU_KEY, AT));
    assert_eq!(effects(&out), ["focus New ring", "reveal New"]);

    let mut menu = Fixture::new(LTR);
    let out = menu.apply(Input::OpenOn(MENU_KEY, "second".into()));
    assert_eq!(effects(&out), ["focus New ring", "reveal New"]);
    assert_eq!(
        menu.menu.anchor(&menu.popup),
        Some(&Anchor::Element("second".into())),
        "the element that held focus, as the host named it"
    );

    let menu = Fixture::open_by_keyboard(LTR);
    assert_eq!(menu.menu.anchor(&menu.popup), None, "a menu on its trigger");
}

#[test]
fn opening_at_a_point_while_open_starts_afresh_there() {
    let mut menu = Fixture::new(LTR);
    let _ = menu.apply(Input::OpenAt(MENU_KEY, AT));
    let _ = menu.keys(&[(ROOT, KeyName::Down), (ROOT, KeyName::Right)]);
    let before = menu.popup.session();
    assert_eq!(menu.shape(), "root:Share> | Share:Mail");

    let there = Point { x: 200.0, y: 90.0 };
    let out = menu.apply(Input::OpenAt(Opener::Press, there));
    assert!(matches!(
        out.popup,
        Some(Change::Opened {
            by: Opener::Press,
            ..
        })
    ));
    assert_eq!(effects(&out), ["focus menu"]);
    assert_eq!(menu.menu.anchor(&menu.popup), Some(&Anchor::Point(there)));
    assert_eq!(
        menu.shape(),
        "root:-",
        "submenus and the highlight are gone"
    );
    assert_ne!(menu.popup.session(), before);
}

#[test]
fn a_secondary_press_does_nothing_over_the_menu_reopens_in_its_area_and_closes_elsewhere() {
    let area = Some(Rect::from_xywh([0.0, 0.0, 300.0, 200.0]));
    let open = |area: Option<Rect>| {
        let mut menu = Fixture::new(LTR);
        if let Some(area) = area {
            let _ = menu.apply(Input::AreaLaidOut(area));
        }
        let _ = menu.apply(Input::OpenAt(Opener::Press, AT));
        menu.laid_out(ROOT, Rect::from_xywh([40.0, 50.0, 100.0, 120.0]));
        let _ = menu.apply(Input::Activate("Share"));
        menu.laid_out(sub("Share"), Rect::from_xywh([144.0, 70.0, 100.0, 60.0]));
        menu
    };
    let secondary =
        |menu: &mut Fixture, x, y| menu.pointer(PointerInput::Secondary(Point { x, y }), 3.0);

    for (what, x, y) in [("the root", 60.0, 60.0), ("the submenu", 200.0, 100.0)] {
        let mut menu = open(area);
        let out = secondary(&mut menu, x, y);
        assert!(
            out.consume && out.popup.is_none() && out.effects.is_empty(),
            "over {what}"
        );
        assert_eq!(menu.shape(), "root:Share> | Share:-");
    }

    let mut menu = open(area);
    let out = secondary(&mut menu, 250.0, 180.0);
    assert!(matches!(
        out.popup,
        Some(Change::Opened {
            by: Opener::Press,
            ..
        })
    ));
    assert_eq!(effects(&out), ["focus menu"]);
    assert_eq!(
        menu.menu.anchor(&menu.popup),
        Some(&Anchor::Point(Point { x: 250.0, y: 180.0 }))
    );
    assert_eq!(menu.shape(), "root:-");

    for area in [area, None] {
        let mut menu = open(area);
        let out = secondary(&mut menu, 350.0, 250.0);
        assert!(out.consume);
        assert_eq!(
            closed(&out),
            Some(CloseReason::OutsidePress(OutsideTarget::Blocked))
        );
    }
}

#[test]
fn a_levels_rect_stands_across_a_reopen_until_the_host_reports_another() {
    let mut menu = Fixture::new(LTR);
    let _ = menu.apply(Input::AreaLaidOut(Rect::from_xywh([
        0.0, 0.0, 300.0, 200.0,
    ])));
    let _ = menu.apply(Input::OpenAt(Opener::Press, AT));
    menu.laid_out(ROOT, Rect::from_xywh([40.0, 50.0, 100.0, 120.0]));

    let off_the_menu = Point { x: 250.0, y: 180.0 };
    let reopened = menu.pointer(PointerInput::Secondary(off_the_menu), 3.0);
    assert!(matches!(reopened.popup, Some(Change::Opened { .. })));

    let over_the_rect = Point { x: 60.0, y: 60.0 };
    let out = menu.pointer(PointerInput::Secondary(over_the_rect), 3.1);
    assert!(
        out.consume && out.popup.is_none() && out.effects.is_empty(),
        "the host reported no new rect, so the menu is still where it was"
    );
    assert_eq!(
        menu.menu.anchor(&menu.popup),
        Some(&Anchor::Point(off_the_menu))
    );
}

#[test]
fn laying_a_level_out_is_repeatable_and_a_closed_levels_rect_serves_its_next_open() {
    let mut menu = Fixture::open_by_keyboard(LTR);
    let rect = Rect::from_xywh([0.0, 0.0, 100.0, 120.0]);
    menu.laid_out(ROOT, rect);
    menu.laid_out(ROOT, rect);
    menu.laid_out(sub("Share"), SHARE_SUBMENU_ON_THE_RIGHT);
    assert_eq!(menu.shape(), "root:New", "a layout opens nothing");

    let _ = menu.over("Share", 60.0, 30.0, 1.0);
    let _ = menu.tick(1.1);
    let _ = menu.over("Export", 62.0, 41.0, 2.0);
    assert_eq!(
        menu.shape(),
        "root:Share> | Share:-",
        "the crossing is to the rect reported before Share opened"
    );
    assert_eq!(menu.wake(), Some(2.1));
}

#[test]
fn the_area_and_the_level_rects_are_each_popups_own() {
    let mut shared = Shared {
        overlays: Overlays::new(),
        rows: rows(),
        menu: Menu::new(),
    };
    let area = Rect::from_xywh([0.0, 0.0, 300.0, 200.0]);
    shared.drive(FILES, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::AreaLaidOut(area));
        let _ = menu.apply(rows, popup, Input::OpenAt(Opener::Press, AT));
        let rect = Rect::from_xywh([40.0, 50.0, 100.0, 120.0]);
        let _ = menu.apply(rows, popup, Input::LaidOut { level: ROOT, rect });
        assert_eq!(menu.area(popup), Some(area));
    });

    let out = shared.drive(EDIT, |rows, menu, popup| {
        assert_eq!(menu.area(popup), None);
        let _ = menu.apply(rows, popup, Input::Open(Opener::Press));
        let over_the_other_menus_rect = Point { x: 60.0, y: 60.0 };
        menu.pointer(
            rows,
            popup,
            PointerInput::Secondary(over_the_other_menus_rect),
            1.0,
        )
    });
    assert_eq!(
        closed(&out),
        Some(CloseReason::OutsidePress(OutsideTarget::Blocked)),
        "neither over this popup's menu nor in an area of its own"
    );
}

#[test]
fn checked_state_reads_per_level_and_a_radio_is_found_at_any_depth() {
    let mut menu = Fixture::new(LTR);
    let rows = menu.rows.clone();
    let more = &rows[1].sub[2].sub;
    assert_eq!(
        menu.menu.checked(&rows, 1),
        None,
        "a submenu row has no check"
    );
    assert_eq!(menu.menu.checked(more, 0), Some(false));
    assert_eq!(menu.menu.radio(&rows, &Sort), None);

    let out = menu.apply(Input::SetRadio { key: "Size" });
    assert!(out.consume && out.checks_changed);
    assert_eq!(menu.menu.radio(&rows, &Sort), Some(&"Size"));
    assert_eq!(menu.menu.checked(more, 2), Some(true));
    assert_eq!(menu.menu.checked(more, 1), Some(false));

    assert!(
        !menu.apply(Input::SetRadio { key: "Leaf" }).consume,
        "an action"
    );
    assert!(!menu.apply(Input::SetRadio { key: "Nowhere" }).consume);
}

#[test]
fn a_level_whose_trigger_row_is_gone_or_no_longer_a_submenu_ends_the_open_path() {
    let deep = || {
        let mut menu = Fixture::open_by_keyboard(LTR);
        let _ = menu.keys(&[
            (ROOT, KeyName::Down),
            (ROOT, KeyName::Right),
            (sub("Share"), KeyName::Down),
            (sub("Share"), KeyName::Right),
        ]);
        assert_eq!(menu.shape(), "root:Share> | Share:More> | More:Wrap");
        menu
    };

    let mut menu = deep();
    menu.rows[1].sub.remove(2);
    assert_eq!(
        menu.shape(),
        "root:Share> | Share:Mail",
        "the row now at its place"
    );
    let out = menu.key(&sub("More"), KeyName::Down);
    assert!(!out.consume, "a key for the closed level passes through");
    let out = menu.key(&sub("Share"), KeyName::Up);
    assert_eq!(effects(&out), ["focus Chat ring", "reveal Chat"]);

    let mut menu = deep();
    menu.rows[1].sub.remove(2);
    let _ = menu.tick(5.0);
    menu.rows = rows();
    assert_eq!(
        menu.shape(),
        "root:Share> | Share:More",
        "a level that closed stays closed when its row comes back"
    );

    let mut menu = deep();
    menu.rows[1].kind = ItemKind::Action;
    assert_eq!(menu.shape(), "root:Share");
    let out = menu.key(&ROOT, KeyName::Down);
    assert_eq!(effects(&out), ["focus Export ring", "reveal Export"]);
}

#[test]
fn custom_timings_replace_the_defaults() {
    let mut menu = Fixture::new(LTR);
    menu.menu = Menu::with_timing(MenuTiming {
        open_delay: 0.5,
        rest: 1.0,
    });
    let _ = menu.apply(Input::Open(DOWN));
    let _ = menu.hover("Share", 1.0);
    assert_eq!(menu.wake(), Some(1.5));
}

const EDIT: PopupId = PopupId("edit");
const FILES: PopupId = PopupId("files");

struct Shared {
    overlays: Overlays,
    rows: Vec<Entry>,
    menu: Menu<&'static str, Sort>,
}

impl Shared {
    fn drive<R>(
        &mut self,
        id: PopupId,
        drive: impl FnOnce(&Vec<Entry>, &mut Menu<&'static str, Sort>, &mut Popup) -> R,
    ) -> R {
        let mut popup = self
            .overlays
            .popup(id, Menu::<&'static str, Sort>::policy());
        let out = drive(&self.rows, &mut self.menu, &mut popup);
        let _ = self.overlays.commit(id, Within::PAGE, popup, 0.0);
        out
    }

    fn shape(&self, id: PopupId) -> String {
        let popup = self
            .overlays
            .popup(id, Menu::<&'static str, Sort>::policy());
        shape(&self.menu, &self.rows, &popup)
    }
}

#[test]
fn two_popups_sharing_one_menu_state_never_read_each_others_open_tree() {
    let mut shared = Shared {
        overlays: Overlays::new(),
        rows: rows(),
        menu: Menu::new(),
    };
    shared.drive(EDIT, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::Open(DOWN));
        let _ = menu.apply(rows, popup, Input::Activate("Share"));
        let over = PointerInput::Over {
            row: "Mail",
            at: AT,
        };
        let _ = menu.pointer(rows, popup, over, 1.0);
    });
    assert_eq!(shared.shape(EDIT), "root:Share> | Share:Mail");

    shared.drive(FILES, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::OpenAt(Opener::Press, AT));
    });
    assert!(
        !shared.overlays.is_open(EDIT),
        "one modal takes over the other"
    );
    assert_eq!(
        shared.shape(FILES),
        "root:-",
        "both are in their first open, and the second starts fresh"
    );

    shared.drive(EDIT, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::Open(Opener::Press));
    });
    assert_eq!(shared.shape(EDIT), "root:-");
    let files = shared
        .overlays
        .popup(FILES, Menu::<&'static str, Sort>::policy());
    assert_eq!(
        shared.menu.anchor(&files),
        None,
        "nor does an anchor outlive its open"
    );
}

#[test]
fn a_menu_another_modal_took_over_reopens_with_no_submenu_and_no_pending_hover() {
    let mut shared = Shared {
        overlays: Overlays::new(),
        rows: rows(),
        menu: Menu::new(),
    };
    shared.drive(EDIT, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::Open(DOWN));
        let _ = menu.apply(rows, popup, Input::Activate("Share"));
        let over = PointerInput::Over {
            row: "More",
            at: AT,
        };
        let _ = menu.pointer(rows, popup, over, 1.0);
    });
    assert_eq!(shared.shape(EDIT), "root:Share> | Share:More");

    let dialog = ui_behaviors::popup::PopupPolicy::preset(ui_behaviors::popup::PopupKind::Dialog);
    let mut popup = shared.overlays.popup(PopupId("settings"), dialog);
    let _ = popup.apply(ui_behaviors::popup::Input::Open(Opener::Programmatic));
    let _ = shared
        .overlays
        .commit(PopupId("settings"), Within::PAGE, popup, 1.05);
    assert!(!shared.overlays.is_open(EDIT));

    let woke = shared.drive(EDIT, |rows, menu, popup| menu.tick(rows, popup, 1.1));
    assert!(!woke.changed, "the stale open delay opens nothing");
    assert!(!shared.overlays.is_open(EDIT));

    shared.drive(EDIT, |rows, menu, popup| {
        let _ = menu.apply(rows, popup, Input::Open(DOWN));
        assert_eq!(menu.next_wake(popup), None);
    });
    assert_eq!(shared.shape(EDIT), "root:New");
}

#[test]
fn a_submenu_opens_on_its_first_enabled_item_past_a_group_header() {
    let header = |key| Entry {
        row: RowKind::GroupHeader,
        ..item(key)
    };
    let mut menu = Fixture::new(LTR);
    menu.rows = vec![row(
        "Share",
        vec![header("People"), disabled(item("Chat")), item("Mail")],
    )];
    let _ = menu.apply(Input::Open(DOWN));
    let out = menu.key(&ROOT, KeyName::Right);
    assert_eq!(effects(&out), ["focus Mail ring", "reveal Mail"]);
    assert_eq!(menu.shape(), "root:Share> | Share:Mail");
}

#[test]
fn a_level_whose_trigger_row_becomes_a_group_header_or_a_separator_ends_the_open_path() {
    for kind in [RowKind::GroupHeader, RowKind::Separator] {
        let mut menu = Fixture::open_by_keyboard(LTR);
        let _ = menu.keys(&[(ROOT, KeyName::Down), (ROOT, KeyName::Right)]);
        assert_eq!(menu.shape(), "root:Share> | Share:Mail");

        menu.rows[1].row = kind;
        assert_eq!(menu.shape(), "root:Export", "{kind:?}: the next choice");
        let out = menu.key(&sub("Share"), KeyName::Escape);
        assert!(
            !out.consume && out.effects.is_empty(),
            "{kind:?}: a key for the closed level passes through and focuses nothing"
        );
    }
}

#[test]
fn a_crossing_that_rests_out_over_a_row_that_became_a_group_header_or_a_separator_keeps_the_submenu()
 {
    for kind in [RowKind::GroupHeader, RowKind::Separator] {
        let mut menu = crossing(Side::Right, Reported::SurfaceThenRow);
        menu.rows[2].row = kind;
        let out = menu.tick(2.3);
        assert!(!out.changed && out.effects.is_empty(), "{kind:?}");
        assert_eq!(menu.shape(), "root:Share> | Share:-", "{kind:?}");
    }
}
