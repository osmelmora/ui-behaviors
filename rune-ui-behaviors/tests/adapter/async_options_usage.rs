use crate::common;

use std::time::Duration;

use common::Fruit;
use common::combobox::{announced, is_open, options};
use common::drive::*;
use rune::{Cx, El, Env, Key, Mods, Runtime, Transition, Tx, col, row, text};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, Select, Window, lens, window};
use ui_behaviors::async_options::{AsyncOptions, Config as Loads, Outcome, Page, Request, Status};
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};
use ui_behaviors::{Overlays, Select as SelectMachine};

const WINDOW: Window<App> = window!(App => overlays);

const FRUIT: [&str; 5] = ["Apple", "Apricot", "Banana", "Blueberry", "Cherry"];
const COUNTRIES: [&str; 5] = ["Argentina", "Australia", "Austria", "Belgium", "Brazil"];

const FAKE_SERVER_LATENCY: f64 = 0.3;

fn debounce() -> f64 {
    Loads::default().debounce.as_secs_f64()
}

type Options = AsyncOptions<Fruit, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Fruit,
    Country,
}

struct Pending {
    request: Request,
    target: Target,
    due: f64,
}

struct App {
    overlays: Overlays,
    fruits: Options,
    fruit: ComboboxState<&'static str>,
    countries: Options,
    country: SelectMachine<&'static str>,
    server_ignoring_aborts: Vec<Pending>,
    offline: bool,
    status_and_empty_messages: bool,
}

impl App {
    fn options(&mut self, target: Target) -> &mut Options {
        match target {
            Target::Fruit => &mut self.fruits,
            Target::Country => &mut self.countries,
        }
    }

    fn carry(&mut self, out: Outcome, target: Target, now: f64, tx: &mut Tx) -> bool {
        let Outcome {
            start,
            abort: _,
            changed,
        } = out;
        if let Some(request) = start {
            let due = now + FAKE_SERVER_LATENCY;
            self.server_ignoring_aborts.push(Pending {
                request,
                target,
                due,
            });
            tx.wake_at(due);
        }
        if let Some(at) = self.options(target).next_wake() {
            tx.wake_at(at);
        }
        changed
    }
}

fn matching(target: Target, query: &str) -> Vec<Fruit> {
    let names = match target {
        Target::Fruit => FRUIT,
        Target::Country => COUNTRIES,
    };
    let query = query.trim().to_lowercase();
    let found = names
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&query));
    found.map(|name| Fruit::from((name, true))).collect()
}

fn serve(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let (due, later) = std::mem::take(&mut s.server_ignoring_aborts)
        .into_iter()
        .partition::<Vec<_>, _>(|pending| now >= pending.due);
    s.server_ignoring_aborts = later;
    let mut changed = false;
    for Pending {
        request, target, ..
    } in due
    {
        let result = match s.offline {
            true => Err("offline".to_owned()),
            false => Ok(Page {
                items: matching(target, &request.query),
                has_more: false,
            }),
        };
        changed |= s.options(target).finish(request.id, result);
    }
    for target in [Target::Fruit, Target::Country] {
        let out = s.options(target).tick(now);
        changed |= s.carry(out, target, now, tx);
    }
    changed
}

fn fruit(status_and_empty_messages: bool) -> Combobox<App, Options> {
    let combobox = Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .field(|_, field| field.size(160.0, 24.0))
        .surface(|_| col().w(200.0))
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .transition(Transition::none())
        .on_query_change(|s: &mut App, query, tx| {
            let now = tx.clock();
            let out = s.fruits.set_query(query, false, now);
            s.carry(out, Target::Fruit, now, tx);
        })
        .status(|s: &App| s.fruits.status());
    if !status_and_empty_messages {
        return combobox;
    }
    combobox
        .status_message(|s: &App| {
            let words = match s.fruits.status() {
                Status::Loading => "Searching…".to_owned(),
                Status::Error => "Couldn't load fruit.".to_owned(),
                Status::Idle => format!("{} fruit", s.fruits.items().len()),
            };
            text(words).h(24.0)
        })
        .empty_message(|s: &App| {
            let words = match s.fruits.status() {
                Status::Loading => String::new(),
                _ => format!("No fruit matches “{}”.", s.fruits.query()),
            };
            text(words).h(24.0)
        })
}

