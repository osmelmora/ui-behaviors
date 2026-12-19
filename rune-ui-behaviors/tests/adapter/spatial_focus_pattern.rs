use rune::{Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, Tx, col, el, row};
use rune_ui_behaviors::testing::{
    ExpectedDisabledItems, ExpectedNeighbors, ExpectedSpatialItem, Pattern, PatternError,
    SpatialFocusPattern, check_pattern,
};
use rune_ui_behaviors::{SpatialFocus, lens};
use ui_behaviors::toolbar::DisabledItems;
use ui_behaviors::{Item, LayoutDirection};

/// One way to break the group, each of which the check must catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NegativeControl {
    EveryItemATabStop,
    StopOnTheFirstItemThoughDisabled,
    StopStaysWhenFocusMoves,
    ArrowsFollowTheList,
    ArrowLandsOutOfView,
    ArrowLandsWithNoRing,
    ShiftArrowStays,
    ShiftArrowStaysOnTheLastItem,
    ArrowLandsOnATallCardOutOfView,
    EdgeArrowScrolls,
    EdgeArrowReachesTheApp,
    HomeGoesToTheFirstEnabled,
    EndGoesBackOne,
    AltArrowMoves,
    ControlArrowTaken,
    CommandHomeTaken,
    LetterTaken,
    PageDownTaken,
    EnterTaken,
    SpaceTaken,
    DisabledItemPresses,
    NothingPresses,
    AnotherItemPresses,
    GroupIsAToolbar,
    GroupUnnamed,
    ItemIsALink,
    ItemNamedTwice,
    DisabledNotRead,
    DisabledTakesNoFocus,
    PointerMovesNoFocus,
    PointerOpensNothing,
}

use NegativeControl::*;

struct Card {
    name: &'static str,
    at: (f32, f32),
    enabled: bool,
}

impl Item for Card {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

const HEIGHT: f32 = 40.0;

/// The places vercel's end-to-end test gives its notes, on a 500 by 400 board, and a disabled
/// one that comes first in the app's order. The board shows 200 points of its height at a time.
const CARDS: [(&str, f32, f32, bool); 6] = [
    ("Standup", 180.0, 340.0, false),
    ("Call Hollis", 40.0, 48.0, true),
    ("Ship docs", 310.0, 24.0, true),
    ("Lunch", 180.0, 176.0, true),
    ("Review", 20.0, 280.0, true),
    ("Gym", 350.0, 256.0, true),
];

#[derive(Clone, Copy)]
struct Config {
    disabled: DisabledItems,
    dir: LayoutDirection,
    full_keyboard_access: bool,
    above: f32,
    gym_height: f32,
}

const DEFAULT: Config = Config {
    disabled: DisabledItems::Focusable,
    dir: LayoutDirection::LeftToRight,
    full_keyboard_access: true,
    above: 0.0,
    gym_height: HEIGHT,
};

struct App {
    cards: Vec<Card>,
    focus: ui_behaviors::SpatialFocus<&'static str>,
    dir: LayoutDirection,
    above: f32,
    gym_height: f32,
    broken: Option<NegativeControl>,
    presses: usize,
    pressed: &'static str,
    app_keys: usize,
}

fn group() -> SpatialFocus<App, Vec<Card>> {
    SpatialFocus::new("board", lens!(App => cards, focus))
}

fn press(s: &mut App, name: &'static str) {
    s.presses += 1;
    s.pressed = match s.broken {
        Some(AnotherItemPresses) => "Lunch",
        _ => name,
    };
}

fn go(tx: &mut Tx, name: &str) -> bool {
    let key = format!("board/row/{name}");
    tx.focus(key.clone(), true);
    tx.scroll_into_view(key);
    true
}

/// The app's own key handler on a card, which hears each key before the group does.
fn broken_key(s: &mut App, on: &'static str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Mods {
        shift,
        ctrl,
        alt,
        cmd,
        ..
    } = ev.mods;
    let plain = !(shift || ctrl || alt || cmd);
    let Some(broken) = s.broken else {
        return false;
    };
    let edge = on == "Ship docs" && ev.key == Key::Up;
    match (broken, &ev.key) {
        (ArrowsFollowTheList, Key::Right | Key::Down) => {
            let at = CARDS.iter().position(|c| c.0 == on).unwrap_or(0);
            go(tx, CARDS[(at + 1) % CARDS.len()].0)
        }
        (ArrowLandsOutOfView, Key::Down) if on == "Call Hollis" => {
            tx.focus("board/row/Review", true);
            true
        }
        (ArrowLandsWithNoRing, Key::Down) if on == "Call Hollis" => {
            go(tx, "Review");
            tx.focus("board/row/Review", false);
            true
        }
        (ShiftArrowStays, _) if shift && ev.key != Key::Tab => true,
        (ShiftArrowStaysOnTheLastItem, Key::Left) if shift && on == "Gym" => true,
        (ArrowLandsOnATallCardOutOfView, Key::Down) if on == "Ship docs" => {
            tx.focus("board/row/Gym", true);
            true
        }
        (EdgeArrowScrolls, _) if edge => {
            tx.scroll_to_instant("viewport", 0.0, 60.0);
            true
        }
        (EdgeArrowReachesTheApp, _) if edge && plain => {
            s.app_keys += 1;
            false
        }
        (HomeGoesToTheFirstEnabled, Key::Home) if plain => go(tx, "Call Hollis"),
        (EndGoesBackOne, Key::End) if plain => go(tx, "Review"),
        (AltArrowMoves, Key::Up | Key::Down | Key::Left | Key::Right) if alt => {
            go(tx, "Gym");
            false
        }
        (ControlArrowTaken, Key::Up | Key::Down | Key::Left | Key::Right) if ctrl => true,
        (CommandHomeTaken, Key::Home) if cmd => true,
        (LetterTaken, Key::Text(text)) => text != " ",
        (PageDownTaken, Key::PageDown) => true,
        (EnterTaken, Key::Enter) => true,
        (SpaceTaken, Key::Text(text)) => text == " ",
        (DisabledItemPresses, Key::Enter) if on == "Standup" => {
            press(s, on);
            true
        }
        _ => false,
    }
}

