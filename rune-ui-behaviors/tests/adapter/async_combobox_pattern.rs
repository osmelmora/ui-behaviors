use crate::common;

use std::borrow::Cow;
use std::sync::LazyLock;
use std::time::Duration;

use common::drive::button;
use common::{FRUIT, Fruit};
use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    AsyncComboboxPattern, ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, Pattern,
    PatternError, PatternReport, check_pattern,
};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, RowHeight, Window, lens, window};
use ui_behaviors::async_options::{AsyncOptions, Config as Loads, Outcome, Page, Request, Status};
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};
use ui_behaviors::{Collection, Item, Overlays, RowKind};

const WINDOW: Window<App> = window!(App => overlays);

/// The loaded fruit, or the answer to a replaced load when the app lists one.
struct Loaded {
    options: AsyncOptions<Fruit, String>,
    replaced_answer: Option<Vec<Fruit>>,
}

impl Loaded {
    fn rows(&self) -> &[Fruit] {
        self.replaced_answer
            .as_deref()
            .unwrap_or(self.options.items())
    }
}

impl Collection for Loaded {
    type Key = &'static str;

    fn len(&self) -> usize {
        self.rows().len()
    }

    fn key(&self, index: usize) -> &'static str {
        self.rows()[index].key()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.rows()[index].label())
    }

    fn disabled(&self, index: usize) -> bool {
        self.rows()[index].disabled()
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.rows()[index].row_kind()
    }
}

struct Pending {
    request: Request,
    due: f64,
}

struct App {
    overlays: Overlays,
    fruits: Loaded,
    fruit: ComboboxState<&'static str>,
    server_ignoring_aborts: Vec<Pending>,
    answer: f64,
    messages: bool,
    virtual_rows: bool,
    /// The bug the checker must catch, as a load that checks no token has it: an answer to a
    /// replaced load that arrives while the current load runs lists until the current answer
    /// lands.
    lists_replaced_answers: bool,
    log: Vec<String>,
    outside: usize,
    kept: usize,
}

fn carry(s: &mut App, out: Outcome, now: f64, tx: &mut Tx) -> bool {
    if let Some(request) = out.start {
        let due = now + s.answer;
        s.server_ignoring_aborts.push(Pending { request, due });
    }
    for pending in &s.server_ignoring_aborts {
        tx.wake_at(pending.due);
    }
    if let Some(at) = s.fruits.options.next_wake() {
        tx.wake_at(at);
    }
    out.changed
}

static ONE_HUNDRED_MORE: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| (0..100).map(|id| &*format!("X-{id:03}-X").leak()).collect());

fn every_fruit(virtual_rows: bool) -> impl Iterator<Item = (&'static str, bool)> {
    let more = ONE_HUNDRED_MORE.iter().filter(move |_| virtual_rows);
    FRUIT.into_iter().chain(more.map(|name| (*name, true)))
}

fn matching(query: &str, virtual_rows: bool) -> Vec<Fruit> {
    let query = query.trim().to_lowercase();
    let found = every_fruit(virtual_rows).filter(|(name, _)| name.to_lowercase().contains(&query));
    found.map(Fruit::from).collect()
}

fn serve(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let (due, later) = std::mem::take(&mut s.server_ignoring_aborts)
        .into_iter()
        .partition::<Vec<_>, _>(|pending| now >= pending.due);
    s.server_ignoring_aborts = later;
    let mut changed = false;
    for Pending { request, .. } in due {
        let page = Page {
            items: matching(&request.query, s.virtual_rows),
            has_more: false,
        };
        let options = &s.fruits.options;
        let current_runs = options.status() == Status::Loading && options.next_wake().is_none();
        if s.fruits.options.finish(request.id, Ok(page)) {
            s.fruits.replaced_answer = None;
            changed = true;
        } else if s.lists_replaced_answers && current_runs {
            s.fruits.replaced_answer = Some(matching(&request.query, s.virtual_rows));
            changed = true;
        }
    }
    let out = s.fruits.options.tick(now);
    changed | carry(s, out, now, tx)
}

fn said(value: &Value<&'static str>) -> String {
    match value {
        Value::Empty => "empty".to_owned(),
        Value::Option(key) => format!("option:{key}"),
        Value::Custom(text) => format!("custom:{text}"),
    }
}