fn country() -> Select<App, Options> {
    Select::new("country", WINDOW, lens!(App => countries, country))
        .surface(|_| col().w(200.0).min_h(24.0))
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .transition(Transition::none())
        .status(|s: &App| s.countries.status())
        .status_message(|s: &App| {
            let words = match s.countries.status() {
                Status::Loading => "Loading…".to_owned(),
                Status::Error => "Couldn't load countries.".to_owned(),
                Status::Idle => format!("{} shown", s.countries.items().len()),
            };
            text(words).h(24.0)
        })
        .empty_message(|s: &App| {
            let words = match s.countries.status() {
                Status::Loading => "",
                _ => "No countries.",
            };
            text(words).h(24.0)
        })
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let fruit =
        fruit(s.status_and_empty_messages).view(s, cx, text("Fruit"), &mut layer, |parts| {
            row().child(parts.label).child(parts.field)
        });
    let country = country().view(s, cx, "Country", &mut layer);
    let page = col().child(button("before")).child(fruit).child(country);
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()))
}

fn runtime(status_and_empty_messages: bool) -> Runtime<App> {
    let config = Config {
        filter: Filter::Off,
        ..Config::default()
    };
    let mut fruits = AsyncOptions::new("", Loads::default());
    let mut countries = AsyncOptions::new("", Loads::default());
    let server_ignoring_aborts = [
        (fruits.reload(), Target::Fruit),
        (countries.reload(), Target::Country),
    ]
    .into_iter()
    .map(|(out, target)| Pending {
        request: out.start.expect("the first load"),
        target,
        due: FAKE_SERVER_LATENCY,
    })
    .collect();
    let machine = Machine::new(&fruits, Value::Empty, config).expect("no value");
    let app = App {
        overlays: Overlays::new(),
        fruit: ComboboxState::new(machine),
        fruits,
        countries,
        country: SelectMachine::new(None),
        server_ignoring_aborts,
        offline: false,
        status_and_empty_messages,
    };
    let mut rt = Runtime::new(app, view, (420.0, 460.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[&serve, &|s, now, tx| {
                fruit(s.status_and_empty_messages).poll(s, now, tx)
            }],
        )
    });
    rt.frame(0.0);
    rt
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    for _ in 0..(seconds / FRAME).ceil() as usize {
        rt.frame(FRAME);
    }
}

fn until_loaded(rt: &mut Runtime<App>) {
    wait(rt, debounce() + FAKE_SERVER_LATENCY + 0.1);
}

fn ready(status_and_empty_messages: bool) -> Runtime<App> {
    let mut rt = runtime(status_and_empty_messages);
    wait(&mut rt, FAKE_SERVER_LATENCY + 0.1);
    focus(&mut rt, "fruit");
    rt
}

fn type_text(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        plain(rt, Key::Text(c.to_string()));
    }
}

#[derive(Debug, PartialEq)]
struct Message {
    role: String,
    name: String,
    polite: bool,
}

fn message(rt: &Runtime<App>, key: &str) -> Option<Message> {
    let tree = rt.accessibility_json();
    let node = find(&tree, key)?;
    Some(Message {
        role: node["role"].as_str().unwrap_or_default().to_owned(),
        name: node["name"].as_str().unwrap_or_default().to_owned(),
        polite: states(node).contains(&"live-polite"),
    })
}

fn reads(name: &str) -> Option<Message> {
    Some(Message {
        role: "status".to_owned(),
        name: name.to_owned(),
        polite: true,
    })
}

/// The announcer's words with their repeat marker, so words said again read as new.
fn announcer(rt: &Runtime<App>) -> String {
    let tree = rt.accessibility_json();
    let mut status = Vec::new();
    collect_status(&tree, &mut status);
    let announcer = status.into_iter().find(|node| node.get("key").is_none());
    let announcer = announcer.expect("the window's announcer");
    announcer["name"].as_str().unwrap_or_default().to_owned()
}

fn collect_status<'a>(node: &'a rune::rune_json::Value, out: &mut Vec<&'a rune::rune_json::Value>) {
    if node["role"] == "status" {
        out.push(node);
    }
    for child in node["children"].as_array().into_iter().flatten() {
        collect_status(child, out);
    }
}

