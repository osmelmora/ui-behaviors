//! Tabs: a strip of tabs, one selected, and the selected tab's panel.

use std::fmt::Debug;
use std::hash::Hash;

use crate::nav::{self, Policy};
use crate::{
    Collection, Edge, Effect, KeyName, KeyPress, LayoutDirection, Mods, Orientation, Step,
};

/// What selects a tab besides a press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activation {
    /// Moving focus onto an enabled tab selects it. Enter and Space select the focused tab
    /// too, which matters only after the app moved the selection away from it.
    #[default]
    Automatic,
    /// The arrows, Home and End move focus only. Enter or Space selects the focused tab.
    Manual,
}

/// What one key or selection did. Carry out the effects, then return `handled` to the
/// renderer.
#[must_use = "carry out the effects and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The input was the tabs': consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
    /// The tab that reads as selected now, when this input changed which one does.
    pub changed: Option<K>,
    /// `Focus` (always visible) and `Reveal` of a tab. A key move carries both; a selection
    /// carries `Reveal` of the selected tab, which scrolls a scrolling strip and nothing else.
    pub effects: Vec<Effect<K>>,
}

/// A tab strip's behavior state: the tab picked last, and how the strip reads keys. It stores
/// a key, never rows: every method takes the rows as they are now.
#[derive(Clone, Debug)]
pub struct Tabs<K> {
    picked: Option<K>,
    activation: Activation,
    orientation: Orientation,
    edge: Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    Move(Step),
    Activate,
    Consume,
    Pass,
}

impl<K: Clone + Eq + Hash + Debug> Tabs<K> {
    /// Automatic, horizontal and wrapping. `picked` is the tab selected at first, read as
    /// [`Tabs::selected`] reads any pick; `None` selects the first enabled tab.
    pub fn new(picked: Option<K>) -> Self {
        Tabs {
            picked,
            activation: Activation::default(),
            orientation: Orientation::default(),
            edge: Edge::Wrap,
        }
    }

    /// What selects a tab besides a press: [`Activation::Automatic`] by default.
    pub fn with_activation(mut self, activation: Activation) -> Self {
        self.activation = activation;
        self
    }

    /// The axis the tabs run along, which picks the arrows that move: Left and Right for
    /// [`Orientation::Horizontal`], the default, and Up and Down for [`Orientation::Vertical`].
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// `Edge::Clamp` stops the arrows at the first and last tab; Home and End still jump.
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// The axis the tabs run along ([`Tabs::with_orientation`]).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// The tab that reads as selected in `rows` now, and whose panel shows: the picked tab
    /// while it is listed and enabled, else the first enabled tab. `None` only when no tab is
    /// enabled.
    ///
    /// The fallback is no change of the pick. The app removed or disabled the picked tab, so no
    /// input made the fallback and nothing reports it as a change. The pick is kept until a
    /// user or app selection replaces it: if the app lists the picked tab again, or enables it
    /// again, before anything else was picked, it reads as selected again, with no change
    /// reported either.
    pub fn selected<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.picked
            .as_ref()
            .and_then(|key| rows.index_of(key))
            .filter(|&i| nav::pickable(rows, i))
            .or_else(|| (0..rows.len()).find(|&i| nav::pickable(rows, i)))
    }

    /// A key that arrived on the focused tab `on`, in a window laid out in `dir`.
    ///
    /// - An arrow along the axis, Home or End moves focus from `on` ([`Step::from_key`]), and
    ///   the strip's edge decides the ends. Disabled tabs take focus too: `Focus` and `Reveal`
    ///   of the tab it lands on. Automatic: that tab is picked unless it is disabled. A move
    ///   that lands on `on` (clamped) is consumed with no effect.
    /// - Enter or Space picks `on` unless it is disabled. A repeat is consumed.
    /// - An arrow across the axis, and typed text, are consumed and do nothing: no typeahead.
    /// - A key with Shift, the primary modifier or Alt passes through, and so does any key
    ///   not named above.
    ///
    /// An `on` that `rows` no longer holds counts as the selected tab.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let keyed = keymap(press, self.orientation, dir);
        if keyed == Keyed::Pass {
            return Outcome {
                handled: false,
                changed: None,
                effects: Vec::new(),
            };
        }
        let before = self.selected_key(rows);
        let at = rows.index_of(on).or_else(|| self.selected(rows));
        let mut effects = Vec::new();
        match (keyed, at) {
            (Keyed::Activate, Some(at)) => self.pick(rows, at),
            (Keyed::Move(step), Some(at)) => {
                let to = Policy::roving(self.edge).land(rows, Some(at), &step.navigation());
                if let Some(to) = to.filter(|&to| to != at) {
                    let target = rows.key(to);
                    effects.push(Effect::Focus {
                        target: target.clone(),
                        visible: true,
                    });
                    effects.push(Effect::Reveal { target });
                    if self.activation == Activation::Automatic {
                        self.pick(rows, to);
                    }
                }
            }
            _ => {}
        }
        Outcome {
            handled: true,
            changed: self.change_from(rows, before),
            effects,
        }
    }

    /// Selects the tab holding `key`: a press on it, an assistive-technology Click, or the
    /// app (a shortcut, a link, a restored session). A disabled or absent tab is refused, and
    /// so is a group header or a separator row: nothing changes. Otherwise `Reveal` of the
    /// tab, so a scrolling strip shows it, though it was already selected: running it twice
    /// converges. Focus does not move.
    pub fn select<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) -> Outcome<K> {
        let Some(at) = rows.index_of(key).filter(|&i| nav::pickable(rows, i)) else {
            return Outcome {
                handled: false,
                changed: None,
                effects: Vec::new(),
            };
        };
        let before = self.selected_key(rows);
        self.pick(rows, at);
        Outcome {
            handled: true,
            changed: self.change_from(rows, before),
            effects: vec![Effect::Reveal {
                target: key.clone(),
            }],
        }
    }

    fn pick<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, at: usize) {
        if nav::pickable(rows, at) {
            self.picked = Some(rows.key(at));
        }
    }

    fn selected_key<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<K> {
        self.selected(rows).map(|i| rows.key(i))
    }

    fn change_from<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        before: Option<K>,
    ) -> Option<K> {
        let after = self.selected_key(rows);
        (after != before).then_some(after).flatten()
    }
}

