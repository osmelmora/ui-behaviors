mod common;

use std::borrow::Cow;

use common::*;
use ui_behaviors::popup::{Change, CloseReason, Opener, OpeningKey, Popup};
use ui_behaviors::select::{Input, Outcome, ValueChange, format_labels};
use ui_behaviors::{Collection, Coverage, Effect, KeyName, ListTarget, Mods, Select};

const ALT: Mods = Mods { alt: true, ..PLAIN };

struct Lang {
    code: &'static str,
    name: &'static str,
}

struct Langs(Vec<Lang>);

const LANGS: [(&str, &str); 4] = [
    ("en", "English"),
    ("fr", "French"),
    ("de", "German"),
    ("ja", "Japanese"),
];

impl Collection for Langs {
    type Key = &'static str;
    fn len(&self) -> usize {
        self.0.len()
    }
    fn key(&self, index: usize) -> &'static str {
        self.0[index].code
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.0[index].name)
    }
}

fn langs() -> Langs {
    Langs(LANGS.map(|(code, name)| Lang { code, name }).into())
}

struct Multi {
    select: Select<&'static str>,
    popup: Popup,
}

impl Multi {
    fn new(values: &[&'static str]) -> Self {
        Multi {
            select: Select::multiple(values.iter().copied()),
            popup: Popup::new(Select::<&'static str>::policy()),
        }
    }

    fn values(&self) -> Vec<&'static str> {
        self.select.values().copied().collect()
    }

    fn apply<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        input: Input<&'static str>,
    ) -> Outcome<&'static str> {
        self.select.apply(rows, &mut self.popup, input)
    }

    fn trigger<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        key: KeyName<'_>,
        mods: Mods,
    ) -> Outcome<&'static str> {
        self.select
            .on_trigger_key(rows, &mut self.popup, &press(key, mods, 0.0))
    }

    fn list<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        key: KeyName<'_>,
        mods: Mods,
    ) -> Outcome<&'static str> {
        self.list_at(rows, key, mods, 0.0)
    }

    fn list_at<C: Collection<Key = &'static str> + ?Sized>(
        &mut self,
        rows: &C,
        key: KeyName<'_>,
        mods: Mods,
        now: f64,
    ) -> Outcome<&'static str> {
        self.select
            .on_popup_key(rows, &mut self.popup, &press(key, mods, now), PAGE)
    }

    fn active<C: Collection<Key = &'static str> + ?Sized>(&self, rows: &C) -> Option<&'static str> {
        self.select.active(rows, &self.popup).map(|i| rows.key(i))
    }

    fn open<C: Collection<Key = &'static str> + ?Sized>(&mut self, rows: &C) {
        let out = self.apply(rows, Input::Open(Opener::Press));
        assert!(self.popup.is_open(), "{out:?}");
    }
}

fn labels<C: Collection<Key = &'static str> + ?Sized>(
    m: &Multi,
    rows: &C,
) -> Vec<(&'static str, Option<String>)> {
    m.select
        .labels(rows)
        .into_iter()
        .map(|(key, label)| (*key, label.map(Cow::into_owned)))
        .collect()
}

#[test]
fn a_press_toggles_its_option_at_the_end_of_the_values_and_the_list_stays_open() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    m.open(&rows);
    let out = m.apply(&rows, Input::Choose("Cherry"));
    assert_eq!(
        (out.handled, out.value, out.popup),
        (true, ValueChange::User, None)
    );
    assert!(m.popup.is_open());
    let _ = m.apply(&rows, Input::Choose("Apple"));
    assert_eq!(m.values(), ["Cherry", "Apple"], "the order chosen");
    let out = m.apply(&rows, Input::Choose("Cherry"));
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(m.values(), ["Apple"]);
    assert!(m.popup.is_open());
}