fn busy(rt: &Runtime<App>, key: &str) -> Option<bool> {
    let tree = rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let list = nodes.find(|node| node.author_id() == Some(key))?;
    Some(list.is_busy())
}

fn server_asked(rt: &Runtime<App>) -> Vec<&str> {
    let pending = rt.state.server_ignoring_aborts.iter();
    let fruit = pending.filter(|pending| pending.target == Target::Fruit);
    fruit
        .map(|pending| pending.request.query.as_str())
        .collect()
}

fn in_the_list(rt: &Runtime<App>, list: &str, key: &str) -> bool {
    let tree = rt.accessibility_json();
    find(&tree, list).is_some_and(|list| find(list, key).is_some())
}

#[test]
fn typed_text_says_loading_and_keeps_the_rows_until_its_own_land() {
    let mut rt = ready(false);
    type_text(&mut rt, "b");
    assert!(is_open(&rt, "fruit"));
    assert_eq!(options(&rt, "fruit"), FRUIT, "the rows for no text stay");
    assert_eq!(announced(&rt), "Loading");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(announced(&rt), "2 results");
}

#[test]
fn rows_that_land_with_the_count_already_said_are_counted_again() {
    let mut rt = ready(false);
    type_text(&mut rt, "an");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana"]);
    assert_eq!(announced(&rt), "1 result");
    type_text(&mut rt, "a");
    assert_eq!(announced(&rt), "Loading");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana"]);
    assert_eq!(announced(&rt), "1 result");
}

#[test]
fn text_no_row_matches_says_no_results_once_its_rows_land() {
    let mut rt = ready(false);
    type_text(&mut rt, "zz");
    assert_eq!(announced(&rt), "Loading");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), Vec::<String>::new());
    assert_eq!(announced(&rt), "No results");
}

#[test]
fn a_failed_load_keeps_the_rows_and_says_their_count() {
    let mut rt = ready(false);
    rt.state.offline = true;
    type_text(&mut rt, "b");
    until_loaded(&mut rt);
    assert_eq!(rt.state.fruits.status(), Status::Error);
    assert_eq!(options(&rt, "fruit"), FRUIT);
    assert_eq!(announced(&rt), "5 results");
}

#[test]
fn a_result_for_replaced_text_never_shows() {
    let mut rt = ready(false);
    type_text(&mut rt, "b");
    wait(&mut rt, debounce() + 0.05);
    assert_eq!(server_asked(&rt), ["b"], "the load for b runs");
    type_text(&mut rt, "l");
    wait(&mut rt, FAKE_SERVER_LATENCY);
    assert_eq!(
        server_asked(&rt),
        ["bl"],
        "the load for b answered, refused"
    );
    assert_eq!(options(&rt, "fruit"), FRUIT);
    assert_eq!(announced(&rt), "Loading");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Blueberry"]);
    assert_eq!(announced(&rt), "1 result");
}

#[test]
fn the_status_message_reads_in_the_open_list_and_the_announcer_says_no_count() {
    let mut rt = ready(true);
    type_text(&mut rt, "b");
    assert!(in_the_list(&rt, "fruit-popup", "fruit/status"));
    assert_eq!(message(&rt, "fruit/status"), reads("Searching…"));
    assert_eq!(message(&rt, "fruit/empty"), None, "the old rows are listed");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(message(&rt, "fruit/status"), reads("2 fruit"));
    assert_eq!(announced(&rt), "", "the status message says it");
}

#[test]
fn the_empty_message_reads_while_no_row_is_listed() {
    let mut rt = ready(true);
    type_text(&mut rt, "zz");
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), Vec::<String>::new());
    assert!(in_the_list(&rt, "fruit-popup", "fruit/empty"));
    assert_eq!(message(&rt, "fruit/empty"), reads("No fruit matches “zz”."));
    assert_eq!(message(&rt, "fruit/status"), reads("0 fruit"));
    assert_eq!(announced(&rt), "", "the empty message says it");
    key(&mut rt, Key::Command('a'), Mods::default());
    plain(&mut rt, Key::Backspace);
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), FRUIT);
    assert_eq!(message(&rt, "fruit/empty"), None);
}

