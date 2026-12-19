use rune::{Cx, El, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedDisabledItems, ExpectedNeighbors, ExpectedSpatialItem, Pattern, SpatialFocusPattern,
};
use rune_ui_behaviors::{SpatialFocus, lens};
use ui_behaviors::Item;
use ui_behaviors::toolbar::DisabledItems;

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Note {
    name: &'static str,
    at: (f32, f32),
    size: (f32, f32),
    enabled: bool,
}

impl Item for Note {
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

pub struct SpatialFocusStory {
    notes: Vec<Note>,
    focus: ui_behaviors::SpatialFocus<&'static str>,
    disabled: DisabledItems,
    opens: usize,
    opened: &'static str,
    app_keys: usize,
    slot: Slot,
}

staged!(SpatialFocusStory);

const NAME: &str = "Notes";
const BOARD: (f32, f32) = (540.0, 340.0);
const SHOWN: f32 = 210.0;

fn init() -> SpatialFocusStory {
    let note = |name, at, size, enabled| Note {
        name,
        at,
        size,
        enabled,
    };
    SpatialFocusStory {
        notes: vec![
            note("Call Hollis", (24.0, 20.0), (130.0, 56.0), true),
            note("Ship docs", (330.0, 14.0), (120.0, 56.0), true),
            note("Lunch", (196.0, 120.0), (110.0, 48.0), true),
            note("Book venue", (400.0, 150.0), (120.0, 48.0), false),
            note("Review", (16.0, 240.0), (140.0, 64.0), true),
            note("Gym", (300.0, 270.0), (100.0, 48.0), true),
        ],
        focus: ui_behaviors::SpatialFocus::new(),
        disabled: DisabledItems::Focusable,
        opens: 0,
        opened: "",
        app_keys: 0,
        slot: Slot::default(),
    }
}

fn notes() -> SpatialFocus<SpatialFocusStory, Vec<Note>> {
    SpatialFocus::new("notes", lens!(SpatialFocusStory => notes, focus))
}

fn card(p: Pal, note: &Note) -> El {
    let name = note.name;
    let card = row()
        .absolute(note.at.0, note.at.1)
        .size(note.size.0, note.size.1)
        .center()
        .radius(look::RADIUS)
        .fill(if note.enabled { p.surface } else { p.sunken })
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent)
        .role("button")
        .label(name)
        .child(
            text(name)
                .font(look::SMALL_STRONG)
                .color(match note.enabled {
                    true => p.text,
                    false => p.faint,
                }),
        );
    match note.enabled {
        true => card
            .hover(p.hover)
            .press(p.press)
            .press_on_return()
            .on_press(move |s: &mut SpatialFocusStory| {
                s.opens += 1;
                s.opened = name;
            }),
        false => card,
    }
}

fn view(s: &SpatialFocusStory, cx: &mut Cx<SpatialFocusStory>) -> El {
    let p = look::pal(cx);
    let cards = (s.notes.iter()).map(|note| notes().item(s, &note.name, card(p, note)));
    let viewport = col()
        .size(BOARD.0, SHOWN)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line)
        .scroll(ScrollSpec::default())
        // Room for the focus ring of a note that scrolls into view.
        .scroll_margin(8.0)
        .child(el().size(BOARD.0, BOARD.1).children(cards));
    let board = notes()
        .group(cx, NAME, row().child(viewport))
        .description("Arrow keys move between notes.");
    let opened = row()
        .gap(4.0)
        .center_y()
        .child(text("Opened last").font(look::SMALL).color(p.muted))
        .child(
            el().key("opened")
                .role("status")
                .label(s.opened)
                .w(70.0)
                .child(text(s.opened).font(look::SMALL_STRONG).color(p.text)),
        );
    let disabled = match s.disabled {
        DisabledItems::Focusable => "takes focus and never opens",
        DisabledItems::Skipped => "is passed over",
    };
    look::page(
        p,
        "Spatial focus",
        &format!(
            "One Tab stop. An arrow goes to the nearest note on screen. Book venue is disabled: it {disabled}."
        ),
    )
    .child(row().child(look::stop::<SpatialFocusStory>(p, "before", "Before")))
    .child(row().child(board))
    .child(row().child(look::stop::<SpatialFocusStory>(p, "after", "After")))
    .child(
        look::readouts()
            .child(look::readout(p, "opens", "Opens", s.opens))
            .child(opened)
            .child(look::readout(
                p,
                "app-keys",
                "Keys that reached the app",
                s.app_keys,
            )),
    )
    .on_key(|s: &mut SpatialFocusStory, _: &KeyEvent, _: &mut Tx| {
        s.app_keys += 1;
        false
    })
}

