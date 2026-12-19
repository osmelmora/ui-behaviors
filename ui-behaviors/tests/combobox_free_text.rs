mod common;

use std::time::Duration;

use common::{FRUIT, PAGE, PLAIN, Row, press, rows};
use ui_behaviors::Collection;
use ui_behaviors::async_options::{AsyncOptions, Config as LoadConfig, Page};
use ui_behaviors::combobox::{
    Action, Combobox, Config, EditKind, EditorWrite, Field, Filter, Input, ObservedEdit, Outcome,
    Value, ValueChange,
};
use ui_behaviors::popup::{self, CloseReason, OutsideTarget, Popup};
use ui_behaviors::{KeyName, KeyPress, Mods};

type Key = &'static str;

const ALT: Mods = Mods { alt: true, ..PLAIN };

const PLAIN_CONFIG: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};
const AUTO: Config = Config {
    auto_highlight: true,
    ..PLAIN_CONFIG
};
const INLINE: Config = Config {
    inline: true,
    ..PLAIN_CONFIG
};

fn custom(text: &str) -> Value<Key> {
    Value::Custom(text.to_owned())
}

/// A free-text combobox over the fruit, and the field and the app around it.
struct Bench {
    rows: Vec<Row>,
    combobox: Combobox<Key>,
    popup: Popup,
    /// The field's whole text.
    field: String,
    /// The bytes at the end of the field's text that are a selected completion.
    completion: usize,
    /// Every value an app's `on_change` hears: each outcome that says the user changed it.
    heard: Vec<Value<Key>>,
}

impl Bench {
    fn new(text: &str, config: Config) -> Self {
        let combobox = Combobox::free_text(text, config);
        Bench {
            rows: rows(FRUIT),
            field: combobox.query().to_owned(),
            combobox,
            popup: Popup::new(Combobox::<Key>::policy()),
            completion: 0,
            heard: Vec::new(),
        }
    }

    fn apply(&mut self, input: Input<'_, Key>) -> Outcome<Key> {
        let out = self.combobox.apply(&self.rows, &mut self.popup, input);
        self.observe(&out);
        out
    }

    fn observe(&mut self, out: &Outcome<Key>) {
        match &out.editor {
            Some(EditorWrite::Committed(text)) => {
                self.field = text.clone();
                self.completion = 0;
            }
            Some(EditorWrite::Draft { typed, suffix }) => {
                self.field = format!("{typed}{suffix}");
                self.completion = suffix.len();
            }
            None => {}
        }
        if out.value == ValueChange::User {
            self.heard.push(self.combobox.value().to_value());
        }
    }

    /// The user leaves `text` in the field, the caret at its end. Returns what the edit did,
    /// before the poll that follows it.
    fn edit(&mut self, text: &str, kind: EditKind) -> Outcome<Key> {
        self.field = text.to_owned();
        self.completion = 0;
        let session = self.popup.session();
        let edited = self.apply(Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind,
        }));
        let _ = self.poll(true);
        edited
    }

    fn typed(&mut self, text: &str) -> Outcome<Key> {
        self.edit(text, EditKind::Insertion)
    }

    fn deleted(&mut self, text: &str) -> Outcome<Key> {
        self.edit(text, EditKind::Deletion)
    }

    fn poll(&mut self, active: bool) -> Outcome<Key> {
        let caret = (self.completion == 0).then_some(self.field.len());
        self.apply(Input::Synchronize(Field {
            active,
            caret,
            composing: false,
        }))
    }

    fn key(&mut self, name: KeyName<'static>) -> Outcome<Key> {
        self.key_with(name, PLAIN)
    }

    fn key_with(&mut self, name: KeyName<'static>, mods: Mods) -> Outcome<Key> {
        self.apply(Input::Key {
            press: press(name, mods, 0.0),
            composing: false,
            page: PAGE,
        })
    }

    fn act(&mut self, action: Action<Key>) -> Outcome<Key> {
        self.apply(Input::Action(action))
    }

    fn closed_by(&mut self, reason: CloseReason) {
        let closed = self.popup.apply(popup::Input::Close(reason));
        assert!(closed.is_some(), "the policy lets {reason:?} close it");
        let _ = self.poll(false);
    }

    fn set(&mut self, value: Value<Key>) -> Outcome<Key> {
        let out = self
            .combobox
            .set_value(&self.rows, &self.popup, value)
            .expect("free text takes any text");
        self.observe(&out);
        out
    }

    fn listed(&self) -> Vec<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len())
            .map(|i| self.rows[view.source_index(i)].label)
            .collect()
    }

    fn highlighted(&self) -> Option<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        view.highlighted().map(|i| *view.key(i))
    }

    fn selected(&self) -> Option<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        view.selected().map(|i| *view.key(i))
    }

    fn value(&self) -> Value<Key> {
        self.combobox.value().to_value()
    }

    fn open(&self) -> bool {
        self.popup.is_open()
    }

    /// What the field shows: the text before the selected completion, and the completion.
    fn shown(&self) -> (&str, &str) {
        self.field.split_at(self.field.len() - self.completion)
    }
}

