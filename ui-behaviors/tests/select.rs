mod common;

use common::*;
use ui_behaviors::popup::{self, Change, CloseReason, InitialFocus, Opener, OpeningKey};
use ui_behaviors::select::{Input, Outcome, ValueChange};
use ui_behaviors::{
    Collection, Direction, Effect, KeyName, KeyPress, ListTarget, Mods, RowKind, Select,
};

#[derive(Clone, Debug)]
struct SelectWithPopup {
    select: Select<&'static str>,
    popup: popup::Popup,
}

impl std::ops::Deref for SelectWithPopup {
    type Target = Select<&'static str>;
    fn deref(&self) -> &Self::Target {
        &self.select
    }
}

impl SelectWithPopup {
    fn new(value: Option<&'static str>) -> Self {
        SelectWithPopup {
            select: Select::new(value),
            popup: popup::Popup::new(Select::<&'static str>::policy()),
        }
    }
    fn popup(&self) -> &popup::Popup {
        &self.popup
    }
    fn active<C: Collection<Key = &'static str> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.select.active(rows, &self.popup)
    }
    fn apply<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        input: Input<&'static str>,
    ) -> Outcome<&'static str> {
        self.select.apply(rows, &mut self.popup, input)
    }
    fn on_trigger_key<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        press: &KeyPress<'_>,
    ) -> Outcome<&'static str> {
        self.select.on_trigger_key(rows, &mut self.popup, press)
    }
    fn on_popup_key<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        press: &KeyPress<'_>,
        page: std::num::NonZeroUsize,
    ) -> Outcome<&'static str> {
        self.select.on_popup_key(rows, &mut self.popup, press, page)
    }
    fn observe_focus<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        key: &&'static str,
    ) {
        self.select.observe_focus(rows, &self.popup, key)
    }
}

const ALT: Mods = Mods { alt: true, ..PLAIN };

