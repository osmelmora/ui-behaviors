use std::fmt::Display;
use std::ops::Range;

use rune::rune_json::Value as Json;
use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::{
    Combobox, ComboboxState, Dialog, Layer, RowHeight, Tooltip, Window, lens, window,
};
use ui_behaviors::combobox::{Combobox as Machine, Config, Value};
use ui_behaviors::popup::{CloseReason, Input};
use ui_behaviors::{Item, Overlays, RowKind};

use super::drive::{button, find, node, rect, states};
use super::{FRUIT, Fruit, GROUPED};

pub const WINDOW: Window<App> = window!(App => overlays);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Page,
    Dialog,
}

pub struct Town {
    pub id: u32,
    pub name: String,
    pub kind: RowKind,
}

impl Item for Town {
    type Key = u32;
    fn key(&self) -> u32 {
        self.id
    }
    fn label(&self) -> &str {
        &self.name
    }
    fn disabled(&self) -> bool {
        self.kind == RowKind::Choice && self.id % 10 == 3
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

pub const TOWNS: u32 = 600;
pub const TOWN_ROW: f32 = 24.0;
pub const TOWNS_IN_VIEW: usize = 5;

pub fn town_name(id: u32) -> String {
    format!("Town {id:03}")
}

pub fn grouped_towns() -> Vec<Town> {
    let mut rows = Vec::new();
    for block in 0..TOWNS / 100 {
        if block > 0 {
            let name = format!("Rule {block}");
            let kind = RowKind::Separator;
            rows.push(Town {
                id: 2000 + block,
                name,
                kind,
            });
        }
        let name = block_name(block);
        let kind = RowKind::GroupHeader;
        rows.push(Town {
            id: 1000 + block,
            name,
            kind,
        });
        for id in block * 100..(block + 1) * 100 {
            let (name, kind) = (town_name(id), RowKind::Choice);
            rows.push(Town { id, name, kind });
        }
    }
    rows
}

pub fn block_name(block: u32) -> String {
    format!("Block {block}")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rows {
    All,
    Virtual,
}

pub struct App {
    pub overlays: Overlays,
    pub towns: Vec<Town>,
    pub town: ComboboxState<u32>,
    pub town_rows: Rows,
    pub fruits: Vec<Fruit>,
    pub fruit: ComboboxState<&'static str>,
    pub cities: Vec<Fruit>,
    pub city: ComboboxState<&'static str>,
    pub place: Place,
    pub log: Vec<String>,
    pub town_log: Vec<String>,
    /// The town combobox's value each time its field submitted.
    pub town_submitted: Vec<String>,
    pub queries: Vec<String>,
    pub app_filters_by_prefix: bool,
    pub submits: usize,
    /// What the fruit field's `on_submit` adds to `submits`: 1, or a broken app's 0 or 2.
    pub submits_per_enter: usize,
    /// The fruit combobox's `on_change` submits on a chosen option, as vercel's
    /// `submitOnSelect`.
    pub submits_on_choice: bool,
    /// The fruit combobox's value each time its field submitted.
    pub submitted: Vec<String>,
    /// Typed text the fruit combobox's `on_change` replaces by `set_value`, and its
    /// replacement.
    pub expands: Option<(&'static str, &'static str)>,
    /// A broken app's fruit field submits "wrong payload" whatever it holds.
    pub submits_fixed_text: bool,
    /// A broken app's fruit `on_change` logs each typed value twice.
    pub reports_each_change_twice: bool,
    /// The fruit combobox's `on_query_change` sets the second text when the query is the first.
    pub query_change_sets: Option<(&'static str, &'static str)>,
    pub dialog_refuses_to_close: bool,
    pub outside: usize,
    pub kept_focus: usize,
    /// A control that keeps focus where it is, drawn over the page's combobox.
    pub covered: bool,
}

pub fn fruits() -> Vec<Fruit> {
    FRUIT.map(Fruit::from).into()
}

pub fn grouped_fruits() -> Vec<Fruit> {
    GROUPED.map(Fruit::from).into()
}

fn said<K: Display>(value: &Value<K>) -> String {
    match value {
        Value::Empty => "empty".to_owned(),
        Value::Option(key) => format!("option:{key}"),
        Value::Custom(text) => format!("custom:{text}"),
    }
}

pub fn fruit() -> Combobox<App, Vec<Fruit>> {
    Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .field(|_, field| {
            field.size(160.0, 24.0).on_submit(|s: &mut App, _| {
                s.submits += s.submits_per_enter;
                let value = match s.submits_fixed_text {
                    true => "custom:wrong payload".to_owned(),
                    false => said(&s.fruit.value().to_value()),
                };
                s.submitted.push(value);
            })
        })
        .surface(|_| col().w(200.0))
        .row(|_, option| text(option.label.to_string()).h(24.0))
        .trigger_button(|_, open| text(if open { "▴" } else { "▾" }).size(20.0, 24.0))
        .clear_button("Clear", |_| text("×").size(20.0, 24.0))
        .transition(Transition::none())
        .on_change(|s: &mut App, value, tx| {
            s.submits += usize::from(s.submits_on_choice && matches!(value, Value::Option(_)));
            let expanded = match (&value, s.expands) {
                (Value::Custom(text), Some((from, to))) if text == from => Some(to),
                _ => None,
            };
            if s.reports_each_change_twice && matches!(&value, Value::Custom(_)) {
                s.log.push(said(&value));
            }
            s.log.push(said(&value));
            if let Some(to) = expanded {
                let set = fruit().set_value(s, Value::Custom(to.to_owned()), tx);
                set.expect("free text takes any text");
            }
        })
        .on_values_change(|s: &mut App, values, _| {
            s.log.push(format!("values:{}", values.join(", ")))
        })
        .chips(|_| row().gap(4.0).h(24.0).instant_changes())
        .on_query_change(|s: &mut App, query, tx| {
            s.queries.push(query.to_owned());
            if let Some((from, to)) = s.query_change_sets
                && query == from
            {
                let set = fruit().set_value(s, Value::Custom(to.to_owned()), tx);
                set.expect("free text takes any text");
            }
            if s.app_filters_by_prefix {
                let query = query.to_lowercase();
                s.fruits = fruits();
                s.fruits
                    .retain(|fruit| fruit.name.to_lowercase().starts_with(&query));
            }
        })
}

fn bracketed(label: &str, matched: &[Range<usize>]) -> String {
    let mut drawn = String::new();
    let mut at = 0;
    for range in matched {
        drawn += &label[at..range.start];
        drawn += &format!("[{}]", &label[range.clone()]);
        at = range.end;
    }
    drawn + &label[at..]
}

pub fn drawn_options<S: 'static>(rt: &Runtime<S>, scope: &str) -> Vec<String> {
    let row = format!("{scope}/row/");
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting && e.key.as_deref().is_some_and(|key| key.starts_with(&row)))
        .map(|e| e.text.unwrap_or_default())
        .collect()
}

pub fn city() -> Combobox<App, Vec<Fruit>> {
    Combobox::new("city", WINDOW, lens!(App => cities, city))
        .field(|_, field| field.size(160.0, 24.0))
        .surface(|_| col().w(200.0))
        .row(|_, option| text(bracketed(&option.label, option.matched)).h(24.0))
        .transition(Transition::none())
        .on_change(|s: &mut App, value, _| s.log.push(format!("city {}", said(&value))))
}

pub fn town() -> Combobox<App, Vec<Town>> {
    Combobox::new("town", WINDOW, lens!(App => towns, town))
        .field(|_, field| {
            field.size(160.0, 24.0).on_submit(|s: &mut App, _| {
                s.submits += 1;
                let value = match s.town.value().to_value() {
                    Value::Option(id) => format!("option:{}", town_name(id)),
                    other => said(&other),
                };
                s.town_submitted.push(value);
            })
        })
        .surface(|_| col().w(200.0).max_h(TOWN_ROW * TOWNS_IN_VIEW as f32))
        .row(|_, option| text(option.label.to_string()).h(TOWN_ROW))
        .transition(Transition::none())
        .on_change(|s: &mut App, value, _| {
            s.town_log.push(match value {
                Value::Option(id) => format!("option:{}", town_name(id)),
                other => said(&other),
            })
        })
}

fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(300.0, 300.0))
        .dismissible(|s: &App| !s.dialog_refuses_to_close)
        .on_dismiss_refused(|s: &mut App, reason, _| s.log.push(format!("refused {reason:?}")))
}