#[test]
fn a_free_text_combobox_starts_with_its_text_as_the_value() {
    let combobox = Combobox::<Key>::free_text("two words ", PLAIN_CONFIG);
    assert!(combobox.takes_free_text());
    assert_eq!(combobox.value().to_value(), custom("two words "));
    assert_eq!(combobox.query(), "two words ");
    let empty = Combobox::<Key>::free_text("", PLAIN_CONFIG);
    assert_eq!(empty.value().to_value(), Value::Empty);

    let rows = rows(FRUIT);
    let custom_config = Config {
        allow_custom_value: true,
        ..PLAIN_CONFIG
    };
    for config in [PLAIN_CONFIG, custom_config] {
        let other = Combobox::new(&rows, Value::Empty, config).expect("no value");
        assert!(!other.takes_free_text());
    }
    let multiple = Combobox::multiple(&rows, [], None, PLAIN_CONFIG);
    assert!(!multiple.takes_free_text());

    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.set(custom("any text"));
    assert_eq!(
        bench.value(),
        custom("any text"),
        "allow_custom_value is not read"
    );
}

#[test]
fn every_edit_is_the_users_value_spaces_and_all() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let out = bench.typed(" red");
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(bench.value(), custom(" red"));
    assert!(bench.open(), "typing opens the list");
    let _ = bench.typed(" red apple ");
    assert_eq!(bench.value(), custom(" red apple "));
    let out = bench.deleted("");
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(bench.value(), Value::Empty);
    let out = bench.deleted("");
    assert_eq!(
        out.value,
        ValueChange::None,
        "an edit that leaves the text as it was changes nothing"
    );
    assert_eq!(
        bench.heard,
        [custom(" red"), custom(" red apple "), Value::Empty]
    );
}

#[test]
fn text_that_spells_an_options_label_stays_text() {
    for text in ["Banana", "banana", " Banana ", "Apricot"] {
        let mut bench = Bench::new("", PLAIN_CONFIG);
        let _ = bench.typed(text);
        assert_eq!(
            bench.selected(),
            None,
            "{text:?}: no option holds the value"
        );
        let out = bench.key(KeyName::Enter);
        assert!(!out.handled, "{text:?}: Enter goes on to the field");
        assert!(!bench.open());
        assert_eq!(bench.value(), custom(text), "{text:?} stays text");
        assert_eq!(bench.field, text);
        assert_eq!(bench.heard, [custom(text)]);
    }
}

#[test]
fn enter_with_nothing_highlighted_closes_the_list_and_leaves_the_key_to_the_field() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("zz top");
    assert!(bench.open());
    assert_eq!(bench.highlighted(), None);
    let out = bench.key(KeyName::Enter);
    assert!(!out.handled, "the host's field submits it");
    assert!(out.popup.is_some(), "and the list closes");
    assert!(!bench.open());
    assert_eq!(
        out.value,
        ValueChange::None,
        "the text was the value already"
    );
    assert_eq!(out.editor, None, "the field keeps its text and caret");
    assert_eq!(bench.value(), custom("zz top"));

    let out = bench.key(KeyName::Enter);
    assert!(!out.handled, "Enter on the closed list is the field's too");
    assert_eq!(out.popup, None);
    assert_eq!(bench.value(), custom("zz top"));
}

