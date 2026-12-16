//! vercel's `experiment-blocks.test.ts` on spatial focus, by its test names, and what its docs
//! say of `spatialMove` and `createRovingFocus`, through the public API.

use std::cell::Cell;

use ui_behaviors::SpatialFocus;
use ui_behaviors::spatial::{Arrow, SpatialStep, nearest_in_direction};
use ui_behaviors::toolbar::DisabledItems;
use ui_behaviors::{Effect, Item, KeyName, KeyPress, Mods, Rect, RowKind};

fn rect(left: f64, top: f64) -> Rect {
    Rect::new(left, top, 10.0, 10.0)
}

const CARDS: [(&str, f64, f64); 4] = [
    ("right", 100.0, 0.0),
    ("far-right-aligned", 300.0, 0.0),
    ("down-right", 60.0, 80.0),
    ("left", -100.0, 0.0),
];

fn nearest(cards: &[(&'static str, f64, f64)], arrow: Arrow) -> Option<&'static str> {
    let cards = cards.iter().map(|&(key, x, y)| (key, rect(x, y)));
    nearest_in_direction(rect(0.0, 0.0), cards, arrow)
}

#[test]
fn goes_to_the_nearest_box_straight_ahead() {
    assert_eq!(nearest(&CARDS, Arrow::Right), Some("right"));
    assert_eq!(nearest(&CARDS, Arrow::Left), Some("left"));
}

#[test]
fn prefers_the_cone_ahead_over_a_closer_box_off_to_the_side() {
    assert_eq!(nearest(&CARDS, Arrow::Down), Some("down-right"));
    let cards = [("a", 40.0, 60.0), ("b", 5.0, 120.0)];
    assert_eq!(nearest(&cards, Arrow::Down), Some("b"));
}

#[test]
fn returns_none_when_nothing_lies_that_way() {
    assert_eq!(nearest(&CARDS, Arrow::Up), None);
    assert_eq!(nearest(&[], Arrow::Down), None);
}

#[test]
fn a_box_at_45_degrees_is_in_the_cone_and_one_past_it_comes_after_any_in_the_cone() {
    let cards = [("past", 31.0, 30.0), ("at 45", 900.0, 900.0)];
    assert_eq!(nearest(&cards, Arrow::Down), Some("at 45"));
    assert_eq!(
        nearest(&cards[..1], Arrow::Down),
        Some("past"),
        "a box outside the cone is taken when the cone is empty"
    );
    assert_eq!(nearest(&cards, Arrow::Right), Some("past"));
}

#[test]
fn distance_to_the_side_counts_double_in_every_direction() {
    for (arrow, turn) in [
        (Arrow::Down, (|a, s| (s, a)) as fn(f64, f64) -> (f64, f64)),
        (Arrow::Up, |a, s| (s, -a)),
        (Arrow::Right, |a, s| (a, s)),
        (Arrow::Left, |a, s| (-a, s)),
    ] {
        // 100 ahead and 30 aside costs 160.
        for (ahead, expected) in [(159.0, "straight"), (161.0, "aside")] {
            for side in [30.0, -30.0] {
                let (ax, ay) = turn(100.0, side);
                let (sx, sy) = turn(ahead, 0.0);
                let cards = [("aside", ax, ay), ("straight", sx, sy)];
                assert_eq!(nearest(&cards, arrow), Some(expected), "{arrow:?} {side}");
            }
        }
    }
}

#[test]
fn the_first_of_two_equally_near_wins() {
    let cards = [("a", -20.0, 50.0), ("b", 20.0, 50.0)];
    assert_eq!(nearest(&cards, Arrow::Down), Some("a"));
    let cards = [cards[1], cards[0]];
    assert_eq!(nearest(&cards, Arrow::Down), Some("b"));
}

#[test]
fn only_the_centers_count() {
    let from = Rect::new(0.0, 0.0, 100.0, 20.0);
    // Its left edge is left of `from`'s, and its center right of it.
    let wide = [("wide", Rect::new(-50.0, 0.0, 300.0, 20.0))];
    assert_eq!(nearest_in_direction(from, wide, Arrow::Right), Some("wide"));
    assert_eq!(nearest_in_direction(from, wide, Arrow::Left), None);
    let same_center = [("around", Rect::new(-50.0, -10.0, 200.0, 40.0))];
    for arrow in [Arrow::Up, Arrow::Down, Arrow::Left, Arrow::Right] {
        assert_eq!(nearest_in_direction(from, same_center, arrow), None);
    }
}

#[test]
fn a_box_that_is_not_finite_is_no_target() {
    let far = [
        ("nan", Rect::new(f64::NAN, 10.0, 10.0, 10.0)),
        ("infinite", Rect::new(0.0, f64::INFINITY, 10.0, 10.0)),
    ];
    assert_eq!(nearest_in_direction(rect(0.0, 0.0), far, Arrow::Down), None);
    let cards = far.into_iter().chain([("card", rect(0.0, 900.0))]);
    assert_eq!(
        nearest_in_direction(rect(0.0, 0.0), cards, Arrow::Down),
        Some("card")
    );
    let card = [("card", rect(0.0, 900.0))];
    assert_eq!(nearest_in_direction(far[0].1, card, Arrow::Down), None);
}

#[derive(Clone, Copy)]
struct Card {
    key: &'static str,
    at: Option<Rect>,
    disabled: bool,
    kind: RowKind,
}

impl Item for Card {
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
        self.kind
    }
}

fn card(key: &'static str, x: f64, y: f64) -> Card {
    Card {
        key,
        at: Some(rect(x, y)),
        disabled: false,
        kind: RowKind::Choice,
    }
}

fn disabled(card: Card) -> Card {
    Card {
        disabled: true,
        ..card
    }
}

fn unmounted(card: Card) -> Card {
    Card { at: None, ..card }
}

/// vercel's board: b beside a, and c below it.
fn board() -> Vec<Card> {
    vec![
        card("a", 0.0, 0.0),
        card("b", 200.0, 0.0),
        card("c", 20.0, 150.0),
    ]
}

fn go(
    focus: &mut SpatialFocus<&'static str>,
    cards: &[Card],
    on: &'static str,
    step: SpatialStep,
) -> Option<&'static str> {
    let place = |key: &&str| cards.iter().find(|c| c.key == *key)?.at;
    match focus.step(cards, &on, step, place)? {
        Effect::Focus {
            target,
            visible: true,
        } => Some(target),
        other => panic!("{other:?}"),
    }
}

fn toward(arrow: Arrow) -> SpatialStep {
    SpatialStep::Toward(arrow)
}

fn stop(focus: &SpatialFocus<&'static str>, cards: &[Card]) -> Option<&'static str> {
    focus.stop(cards).map(|i| cards[i].key)
}

#[test]
fn arrows_go_to_the_nearest_card_on_screen() {
    let cards = board();
    let mut focus = SpatialFocus::new();
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("c"));
    assert_eq!(stop(&focus, &cards), Some("c"), "the Tab stop moves along");
    assert_eq!(go(&mut focus, &cards, "c", toward(Arrow::Right)), Some("b"));
    assert_eq!(stop(&focus, &cards), Some("b"));
}

#[test]
fn a_step_with_nothing_that_way_changes_nothing() {
    let cards = board();
    let mut focus = SpatialFocus::new();
    focus.focused(&cards, &"b");
    assert_eq!(go(&mut focus, &cards, "b", toward(Arrow::Right)), None);
    assert_eq!(go(&mut focus, &cards, "b", toward(Arrow::Up)), None);
    assert_eq!(stop(&focus, &cards), Some("b"));
    assert_eq!(go(&mut focus, &[], "b", SpatialStep::First), None);
}

#[test]
fn the_places_are_the_ones_at_the_step() {
    let mut cards = board();
    let mut focus = SpatialFocus::new();
    cards[1].at = Some(rect(0.0, 80.0));
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("b"));
    let asked = Cell::new(0);
    let _ = focus.step(&cards, &"a", toward(Arrow::Down), |_| {
        asked.set(asked.get() + 1);
        Some(rect(0.0, 0.0))
    });
    assert_eq!(asked.get(), 4, "the focused item's place, then each item's");
}

