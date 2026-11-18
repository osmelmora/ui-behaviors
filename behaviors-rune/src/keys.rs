use std::fmt::Display;

use behaviors::{KeyName, KeyPress, Mods};
use rune::{Key, KeyEvent, Tx};

/// Control without ⌘ (macOS) and the logo key alone are never ours.
pub(crate) fn press<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<KeyPress<'a>> {
    if (ev.mods.ctrl || ev.mods.logo) && !ev.mods.cmd {
        return None;
    }
    let key = match &ev.key {
        Key::Up => KeyName::Up,
        Key::Down => KeyName::Down,
        Key::Left => KeyName::Left,
        Key::Right => KeyName::Right,
        Key::Home => KeyName::Home,
        Key::End => KeyName::End,
        Key::PageUp => KeyName::PageUp,
        Key::PageDown => KeyName::PageDown,
        Key::Enter => KeyName::Enter,
        Key::Escape => KeyName::Escape,
        Key::Tab => KeyName::Tab,
        // Space arrives as text natively, ⌘Space too; scripts send `Command(' ')`.
        Key::Text(t) if t == " " => KeyName::Space,
        Key::Command(' ') => KeyName::Space,
        Key::Text(t) => KeyName::Text(t),
        Key::Command(c) => KeyName::Shortcut(*c),
        _ => return None,
    };
    Some(KeyPress {
        key,
        mods: mods(ev.mods),
        repeat: tx.key_repeat(),
        now: tx.clock(),
    })
}

pub(crate) fn mods(m: rune::Mods) -> Mods {
    Mods {
        shift: m.shift,
        primary: m.cmd,
        alt: m.alt,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Keys {
    scope: &'static str,
}

impl Keys {
    pub(crate) fn new(scope: &'static str) -> Self {
        debug_assert!(
            !scope.contains('/'),
            "scope {scope:?} must be one key path segment: Rune scopes scrolling by segment"
        );
        Keys { scope }
    }

    pub(crate) fn owner(self) -> &'static str {
        self.scope
    }

    pub(crate) fn popup(self) -> String {
        format!("{}-popup", self.scope)
    }

    pub(crate) fn stack(self) -> String {
        format!("{}/rows", self.scope)
    }

    pub(crate) fn row(self, id: &impl Display) -> String {
        format!("{}/row/{id}", self.scope)
    }

    pub(crate) fn pinned_option(self, id: &impl Display) -> String {
        format!("{}/active/{id}", self.scope)
    }
}
