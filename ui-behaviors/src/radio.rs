//! A radio group holds radios of which one at most is checked, behind one Tab stop, as the
//! WAI-ARIA APG radio group pattern has it. An arrow moves focus to the next or previous enabled
//! radio and checks it, and Space checks the focused radio.
//!
//! A segmented control is a radio group with another look. vercel-labs/ui builds its segmented
//! control on its radio group's own code, and the control's orientation changes only what a
//! screen reader reads and how it is styled. The arrows of both axes move either way. So it has
//! no type here. A host draws a [`RadioGroup`] as a row or a column of segments.
//!
//! Ported from `radio` and `segmented-control` in vercel-labs/ui at `35162ea`. It differs from
//! the source in these ways:
//!
//! - Space checks the radio on its press. The source checks on its release, as a web button
//!   does.
//! - Enter is passed on. The source submits the form around the group. A host gives Enter to its
//!   own default action.
//! - The app checks a radio as a press does, so [`RadioGroup::check`] refuses a disabled radio
//!   and a key no radio holds. The source's controlled `value` takes any string.
//! - The source's read-only group, its disabled group, its form name, submission, reset and
//!   restore, and the segmented control's sliding indicator are left out. The app disables a
//!   group by disabling every radio.

use std::fmt::Debug;
use std::hash::Hash;

use crate::nav::{self, Disabled, PageWithNoRow, Policy};
use crate::{
    ActivationSelection, Collection, Edge, Effect, KeyName, KeyPress, LayoutDirection, Mods,
    NavigationSelection, Ordered, Orientation, Selection, Step,
};

/// What one key did. Carry out the effects, then return `handled` to the renderer.
#[must_use = "carry out the effects and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the group's, and the renderer consumes it. `false` lets the renderer pass it
    /// on.
    pub handled: bool,
    /// The radio checked now, when this key checked another one.
    pub changed: Option<K>,
    /// `Focus` (always visible) and `Reveal` of the radio an arrow moved to.
    pub effects: Vec<Effect<K>>,
}

/// A radio group's behavior state. It holds the checked radio's key and what the arrows do at
/// the ends. It stores a key, never rows, and every method takes the rows as they are now.
#[derive(Clone, Debug)]
pub struct RadioGroup<K> {
    checked: Selection<K>,
    edge: Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    Move(Step),
    Check,
    Consume,
    Pass,
}

impl<K: Clone + Eq + Hash + Debug> Default for RadioGroup<K> {
    fn default() -> Self {
        RadioGroup::new()
    }
}

impl<K: Clone + Eq + Hash + Debug> RadioGroup<K> {
    /// No radio checked, and arrows that wrap from the last enabled radio to the first.
    pub fn new() -> Self {
        RadioGroup {
            checked: Selection::single(true),
            edge: Edge::Wrap,
        }
    }

    /// `Edge::Clamp` stops the arrows at the first and last enabled radio.
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// The checked radio's key, whatever the rows hold now. It stays when the app removes or
    /// disables that radio, until a user or the app checks another one or clears it.
    pub fn checked(&self) -> Option<&K> {
        self.checked.stored_keys().next()
    }