#[test]
fn home_and_end_go_to_the_first_and_last_item_in_the_app_s_order() {
    // The last in the list is drawn first.
    let cards = [
        card("a", 100.0, 100.0),
        card("b", 50.0, 50.0),
        card("c", 0.0, 0.0),
    ];
    let mut focus = SpatialFocus::new();
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::First), Some("a"));
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::Last), Some("c"));
    assert_eq!(stop(&focus, &cards), Some("c"));
    assert_eq!(go(&mut focus, &cards, "c", SpatialStep::Last), None);
}

#[test]
fn a_disabled_item_takes_focus_unless_the_group_skips_it() {
    let mut cards = board();
    cards[2] = disabled(cards[2]);
    cards.push(card("d", 0.0, 400.0));
    let mut focus = SpatialFocus::new();
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("c"));
    assert_eq!(stop(&focus, &cards), Some("c"));
    let mut skipping = SpatialFocus::new().with_disabled_items(DisabledItems::Skipped);
    assert_eq!(
        go(&mut skipping, &cards, "a", toward(Arrow::Down)),
        Some("d")
    );
    cards.truncate(3);
    assert_eq!(go(&mut skipping, &cards, "a", SpatialStep::Last), Some("b"));
}

#[test]
fn an_item_with_no_place_is_no_target_for_any_key() {
    let cards = [
        unmounted(card("first", 0.0, 10.0)),
        card("a", 0.0, 0.0),
        card("b", 0.0, 100.0),
        unmounted(card("last", 0.0, 0.0)),
    ];
    let mut focus = SpatialFocus::new();
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("b"));
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::First), Some("a"));
    assert_eq!(go(&mut focus, &cards, "a", SpatialStep::Last), Some("b"));
    assert_eq!(
        go(&mut focus, &cards, "first", toward(Arrow::Down)),
        None,
        "nor does an arrow leave it"
    );
}