#[test]
fn a_failed_load_reads_in_the_status_message_and_a_reload_retries_it() {
    let mut rt = ready(true);
    rt.state.offline = true;
    type_text(&mut rt, "b");
    until_loaded(&mut rt);
    assert_eq!(message(&rt, "fruit/status"), reads("Couldn't load fruit."));
    assert_eq!(options(&rt, "fruit"), FRUIT, "the rows stay");
    rt.state.offline = false;
    rt.update(|s, tx| {
        let now = tx.clock();
        let out = s.fruits.reload();
        s.carry(out, Target::Fruit, now, tx);
    });
    rt.frame(FRAME);
    assert_eq!(message(&rt, "fruit/status"), reads("Searching…"));
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(message(&rt, "fruit/status"), reads("2 fruit"));
}

#[test]
fn a_select_open_before_its_options_land_reads_loading_then_lists_them() {
    let mut rt = runtime(false);
    click(&mut rt, "country");
    assert!(is_open(&rt, "country"));
    assert_eq!(options(&rt, "country"), Vec::<String>::new());
    assert!(in_the_list(&rt, "country-popup", "country/status"));
    assert_eq!(message(&rt, "country/status"), reads("Loading…"));
    assert_eq!(message(&rt, "country/empty"), reads(""));
    wait(&mut rt, FAKE_SERVER_LATENCY);
    assert_eq!(options(&rt, "country"), COUNTRIES);
    assert_eq!(message(&rt, "country/status"), reads("5 shown"));
    assert_eq!(message(&rt, "country/empty"), None);
}

#[test]
fn a_select_whose_load_failed_reads_the_failure_and_its_empty_message() {
    let mut rt = runtime(false);
    rt.state.offline = true;
    wait(&mut rt, FAKE_SERVER_LATENCY + 0.1);
    click(&mut rt, "country");
    assert_eq!(options(&rt, "country"), Vec::<String>::new());
    assert_eq!(
        message(&rt, "country/status"),
        reads("Couldn't load countries.")
    );
    assert_eq!(message(&rt, "country/empty"), reads("No countries."));
}

#[test]
fn typing_asks_the_server_once_it_pauses() {
    let mut rt = ready(false);
    let frames_short_of_the_pause = (debounce() / FRAME).round() as usize - 2;
    for c in ["b", "l", "u"] {
        type_text(&mut rt, c);
        for _ in 1..frames_short_of_the_pause {
            rt.frame(FRAME);
        }
        assert_eq!(server_asked(&rt), Vec::<&str>::new(), "after {c}");
    }
    wait(&mut rt, 3.0 * FRAME);
    assert_eq!(server_asked(&rt), ["blu"]);
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Blueberry"]);
}

#[test]
fn both_lists_read_busy_while_their_options_load() {
    let mut rt = runtime(true);
    click(&mut rt, "country");
    assert_eq!(busy(&rt, "country-popup"), Some(true));
    wait(&mut rt, FAKE_SERVER_LATENCY);
    assert_eq!(options(&rt, "country"), COUNTRIES);
    assert_eq!(busy(&rt, "country-popup"), Some(false));
    plain(&mut rt, Key::Escape);

    focus(&mut rt, "fruit");
    type_text(&mut rt, "b");
    assert_eq!(busy(&rt, "fruit-popup"), Some(true));
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(busy(&rt, "fruit-popup"), Some(false));
}

#[test]
fn rows_that_land_for_the_empty_field_say_no_count() {
    let mut rt = runtime(false);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    let before = announcer(&rt);
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), FRUIT);
    assert_eq!(announcer(&rt), before, "nothing said");
}

#[test]
fn emptying_the_field_says_no_count_when_its_rows_land() {
    let mut rt = ready(false);
    type_text(&mut rt, "b");
    until_loaded(&mut rt);
    let before = announcer(&rt);
    key(&mut rt, Key::Command('a'), Mods::default());
    plain(&mut rt, Key::Backspace);
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), FRUIT);
    assert_eq!(announcer(&rt), before, "nothing said");
}

