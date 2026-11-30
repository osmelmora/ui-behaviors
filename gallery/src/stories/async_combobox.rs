use rune::{Cx, El, Transition, Tx, row, text};
use rune_ui_behaviors::testing::{
    AsyncComboboxPattern, ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, Pattern,
};
use rune_ui_behaviors::{Combobox, ComboboxState, Layer, Window, lens, window};
use ui_behaviors::async_options::{AsyncOptions, Config as Loads, Outcome, Page, Request, Status};
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};
use ui_behaviors::{Overlays, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Fruit {
    name: &'static str,
    enabled: bool,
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
        RowKind::Choice
    }
}

const FRUIT: [(&str, bool); 5] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
];

const FAKE_SERVER_LATENCY: f64 = 0.3;

struct Pending {
    request: Request,
    due: f64,
}

pub struct AsyncComboboxStory {
    overlays: Overlays,
    fruits: AsyncOptions<Fruit, String>,
    fruit: ComboboxState<&'static str>,
    server_ignoring_aborts: Vec<Pending>,
    offline: bool,
    status_and_empty_messages: bool,
    log: Vec<String>,
    outside: usize,
    kept: usize,
    slot: Slot,
}

staged!(AsyncComboboxStory);

const WINDOW: Window<AsyncComboboxStory> = window!(AsyncComboboxStory => overlays);

fn init() -> AsyncComboboxStory {
    let mut fruits = AsyncOptions::new("", Loads::default());
    let first = fruits.reload().start.expect("the first load");
    let config = Config {
        filter: Filter::Off,
        ..Config::default()
    };
    let machine = Machine::new(&fruits, Value::Empty, config).expect("no value to find");
    AsyncComboboxStory {
        overlays: Overlays::new(),
        fruit: ComboboxState::new(machine),
        fruits,
        server_ignoring_aborts: vec![Pending {
            request: first,
            due: FAKE_SERVER_LATENCY,
        }],
        offline: false,
        status_and_empty_messages: true,
        log: Vec::new(),
        outside: 0,
        kept: 0,
        slot: Slot::default(),
    }
}

fn carry(s: &mut AsyncComboboxStory, out: Outcome, now: f64, tx: &mut Tx) -> bool {
    let Outcome {
        start,
        abort: _,
        changed,
    } = out;
    if let Some(request) = start {
        let due = now + FAKE_SERVER_LATENCY;
        s.server_ignoring_aborts.push(Pending { request, due });
    }
    ask_for_wakes(s, tx);
    changed
}

fn ask_for_wakes(s: &AsyncComboboxStory, tx: &mut Tx) {
    for pending in &s.server_ignoring_aborts {
        tx.wake_at(pending.due);
    }
    if let Some(at) = s.fruits.next_wake() {
        tx.wake_at(at);
    }
}

fn answer(query: &str, offline: bool) -> Result<Page<Fruit>, String> {
    if offline {
        return Err("offline".to_owned());
    }
    let query = query.trim().to_lowercase();
    let found = FRUIT
        .into_iter()
        .filter(|(name, _)| name.to_lowercase().contains(&query));
    let items = found
        .map(|(name, enabled)| Fruit { name, enabled })
        .collect();
    Ok(Page {
        items,
        has_more: false,
    })
}

fn serve(s: &mut AsyncComboboxStory, now: f64, tx: &mut Tx) -> bool {
    let (due, later) = std::mem::take(&mut s.server_ignoring_aborts)
        .into_iter()
        .partition::<Vec<_>, _>(|pending| now >= pending.due);
    s.server_ignoring_aborts = later;
    let mut changed = false;
    for Pending { request, .. } in due {
        let result = answer(&request.query, s.offline);
        changed |= s.fruits.finish(request.id, result);
    }
    let out = s.fruits.tick(now);
    changed | carry(s, out, now, tx)
}

fn said(value: &Value<&'static str>) -> String {
    match value {
        Value::Empty => "empty".to_owned(),
        Value::Option(key) => format!("option:{key}"),
        Value::Custom(text) => format!("custom:{text}"),
    }
}

fn message(words: String) -> El {
    text(words).font(look::BODY).px(8.0).h(look::CONTROL)
}

fn shared_by_poll_and_view(
    status_and_empty_messages: bool,
) -> Combobox<AsyncComboboxStory, AsyncOptions<Fruit, String>> {
    let combobox = Combobox::new("fruit", WINDOW, lens!(AsyncComboboxStory => fruits, fruit))
        .transition(Transition::none())
        .on_change(|s: &mut AsyncComboboxStory, value, _: &mut Tx| s.log.push(said(&value)))
        .on_query_change(|s: &mut AsyncComboboxStory, query, tx| {
            let now = tx.clock();
            let out = s.fruits.set_query(query, false, now);
            carry(s, out, now, tx);
        })
        .status(|s: &AsyncComboboxStory| s.fruits.status());
    if !status_and_empty_messages {
        return combobox;
    }
    combobox
        .status_message(|s: &AsyncComboboxStory| {
            message(match s.fruits.status() {
                Status::Loading => "Searching…".to_owned(),
                Status::Error => "Couldn't load fruit.".to_owned(),
                Status::Idle => format!("{} fruit", s.fruits.items().len()),
            })
        })
        .empty_message(|s: &AsyncComboboxStory| {
            message(match s.fruits.status() {
                Status::Loading | Status::Error => String::new(),
                Status::Idle => format!("No fruit matches “{}”.", s.fruits.query().trim()),
            })
        })
}