fn card(s: &App, card: &Card) -> El {
    let name = card.name;
    let height = if name == "Gym" { s.gym_height } else { HEIGHT };
    let look = el()
        // A taller card keeps its center, so every card keeps its neighbors.
        .absolute(card.at.0, card.at.1 - (height - HEIGHT) / 2.0)
        .size(90.0, height)
        .role("button")
        .label(name)
        .press_on_return()
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| broken_key(s, name, ev, tx));
    let look = match card.enabled && s.broken != Some(NothingPresses) {
        true => look.on_press(move |s: &mut App, tx: &mut Tx| {
            if s.broken != Some(PointerOpensNothing) || tx.by_keys() {
                press(s, name);
            }
        }),
        false => look,
    };
    let item = group().item(s, &card.name, look);
    match s.broken {
        Some(EveryItemATabStop) => item.tab_index(0),
        Some(StopOnTheFirstItemThoughDisabled) => {
            item.tab_index(if name == "Standup" { 0 } else { -1 })
        }
        Some(StopStaysWhenFocusMoves) => item.on_focus_change(|_: &mut App, _, _: &mut Tx| {}),
        Some(ItemIsALink) if name == "Gym" => item.role("link"),
        Some(DisabledNotRead) => item.aria_disabled(false),
        Some(DisabledTakesNoFocus) if !card.enabled => item.disabled(true),
        Some(PointerMovesNoFocus) => item.preserve_focus_on_press(true),
        _ => item,
    }
}