fn fruit_control(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    fruit().view(s, cx, text("Fruit"), layer, |parts| {
        let field = row()
            .padding(6.0)
            .child(parts.label)
            .child(parts.field)
            .child(parts.trigger)
            .child(parts.clear);
        match parts.chips {
            Some(chips) => col().child(chips).child(field),
            None => field,
        }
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
    let keeps_focus = |key: String| {
        el().key(key)
            .role("button")
            .label(s.kept_focus.to_string())
            .size(120.0, 24.0)
            .keeps_text_selection()
            .on_press(|s: &mut App| s.kept_focus += 1)
    };
    let log = |key: String, lines: &[String]| {
        el().key(key)
            .role("status")
            .label(lines.join("\n"))
            .size(300.0, 24.0)
    };
    let hint = Tooltip::new(WINDOW)
        .content(|_| text("A hint"))
        .transition(Transition::none())
        .view_without_press(s, &mut layer, "hint", button("hint"));
    let control = match s.place {
        Place::Page if s.covered => el()
            .child(fruit_control(s, cx, &mut layer))
            .child(keeps_focus("cover".to_owned()).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))),
        Place::Page => fruit_control(s, cx, &mut layer),
        Place::Dialog => settings().view(s, cx, "Settings", &mut layer, |s, cx, inner| {
            let done = button(&inner.key("done")).on_press(|s: &mut App, tx: &mut Tx| {
                settings().dispatch(s, Input::Close(CloseReason::Programmatic), tx)
            });
            let outside = button(&inner.key("outside"))
                .label(s.outside.to_string())
                .on_press(|s: &mut App| s.outside += 1);
            col()
                .child(inner.title(text("Settings")))
                .child(done)
                .child(outside)
                .child(keeps_focus(inner.key("keeps-focus")))
                .child(button(&inner.key("before")))
                .child(fruit_control(s, cx, inner))
                .child(button(&inner.key("after")))
                .child(log(inner.key("log"), &s.log))
        }),
    };
    let city = city().view(s, cx, text("City"), &mut layer, |parts| {
        row().child(parts.label).child(parts.field)
    });
    let town = match s.town_rows {
        Rows::All => town(),
        Rows::Virtual => town().virtual_rows(RowHeight::fixed(TOWN_ROW).expect("a height")),
    };
    let town = town.view(s, cx, text("Town"), &mut layer, |parts| {
        row().child(parts.label).child(parts.field)
    });
    let page = col()
        .child(outside)
        .child(keeps_focus("keeps-focus".to_owned()))
        .child(button("before"))
        .child(control)
        .child(button("after"))
        .child(city)
        .child(town)
        .child(hint)
        .child(log("log".to_owned(), &s.log))
        .child(log("town-log".to_owned(), &s.town_log))
        .child(log("submits".to_owned(), &[s.submits.to_string()]))
        .child(log("submitted".to_owned(), &s.submitted))
        .child(log("town-submitted".to_owned(), &s.town_submitted));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

pub fn app(config: Config, value: Value<&'static str>) -> App {
    let fruits = fruits();
    let fruit = Machine::new(&fruits, value, config).expect("a value the rows hold");
    let cities: Vec<Fruit> = ["Lisbon", "London", "Lyon"]
        .map(|name| Fruit::from((name, true)))
        .into();
    let city = Machine::new(&cities, Value::Empty, Config::default()).expect("no value");
    let towns: Vec<Town> = (0..TOWNS)
        .map(|id| Town {
            id,
            name: town_name(id),
            kind: RowKind::Choice,
        })
        .collect();
    let town = Machine::new(&towns, Value::Empty, Config::default()).expect("no value");
    App {
        overlays: Overlays::new(),
        town: ComboboxState::new(town),
        towns,
        town_rows: Rows::Virtual,
        fruit: ComboboxState::new(fruit),
        fruits,
        city: ComboboxState::new(city),
        cities,
        place: Place::Page,
        log: Vec::new(),
        town_log: Vec::new(),
        town_submitted: Vec::new(),
        queries: Vec::new(),
        app_filters_by_prefix: false,
        submits: 0,
        submits_per_enter: 1,
        submits_on_choice: false,
        submitted: Vec::new(),
        expands: None,
        submits_fixed_text: false,
        reports_each_change_twice: false,
        query_change_sets: None,
        dialog_refuses_to_close: false,
        outside: 0,
        kept_focus: 0,
        covered: false,
    }
}

pub fn multiple_app(values: &[&'static str], max: Option<usize>) -> App {
    let mut app = app(Config::default(), Value::Empty);
    let fruit = Machine::multiple(&app.fruits, values.iter().copied(), max, Config::default());
    app.fruit = ComboboxState::new(fruit);
    app
}

/// The fruit combobox as an autocomplete: what is typed is the value.
pub fn free_text_app(text: &str, config: Config) -> App {
    let mut app = app(Config::default(), Value::Empty);
    app.fruit = ComboboxState::new(Machine::free_text(text, config));
    app
}

fn mounted(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (420.0, 460.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

pub fn runtime(app: App) -> Runtime<App> {
    let mut rt = mounted(app);
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[
                &|s, now, tx| fruit().poll(s, now, tx),
                &|s, now, tx| city().poll(s, now, tx),
                &|s, now, tx| town().poll(s, now, tx),
            ],
        )
    });
    rt
}

pub fn runtime_whose_poll_forgets_the_fruit_combobox(app: App) -> Runtime<App> {
    let mut rt = mounted(app);
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[&|s, now, tx| city().poll(s, now, tx), &|s, now, tx| {
                town().poll(s, now, tx)
            }],
        )
    });
    rt
}