#[test]
fn a_held_enter_submits_the_text_once() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("zz top ");
    let repeat = |bench: &mut Bench| {
        bench.apply(Input::Key {
            press: KeyPress {
                repeat: true,
                ..press(KeyName::Enter, PLAIN, 0.0)
            },
            composing: false,
            page: PAGE,
        })
    };
    assert!(!bench.key(KeyName::Enter).handled, "the press submits");
    assert!(
        repeat(&mut bench).handled,
        "its repeat on the closed field doesn't"
    );
    assert!(repeat(&mut bench).handled);
    assert!(
        !bench.key(KeyName::Enter).handled,
        "a new press submits again"
    );
    assert_eq!(bench.value(), custom("zz top "));
}

#[test]
fn a_highlighted_option_is_filled_in_by_enter_which_is_the_comboboxes() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("b");
    let _ = bench.key(KeyName::Down);
    assert_eq!(bench.highlighted(), Some("Banana"));
    let out = bench.key(KeyName::Enter);
    assert!(out.handled, "a choice submits nothing");
    assert_eq!(out.value, ValueChange::User);
    assert!(!bench.open());
    assert_eq!(bench.value(), Value::Option("Banana"));
    assert_eq!(bench.field, "Banana");
    assert_eq!(bench.heard, [custom("b"), Value::Option("Banana")]);

    let mut bench = Bench::new("", AUTO);
    let _ = bench.typed("b");
    assert_eq!(bench.highlighted(), Some("Banana"), "auto highlight");
    let out = bench.key(KeyName::Enter);
    assert!(
        out.handled,
        "so Enter chooses, as vercel's autoHighlight does"
    );
    assert_eq!(bench.value(), Value::Option("Banana"));
}

#[test]
fn a_press_on_an_option_fills_it_in() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("e");
    let out = bench.act(Action::Choose("Cherry"));
    assert_eq!(out.value, ValueChange::User);
    assert!(!bench.open());
    assert_eq!(bench.value(), Value::Option("Cherry"));
    assert_eq!(bench.field, "Cherry");

    let _ = bench.key_with(KeyName::Down, ALT);
    let out = bench.act(Action::Choose("Apricot"));
    assert!(!out.handled, "a disabled option fills in nothing");
    assert_eq!(bench.value(), Value::Option("Cherry"));

    let _ = bench.typed("Cherry");
    assert_eq!(
        bench.value(),
        custom("Cherry"),
        "an edit makes the value text again"
    );
}

#[test]
fn no_close_trims_the_text_or_puts_it_back() {
    type Close = fn(&mut Bench);
    let closes: [(&str, Close); 8] = [
        ("Escape", |b| {
            let _ = b.key(KeyName::Escape);
        }),
        ("Alt+Up", |b| {
            let _ = b.key_with(KeyName::Up, ALT);
        }),
        ("Tab", |b| {
            let out = b.key(KeyName::Tab);
            assert!(!out.handled, "Tab moves on");
        }),
        ("focus leaving", |b| {
            let _ = b.poll(false);
        }),
        ("an outside press", |b| {
            b.closed_by(CloseReason::OutsidePress(OutsideTarget::NonFocusable))
        }),
        ("the window's blur", |b| {
            b.closed_by(CloseReason::WindowBlur)
        }),
        ("the trigger", |b| {
            let _ = b.act(Action::Toggle);
        }),
        ("the app", |b| {
            let _ = b.act(Action::Close(CloseReason::Programmatic));
        }),
    ];
    for (way, close) in closes {
        let mut bench = Bench::new("Banana split", PLAIN_CONFIG);
        let _ = bench.typed("  two  words ");
        assert!(bench.open(), "{way}");
        close(&mut bench);
        assert!(!bench.open(), "{way} closes the list");
        assert_eq!(bench.value(), custom("  two  words "), "{way}");
        assert_eq!(bench.field, "  two  words ", "{way}");
        assert_eq!(
            bench.heard,
            [custom("  two  words ")],
            "{way}: the edit alone changed the value"
        );
        let _ = bench.poll(true);
        assert!(!bench.open(), "{way}: nothing reopens");
    }
}