/// A Tab stop in both keyboard access modes: Rune skips a control with no key handler when
/// Full Keyboard Access is off.
fn stop(key: &'static str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, words: String) -> El {
    el().key(key).role("status").label(words).size(80.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut surface = el()
        .size(500.0, 400.0)
        .children(s.cards.iter().map(|c| card(s, c)));
    if s.broken == Some(ItemNamedTwice) {
        surface = surface.child(el().role("button").label("Lunch").size(10.0, 10.0));
    }
    let viewport = col()
        .key("viewport")
        .size(500.0, 200.0)
        .scroll(ScrollSpec::default())
        .child(surface);
    let board = group().group(cx, "Notes", row().child(viewport));
    let board = match s.broken {
        Some(GroupIsAToolbar) => board.role("toolbar"),
        Some(GroupUnnamed) => board.label(""),
        _ => board,
    };
    col()
        .dir(match s.dir {
            LayoutDirection::LeftToRight => Direction::Ltr,
            LayoutDirection::RightToLeft => Direction::Rtl,
        })
        .child(stop("before"))
        .child(el().h(s.above))
        .child(board)
        .child(stop("after"))
        .child(
            row()
                .child(count("presses", s.presses.to_string()))
                .child(count("pressed", s.pressed.to_owned()))
                .child(count("app-keys", s.app_keys.to_string())),
        )
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn runtime(config: Config, broken: Option<NegativeControl>) -> Runtime<App> {
    let app = App {
        cards: CARDS
            .iter()
            .map(|&(name, x, y, enabled)| Card {
                name,
                at: (x, y),
                enabled,
            })
            .collect(),
        focus: ui_behaviors::SpatialFocus::new().with_disabled_items(config.disabled),
        dir: config.dir,
        above: config.above,
        gym_height: config.gym_height,
        broken,
        presses: 0,
        pressed: "",
        app_keys: 0,
    };
    let mut rt = Runtime::new(app, view, (640.0, 400.0), Env::default());
    rt.set_full_keyboard_access(config.full_keyboard_access);
    rt.frame(0.0);
    rt
}

/// Up, Down, Left and Right from each card, worked out by hand from the centers of [`CARDS`].
fn neighbors(name: &str, config: Config) -> ExpectedNeighbors {
    const NONE: &str = "";
    let skipped = config.disabled == DisabledItems::Skipped;
    let [up, down, left, right] = match (name, skipped) {
        ("Standup", _) => ["Lunch", NONE, "Review", "Gym"],
        ("Call Hollis", _) => ["Ship docs", "Review", "Review", "Ship docs"],
        ("Ship docs", _) => [NONE, "Gym", "Call Hollis", "Gym"],
        ("Lunch", false) => ["Ship docs", "Standup", "Review", "Gym"],
        ("Lunch", true) => ["Ship docs", "Gym", "Review", "Gym"],
        ("Review", false) => ["Call Hollis", "Standup", NONE, "Standup"],
        ("Review", true) => ["Call Hollis", NONE, NONE, "Lunch"],
        ("Gym", false) => ["Ship docs", "Standup", "Lunch", NONE],
        ("Gym", true) => ["Ship docs", "Review", "Lunch", NONE],
        (other, _) => panic!("no card {other}"),
    }
    .map(|to| (to != NONE).then(|| to.to_owned()));
    // Right to left, Rune mirrors the board, so each card has the other one's neighbor.
    let (left, right) = match config.dir {
        LayoutDirection::LeftToRight => (left, right),
        LayoutDirection::RightToLeft => (right, left),
    };
    ExpectedNeighbors {
        up,
        down,
        left,
        right,
    }
}

fn pattern(config: Config) -> SpatialFocusPattern {
    SpatialFocusPattern {
        group_key: "board".into(),
        name: "Notes".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: CARDS
            .iter()
            .map(|&(name, _, _, enabled)| ExpectedSpatialItem {
                name: name.into(),
                role: "button".into(),
                enabled,
                neighbors: neighbors(name, config),
            })
            .collect(),
        disabled_items: match config.disabled {
            DisabledItems::Focusable => ExpectedDisabledItems::Focusable,
            DisabledItems::Skipped => ExpectedDisabledItems::Skipped,
        },
        presses_key: "presses".into(),
        pressed_key: "pressed".into(),
        app_keys_key: "app-keys".into(),
    }
}

fn passes(config: Config) {
    let mut rt = runtime(config, None);
    match check_pattern(&mut rt, Pattern::SpatialFocus(Box::new(pattern(config)))) {
        Ok(report) => assert!(report.assertions > 1000, "{}", report.assertions),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_board_with_full_keyboard_access_on_and_off() {
    passes(DEFAULT);
    passes(Config {
        full_keyboard_access: false,
        ..DEFAULT
    });
}

#[test]
fn a_board_that_skips_its_disabled_item() {
    passes(Config {
        disabled: DisabledItems::Skipped,
        ..DEFAULT
    });
}

#[test]
fn a_mirrored_board_right_to_left() {
    passes(Config {
        dir: LayoutDirection::RightToLeft,
        ..DEFAULT
    });
}

#[test]
fn a_board_between_two_pixels() {
    for above in [0.3, 0.5, 0.7] {
        passes(Config { above, ..DEFAULT });
    }
}

/// A card 20 points taller than the board's view of 200.
const TALL: Config = Config {
    gym_height: 220.0,
    ..DEFAULT
};

#[test]
fn a_board_with_a_card_taller_than_its_view() {
    passes(TALL);
    let broken = Some(ArrowLandsOnATallCardOutOfView);
    assert_eq!(
        failed_step(&mut runtime(TALL, broken), pattern(TALL)),
        "Down from Ship docs: as much of the item as fits is in view"
    );
}

fn failed_step(rt: &mut Runtime<App>, p: SpatialFocusPattern) -> String {
    match check_pattern(rt, Pattern::SpatialFocus(Box::new(p))) {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("the broken group passed: {other:?}"),
    }
}

#[test]
fn each_broken_group_fails_the_check_where_it_breaks() {
    let item = "(role, name, disabled, focusable)";
    let app_hears = "keys that reached the app";
    let ring = "focus and its ring";
    let entry = "Tab from before onto the first enabled item, then Tab to board/row/Call Hollis";
    let hollis_down = "Down from Call Hollis";
    let controls = [
        (EveryItemATabStop, format!("{entry}: {ring}")),
        (StopOnTheFirstItemThoughDisabled, format!("{entry}: {ring}")),
        (
            StopStaysWhenFocusMoves,
            format!("Up from Standup, then Shift+Tab to board/row/Lunch: {ring}"),
        ),
        (ArrowsFollowTheList, format!("Down from Standup: {ring}")),
        (
            ArrowLandsOutOfView,
            format!("{hollis_down}: as much of the item as fits is in view"),
        ),
        (ArrowLandsWithNoRing, format!("{hollis_down}: {ring}")),
        (ShiftArrowStays, format!("Shift+Up from Standup: {ring}")),
        (
            ShiftArrowStaysOnTheLastItem,
            format!("Shift+Left from Gym: {ring}"),
        ),
        (
            EdgeArrowScrolls,
            "Up from Ship docs: nothing moved or scrolled".into(),
        ),
        (
            EdgeArrowReachesTheApp,
            format!("Up from Ship docs: {app_hears}"),
        ),
        (HomeGoesToTheFirstEnabled, format!("Home: {ring}")),
        (EndGoesBackOne, format!("End: {ring}")),
        (AltArrowMoves, format!("Alt+Up goes to the app: {ring}")),
        (
            ControlArrowTaken,
            format!("Ctrl+Up goes to the app: {app_hears}"),
        ),
        (
            CommandHomeTaken,
            format!("Cmd+Home goes to the app: {app_hears}"),
        ),
        (
            LetterTaken,
            format!("Text(\"q\") goes to the app: {app_hears}"),
        ),
        (
            PageDownTaken,
            format!("PageDown goes to the app: {app_hears}"),
        ),
        (EnterTaken, format!("Enter on Standup: {app_hears}")),
        (SpaceTaken, format!("Space on Standup: {app_hears}")),
        (
            DisabledItemPresses,
            "Enter on Standup: presses and the item pressed last".into(),
        ),
        (
            NothingPresses,
            "Enter on Call Hollis: presses and the item pressed last".into(),
        ),
        (
            AnotherItemPresses,
            "Enter on Call Hollis: presses and the item pressed last".into(),
        ),
        (GroupIsAToolbar, "start: the group's role and name".into()),
        (GroupUnnamed, "start: the group's role and name".into()),
        (
            ItemIsALink,
            "start: one button named Gym in the group".into(),
        ),
        (
            ItemNamedTwice,
            "start: one button named Lunch in the group".into(),
        ),
        (DisabledNotRead, format!("start: Standup {item}")),
        (DisabledTakesNoFocus, format!("start: Standup {item}")),
        (
            PointerMovesNoFocus,
            format!("the pointer goes down on Call Hollis: {ring}"),
        ),
        (
            PointerOpensNothing,
            "the pointer comes up on Call Hollis: presses and the item pressed last".into(),
        ),
    ];
    let failed = controls.map(|(broken, at)| {
        let step = failed_step(&mut runtime(DEFAULT, Some(broken)), pattern(DEFAULT));
        (broken, step, at)
    });
    let elsewhere: Vec<_> = failed.iter().filter(|(_, step, at)| step != at).collect();
    assert!(elsewhere.is_empty(), "{elsewhere:#?}");
}

#[test]
fn a_description_that_proves_too_little_fails_the_check() {
    let described = |change: fn(&mut SpatialFocusPattern)| {
        let mut p = pattern(DEFAULT);
        change(&mut p);
        failed_step(&mut runtime(DEFAULT, None), p)
    };
    assert_eq!(
        described(|p| p.items[1].name = "Gym".into()),
        "fixture: unique item names"
    );
    assert_eq!(
        described(|p| p.name.clear()),
        "fixture: the group has a name"
    );
    assert_eq!(
        described(|p| p.items.truncate(1)),
        "fixture: two items take focus"
    );
    assert_eq!(
        described(|p| p.items[1].neighbors.up = Some("Nobody".into())),
        "fixture: each neighbor takes focus"
    );
    assert_eq!(
        described(|p| {
            for item in &mut p.items {
                item.neighbors = ExpectedNeighbors::default();
            }
        }),
        "fixture: one arrow goes somewhere and one goes nowhere"
    );
}
