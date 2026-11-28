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
