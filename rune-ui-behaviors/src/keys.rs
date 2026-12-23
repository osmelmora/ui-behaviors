use std::fmt::Display;

use rune::{Direction, Key, KeyEvent, KeyPlatform, Tx};
use ui_behaviors::overlay::{Edge, FocusAt, Part, PopupId};
use ui_behaviors::{KeyName, KeyPress, KeyRelease, LayoutDirection, Mods};

fn key_name(key: &Key) -> Option<KeyName<'_>> {
    Some(match key {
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
        Key::Backspace => KeyName::Backspace,
        Key::Delete => KeyName::Delete,
        Key::Function(1) => KeyName::F1,
        Key::Function(2) => KeyName::F2,
        Key::Function(3) => KeyName::F3,
        Key::Function(4) => KeyName::F4,
        Key::Function(5) => KeyName::F5,
        Key::Function(6) => KeyName::F6,
        Key::Function(7) => KeyName::F7,
        Key::Function(8) => KeyName::F8,
        Key::Function(9) => KeyName::F9,
        Key::Function(10) => KeyName::F10,
        Key::Function(11) => KeyName::F11,
        Key::Function(12) => KeyName::F12,
        // Space arrives as text natively, ⌘Space too; scripts send `Command(' ')`.
        Key::Text(t) if t == " " => KeyName::Space,
        Key::Command(' ') => KeyName::Space,
        Key::Text(t) => KeyName::Text(t),
        Key::Command(c) => KeyName::Shortcut(*c),
        _ => return None,
    })
}

/// Maps Rune's key-down event to [`KeyPress`], preserving [`Mods::secondary`] so widgets can
/// bind or pass through Control (macOS) and Meta (elsewhere).
pub(crate) fn press<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<KeyPress<'a>> {
    Some(KeyPress {
        key: key_name(&ev.key)?,
        mods: mods(ev.mods, tx),
        repeat: tx.key_repeat(),
        now: tx.clock(),
    })
}

/// Maps Rune's key-up event to [`KeyRelease`].
pub(crate) fn release<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<KeyRelease<'a>> {
    Some(KeyRelease {
        key: key_name(&ev.key)?,
        mods: mods(ev.mods, tx),
        now: tx.clock(),
    })
}

/// [`press`], plus Control on text without ⌘ as the primary modifier, for what selects several
/// rows: macOS sends Ctrl+A and Ctrl+Space as `Text` with only `ctrl`, which [`press`] marks
/// with `secondary` and leaves to the app. Off macOS Control already arrives with `cmd`, so
/// this changes nothing there.
pub(crate) fn press_with_control<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<KeyPress<'a>> {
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
            secondary: false,
            ..mods(ev.mods, tx)
        },
        repeat: tx.key_repeat(),
        now: tx.clock(),
    })
}

/// Shows the ring on the focused element after an arrow, Home, End, Page Up or Page Down, as a
/// browser's `:focus-visible` does. Rune shows it by itself only when such a key moves focus. The
/// focus a handler asked for stands, and so does what the handler opens in the same change.
pub(crate) fn show_ring(ev: &KeyEvent, tx: &mut Tx) {
    if let Some(focused) = lacks_ring(ev, tx) {
        tx.return_focus(focused, true);
    }
}

/// The key of the focused element [`show_ring`] shows the ring on.
pub(crate) fn lacks_ring(ev: &KeyEvent, tx: &Tx) -> Option<String> {
    let navigates = matches!(
        ev.key,
        Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
    ) && !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo);
    let asked = tx.blur || tx.cold().is_some_and(|cold| cold.focus_to.is_some());
    if !navigates || asked || tx.focus_visible() {
        return None;
    }
    let focused = tx.focused().filter(|key| !is_unkeyed(key));
    focused.map(str::to_owned)
}

/// `on_key`, which also shows the ring ([`show_ring`]) after a key it handles.
pub(crate) fn shows_ring<S: 'static>(
    on_key: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s, ev, tx| {
        let handled = on_key(s, ev, tx);
        if handled {
            show_ring(ev, tx);
        }
        handled
    }
}

pub(crate) fn rune_dir(dir: LayoutDirection) -> Direction {
    match dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    }
}

/// Rune's modifiers as `ui-behaviors` reads them, on the key platform of `tx`'s runtime: ⌘ is the
/// primary modifier on a Mac, in a browser too, and Ctrl elsewhere. The other of the two is
/// [`Mods::secondary`].
pub(crate) fn mods(m: rune::Mods, tx: &Tx) -> Mods {
    mods_for(m, tx.key_platform() == KeyPlatform::Mac)
}

fn mods_for(m: rune::Mods, macos: bool) -> Mods {
    let secondary = if m.cmd {
        if macos { m.ctrl } else { m.logo }
    } else {
        m.ctrl || m.logo
    };
    Mods {
        shift: m.shift,
        primary: m.cmd,
        alt: m.alt,
        secondary,
    }
}