    /// Whether row `index` reads as checked, which it does when it holds the checked key. A
    /// disabled radio reads as checked too, as a disabled native radio does. A group header or a separator never does.
    /// `index` is below `rows.len()`.
    pub fn is_checked<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        nav::takes(Disabled::Focus, rows, index) && self.checked.stored_contains(&rows.key(index))
    }

    /// The radio that holds the group's one Tab stop. That is the checked radio when it is
    /// listed and enabled, else the first enabled radio. `None` when no radio is enabled, as in a group of
    /// no radios.
    ///
    /// While focus is on a radio, the host keeps the stop on that radio, so Tab and Shift+Tab
    /// leave the group from where focus is.
    pub fn tab_stop<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.checked
            .selected(rows)
            .first()
            .copied()
            .or_else(|| (0..rows.len()).find(|&i| nav::pickable(rows, i)))
    }

    /// A key that arrived on the focused radio `on`, in a window laid out in `dir`.
    ///
    /// - Down and Right move focus to the next enabled radio, and Up and Left to the previous
    ///   one, whatever way the radios are laid out. Right to left swaps Left and Right. The edge
    ///   decides the ends. The move checks the radio it lands on. It reports `Focus` and
    ///   `Reveal` of that radio, and `changed` unless that radio was checked already. A move that lands on `on` is
    ///   consumed with no effect and checks nothing.
    /// - Space checks `on` unless it is disabled. A repeat is consumed.
    /// - A key with Shift, the primary modifier, Alt or the secondary modifier passes, and so
    ///   does every key not named above: Enter, Home, End, the page keys, Tab, Escape and typed
    ///   text.
    ///
    /// An arrow on an `on` that `rows` no longer holds moves from the radio with the Tab stop.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let mut out = Outcome {
            handled: true,
            changed: None,
            effects: Vec::new(),
        };
        match keymap(press, dir) {
            Keyed::Pass => out.handled = false,
            Keyed::Consume => {}
            Keyed::Check => {
                if self.check(rows, on) {
                    out.changed = Some(on.clone());
                }
            }
            Keyed::Move(step) => {
                let Some(at) = rows.index_of(on).or_else(|| self.tab_stop(rows)) else {
                    return out;
                };
                let policy = Policy {
                    disabled: Disabled::Skip,
                    edge: self.edge,
                    page_with_no_row: PageWithNoRow::First,
                };
                let to = policy.land(rows, Some(at), &step.navigation());
                let Some(to) = to.filter(|&to| to != at) else {
                    return out;
                };
                let target = rows.key(to);
                let follows = NavigationSelection::Policy;
                if self
                    .checked
                    .navigate_at(&Ordered::new(rows), Some(at), to, follows)
                {
                    out.changed = Some(target.clone());
                }
                out.effects = vec![
                    Effect::Focus {
                        target: target.clone(),
                        visible: true,
                    },
                    Effect::Reveal { target },
                ];
            }
        }
        out
    }

    /// Checks the radio holding `key`: a press on it, an assistive-technology Click, or the app.
    /// Returns whether the checked radio changed. A disabled radio, a key no radio holds, a
    /// group header and a separator are refused, and nothing changes. Focus does not move.
    pub fn check<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) -> bool {
        self.checked
            .activate(&Ordered::new(rows), None, key, ActivationSelection::Replace)
    }

    /// Checks no radio, as the app's reset to no value does. Returns whether a radio was
    /// checked.
    pub fn clear(&mut self) -> bool {
        self.checked.clear()
    }
}