fn keymap(press: &KeyPress<'_>, orientation: Orientation, dir: LayoutDirection) -> Keyed {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if shift || primary || alt || secondary {
        return Keyed::Pass;
    }
    if let Some(step) = Step::from_key(press.key, orientation, dir) {
        return Keyed::Move(step);
    }
    match press.key {
        KeyName::Enter | KeyName::Space if press.repeat => Keyed::Consume,
        KeyName::Enter | KeyName::Space => Keyed::Activate,
        KeyName::Up | KeyName::Down | KeyName::Left | KeyName::Right | KeyName::Text(_) => {
            Keyed::Consume
        }
        _ => Keyed::Pass,
    }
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

    fn repeat(key: KeyName<'static>) -> KeyPress<'static> {
        KeyPress {
            repeat: true,
            ..press(key)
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

    fn selected(tabs: &Tabs<&'static str>, rows: &[Row]) -> Option<&'static str> {
        tabs.selected(rows).map(|i| rows[i].key)
    }

    fn manual() -> Tabs<&'static str> {
        Tabs::new(None).with_activation(Activation::Manual)
    }

    #[test]
    fn nothing_picked_reads_as_the_first_enabled_tab() {
        let tabs = Tabs::new(None);
        assert_eq!(selected(&tabs, &rows("A B- C D")), Some("A"));
        assert_eq!(selected(&tabs, &rows("A- B- C D")), Some("C"));
        assert_eq!(selected(&tabs, &rows("A- B-")), None, "no tab is enabled");
        assert_eq!(selected(&tabs, &[]), None);
    }

    #[test]
    fn the_pick_reads_while_listed_and_enabled_else_the_first_enabled_tab() {
        let cases = [
            ("A B- C D", Some("C"), "picked"),
            ("A B- D", Some("A"), "removed: the first enabled tab"),
            (
                "A B- C D",
                Some("C"),
                "listed again before anything else was picked",
            ),
            ("A B- C- D", Some("A"), "disabled: the first enabled tab"),
            (
                "A- B- C- D",
                Some("D"),
                "disabled, and no enabled tab before D",
            ),
            ("A B- C D", Some("C"), "enabled again"),
        ];
        let mut tabs = Tabs::new(None);
        let _ = tabs.select(&rows("A B- C D"), &"C");
        for (spec, expected, why) in cases {
            assert_eq!(selected(&tabs, &rows(spec)), expected, "{spec}: {why}");
        }
    }

    #[test]
    fn a_pick_made_while_the_old_one_is_gone_replaces_it() {
        let mut tabs = Tabs::new(Some("C"));
        let without_c = rows("A B- D");
        assert_eq!(selected(&tabs, &without_c), Some("A"));
        assert_eq!(tabs.select(&without_c, &"D").changed, Some("D"));
        assert_eq!(
            selected(&tabs, &rows("A B- C D")),
            Some("D"),
            "C listed again doesn't take the selection back"
        );
    }

    #[test]
    fn the_fallback_is_no_change_an_input_reports() {
        let mut tabs = Tabs::new(Some("C"));
        let without_c = rows("A B- D");
        assert_eq!(
            tabs.on_key(&without_c, &"A", &press(Enter), Ltr),
            consumed(None),
            "picking the tab that already reads as selected changes nothing"
        );
        assert_eq!(
            tabs.on_key(&without_c, &"A", &press(Down), Ltr),
            consumed(None)
        );
    }

    #[test]
    fn a_disabled_starting_pick_reads_as_the_first_enabled_tab() {
        let tabs = Tabs::new(Some("B"));
        assert_eq!(selected(&tabs, &rows("A B- C")), Some("A"));
    }

    #[test]
    fn automatic_arrows_focus_reveal_and_pick_enabled_tabs() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        assert_eq!(
            tabs.on_key(&rows, &"A", &press(Right), Ltr),
            moved("B", None),
            "a disabled tab takes focus and isn't picked"
        );
        assert_eq!(selected(&tabs, &rows), Some("A"));
        assert_eq!(
            tabs.on_key(&rows, &"B", &press(Right), Ltr),
            moved("C", Some("C"))
        );
        assert_eq!(selected(&tabs, &rows), Some("C"));
    }

    #[test]
    fn manual_arrows_move_focus_only() {
        let rows = rows("A B- C D");
        let mut tabs = manual();
        for (on, to) in [("A", "B"), ("B", "C"), ("C", "D"), ("D", "A")] {
            assert_eq!(tabs.on_key(&rows, &on, &press(Right), Ltr), moved(to, None));
        }
        assert_eq!(selected(&tabs, &rows), Some("A"));
    }

    #[test]
    fn enter_and_space_pick_the_tab_they_arrive_on() {
        let rows = rows("A B- C D");
        let mut tabs = manual();
        assert_eq!(
            tabs.on_key(&rows, &"C", &press(Enter), Ltr),
            consumed(Some("C"))
        );
        assert_eq!(
            tabs.on_key(&rows, &"D", &press(Space), Ltr),
            consumed(Some("D"))
        );
        assert_eq!(
            tabs.on_key(&rows, &"B", &press(Enter), Ltr),
            consumed(None),
            "a disabled tab is never picked"
        );
        assert_eq!(selected(&tabs, &rows), Some("D"));
    }

    #[test]
    fn automatic_enter_picks_the_focused_tab_after_the_app_moved_the_selection() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        let _ = tabs.select(&rows, &"D");
        assert_eq!(
            tabs.on_key(&rows, &"A", &press(Enter), Ltr),
            consumed(Some("A"))
        );
    }

    #[test]
    fn a_repeated_enter_or_space_is_consumed_and_a_repeated_arrow_moves() {
        let rows = rows("A B- C D");
        let mut tabs = manual();
        assert_eq!(
            tabs.on_key(&rows, &"C", &repeat(Enter), Ltr),
            consumed(None)
        );
        assert_eq!(
            tabs.on_key(&rows, &"C", &repeat(Space), Ltr),
            consumed(None)
        );
        assert_eq!(
            tabs.on_key(&rows, &"C", &repeat(Right), Ltr),
            moved("D", None)
        );
    }

    #[test]
    fn arrows_follow_the_orientation_and_right_to_left_swaps_only_a_horizontal_strip() {
        let cases = [
            (Orientation::Horizontal, Ltr, Right, Some("D")),
            (Orientation::Horizontal, Ltr, Left, Some("B")),
            (Orientation::Horizontal, Rtl, Left, Some("D")),
            (Orientation::Horizontal, Rtl, Right, Some("B")),
            (Orientation::Horizontal, Ltr, Up, None),
            (Orientation::Horizontal, Rtl, Down, None),
            (Orientation::Vertical, Ltr, Down, Some("D")),
            (Orientation::Vertical, Rtl, Down, Some("D")),
            (Orientation::Vertical, Rtl, Up, Some("B")),
            (Orientation::Vertical, Ltr, Right, None),
            (Orientation::Vertical, Rtl, Left, None),
        ];
        let rows = rows("A B- C D");
        for (orientation, dir, key, to) in cases {
            let mut tabs = manual().with_orientation(orientation);
            let expected = match to {
                Some(to) => moved(to, None),
                None => consumed(None),
            };
            assert_eq!(
                tabs.on_key(&rows, &"C", &press(key), dir),
                expected,
                "{orientation:?} {dir:?} {key:?}"
            );
        }
    }

    #[test]
    fn home_and_end_land_on_disabled_ends_without_picking_them() {
        let rows = rows("A- B C D-");
        let mut tabs = Tabs::new(Some("C"));
        assert_eq!(
            tabs.on_key(&rows, &"C", &press(Home), Ltr),
            moved("A", None)
        );
        assert_eq!(tabs.on_key(&rows, &"A", &press(End), Ltr), moved("D", None));
        assert_eq!(selected(&tabs, &rows), Some("C"));
    }

    #[test]
    fn clamped_ends_consume_the_arrow_with_no_effect() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None).with_edge(Edge::Clamp);
        assert_eq!(tabs.on_key(&rows, &"D", &press(Right), Ltr), consumed(None));
        assert_eq!(tabs.on_key(&rows, &"A", &press(Left), Ltr), consumed(None));
        assert_eq!(tabs.on_key(&rows, &"A", &press(Home), Ltr), consumed(None));
        assert_eq!(
            tabs.on_key(&rows, &"A", &press(End), Ltr),
            moved("D", Some("D"))
        );
    }

    #[test]
    fn plain_typed_text_is_consumed_and_selects_nothing() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        assert_eq!(
            tabs.on_key(&rows, &"A", &press(Text("c")), Ltr),
            consumed(None)
        );
        assert_eq!(selected(&tabs, &rows), Some("A"));
    }

    #[test]
    fn keys_with_a_modifier_pass() {
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        let primary = Mods {
            primary: true,
            ..Mods::default()
        };
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        let secondary = Mods {
            secondary: true,
            ..Mods::default()
        };
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        for mods in [shift, primary, alt, secondary] {
            for key in [
                Right,
                Down,
                Home,
                End,
                Enter,
                Space,
                Text("C"),
                Shortcut('c'),
            ] {
                assert_eq!(
                    tabs.on_key(&rows, &"A", &with(mods, key), Ltr),
                    passed(),
                    "{mods:?} {key:?}"
                );
            }
        }
        assert_eq!(selected(&tabs, &rows), Some("A"));
    }

    #[test]
    fn tab_escape_and_the_page_keys_pass() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        for key in [Tab, Escape, PageUp, PageDown] {
            assert_eq!(
                tabs.on_key(&rows, &"A", &press(key), Ltr),
                passed(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_key_on_a_tab_no_longer_listed_steps_from_the_selected_tab() {
        let listed = rows("A B- C D");
        let mut tabs = manual();
        let _ = tabs.select(&listed, &"C");
        assert_eq!(
            tabs.on_key(&listed, &"Z", &press(Right), Ltr),
            moved("D", None)
        );
        assert_eq!(
            tabs.on_key(&rows("A- B-"), &"Z", &press(Right), Ltr),
            consumed(None),
            "with no tab to step from, the key is still the strip's"
        );
    }

    #[test]
    fn select_refuses_a_disabled_or_absent_tab() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        assert_eq!(tabs.select(&rows, &"B"), passed());
        assert_eq!(tabs.select(&rows, &"Z"), passed());
        assert_eq!(selected(&tabs, &rows), Some("A"));
    }

    #[test]
    fn select_reveals_every_time_and_reports_a_change_once() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        let reveal = vec![Effect::Reveal { target: "C" }];
        let first = tabs.select(&rows, &"C");
        assert_eq!((first.changed, first.effects), (Some("C"), reveal.clone()));
        let again = tabs.select(&rows, &"C");
        assert_eq!((again.changed, again.effects), (None, reveal));
        assert_eq!(
            tabs.select(&rows, &"A").changed,
            Some("A"),
            "selecting the tab that read as selected first is a change once something else was"
        );
    }

    #[test]
    fn selecting_the_tab_already_selected_is_no_change() {
        let rows = rows("A B- C D");
        let mut tabs = Tabs::new(None);
        assert_eq!(tabs.select(&rows, &"A").changed, None);
        assert_eq!(tabs.on_key(&rows, &"A", &press(Space), Ltr), consumed(None));
    }
}