#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub typed: String,
    pub selected: String,
}

impl PartialEq<&str> for Shown {
    fn eq(&self, typed: &&str) -> bool {
        *self == (*typed, "")
    }
}

impl PartialEq<(&str, &str)> for Shown {
    fn eq(&self, (typed, selected): &(&str, &str)) -> bool {
        self.typed == *typed && self.selected == *selected
    }
}

pub fn shown<S: 'static>(rt: &Runtime<S>, field: &str) -> Shown {
    let element = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(field) && !e.exiting)
        .unwrap_or_else(|| panic!("no field keyed {field}"));
    let text = element.text.unwrap_or_default();
    let (from, to) = match element.edit_range {
        Some([from, to]) if from != to => (from, to),
        _ => (text.len(), text.len()),
    };
    Shown {
        typed: text[..from].to_owned(),
        selected: text[from..to].to_owned(),
    }
}

pub fn caret_at_end<S: 'static>(rt: &Runtime<S>, field: &str) -> bool {
    let element = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(field) && !e.exiting)
        .unwrap_or_else(|| panic!("no field keyed {field}"));
    let end = element.text.unwrap_or_default().len();
    element.edit_range == Some([end, end])
}

fn collect<'a>(v: &'a Json, role: &str, out: &mut Vec<&'a Json>) {
    if v["role"] == role {
        out.push(v);
    }
    for child in v["children"].as_array().into_iter().flatten() {
        collect(child, role, out);
    }
}