#[test]
fn emptied_text_stays_empty_through_escape() {
    for start in [custom("Cherry pie"), Value::Option("Cherry")] {
        let mut bench = Bench::new("", PLAIN_CONFIG);
        let _ = bench.set(start.clone());
        let _ = bench.deleted("");
        assert_eq!(bench.value(), Value::Empty, "{start:?}");
        let _ = bench.key(KeyName::Escape);
        assert!(!bench.open());
        assert_eq!(
            bench.value(),
            Value::Empty,
            "{start:?}: Escape puts nothing back"
        );
        assert_eq!(bench.field, "");
        assert_eq!(bench.heard, [Value::Empty]);
    }
}

#[test]
fn a_reopened_list_lists_what_the_text_matches() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("b");
    let _ = bench.key(KeyName::Escape);
    assert_eq!(bench.combobox.filter_query(), "b");
    let _ = bench.key_with(KeyName::Down, ALT);
    assert_eq!(bench.listed(), ["Banana", "Blueberry"]);
    assert_eq!(bench.highlighted(), None);
    assert_eq!(bench.selected(), None, "text is no option's value");

    let _ = bench.act(Action::Choose("Blueberry"));
    let _ = bench.key(KeyName::Down);
    assert_eq!(bench.listed(), ["Blueberry"]);
    assert_eq!(bench.highlighted(), Some("Blueberry"));
    assert_eq!(
        bench.selected(),
        Some("Blueberry"),
        "the chosen option reads selected"
    );

    let mut bench = Bench::new("an", PLAIN_CONFIG);
    let _ = bench.key_with(KeyName::Down, ALT);
    assert_eq!(
        bench.listed(),
        ["Banana"],
        "the text the combobox starts with filters"
    );
    let _ = bench.act(Action::Clear);
    assert_eq!(
        bench.listed(),
        ["Apple", "Apricot", "Banana", "Blueberry", "Cherry"]
    );
}

#[test]
fn an_inline_completion_is_no_part_of_the_value_until_it_is_accepted() {
    let mut bench = Bench::new("", INLINE);
    let _ = bench.typed("b");
    assert_eq!(bench.shown(), ("b", "anana"));
    assert_eq!(
        bench.value(),
        custom("b"),
        "a completion only shown is no part of the value"
    );
    for accept in [KeyName::Right, KeyName::End] {
        let _ = bench.typed("b");
        let out = bench.key(accept);
        assert_eq!(out.value, ValueChange::User, "{accept:?}");
        assert_eq!(bench.value(), custom("banana"), "{accept:?} accepts it");
        assert_eq!(bench.shown(), ("banana", ""));
        assert!(bench.open(), "{accept:?} leaves the list open");
    }

    let closes = [
        (KeyName::Escape, "bl", "Escape drops it"),
        (KeyName::Tab, "blueberry", "Tab accepts it"),
        (
            KeyName::Enter,
            "blueberry",
            "Enter accepts it and is the field's",
        ),
    ];
    for (key, kept, why) in closes {
        let mut bench = Bench::new("", INLINE);
        let _ = bench.typed("bl");
        assert_eq!(bench.shown(), ("bl", "ueberry"));
        let out = bench.key(key);
        assert!(!out.handled || key == KeyName::Escape, "{why}");
        assert!(!bench.open(), "{why}");
        assert_eq!(bench.value(), custom(kept), "{why}");
        assert_eq!(bench.shown(), (kept, ""), "{why}");
        assert_eq!(bench.heard.last(), Some(&custom(kept)), "{why}");
    }

    let mut bench = Bench::new("", INLINE);
    let _ = bench.typed("ch");
    let closed = (bench.popup).apply(popup::Input::Close(CloseReason::FocusOut));
    assert!(closed.is_some(), "a close the combobox never saw");
    let out = bench.combobox.settle(&bench.popup);
    bench.observe(&out);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(
        bench.value(),
        custom("cherry"),
        "it accepts a completion as any close but Escape does"
    );
}

