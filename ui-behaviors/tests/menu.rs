use std::num::NonZeroUsize;

use ui_behaviors::menu::{
    CloseOnSelect, Input, Invocation, ItemKind, Level, Outcome, PointerInput, Target,
};
use ui_behaviors::popup::{Change, CloseReason, InitialFocus, Opener, OpeningKey, Popup};
use ui_behaviors::{
    Direction, Effect, Item, KeyName, KeyPress, LayoutDirection, Menu, MenuItem, Mods, Point,
    RowKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Sort,
    Density,
}

#[derive(Clone, Debug)]
struct Entry {
    key: &'static str,
    kind: ItemKind<Group>,
    disabled: bool,
    close: CloseOnSelect,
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
    type Group = Group;
    fn kind(&self) -> ItemKind<Group> {
        self.kind.clone()
    }
    fn close_on_select(&self) -> CloseOnSelect {
        self.close
    }
}

const SORT: ItemKind<Group> = ItemKind::Radio { group: Group::Sort };

fn entry(key: &'static str, kind: ItemKind<Group>, disabled: bool) -> Entry {
    Entry {
        key,
        kind,
        disabled,
        close: CloseOnSelect::ByKind,
        row: RowKind::Choice,
    }
}

fn header(key: &'static str) -> Entry {
    Entry {
        row: RowKind::GroupHeader,
        ..entry(key, ItemKind::Action, false)
    }
}

fn separator(key: &'static str) -> Entry {
    Entry {
        row: RowKind::Separator,
        ..entry(key, ItemKind::Action, false)
    }
}

fn rows() -> Vec<Entry> {
    vec![
        entry("Cut", ItemKind::Action, false),
        entry("Copy", ItemKind::Action, true),
        entry("Hidden", ItemKind::Checkbox, false),
        entry("Name", SORT, false),
        entry("Size", SORT, false),
    ]
}

type State = MenuWithPopup;

#[derive(Clone, Debug)]
struct MenuWithPopup {
    menu: Menu<&'static str, Group>,
    popup: Popup,
}

impl std::ops::Deref for MenuWithPopup {
    type Target = Menu<&'static str, Group>;
    fn deref(&self) -> &Self::Target {
        &self.menu
    }
}

impl MenuWithPopup {
    fn new() -> Self {
        MenuWithPopup {
            menu: Menu::new(),
            popup: Popup::new(Menu::<&'static str, Group>::policy()),
        }
    }
    fn popup(&self) -> &Popup {
        &self.popup
    }
    fn apply(
        &mut self,
        rows: &[Entry],
        input: Input<&'static str>,
    ) -> Outcome<&'static str, Group> {
        self.menu.apply(rows, &mut self.popup, input)
    }
    fn on_trigger_key(
        &mut self,
        rows: &[Entry],
        press: &KeyPress<'_>,
    ) -> Outcome<&'static str, Group> {
        self.menu.on_trigger_key(rows, &mut self.popup, press)
    }
    fn on_popup_key(
        &mut self,
        rows: &[Entry],
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<&'static str, Group> {
        self.menu.on_popup_key(
            rows,
            &mut self.popup,
            &Level::Root,
            press,
            page,
            LayoutDirection::LeftToRight,
        )
    }
    fn observe_focus(&mut self, rows: &[Entry], key: Option<&&'static str>) {
        self.menu
            .observe_focus(rows, &self.popup, &Level::Root, key)
    }
}
type Out = Outcome<&'static str, Group>;
type Invoked = Invocation<&'static str, Group>;

const PAGE: NonZeroUsize = NonZeroUsize::new(2).unwrap();
const ENTER: Opener = Opener::Keyboard(OpeningKey::Enter);

