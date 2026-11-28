use std::num::NonZeroUsize;

/// A key press, parsed from the renderer's event at the adapter boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPress<'a> {
    pub key: KeyName<'a>,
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
                if !text.trim().is_empty() && !self.mods.primary && !self.mods.alt =>
            {
                Some(text)
            }
            _ => None,
        }
    }
}

/// The keys collection widgets bind. Adapters pass every other key on untouched.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyName<'a> {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Space,
    Escape,
    Tab,
    /// Printable text typed without the primary modifier (Shift allowed: Shift-A is "A").
    Text(&'a str),
    /// A character typed with the primary modifier, lowercased: ⌘A / Ctrl+A is `Shortcut('a')`.
    Shortcut(char),
}

/// Modifiers, already resolved to their platform meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    /// ⌘ on macOS, Ctrl elsewhere.
    pub primary: bool,
    pub alt: bool,
}

/// Which way the layout runs, as the host lays it out. The arrows that go into and out of a
/// nested level follow it: Right opens a submenu left to right, Left right to left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutDirection {
    #[default]
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Backward,
    Forward,
}

/// Where a move goes. Relative moves skip disabled rows.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Navigation<K> {
    Previous,
    Next,
    First,
    Last,
    /// `stride` physical rows on, clamped at the ends whatever the edge policy. Lands on the
    /// farthest enabled row within the stride, else the next enabled row past it.
    Page {
        direction: Direction,
        stride: NonZeroUsize,
    },
    /// A particular row. Disabled rows are refused.
    To(K),
}