#[test]
fn a_value_set_replaces_the_text_and_what_was_typed() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("ba");
    let out = bench.set(custom("bar stool"));
    assert_eq!(out.value, ValueChange::Programmatic);
    assert_eq!(bench.field, "bar stool");
    assert_eq!(bench.combobox.query(), "bar stool");
    assert_eq!(bench.combobox.filter_query(), "bar stool");
    assert!(bench.open(), "an open list stays open");
    assert!(
        bench.listed().is_empty(),
        "and lists what the new text matches"
    );

    let out = bench.set(custom("bar stool"));
    assert_eq!(out.value, ValueChange::None);
    assert_eq!(out.editor, None, "the same value changes nothing");

    let _ = bench.set(Value::Option("Banana"));
    assert_eq!(bench.field, "Banana");
    assert_eq!(bench.listed(), ["Banana"]);
    assert_eq!(bench.selected(), Some("Banana"));
    assert_eq!(bench.heard, [custom("ba")], "the app hears no value it set");

    let mut bench = Bench::new("", INLINE);
    let _ = bench.typed("b");
    let out = bench.set(custom("b"));
    assert_eq!(out.editor, None);
    assert_eq!(
        bench.shown(),
        ("b", "anana"),
        "setting the value the text already is keeps the completion"
    );
}

#[test]
fn a_value_set_as_the_app_hears_an_edit_still_opens_the_list_for_it() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    bench.field = "b4".to_owned();
    let session = bench.popup.session();
    let edited = bench.apply(Input::Edited(ObservedEdit {
        session,
        text: "b4".to_owned(),
        kind: EditKind::Insertion,
    }));
    assert_eq!(edited.value, ValueChange::User);
    // The app's on_change keeps the letters only.
    let _ = bench.set(custom("b"));
    let _ = bench.poll(true);
    assert!(bench.open(), "the edit opens the list");
    assert_eq!(bench.field, "b");
    assert_eq!(bench.listed(), ["Banana", "Blueberry"]);
    assert_eq!(bench.heard, [custom("b4")]);
}

#[test]
fn a_clear_empties_the_text_and_the_value() {
    let mut bench = Bench::new("old text", PLAIN_CONFIG);
    let out = bench.act(Action::Clear);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(bench.value(), Value::Empty);
    assert_eq!(bench.field, "");
    assert!(!bench.open(), "a clear neither opens nor closes the list");
}

#[test]
fn a_close_the_combobox_never_saw_keeps_the_text() {
    let mut bench = Bench::new("", PLAIN_CONFIG);
    let _ = bench.typed("pie crust ");
    let closed = (bench.popup).apply(popup::Input::Close(CloseReason::FocusOut));
    assert!(closed.is_some());
    let out = bench.combobox.settle(&bench.popup);
    bench.observe(&out);
    assert_eq!(
        out.value,
        ValueChange::None,
        "the text was the value already"
    );
    assert_eq!(out.editor, None);
    assert_eq!(bench.value(), custom("pie crust "));
}

type Loaded = AsyncOptions<Row, ()>;

/// Rows the app loads for its text, `first` loaded for `first_text`, and a combobox over them
/// that leaves filtering to the app.
fn loaded_for(
    first_text: &str,
    first: &'static str,
    combobox: &mut Combobox<Key>,
) -> (Loaded, Popup) {
    let config = LoadConfig {
        debounce: Duration::ZERO,
        min_length: 1,
    };
    let mut loaded = Loaded::new("", config);
    let mut popup = Popup::new(Combobox::<Key>::policy());
    type_into(combobox, &mut loaded, &mut popup, first_text);
    land(combobox, &mut loaded, &mut popup, first);
    (loaded, popup)
}