/// Up, Down, Left and Right from each note, worked out by hand from the centers of the cards.
fn neighbors(name: &str, disabled: DisabledItems) -> ExpectedNeighbors {
    const NONE: &str = "";
    let skipped = disabled == DisabledItems::Skipped;
    let [up, down, left, right] = match (name, skipped) {
        ("Call Hollis", _) => ["Ship docs", "Review", "Review", "Ship docs"],
        ("Ship docs", false) => [NONE, "Book venue", "Call Hollis", "Book venue"],
        ("Ship docs", true) => [NONE, "Gym", "Call Hollis", NONE],
        ("Lunch", false) => ["Ship docs", "Gym", "Call Hollis", "Book venue"],
        ("Lunch", true) => ["Ship docs", "Gym", "Call Hollis", "Ship docs"],
        ("Book venue", _) => ["Ship docs", "Gym", "Lunch", NONE],
        ("Review", _) => ["Call Hollis", "Gym", NONE, "Gym"],
        ("Gym", false) => ["Ship docs", NONE, "Review", "Book venue"],
        ("Gym", true) => ["Ship docs", NONE, "Review", "Ship docs"],
        (other, _) => panic!("no note {other}"),
    }
    .map(|to| (to != NONE).then(|| to.to_owned()));
    ExpectedNeighbors {
        up,
        down,
        left,
        right,
    }
}

fn pattern(s: &SpatialFocusStory) -> Pattern {
    Pattern::SpatialFocus(Box::new(SpatialFocusPattern {
        group_key: "notes".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: (s.notes.iter())
            .map(|note| ExpectedSpatialItem {
                name: note.name.into(),
                role: "button".into(),
                enabled: note.enabled,
                neighbors: neighbors(note.name, s.disabled),
            })
            .collect(),
        disabled_items: match s.disabled {
            DisabledItems::Focusable => ExpectedDisabledItems::Focusable,
            DisabledItems::Skipped => ExpectedDisabledItems::Skipped,
        },
        presses_key: "opens".into(),
        pressed_key: "opened".into(),
        app_keys_key: "app-keys".into(),
    }))
}

const BOARD_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first note"),
    Step::key(Press::Right, "Right to Ship docs"),
    Step::key(Press::Down, "Down to Book venue, disabled: focus only"),
    Step::key(Press::Left, "Left to Lunch"),
    Step::key(Press::Down, "Down to Gym, which scrolls into view"),
    Step::key(Press::Left, "Left to Review"),
    Step::key(Press::Left, "Nothing further left: focus stays"),
    Step::key(Press::Enter, "Enter opens Review"),
    Step::key(Press::Up, "Up to Call Hollis"),
    Step::key(Press::End, "End goes to the last note in the app's order"),
    Step::key(Press::Tab, "Tab leaves the board"),
    Step::key(Press::Tab, "Shift Tab comes back to Gym").shift(),
];

const SKIPPED_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first note"),
    Step::key(Press::Right, "Right to Ship docs"),
    Step::key(
        Press::Right,
        "Only Book venue is further right: focus stays",
    ),
    Step::key(Press::Down, "Down passes Book venue and goes to Gym"),
];

pub static DEF: Def<SpatialFocusStory> = Def {
    path: "Navigation/Spatial focus",
    init,
    view,
    poll: None,
    size: (640.0, 480.0),
    widget: "notes",
    variants: &[
        Variant {
            name: "Board",
            apply: |_| {},
            start: "before",
            script: BOARD_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Disabled skipped",
            apply: |s| {
                s.disabled = DisabledItems::Skipped;
                s.focus = ui_behaviors::SpatialFocus::new().with_disabled_items(s.disabled);
            },
            start: "before",
            script: SKIPPED_KEYS,
            pattern: Some(pattern),
        },
    ],
};