fn fruit(messages: bool, virtual_rows: bool) -> Combobox<App, Loaded> {
    let combobox = Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .field(|_, field| field.size(160.0, 24.0))
        .surface(move |_| match virtual_rows {
            true => col().w(200.0).max_h(120.0),
            false => col().w(200.0),
        })
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .trigger_button(|_, open| text(if open { "▴" } else { "▾" }).size(20.0, 24.0))
        .clear_button("Clear", |_| text("×").size(20.0, 24.0))
        .transition(Transition::none())
        .on_change(|s: &mut App, value, _: &mut Tx| s.log.push(said(&value)))
        .on_query_change(|s: &mut App, query, tx| {
            let now = tx.clock();
            let out = s.fruits.options.set_query(query, false, now);
            carry(s, out, now, tx);
        })
        .status(|s: &App| s.fruits.options.status());
    let combobox = match virtual_rows {
        true => combobox.virtual_rows(RowHeight::fixed(24.0).expect("a row height")),
        false => combobox,
    };
    if !messages {
        return combobox;
    }
    combobox
        .status_message(|s: &App| {
            text(match s.fruits.options.status() {
                Status::Loading => "Searching…".to_owned(),
                Status::Error => "Couldn't load fruit.".to_owned(),
                Status::Idle => format!("{} fruit", s.fruits.rows().len()),
            })
            .h(24.0)
        })
        .empty_message(|s: &App| {
            text(match s.fruits.options.status() {
                Status::Loading | Status::Error => String::new(),
                Status::Idle => format!("No fruit matches “{}”.", s.fruits.options.query()),
            })
            .h(24.0)
        })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let outside = el()
        .key("outside")
        .role("button")
        .label(s.outside.to_string())
        .size(120.0, 24.0)
        .on_press(|s: &mut App| s.outside += 1);
    let keeps_focus = el()
        .key("keeps-focus")
        .role("button")
        .label(s.kept.to_string())
        .size(120.0, 24.0)
        .keeps_text_selection()
        .on_press(|s: &mut App| s.kept += 1);
    let log = el()
        .key("log")
        .role("status")
        .label(s.log.join("\n"))
        .size(300.0, 24.0);
    let fruit = fruit(s.messages, s.virtual_rows).view(s, cx, text("Fruit"), &mut layer, |parts| {
        row()
            .child(parts.label)
            .child(parts.field)
            .child(parts.trigger)
            .child(parts.clear)
    });
    let page = col()
        .child(outside)
        .child(keeps_focus)
        .child(button("before"))
        .child(fruit)
        .child(button("after"))
        .child(log);
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

#[derive(Clone, Copy)]
struct Timing {
    pause: f64,
    answer: f64,
}

fn runtime(
    timing: Timing,
    messages: bool,
    lists_replaced_answers: bool,
    virtual_rows: bool,
) -> Runtime<App> {
    let loads = Loads {
        debounce: Duration::from_secs_f64(timing.pause),
        min_length: 0,
    };
    let mut options = AsyncOptions::new("", loads);
    let first = options.reload().start.expect("the first load");
    let fruits = Loaded {
        options,
        replaced_answer: None,
    };
    let config = Config {
        filter: Filter::Off,
        ..Config::default()
    };
    let machine = Machine::new(&fruits, Value::Empty, config).expect("no value to find");
    let app = App {
        overlays: Overlays::new(),
        fruits,
        fruit: ComboboxState::new(machine),
        server_ignoring_aborts: vec![Pending {
            request: first,
            due: timing.answer,
        }],
        answer: timing.answer,
        messages,
        virtual_rows,
        lists_replaced_answers,
        log: Vec::new(),
        outside: 0,
        kept: 0,
    };
    let mut rt = Runtime::new(app, view, (420.0, 460.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[&serve, &|s, now, tx| {
                fruit(s.messages, s.virtual_rows).poll(s, now, tx)
            }],
        )
    });
    rt.frame(0.0);
    rt
}

fn case(text: &str, listed: &[&str], announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.to_owned(),
        listed: listed.iter().map(|name| (*name).to_owned()).collect(),
        announcement: announcement.map(str::to_owned),
    }
}