fn fruit(
    s: &AsyncComboboxStory,
    p: Pal,
) -> Combobox<AsyncComboboxStory, AsyncOptions<Fruit, String>> {
    shared_by_poll_and_view(s.status_and_empty_messages)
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
        .row(move |_, r| look::any_row(p, r.kind, &r.label, r.selected, r.active, r.disabled))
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

fn poll(s: &mut AsyncComboboxStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(
        s,
        now,
        tx,
        &[&serve, &|s, now, tx| {
            shared_by_poll_and_view(s.status_and_empty_messages).poll(s, now, tx)
        }],
    )
}

fn retry(s: &mut AsyncComboboxStory, tx: &mut Tx) {
    let out = s.fruits.reload();
    carry(s, out, tx.clock(), tx);
}

fn view(s: &AsyncComboboxStory, cx: &mut Cx<AsyncComboboxStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let control = fruit(s, p).view(s, cx, look::label(p, "Fruit"), &mut layer, |parts| {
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
        .on_press(|s: &mut AsyncComboboxStory| s.kept += 1);
    let offline = look::button(p, if s.offline { "Go online" } else { "Go offline" })
        .w(140.0)
        .key("offline")
        .role("button")
        .focusable(true)
        .on_press(|s: &mut AsyncComboboxStory| s.offline = !s.offline);
    let retry = look::button(p, "Retry")
        .w(100.0)
        .key("retry")
        .role("button")
        .focusable(true)
        .on_press_tx(retry);
    let lines: Vec<&str> = s.log.iter().map(String::as_str).collect();
    let page = look::page(p, "Async combobox", "A fake server searches the fruit as you type: the list keeps its options while the next ones load, and says Searching…, the count, no match or a failure. Go offline to make the next search fail, and Retry to search again for the text the list filters by.")
        .child(
            row()
                .gap(10.0)
                .child(look::outside(p, s.outside, |s: &mut AsyncComboboxStory| s.outside += 1))
                .child(kept)
                .child(offline)
                .child(retry),
        )
        .child(row().child(look::stop::<AsyncComboboxStory>(p, "before", "Before")))
        .child(control)
        .child(row().child(look::stop::<AsyncComboboxStory>(p, "after", "After")))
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

fn pattern(s: &AsyncComboboxStory) -> Pattern {
    let messages = s.status_and_empty_messages;
    let said = |count: &'static str| (!messages).then_some(count);
    let options = FRUIT.map(|(name, enabled)| ExpectedOption {
        name: name.into(),
        enabled,
        group: None,
    });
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
        options: options.into(),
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
        ranks_across_groups: false,
        page_down_from_first: "Cherry".into(),
    };
    Pattern::AsyncCombobox(Box::new(AsyncComboboxPattern {
        combobox,
        pause: Loads::default().debounce.as_secs_f64(),
        answer: FAKE_SERVER_LATENCY,
        status_key: messages.then(|| "fruit/status".into()),
        empty_key: messages.then(|| "fruit/empty".into()),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(
        Press::Text("b"),
        "Typing b searches, and the list keeps its fruit meanwhile",
    ),
    Step::key(Press::Text("l"), "bl narrows the search to one"),
    Step::key(
        Press::Text("x"),
        "blx matches nothing, and the list says so",
    ),
    Step::key(Press::Backspace, "Backspace searches for bl again"),
    Step::key(Press::Down, "Down highlights the match"),
    Step::key(Press::Enter, "Enter commits it and closes"),
];

pub static DEF: Def<AsyncComboboxStory> = Def {
    path: "Inputs/Async combobox",
    init,
    view,
    poll: Some(poll),
    size: (720.0, 520.0),
    widget: "fruit/box",
    variants: &[
        Variant {
            name: "Search",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Without messages",
            apply: |s| s.status_and_empty_messages = false,
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
    ],
};

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods, Runtime};

    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    fn tap(rt: &mut Runtime<AsyncComboboxStory>, key: &str) {
        let element = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key));
        let [x, y, w, h] = element.expect("a keyed element").rect;
        rt.pointer_down(x + w * 0.5, y + h * 0.5);
        rt.pointer_up(x + w * 0.5, y + h * 0.5);
        rt.frame(FRAME);
    }

    fn wait(rt: &mut Runtime<AsyncComboboxStory>, seconds: f64) {
        for _ in 0..(seconds / FRAME).ceil() as usize {
            rt.frame(FRAME);
        }
    }

    fn status(rt: &Runtime<AsyncComboboxStory>) -> Option<String> {
        let mut elements = rt.elements().into_iter();
        let status = elements.find(|e| e.key.as_deref() == Some("fruit/status"));
        status.and_then(|e| e.text)
    }

    #[test]
    fn the_first_answer_asks_for_a_wake() {
        let rt = DEF.runtime(0);
        assert_eq!(rt.wake_deadline(), Some(FAKE_SERVER_LATENCY));
    }

    fn press(rt: &mut Runtime<AsyncComboboxStory>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        rt.frame(FRAME);
        rt.frame(FRAME);
    }

    fn type_text(rt: &mut Runtime<AsyncComboboxStory>, text: &str) {
        press(rt, Key::Text(text.into()), Mods::default());
    }

    fn focused(rt: &Runtime<AsyncComboboxStory>) -> Option<String> {
        let mut elements = rt.elements().into_iter();
        elements.find(|e| e.focused).and_then(|e| e.key)
    }

    fn tab_to(rt: &mut Runtime<AsyncComboboxStory>, key: &str, mods: Mods) {
        for _ in 0..8 {
            press(rt, Key::Tab, mods);
            if focused(rt).as_deref() == Some(key) {
                return;
            }
        }
        panic!("Tab never reached {key}");
    }

    fn empty_message(rt: &Runtime<AsyncComboboxStory>) -> Option<String> {
        let mut elements = rt.elements().into_iter();
        let empty = elements.find(|e| e.key.as_deref() == Some("fruit/empty"));
        empty.and_then(|e| e.text)
    }

    #[test]
    fn retry_searches_again_for_the_text_the_list_filters_by() {
        let mut rt = DEF.runtime(0);
        wait(&mut rt, 0.8);
        tap(&mut rt, "offline");
        tap(&mut rt, "fruit");
        type_text(&mut rt, "b");
        wait(&mut rt, 0.8);
        assert_eq!(status(&rt).as_deref(), Some("Couldn't load fruit."));
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(
            rt.state.fruit.filter_query(),
            "",
            "Escape emptied the field"
        );
        assert_eq!(rt.state.fruits.query(), "", "the app heard it");
        tap(&mut rt, "offline");
        tap(&mut rt, "retry");
        wait(&mut rt, 0.8);
        tap(&mut rt, "fruit/trigger");
        assert_eq!(rt.state.fruits.query(), rt.state.fruit.filter_query());
        assert_eq!(status(&rt).as_deref(), Some("5 fruit"));
    }

    #[test]
    fn the_keyboard_goes_offline_and_retries() {
        let mut rt = DEF.runtime(0);
        rt.set_full_keyboard_access(true);
        wait(&mut rt, 0.8);
        let forward = Mods::default();
        let back = Mods {
            shift: true,
            ..Mods::default()
        };
        tab_to(&mut rt, "offline", forward);
        type_text(&mut rt, " ");
        assert!(rt.state.offline);
        tab_to(&mut rt, "fruit", forward);
        type_text(&mut rt, "b");
        wait(&mut rt, 0.8);
        assert_eq!(status(&rt).as_deref(), Some("Couldn't load fruit."));
        tab_to(&mut rt, "offline", back);
        type_text(&mut rt, " ");
        assert!(!rt.state.offline);
        wait(&mut rt, 0.8);
        assert_eq!(rt.state.fruits.status(), Status::Idle);
        tab_to(&mut rt, "retry", forward);
        type_text(&mut rt, " ");
        assert_eq!(rt.state.fruits.status(), Status::Loading);
        wait(&mut rt, 0.8);
        tab_to(&mut rt, "fruit", forward);
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(rt.state.fruits.query(), rt.state.fruit.filter_query());
        assert_eq!(status(&rt).as_deref(), Some("5 fruit"));
    }

    #[test]
    fn a_failed_search_says_only_that_it_failed() {
        let mut rt = DEF.runtime(0);
        wait(&mut rt, 0.8);
        tap(&mut rt, "fruit");
        type_text(&mut rt, "zz");
        wait(&mut rt, 0.8);
        assert!(rt.state.fruits.items().is_empty());
        assert_eq!(
            empty_message(&rt).as_deref(),
            Some("No fruit matches “zz”.")
        );
        tap(&mut rt, "offline");
        tap(&mut rt, "fruit");
        type_text(&mut rt, "b");
        wait(&mut rt, 0.8);
        assert!(rt.state.fruits.items().is_empty());
        assert_eq!(status(&rt).as_deref(), Some("Couldn't load fruit."));
        assert_eq!(empty_message(&rt).as_deref().unwrap_or_default(), "");
    }
}