pub fn options<S: 'static>(rt: &Runtime<S>, scope: &str) -> Vec<String> {
    let tree = rt.accessibility_json();
    let Some(list) = find(&tree, &format!("{scope}-popup")) else {
        return Vec::new();
    };
    let mut options = Vec::new();
    collect(list, "list-box-option", &mut options);
    options
        .into_iter()
        .map(|option| option["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

pub fn is_open<S: 'static>(rt: &Runtime<S>, scope: &str) -> bool {
    find(&rt.accessibility_json(), &format!("{scope}-popup")).is_some()
}

pub fn highlighted<S: 'static>(rt: &Runtime<S>, scope: &str) -> Option<String> {
    let key = node(rt, scope)["activeDescendant"].as_str()?.to_owned();
    let option = node(rt, &key);
    assert_eq!(option["role"], "list-box-option", "{key}");
    Some(option["name"].as_str().unwrap_or_default().to_owned())
}

pub fn selected<S: 'static>(rt: &Runtime<S>, scope: &str) -> Vec<String> {
    let tree = rt.accessibility_json();
    let Some(list) = find(&tree, &format!("{scope}-popup")) else {
        return Vec::new();
    };
    let mut options = Vec::new();
    collect(list, "list-box-option", &mut options);
    options
        .into_iter()
        .filter(|option| states(option).contains(&"selected"))
        .map(|option| option["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// What the window's announcer says now: its status node's name, minus the zero-width space
/// Rune ends every other announcement with.
pub fn announced<S: 'static>(rt: &Runtime<S>) -> String {
    let tree = rt.accessibility_json();
    let mut status = Vec::new();
    collect(&tree, "status", &mut status);
    let announcer = status
        .into_iter()
        .find(|node| node.get("key").is_none())
        .expect("the window's announcer");
    without_repeat_marker(announcer["name"].as_str().unwrap_or_default()).to_owned()
}

pub fn without_repeat_marker(announcement: &str) -> &str {
    announcement.trim_end_matches('\u{200B}')
}

pub fn press_at<S: 'static>(rt: &mut Runtime<S>, key: &str, dx: f32, dy: f32) {
    let r = rect(rt, key);
    let (x, y) = (r[0] + dx, r[1] + dy);
    rt.pointer_move(x, y);
    rt.frame(super::drive::FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(super::drive::FRAME);
    rt.frame(super::drive::FRAME);
}