#[test]
fn an_appended_page_says_no_count() {
    let mut rt = ready(false);
    type_text(&mut rt, "b");
    wait(&mut rt, debounce() + 2.0 * FRAME);
    rt.update(|s, _| {
        let pending = s.server_ignoring_aborts.remove(0);
        let banana = vec![Fruit::from(("Banana", true))];
        let first = Page {
            items: banana,
            has_more: true,
        };
        assert!(s.fruits.finish(pending.request.id, Ok(first)));
    });
    rt.frame(FRAME);
    assert_eq!(announced(&rt), "1 result");
    let before = announcer(&rt);
    rt.update(|s, tx| {
        let now = tx.clock();
        let out = s.fruits.load_more();
        s.carry(out, Target::Fruit, now, tx);
    });
    rt.frame(FRAME);
    let pending = rt.state.server_ignoring_aborts.remove(0);
    assert_eq!(pending.request.page, 1);
    rt.update(|s, _| {
        let blueberry = vec![Fruit::from(("Blueberry", true))];
        let last = Page {
            items: blueberry,
            has_more: false,
        };
        assert!(s.fruits.finish(pending.request.id, Ok(last)));
    });
    rt.frame(FRAME);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(announcer(&rt), before, "nothing said");
}

#[test]
fn a_reload_that_lands_says_no_count() {
    let mut rt = ready(false);
    rt.state.offline = true;
    type_text(&mut rt, "b");
    until_loaded(&mut rt);
    assert_eq!(announced(&rt), "5 results");
    rt.state.offline = false;
    let before = announcer(&rt);
    rt.update(|s, tx| {
        let now = tx.clock();
        let out = s.fruits.reload();
        s.carry(out, Target::Fruit, now, tx);
    });
    until_loaded(&mut rt);
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(announcer(&rt), before, "nothing said");
}

#[test]
fn text_javascripts_trim_leaves_empty_says_nothing() {
    let mut rt = ready(false);
    let before = announcer(&rt);
    type_text(&mut rt, "\u{FEFF}");
    assert!(is_open(&rt, "fruit"));
    until_loaded(&mut rt);
    assert_eq!(rt.state.fruits.query(), "\u{FEFF}", "its rows loaded");
    assert_eq!(announcer(&rt), before, "nothing said");
}

fn filtered_by_the_combobox() -> Combobox<App, Options> {
    Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .field(|_, field| field.size(160.0, 24.0))
        .surface(|_| col().w(200.0))
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .transition(Transition::none())
        .status(|s: &App| s.fruits.status())
}

#[test]
fn a_status_reader_says_the_count_of_rows_the_combobox_filters() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let fruit = filtered_by_the_combobox().view(s, cx, text("Fruit"), &mut layer, |parts| {
            row().child(parts.label).child(parts.field)
        });
        layer
            .mount(fruit)
            .unwrap_or_else(|error| text(error.to_string()))
    }
    let mut app = ready(false).state;
    let machine = Machine::new(&app.fruits, Value::Empty, Config::default()).expect("no value");
    app.fruit = ComboboxState::new(machine);
    let mut rt = Runtime::new(app, view, (420.0, 460.0), Env::default());
    rt.poll = Some(|s, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[&|s, now, tx| filtered_by_the_combobox().poll(s, now, tx)],
        )
    });
    rt.frame(0.0);
    focus(&mut rt, "fruit");
    type_text(&mut rt, "b");
    assert_eq!(options(&rt, "fruit"), ["Banana", "Blueberry"]);
    assert_eq!(announced(&rt), "2 results");
    type_text(&mut rt, "l");
    assert_eq!(options(&rt, "fruit"), ["Blueberry"]);
    assert_eq!(announced(&rt), "1 result");
}

#[test]
fn the_longest_pause_asks_rune_for_a_wake_it_can_schedule() {
    fn view(_: &Options, _: &mut Cx<Options>) -> El {
        col()
    }
    let longest = Loads {
        debounce: Duration::MAX,
        min_length: 0,
    };
    let mut rt = Runtime::new(
        AsyncOptions::new("", longest),
        view,
        (100.0, 100.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt.update(|options, tx| {
        let _ = options.set_query("a", false, tx.clock());
        let at = options.next_wake().expect("a wake for the pause");
        tx.wake_at(at);
    });
    rt.frame(FRAME);
    let at = rt.state.next_wake();
    assert!(at.is_some_and(|at| at > 1e9), "{at:?}");
}
