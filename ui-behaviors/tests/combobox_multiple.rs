mod common;

use std::borrow::Cow;

use common::{FRUIT, PAGE, PLAIN, Row, press, rows};
use ui_behaviors::combobox::{
    Action, Combobox, Config, EditKind, EditorWrite, Field, Filter, Input, InvalidValue,
    ObservedEdit, Outcome, Value, ValueChange,
};
use ui_behaviors::popup::{self, CloseReason, OutsideTarget, Popup};
use ui_behaviors::{
    Announcement, Coverage, Effect, KeyName, LayoutDirection, ListTarget, Mods, RowKind,
};

type Key = &'static str;

const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const RTL: LayoutDirection = LayoutDirection::RightToLeft;

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

#[derive(Debug, PartialEq)]
enum Did {
    Focus(ListTarget<Key>, bool),
    Reveal(Key),
    Said(Announcement),
    Removed(Key, Option<String>),
}

struct Bench {
    rows: Vec<Row>,
    combobox: Combobox<Key>,
    popup: Popup,
    field: String,
    did: Vec<Did>,
}

impl Bench {
    fn new(values: &[Key], max: Option<usize>) -> Self {
        Bench::with(FRUIT, values, max, STRICT)
    }

    fn with(spec: &'static str, values: &[Key], max: Option<usize>, config: Config) -> Self {
        let rows = rows(spec);
        let combobox = Combobox::multiple(&rows, values.iter().copied(), max, config);
        Bench {
            field: combobox.query().to_owned(),
            rows,
            combobox,
            popup: Popup::new(Combobox::<Key>::policy()),
            did: Vec::new(),
        }
    }

    fn apply(&mut self, input: Input<'_, Key>) -> Outcome<Key> {
        let out = self.combobox.apply(&self.rows, &mut self.popup, input);
        match &out.editor {
            Some(EditorWrite::Committed(text)) => self.field = text.clone(),
            Some(EditorWrite::Draft { typed, suffix }) => self.field = format!("{typed}{suffix}"),
            None => {}
        }
        for effect in &out.effects {
            self.did.push(match effect {
                Effect::Focus { target, visible } => Did::Focus(target.clone(), *visible),
                Effect::Reveal {
                    target: ListTarget::Item(key),
                } => Did::Reveal(key),
                Effect::Announce(words) => Did::Said(*words),
                Effect::Removed {
                    target: ListTarget::Item(key),
                    label,
                } => Did::Removed(key, label.clone()),
                other => panic!("an effect the combobox never asks for: {other:?}"),
            });
        }
        out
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

    fn chip(
        &mut self,
        chip: Option<Key>,
        name: KeyName<'static>,
        dir: LayoutDirection,
    ) -> Outcome<Key> {
        self.apply(Input::ChipKey {
            chip,
            press: press(name, PLAIN, 0.0),
            direction: dir,
        })
    }

    fn act(&mut self, action: Action<Key>) -> Outcome<Key> {
        self.apply(Input::Action(action))
    }

    fn type_to(&mut self, text: &'static str, kind: EditKind) -> Outcome<Key> {
        self.field = text.to_owned();
        let session = self.popup.session();
        let _ = self.apply(Input::Edited(ObservedEdit {
            session,
            text: text.to_owned(),
            kind,
        }));
        self.poll(true)
    }

    fn typed(&mut self, text: &'static str) -> Outcome<Key> {
        self.type_to(text, EditKind::Insertion)
    }

    fn poll(&mut self, active: bool) -> Outcome<Key> {
        let field = Field {
            active,
            caret: Some(self.field.len()),
            composing: false,
        };
        self.apply(Input::Synchronize(field))
    }

    fn values(&self) -> Vec<Key> {
        self.combobox.values().copied().collect()
    }

    fn labels(&self) -> Vec<(Key, Option<String>)> {
        (self.combobox.labels(&self.rows).into_iter())
            .map(|(key, label)| (*key, label.map(Cow::into_owned)))
            .collect()
    }

    fn listed(&self) -> Vec<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len()).map(|i| *view.key(i)).collect()
    }

    fn selected(&self) -> Vec<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len())
            .filter(|&i| view.is_selected(i))
            .map(|i| *view.key(i))
            .collect()
    }

    fn blocked(&self) -> Vec<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        (0..view.len())
            .filter(|&i| view.blocked(i))
            .map(|i| *view.key(i))
            .collect()
    }

    fn highlighted(&self) -> Option<Key> {
        let view = self.combobox.presentation(&self.rows, &self.popup);
        view.highlighted().map(|i| *view.key(i))
    }

    fn open(&mut self) {
        let _ = self.key_with(KeyName::Down, Mods { alt: true, ..PLAIN });
        assert!(self.popup.is_open());
    }

    fn took_effects(&mut self) -> Vec<Did> {
        std::mem::take(&mut self.did)
    }
}

