//! Inputs/Select: a select-only combobox whose list opens as a modal popup, through the layer.

use behaviors::{Item, Overlays};
use behaviors_rune::testing::{
    ExpectedOption, Pattern, PopupFixture, SelectPattern, TypeaheadStep,
};
use behaviors_rune::{Layer, Select, Window, lens, window};
use rune::{Cx, El, Transition, Tx, row, text};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Drink {
    name: &'static str,
    enabled: bool,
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
}

pub struct SelectStory {
    overlays: Overlays,
    drinks: Vec<Drink>,
    coffee: behaviors::Select<&'static str>,
    log: Vec<&'static str>,
    outside: usize,
    slot: Slot,
}

staged!(SelectStory);

const WINDOW: Window<SelectStory> = window!(SelectStory => overlays);

const DRINKS: [(&str, bool); 7] = [
    ("Americano", true),
    ("Cappuccino", true),
    ("Cortado", false),
    ("Espresso", true),
    ("Latte", true),
    ("Macchiato", true),
    ("Mocha", true),
];

fn init() -> SelectStory {
    SelectStory {
        overlays: Overlays::new(),
        drinks: DRINKS.map(|(name, enabled)| Drink { name, enabled }).into(),
        coffee: behaviors::Select::new(Some("Latte")),
        log: Vec::new(),
        outside: 0,
        slot: Slot::default(),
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
        .row(move |_, r| look::list_row(p, &r.label, r.selected, false, r.disabled))
        .highlight(look::highlight(p))
        .transition(Transition::none())
        .on_change(|s: &mut SelectStory, value, _: &mut Tx| s.log.push(value))
}

fn view(s: &SelectStory, cx: &mut Cx<SelectStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let select = coffee(p).view(s, cx, "Coffee", &mut layer);
    let page = look::page(p, "Select", "Enter, Space or an arrow opens the list. Typing on the closed trigger picks without opening. Cortado is sold out.")
        .child(row().child(look::outside(p, s.outside, |s: &mut SelectStory| s.outside += 1)))
        .child(row().child(look::stop::<SelectStory>(p, "before", "Before")))
        .child(row().gap(10.0).center_y().child(look::label(p, "Coffee")).child(select))
        .child(row().child(look::stop::<SelectStory>(p, "after", "After")))
        .child(look::log(p, "log", "Changes", &s.log));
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

fn pattern(s: &SelectStory) -> Pattern {
    Pattern::Select(SelectPattern {
        fixture: PopupFixture {
            trigger_key: "coffee".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "Coffee".into(),
            outside_key: "outside".into(),
            log_key: "log".into(),
        },
        options: s
            .drinks
            .iter()
            .map(|d| ExpectedOption {
                name: d.name.into(),
                enabled: d.enabled,
            })
            .collect(),
        value: s.coffee.value().map(|v| (*v).to_owned()),
        disabled: false,
        closed_typeahead: vec![
            typed("m", false, "Macchiato"),
            typed("m", false, "Mocha"),
            typed("e", true, "Espresso"),
            typed("a", true, "Americano"),
        ],
        open_typeahead: vec![
            typed("c", false, "Cappuccino"),
            typed("e", true, "Espresso"),
            typed("m", true, "Macchiato"),
            typed("m", false, "Mocha"),
        ],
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

pub static DEF: Def<SelectStory> = Def {
    path: "Inputs/Select",
    init,
    view,
    poll: Some(poll),
    size: (640.0, 480.0),
    widget: "coffee",
    variants: &[Variant {
        name: "Coffee",
        apply: |_| {},
        start: "before",
        script: SCRIPT,
        pattern,
    }],
};