#[test]
fn enter_and_space_toggle_the_highlighted_option_and_alt_up_closes_without_toggling() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    assert_eq!(
        m.active(&rows),
        Some("Apple"),
        "no value: the first enabled"
    );
    let out = m.list(&rows, KeyName::Enter, PLAIN);
    assert_eq!((out.value, out.popup), (ValueChange::User, None));
    let _ = m.list(&rows, KeyName::Down, PLAIN);
    assert_eq!(m.active(&rows), Some("Banana"), "Down skips Apricot");
    let _ = m.list(&rows, KeyName::Space, PLAIN);
    assert_eq!(m.values(), ["Apple", "Banana"]);
    assert_eq!(m.active(&rows), Some("Banana"), "the highlight stays");
    let _ = m.list(&rows, KeyName::Space, PLAIN);
    assert_eq!(m.values(), ["Apple"]);

    let out = m.list(&rows, KeyName::Up, ALT);
    assert_eq!(out.value, ValueChange::None);
    assert_eq!(
        out.popup,
        Some(Change::Closed {
            opened_by: Opener::Keyboard(OpeningKey::Down),
            reason: CloseReason::Selection,
        })
    );
    assert_eq!(m.values(), ["Apple"]);
}

#[test]
fn a_held_enter_toggles_once() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    let _ = m.list(&rows, KeyName::Enter, PLAIN);
    let held = ui_behaviors::KeyPress {
        repeat: true,
        ..press(KeyName::Enter, PLAIN, 0.0)
    };
    let out = m.select.on_popup_key(&rows, &mut m.popup, &held, PAGE);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(m.values(), ["Apple"]);
}

#[test]
fn a_press_moves_the_highlight_and_focus_to_the_option_it_toggles() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    assert_eq!(m.active(&rows), Some("Apple"));
    let out = m.apply(&rows, Input::Choose("Cherry"));
    assert_eq!(out.effects, focus_and_reveal("Cherry", false));
    assert_eq!(m.active(&rows), Some("Cherry"));
    let _ = m.list(&rows, KeyName::Enter, PLAIN);
    assert_eq!(
        m.values(),
        Vec::<&str>::new(),
        "Enter toggles the pressed option"
    );
}

#[test]
fn a_toggle_after_the_options_load_moves_focus_off_the_list_onto_its_option() {
    let (none, fruit) = (rows(""), rows(FRUIT));
    for by_keys in [false, true] {
        let mut m = Multi::new(&[]);
        let opened = m.apply(&none, Input::Open(Opener::Press));
        assert_eq!(
            opened.effects,
            [Effect::Focus {
                target: ListTarget::Owner,
                visible: false,
            }]
        );
        let out = if by_keys {
            m.list(&fruit, KeyName::Enter, PLAIN)
        } else {
            m.apply(&fruit, Input::Choose("Apple"))
        };
        assert_eq!(out.value, ValueChange::User);
        assert_eq!(
            out.effects,
            focus_and_reveal("Apple", by_keys),
            "by keys: {by_keys}"
        );
    }
}