/// Shows what a key handler changed before it passed the key on. For a Tab that moves focus,
/// Rune's `RuntimeCore::focus_key` answers `FocusKeyOutcome::Local`, on which `input/keys.rs`
/// runs no view unless the handler queued work for the frame, such as a read.
pub(crate) fn run_the_view<S: 'static>(keys: Keys, tx: &mut Tx) {
    tx.read_layout(keys.owner(), |_: &mut S, _, _: &mut Tx| {});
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
        surface_of(self.scope)
    }

    pub(crate) fn stack(self) -> String {
        format!("{}/rows", self.scope)
    }

    pub(crate) fn row(self, id: &impl Display) -> String {
        format!("{}/row/{id}", self.scope)
    }

    pub(crate) fn chip(self, id: &impl Display) -> String {
        format!("{}/chip/{id}", self.scope)
    }

    pub(crate) fn chip_remove(self, id: &impl Display) -> String {
        format!("{}/chip-remove/{id}", self.scope)
    }

    pub(crate) fn group(self, header: &impl Display) -> String {
        format!("{}/group/{header}", self.scope)
    }

    pub(crate) fn tab(self, id: &impl Display) -> String {
        format!("{}/tab/{id}", self.scope)
    }

    pub(crate) fn header(self, id: &impl Display) -> String {
        format!("{}/header/{id}", self.scope)
    }

    pub(crate) fn heading(self, id: &impl Display) -> String {
        format!("{}/heading/{id}", self.scope)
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

    pub(crate) fn tick(self, n: u64) -> String {
        format!("{}/tick/{n}", self.scope)
    }
}

pub(crate) fn surface_of(scope: &str) -> String {
    format!("{scope}{SURFACE}")
}

