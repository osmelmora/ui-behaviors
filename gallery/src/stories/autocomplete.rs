//! Inputs/Autocomplete: a search box that suggests, vercel's autocomplete. What is typed is the
//! value, a suggestion only fills it in, and Enter with nothing highlighted searches.

use rune::{Cx, El, Transition, Tx, row, text};
use rune_ui_behaviors::testing::{
    ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, FreeTextCase, InlineCase, Pattern,
};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Suggestion(&'static str);

impl ui_behaviors::Item for Suggestion {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

const SUGGESTIONS: [&str; 5] = [
    "Apple pie",
    "Banana bread",
    "Blueberry muffin",
    "Cherry tart",
    "Lemon cake",
];

pub struct AutocompleteStory {
    overlays: Overlays,
    suggestions: Vec<Suggestion>,
    search: ComboboxState<&'static str>,
    config: Config,
    log: Vec<String>,
    searches: Vec<String>,
    outside: usize,
    kept: usize,
    slot: Slot,
}

staged!(AutocompleteStory);

const WINDOW: Window<AutocompleteStory> = window!(AutocompleteStory => overlays);

const SEARCH: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

fn with(config: Config) -> AutocompleteStory {
    AutocompleteStory {
        overlays: Overlays::new(),
        suggestions: SUGGESTIONS.map(Suggestion).into(),
        search: ComboboxState::new(Machine::free_text("", config)),
        config,
        log: Vec::new(),
        searches: Vec::new(),
        outside: 0,
        kept: 0,
        slot: Slot::default(),
    }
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
fn wiring() -> Combobox<AutocompleteStory, Vec<Suggestion>> {
    Combobox::new(
        "search",
        WINDOW,
        lens!(AutocompleteStory => suggestions, search),
    )
    .transition(Transition::none())
    .on_change(|s: &mut AutocompleteStory, value, _: &mut Tx| s.log.push(said(&value)))
}

fn search(p: Pal) -> Combobox<AutocompleteStory, Vec<Suggestion>> {
    wiring()
        .field(move |_, field| {
            look::field(p, field)
                .w(220.0)
                .on_submit(|s: &mut AutocompleteStory, _| {
                    let searched = match s.search.value().to_value() {
                        Value::Empty => String::new(),
                        Value::Option(key) => key.to_owned(),
                        Value::Custom(text) => text,
                    };
                    s.searches.push(format!("{searched:?}"));
                })
        })
        .surface(move |_| look::surface(p).w(260.0))
        .row(move |_, r| look::marked_row(p, &r.label, r.matched, r.selected, r.active, r.disabled))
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
}

fn poll(s: &mut AutocompleteStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(s, now, tx, &[&|s, now, tx| wiring().poll(s, now, tx)])
}

fn view(s: &AutocompleteStory, cx: &mut Cx<AutocompleteStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let control = search(p).view(s, cx, look::label(p, "Search"), &mut layer, |parts| {
        row().gap(6.0).center_y().child(parts.label).child(
            row()
                .gap(2.0)
                .center_y()
                .child(parts.field)
                .child(parts.trigger)
                .child(parts.clear),
        )
    });
    let kept = look::button(p, &format!("Keeps focus, pressed {}", s.kept))
        .w(220.0)
        .key("keeps-focus")
        .role("button")
        .label(s.kept.to_string())
        .keeps_text_selection()
        .on_press(|s: &mut AutocompleteStory| s.kept += 1);
    let submits = text(format!("Searched {} times", s.searches.len()))
        .font(look::SMALL)
        .color(p.muted)
        .key("submits")
        .role("status")
        .label(s.searches.len().to_string());
    let lines: Vec<&str> = s.log.iter().map(String::as_str).collect();
    let searches: Vec<&str> = s.searches.iter().map(String::as_str).collect();
    let about = "What you type is the search, spaces and all. A suggestion fills it in, and Enter with nothing highlighted searches. Escape closes and keeps the text.";
    let page = look::page(p, "Autocomplete", about)
        .child(
            row()
                .gap(10.0)
                .child(look::outside(p, s.outside, |s: &mut AutocompleteStory| {
                    s.outside += 1
                }))
                .child(kept),
        )
        .child(row().child(look::stop::<AutocompleteStory>(p, "before", "Before")))
        .child(control)
        .child(row().child(look::stop::<AutocompleteStory>(p, "after", "After")))
        .child(look::log(p, "log", "Values", &lines))
        .child(look::log(p, "searches", "Searches", &searches))
        .child(submits);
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

fn pattern(s: &AutocompleteStory) -> Pattern {
    Pattern::Combobox(Box::new(ComboboxPattern {
        fixture: ComboboxFixture {
            field_key: "search".into(),
            list_key: "search-popup".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "Search".into(),
            trigger_key: Some("search/trigger".into()),
            clear_key: Some("search/clear".into()),
            outside_key: "outside".into(),
            keeps_focus_key: "keeps-focus".into(),
            log_key: "log".into(),
            dialog: None,
        },
        options: (SUGGESTIONS.iter())
            .map(|name| ExpectedOption {
                name: (*name).into(),
                enabled: true,
                group: None,
            })
            .collect(),
        allow_custom_value: s.config.allow_custom_value,
        auto_highlight: s.config.auto_highlight,
        // Contains, ignoring case; a count is said only when it differs from the last one said.
        filtering: vec![
            case(
                "b",
                &["Banana bread", "Blueberry muffin"],
                Some("2 results"),
            ),
            case("an", &["Banana bread"], Some("1 result")),
            case(
                "e",
                &[
                    "Apple pie",
                    "Banana bread",
                    "Blueberry muffin",
                    "Cherry tart",
                    "Lemon cake",
                ],
                Some("5 results"),
            ),
            case("ca", &["Lemon cake"], Some("1 result")),
            case("cak", &["Lemon cake"], None),
        ],
        no_match: "zz".into(),
        inline: s.config.inline.then(|| InlineCase {
            typed: "b".into(),
            shown: "banana bread".into(),
            next: "l".into(),
            next_shown: "blueberry muffin".into(),
        }),
        virtual_rows: false,
        page_down_from_first: "Lemon cake".into(),
        multiple: None,
        free_text: Some(FreeTextCase {
            text: "berry ".into(),
            listed: vec!["Blueberry muffin".into()],
            submits_key: "submits".into(),
        }),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("b"), "Typing b suggests two bakes"),
    Step::key(Press::Text("l"), "bl narrows it to one"),
    Step::key(Press::Space, "A space is part of the search"),
    Step::key(
        Press::Enter,
        "Enter with nothing highlighted searches for it",
    ),
    Step::key(Press::Down, "Alt Down reopens on what the text matches").alt(),
    Step::key(Press::Escape, "Escape closes and keeps the text"),
    Step::key(Press::Down, "Down opens on the first suggestion"),
    Step::key(Press::Enter, "Enter fills it in and searches nothing"),
];

const INLINE: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("b"), "Typing b completes the first suggestion"),
    Step::key(Press::Text("l"), "bl completes the next"),
    Step::key(Press::Escape, "Escape drops the completion and keeps bl"),
    Step::key(Press::Text("u"), "blu completes again"),
    Step::key(Press::Right, "Right accepts the completion"),
    Step::key(Press::Enter, "Enter searches for it"),
];

pub static DEF: Def<AutocompleteStory> = Def {
    path: "Inputs/Autocomplete",
    init: || with(SEARCH),
    view,
    poll: Some(poll),
    size: (720.0, 520.0),
    widget: "search/box",
    variants: &[
        Variant {
            name: "Search",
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
                    ..SEARCH
                })
            },
            start: "before",
            script: INLINE,
            pattern: Some(pattern),
        },
    ],
};