#[test]
fn a_rect_that_is_not_finite_is_no_place_for_any_key() {
    let at = |key, at| Card {
        at: Some(at),
        ..card(key, 0.0, 0.0)
    };
    let mut cards = board();
    cards.insert(0, at("no number", Rect::new(f64::NAN, 0.0, 10.0, 10.0)));
    cards.push(at("endless", Rect::new(0.0, 0.0, 10.0, f64::INFINITY)));
    let mut focus = SpatialFocus::new();
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::First), Some("a"));
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::Last), Some("c"));
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("c"));
    for step in [SpatialStep::First, SpatialStep::Last, toward(Arrow::Down)] {
        assert_eq!(go(&mut focus, &cards, "endless", step), None, "{step:?}");
    }
    assert_eq!(stop(&focus, &cards), Some("c"));
}

#[test]
fn no_key_goes_anywhere_from_an_item_with_no_place() {
    let mut cards = board();
    cards[1].at = None;
    let mut focus = SpatialFocus::new();
    for (_, step) in STEPS {
        assert_eq!(go(&mut focus, &cards, "b", step), None, "{step:?}");
    }
}

#[test]
fn a_header_or_a_separator_takes_no_focus() {
    let cards = [
        Card {
            kind: RowKind::GroupHeader,
            ..card("header", 0.0, 10.0)
        },
        card("a", 0.0, 0.0),
        card("b", 0.0, 100.0),
        Card {
            kind: RowKind::Separator,
            ..card("line", 0.0, 50.0)
        },
    ];
    let mut focus = SpatialFocus::new();
    assert_eq!(stop(&focus, &cards), Some("a"));
    assert_eq!(go(&mut focus, &cards, "a", toward(Arrow::Down)), Some("b"));
    assert_eq!(go(&mut focus, &cards, "b", SpatialStep::First), Some("a"));
    assert_eq!(go(&mut focus, &cards, "a", SpatialStep::Last), Some("b"));
}

#[test]
fn tab_enters_on_the_item_focused_last_else_the_first_enabled_one() {
    let mut cards = board();
    let mut focus = SpatialFocus::new();
    assert_eq!(stop(&focus, &cards), Some("a"));
    cards[0] = disabled(cards[0]);
    assert_eq!(stop(&focus, &cards), Some("b"), "the first enabled one");
    focus.focused(&cards, &"c");
    focus.focused(&cards, &"gone");
    assert_eq!(stop(&focus, &cards), Some("c"), "the one focused last");
    cards[2] = disabled(cards[2]);
    assert_eq!(stop(&focus, &cards), Some("c"), "which still takes focus");
    let skipping = focus.clone().with_disabled_items(DisabledItems::Skipped);
    assert_eq!(stop(&skipping, &cards), Some("b"));
    cards.pop();
    assert_eq!(stop(&focus, &cards), Some("b"), "the app removed it");
    cards[1] = disabled(cards[1]);
    assert_eq!(stop(&focus, &cards), Some("a"), "every item is disabled");
    assert_eq!(stop(&skipping, &cards), None);
}

fn read(key: KeyName<'_>, mods: Mods) -> Option<SpatialStep> {
    SpatialStep::from_key(&KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    })
}

const STEPS: [(KeyName<'static>, SpatialStep); 6] = [
    (KeyName::Up, SpatialStep::Toward(Arrow::Up)),
    (KeyName::Down, SpatialStep::Toward(Arrow::Down)),
    (KeyName::Left, SpatialStep::Toward(Arrow::Left)),
    (KeyName::Right, SpatialStep::Toward(Arrow::Right)),
    (KeyName::Home, SpatialStep::First),
    (KeyName::End, SpatialStep::Last),
];

#[test]
fn the_arrows_home_and_end_are_the_group_s_with_shift_or_without() {
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for (key, step) in STEPS {
        assert_eq!(read(key, Mods::NONE), Some(step), "{key:?}");
        assert_eq!(read(key, shift), Some(step), "Shift+{key:?}");
    }
}

#[test]
fn a_key_with_alt_control_or_command_and_every_other_key_are_the_app_s() {
    for (key, _) in STEPS {
        for mods in [
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
            Mods {
                alt: true,
                shift: true,
                ..Mods::NONE
            },
        ] {
            assert_eq!(read(key, mods), None, "{mods:?} {key:?}");
        }
    }
    for key in [
        KeyName::Enter,
        KeyName::Space,
        KeyName::Tab,
        KeyName::Escape,
        KeyName::PageUp,
        KeyName::PageDown,
        KeyName::Delete,
        KeyName::Text("a"),
    ] {
        assert_eq!(read(key, Mods::NONE), None, "{key:?}");
    }
}
