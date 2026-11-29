use std::num::NonZeroUsize;

/// A key press, parsed from the renderer's event at the adapter boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPress<'a> {
    /// Which key went down.
    pub key: KeyName<'a>,
    /// The modifiers held with it.
    pub mods: Mods,
    /// The OS is auto-repeating a held key.
    pub repeat: bool,
    /// When the key arrived, in seconds on the renderer's clock.
    pub now: f64,
}

impl<'a> KeyPress<'a> {
    pub(crate) fn typed(&self) -> Option<&'a str> {
        match self.key {
            KeyName::Text(text)
                if !text.trim().is_empty()
                    && !self.mods.primary
                    && !self.mods.alt
                    && !self.mods.secondary =>
            {
                Some(text)
            }
            _ => None,
        }
    }
}

/// A key release, parsed from the renderer's event at the adapter boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyRelease<'a> {
    /// Which key came up.
    pub key: KeyName<'a>,
    /// The modifiers held when it came up.
    pub mods: Mods,
    /// When the release arrived, in seconds on the renderer's clock.
    pub now: f64,
}

/// The keys widgets bind. Adapters pass every other key on untouched.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyName<'a> {
    /// The Up arrow.
    Up,
    /// The Down arrow.
    Down,
    /// The Left arrow.
    Left,
    /// The Right arrow.
    Right,
    /// The Home key.
    Home,
    /// The End key.
    End,
    /// The Page Up key.
    PageUp,
    /// The Page Down key.
    PageDown,
    /// Return or Enter.
    Enter,
    /// The space bar, with any modifiers. An adapter sends it as this, not as `Text`.
    Space,
    /// The Escape key.
    Escape,
    /// The Tab key. Shift-Tab is Tab with `mods.shift`.
    Tab,
    /// The Backspace key (Delete on macOS keyboards).
    Backspace,
    /// The forward Delete key.
    Delete,
    /// The F1 function key.
    F1,
    /// The F2 function key.
    F2,
    /// The F3 function key.
    F3,
    /// The F4 function key.
    F4,
    /// The F5 function key.
    F5,
    /// The F6 function key.
    F6,
    /// The F7 function key.
    F7,
    /// The F8 function key.
    F8,
    /// The F9 function key.
    F9,
    /// The F10 function key.
    F10,
    /// The F11 function key.
    F11,
    /// The F12 function key.
    F12,
    /// Printable text typed without the primary modifier (Shift allowed: Shift-A is "A").
    Text(&'a str),
    /// A character typed with the primary modifier, lowercased: ⌘A / Ctrl+A is `Shortcut('a')`.
    Shortcut(char),
}

/// Modifiers, already resolved to their platform meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Shift is held.
    pub shift: bool,
    /// ⌘ on macOS, Ctrl elsewhere.
    pub primary: bool,
    /// Alt is held: Option on macOS.
    pub alt: bool,
    /// The modifier `primary` does not cover: Ctrl on macOS, Meta (Win/Super) elsewhere.
    pub secondary: bool,
}

impl Mods {
    /// No modifiers held.
    pub const NONE: Mods = Mods {
        shift: false,
        primary: false,
        alt: false,
        secondary: false,
    };
}

/// Which way the layout runs, as the host lays it out. The arrows that go into and out of a
/// nested level follow it: Right opens a submenu left to right, Left right to left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutDirection {
    /// Left to right, as in English. The default.
    #[default]
    LeftToRight,
    /// Right to left, as in Arabic and Hebrew.
    RightToLeft,
}

/// Which way along an order a move goes: Tab or Shift-Tab, Page Down or Page Up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Toward the start: Shift-Tab, Page Up.
    Backward,
    /// Toward the end: Tab, Page Down.
    Forward,
}

/// Where a move goes. Relative moves skip disabled rows.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Navigation<K> {
    /// The enabled row before the active one, or the last when none is active. From the first
    /// enabled row it wraps or stays put, as the widget's [`Edge`](crate::Edge) says.
    Previous,
    /// The enabled row after the active one, or the first when none is active. From the last
    /// enabled row it wraps or stays put, as the widget's [`Edge`](crate::Edge) says.
    Next,
    /// The first enabled row.
    First,
    /// The last enabled row.
    Last,
    /// `stride` physical rows on, clamped at the ends whatever the edge policy. Lands on the
    /// farthest enabled row within the stride, else the next enabled row past it.
    Page {
        /// Which way the page goes.
        direction: Direction,
        /// How many rows a page spans, disabled ones counted.
        stride: NonZeroUsize,
    },
    /// A particular row. Disabled rows are refused.
    To(K),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: KeyName<'_>, mods: Mods) -> KeyPress<'_> {
        KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        }
    }

    #[test]
    fn typed_rejects_secondary_modifier_and_non_text_keys() {
        let secondary = Mods {
            secondary: true,
            ..Mods::NONE
        };
        assert_eq!(press(KeyName::Text("a"), Mods::NONE).typed(), Some("a"));
        assert_eq!(
            press(
                KeyName::Text("A"),
                Mods {
                    shift: true,
                    ..Mods::NONE
                }
            )
            .typed(),
            Some("A")
        );
        assert_eq!(press(KeyName::Text("a"), secondary).typed(), None);
        for key in [
            KeyName::Backspace,
            KeyName::Delete,
            KeyName::F1,
            KeyName::F12,
        ] {
            assert_eq!(press(key, Mods::NONE).typed(), None);
        }
    }
}