#[test]
fn a_press_keeps_a_live_query_for_space_to_continue() {
    let rows = rows("Bus, Newark, New York, Rome");
    let mut m = Multi::new(&[]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    for letter in ["n", "e", "w"] {
        let _ = m.list(&rows, KeyName::Text(letter), PLAIN);
    }
    let _ = m.apply(&rows, Input::Choose("Rome"));
    let out = m.list(&rows, KeyName::Space, PLAIN);
    assert_eq!(out.value, ValueChange::None);
    assert_eq!(m.active(&rows), Some("New York"), "\"new \" matches");
    assert_eq!(m.values(), ["Rome"]);
}

fn focus_and_reveal(key: &'static str, visible: bool) -> Vec<Effect<ListTarget<&'static str>>> {
    let target = ListTarget::Item(key);
    vec![
        Effect::Focus {
            target: target.clone(),
            visible,
        },
        Effect::Reveal { target },
    ]
}

#[test]
fn space_continues_a_live_query_and_toggles_once_the_query_matches_nothing() {
    let rows = rows("Newark, New York, Rome");
    let mut m = Multi::new(&[]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    for letter in ["n", "e", "w"] {
        let _ = m.list(&rows, KeyName::Text(letter), PLAIN);
    }
    assert_eq!(m.active(&rows), Some("Newark"));
    let out = m.list(&rows, KeyName::Space, PLAIN);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(m.active(&rows), Some("New York"), "\"new \" matches");
    let out = m.list(&rows, KeyName::Space, PLAIN);
    assert_eq!(out.value, ValueChange::User, "\"new  \" matches nothing");
    assert_eq!(m.values(), ["New York"]);
    assert!(m.popup.is_open());
    let _ = m.list(&rows, KeyName::Text("r"), PLAIN);
    assert_eq!(m.active(&rows), Some("Rome"), "the query started over");
    let out = m.list_at(&rows, KeyName::Space, PLAIN, 1.5);
    assert_eq!(out.value, ValueChange::User, "the query expired");
    assert_eq!(m.values(), ["New York", "Rome"]);
}

#[test]
fn space_continues_a_live_query_in_a_single_select_too() {
    let rows = rows("Newark, New York, Rome");
    let mut one = Multi {
        select: Select::new(None),
        ..Multi::new(&[])
    };
    let _ = one.trigger(&rows, KeyName::Down, PLAIN);
    for letter in ["n", "e", "w"] {
        let _ = one.list(&rows, KeyName::Text(letter), PLAIN);
    }
    let out = one.list(&rows, KeyName::Space, PLAIN);
    assert_eq!((out.value, out.popup), (ValueChange::None, None));
    assert_eq!(one.active(&rows), Some("New York"));
    let out = one.list(&rows, KeyName::Space, PLAIN);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(one.select.value(), Some(&"New York"));
    assert!(!one.popup.is_open());
}

#[test]
fn an_index_past_the_last_row_holds_no_value_in_either_mode() {
    let mut fruit = rows("Apple, Banana");
    let selects = [Select::multiple(["Banana"]), Select::new(Some("Banana"))];
    for select in &selects {
        assert!(select.is_value(&fruit, 1));
    }
    fruit.pop();
    for select in &selects {
        assert!(!select.is_value(&fruit, 1), "{select:?}");
    }
}

#[test]
fn a_disabled_option_cannot_be_toggled_and_still_reads_as_a_value() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&["Apricot"]);
    assert!(m.select.is_value(&rows, 1));
    m.open(&rows);
    let out = m.apply(&rows, Input::Choose("Apricot"));
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(m.values(), ["Apricot"]);
    let read: Vec<bool> = (0..rows.len())
        .map(|i| m.select.is_value(&rows, i))
        .collect();
    assert_eq!(read, [false, true, false, false, false]);
}

#[test]
fn typing_on_the_closed_trigger_does_nothing() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&["Apple"]);
    let out = m.trigger(&rows, KeyName::Text("b"), PLAIN);
    assert_eq!((out.handled, out.value), (false, ValueChange::None));
    assert!(!m.popup.is_open());
    assert_eq!(m.values(), ["Apple"]);
}

#[test]
fn the_list_opens_on_the_first_enabled_option_in_row_order_that_holds_a_value() {
    let rows = rows(FRUIT);
    for (values, landing) in [
        (&["Cherry", "Banana"][..], "Banana"),
        (&["Apricot"][..], "Apple"),
        (&["Gone", "Blueberry"][..], "Blueberry"),
    ] {
        let mut m = Multi::new(values);
        let _ = m.trigger(&rows, KeyName::Down, PLAIN);
        assert_eq!(m.active(&rows), Some(landing), "{values:?}");
    }
    let mut m = Multi::new(&["Banana"]);
    let _ = m.trigger(&rows, KeyName::End, PLAIN);
    assert_eq!(m.active(&rows), Some("Cherry"), "End");
}