const EVERY_OPTION: [Key; 5] = ["Apple", "Apricot", "Banana", "Blueberry", "Cherry"];

#[test]
fn enter_toggles_the_highlighted_option_at_the_end_and_the_list_stays_open_with_the_text_emptied() {
    let mut b = Bench::new(&["Cherry"], None);
    let _ = b.typed("b");
    assert_eq!(b.listed(), ["Banana", "Blueberry"]);
    let _ = b.key(KeyName::Down);
    assert_eq!(b.highlighted(), Some("Banana"));
    b.took_effects();
    let out = b.key(KeyName::Enter);
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(out.popup, None, "the list stays open");
    assert!(b.popup.is_open());
    assert_eq!(b.values(), ["Cherry", "Banana"], "a new value goes last");
    assert_eq!(b.field, "", "the text empties");
    assert_eq!(b.combobox.filter_query(), "");
    assert_eq!(
        b.listed(),
        EVERY_OPTION,
        "the emptied text lists every option"
    );
    assert_eq!(b.highlighted(), Some("Banana"), "the highlight stays on it");
    assert_eq!(b.selected(), ["Banana", "Cherry"]);
    let said = b.took_effects().into_iter();
    let said: Vec<Did> = said.filter(|did| matches!(did, Did::Said(_))).collect();
    assert_eq!(said, [], "a toggle says no count for the emptied field");

    let out = b.key(KeyName::Enter);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(b.values(), ["Cherry"], "Enter again takes it out");
    assert_eq!(b.highlighted(), Some("Banana"));
    assert!(b.popup.is_open());
}

#[test]
fn a_press_toggles_its_option_and_leaves_the_highlight_where_it_was() {
    let mut b = Bench::new(&[], None);
    b.open();
    let _ = b.key(KeyName::Down);
    assert_eq!(b.highlighted(), Some("Apple"));
    let out = b.act(Action::Choose("Blueberry"));
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(b.values(), ["Blueberry"]);
    assert_eq!(b.highlighted(), Some("Apple"), "as vercel's leaves it");
    let out = b.key(KeyName::Enter);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(
        b.values(),
        ["Blueberry", "Apple"],
        "Enter acts on the highlighted option, not the one just pressed"
    );
    assert_eq!(b.highlighted(), Some("Apple"));
    assert!(b.popup.is_open());
}

#[test]
fn enter_on_a_typed_label_leaves_nothing_highlighted_so_enter_again_takes_nothing_out() {
    let mut b = Bench::new(&[], None);
    let _ = b.typed("apple");
    assert_eq!(b.highlighted(), None);
    let _ = b.key(KeyName::Enter);
    assert_eq!(b.values(), ["Apple"]);
    assert_eq!(b.highlighted(), None, "as vercel's leaves it");
    let out = b.key(KeyName::Enter);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(b.values(), ["Apple"]);
}

#[test]
fn an_auto_highlighted_option_keeps_the_highlight_after_enter_empties_the_text() {
    let config = Config {
        auto_highlight: true,
        ..STRICT
    };
    let mut b = Bench::with(FRUIT, &[], None, config);
    let _ = b.typed("er");
    assert_eq!(b.highlighted(), Some("Blueberry"));
    let _ = b.key(KeyName::Enter);
    assert_eq!(b.values(), ["Blueberry"]);
    assert_eq!(b.listed(), EVERY_OPTION);
    assert_eq!(b.highlighted(), Some("Blueberry"));
}

#[test]
fn enter_on_text_that_spells_an_option_toggles_it_and_other_text_adds_nothing() {
    let custom = Config {
        allow_custom_value: true,
        ..STRICT
    };
    let mut b = Bench::with(FRUIT, &[], None, custom);
    let _ = b.typed(" cherry ");
    let out = b.key(KeyName::Enter);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(b.values(), ["Cherry"]);
    assert_eq!(b.field, "");
    assert!(b.popup.is_open());

    let _ = b.typed("zz");
    let out = b.key(KeyName::Enter);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(b.values(), ["Cherry"], "text is no value");
    assert_eq!(b.field, "zz");
    assert!(b.popup.is_open());
}