#[derive(Clone, Copy)]
enum Step {
    Trigger(KeyName<'static>, Mods, f64),
    Popup(KeyName<'static>, Mods, f64),
    PressOpen,
    Choose(&'static str),
    FocusWithoutKey(&'static str),
}

use Step::{Choose, FocusWithoutKey, Popup, PressOpen, Trigger};

struct Case {
    name: &'static str,
    rows: &'static str,
    initial: Option<&'static str>,
    steps: &'static [Step],
    open: bool,
    value: Option<&'static str>,
    active: Option<&'static str>,
}

const fn typed(text: &'static str, now: f64) -> Step {
    Trigger(KeyName::Text(text), PLAIN, now)
}

const fn closed(
    name: &'static str,
    rows: &'static str,
    initial: Option<&'static str>,
    steps: &'static [Step],
    value: Option<&'static str>,
) -> Case {
    Case {
        name,
        rows,
        initial,
        steps,
        open: false,
        value,
        active: None,
    }
}

const fn open(
    name: &'static str,
    rows: &'static str,
    initial: Option<&'static str>,
    steps: &'static [Step],
    active: Option<&'static str>,
) -> Case {
    Case {
        name,
        rows,
        initial,
        steps,
        open: true,
        value: initial,
        active,
    }
}

const DOWN: Step = Trigger(KeyName::Down, PLAIN, 0.0);
const NEXT: Step = Popup(KeyName::Down, PLAIN, 0.0);

const CASES: &[Case] = &[
    closed(
        "typing on the closed trigger selects the next match",
        FRUIT,
        Some("Apple"),
        &[typed("b", 0.0)],
        Some("Banana"),
    ),
    closed(
        "a repeated letter cycles",
        FRUIT,
        Some("Apple"),
        &[typed("b", 0.0), typed("b", 0.1)],
        Some("Blueberry"),
    ),
    closed(
        "a repeated letter wraps",
        FRUIT,
        Some("Apple"),
        &[typed("b", 0.0), typed("b", 0.1), typed("b", 0.2)],
        Some("Banana"),
    ),
    closed(
        "a query is live at exactly one second",
        FRUIT,
        Some("Apple"),
        &[typed("b", 0.0), typed("l", 1.0)],
        Some("Blueberry"),
    ),
    closed(
        "a query starts over just after one second",
        FRUIT,
        Some("Apple"),
        &[typed("b", 0.0), typed("c", 1.0625)],
        Some("Cherry"),
    ),
    closed(
        "with no value, the first match from the top",
        "Apple, Avocado",
        None,
        &[typed("a", 0.0)],
        Some("Apple"),
    ),
    closed(
        "typing never selects a disabled option",
        FRUIT,
        None,
        &[typed("a", 0.0), typed("p", 0.1), typed("r", 0.2)],
        Some("Apple"),
    ),
    closed(
        "typing moves on from a disabled value",
        FRUIT,
        Some("Apricot"),
        &[typed("b", 0.0)],
        Some("Banana"),
    ),
    closed(
        "text that matches nothing keeps the value",
        FRUIT,
        Some("Apple"),
        &[typed("z", 0.0)],
        Some("Apple"),
    ),
    open(
        "Down opens on the value",
        FRUIT,
        Some("Banana"),
        &[DOWN],
        Some("Banana"),
    ),
    open(
        "Up opens on the value",
        FRUIT,
        Some("Banana"),
        &[Trigger(KeyName::Up, PLAIN, 0.0)],
        Some("Banana"),
    ),
    open(
        "Enter opens on the value",
        FRUIT,
        Some("Cherry"),
        &[Trigger(KeyName::Enter, PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "Space opens on the value",
        FRUIT,
        Some("Cherry"),
        &[Trigger(KeyName::Space, PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "Alt+Down opens on the value",
        FRUIT,
        Some("Cherry"),
        &[Trigger(KeyName::Down, ALT, 0.0)],
        Some("Cherry"),
    ),
    open(
        "a press opens on the value",
        FRUIT,
        Some("Blueberry"),
        &[PressOpen],
        Some("Blueberry"),
    ),
    open(
        "Home opens on the first option",
        FRUIT,
        Some("Cherry"),
        &[Trigger(KeyName::Home, PLAIN, 0.0)],
        Some("Apple"),
    ),
    open(
        "End opens on the last option",
        FRUIT,
        Some("Apple"),
        &[Trigger(KeyName::End, PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "Home opens past a disabled first option",
        "!Apple, Banana, Cherry",
        Some("Cherry"),
        &[Trigger(KeyName::Home, PLAIN, 0.0)],
        Some("Banana"),
    ),
    open(
        "End opens before a disabled last option",
        "Apple, Banana, !Cherry",
        Some("Apple"),
        &[Trigger(KeyName::End, PLAIN, 0.0)],
        Some("Banana"),
    ),
    open(
        "with no value it opens on the first enabled option",
        "!Apple, Banana, Cherry",
        None,
        &[DOWN],
        Some("Banana"),
    ),
    open(
        "a disabled value stays the value; the first enabled option is highlighted",
        FRUIT,
        Some("Apricot"),
        &[DOWN],
        Some("Apple"),
    ),
    open(
        "a value whose row is gone stays the value",
        FRUIT,
        Some("Durian"),
        &[DOWN],
        Some("Apple"),
    ),
    open(
        "Down skips a disabled option",
        FRUIT,
        Some("Apple"),
        &[DOWN, NEXT],
        Some("Banana"),
    ),
    open(
        "Up wraps from the first option",
        FRUIT,
        Some("Apple"),
        &[DOWN, Popup(KeyName::Up, PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "Down wraps from the last option",
        FRUIT,
        Some("Cherry"),
        &[DOWN, NEXT],
        Some("Apple"),
    ),
    open(
        "Home goes to the first option",
        FRUIT,
        Some("Blueberry"),
        &[DOWN, Popup(KeyName::Home, PLAIN, 0.0)],
        Some("Apple"),
    ),
    open(
        "End goes to the last option",
        FRUIT,
        Some("Banana"),
        &[DOWN, Popup(KeyName::End, PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "typing in the list highlights without choosing",
        FRUIT,
        Some("Apple"),
        &[DOWN, Popup(KeyName::Text("c"), PLAIN, 0.0)],
        Some("Cherry"),
    ),
    open(
        "a typed query in the list is live for a second",
        FRUIT,
        Some("Apple"),
        &[
            DOWN,
            Popup(KeyName::Text("b"), PLAIN, 0.0),
            Popup(KeyName::Text("l"), PLAIN, 1.0),
        ],
        Some("Blueberry"),
    ),
    open(
        "a typed query in the list starts over after a second",
        FRUIT,
        Some("Apple"),
        &[
            DOWN,
            Popup(KeyName::Text("b"), PLAIN, 0.0),
            Popup(KeyName::Text("c"), PLAIN, 1.0625),
        ],
        Some("Cherry"),
    ),
    open(
        "a press on a disabled option does nothing",
        FRUIT,
        Some("Apple"),
        &[DOWN, Choose("Apricot")],
        Some("Apple"),
    ),
    open(
        "a cancelled highlight does not come back",
        FRUIT,
        Some("Apple"),
        &[DOWN, NEXT, Popup(KeyName::Escape, PLAIN, 0.0), DOWN],
        Some("Apple"),
    ),
    closed(
        "Enter chooses the highlighted option",
        FRUIT,
        Some("Apple"),
        &[
            Trigger(KeyName::Enter, PLAIN, 0.0),
            NEXT,
            Popup(KeyName::Enter, PLAIN, 0.0),
        ],
        Some("Banana"),
    ),
    closed(
        "Space chooses the highlighted option",
        FRUIT,
        Some("Apple"),
        &[
            Trigger(KeyName::Space, PLAIN, 0.0),
            NEXT,
            Popup(KeyName::Space, PLAIN, 0.0),
        ],
        Some("Banana"),
    ),
    closed(
        "Alt+Up chooses the highlighted option",
        FRUIT,
        Some("Apple"),
        &[
            Trigger(KeyName::Down, ALT, 0.0),
            NEXT,
            Popup(KeyName::Up, ALT, 0.0),
        ],
        Some("Banana"),
    ),
    closed(
        "a press on an option chooses it",
        FRUIT,
        Some("Apple"),
        &[DOWN, Choose("Cherry")],
        Some("Cherry"),
    ),
    closed(
        "Escape closes without choosing",
        FRUIT,
        Some("Apple"),
        &[DOWN, NEXT, Popup(KeyName::Escape, PLAIN, 0.0)],
        Some("Apple"),
    ),
    closed(
        "Tab closes without choosing",
        FRUIT,
        Some("Apple"),
        &[DOWN, NEXT, Popup(KeyName::Tab, PLAIN, 0.0)],
        Some("Apple"),
    ),
    closed(
        "Shift+Tab closes without choosing",
        FRUIT,
        Some("Apple"),
        &[DOWN, NEXT, Popup(KeyName::Tab, SHIFT, 0.0)],
        Some("Apple"),
    ),
    closed(
        "Enter chooses the option real focus moved to",
        FRUIT,
        Some("Apple"),
        &[
            DOWN,
            FocusWithoutKey("Cherry"),
            Popup(KeyName::Enter, PLAIN, 0.0),
        ],
        Some("Cherry"),
    ),
    closed(
        "focus on a disabled option is not adopted",
        FRUIT,
        Some("Banana"),
        &[
            DOWN,
            FocusWithoutKey("Apricot"),
            Popup(KeyName::Enter, PLAIN, 0.0),
        ],
        Some("Banana"),
    ),
    Case {
        name: "reopening highlights the chosen option",
        rows: FRUIT,
        initial: Some("Apple"),
        steps: &[
            DOWN,
            NEXT,
            Popup(KeyName::Enter, PLAIN, 0.0),
            Trigger(KeyName::Up, PLAIN, 0.0),
        ],
        open: true,
        value: Some("Banana"),
        active: Some("Banana"),
    },
];

fn step(s: &mut SelectWithPopup, rows: &[Row], step: Step) -> Option<Outcome<&'static str>> {
    Some(match step {
        Trigger(key, mods, now) => s.on_trigger_key(rows, &press(key, mods, now)),
        Popup(key, mods, now) => s.on_popup_key(rows, &press(key, mods, now), PAGE),
        PressOpen => s.apply(rows, Input::Open(Opener::Press)),
        Choose(key) => s.apply(rows, Input::Choose(key)),
        FocusWithoutKey(key) => {
            s.observe_focus(rows, &key);
            return None;
        }
    })
}

fn run(s: &mut SelectWithPopup, rows: &[Row], input: Step) -> Outcome<&'static str> {
    step(s, rows, input).expect("an input, not a focus observation")
}

fn after(initial: Option<&'static str>, steps: &[Step]) -> SelectWithPopup {
    let rows = rows(FRUIT);
    let mut s = SelectWithPopup::new(initial);
    for &input in steps {
        let _ = step(&mut s, &rows, input);
    }
    s
}

#[test]
fn input_table() {
    for c in CASES {
        let rows = rows(c.rows);
        let mut s = SelectWithPopup::new(c.initial);
        for &input in c.steps {
            let _ = step(&mut s, &rows, input);
        }
        assert_eq!(s.popup().is_open(), c.open, "{}: open", c.name);
        assert_eq!(s.value().copied(), c.value, "{}: value", c.name);
        assert_eq!(
            s.active(&rows).map(|i| rows[i].label),
            c.active,
            "{}: highlighted option",
            c.name
        );
    }
}

fn focus(key: &'static str, visible: bool) -> Vec<Effect<ListTarget<&'static str>>> {
    vec![
        Effect::Focus {
            target: ListTarget::Item(key),
            visible,
        },
        Effect::Reveal {
            target: ListTarget::Item(key),
        },
    ]
}

fn closing(opened_by: Opener, reason: CloseReason) -> Option<Change> {
    Some(Change::Closed { opened_by, reason })
}

#[test]
fn outcomes_carry_the_popup_change_and_the_focus_to_move() {
    let rows = rows(FRUIT);
    let mut s = SelectWithPopup::new(Some("Banana"));
    let by = Opener::Keyboard(OpeningKey::Down);
    assert_eq!(
        run(&mut s, &rows, DOWN),
        Outcome {
            handled: true,
            value: ValueChange::None,
            popup: Some(Change::Opened {
                by,
                focus: InitialFocus::SelectedOrFirst,
                visible: true,
            }),
            effects: focus("Banana", true),
        },
        "a keyboard open focuses the value's option with the ring"
    );
    assert_eq!(
        run(&mut s, &rows, NEXT),
        Outcome {
            handled: true,
            value: ValueChange::None,
            popup: None,
            effects: focus("Blueberry", true),
        },
        "navigation moves focus"
    );
    assert_eq!(
        run(&mut s, &rows, Popup(KeyName::Enter, PLAIN, 0.0)),
        Outcome {
            handled: true,
            value: ValueChange::User,
            popup: closing(by, CloseReason::Selection),
            effects: vec![],
        },
        "choosing reports a user change and closes"
    );

    let opened = run(&mut s, &rows, PressOpen);
    assert_eq!(
        opened.effects,
        focus("Blueberry", false),
        "no ring for a press"
    );
    let same = run(&mut s, &rows, Choose("Blueberry"));
    assert_eq!(
        (same.value, same.popup),
        (
            ValueChange::None,
            closing(Opener::Press, CloseReason::Selection)
        ),
        "choosing the value again closes and changes nothing"
    );

    let _ = run(&mut s, &rows, PressOpen);
    assert_eq!(
        run(&mut s, &rows, Popup(KeyName::Escape, PLAIN, 0.0)).popup,
        closing(Opener::Press, CloseReason::Escape)
    );
    for (mods, direction) in [(PLAIN, Direction::Forward), (SHIFT, Direction::Backward)] {
        let _ = run(&mut s, &rows, DOWN);
        assert_eq!(
            run(&mut s, &rows, Popup(KeyName::Tab, mods, 0.0)).popup,
            closing(by, CloseReason::Tab(direction))
        );
    }
}

#[test]
fn the_query_does_not_survive_opening_or_closing() {
    let rows = rows(FRUIT);

    let mut s = after(Some("Apple"), &[typed("b", 0.0)]);
    assert_eq!(s.value(), Some(&"Banana"));
    let _ = run(&mut s, &rows, Trigger(KeyName::Down, PLAIN, 0.1));
    let miss = run(&mut s, &rows, Popup(KeyName::Text("l"), PLAIN, 0.2));
    assert_eq!(
        s.active(&rows).map(|i| rows[i].label),
        Some("Banana"),
        "the list sees \"l\", not \"bl\""
    );
    assert!(miss.handled, "and consumes it though it matches nothing");

    let mut s = after(
        Some("Apple"),
        &[
            DOWN,
            Popup(KeyName::Text("b"), PLAIN, 0.0),
            Popup(KeyName::Escape, PLAIN, 0.1),
        ],
    );
    let miss = run(&mut s, &rows, typed("l", 0.2));
    assert_eq!(
        s.value(),
        Some(&"Apple"),
        "the trigger sees \"l\", not \"bl\""
    );
    assert_eq!(miss.value, ValueChange::None);
    assert!(miss.handled);
}

#[test]
fn focus_adoption_keeps_the_typeahead_query() {
    let rows = rows(FRUIT);
    let mut s = after(
        Some("Apple"),
        &[
            DOWN,
            Popup(KeyName::Text("b"), PLAIN, 0.0),
            FocusWithoutKey("Cherry"),
        ],
    );
    assert_eq!(s.active(&rows).map(|i| rows[i].label), Some("Cherry"));
    let _ = run(&mut s, &rows, Popup(KeyName::Text("l"), PLAIN, 0.5));
    assert_eq!(
        s.active(&rows).map(|i| rows[i].label),
        Some("Blueberry"),
        "\"bl\": the query outlived the focus move"
    );
}

#[test]
fn a_select_with_nothing_to_highlight_focuses_the_list_itself() {
    for spec in ["", "!Apple, !Banana"] {
        let rows = rows(spec);
        let mut s = SelectWithPopup::new(None);
        let opened = run(&mut s, &rows, DOWN);
        assert_eq!(
            opened.effects,
            [Effect::Focus {
                target: ListTarget::Owner,
                visible: true
            }],
            "{spec:?}"
        );
        assert_eq!(s.active(&rows), None);
        for key in [KeyName::Enter, KeyName::Space, KeyName::Down] {
            let out = run(&mut s, &rows, Popup(key, PLAIN, 0.0));
            assert!(out.handled && out.popup.is_none(), "{spec:?} {key:?}");
        }
        assert_eq!(s.value(), None);
        assert_eq!(
            run(&mut s, &rows, Popup(KeyName::Tab, PLAIN, 0.0)).popup,
            closing(
                Opener::Keyboard(OpeningKey::Down),
                CloseReason::Tab(Direction::Forward)
            ),
            "{spec:?}: Tab still closes"
        );
    }
}

#[test]
fn a_disabled_select_cannot_open_and_closes_if_open() {
    let rows = rows(FRUIT);
    let mut s = SelectWithPopup::new(Some("Apricot"));
    let _ = s.apply(&rows, Input::SetDisabled(true));
    assert!(s.disabled());
    for by in [
        Opener::Press,
        Opener::Programmatic,
        Opener::Keyboard(OpeningKey::Enter),
    ] {
        let out = s.apply(&rows, Input::Open(by));
        assert!(!out.handled && out.popup.is_none(), "{by:?}");
    }
    for step in [DOWN, typed("b", 0.0)] {
        assert!(!run(&mut s, &rows, step).handled);
    }
    assert_eq!(s.value(), Some(&"Apricot"), "typing changed nothing");
    assert!(s.is_value(&rows, 1), "a disabled option still is the value");
    assert_eq!(s.value_index(&rows), Some(1));

    let _ = s.apply(&rows, Input::SetDisabled(false));
    let _ = run(&mut s, &rows, DOWN);
    let out = s.apply(&rows, Input::SetDisabled(true));
    assert_eq!(
        out.popup,
        closing(Opener::Keyboard(OpeningKey::Down), CloseReason::Disabled)
    );
    assert_eq!(
        s.apply(&rows, Input::SetDisabled(true)).popup,
        None,
        "idempotent"
    );
}

#[test]
fn set_value_is_programmatic_and_idempotent() {
    let rows = rows(FRUIT);
    let mut s = SelectWithPopup::new(None);
    for key in ["Apricot", "Durian", "Cherry"] {
        let out = s.apply(&rows, Input::SetValue(Some(key)));
        assert_eq!(out.value, ValueChange::Programmatic, "{key}");
        assert_eq!(
            s.value(),
            Some(&key),
            "a disabled or absent key is accepted"
        );
        let again = s.apply(&rows, Input::SetValue(Some(key)));
        assert_eq!(again.value, ValueChange::None, "{key}");
    }
    assert_eq!(
        s.apply(&rows, Input::SetValue(None)).value,
        ValueChange::Programmatic
    );
    assert_eq!(s.value(), None);

    let _ = run(&mut s, &rows, DOWN);
    let out = s.apply(&rows, Input::SetValue(Some("Cherry")));
    assert_eq!(
        out.effects,
        focus("Cherry", true),
        "an open list moves to it"
    );
    assert!(s.popup().is_open());
}

#[test]
fn held_keys_open_and_choose_once() {
    let rows = rows(FRUIT);
    let held = |key| ui_behaviors::KeyPress {
        repeat: true,
        ..press(key, PLAIN, 0.0)
    };
    let mut s = SelectWithPopup::new(Some("Apple"));
    for key in [KeyName::Enter, KeyName::Space, KeyName::Down] {
        let out = s.on_trigger_key(&rows, &held(key));
        assert!(out.handled && !s.popup().is_open(), "{key:?}");
    }
    let _ = run(&mut s, &rows, DOWN);
    let _ = s.on_popup_key(&rows, &held(KeyName::Down), PAGE);
    assert_eq!(
        s.active(&rows).map(|i| rows[i].label),
        Some("Banana"),
        "navigation repeats"
    );
    for key in [KeyName::Enter, KeyName::Space] {
        let out = s.on_popup_key(&rows, &held(key), PAGE);
        assert!(out.handled && s.popup().is_open(), "{key:?}");
    }
    assert_eq!(s.value(), Some(&"Apple"));
}

#[test]
fn keys_the_select_does_not_own_pass_through() {
    let rows = rows(FRUIT);
    let mut s = SelectWithPopup::new(Some("Apple"));
    let trigger = [
        (KeyName::Left, PLAIN),
        (KeyName::Escape, PLAIN),
        (KeyName::Tab, PLAIN),
        (KeyName::Down, SHIFT),
        (KeyName::Enter, PRIMARY),
        (KeyName::Up, ALT),
        (KeyName::Shortcut('a'), PRIMARY),
    ];
    for (key, mods) in trigger {
        let out = s.on_trigger_key(&rows, &press(key, mods, 0.0));
        assert!(!out.handled && !s.popup().is_open(), "{key:?} {mods:?}");
    }
    assert!(
        !run(&mut s, &rows, Popup(KeyName::Down, PLAIN, 0.0)).handled,
        "a closed select has no list keys"
    );
    assert!(
        !run(&mut s, &rows, Choose("Cherry")).handled,
        "and nothing to choose from"
    );
    let _ = run(&mut s, &rows, DOWN);
    let popup = [
        (KeyName::Left, PLAIN),
        (KeyName::Right, PLAIN),
        (KeyName::Down, ALT),
        (KeyName::Shortcut('a'), PRIMARY),
    ];
    for (key, mods) in popup {
        let out = s.on_popup_key(&rows, &press(key, mods, 0.0), PAGE);
        assert!(!out.handled && s.popup().is_open(), "{key:?} {mods:?}");
    }
    assert!(
        !run(&mut s, &rows, DOWN).handled,
        "an open select has no trigger keys"
    );
    assert!(!run(&mut s, &rows, Choose("Durian")).handled);
}

#[test]
fn the_highlight_follows_rows_that_change_while_open() {
    let mut s = after(Some("Banana"), &[DOWN]);
    let reordered = rows("Cherry, Banana, Apple");
    assert_eq!(s.active(&reordered), Some(1), "the key, not the index");
    let removed = rows("Apple, !Apricot, Blueberry, Cherry");
    assert_eq!(
        s.active(&removed).map(|i| removed[i].label),
        Some("Blueberry"),
        "the row now in its place"
    );
    assert_eq!(s.value_index(&removed), None);
    assert_eq!(s.value(), Some(&"Banana"), "the value outlives its row");
    let out = run(&mut s, &removed, Popup(KeyName::Enter, PLAIN, 0.0));
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(s.value(), Some(&"Blueberry"));
}

#[test]
fn the_list_opens_and_types_onto_choices_only() {
    let rows = rows("#Fruit, Apple, ~Line, Banana, #Figs");
    let mut s = SelectWithPopup::new(None);
    let _ = run(&mut s, &rows, PressOpen);
    assert_eq!(s.active(&rows).map(|i| rows[i].label), Some("Apple"));
    let _ = run(&mut s, &rows, NEXT);
    assert_eq!(s.active(&rows).map(|i| rows[i].label), Some("Banana"));
    let _ = run(&mut s, &rows, Popup(KeyName::Down, PLAIN, 0.0));
    assert_eq!(
        s.active(&rows).map(|i| rows[i].label),
        Some("Apple"),
        "wraps past a trailing header"
    );
    let _ = run(&mut s, &rows, Popup(KeyName::Escape, PLAIN, 0.0));

    let _ = run(&mut s, &rows, Trigger(KeyName::End, PLAIN, 0.0));
    assert_eq!(s.active(&rows).map(|i| rows[i].label), Some("Banana"));
    let _ = run(&mut s, &rows, Popup(KeyName::Escape, PLAIN, 0.0));

    let mut s = SelectWithPopup::new(None);
    let _ = run(&mut s, &rows, Trigger(KeyName::Text("f"), PLAIN, 0.0));
    assert_eq!(s.value(), None, "no choice starts with f");
}

#[test]
fn a_group_header_or_a_separator_cannot_be_chosen() {
    let rows = rows("#Fruit, Apple, ~Line, Banana");
    let mut s = SelectWithPopup::new(None);
    let _ = run(&mut s, &rows, PressOpen);
    for key in ["Fruit", "Line"] {
        let out = run(&mut s, &rows, Choose(key));
        assert!(out.handled, "{key} is consumed");
        assert_eq!(out.value, ValueChange::None, "{key} is refused");
        assert!(s.popup().is_open());
    }
    assert_eq!(s.value(), None);
}

#[test]
fn a_value_on_a_row_that_becomes_a_group_header_or_a_separator_is_no_rows_value() {
    for kind in [RowKind::GroupHeader, RowKind::Separator] {
        let mut rows = rows("Apple, Banana");
        let mut s = SelectWithPopup::new(None);
        let _ = run(&mut s, &rows, PressOpen);
        let out = run(&mut s, &rows, Popup(KeyName::Enter, PLAIN, 0.0));
        assert_eq!(out.value, ValueChange::User);
        assert!(s.is_value(&rows, 0));

        rows[0].kind = kind;
        assert!(!s.is_value(&rows, 0), "{kind:?}");
        assert_eq!(s.value_index(&rows), None, "{kind:?}");
    }
}