#[test]
fn labels_follow_the_values_and_outlive_their_rows() {
    let mut rows = langs();
    let mut m = Multi::new(&["ja", "en", "xx"]);
    assert_eq!(
        labels(&m, &rows),
        [
            ("ja", Some("Japanese".into())),
            ("en", Some("English".into())),
            ("xx", None),
        ],
        "the rows' labels, and none for a key never seen"
    );

    m.open(&rows);
    rows.0.retain(|lang| lang.code != "ja");
    rows.0[0].name = "Anglais";
    assert_eq!(
        labels(&m, &rows),
        [
            ("ja", Some("Japanese".into())),
            ("en", Some("Anglais".into())),
            ("xx", None),
        ],
        "a gone row's label from the open, a present row's label now"
    );

    let _ = m.apply(&rows, Input::Choose("de"));
    rows.0.retain(|lang| lang.code != "de");
    assert_eq!(
        labels(&m, &rows)[3],
        ("de", Some("German".into())),
        "from the toggle"
    );
}

#[test]
fn every_change_of_the_values_stores_the_label_of_each_value_whose_row_is_there() {
    for input in [Input::Choose("fr"), Input::ToggleAll] {
        let mut rows = langs();
        let mut m = Multi::new(&["en"]);
        m.open(&rows);
        rows.0[0].name = "Anglais";
        let _ = m.apply(&rows, input.clone());
        rows.0.retain(|lang| lang.code != "en");
        assert_eq!(
            labels(&m, &rows)[..2],
            [
                ("en", Some("Anglais".into())),
                ("fr", Some("French".into()))
            ],
            "{input:?}"
        );
    }
}

#[test]
fn a_label_goes_with_its_value() {
    let mut rows = langs();
    let mut m = Multi::new(&[]);
    m.open(&rows);
    let _ = m.apply(&rows, Input::Choose("fr"));
    let _ = m.apply(&rows, Input::Choose("fr"));
    let _ = m.apply(&rows, Input::SetValues(vec!["en"]));
    rows.0.retain(|lang| lang.code != "fr");
    let _ = m.apply(&rows, Input::SetValues(vec!["en", "fr"]));
    assert_eq!(
        labels(&m, &rows),
        [("en", Some("English".into())), ("fr", None)]
    );
}

#[test]
fn the_app_sets_any_keys_in_its_order_each_once() {
    let rows = langs();
    let mut m = Multi::new(&[]);
    let out = m.apply(&rows, Input::SetValues(vec!["ja", "xx", "en", "ja"]));
    assert_eq!((out.handled, out.value), (true, ValueChange::Programmatic));
    assert_eq!(m.values(), ["ja", "xx", "en"]);
    let again = m.apply(&rows, Input::SetValues(vec!["ja", "xx", "en"]));
    assert_eq!(again.value, ValueChange::None);
    let reordered = m.apply(&rows, Input::SetValues(vec!["en", "ja", "xx"]));
    assert_eq!(reordered.value, ValueChange::Programmatic, "a new order");
    let _ = m.apply(&rows, Input::SetValue(Some("fr")));
    assert_eq!(m.values(), ["fr"]);
    let _ = m.apply(&rows, Input::SetValues(Vec::new()));
    assert_eq!(m.values(), Vec::<&str>::new(), "the empty value");
    assert_eq!(m.select.value(), None);

    let mut single = Select::new(None);
    let mut closed = Popup::new(Select::<&'static str>::policy());
    let out = single.apply(&rows, &mut closed, Input::SetValues(vec!["fr", "en"]));
    assert_eq!(out.value, ValueChange::Programmatic);
    assert_eq!(
        single.value(),
        Some(&"fr"),
        "a single select takes the first"
    );
    assert_eq!(single.values().collect::<Vec<_>>(), [&"fr"]);
}

#[test]
fn setting_the_values_while_open_keeps_the_highlight() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&["Banana"]);
    let _ = m.trigger(&rows, KeyName::Down, PLAIN);
    let _ = m.list(&rows, KeyName::Down, PLAIN);
    assert_eq!(m.active(&rows), Some("Blueberry"));
    let out = m.apply(&rows, Input::SetValues(vec!["Apple"]));
    assert_eq!(
        (out.value, out.effects),
        (ValueChange::Programmatic, Vec::new())
    );
    assert_eq!(m.active(&rows), Some("Blueberry"));
}