#[test]
fn every_close_empties_the_text_and_keeps_the_values() {
    type Close = fn(&mut Bench) -> Outcome<Key>;
    let closes: [(&str, Close); 5] = [
        ("Escape", |b| b.key(KeyName::Escape)),
        ("Alt+Up", |b| {
            b.key_with(KeyName::Up, Mods { alt: true, ..PLAIN })
        }),
        ("Tab", |b| b.key(KeyName::Tab)),
        ("focus leaving", |b| b.poll(false)),
        ("a press outside", |b| {
            let closed = b.popup.apply(popup::Input::Close(CloseReason::OutsidePress(
                OutsideTarget::NonFocusable,
            )));
            assert!(closed.is_some());
            b.poll(false)
        }),
    ];
    for (way, close) in closes {
        let mut b = Bench::new(&["Banana"], None);
        let _ = b.typed("ch");
        let out = close(&mut b);
        assert!(!b.popup.is_open(), "{way}");
        assert_eq!(out.value, ValueChange::None, "{way}");
        assert_eq!(b.values(), ["Banana"], "{way}");
        assert_eq!(b.field, "", "{way}");
        assert_eq!(b.combobox.query(), "", "{way}");
    }
}

#[test]
fn text_emptied_by_any_input_says_no_count() {
    let said = |b: &mut Bench| -> Vec<Did> {
        let did = b.took_effects().into_iter();
        did.filter(|did| matches!(did, Did::Said(_))).collect()
    };
    let two = || {
        Did::Said(Announcement::ResultCount(
            std::num::NonZeroUsize::new(2).unwrap(),
        ))
    };
    let mut b = Bench::new(&["Cherry"], None);
    let _ = b.typed("b");
    assert_eq!(said(&mut b), [two()]);
    let _ = b.type_to("", EditKind::Deletion);
    assert_eq!(said(&mut b), [], "as vercel's says none for an empty field");
    let _ = b.typed("b");
    assert_eq!(said(&mut b), [two()], "the next text says its count again");
    let _ = b.act(Action::Clear);
    assert_eq!(said(&mut b), [], "a clear");
}

#[test]
fn emptied_text_keeps_the_values() {
    let mut b = Bench::new(&["Banana"], None);
    let _ = b.typed("c");
    let _ = b.type_to("", EditKind::Deletion);
    let _ = b.key(KeyName::Tab);
    assert_eq!(b.values(), ["Banana"]);
}

#[test]
fn backspace_in_the_empty_field_removes_the_last_value_and_says_so() {
    let mut b = Bench::new(&["Apple", "Cherry"], None);
    let out = b.key(KeyName::Backspace);
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(b.values(), ["Apple"]);
    assert_eq!(
        b.took_effects(),
        [Did::Removed("Cherry", Some("Cherry".into()))],
        "focus stays in the field"
    );
    assert!(!b.popup.is_open(), "the list stays as it was");

    let _ = b.typed("a");
    let out = b.key(KeyName::Backspace);
    assert!(!out.handled, "text to delete is the field's");
    assert_eq!(b.values(), ["Apple"]);
    let _ = b.type_to("", EditKind::Deletion);
    let out = b.key(KeyName::Backspace);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(b.values(), Vec::<Key>::new());
    assert!(b.popup.is_open(), "the open list stays open");

    let out = b.key(KeyName::Backspace);
    assert!(!out.handled, "no value to remove");
}

#[test]
fn the_arrow_toward_the_chips_at_the_fields_start_goes_to_the_last_chip() {
    let mut b = Bench::new(&["Apple", "Banana", "Cherry"], None);
    for (key, dir) in [(KeyName::Left, LTR), (KeyName::Right, RTL)] {
        let out = b.chip(None, key, dir);
        assert!(out.handled, "{key:?} {dir:?}");
        assert_eq!(
            b.took_effects(),
            [Did::Focus(ListTarget::Item("Cherry"), true)]
        );
    }
    for (key, dir) in [
        (KeyName::Right, LTR),
        (KeyName::Left, RTL),
        (KeyName::Up, LTR),
    ] {
        let out = b.chip(None, key, dir);
        assert!(!out.handled, "{key:?} {dir:?} is the caret's");
        assert_eq!(b.took_effects(), []);
    }
    let mut empty = Bench::new(&[], None);
    assert!(!empty.chip(None, KeyName::Left, LTR).handled, "no chip");
}

