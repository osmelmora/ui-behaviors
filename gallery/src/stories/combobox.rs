//! Inputs/Combobox: a text field and, while open, a non-modal list beside it that typing filters.
//! Focus stays in the field.

use rune::{Cx, El, Key, Transition, Tx, col, row, text};
use rune_ui_behaviors::testing::{
    ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, InlineCase, MultipleCombobox,
    Pattern,
};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, Window, lens, window};
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};
use ui_behaviors::{Overlays, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Fruit {
    name: &'static str,
    enabled: bool,
    kind: RowKind,
}

impl ui_behaviors::Item for Fruit {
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
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

const GROUPED: [(&str, bool, RowKind); 9] = [
    ("Pome fruit", true, RowKind::GroupHeader),
    ("Apple", true, RowKind::Choice),
    ("Quince", true, RowKind::Choice),
    ("Pear", false, RowKind::Choice),
    ("line", true, RowKind::Separator),
    ("Berries", true, RowKind::GroupHeader),
    ("Blueberry", true, RowKind::Choice),
    ("rule", true, RowKind::Separator),
    ("Banana", true, RowKind::Choice),
];

const FRUIT: [(&str, bool); 5] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
];

pub struct ComboboxStory {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: ComboboxState<&'static str>,
    config: Config,
    multiple: Option<Multiple>,
    log: Vec<String>,
    outside: usize,
    kept: usize,
    slot: Slot,
}

#[derive(Clone, Copy)]
struct Multiple {
    values_at_start: &'static [&'static str],
    max: Option<usize>,
}

staged!(ComboboxStory);

const WINDOW: Window<ComboboxStory> = window!(ComboboxStory => overlays);

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

fn with(config: Config) -> ComboboxStory {
    let fruits = FRUIT.map(|(name, enabled)| (name, enabled, RowKind::Choice));
    over(fruits.into(), config)
}

