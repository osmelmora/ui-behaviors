//! Accordion: a list of sections, each a header that expands and collapses its panel. A
//! collapsible, one button that shows and hides one panel, is an accordion of one section.
//!
//! It follows the WAI-ARIA APG Accordion and Disclosure patterns, and vercel-labs/ui's
//! `accordion` and `collapsible` where those leave a choice open. It differs from vercel's in
//! these ways:
//!
//! - The expanded sections are a set of keys, not an ordered list. In single mode,
//!   [`Accordion::new`] and [`Accordion::set_expanded`] keep the first key they are given, as
//!   vercel's `setValue` keeps the first value.
//! - A section's disabled state comes from the app's rows. There is no accordion-wide disabled
//!   option and no separate disabled header: the app disables every row, or one.
//! - Nothing cancels a change. vercel's `onValueChange` and `onOpenChange` can refuse one; here
//!   the app owns the state and calls [`Accordion::set_expanded`] to put it back.
//! - A change carries no reason. vercel's reasons are a trigger press, find in page and the
//!   app's own call, and the app knows the last of these. There is no find in page.
//! - The app's [`Accordion::set_expanded`] replaces the expanded set and has no `openAll` or
//!   `closeAll`. The app builds the set: every enabled key, or none.
//! - A held Enter or Space toggles once. vercel's native button clicks again on each repeated
//!   Enter.
//! - A key with Shift, the primary modifier, Alt or the secondary modifier passes to the app.
//!   vercel's native button also clicks on Shift+Enter.
//! - There is no animation, so a panel has no exiting phase and no completion callback.
//!
//! The arrows, Home and End do nothing, as in vercel's accordion. The APG Accordion pattern
//! lists Enter, Space, Tab and Shift+Tab only.

use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;

use crate::nav;
use crate::{Collection, KeyName, KeyPress, Mods};

/// How many sections can be expanded at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One section at most. Expanding one collapses the other.
    Single {
        /// Whether a press on the expanded section collapses it. With `false`, once a section
        /// is expanded one always is, and its header reads as disabled.
        collapsible: bool,
    },
    /// Any number of sections. Each expands and collapses on its own.
    Multiple,
}

impl Default for Mode {
    /// Single and collapsible, as vercel's defaults are.
    fn default() -> Self {
        Mode::Single { collapsible: true }
    }
}

/// What one user press did: the section it expanded or collapsed, and in single mode the
/// section that expanding it collapsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toggle<K> {
    /// The section the press arrived on.
    pub key: K,
    /// Whether that section is expanded now.
    pub expanded: bool,
    /// The section that collapsed because `key` expanded, in single mode.
    pub collapsed: Option<K>,
}

/// What one key did. Report the toggle to the app, then return `handled` to the renderer.
#[must_use = "report the toggle and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the header's: consume it. `false` lets the renderer pass it on.
    pub handled: bool,
    /// What the key expanded or collapsed. `None` when it changed nothing.
    pub toggled: Option<Toggle<K>>,
}

/// An accordion's behavior state: the keys of the expanded sections and the [`Mode`]. It
/// stores keys, never rows: a method that needs a section's disabled state takes the rows as
/// they are now. A key whose row the app removed stays expanded until something collapses it.
#[derive(Clone, Debug)]
pub struct Accordion<K> {
    expanded: HashSet<K>,
    mode: Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    Toggle,
    Consume,
    Pass,
}

impl<K: Clone + Eq + Hash + Debug> Accordion<K> {
    /// An accordion in `mode` with the sections of `expanded` expanded. Single mode keeps the
    /// first key only. A disabled section can start expanded.
    pub fn new(mode: Mode, expanded: impl IntoIterator<Item = K>) -> Self {
        let mut accordion = Accordion {
            expanded: HashSet::new(),
            mode,
        };
        let _ = accordion.set_expanded(expanded);
        accordion
    }

    /// How many sections can be expanded at once.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The keys of the expanded sections, including any key whose row the app removed.
    pub fn expanded(&self) -> &HashSet<K> {
        &self.expanded
    }

    /// Whether the section holding `key` is expanded.
    pub fn is_expanded(&self, key: &K) -> bool {
        self.expanded.contains(key)
    }

    /// Whether the section holding `key` is expanded and no press can collapse it: single mode
    /// that isn't collapsible. Its header reads as disabled, as the APG pattern asks.
    pub fn locked(&self, key: &K) -> bool {
        self.mode == Mode::Single { collapsible: false } && self.is_expanded(key)
    }