#[test]
fn the_arrows_move_between_chips_and_past_the_last_back_to_the_field() {
    for dir in [LTR, RTL] {
        let (back, on) = match dir {
            LayoutDirection::LeftToRight => (KeyName::Left, KeyName::Right),
            LayoutDirection::RightToLeft => (KeyName::Right, KeyName::Left),
        };
        let mut b = Bench::new(&["Apple", "Banana", "Cherry"], None);
        let cases = [
            ("Banana", back, Some(ListTarget::Item("Apple"))),
            ("Apple", back, None),
            ("Banana", on, Some(ListTarget::Item("Cherry"))),
            ("Cherry", on, Some(ListTarget::Owner)),
            ("Banana", KeyName::Escape, Some(ListTarget::Owner)),
        ];
        for (chip, key, to) in cases {
            let out = b.chip(Some(chip), key, dir);
            assert!(out.handled, "{chip} {key:?} {dir:?}");
            assert_eq!(out.value, ValueChange::None);
            let expected: Vec<Did> = to.into_iter().map(|to| Did::Focus(to, true)).collect();
            assert_eq!(b.took_effects(), expected, "{chip} {key:?} {dir:?}");
        }
        for key in [KeyName::Enter, KeyName::Up, KeyName::Text("a")] {
            assert!(!b.chip(Some("Banana"), key, dir).handled, "{key:?}");
        }
        assert!(
            !b.chip(Some("Durian"), back, dir).handled,
            "no chip of that value"
        );
        assert_eq!(b.values(), ["Apple", "Banana", "Cherry"]);
    }
}

#[test]
fn backspace_and_delete_on_a_chip_remove_it_and_go_to_the_chip_before_else_after_else_the_field() {
    let mut b = Bench::new(&["Apple", "Banana", "Cherry"], None);
    let out = b.chip(Some("Banana"), KeyName::Backspace, LTR);
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(b.values(), ["Apple", "Cherry"]);
    assert_eq!(
        b.took_effects(),
        [
            Did::Removed("Banana", Some("Banana".into())),
            Did::Focus(ListTarget::Item("Apple"), true),
        ]
    );
    let _ = b.chip(Some("Apple"), KeyName::Delete, LTR);
    assert_eq!(b.values(), ["Cherry"]);
    assert_eq!(
        b.took_effects(),
        [
            Did::Removed("Apple", Some("Apple".into())),
            Did::Focus(ListTarget::Item("Cherry"), true),
        ]
    );
    let _ = b.chip(Some("Cherry"), KeyName::Backspace, RTL);
    assert_eq!(b.values(), Vec::<Key>::new());
    assert_eq!(
        b.took_effects(),
        [
            Did::Removed("Cherry", Some("Cherry".into())),
            Did::Focus(ListTarget::Owner, true),
        ]
    );
}

#[test]
fn a_chips_remove_button_removes_its_value_whatever_its_row_and_focuses_the_field() {
    let mut b = Bench::new(&["Apricot", "Durian", "Banana"], None);
    let out = b.act(Action::Remove("Apricot"));
    assert_eq!((out.handled, out.value), (true, ValueChange::User));
    assert_eq!(
        b.took_effects(),
        [
            Did::Removed("Apricot", Some("Apricot".into())),
            Did::Focus(ListTarget::Owner, false),
        ],
        "a disabled option's value goes too"
    );
    let _ = b.act(Action::Remove("Durian"));
    assert_eq!(
        b.took_effects(),
        [
            Did::Removed("Durian", None),
            Did::Focus(ListTarget::Owner, false)
        ],
        "a value no row ever held goes without a label"
    );
    assert_eq!(b.values(), ["Banana"]);
    let out = b.act(Action::Remove("Cherry"));
    assert_eq!(out.value, ValueChange::None, "no such value");
    assert_eq!(b.took_effects(), []);
}

#[test]
fn a_disabled_combobox_removes_nothing_and_moves_between_no_chips() {
    let mut b = Bench::new(&["Apple", "Banana"], None);
    let _ = b.act(Action::SetDisabled(true));
    assert!(!b.act(Action::Remove("Apple")).handled);
    assert!(!b.chip(Some("Banana"), KeyName::Backspace, LTR).handled);
    assert!(!b.chip(None, KeyName::Left, LTR).handled);
    assert!(!b.key(KeyName::Backspace).handled);
    assert_eq!(b.values(), ["Apple", "Banana"]);
    assert_eq!(b.took_effects(), []);
}