#[test]
fn toggle_all_adds_every_enabled_option_in_row_order_then_removes_them() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&["Apricot", "Gone"]);
    assert_eq!(m.select.coverage(&rows), Some(Coverage::None));
    m.open(&rows);
    let _ = m.apply(&rows, Input::Choose("Banana"));
    assert_eq!(m.select.coverage(&rows), Some(Coverage::Partial));

    let out = m.apply(&rows, Input::ToggleAll);
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(
        m.values(),
        ["Apricot", "Gone", "Banana", "Apple", "Blueberry", "Cherry"]
    );
    assert_eq!(m.select.coverage(&rows), Some(Coverage::All));

    let _ = m.apply(&rows, Input::ToggleAll);
    assert_eq!(
        m.values(),
        ["Apricot", "Gone"],
        "a disabled row's value and a gone one stay"
    );
    assert_eq!(m.select.coverage(&rows), Some(Coverage::None));
}

#[test]
fn toggle_all_over_no_enabled_option_changes_nothing() {
    let rows = rows("!Apricot, #Stone fruit");
    let mut m = Multi::new(&[]);
    let out = m.apply(&rows, Input::ToggleAll);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(m.select.coverage(&rows), Some(Coverage::None));
}

#[test]
fn a_single_select_and_a_disabled_one_refuse_toggle_all() {
    let rows = rows(FRUIT);
    let mut single = Select::new(Some("Apple"));
    let mut popup = Popup::new(Select::<&'static str>::policy());
    let out = single.apply(&rows, &mut popup, Input::ToggleAll);
    assert_eq!((out.handled, out.value), (false, ValueChange::None));
    assert_eq!(single.coverage(&rows), None);

    let mut m = Multi::new(&[]);
    let _ = m.apply(&rows, Input::SetDisabled(true));
    let out = m.apply(&rows, Input::ToggleAll);
    assert!(!out.handled);
    assert_eq!(m.values(), Vec::<&str>::new());
}

#[test]
fn a_disabled_multiple_select_does_not_open() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    let _ = m.apply(&rows, Input::SetDisabled(true));
    let out = m.trigger(&rows, KeyName::Down, PLAIN);
    assert!(!out.handled);
    assert!(!m.popup.is_open());
}

#[test]
fn a_choice_while_closed_is_not_taken() {
    let rows = rows(FRUIT);
    let mut m = Multi::new(&[]);
    let out = m.apply(&rows, Input::Choose("Apple"));
    assert_eq!((out.handled, out.value), (false, ValueChange::None));
}

#[test]
fn labels_join_as_vercel_formats_them_in_english() {
    let three = ["Apple", "Banana", "Cherry"];
    assert_eq!(format_labels(&three, None), "Apple, Banana, Cherry");
    assert_eq!(format_labels(&[] as &[&str], None), "");
    assert_eq!(format_labels(&three, Some(1)), "Apple and 2 more");
    assert_eq!(format_labels(&three, Some(2)), "Apple, Banana, and 1 more");
    assert_eq!(format_labels(&three, Some(3)), "Apple, Banana, and Cherry");
    assert_eq!(format_labels(&three[..2], Some(2)), "Apple and Banana");
    assert_eq!(format_labels(&three[..1], Some(2)), "Apple");
    assert_eq!(format_labels(&three, Some(0)), "3 more");
    assert_eq!(format_labels(&[] as &[&str], Some(2)), "");
}
