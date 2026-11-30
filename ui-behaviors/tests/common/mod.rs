#![allow(dead_code)]

pub mod outline;

use std::num::NonZeroUsize;

use ui_behaviors::listbox::{Input, Outcome};
use ui_behaviors::{
    Item, KeyName, KeyPress, Listbox, Mods, Navigation, NavigationSelection, RowKind,
};

pub const FRUIT: &str = "Apple, !Apricot, Banana, Blueberry, Cherry";

pub const PAGE: NonZeroUsize = NonZeroUsize::new(2).unwrap();

#[derive(Clone, Debug)]
pub struct Row {
    pub label: &'static str,
    pub disabled: bool,
    pub kind: RowKind,
}

impl Item for Row {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.label
    }
    fn label(&self) -> &str {
        self.label
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

pub fn rows(spec: &'static str) -> Vec<Row> {
    spec.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (kind, s) = match (s.strip_prefix('#'), s.strip_prefix('~')) {
                (Some(label), _) => (RowKind::GroupHeader, label),
                (_, Some(label)) => (RowKind::Separator, label),
                _ => (RowKind::Choice, s),
            };
            match s.strip_prefix('!') {
                Some(label) => Row {
                    label,
                    disabled: true,
                    kind,
                },
                None => Row {
                    label: s,
                    disabled: false,
                    kind,
                },
            }
        })
        .collect()
}

pub fn press(key: KeyName<'_>, mods: Mods, now: f64) -> KeyPress<'_> {
    KeyPress {
        key,
        mods,
        repeat: false,
        now,
    }
}

pub const PLAIN: Mods = Mods::NONE;
pub const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};
pub const PRIMARY: Mods = Mods {
    primary: true,
    ..PLAIN
};

pub fn key(
    lb: &mut Listbox<&'static str>,
    rows: &[Row],
    key: KeyName<'_>,
    mods: Mods,
) -> Outcome<&'static str> {
    lb.on_key(rows, &press(key, mods, 0.0), PAGE)
}

pub fn typed(
    lb: &mut Listbox<&'static str>,
    rows: &[Row],
    text: &str,
    now: f64,
) -> Outcome<&'static str> {
    lb.on_key(rows, &press(KeyName::Text(text), PLAIN, now), PAGE)
}

pub fn go(lb: &mut Listbox<&'static str>, rows: &[Row], label: &'static str) {
    let out = lb.apply(
        rows,
        Input::Navigate {
            to: Navigation::To(label),
            selection: NavigationSelection::Preserve,
        },
    );
    assert!(out.handled, "moved to {label}");
}

pub fn active(lb: &Listbox<&'static str>, rows: &[Row]) -> Option<&'static str> {
    lb.active(rows).map(|i| rows[i].label)
}

pub fn selected(lb: &Listbox<&'static str>, rows: &[Row]) -> Vec<&'static str> {
    lb.selected(rows)
        .into_iter()
        .map(|i| rows[i].label)
        .collect()
}