#[test]
fn a_single_combobox_has_no_chips() {
    let rows = rows(FRUIT);
    let mut combobox = Combobox::new(&rows, Value::Option("Apple"), STRICT).unwrap();
    let mut popup = Popup::new(Combobox::<Key>::policy());
    assert!(!combobox.is_multiple());
    let chip = Input::ChipKey {
        chip: None,
        press: press(KeyName::Left, PLAIN, 0.0),
        direction: LTR,
    };
    assert!(!combobox.apply(&rows, &mut popup, chip).handled);
    let remove = Input::Action(Action::Remove("Apple"));
    assert!(!combobox.apply(&rows, &mut popup, remove).handled);
    let backspace = Input::Key {
        press: press(KeyName::Backspace, PLAIN, 0.0),
        composing: false,
        page: PAGE,
    };
    assert!(!combobox.apply(&rows, &mut popup, backspace).handled);
    assert_eq!(combobox.values().copied().collect::<Vec<_>>(), ["Apple"]);
    let labels = combobox.labels(&rows);
    assert_eq!(labels, [(&"Apple", Some(Cow::Borrowed("Apple")))]);
    assert_eq!(combobox.coverage(&rows, &popup), None);
}

#[test]
fn a_disabled_option_holding_a_value_reads_selected_and_cannot_be_toggled() {
    let mut b = Bench::new(&["Apricot"], None);
    b.open();
    assert_eq!(b.selected(), ["Apricot"]);
    let out = b.act(Action::Choose("Apricot"));
    assert_eq!(out.value, ValueChange::None);
    assert_eq!(b.values(), ["Apricot"]);
}

#[test]
fn at_the_maximum_every_other_option_is_blocked_yet_reachable() {
    let mut b = Bench::new(&["Apple"], Some(2));
    assert_eq!(b.combobox.max_values(), Some(2));
    b.open();
    assert_eq!(b.blocked(), Vec::<Key>::new());
    let _ = b.apply(Input::Hover("Banana"));
    let _ = b.act(Action::Choose("Banana"));
    assert_eq!(b.values(), ["Apple", "Banana"]);
    assert_eq!(
        b.blocked(),
        ["Apricot", "Blueberry", "Cherry"],
        "every option holding no value, a disabled one too"
    );
    let out = b.act(Action::Choose("Cherry"));
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(b.highlighted(), Some("Banana"));
    let _ = b.key(KeyName::Down);
    assert_eq!(
        b.highlighted(),
        Some("Blueberry"),
        "the arrows reach a blocked option"
    );
    let out = b.key(KeyName::Enter);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    let _ = b.apply(Input::Hover("Cherry"));
    assert_eq!(b.highlighted(), Some("Cherry"), "so does the pointer");
    let _ = b.act(Action::Choose("Banana"));
    assert_eq!(b.values(), ["Apple"], "a value still goes");
    assert_eq!(b.blocked(), Vec::<Key>::new());

    let set = b
        .combobox
        .set_values(&b.rows, &b.popup, ["Apple", "Banana", "Cherry"]);
    assert_eq!(set.unwrap().value, ValueChange::Programmatic);
    assert_eq!(
        b.values(),
        ["Apple", "Banana", "Cherry"],
        "the app may pass it"
    );
}

#[test]
fn select_all_toggles_the_listed_enabled_options_unless_they_pass_the_maximum() {
    let mut b = Bench::new(&["Cherry"], None);
    let _ = b.typed("b");
    assert_eq!(b.combobox.coverage(&b.rows, &b.popup), Some(Coverage::None));
    let out = b.act(Action::ToggleAll);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(b.values(), ["Cherry", "Banana", "Blueberry"]);
    assert_eq!(b.combobox.coverage(&b.rows, &b.popup), Some(Coverage::All));
    let _ = b.act(Action::ToggleAll);
    assert_eq!(b.values(), ["Cherry"], "values not listed stay");

    let _ = b.typed("a");
    assert_eq!(b.listed(), ["Apple", "Apricot", "Banana"]);
    let _ = b.act(Action::Choose("Apple"));
    let _ = b.typed("a");
    assert_eq!(
        b.combobox.coverage(&b.rows, &b.popup),
        Some(Coverage::Partial),
        "the disabled Apricot counts for nothing"
    );

    let mut b = Bench::new(&["Cherry"], Some(2));
    let _ = b.typed("b");
    let out = b.act(Action::ToggleAll);
    assert_eq!((out.handled, out.value), (true, ValueChange::None));
    assert_eq!(b.values(), ["Cherry"]);
}

