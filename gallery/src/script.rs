//! A story's script: a short list of keys, each with a label. The same steps drive the
//! story's R trigger on the stage, the headless replay behind the reader column, and the
//! keycaps of a recorded video, so the three can't drift apart.

use rune::{Key, KeyEvent, Mods};

/// A key a step presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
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
    Backspace,
    /// The Menu key, which opens a context menu.
    Menu,
    F10,
    /// Typed text, one key per call.
    Text(&'static str),
}

/// One step: a key, its modifiers, what it is for, and how long the story runs on before the
/// next step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub press: Press,
    pub shift: bool,
    pub alt: bool,
    pub cmd: bool,
    pub ctrl: bool,
    pub label: &'static str,
    /// Seconds from this key to the next step's.
    pub hold: f64,
}

/// The time between steps, unless a step holds longer.
pub const GAP: f64 = 0.7;

/// How long the story runs before its first key, so a replay shows where it starts.
pub const LEAD: f64 = 0.6;

impl Step {
    pub const fn key(press: Press, label: &'static str) -> Step {
        Step {
            press,
            shift: false,
            alt: false,
            cmd: false,
            ctrl: false,
            label,
            hold: GAP,
        }
    }

    pub const fn shift(self) -> Step {
        Step {
            shift: true,
            ..self
        }
    }

    pub const fn alt(self) -> Step {
        Step { alt: true, ..self }
    }

    pub const fn cmd(self) -> Step {
        Step { cmd: true, ..self }
    }

    pub const fn ctrl(self) -> Step {
        Step { ctrl: true, ..self }
    }

    /// Runs on this long after the key before the next step.
    pub const fn hold(self, secs: f64) -> Step {
        Step { hold: secs, ..self }
    }

    /// The key as Rune delivers it.
    pub fn event(&self) -> KeyEvent {
        let key = match self.press {
            Press::Up => Key::Up,
            Press::Down => Key::Down,
            Press::Left => Key::Left,
            Press::Right => Key::Right,
            Press::Home => Key::Home,
            Press::End => Key::End,
            Press::PageUp => Key::PageUp,
            Press::PageDown => Key::PageDown,
            Press::Enter => Key::Enter,
            Press::Space => Key::Text(" ".into()),
            Press::Escape => Key::Escape,
            Press::Tab => Key::Tab,
            Press::Backspace => Key::Backspace,
            Press::Menu => Key::ContextMenu,
            Press::F10 => Key::Function(10),
            Press::Text(t) if self.cmd => {
                Key::Command(t.chars().next().unwrap_or(' ').to_ascii_lowercase())
            }
            Press::Text(t) => Key::Text(t.into()),
        };
        KeyEvent {
            key,
            mods: Mods {
                shift: self.shift,
                cmd: self.cmd,
                alt: self.alt,
                ctrl: self.ctrl,
                logo: false,
            },
        }
    }

    /// The key as a person reads it on a keycap: ⇧⌥⌃⌘ then the key.
    pub fn caps(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push('⌃');
        }
        if self.alt {
            s.push('⌥');
        }
        if self.shift {
            s.push('⇧');
        }
        if self.cmd {
            s.push('⌘');
        }
        s.push_str(match self.press {
            Press::Up => "↑",
            Press::Down => "↓",
            Press::Left => "←",
            Press::Right => "→",
            Press::Home => "Home",
            Press::End => "End",
            Press::PageUp => "PgUp",
            Press::PageDown => "PgDn",
            Press::Enter => "↩",
            Press::Space => "Space",
            Press::Escape => "Esc",
            Press::Tab => "Tab",
            Press::Backspace => "⌫",
            Press::Menu => "Menu",
            Press::F10 => "F10",
            Press::Text(t) => t,
        });
        s
    }

    /// The key as a physical chord in a `--script` file (`"down"`, `"shift+tab"`), for a
    /// recording's keycaps.
    pub fn chord(&self) -> String {
        let name = match self.press {
            Press::Up => "up".to_owned(),
            Press::Down => "down".to_owned(),
            Press::Left => "left".to_owned(),
            Press::Right => "right".to_owned(),
            Press::Home => "home".to_owned(),
            Press::End => "end".to_owned(),
            Press::PageUp => "pageup".to_owned(),
            Press::PageDown => "pagedown".to_owned(),
            Press::Enter => "enter".to_owned(),
            Press::Space => "space".to_owned(),
            Press::Escape => "escape".to_owned(),
            Press::Tab => "tab".to_owned(),
            Press::Backspace => "backspace".to_owned(),
            Press::Menu => "contextmenu".to_owned(),
            Press::F10 => "f10".to_owned(),
            Press::Text(t) => t.to_lowercase(),
        };
        let mut mods = Vec::new();
        if self.ctrl {
            mods.push("ctrl");
        }
        if self.alt {
            mods.push("alt");
        }
        if self.shift {
            mods.push("shift");
        }
        if self.cmd {
            mods.push("cmd");
        }
        mods.push(&name);
        mods.join("+")
    }
}

/// When each step's key goes down, in seconds from the replay's start.
pub fn times(steps: &[Step]) -> Vec<f64> {
    let mut at = LEAD;
    steps
        .iter()
        .map(|s| {
            let t = at;
            at += s.hold;
            t
        })
        .collect()
}

/// When the last step has run its hold.
pub fn end(steps: &[Step]) -> f64 {
    LEAD + steps.iter().map(|s| s.hold).sum::<f64>()
}