    /// A key that arrived on the header of the section `on`.
    ///
    /// - Enter or Space toggles `on`, as [`Accordion::press`] does. Enter or Space on a header
    ///   that can't toggle is consumed with no change, so it never presses a default button.
    ///   A repeat is consumed.
    /// - A key with Shift, the primary modifier, Alt or the secondary modifier passes, and so
    ///   does every other key, the arrows, Home and End included.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
    ) -> Outcome<K> {
        match keymap(press) {
            Keyed::Pass => Outcome {
                handled: false,
                toggled: None,
            },
            Keyed::Consume => Outcome {
                handled: true,
                toggled: None,
            },
            Keyed::Toggle => Outcome {
                handled: true,
                toggled: self.press(rows, on),
            },
        }
    }

    /// The user pressed the header of the section holding `key`: a pointer press or an
    /// assistive-technology action. It expands a collapsed section, and in single mode
    /// collapses the expanded one, disabled or not. It collapses an expanded section unless it
    /// is [locked](Accordion::locked). A disabled or absent section is refused, and so is a
    /// group header or a separator row: nothing changes and the result is `None`.
    pub fn press<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        key: &K,
    ) -> Option<Toggle<K>> {
        rows.index_of(key).filter(|&i| nav::pickable(rows, i))?;
        if self.is_expanded(key) {
            if self.locked(key) {
                return None;
            }
            self.expanded.remove(key);
            return Some(Toggle {
                key: key.clone(),
                expanded: false,
                collapsed: None,
            });
        }
        let collapsed = match self.mode {
            Mode::Single { .. } => self.expanded.drain().next(),
            Mode::Multiple => None,
        };
        self.expanded.insert(key.clone());
        Some(Toggle {
            key: key.clone(),
            expanded: true,
            collapsed,
        })
    }

    /// The app sets which sections are expanded: an "Expand all" button, a link to a section,
    /// a restored session. It replaces the expanded set, disabled and locked sections
    /// included, and single mode keeps the first key only. Whether the set changed.
    pub fn set_expanded(&mut self, keys: impl IntoIterator<Item = K>) -> bool {
        let keys = keys.into_iter();
        let next: HashSet<K> = match self.mode {
            Mode::Single { .. } => keys.take(1).collect(),
            Mode::Multiple => keys.collect(),
        };
        let changed = next != self.expanded;
        self.expanded = next;
        changed
    }
}