#[test]
fn a_chip_keeps_the_label_its_row_last_had_once_the_rows_drop_it() {
    let mut b = Bench::with("Apple, Banana", &["Banana", "Durian"], None, STRICT);
    assert_eq!(
        b.labels(),
        [("Banana", Some("Banana".into())), ("Durian", None)]
    );
    let _ = b.typed("zz");
    assert_eq!(b.listed(), Vec::<Key>::new());
    assert_eq!(
        b.labels()[0],
        ("Banana", Some("Banana".into())),
        "a row the filter hides still names it"
    );
    b.rows = rows("Durian, Cherry");
    let _ = b.poll(true);
    b.rows = rows("Cherry");
    let _ = b.poll(true);
    assert_eq!(
        b.labels(),
        [
            ("Banana", Some("Banana".into())),
            ("Durian", Some("Durian".into()))
        ],
        "each read of the open list stores the labels of the rows there"
    );
    let _ = b.act(Action::Remove("Durian"));
    let _ = b
        .combobox
        .set_values(&b.rows, &b.popup, ["Banana", "Durian"])
        .unwrap();
    assert_eq!(
        b.labels()[1],
        ("Durian", None),
        "a label goes with its value"
    );
}

#[test]
fn the_app_sets_the_values_in_its_order_and_what_the_user_types_stays() {
    let mut b = Bench::new(&["Apple"], None);
    let _ = b.typed("ch");
    let out = b
        .combobox
        .set_values(&b.rows, &b.popup, ["Cherry", "Durian", "Cherry", "Apricot"])
        .unwrap();
    assert_eq!(out.value, ValueChange::Programmatic);
    assert_eq!(out.editor, None);
    assert_eq!(b.values(), ["Cherry", "Durian", "Apricot"]);
    assert_eq!(b.combobox.filter_query(), "ch");
    assert!(b.popup.is_open());
    let again = (b.combobox).set_values(&b.rows, &b.popup, ["Cherry", "Durian", "Apricot"]);
    assert_eq!(again.unwrap().value, ValueChange::None);

    let set = |b: &mut Bench, value| b.combobox.set_value(&b.rows, &b.popup, value);
    assert_eq!(
        set(&mut b, Value::Option("Banana")).unwrap().value,
        ValueChange::Programmatic
    );
    assert_eq!(b.values(), ["Banana"]);
    assert_eq!(
        set(&mut b, Value::Custom("zz".into())),
        Err(InvalidValue::CustomNotAllowed)
    );
    assert_eq!(
        set(&mut b, Value::Empty).unwrap().value,
        ValueChange::Programmatic
    );
    assert_eq!(
        b.values(),
        Vec::<Key>::new(),
        "no values is the empty value"
    );
    assert_eq!(b.combobox.value().to_value(), Value::Empty);
}

#[test]
fn the_clear_button_empties_the_values_and_the_text() {
    let mut b = Bench::new(&["Apple", "Banana"], None);
    let _ = b.typed("ch");
    let out = b.act(Action::Clear);
    assert_eq!(out.value, ValueChange::User);
    assert_eq!(b.values(), Vec::<Key>::new());
    assert_eq!(b.field, "");
    assert!(b.popup.is_open());
    let out = b.act(Action::Clear);
    assert_eq!(out.value, ValueChange::None);
}

#[test]
fn a_grouped_list_reads_selected_options_only() {
    let mut b = Bench::with(
        "#Fruit, Apple, ~Rule, #Nuts, Pecan",
        &["Pecan", "Fruit"],
        None,
        STRICT,
    );
    b.open();
    let view = b.combobox.presentation(&b.rows, &b.popup);
    let read: Vec<(RowKind, bool)> = (0..view.len())
        .map(|i| (view.row_kind(i), view.is_selected(i)))
        .collect();
    assert_eq!(
        read,
        [
            (RowKind::GroupHeader, false),
            (RowKind::Choice, false),
            (RowKind::Separator, false),
            (RowKind::GroupHeader, false),
            (RowKind::Choice, true),
        ]
    );
    assert_eq!(view.selected(), None, "no one option is the value");
}