fn keymap(press: &KeyPress<'_>, dir: LayoutDirection) -> Keyed {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if shift || primary || alt || secondary {
        return Keyed::Pass;
    }
    let along = match press.key {
        KeyName::Space if press.repeat => return Keyed::Consume,
        KeyName::Space => return Keyed::Check,
        KeyName::Up | KeyName::Down => Orientation::Vertical,
        KeyName::Left | KeyName::Right => Orientation::Horizontal,
        _ => return Keyed::Pass,
    };
    Step::from_key(press.key, along, dir).map_or(Keyed::Pass, Keyed::Move)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;
    use KeyName::*;
    use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};

    struct Row {
        key: &'static str,
        enabled: bool,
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
    }

    fn rows(spec: &'static str) -> Vec<Row> {
        spec.split(' ')
            .map(|word| match word.strip_suffix('-') {
                Some(key) => Row {
                    key,
                    enabled: false,
                },
                None => Row {
                    key: word,
                    enabled: true,
                },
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

    fn moved(to: &'static str, changed: Option<&'static str>) -> Outcome<&'static str> {
        Outcome {
            handled: true,
            changed,
            effects: vec![
                Effect::Focus {
                    target: to,
                    visible: true,
                },
                Effect::Reveal { target: to },
            ],
        }
    }

    fn consumed(changed: Option<&'static str>) -> Outcome<&'static str> {
        Outcome {
            handled: true,
            changed,
            effects: Vec::new(),
        }
    }

    fn passed() -> Outcome<&'static str> {
        Outcome {
            handled: false,
            changed: None,
            effects: Vec::new(),
        }
    }

    fn stop(group: &RadioGroup<&'static str>, rows: &[Row]) -> Option<&'static str> {
        group.tab_stop(rows).map(|i| rows[i].key)
    }

    fn checked_rows(group: &RadioGroup<&'static str>, rows: &[Row]) -> Vec<&'static str> {
        (0..rows.len())
            .filter(|&i| group.is_checked(rows, i))
            .map(|i| rows[i].key)
            .collect()
    }

    fn checking(rows: &[Row], key: &'static str) -> RadioGroup<&'static str> {
        let mut group = RadioGroup::new();
        assert!(group.check(rows, &key), "the fixture checks {key}");
        group
    }

    #[test]
    fn with_nothing_checked_the_first_enabled_radio_holds_the_tab_stop() {
        let group = RadioGroup::new();
        assert_eq!(stop(&group, &rows("A B C")), Some("A"));
        assert_eq!(stop(&group, &rows("A- B- C")), Some("C"));
        assert_eq!(stop(&group, &rows("A- B-")), None, "no radio is enabled");
        assert_eq!(stop(&group, &[]), None, "a group of no radios");
        assert_eq!(group.checked(), None);
    }

    #[test]
    fn the_checked_radio_holds_the_tab_stop_while_listed_and_enabled() {
        let group = checking(&rows("A B C"), "C");
        assert_eq!(stop(&group, &rows("A B C")), Some("C"));
        assert_eq!(
            stop(&group, &rows("A- B C-")),
            Some("B"),
            "disabled: the first enabled radio"
        );
        assert_eq!(
            stop(&group, &rows("A- B")),
            Some("B"),
            "removed: the first enabled radio"
        );
        assert_eq!(stop(&group, &rows("A B C")), Some("C"), "listed again");
    }

    #[test]
    fn a_checked_radio_the_app_disables_still_reads_as_checked() {
        let group = checking(&rows("A B C"), "B");
        assert_eq!(checked_rows(&group, &rows("A B- C")), ["B"]);
        assert_eq!(group.checked(), Some(&"B"));
        assert_eq!(
            checked_rows(&group, &rows("A C")),
            Vec::<&str>::new(),
            "no radio reads as checked when none holds the key"
        );
        assert_eq!(group.checked(), Some(&"B"), "the key stays");
    }

    #[test]
    fn every_arrow_moves_to_the_next_or_previous_enabled_radio_and_checks_it() {
        let rows = rows("A B- C D");
        let mut group = RadioGroup::new();
        for (on, key, to) in [
            ("A", Down, "C"),
            ("C", Right, "D"),
            ("D", Up, "C"),
            ("C", Left, "A"),
        ] {
            assert_eq!(
                group.on_key(&rows, &on, &press(key), Ltr),
                moved(to, Some(to)),
                "{key:?} from {on}"
            );
            assert_eq!(checked_rows(&group, &rows), [to]);
        }
    }

    #[test]
    fn right_to_left_swaps_left_and_right_and_leaves_up_and_down() {
        let rows = rows("A B C");
        for (key, to) in [(Left, "C"), (Right, "A"), (Down, "C"), (Up, "A")] {
            let mut group = RadioGroup::new();
            assert_eq!(
                group.on_key(&rows, &"B", &press(key), Rtl),
                moved(to, Some(to)),
                "{key:?}"
            );
        }
    }

    #[test]
    fn arrows_wrap_past_the_enabled_ends_by_default() {
        let rows = rows("A- B C D-");
        let mut group = RadioGroup::new();
        assert_eq!(
            group.on_key(&rows, &"C", &press(Down), Ltr),
            moved("B", Some("B"))
        );
        assert_eq!(
            group.on_key(&rows, &"B", &press(Up), Ltr),
            moved("C", Some("C"))
        );
    }

    #[test]
    fn clamped_arrows_stop_at_the_enabled_ends_and_check_nothing_there() {
        let rows = rows("A- B C D-");
        let mut group = RadioGroup::new().with_edge(Edge::Clamp);
        assert_eq!(group.on_key(&rows, &"C", &press(Down), Ltr), consumed(None));
        assert_eq!(group.on_key(&rows, &"B", &press(Left), Ltr), consumed(None));
        assert_eq!(group.checked(), None);
        assert_eq!(
            group.on_key(&rows, &"B", &press(Right), Ltr),
            moved("C", Some("C"))
        );
    }

    #[test]
    fn a_move_that_lands_where_it_started_checks_nothing() {
        let rows = rows("A B-");
        let mut group = RadioGroup::new();
        assert_eq!(group.on_key(&rows, &"A", &press(Down), Ltr), consumed(None));
        assert_eq!(group.checked(), None);
    }

    #[test]
    fn an_arrow_onto_the_checked_radio_moves_focus_and_changes_nothing() {
        let rows = rows("A B C");
        let mut group = checking(&rows, "B");
        assert_eq!(
            group.on_key(&rows, &"A", &press(Right), Ltr),
            moved("B", None)
        );
    }

    #[test]
    fn space_checks_the_radio_it_arrives_on_once() {
        let rows = rows("A B- C");
        let mut group = RadioGroup::new();
        assert_eq!(
            group.on_key(&rows, &"C", &press(Space), Ltr),
            consumed(Some("C"))
        );
        assert_eq!(
            group.on_key(&rows, &"C", &press(Space), Ltr),
            consumed(None)
        );
        let held = KeyPress {
            repeat: true,
            ..press(Space)
        };
        assert_eq!(group.on_key(&rows, &"A", &held, Ltr), consumed(None));
        assert_eq!(
            group.on_key(&rows, &"B", &press(Space), Ltr),
            consumed(None),
            "a disabled radio is never checked"
        );
        assert_eq!(checked_rows(&group, &rows), ["C"]);
    }

    #[test]
    fn keys_with_a_modifier_pass() {
        let mods = [
            Mods {
                shift: true,
                ..Mods::default()
            },
            Mods {
                primary: true,
                ..Mods::default()
            },
            Mods {
                alt: true,
                ..Mods::default()
            },
            Mods {
                secondary: true,
                ..Mods::default()
            },
        ];
        let rows = rows("A B C");
        let mut group = RadioGroup::new();
        for mods in mods {
            for key in [Up, Down, Left, Right, Space, Text("b"), Shortcut('b')] {
                assert_eq!(
                    group.on_key(&rows, &"A", &with(mods, key), Ltr),
                    passed(),
                    "{mods:?} {key:?}"
                );
            }
        }
        assert_eq!(group.checked(), None);
    }

    #[test]
    fn keys_the_pattern_gives_no_meaning_pass() {
        let rows = rows("A B C");
        let mut group = RadioGroup::new();
        for key in [Enter, Home, End, PageUp, PageDown, Tab, Escape, Text("c")] {
            assert_eq!(
                group.on_key(&rows, &"A", &press(key), Ltr),
                passed(),
                "{key:?}"
            );
        }
        assert_eq!(group.checked(), None);
    }

    #[test]
    fn check_refuses_a_disabled_or_absent_radio() {
        let rows = rows("A B- C");
        let mut group = checking(&rows, "A");
        assert!(!group.check(&rows, &"B"));
        assert!(!group.check(&rows, &"Z"));
        assert!(
            !group.check(&rows, &"A"),
            "checking it again changes nothing"
        );
        assert_eq!(checked_rows(&group, &rows), ["A"]);
        assert!(group.check(&rows, &"C"));
        assert_eq!(checked_rows(&group, &rows), ["C"]);
    }

    #[test]
    fn clear_checks_no_radio() {
        let rows = rows("A B C");
        let mut group = checking(&rows, "B");
        assert!(group.clear());
        assert!(!group.clear());
        assert_eq!(group.checked(), None);
        assert_eq!(stop(&group, &rows), Some("A"));
    }

    #[test]
    fn a_key_on_a_radio_no_longer_listed() {
        let rows = rows("A B C");
        let mut group = checking(&rows, "B");
        assert_eq!(
            group.on_key(&rows, &"Z", &press(Down), Ltr),
            moved("C", Some("C")),
            "an arrow moves from the radio with the Tab stop"
        );
        assert_eq!(
            group.on_key(&rows, &"Z", &press(Space), Ltr),
            consumed(None),
            "Space checks nothing"
        );
        let mut empty = RadioGroup::new();
        assert_eq!(
            empty.on_key(&rows[..0], &"Z", &press(Down), Ltr),
            consumed(None),
            "with no radio to move from, the arrow is still the group's"
        );
    }
}
