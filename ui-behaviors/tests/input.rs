mod common;

use std::num::NonZeroUsize;

use common::outline::parse;
use ui_behaviors::combobox::{Config as ComboboxConfig, Input as ComboboxInput, Value};
use ui_behaviors::menu::{CloseOnSelect, ItemKind, Level};
use ui_behaviors::popup::Popup;
use ui_behaviors::slider::Grid;
use ui_behaviors::{
    Combobox, Item, KeyName, KeyPress, LayoutDirection, Listbox, Menu, MenuItem, Mods, Select,
    Slider, Tabs, Tree,
};

const PAGE: NonZeroUsize = NonZeroUsize::new(5).unwrap();
const LTR: LayoutDirection = LayoutDirection::LeftToRight;
const SECONDARY: Mods = Mods {
    secondary: true,
    ..Mods::NONE
};

const NEW_KEYS: [KeyName<'static>; 14] = [
    KeyName::Backspace,
    KeyName::Delete,
    KeyName::F1,
    KeyName::F2,
    KeyName::F3,
    KeyName::F4,
    KeyName::F5,
    KeyName::F6,
    KeyName::F7,
    KeyName::F8,
    KeyName::F9,
    KeyName::F10,
    KeyName::F11,
    KeyName::F12,
];

fn press(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now: 0.0,
    }
}

struct Row(&'static str);

impl Item for Row {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

impl MenuItem for Row {
    type Group = ();
    fn kind(&self) -> ItemKind<()> {
        ItemKind::Action
    }
    fn close_on_select(&self) -> CloseOnSelect {
        CloseOnSelect::ByKind
    }
}

#[test]
fn existing_widgets_ignore_newly_forwarded_keys_and_secondary_modifier() {
    let rows: &[Row] = &[Row("Apple"), Row("Banana")];
    let parsed = parse("Apple\nBanana\n");

    let secondary_keys = [
        KeyName::Up,
        KeyName::Down,
        KeyName::Left,
        KeyName::Right,
        KeyName::Home,
        KeyName::End,
        KeyName::PageUp,
        KeyName::PageDown,
        KeyName::Enter,
        KeyName::Space,
        KeyName::Escape,
        KeyName::Tab,
        KeyName::Text("a"),
        KeyName::Shortcut('a'),
    ];

    let checks: Vec<KeyPress<'static>> = NEW_KEYS
        .into_iter()
        .map(|k| press(k, Mods::NONE))
        .chain(secondary_keys.into_iter().map(|k| press(k, SECONDARY)))
        .collect();

    // Tabs
    let mut tabs = Tabs::new(Some("Apple"));
    for k in &checks {
        assert!(!tabs.on_key(rows, &"Apple", k, LTR).handled, "tabs: {k:?}");
    }

    // Listbox (single and multi)
    for mut lb in [Listbox::single(true), Listbox::multi(false)] {
        for k in &checks {
            assert!(!lb.on_key(rows, k, PAGE).handled, "listbox: {k:?}");
        }
    }

    // Select (trigger closed and popup open)
    let mut select = Select::new(None);
    let mut popup = Popup::new(Select::<&'static str>::policy());
    for k in &checks {
        assert!(
            !select.on_trigger_key(rows, &mut popup, k).handled,
            "select trigger: {k:?}"
        );
    }
    let _ = select.on_trigger_key(rows, &mut popup, &press(KeyName::Down, Mods::NONE));
    assert!(popup.is_open());
    for k in &checks {
        assert!(
            !select.on_popup_key(rows, &mut popup, k, PAGE).handled,
            "select popup: {k:?}"
        );
    }

    // Combobox (closed and open)
    let mut combobox = Combobox::new(rows, Value::Empty, ComboboxConfig::default()).unwrap();
    let mut popup = Popup::new(Combobox::<&'static str>::policy());
    for k in &checks {
        let out = combobox.apply(
            rows,
            &mut popup,
            ComboboxInput::Key {
                press: *k,
                composing: false,
                page: PAGE,
            },
        );
        assert!(!out.handled, "combobox closed: {k:?}");
    }
    let _ = combobox.apply(
        rows,
        &mut popup,
        ComboboxInput::Key {
            press: press(KeyName::Down, Mods::NONE),
            composing: false,
            page: PAGE,
        },
    );
    assert!(popup.is_open());
    for k in &checks {
        let out = combobox.apply(
            rows,
            &mut popup,
            ComboboxInput::Key {
                press: *k,
                composing: false,
                page: PAGE,
            },
        );
        assert!(!out.handled, "combobox open: {k:?}");
    }

    // Menu (trigger closed and open)
    let mut menu: Menu<&'static str, ()> = Menu::new();
    let mut popup = Popup::new(Menu::<&'static str, ()>::policy());
    for k in &checks {
        assert!(
            !menu.on_trigger_key(rows, &mut popup, k).consume,
            "menu trigger: {k:?}"
        );
    }
    let _ = menu.on_trigger_key(rows, &mut popup, &press(KeyName::Enter, Mods::NONE));
    assert!(popup.is_open());
    for k in &checks {
        assert!(
            !menu
                .on_popup_key(rows, &mut popup, &Level::Root, k, PAGE, LTR)
                .consume,
            "menu open: {k:?}"
        );
    }

    // Tree (single and multi)
    for mut tree in [Tree::single(false), Tree::multiple()] {
        for k in &checks {
            assert!(!tree.on_key(&parsed.files, k, LTR).handled, "tree: {k:?}");
        }
    }

    // Slider
    let mut slider = Slider::new(Grid::new(0.0, 10.0, 1.0).unwrap(), [5.0]).unwrap();
    let thumb = slider.thumbs()[0].id;
    for k in &checks {
        assert!(!slider.on_key(thumb, k, LTR).handled, "slider: {k:?}");
    }
}