fn keymap(press: &KeyPress<'_>) -> Keyed {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if shift || primary || alt || secondary {
        return Keyed::Pass;
    }
    match press.key {
        KeyName::Enter | KeyName::Space if press.repeat => Keyed::Consume,
        KeyName::Enter | KeyName::Space => Keyed::Toggle,
        _ => Keyed::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Item, RowKind};
    use KeyName::*;

    struct Row {
        key: &'static str,
        enabled: bool,
        kind: RowKind,
    }

    impl Item for Row {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.key
        }
        fn label(&self) -> &str {
            self.key
        }
        fn disabled(&self) -> bool {
            !self.enabled
        }
        fn row_kind(&self) -> RowKind {
            self.kind
        }
    }

    fn rows(spec: &'static str) -> Vec<Row> {
        spec.split(' ')
            .map(|word| {
                let (key, enabled) = match word.strip_suffix('-') {
                    Some(key) => (key, false),
                    None => (word, true),
                };
                Row {
                    key,
                    enabled,
                    kind: RowKind::Choice,
                }
            })
            .collect()
    }

    fn press(key: KeyName<'static>) -> KeyPress<'static> {
        with(Mods::default(), key)
    }

    fn with(mods: Mods, key: KeyName<'static>) -> KeyPress<'static> {
        KeyPress {
            key,
            mods,
            repeat: false,
            now: 0.0,
        }
    }

    fn repeat(key: KeyName<'static>) -> KeyPress<'static> {
        KeyPress {
            repeat: true,
            ..press(key)
        }
    }

    fn expanded(accordion: &Accordion<&'static str>) -> Vec<&'static str> {
        let mut keys: Vec<_> = accordion.expanded().iter().copied().collect();
        keys.sort_unstable();
        keys
    }

    fn opened(key: &'static str, collapsed: Option<&'static str>) -> Option<Toggle<&'static str>> {
        Some(Toggle {
            key,
            expanded: true,
            collapsed,
        })
    }

    fn closed(key: &'static str) -> Option<Toggle<&'static str>> {
        Some(Toggle {
            key,
            expanded: false,
            collapsed: None,
        })
    }

    fn consumed(toggled: Option<Toggle<&'static str>>) -> Outcome<&'static str> {
        Outcome {
            handled: true,
            toggled,
        }
    }

    fn passed() -> Outcome<&'static str> {
        Outcome {
            handled: false,
            toggled: None,
        }
    }

    const SINGLE: Mode = Mode::Single { collapsible: true };
    const ALWAYS_ONE: Mode = Mode::Single { collapsible: false };

    #[test]
    fn single_mode_keeps_one_section_expanded() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(SINGLE, ["A"]);
        assert_eq!(accordion.press(&rows, &"B"), opened("B", Some("A")));
        assert_eq!(expanded(&accordion), ["B"]);
        assert_eq!(accordion.press(&rows, &"B"), closed("B"));
        assert_eq!(expanded(&accordion), [] as [&str; 0]);
    }

    #[test]
    fn multiple_mode_expands_and_collapses_each_section_on_its_own() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(Mode::Multiple, ["A"]);
        assert_eq!(accordion.press(&rows, &"B"), opened("B", None));
        assert_eq!(expanded(&accordion), ["A", "B"]);
        assert_eq!(accordion.press(&rows, &"A"), closed("A"));
        assert_eq!(expanded(&accordion), ["B"]);
    }

    #[test]
    fn without_collapsible_the_expanded_section_stays_expanded_until_another_replaces_it() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(ALWAYS_ONE, ["A"]);
        assert!(accordion.locked(&"A"), "its header reads as disabled");
        assert_eq!(accordion.press(&rows, &"A"), None);
        assert_eq!(expanded(&accordion), ["A"]);
        assert_eq!(accordion.press(&rows, &"B"), opened("B", Some("A")));
        assert!(!accordion.locked(&"A"));
        assert!(accordion.locked(&"B"));
    }

    #[test]
    fn without_collapsible_nothing_is_locked_until_a_section_expands() {
        let rows = rows("A B");
        let mut accordion = Accordion::new(ALWAYS_ONE, []);
        assert!(!accordion.locked(&"A") && !accordion.locked(&"B"));
        assert_eq!(accordion.press(&rows, &"A"), opened("A", None));
        assert!(accordion.locked(&"A"));
    }

    #[test]
    fn only_single_mode_without_collapsible_locks_a_section() {
        for mode in [SINGLE, Mode::Multiple] {
            let accordion = Accordion::new(mode, ["A"]);
            assert!(!accordion.locked(&"A"), "{mode:?}");
        }
    }

    #[test]
    fn a_press_never_toggles_a_disabled_section() {
        let rows = rows("A B- C");
        for mode in [SINGLE, ALWAYS_ONE, Mode::Multiple] {
            let mut accordion = Accordion::new(mode, []);
            assert_eq!(accordion.press(&rows, &"B"), None, "{mode:?}: collapsed");
            let mut accordion = Accordion::new(mode, ["B"]);
            assert_eq!(accordion.press(&rows, &"B"), None, "{mode:?}: expanded");
            assert_eq!(expanded(&accordion), ["B"]);
        }
    }

    #[test]
    fn in_single_mode_expanding_a_section_collapses_a_disabled_one() {
        let rows = rows("A B- C");
        let mut accordion = Accordion::new(SINGLE, ["B"]);
        assert_eq!(accordion.press(&rows, &"C"), opened("C", Some("B")));
        assert_eq!(expanded(&accordion), ["C"]);
    }

    #[test]
    fn a_press_on_an_absent_section_a_group_header_or_a_separator_is_refused() {
        let mut rows = rows("A B C");
        rows[1].kind = RowKind::GroupHeader;
        rows[2].kind = RowKind::Separator;
        let mut accordion = Accordion::new(Mode::Multiple, []);
        for key in ["Z", "B", "C"] {
            assert_eq!(accordion.press(&rows, &key), None, "{key}");
        }
        assert_eq!(expanded(&accordion), [] as [&str; 0]);
    }

    #[test]
    fn a_key_whose_row_is_gone_stays_expanded_and_single_mode_reports_collapsing_it() {
        let mut accordion = Accordion::new(SINGLE, ["A"]);
        let without_a = rows("B C");
        assert!(accordion.is_expanded(&"A"));
        assert_eq!(accordion.press(&without_a, &"B"), opened("B", Some("A")));
    }

    #[test]
    fn set_expanded_replaces_the_set_and_single_mode_keeps_the_first_key() {
        let mut single = Accordion::new(SINGLE, ["A", "B"]);
        assert_eq!(expanded(&single), ["A"], "new keeps the first key too");
        assert!(single.set_expanded(["C", "A"]));
        assert_eq!(expanded(&single), ["C"]);
        let mut multiple = Accordion::new(Mode::Multiple, ["A"]);
        assert!(multiple.set_expanded(["B", "C"]));
        assert_eq!(expanded(&multiple), ["B", "C"]);
    }

    #[test]
    fn set_expanded_reports_whether_the_set_changed() {
        let mut accordion = Accordion::new(Mode::Multiple, ["A", "B"]);
        assert!(
            !accordion.set_expanded(["B", "A"]),
            "the same set, in another order"
        );
        assert!(accordion.set_expanded(["A"]));
        assert!(!accordion.set_expanded(["A"]));
    }

    #[test]
    fn set_expanded_reaches_the_locked_and_disabled_sections_a_press_cannot() {
        let rows = rows("A B-");
        let mut accordion = Accordion::new(ALWAYS_ONE, ["A"]);
        assert_eq!(accordion.press(&rows, &"A"), None);
        assert!(accordion.set_expanded([]), "the locked section collapses");
        assert_eq!(accordion.press(&rows, &"B"), None);
        assert!(
            accordion.set_expanded(["B"]),
            "the disabled section expands"
        );
        assert_eq!(expanded(&accordion), ["B"]);
    }

    #[test]
    fn enter_and_space_toggle_the_section_they_arrive_on() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(SINGLE, []);
        assert_eq!(
            accordion.on_key(&rows, &"B", &press(Enter)),
            consumed(opened("B", None))
        );
        assert_eq!(
            accordion.on_key(&rows, &"B", &press(Space)),
            consumed(closed("B"))
        );
        assert_eq!(
            accordion.on_key(&rows, &"C", &press(Space)),
            consumed(opened("C", None))
        );
    }

    #[test]
    fn enter_and_space_on_a_header_that_cannot_toggle_are_consumed_and_change_nothing() {
        let rows = rows("A B- C");
        let mut accordion = Accordion::new(ALWAYS_ONE, ["A"]);
        for (on, why) in [("A", "locked"), ("B", "disabled"), ("Z", "absent")] {
            for key in [Enter, Space] {
                assert_eq!(
                    accordion.on_key(&rows, &on, &press(key)),
                    consumed(None),
                    "{why} {key:?}"
                );
            }
        }
        assert_eq!(expanded(&accordion), ["A"]);
    }

    #[test]
    fn a_repeated_enter_or_space_is_consumed_and_toggles_nothing() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(Mode::Multiple, []);
        let _ = accordion.on_key(&rows, &"A", &press(Enter));
        for key in [Enter, Space] {
            assert_eq!(
                accordion.on_key(&rows, &"A", &repeat(key)),
                consumed(None),
                "{key:?}"
            );
        }
        assert_eq!(expanded(&accordion), ["A"]);
    }

    #[test]
    fn keys_with_a_modifier_pass() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(SINGLE, []);
        let mods = [
            Mods {
                shift: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ];
        for mods in mods {
            for key in [Enter, Space, Shortcut('a')] {
                assert_eq!(
                    accordion.on_key(&rows, &"A", &with(mods, key)),
                    passed(),
                    "{mods:?} {key:?}"
                );
            }
        }
        assert_eq!(expanded(&accordion), [] as [&str; 0]);
    }

    #[test]
    fn the_arrows_home_end_and_other_keys_pass() {
        let rows = rows("A B C");
        let mut accordion = Accordion::new(SINGLE, ["B"]);
        for key in [
            Up,
            Down,
            Left,
            Right,
            Home,
            End,
            PageUp,
            PageDown,
            Tab,
            Escape,
            Text("a"),
        ] {
            assert_eq!(
                accordion.on_key(&rows, &"B", &press(key)),
                passed(),
                "{key:?}"
            );
        }
        assert_eq!(expanded(&accordion), ["B"]);
    }
}