fn pattern(timing: Timing, messages: bool) -> Pattern {
    let said = |count: &'static str| (!messages).then_some(count);
    let combobox = ComboboxPattern {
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
        options: FRUIT
            .map(|(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .into(),
        allow_custom_value: false,
        auto_highlight: false,
        filtering: vec![
            case("b", &["Banana", "Blueberry"], said("2 results")),
            case("an", &["Banana"], said("1 result")),
            case("AP", &["Apple", "Apricot"], said("2 results")),
            case("e", &["Apple", "Blueberry", "Cherry"], said("3 results")),
            case("rr", &["Blueberry", "Cherry"], said("2 results")),
            case("ch", &["Cherry"], said("1 result")),
            case("che", &["Cherry"], said("1 result")),
        ],
        no_match: "zz".into(),
        inline: None,
        virtual_rows: false,
        page_down_from_first: "Cherry".into(),
        multiple: None,
        free_text: None,
    };
    Pattern::AsyncCombobox(Box::new(AsyncComboboxPattern {
        combobox,
        pause: timing.pause,
        answer: timing.answer,
        status_key: messages.then(|| "fruit/status".into()),
        empty_key: messages.then(|| "fruit/empty".into()),
    }))
}

fn check(
    timing: Timing,
    messages: bool,
    lists_replaced_answers: bool,
) -> Result<PatternReport, PatternError> {
    let mut rt = runtime(timing, messages, lists_replaced_answers, false);
    check_pattern(&mut rt, pattern(timing, messages))
}

fn passes(timing: Timing) {
    for messages in [true, false] {
        let passed = check(timing, messages, false);
        assert!(passed.is_ok(), "messages {messages}: {passed:?}");
    }
}

fn passes_unless_it_lists_a_replaced_answer(timing: Timing) {
    passes(timing);
    for messages in [true, false] {
        let listed = check(timing, messages, true);
        let step = match &listed {
            Err(PatternError::Assertion { step, .. }) => step.as_str(),
            _ => "",
        };
        assert!(
            step.starts_with("type \"an\" while the load for its first part runs"),
            "messages {messages}: {listed:?}"
        );
    }
}

#[test]
fn loads_timed_as_the_gallerys_pass_unless_a_replaced_answer_lists() {
    passes_unless_it_lists_a_replaced_answer(Timing {
        pause: 0.2,
        answer: 0.3,
    });
}

#[test]
fn loads_with_no_pause_pass_unless_a_replaced_answer_lists() {
    passes_unless_it_lists_a_replaced_answer(Timing {
        pause: 0.0,
        answer: 0.3,
    });
}

/// A replaced answer arrives while the next load still waits for its pause, so the fixture's
/// bug never shows.
#[test]
fn loads_that_answer_within_a_frame_pass() {
    passes(Timing {
        pause: 0.005,
        answer: 0.005,
    });
}

#[test]
fn a_virtual_list_of_loaded_options_passes() {
    let timing = Timing {
        pause: 0.2,
        answer: 0.3,
    };
    for messages in [true, false] {
        let mut rt = runtime(timing, messages, false, true);
        let Pattern::AsyncCombobox(mut p) = pattern(timing, messages) else {
            unreachable!("an async combobox pattern")
        };
        p.combobox.virtual_rows = true;
        p.combobox.options = every_fruit(true)
            .map(|(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .collect();
        let passed = check_pattern(&mut rt, Pattern::AsyncCombobox(p));
        assert!(passed.is_ok(), "messages {messages}: {passed:?}");
    }
}

#[test]
fn a_fixture_whose_cases_are_one_character_long_fails_as_a_fixture() {
    let timing = Timing {
        pause: 0.0,
        answer: 0.3,
    };
    let mut rt = runtime(timing, true, true, false);
    let Pattern::AsyncCombobox(mut p) = pattern(timing, true) else {
        unreachable!("an async combobox pattern")
    };
    p.combobox
        .filtering
        .retain(|case| case.text.chars().count() == 1);
    let failed = check_pattern(&mut rt, Pattern::AsyncCombobox(p));
    let step = match &failed {
        Err(PatternError::Assertion { step, .. }) => step.as_str(),
        _ => "",
    };
    assert_eq!(
        step, "fixture: a filtering case of two characters or more",
        "{failed:?}"
    );
}