/// One element holds a hover card wherever it shows, so a surface that unmounts as the card
/// moves to another trigger hands focus to the new surface, not to the trigger it left.
pub(crate) fn hover_card(card: &str) -> String {
    format!("ui-behaviors/hover-card/{card}")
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

#[cfg(test)]
mod tests {
    use rune::{Cx, El, Env, Key, KeyEvent, KeyPlatform, Mods as RuneMods, Runtime, Tx, col, el};
    use ui_behaviors::{KeyName, Mods};

    use super::{mods, mods_for, press, press_with_control, release, shows_ring};

    const PLAIN: RuneMods = RuneMods {
        shift: false,
        ctrl: false,
        alt: false,
        cmd: false,
        logo: false,
    };

    #[test]
    fn mods_maps_secondary_across_platform_and_synthetic_combos() {
        let primary = Mods {
            primary: true,
            ..Mods::NONE
        };
        let secondary = Mods {
            secondary: true,
            ..Mods::NONE
        };
        let primary_and_secondary = Mods {
            primary: true,
            secondary: true,
            ..Mods::NONE
        };
        let all = Mods {
            shift: true,
            primary: true,
            alt: true,
            secondary: true,
        };

        for macos in [true, false] {
            assert_eq!(mods_for(PLAIN, macos), Mods::NONE, "macos={macos}");
            assert_eq!(
                mods_for(RuneMods { cmd: true, ..PLAIN }, macos),
                primary,
                "synthetic cmd, macos={macos}"
            );
            assert_eq!(
                mods_for(
                    RuneMods {
                        ctrl: true,
                        ..PLAIN
                    },
                    macos
                ),
                secondary,
                "ctrl only, macos={macos}"
            );
            assert_eq!(
                mods_for(
                    RuneMods {
                        logo: true,
                        ..PLAIN
                    },
                    macos
                ),
                secondary,
                "logo only, macos={macos}"
            );
            assert_eq!(
                mods_for(
                    RuneMods {
                        ctrl: true,
                        logo: true,
                        ..PLAIN
                    },
                    macos
                ),
                secondary,
                "ctrl+logo without cmd, macos={macos}"
            );
            assert_eq!(
                mods_for(
                    RuneMods {
                        cmd: true,
                        ctrl: true,
                        logo: true,
                        shift: true,
                        alt: true,
                    },
                    macos
                ),
                all,
                "all modifiers, macos={macos}"
            );
        }

        // macOS native ⌘ arrives as `cmd + logo`; off macOS that combination is primary + Meta.
        let cmd_logo = RuneMods {
            cmd: true,
            logo: true,
            ..PLAIN
        };
        assert_eq!(mods_for(cmd_logo, true), primary);
        assert_eq!(mods_for(cmd_logo, false), primary_and_secondary);

        // Linux/Windows native Ctrl arrives as `cmd + ctrl`; on macOS that combination is ⌘ + Ctrl.
        let cmd_ctrl = RuneMods {
            cmd: true,
            ctrl: true,
            ..PLAIN
        };
        assert_eq!(mods_for(cmd_ctrl, false), primary);
        assert_eq!(mods_for(cmd_ctrl, true), primary_and_secondary);

        // Host `mods` reads the runtime's key platform, which a browser on a Mac sets to `Mac`
        // although the build is no macOS one.
        let mut rt = Runtime::new(
            (),
            |_: &(), _: &mut Cx<()>| el().size(10.0, 10.0),
            (20.0, 20.0),
            Env::default(),
        );
        rt.frame(0.0);
        for (platform, macos) in [
            (KeyPlatform::Mac, true),
            (KeyPlatform::Windows, false),
            (KeyPlatform::Linux, false),
        ] {
            rt.set_key_platform(platform);
            rt.update(|_, tx: &mut Tx| {
                for m in [PLAIN, cmd_logo, cmd_ctrl] {
                    assert_eq!(mods(m, tx), mods_for(m, macos), "{platform:?}, {m:?}");
                }
            });
        }
    }

    #[test]
    fn press_release_and_press_with_control_forward_keys_and_modifiers() {
        let mut rt = Runtime::new(
            (),
            |_: &(), _: &mut Cx<()>| el().size(10.0, 10.0),
            (20.0, 20.0),
            Env::default(),
        );
        rt.frame(0.0);
        rt.update(|_, tx: &mut Tx| {
            for (rune_key, expected) in [
                (Key::Backspace, KeyName::Backspace),
                (Key::Delete, KeyName::Delete),
                (Key::Function(1), KeyName::F1),
                (Key::Function(6), KeyName::F6),
                (Key::Function(12), KeyName::F12),
                (Key::Text(" ".into()), KeyName::Space),
                (Key::Command('a'), KeyName::Shortcut('a')),
            ] {
                let ev = KeyEvent {
                    key: rune_key,
                    mods: RuneMods {
                        ctrl: true,
                        ..PLAIN
                    },
                };
                let p = press(&ev, tx).expect("forwarded press");
                assert_eq!(p.key, expected);
                assert!(p.mods.secondary);
                assert!(!p.mods.primary);

                let r = release(&ev, tx).expect("forwarded release");
                assert_eq!(r.key, expected);
                assert!(r.mods.secondary);
                assert!(!r.mods.primary);
            }

            let unsupported = KeyEvent {
                key: Key::Function(13),
                mods: PLAIN,
            };
            assert!(press(&unsupported, tx).is_none());
            assert!(release(&unsupported, tx).is_none());

            let ctrl_a = KeyEvent {
                key: Key::Text("a".into()),
                mods: RuneMods {
                    ctrl: true,
                    ..PLAIN
                },
            };
            let mapped = press_with_control(&ctrl_a, tx).expect("Ctrl+A mapped");
            assert_eq!(mapped.key, KeyName::Shortcut('a'));
            assert!(mapped.mods.primary);
            assert!(!mapped.mods.secondary);
        });
    }

    #[test]
    fn a_key_a_handler_takes_shows_the_ring_and_leaves_focus_the_handler_asked_for() {
        fn takes(moves: bool) -> impl Fn(&mut bool, &KeyEvent, &mut Tx) -> bool {
            move |takes, _, tx| {
                if moves {
                    tx.return_focus("other", false);
                }
                *takes
            }
        }
        fn view(_: &bool, _: &mut Cx<bool>) -> El {
            let button = |key: &'static str| el().key(key).size(20.0, 20.0).focusable(true);
            col()
                .child(button("bare").on_key(takes(false)))
                .child(button("ringed").on_key(shows_ring(takes(false))))
                .child(button("moves").on_key(shows_ring(takes(true))))
                .child(button("other"))
        }
        let alt = RuneMods { alt: true, ..PLAIN };
        for (on, taken, mods, expected) in [
            // Rune's own rule, and the reason for `shows_ring`.
            ("bare", true, PLAIN, ("bare", false)),
            ("ringed", true, PLAIN, ("ringed", true)),
            ("ringed", false, PLAIN, ("ringed", false)),
            ("ringed", true, alt, ("ringed", false)),
            ("moves", true, PLAIN, ("other", false)),
        ] {
            let mut rt = Runtime::new(taken, view, (100.0, 100.0), Env::default());
            rt.frame(0.0);
            rt.update(|_, tx: &mut Tx| tx.focus(on, false));
            rt.frame(0.0);
            rt.key(KeyEvent {
                key: Key::Down,
                mods,
            });
            rt.frame(0.0);
            let elements = rt.elements();
            let focused = elements.iter().find(|e| e.focused).expect("focus");
            let shown = (focused.key.as_deref().unwrap(), focused.focus_visible);
            assert_eq!(shown, expected, "{on}, taken: {taken}, {mods:?}");
        }
    }
}