fn over(rows: Vec<(&'static str, bool, RowKind)>, config: Config) -> ComboboxStory {
    let fruits: Vec<Fruit> = rows
        .into_iter()
        .map(|(name, enabled, kind)| Fruit {
            name,
            enabled,
            kind,
        })
        .collect();
    let machine = Machine::new(&fruits, Value::Empty, config).expect("no value to find");
    ComboboxStory {
        overlays: Overlays::new(),
        fruit: ComboboxState::new(machine),
        fruits,
        config,
        multiple: None,
        log: Vec::new(),
        outside: 0,
        kept: 0,
        slot: Slot::default(),
    }
}

fn multiple_story(multiple: Multiple) -> ComboboxStory {
    let mut story = with(STRICT);
    let values = multiple.values_at_start.iter().copied();
    let machine = Machine::multiple(&story.fruits, values, multiple.max, STRICT);
    story.fruit = ComboboxState::new(machine);
    story.multiple = Some(multiple);
    story
}

/// How the log reads a value, as the pattern expects it.
fn said(value: &Value<&'static str>) -> String {
    match value {
        Value::Empty => "empty".to_owned(),
        Value::Option(key) => format!("option:{key}"),
        Value::Custom(text) => format!("custom:{text}"),
    }
}

/// The combobox's wiring without its look, for the poll.
fn wiring() -> Combobox<ComboboxStory, Vec<Fruit>> {
    Combobox::new("fruit", WINDOW, lens!(ComboboxStory => fruits, fruit))
        .transition(Transition::none())
        .on_change(|s: &mut ComboboxStory, value, _: &mut Tx| s.log.push(said(&value)))
        .on_values_change(|s: &mut ComboboxStory, values, _: &mut Tx| {
            s.log.push(format!("values:{}", values.join(", ")))
        })
}

fn fruit(p: Pal) -> Combobox<ComboboxStory, Vec<Fruit>> {
    wiring()
        .field(move |_, field| {
            field
                .w(200.0)
                .h(look::CONTROL)
                .px(8.0)
                .radius(look::RADIUS)
                .fill(p.sunken)
                .color(p.text)
                .focus_within_ring(2.0, 0.0, p.accent)
        })
        .surface(move |_| look::surface(p).w(240.0))
        .group(|_| look::surface_group())
        .row(move |_, r| match r.kind {
            RowKind::Choice => {
                look::marked_row(p, &r.label, r.matched, r.selected, r.active, r.disabled)
            }
            kind => look::any_row(p, kind, &r.label, r.selected, r.active, r.disabled),
        })
        .trigger_button(move |_, open| {
            row()
                .w(28.0)
                .h(look::CONTROL)
                .center()
                .radius(look::RADIUS)
                .hover(p.hover)
                .press(p.press)
                .child(
                    text(if open { "▴" } else { "▾" })
                        .font(look::BODY)
                        .color(p.muted),
                )
        })
        .clear_button("Clear", move |_| {
            row()
                .w(28.0)
                .h(look::CONTROL)
                .center()
                .radius(look::RADIUS)
                .hover(p.hover)
                .press(p.press)
                .child(text("×").font(look::STRONG).color(p.muted))
        })
        .chips(|_| row().gap(4.0).h(look::CONTROL).center_y())
        .chip(move |_, chip| {
            row()
                .h(26.0)
                .pl(8.0)
                .pr(2.0)
                .gap(2.0)
                .center_y()
                .radius(look::RADIUS)
                .fill(p.accent_soft)
                .focus_ring(2.0, 0.0, p.accent)
                .child(text(chip.label.to_owned()).font(look::BODY).color(p.text))
        })
        .chip_remove_button(
            |label| format!("Remove {label}"),
            move |_| {
                row()
                    .w(20.0)
                    .h(20.0)
                    .center()
                    .radius(look::RADIUS)
                    .hover(p.hover)
                    .press(p.press)
                    .child(text("×").font(look::BODY).color(p.muted))
            },
        )
}

fn poll(s: &mut ComboboxStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(s, now, tx, &[&|s, now, tx| wiring().poll(s, now, tx)])
}

fn view(s: &ComboboxStory, cx: &mut Cx<ComboboxStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let control = fruit(p).view(s, cx, look::label(p, "Fruit"), &mut layer, |parts| {
        let field = row().gap(6.0).center_y().child(parts.label).child(
            row()
                .gap(2.0)
                .center_y()
                .child(parts.field)
                .child(parts.trigger)
                .child(parts.clear),
        );
        match parts.chips {
            Some(chips) => col().gap(6.0).child(chips).child(field),
            None => field,
        }
    });
    let kept = look::button(p, &format!("Keeps focus, pressed {}", s.kept))
        .w(220.0)
        .key("keeps-focus")
        .role("button")
        .label(s.kept.to_string())
        .keeps_text_selection()
        .on_press(|s: &mut ComboboxStory| s.kept += 1);
    let lines: Vec<&str> = s.log.iter().map(String::as_str).collect();
    let about = match s.multiple {
        Some(_) => {
            "Enter or a press adds or removes a fruit, and the list stays open, up to three fruit. Left at the start of the field goes to the chips, and Backspace removes one. Apricot is out of season."
        }
        None => {
            "Typing filters the list and the window announces how many match. Down highlights, Enter commits, Escape closes and puts the text back. Apricot is out of season."
        }
    };
    let page = look::page(p, "Combobox", about)
        .child(
            row()
                .gap(10.0)
                .child(look::outside(p, s.outside, |s: &mut ComboboxStory| {
                    s.outside += 1
                }))
                .child(kept),
        )
        .child(row().child(look::stop::<ComboboxStory>(p, "before", "Before")))
        .child(control)
        .child(row().child(look::stop::<ComboboxStory>(p, "after", "After")))
        .child(look::log(p, "log", "Values", &lines));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn case(text: &str, listed: &[&str], announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.to_owned(),
        listed: listed.iter().map(|name| (*name).to_owned()).collect(),
        announcement: announcement.map(str::to_owned),
    }
}

fn options(rows: &[Fruit]) -> Vec<ExpectedOption> {
    let mut group = None;
    let mut options = Vec::new();
    for row in rows {
        match row.kind {
            RowKind::GroupHeader => group = Some(row.name.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => options.push(ExpectedOption {
                name: row.name.into(),
                enabled: row.enabled,
                group: group.clone(),
            }),
        }
    }
    options
}

fn filtering_passes_over_headers(s: &ComboboxStory) -> Pattern {
    let Pattern::Combobox(plain) = pattern(s) else {
        unreachable!("the combobox's pattern")
    };
    Pattern::Combobox(Box::new(ComboboxPattern {
        filtering: vec![
            case("b", &["Blueberry", "Banana"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case(
                "e",
                &["Apple", "Quince", "Pear", "Blueberry"],
                Some("4 results"),
            ),
            case("ear", &["Pear"], Some("1 result")),
            case("berr", &["Blueberry"], None),
            case("pome", &[], Some("No results")),
        ],
        page_down_from_first: "Banana".into(),
        ..*plain
    }))
}

fn fuzzy_ranks_within_groups(s: &ComboboxStory) -> Pattern {
    let Pattern::Combobox(plain) = pattern(s) else {
        unreachable!("the combobox's pattern")
    };
    Pattern::Combobox(Box::new(ComboboxPattern {
        filtering: vec![
            case("b", &["Banana", "Blueberry"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case("ue", &["Blueberry", "Quince"], Some("2 results")),
            case(
                "e",
                &["Pear", "Apple", "Quince", "Blueberry"],
                Some("4 results"),
            ),
            case("pe", &["Pear", "Apple"], Some("2 results")),
            case("berr", &["Blueberry"], Some("1 result")),
            case("berry", &["Blueberry"], None),
            case("pome", &[], Some("No results")),
        ],
        page_down_from_first: "Banana".into(),
        ..*plain
    }))
}

fn pattern(s: &ComboboxStory) -> Pattern {
    Pattern::Combobox(Box::new(ComboboxPattern {
        fixture: ComboboxFixture {
            field_key: "fruit".into(),
            list_key: "fruit-popup".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "Fruit".into(),
            trigger_key: Some("fruit/trigger".into()),
            clear_key: Some("fruit/clear".into()),
            outside_key: "outside".into(),
            keeps_focus_key: "keeps-focus".into(),
            log_key: "log".into(),
            dialog: None,
        },
        options: options(&s.fruits),
        allow_custom_value: s.config.allow_custom_value,
        auto_highlight: s.config.auto_highlight,
        // Contains, ignoring case; a count is said only when it differs from the last one said.
        filtering: vec![
            case("b", &["Banana", "Blueberry"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case("AP", &["Apple", "Apricot"], Some("2 results")),
            case("e", &["Apple", "Blueberry", "Cherry"], Some("3 results")),
            case("rr", &["Blueberry", "Cherry"], Some("2 results")),
            case("ch", &["Cherry"], Some("1 result")),
            case("che", &["Cherry"], None),
        ],
        no_match: "zz".into(),
        inline: s.config.inline.then(|| InlineCase {
            typed: "b".into(),
            shown: "banana".into(),
            next: "l".into(),
            next_shown: "blueberry".into(),
        }),
        virtual_rows: false,
        page_down_from_first: "Cherry".into(),
        multiple: s.multiple.map(|multiple| MultipleCombobox {
            values: (multiple.values_at_start.iter())
                .map(|value| (*value).to_owned())
                .collect(),
            max: multiple.max,
            chips_key: "fruit/chips".into(),
            remove_name: |name| format!("Remove {name}"),
            toward_chips: Key::Left,
        }),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("b"), "Typing b lists the b fruit"),
    Step::key(Press::Text("e"), "be narrows it to one"),
    Step::key(Press::Backspace, "Backspace widens it again"),
    Step::key(Press::Down, "Down highlights the first match"),
    Step::key(Press::Down, "Down to the next"),
    Step::key(Press::Enter, "Enter commits it and closes"),
    Step::key(Press::Down, "Alt Down opens the list without typing").alt(),
    Step::key(Press::Escape, "Escape closes it"),
];

const MULTIPLE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field, past the Cherry chip"),
    Step::key(Press::Text("b"), "Typing b lists Banana and Blueberry"),
    Step::key(Press::Down, "Down highlights Banana"),
    Step::key(
        Press::Enter,
        "Enter adds Banana, empties the text and leaves the list open",
    ),
    Step::key(Press::Down, "Down to Blueberry"),
    Step::key(
        Press::Enter,
        "Enter adds Blueberry, the third, so Apple reads disabled",
    ),
    Step::key(Press::Escape, "Escape closes"),
    Step::key(Press::Left, "Left goes to the last chip, Blueberry"),
    Step::key(Press::Left, "Left to Banana"),
    Step::key(
        Press::Backspace,
        "Backspace removes Banana, says so, and goes to Cherry",
    ),
    Step::key(Press::Right, "Right to Blueberry"),
    Step::key(Press::Right, "Right back to the field"),
    Step::key(
        Press::Backspace,
        "Backspace in the empty field removes Blueberry",
    ),
];

const INLINE: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("b"), "Typing b completes the first b fruit"),
    Step::key(Press::Text("l"), "bl completes the next"),
    Step::key(Press::Enter, "Enter commits the fruit the field spells"),
    Step::key(Press::Tab, "Tab leaves"),
];

const FUZZY_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(
        Press::Text("e"),
        "e ranks Pear, Apple and Quince within Pome fruit, each e in bold",
    ),
    Step::key(Press::Backspace, "Backspace lists every row again"),
    Step::key(
        Press::Text("b"),
        "b ranks Banana above the Berries group and drops the lines",
    ),
    Step::key(Press::Text("r"), "br marks the b and the first r after it"),
    Step::key(Press::Down, "Down highlights Blueberry"),
    Step::key(Press::Enter, "Enter commits it"),
];

const GROUPED_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Down, "Down opens on Apple, under Pome fruit"),
    Step::key(Press::Down, "Down to Quince"),
    Step::key(
        Press::Down,
        "Down passes over the disabled Pear, the line and Berries to Blueberry",
    ),
    Step::key(Press::Escape, "Escape closes"),
    Step::key(
        Press::Text("b"),
        "Typing b keeps Berries, and the rule before Banana",
    ),
    Step::key(Press::Text("e"), "be keeps only Blueberry and its header"),
    Step::key(Press::Down, "Down highlights it"),
    Step::key(Press::Enter, "Enter commits it"),
];

pub static DEF: Def<ComboboxStory> = Def {
    path: "Inputs/Combobox",
    init: || with(STRICT),
    view,
    poll: Some(poll),
    size: (720.0, 520.0),
    widget: "fruit/box",
    variants: &[
        Variant {
            name: "Strict",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Inline completion",
            apply: |s| {
                *s = with(Config {
                    inline: true,
                    ..STRICT
                })
            },
            start: "before",
            script: INLINE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Grouped",
            apply: |s| *s = over(GROUPED.into(), STRICT),
            start: "before",
            script: GROUPED_SCRIPT,
            pattern: Some(filtering_passes_over_headers),
        },
        Variant {
            name: "Fuzzy",
            apply: |s| {
                let fuzzy = Config {
                    filter: Filter::Fuzzy,
                    ..STRICT
                };
                *s = over(GROUPED.into(), fuzzy)
            },
            start: "before",
            script: FUZZY_SCRIPT,
            pattern: Some(fuzzy_ranks_within_groups),
        },
        Variant {
            name: "Multiple",
            apply: |s| {
                *s = multiple_story(Multiple {
                    values_at_start: &["Cherry"],
                    max: Some(3),
                })
            },
            start: "before",
            script: MULTIPLE_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