/// The user leaves `text` in the field, and the app asks for its rows.
fn type_into(combobox: &mut Combobox<Key>, loaded: &mut Loaded, popup: &mut Popup, text: &str) {
    let session = popup.session();
    let _ = combobox.apply(
        loaded,
        popup,
        Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind: EditKind::Insertion,
        }),
    );
    let _ = loaded.set_query(combobox.filter_query(), false, 0.0);
    let _ = combobox.apply(loaded, popup, synchronized(text));
}

/// The rows asked for land, and the next poll reads them.
fn land(combobox: &mut Combobox<Key>, loaded: &mut Loaded, popup: &mut Popup, spec: &'static str) {
    let request = loaded.tick(0.0).start.expect("a load starts");
    let page = Page {
        items: rows(spec),
        has_more: false,
    };
    assert!(loaded.finish(request.id, Ok(page)));
    let text = combobox.query().to_owned();
    let _ = combobox.apply(loaded, popup, synchronized(&text));
}

fn synchronized(text: &str) -> Input<'static, Key> {
    Input::Synchronize(Field {
        active: true,
        caret: Some(text.len()),
        composing: false,
    })
}

fn highlighted_in(combobox: &Combobox<Key>, loaded: &Loaded, popup: &Popup) -> Option<Key> {
    let view = combobox.presentation(loaded, popup);
    view.highlighted().map(|i| *view.key(i))
}

#[test]
fn rows_left_from_earlier_text_are_not_highlighted_on_their_own() {
    let config = Config {
        filter: Filter::Off,
        ..AUTO
    };
    let mut combobox = Combobox::free_text("", config);
    let (mut loaded, mut popup) = loaded_for("app", "Apple", &mut combobox);
    assert_eq!(highlighted_in(&combobox, &loaded, &popup), Some("Apple"));

    type_into(&mut combobox, &mut loaded, &mut popup, "blue ");
    assert!(loaded.is_stale(), "Apple answers app, and blue loads");
    assert_eq!(loaded.key(0), "Apple", "and stays listed meanwhile");
    assert_eq!(highlighted_in(&combobox, &loaded, &popup), None);

    land(&mut combobox, &mut loaded, &mut popup, "Blueberry");
    assert!(!loaded.is_stale());
    assert_eq!(
        highlighted_in(&combobox, &loaded, &popup),
        Some("Blueberry"),
        "blue's own rows are highlighted on their own"
    );

    type_into(&mut combobox, &mut loaded, &mut popup, "cherry pie");
    assert_eq!(highlighted_in(&combobox, &loaded, &popup), None);
    let enter = Input::Key {
        press: press(KeyName::Enter, PLAIN, 0.0),
        composing: false,
        page: PAGE,
    };
    let out = combobox.apply(&loaded, &mut popup, enter);
    assert!(!out.handled, "Enter submits the text, and not Blueberry");
    assert_eq!(combobox.value().to_value(), custom("cherry pie"));
    assert!(!popup.is_open());
}

#[test]
fn a_row_the_user_highlighted_stays_highlighted_while_new_text_loads() {
    let config = Config {
        filter: Filter::Off,
        ..PLAIN_CONFIG
    };
    let mut combobox = Combobox::free_text("", config);
    let (mut loaded, mut popup) = loaded_for("b", "Banana, Blueberry", &mut combobox);
    let down = Input::Key {
        press: press(KeyName::Down, PLAIN, 0.0),
        composing: false,
        page: PAGE,
    };
    let _ = combobox.apply(&loaded, &mut popup, down);
    assert_eq!(highlighted_in(&combobox, &loaded, &popup), Some("Banana"));
    let _ = loaded.set_query("bl", false, 0.0);
    assert!(loaded.is_stale());
    let _ = combobox.apply(&loaded, &mut popup, synchronized("b"));
    assert_eq!(
        highlighted_in(&combobox, &loaded, &popup),
        Some("Banana"),
        "the user's own highlight is no automatic one"
    );
}