fn press(key: KeyName<'_>, now: f64) -> KeyPress<'_> {
    KeyPress {
        key,
        mods: Mods::default(),
        repeat: false,
        now,
    }
}

#[derive(Clone, Copy)]
enum Step {
    Open(Opener),
    Trigger(KeyName<'static>),
    Key(KeyName<'static>),
    Press(&'static str),
    Check(&'static str, bool),
    Radio(&'static str),
    FocusWithoutKey(Option<&'static str>),
}

use Step::{Check, FocusWithoutKey, Key, Open, Press, Radio, Trigger};

fn step(m: &mut State, rows: &[Entry], step: Step) -> Option<Out> {
    Some(match step {
        Open(by) => m.apply(rows, Input::Open(by)),
        Trigger(key) => m.on_trigger_key(rows, &press(key, 0.0)),
        Key(key) => m.on_popup_key(rows, &press(key, 0.0), PAGE),
        Press(key) => m.apply(rows, Input::Activate(key)),
        Check(key, checked) => m.apply(rows, Input::SetChecked { key, checked }),
        Radio(key) => m.apply(rows, Input::SetRadio { key }),
        FocusWithoutKey(key) => {
            m.observe_focus(rows, key.as_ref());
            return None;
        }
    })
}

fn run(m: &mut State, rows: &[Entry], input: Step) -> Out {
    step(m, rows, input).expect("an input, not a focus observation")
}

fn active(m: &State, rows: &[Entry]) -> Option<&'static str> {
    m.menu.active(rows, &m.popup).map(|i| rows[i].key)
}

struct Case {
    name: &'static str,
    steps: &'static [Step],
    open: bool,
    active: Option<&'static str>,
    hidden: bool,
    sort: Option<&'static str>,
    invoked: &'static [Invoked],
}

const fn case(
    name: &'static str,
    steps: &'static [Step],
    open: bool,
    active: Option<&'static str>,
) -> Case {
    Case {
        name,
        steps,
        open,
        active,
        hidden: false,
        sort: None,
        invoked: &[],
    }
}

const CUT: Invoked = Invocation::Action("Cut");
const fn hidden(checked: bool) -> Invoked {
    Invocation::Checkbox {
        key: "Hidden",
        checked,
    }
}
const fn sorted(key: &'static str) -> Invoked {
    Invocation::Radio {
        key,
        group: Group::Sort,
    }
}

const CASES: &[Case] = &[
    case(
        "a press opens with no item highlighted",
        &[Open(Opener::Press)],
        true,
        None,
    ),
    case(
        "then Down reaches the first item",
        &[Open(Opener::Press), Key(KeyName::Down)],
        true,
        Some("Cut"),
    ),
    case(
        "and Up the last",
        &[Open(Opener::Press), Key(KeyName::Up)],
        true,
        Some("Size"),
    ),
    case(
        "Enter opens on the first item",
        &[Trigger(KeyName::Enter)],
        true,
        Some("Cut"),
    ),
    case(
        "Space opens on the first item",
        &[Trigger(KeyName::Space)],
        true,
        Some("Cut"),
    ),
    case(
        "Down opens on the first item",
        &[Trigger(KeyName::Down)],
        true,
        Some("Cut"),
    ),
    case(
        "Up opens on the last item",
        &[Trigger(KeyName::Up)],
        true,
        Some("Size"),
    ),
    case(
        "Down moves onto a disabled item",
        &[Open(ENTER), Key(KeyName::Down)],
        true,
        Some("Copy"),
    ),
    case(
        "Enter and Space on a disabled item do nothing",
        &[
            Open(ENTER),
            Key(KeyName::Down),
            Key(KeyName::Enter),
            Key(KeyName::Space),
        ],
        true,
        Some("Copy"),
    ),
    case(
        "a press on a disabled item does nothing",
        &[Open(ENTER), Press("Copy")],
        true,
        Some("Cut"),
    ),
    case(
        "Down wraps from the last item",
        &[Trigger(KeyName::Up), Key(KeyName::Down)],
        true,
        Some("Cut"),
    ),
    case(
        "Up wraps from the first item",
        &[Trigger(KeyName::Enter), Key(KeyName::Up)],
        true,
        Some("Size"),
    ),
    case(
        "Home goes to the first item",
        &[Trigger(KeyName::Up), Key(KeyName::Home)],
        true,
        Some("Cut"),
    ),
    case(
        "End goes to the last item",
        &[Trigger(KeyName::Enter), Key(KeyName::End)],
        true,
        Some("Size"),
    ),
    case(
        "typed text finds a disabled item",
        &[Open(ENTER), Key(KeyName::Text("c"))],
        true,
        Some("Copy"),
    ),
    case(
        "a repeated letter cycles",
        &[
            Open(ENTER),
            Key(KeyName::Text("c")),
            Key(KeyName::Text("c")),
        ],
        true,
        Some("Cut"),
    ),
    case(
        "Escape closes",
        &[Open(ENTER), Key(KeyName::Down), Key(KeyName::Escape)],
        false,
        None,
    ),
    case(
        "Tab closes",
        &[Open(ENTER), Key(KeyName::Down), Key(KeyName::Tab)],
        false,
        None,
    ),
    case(
        "a closed menu activates nothing",
        &[Press("Cut")],
        false,
        None,
    ),
    case(
        "focus back on the menu itself clears the highlight",
        &[Open(ENTER), FocusWithoutKey(None), Key(KeyName::Up)],
        true,
        Some("Size"),
    ),
    Case {
        invoked: &[CUT],
        ..case(
            "Enter runs an action and closes",
            &[Open(ENTER), Key(KeyName::Enter)],
            false,
            None,
        )
    },
    Case {
        invoked: &[CUT],
        ..case(
            "Space runs an action and closes",
            &[Open(ENTER), Key(KeyName::Space)],
            false,
            None,
        )
    },
    Case {
        invoked: &[CUT],
        ..case(
            "a press runs an action and closes",
            &[Open(Opener::Press), Press("Cut")],
            false,
            None,
        )
    },
    Case {
        hidden: true,
        invoked: &[hidden(true)],
        ..case(
            "a checkbox item toggles and keeps the menu open",
            &[Open(ENTER), Press("Hidden")],
            true,
            Some("Hidden"),
        )
    },
    Case {
        invoked: &[hidden(true), hidden(false)],
        ..case(
            "a checkbox item toggles back",
            &[Open(ENTER), Press("Hidden"), Press("Hidden")],
            true,
            Some("Hidden"),
        )
    },
    Case {
        hidden: true,
        invoked: &[hidden(true)],
        ..case(
            "Space toggles the highlighted checkbox item",
            &[
                Open(ENTER),
                Key(KeyName::Down),
                Key(KeyName::Down),
                Key(KeyName::Space),
            ],
            true,
            Some("Hidden"),
        )
    },
    Case {
        sort: Some("Size"),
        invoked: &[sorted("Name"), sorted("Size")],
        ..case(
            "a radio group holds one checked item",
            &[Open(ENTER), Press("Name"), Press("Size")],
            true,
            Some("Size"),
        )
    },
    Case {
        sort: Some("Name"),
        invoked: &[sorted("Name"), sorted("Name")],
        ..case(
            "the checked radio item stays checked when picked again",
            &[Open(ENTER), Press("Name"), Press("Name")],
            true,
            Some("Name"),
        )
    },
    Case {
        sort: Some("Name"),
        invoked: &[sorted("Name")],
        ..case(
            "Enter activates the item real focus moved to",
            &[
                Open(ENTER),
                FocusWithoutKey(Some("Name")),
                Key(KeyName::Enter),
            ],
            true,
            Some("Name"),
        )
    },
    Case {
        hidden: true,
        ..case(
            "SetChecked is idempotent and invokes nothing",
            &[Check("Hidden", true), Check("Hidden", true)],
            false,
            None,
        )
    },
    Case {
        sort: Some("Size"),
        ..case(
            "SetRadio replaces the group's item and invokes nothing",
            &[Radio("Name"), Radio("Size"), Radio("Size")],
            false,
            None,
        )
    },
    case(
        "SetRadio on an item that is no radio does nothing",
        &[Radio("Cut"), Radio("Gone")],
        false,
        None,
    ),
];

#[test]
fn input_table() {
    for c in CASES {
        let rows = rows();
        let mut m = State::new();
        let mut invoked = Vec::new();
        for &input in c.steps {
            invoked.extend(step(&mut m, &rows, input).and_then(|out| out.invocation));
        }
        assert_eq!(m.popup().is_open(), c.open, "{}: open", c.name);
        assert_eq!(active(&m, &rows), c.active, "{}: highlighted item", c.name);
        assert_eq!(m.checked(&rows, 2), Some(c.hidden), "{}: Hidden", c.name);
        assert_eq!(
            m.radio(&rows, &Group::Sort).copied(),
            c.sort,
            "{}: Sort",
            c.name
        );
        for i in 3..5 {
            assert_eq!(
                m.checked(&rows, i),
                Some(c.sort == Some(rows[i].key)),
                "{}: {} checked",
                c.name,
                rows[i].key
            );
        }
        assert_eq!(invoked, c.invoked, "{}: invocations", c.name);
    }
}

fn focus(key: &'static str, visible: bool) -> Vec<Effect<Target<&'static str>>> {
    vec![
        Effect::Focus {
            target: Target::Item(key),
            visible,
        },
        Effect::Reveal {
            target: Target::Item(key),
        },
    ]
}

fn closing(opened_by: Opener, reason: CloseReason) -> Option<Change> {
    Some(Change::Closed { opened_by, reason })
}

#[test]
fn outcomes_carry_the_popup_change_and_the_focus_to_move() {
    let rows = rows();
    let mut m = State::new();
    assert_eq!(
        run(&mut m, &rows, Trigger(KeyName::Up)),
        Outcome {
            consume: true,
            changed: true,
            checks_changed: false,
            invocation: None,
            popup: Some(Change::Opened {
                by: Opener::Keyboard(OpeningKey::Up),
                focus: InitialFocus::Last,
                visible: true,
            }),
            effects: focus("Size", true),
        }
    );
    assert_eq!(
        run(&mut m, &rows, Key(KeyName::Home)).effects,
        focus("Cut", true)
    );
    assert_eq!(
        run(&mut m, &rows, Key(KeyName::Enter)),
        Outcome {
            consume: true,
            changed: true,
            checks_changed: false,
            invocation: Some(CUT),
            popup: closing(Opener::Keyboard(OpeningKey::Up), CloseReason::Selection),
            effects: vec![],
        },
        "an action closes the menu"
    );

    assert_eq!(
        run(&mut m, &rows, Open(Opener::Press)).effects,
        [Effect::Focus {
            target: Target::Surface,
            visible: false
        }],
        "a press focuses the menu itself, with no ring"
    );
    assert_eq!(
        run(&mut m, &rows, Press("Hidden")),
        Outcome {
            consume: true,
            changed: true,
            checks_changed: true,
            invocation: Some(hidden(true)),
            popup: None,
            effects: focus("Hidden", false),
        },
        "a press that keeps the menu open moves focus to the item, with no ring"
    );
    let again = run(&mut m, &rows, Key(KeyName::Enter));
    assert_eq!(
        (again.checks_changed, again.effects),
        (true, vec![]),
        "the highlight is already there"
    );
    let radio = run(&mut m, &rows, Press("Name"));
    assert!(radio.checks_changed);
    let same = run(&mut m, &rows, Press("Name"));
    assert_eq!(
        (same.checks_changed, same.invocation),
        (false, Some(sorted("Name")))
    );
    assert_eq!(
        run(&mut m, &rows, Key(KeyName::Escape)).popup,
        closing(Opener::Press, CloseReason::Escape)
    );

    for (shift, direction) in [(false, Direction::Forward), (true, Direction::Backward)] {
        let _ = run(&mut m, &rows, Open(ENTER));
        let tab = KeyPress {
            mods: Mods {
                shift,
                ..Mods::default()
            },
            ..press(KeyName::Tab, 0.0)
        };
        assert_eq!(
            m.on_popup_key(&rows, &tab, PAGE).popup,
            closing(ENTER, CloseReason::Tab(direction))
        );
    }
}

#[test]
fn close_on_select_overrides_the_kind() {
    let cases = [
        ("Cut", CloseOnSelect::KeepOpen, true),
        ("Cut", CloseOnSelect::Close, false),
        ("Hidden", CloseOnSelect::Close, false),
        ("Hidden", CloseOnSelect::KeepOpen, true),
        ("Name", CloseOnSelect::Close, false),
        ("Name", CloseOnSelect::KeepOpen, true),
    ];
    for (key, close, stays_open) in cases {
        let mut rows = rows();
        rows.iter_mut().find(|r| r.key == key).unwrap().close = close;
        let mut m = State::new();
        let _ = run(&mut m, &rows, Open(ENTER));
        let out = run(&mut m, &rows, Press(key));
        assert_eq!(m.popup().is_open(), stays_open, "{key} {close:?}");
        assert!(out.invocation.is_some(), "{key} {close:?}");
        assert_eq!(out.popup.is_some(), !stays_open, "{key} {close:?}");
    }
    let mut rows = rows();
    rows[2].close = CloseOnSelect::Close;
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    let _ = run(&mut m, &rows, Press("Hidden"));
    assert_eq!(
        m.checked(&rows, 2),
        Some(true),
        "a checkbox that closes the menu still toggles"
    );
}

#[test]
fn typeahead_pauses_for_a_second() {
    let cases: [(&[(&str, f64)], &str); 4] = [
        (&[("s", 0.0)], "Size"),
        (&[("c", 0.0), ("o", 1.0)], "Copy"),
        (&[("c", 0.0), ("s", 1.0625)], "Size"),
        (&[("c", 0.0), ("z", 0.1)], "Copy"),
    ];
    for (typed, want) in cases {
        let rows = rows();
        let mut m = State::new();
        let _ = run(&mut m, &rows, Open(ENTER));
        for &(text, now) in typed {
            let out = m.on_popup_key(&rows, &press(KeyName::Text(text), now), PAGE);
            assert!(out.consume, "{typed:?}: text is consumed, match or not");
        }
        assert_eq!(active(&m, &rows), Some(want), "{typed:?}");
    }
}

#[test]
fn the_query_does_not_survive_closing_or_navigation() {
    let rows = rows();
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    let _ = m.on_popup_key(&rows, &press(KeyName::Text("c"), 0.0), PAGE);
    let _ = run(&mut m, &rows, Key(KeyName::Escape));
    let _ = run(&mut m, &rows, Open(ENTER));
    let _ = m.on_popup_key(&rows, &press(KeyName::Text("o"), 0.1), PAGE);
    assert_eq!(
        active(&m, &rows),
        Some("Cut"),
        "\"o\" matches nothing; \"co\" would be Copy"
    );

    let _ = m.on_popup_key(&rows, &press(KeyName::Text("c"), 0.2), PAGE);
    let _ = run(&mut m, &rows, Key(KeyName::Home));
    let _ = m.on_popup_key(&rows, &press(KeyName::Text("o"), 0.3), PAGE);
    assert_eq!(
        active(&m, &rows),
        Some("Cut"),
        "an arrow ends the query too"
    );

    let _ = m.on_popup_key(&rows, &press(KeyName::Text("c"), 2.0), PAGE);
    m.observe_focus(&rows[..], Some(&"Size"));
    let _ = m.on_popup_key(&rows, &press(KeyName::Text("u"), 2.1), PAGE);
    assert_eq!(
        active(&m, &rows),
        Some("Cut"),
        "\"cu\": a focus move keeps the query"
    );
}

#[test]
fn held_keys_activate_once_and_navigation_repeats() {
    let rows = rows();
    let held = |key| KeyPress {
        repeat: true,
        ..press(key, 0.0)
    };
    let mut m = State::new();
    for key in [KeyName::Enter, KeyName::Space, KeyName::Down, KeyName::Up] {
        let out = m.on_trigger_key(&rows, &held(key));
        assert!(out.consume && !m.popup().is_open(), "{key:?}");
    }
    let _ = run(&mut m, &rows, Open(ENTER));
    for key in [KeyName::Enter, KeyName::Space] {
        let out = m.on_popup_key(&rows, &held(key), PAGE);
        assert!(
            out.consume && out.invocation.is_none() && m.popup().is_open(),
            "{key:?}"
        );
    }
    let _ = m.on_popup_key(&rows, &held(KeyName::Down), PAGE);
    let _ = m.on_popup_key(&rows, &held(KeyName::Down), PAGE);
    assert_eq!(active(&m, &rows), Some("Hidden"));
}

#[test]
fn paging_clamps_at_the_ends() {
    let rows = rows();
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    let cases = [
        (KeyName::PageDown, "Hidden"),
        (KeyName::PageDown, "Size"),
        (KeyName::PageDown, "Size"),
        (KeyName::PageUp, "Hidden"),
        (KeyName::PageUp, "Cut"),
        (KeyName::PageUp, "Cut"),
    ];
    for (key, want) in cases {
        let _ = run(&mut m, &rows, Key(key));
        assert_eq!(active(&m, &rows), Some(want), "{key:?}");
    }
}

#[test]
fn state_follows_rows_that_change() {
    let before = rows();
    let mut m = State::new();
    for input in [
        Check("Hidden", true),
        Radio("Name"),
        Open(ENTER),
        Key(KeyName::Down),
        Key(KeyName::Down),
    ] {
        let _ = run(&mut m, &before, input);
    }
    assert_eq!(active(&m, &before), Some("Hidden"));

    let mut reordered = before.clone();
    reordered.reverse();
    assert_eq!(
        active(&m, &reordered),
        Some("Hidden"),
        "the key, not the index"
    );
    assert_eq!(m.checked(&reordered, 2), Some(true));
    assert_eq!(m.checked(&reordered, 1), Some(true), "Name, now second");

    let mut removed = before.clone();
    removed.remove(2);
    assert_eq!(
        active(&m, &removed),
        Some("Name"),
        "the row now in its place"
    );
    removed.truncate(2);
    assert_eq!(active(&m, &removed), Some("Copy"), "else the last row");
    assert_eq!(m.radio(&removed, &Group::Sort), None, "its row is gone");
    assert_eq!(active(&m, &[]), None);

    let mut retyped = before.clone();
    retyped[2].kind = ItemKind::Action;
    retyped[3].kind = ItemKind::Radio {
        group: Group::Density,
    };
    assert_eq!(
        m.checked(&retyped, 2),
        None,
        "an action has no checked state"
    );
    assert_eq!(
        m.checked(&retyped, 3),
        Some(false),
        "checked in Sort says nothing about Density"
    );
    assert_eq!(m.radio(&retyped, &Group::Sort), None);
    assert_eq!(m.radio(&retyped, &Group::Density), None);
    assert_eq!(m.checked(&before, 3), Some(true), "and it is not forgotten");
}

#[test]
fn a_disabled_checked_item_stays_checked_and_focusable() {
    let mut rows = rows();
    let mut m = State::new();
    let _ = run(&mut m, &rows, Check("Hidden", true));
    let _ = run(&mut m, &rows, Radio("Size"));
    rows[2].disabled = true;
    rows[4].disabled = true;
    assert_eq!(m.checked(&rows, 2), Some(true));
    assert_eq!(m.checked(&rows, 4), Some(true));
    assert_eq!(m.radio(&rows, &Group::Sort), Some(&"Size"));

    let _ = run(&mut m, &rows, Trigger(KeyName::Up));
    assert_eq!(active(&m, &rows), Some("Size"), "focusable");
    let out = run(&mut m, &rows, Key(KeyName::Enter));
    assert!(out.consume && out.invocation.is_none() && !out.checks_changed);
    let out = run(&mut m, &rows, Press("Hidden"));
    assert!(out.consume && out.invocation.is_none());
    assert_eq!(
        m.checked(&rows, 2),
        Some(true),
        "and not toggled by a press"
    );
}

#[test]
fn an_empty_menu_focuses_itself_and_still_closes() {
    let rows: Vec<Entry> = Vec::new();
    let mut m = State::new();
    let opened = run(&mut m, &rows, Trigger(KeyName::Enter));
    assert_eq!(
        opened.effects,
        [Effect::Focus {
            target: Target::Surface,
            visible: true
        }]
    );
    for key in [
        KeyName::Down,
        KeyName::Up,
        KeyName::Enter,
        KeyName::Text("c"),
    ] {
        let out = run(&mut m, &rows, Key(key));
        assert!(out.consume && out.effects.is_empty(), "{key:?}");
    }
    assert!(run(&mut m, &rows, Key(KeyName::Tab)).popup.is_some());
    assert!(!m.popup().is_open());
}

#[test]
fn a_disabled_menu_cannot_open_and_closes_if_open() {
    let rows = rows();
    let mut m = State::new();
    let _ = m.apply(&rows, Input::SetDisabled(true));
    assert!(m.disabled());
    for input in [Open(Opener::Press), Open(ENTER), Trigger(KeyName::Enter)] {
        let out = run(&mut m, &rows, input);
        assert!(!out.consume && !m.popup().is_open());
    }
    let _ = m.apply(&rows, Input::SetDisabled(false));
    let _ = run(&mut m, &rows, Open(ENTER));
    assert_eq!(
        m.apply(&rows, Input::SetDisabled(true)).popup,
        closing(ENTER, CloseReason::Disabled)
    );
    assert_eq!(
        m.apply(&rows, Input::SetDisabled(true)).popup,
        None,
        "idempotent"
    );
}

#[test]
fn keys_the_menu_does_not_own_pass_through() {
    let rows = rows();
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let with = |key, mods| KeyPress {
        mods,
        ..press(key, 0.0)
    };
    let mut m = State::new();
    let trigger = [
        with(KeyName::Home, Mods::default()),
        with(KeyName::End, Mods::default()),
        with(KeyName::Text("c"), Mods::default()),
        with(KeyName::Escape, Mods::default()),
        with(KeyName::Down, alt),
        with(KeyName::Enter, shift),
    ];
    for press in trigger {
        let out = m.on_trigger_key(&rows, &press);
        assert!(!out.consume && !m.popup().is_open(), "{press:?}");
    }
    assert!(!run(&mut m, &rows, Key(KeyName::Down)).consume);

    let _ = run(&mut m, &rows, Open(ENTER));
    let popup = [
        with(KeyName::Left, Mods::default()),
        with(KeyName::Right, Mods::default()),
        with(KeyName::Down, shift),
        with(KeyName::Up, alt),
        with(KeyName::Text("c"), alt),
        with(KeyName::Text(" "), Mods::default()),
    ];
    for press in popup {
        let out = m.on_popup_key(&rows, &press, PAGE);
        assert!(!out.consume && m.popup().is_open(), "{press:?}");
    }
    assert_eq!(active(&m, &rows), Some("Cut"));
    assert!(!run(&mut m, &rows, Trigger(KeyName::Enter)).consume);
    assert!(!run(&mut m, &rows, Press("Gone")).consume);
}

fn grouped() -> Vec<Entry> {
    vec![
        header("Edit"),
        entry("Cut", ItemKind::Action, false),
        separator("Line"),
        entry("Copy", ItemKind::Action, true),
        entry("Erase", ItemKind::Action, false),
        separator("End"),
    ]
}

#[test]
fn keys_pass_over_group_headers_and_separators_but_land_on_disabled_items() {
    let rows = grouped();
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    assert_eq!(active(&m, &rows), Some("Cut"), "opens past the header");
    let cases = [
        (KeyName::Down, "Copy"),
        (KeyName::Down, "Erase"),
        (KeyName::Down, "Cut"),
        (KeyName::Up, "Erase"),
        (KeyName::Home, "Cut"),
        (KeyName::End, "Erase"),
        (KeyName::PageUp, "Copy"),
        (KeyName::Text("e"), "Erase"),
        (KeyName::Text("e"), "Erase"),
    ];
    for (key, want) in cases {
        let _ = run(&mut m, &rows, Key(key));
        assert_eq!(active(&m, &rows), Some(want), "{key:?}");
    }

    let mut m = State::new();
    let _ = run(&mut m, &rows, Trigger(KeyName::Up));
    assert_eq!(
        active(&m, &rows),
        Some("Erase"),
        "Up opens on the last item, past a trailing separator"
    );
}

#[test]
fn a_group_header_or_a_separator_takes_no_highlight_and_invokes_nothing() {
    let rows = grouped();
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    for key in ["Edit", "Line"] {
        let out = run(&mut m, &rows, Press(key));
        assert_eq!(out.invocation, None, "{key} invokes nothing");
        assert!(m.popup().is_open(), "{key} leaves the menu open");
        assert_eq!(active(&m, &rows), Some("Cut"));

        let _ = step(&mut m, &rows, FocusWithoutKey(Some(key)));
        assert_eq!(
            active(&m, &rows),
            Some("Cut"),
            "focus on {key} is not followed"
        );

        let over = PointerInput::Over {
            row: key,
            at: Point::new(10.0, 10.0),
        };
        let out = m.menu.pointer(&rows, &mut m.popup, over, 0.0);
        assert!(!out.changed && out.effects.is_empty(), "a hover on {key}");
        assert_eq!(active(&m, &rows), Some("Cut"));
    }
}

#[test]
fn a_checked_item_that_becomes_a_group_header_or_a_separator_reads_no_check() {
    for kind in [RowKind::GroupHeader, RowKind::Separator] {
        let mut rows = rows();
        let mut m = State::new();
        let _ = m.apply(
            &rows,
            Input::SetChecked {
                key: "Hidden",
                checked: true,
            },
        );
        let _ = m.apply(&rows, Input::SetRadio { key: "Name" });
        assert_eq!(m.checked(&rows, 2), Some(true));
        assert_eq!(m.radio(&rows, &Group::Sort), Some(&"Name"));

        rows[2].row = kind;
        rows[3].row = kind;
        assert_eq!(m.checked(&rows, 2), None, "{kind:?}");
        assert_eq!(m.checked(&rows, 3), None, "{kind:?}");
        assert_eq!(m.radio(&rows, &Group::Sort), None, "{kind:?}");
    }
}

#[test]
fn space_while_typing_adds_to_the_search_and_activates_once_nothing_matches() {
    let rows = vec![
        entry("New Tab", ItemKind::Action, false),
        entry("New Window", ItemKind::Action, false),
        entry("Print", ItemKind::Action, false),
    ];
    let mut m = State::new();
    let _ = run(&mut m, &rows, Open(ENTER));
    for (text, now) in [("n", 0.0), ("e", 0.1), ("w", 0.2)] {
        let _ = m.on_popup_key(&rows, &press(KeyName::Text(text), now), PAGE);
    }
    let out = m.on_popup_key(&rows, &press(KeyName::Space, 0.3), PAGE);
    assert!(out.consume);
    assert_eq!(out.invocation, None, "\"new \" matches New Tab");
    assert!(m.popup().is_open());
    assert_eq!(active(&m, &rows), Some("New Tab"));
    let _ = m.on_popup_key(&rows, &press(KeyName::Text("w"), 0.4), PAGE);
    assert_eq!(active(&m, &rows), Some("New Window"));
    let out = m.on_popup_key(&rows, &press(KeyName::Space, 0.5), PAGE);
    assert_eq!(
        out.invocation,
        Some(Invocation::Action("New Window")),
        "\"new w \" matches nothing"
    );
    assert!(!m.popup().is_open());
    let _ = run(&mut m, &rows, Open(ENTER));
    let out = m.on_popup_key(&rows, &press(KeyName::Space, 2.0), PAGE);
    assert_eq!(
        out.invocation,
        Some(Invocation::Action("New Tab")),
        "with no search under way Space activates"
    );
}
