use std::fmt::Display;

use behaviors::overlay::{Edge, FocusAt, Part, PopupId};
use behaviors::{KeyName, KeyPress, LayoutDirection, Mods};
use rune::{Direction, Key, KeyEvent, Tx};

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

/// [`press`], plus Control on text without ⌘ as the primary modifier: macOS sends a tree's
/// Ctrl+A and Ctrl+Space as `Text` with only `ctrl`, which [`press`] leaves to the app. Off
/// macOS Control already arrives with `cmd`, so this changes nothing there.
pub(crate) fn tree_press<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<KeyPress<'a>> {
    if !(ev.mods.ctrl && !ev.mods.cmd && !ev.mods.logo) {
        return press(ev, tx);
    }
    let Key::Text(t) = &ev.key else {
        return None;
    };
    let mut chars = t.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    let key = match c {
        ' ' => KeyName::Space,
        c => KeyName::Shortcut(c.to_lowercase().next().unwrap_or(c)),
    };
    Some(KeyPress {
        key,
        mods: Mods {
            primary: true,
            ..mods(ev.mods)
        },
        repeat: tx.key_repeat(),
        now: tx.clock(),
    })
}

pub(crate) fn rune_dir(dir: LayoutDirection) -> Direction {
    match dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    }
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

const SURFACE: &str = "-popup";
const EDGE_START: &str = "-start";
const EDGE_END: &str = "-end";
const TOOLTIP: &str = "-tooltip";

impl Keys {
    pub(crate) fn new(scope: &'static str) -> Self {
        debug_assert!(
            !scope.contains('/'),
            "scope {scope:?} must be one key path segment: Rune scopes scrolling by segment"
        );
        debug_assert!(
            [SURFACE, EDGE_START, EDGE_END, TOOLTIP]
                .iter()
                .all(|suffix| !scope.ends_with(suffix)),
            "scope {scope:?} ends like the key of a popup's part"
        );
        Keys { scope }
    }

    pub(crate) fn owner(self) -> &'static str {
        self.scope
    }

    pub(crate) fn id(self) -> PopupId {
        PopupId(self.scope)
    }

    pub(crate) fn part(self, name: &str) -> String {
        format!("{}/{name}", self.scope)
    }

    pub(crate) fn title(self) -> String {
        self.part("title")
    }

    pub(crate) fn description(self) -> String {
        self.part("description")
    }

    pub(crate) fn edge(self, edge: Edge) -> String {
        match edge {
            Edge::Start => format!("{}{EDGE_START}", self.scope),
            Edge::End => format!("{}{EDGE_END}", self.scope),
        }
    }

    pub(crate) fn tooltip(self) -> String {
        format!("{}{TOOLTIP}", self.scope)
    }

    pub(crate) fn popup(self) -> String {
        format!("{}{SURFACE}", self.scope)
    }

    pub(crate) fn stack(self) -> String {
        format!("{}/rows", self.scope)
    }

    pub(crate) fn row(self, id: &impl Display) -> String {
        format!("{}/row/{id}", self.scope)
    }

    pub(crate) fn tab(self, id: &impl Display) -> String {
        format!("{}/tab/{id}", self.scope)
    }

    pub(crate) fn thumb(self, index: usize) -> String {
        format!("{}/thumb/{index}", self.scope)
    }

    pub(crate) fn panel(self, id: &impl Display) -> String {
        format!("{}/panel/{id}", self.scope)
    }

    pub(crate) fn pinned_option(self, id: &impl Display) -> String {
        format!("{}/active/{id}", self.scope)
    }

    pub(crate) fn submenu(self, trigger: &impl Display) -> String {
        format!("{}/sub/{trigger}", self.scope)
    }

    pub(crate) fn point_anchor(self) -> String {
        self.part("at")
    }

    pub(crate) fn right_click_observer(self) -> String {
        self.part("right-clicks")
    }

    pub(crate) fn tick(self, n: u64) -> String {
        format!("{}/tick/{n}", self.scope)
    }
}

/// Rune names an unkeyed element `#n`, its index among its siblings, so two of them under
/// different parents read alike.
pub(crate) fn is_unkeyed(focused: &str) -> bool {
    focused.starts_with('#')
}

pub(crate) fn focus_at(focused: Option<&str>) -> FocusAt<'_> {
    let Some(key) = focused else {
        return FocusAt::Nothing;
    };
    if is_unkeyed(key) {
        return FocusAt::Unkeyed;
    }
    let part = if let Some((scope, _)) = key.split_once('/') {
        Part::Content(scope)
    } else if let Some(scope) = key.strip_suffix(SURFACE) {
        Part::Surface(scope)
    } else if let Some(scope) = key.strip_suffix(EDGE_START) {
        Part::Edge(scope, Edge::Start)
    } else if let Some(scope) = key.strip_suffix(EDGE_END) {
        Part::Edge(scope, Edge::End)
    } else {
        Part::Other
    };
    FocusAt::Element { key, part }
}
