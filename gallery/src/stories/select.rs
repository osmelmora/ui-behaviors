//! Inputs/Select: a select-only combobox whose list opens as a modal popup, through the layer.

use rune::{Cx, El, Transition, Tx, row, text};
use rune_ui_behaviors::testing::{
    ExpectedOption, Pattern, PopupFixture, SelectPattern, TypeaheadStep,
};
use rune_ui_behaviors::{Layer, Select, Window, lens, window};
use ui_behaviors::{Item, Overlays, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Drink {
    pub(crate) name: &'static str,
    pub(crate) enabled: bool,
    kind: RowKind,
}

/// The drinks, as rows.
pub(crate) fn drinks() -> Vec<Drink> {
    DRINKS
        .map(|(name, enabled)| Drink {
            name,
            enabled,
            kind: RowKind::Choice,
        })
        .into()
}

const GROUPED: [(&str, bool, RowKind); 10] = [
    ("Espresso drinks", true, RowKind::GroupHeader),
    ("Americano", true, RowKind::Choice),
    ("Cortado", false, RowKind::Choice),
    ("Espresso", true, RowKind::Choice),
    ("Macchiato", true, RowKind::Choice),
    ("line", true, RowKind::Separator),
    ("Milk drinks", true, RowKind::GroupHeader),
    ("Cappuccino", true, RowKind::Choice),
    ("Latte", true, RowKind::Choice),
    ("Mocha", true, RowKind::Choice),
];

fn grouped() -> Vec<Drink> {
    GROUPED
        .map(|(name, enabled, kind)| Drink {
            name,
            enabled,
            kind,
        })
        .into()
}

impl Item for Drink {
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

pub struct SelectStory {
    overlays: Overlays,
    drinks: Vec<Drink>,
    coffee: ui_behaviors::Select<&'static str>,
    start: Start,
    log: Vec<String>,
    outside: usize,
    slot: Slot,
}

#[derive(Clone, Copy)]
enum Start {
    One(Option<&'static str>),
    Many(&'static [&'static str]),
}

staged!(SelectStory);

const WINDOW: Window<SelectStory> = window!(SelectStory => overlays);

pub(crate) const DRINKS: [(&str, bool); 7] = [
    ("Americano", true),
    ("Cappuccino", true),
    ("Cortado", false),
    ("Espresso", true),
    ("Latte", true),
    ("Macchiato", true),
    ("Mocha", true),
];

fn init() -> SelectStory {
    starting_on(Some("Latte"))
}

fn starting_on(value: Option<&'static str>) -> SelectStory {
    SelectStory {
        overlays: Overlays::new(),
        drinks: drinks(),
        coffee: ui_behaviors::Select::new(value),
        start: Start::One(value),
        log: Vec::new(),
        outside: 0,
        slot: Slot::default(),
    }
}

fn several(values: &'static [&'static str]) -> SelectStory {
    SelectStory {
        coffee: ui_behaviors::Select::multiple(values.iter().copied()),
        start: Start::Many(values),
        ..starting_on(None)
    }
}

fn poll(s: &mut SelectStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn coffee(p: Pal) -> Select<SelectStory, Vec<Drink>> {
    Select::new("coffee", WINDOW, lens!(SelectStory => drinks, coffee))
        .trigger(move |_, t| {
            look::trigger(p, t.value.as_deref().unwrap_or("Pick one"), t.open, 200.0)
        })
        .surface(move |_| look::surface(p).w(200.0))
        .group(|_| look::surface_group())
        .row(move |_, r| look::any_row(p, r.kind, &r.label, r.selected, false, r.disabled))
        .highlight(look::highlight(p))
        .transition(Transition::none())
        .on_change(|s: &mut SelectStory, value, _: &mut Tx| s.log.push(value.to_owned()))
        .on_values_change(|s: &mut SelectStory, values, _: &mut Tx| s.log.push(values.join(", ")))
}

fn view(s: &SelectStory, cx: &mut Cx<SelectStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let select = coffee(p).view(s, cx, "Coffee", &mut layer);
    let about = if s.coffee.is_multiple() {
        "Enter, Space or an arrow opens the list. Enter, Space or a press adds or removes a drink, and the list stays open. Cortado is sold out."
    } else {
        "Enter, Space or an arrow opens the list. Typing on the closed trigger picks without opening. Cortado is sold out."
    };
    let log: Vec<&str> = s.log.iter().map(String::as_str).collect();
    let page = look::page(p, "Select", about)
        .child(
            row().child(look::outside(p, s.outside, |s: &mut SelectStory| {
                s.outside += 1
            })),
        )
        .child(row().child(look::stop::<SelectStory>(p, "before", "Before")))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(look::label(p, "Coffee"))
                .child(select),
        )
        .child(row().child(look::stop::<SelectStory>(p, "after", "After")))
        .child(look::log(p, "log", "Changes", &log));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn typed(text: &str, after_pause: bool, expect: &str) -> TypeaheadStep {
    TypeaheadStep {
        text: text.into(),
        after_pause,
        expect: expect.into(),
    }
}

pub(crate) fn options(rows: &[Drink]) -> Vec<ExpectedOption> {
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

fn typeahead_passes_over_headers(s: &SelectStory) -> Pattern {
    let Pattern::Select(plain) = pattern(s) else {
        unreachable!("the select's pattern")
    };
    Pattern::Select(SelectPattern {
        closed_typeahead: vec![
            typed("m", false, "Mocha"),
            typed("m", false, "Macchiato"),
            typed("e", true, "Espresso"),
            typed("a", true, "Americano"),
        ],
        open_typeahead: vec![
            typed("c", false, "Cappuccino"),
            typed("e", true, "Espresso"),
            typed("m", true, "Macchiato"),
            typed("m", false, "Mocha"),
        ],
        ..plain
    })
}

fn pattern(s: &SelectStory) -> Pattern {
    let (value, multiple, closed_typeahead) = match s.start {
        Start::One(value) => (
            value.map(str::to_owned),
            None,
            vec![
                typed("m", false, "Macchiato"),
                typed("m", false, "Mocha"),
                typed("e", true, "Espresso"),
                typed("a", true, "Americano"),
            ],
        ),
        Start::Many(values) => (
            None,
            Some(values.iter().map(|&v| v.to_owned()).collect()),
            Vec::new(),
        ),
    };
    Pattern::Select(SelectPattern {
        fixture: PopupFixture {
            trigger_key: "coffee".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "Coffee".into(),
            outside_key: "outside".into(),
            log_key: "log".into(),
        },
        options: options(&s.drinks),
        value,
        multiple,
        disabled: false,
        closed_typeahead,
        open_typeahead: vec![
            typed("c", false, "Cappuccino"),
            typed("e", true, "Espresso"),
            typed("m", true, "Macchiato"),
            typed("m", false, "Mocha"),
        ],
        page_down_from_first: "Mocha".into(),
    })
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the trigger"),
    Step::key(Press::Enter, "Enter opens the list on the value"),
    Step::key(Press::Down, "Next option"),
    Step::key(Press::Down, "Next option"),
    Step::key(Press::Enter, "Enter chooses it and closes"),
    Step::key(Press::Space, "Space opens the list again"),
    Step::key(Press::Home, "Home goes to the first option"),
    Step::key(Press::Down, "Next option"),
    Step::key(Press::Down, "Down skips the sold out Cortado"),
    Step::key(Press::Escape, "Escape cancels, focus goes back"),
];

const GROUPED_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the trigger"),
    Step::key(
        Press::Enter,
        "Enter opens the list on Latte, under Milk drinks",
    ),
    Step::key(Press::Up, "Up to Cappuccino"),
    Step::key(
        Press::Up,
        "Up passes over the Milk drinks header and the line to Macchiato",
    ),
    Step::key(Press::Home, "Home goes to Americano, past the first header"),
    Step::key(Press::Down, "Down skips the sold out Cortado"),
    Step::key(
        Press::Enter,
        "Enter chooses Espresso; the trigger shows its own label",
    ),
];

const SOLD_OUT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the trigger, on a sold out value"),
    Step::key(Press::Enter, "Enter opens the list"),
    Step::key(Press::Down, "Down to the next option"),
    Step::key(Press::Enter, "Enter chooses it"),
    Step::key(
        Press::Text("a"),
        "Typing a on the closed trigger picks Americano",
    ),
];

const MULTIPLE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the trigger, which reads Mocha, Latte"),
    Step::key(
        Press::Enter,
        "Enter opens the list on Latte, the first enabled value in list order",
    ),
    Step::key(Press::Down, "Down to Macchiato"),
    Step::key(
        Press::Enter,
        "Enter adds Macchiato, and the list stays open",
    ),
    Step::key(Press::Up, "Up to Latte"),
    Step::key(Press::Space, "Space removes Latte"),
    Step::key(
        Press::Escape,
        "Escape closes; the trigger reads Mocha, Macchiato",
    ),
];

pub static DEF: Def<SelectStory> = Def {
    path: "Inputs/Select",
    init,
    view,
    poll: Some(poll),
    size: (640.0, 480.0),
    widget: "coffee",
    variants: &[
        Variant {
            name: "Coffee",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Sold out value",
            apply: |s| *s = starting_on(Some("Cortado")),
            start: "before",
            script: SOLD_OUT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Grouped",
            apply: |s| s.drinks = grouped(),
            start: "before",
            script: GROUPED_SCRIPT,
            pattern: Some(typeahead_passes_over_headers),
        },
        Variant {
            name: "Multiple",
            apply: |s| *s = several(&["Mocha", "Latte"]),
            start: "before",
            script: MULTIPLE_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
