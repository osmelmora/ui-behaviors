//! Toolbar: a group of controls with one Tab stop, and arrows that move focus between them.
//!
//! A port of `toolbar.ts` and `toolbar-fields.ts` in vercel-labs/ui, which follow the WAI-ARIA
//! APG toolbar pattern. Its rows are the toolbar's items in order. A
//! [`GroupHeader`](crate::RowKind::GroupHeader) row names the items after it, up to the next
//! header or separator, and a [`Separator`](crate::RowKind::Separator) row is a line between
//! items. Neither takes focus.
//!
//! What it keeps from the source:
//!
//! - Tab enters on the item focused last while it still takes focus, else the first enabled
//!   item, else the first item that takes focus ([`Toolbar::stop`]).
//! - The arrows along the axis move focus, Left and Right swapped right to left in a horizontal
//!   toolbar. Home and End go to the first and last item. The arrows wrap by default.
//! - A disabled item takes focus by default and does nothing: Enter, Space and the arrows across
//!   the axis stop at it, so the control never sees them.
//! - A field keeps Home and End, Up and Down when it uses them, and Left and Right while they
//!   still move its caret. A number field has no caret, so Left and Right always leave it. Focus
//!   that an arrow moves into a text field puts its caret at the end the arrow pointed to.
//!
//! Where it differs from the source:
//!
//! - Whether a disabled item takes focus is one choice for the whole toolbar
//!   ([`DisabledItems`]). The source sets `focusableWhenDisabled` on each item.
//! - It has no `disabled` option for the whole toolbar, and a group has none either. The app
//!   reports each disabled item through [`Collection::disabled`].
//! - A key with Shift, the primary modifier, Alt or the secondary modifier passes on every
//!   item. The source stops Enter, Space and the arrows on a disabled item with any modifier.
//! - Groups and separators are rows, not elements around and between the items. A toggle group
//!   inside the toolbar is items like any other.
//! - The host reads a field's caret into a [`Field`]; the source reads it off the element. A
//!   control that is no field, such as a button, takes [`Toolbar::on_key`].
//! - A disabled field moves its caret on the arrows it keeps, and the key then reaches the app's
//!   key handlers, since [`Outcome::handled`] only consumes a key or passes it on. The source
//!   stops the key after the field moves its caret.
//! - It has no controller. The host focuses the item [`Toolbar::stop`] names, as the source's
//!   `focus()` does.

use std::fmt::Debug;
use std::hash::Hash;
use std::ops::Range;

use crate::nav::{self, Disabled, PageWithNoRow, Policy};
use crate::{
    Collection, Edge, Effect, KeyName, KeyPress, LayoutDirection, Mods, Orientation, Step,
};

/// Whether a disabled item takes focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisabledItems {
    /// The arrows, Home and End stop on a disabled item, and it reads as disabled. It never
    /// acts.
    #[default]
    Focusable,
    /// The arrows, Home and End pass over a disabled item, and Tab never lands on it.
    Skipped,
}

/// Which end of a text field's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEnd {
    /// Before the first character.
    Start,
    /// After the last character.
    End,
}

/// A field item when a key arrives in it, as the host reads it off the field. A host marks a
/// number field with `selection: None` and `uses_up_down: true`, as the source reads one: it has
/// no caret, and it steps on Up and Down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The selected bytes of the field's text, empty at a caret. `None` for a field with no
    /// caret, such as a number field.
    pub selection: Option<Range<usize>>,
    /// How many bytes the field's text has.
    pub len: usize,
    /// The field uses Up and Down itself: a field of several lines, or a number field.
    pub uses_up_down: bool,
}

impl Field {
    fn keeps(&self, key: KeyName<'_>, dir: LayoutDirection) -> bool {
        let backward = match (key, dir) {
            (KeyName::Home | KeyName::End, _) => return true,
            (KeyName::Up | KeyName::Down, _) => return self.uses_up_down,
            (KeyName::Left, LayoutDirection::LeftToRight)
            | (KeyName::Right, LayoutDirection::RightToLeft) => true,
            (KeyName::Right, LayoutDirection::LeftToRight)
            | (KeyName::Left, LayoutDirection::RightToLeft) => false,
            _ => return false,
        };
        let Some(selection) = &self.selection else {
            return false;
        };
        if !selection.is_empty() {
            return true;
        }
        match backward {
            true => selection.start > 0,
            false => selection.end < self.len,
        }
    }
}

/// What one key did. Carry out the effects, then return `handled` to the renderer.
#[must_use = "carry out the effects and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the toolbar's: consume it. `false` leaves it to the focused control, and then
    /// to the app.
    pub handled: bool,
    /// `Focus` of the item an arrow, Home or End moved to, with its ring.
    pub effects: Vec<Effect<K>>,
    /// Where a text field that focus moved to puts its caret: at the end the move pointed to,
    /// so the same arrow again moves on. `None` when focus didn't move. A host applies it only
    /// to a field with a caret.
    pub caret: Option<TextEnd>,
}

/// A toolbar's behavior state: the item focus was on last, and how the toolbar reads keys. It
/// stores a key, never rows: every method takes the rows as they are now.
#[derive(Clone, Debug)]
pub struct Toolbar<K> {
    last: Option<K>,
    orientation: Orientation,
    edge: Edge,
    disabled: DisabledItems,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    Move(Step),
    Use,
    Pass,
}

impl<K> Default for Toolbar<K> {
    fn default() -> Self {
        Toolbar {
            last: None,
            orientation: Orientation::default(),
            edge: Edge::Wrap,
            disabled: DisabledItems::default(),
        }
    }
}

impl<K: Clone + Eq + Hash + Debug> Toolbar<K> {
    /// Horizontal and wrapping, with focusable disabled items. Focus has not been in it yet.
    pub fn new() -> Self {
        Toolbar::default()
    }

    /// The axis the items run along, which picks the arrows that move: Left and Right for
    /// [`Orientation::Horizontal`], the default, and Up and Down for [`Orientation::Vertical`].
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// `Edge::Clamp` stops the arrows at the first and last item; Home and End still jump.
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// Whether a disabled item takes focus: [`DisabledItems::Focusable`] by default.
    pub fn with_disabled_items(mut self, disabled: DisabledItems) -> Self {
        self.disabled = disabled;
        self
    }

    /// The axis the items run along ([`Toolbar::with_orientation`]).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Whether row `index` of `rows` takes focus: an item, enabled or, with
    /// [`DisabledItems::Focusable`], disabled.
    pub fn takes_focus<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        nav::takes(self.rule(), rows, index)
    }

    /// The item that holds the toolbar's one Tab stop in `rows` now: the item focus was on last,
    /// while it is listed and takes focus, else the first enabled item, else the first item that
    /// takes focus. `None` when no item takes focus.
    pub fn stop<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        let last = self.last.as_ref().and_then(|key| rows.index_of(key));
        last.filter(|&i| self.takes_focus(rows, i))
            .or_else(|| (0..rows.len()).find(|&i| nav::pickable(rows, i)))
            .or_else(|| (0..rows.len()).find(|&i| self.takes_focus(rows, i)))
    }

    /// Focus landed on the item holding `key`, by any means: Tab, an arrow, the pointer, the app
    /// or assistive technology. The item holds the Tab stop from now on, while it takes focus.
    /// A row that doesn't take focus is ignored.
    pub fn focused<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) {
        if rows
            .index_of(key)
            .is_some_and(|i| self.takes_focus(rows, i))
        {
            self.last = Some(key.clone());
        }
    }

    /// A key that arrived on the focused item `on`, a control that is no field, such as a
    /// button, in a window laid out in `dir`.
    ///
    /// - An arrow along the axis, Home or End moves focus from `on` ([`Step::from_key`]), and
    ///   the toolbar's edge decides the ends: `Focus` of the item it lands on, which holds the
    ///   Tab stop from then on. A move that lands on `on` (clamped) is consumed with no effect.
    /// - On a disabled item, Enter, Space and an arrow across the axis are consumed and do
    ///   nothing. On an enabled item they pass, to the control: a button presses on Enter and
    ///   Space, and a menu button opens on Down.
    /// - A key with Shift, the primary modifier, Alt or the secondary modifier passes, and so
    ///   does any key not named above, typed text included.
    ///
    /// A move from an `on` that `rows` no longer holds starts at the item [`Toolbar::stop`]
    /// names.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let keyed = keymap(press, self.orientation, dir, None);
        self.carry_out(rows, on, keyed)
    }

    /// [`Toolbar::on_key`] for a key that arrived on the focused item `on`, a field that `field`
    /// describes. The field first keeps what it uses: Home and End, Up and Down when it uses
    /// them, and Left and Right while text is selected or its caret can still move that way. A
    /// field with no caret keeps neither Left nor Right. A kept key passes, to the field, though
    /// the field is disabled: a disabled field is read only and still moves its caret.
    pub fn on_field_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        field: &Field,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let keyed = keymap(press, self.orientation, dir, Some(field));
        self.carry_out(rows, on, keyed)
    }

    fn carry_out<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        keyed: Keyed,
    ) -> Outcome<K> {
        let listed = rows.index_of(on);
        let step = match keyed {
            Keyed::Pass => return outcome(false),
            Keyed::Use => return outcome(listed.is_some_and(|i| rows.disabled(i))),
            Keyed::Move(step) => step,
        };
        let Some(at) = listed.or_else(|| self.stop(rows)) else {
            return outcome(true);
        };
        let to = self.policy().land(rows, Some(at), &step.navigation());
        let Some(to) = to.filter(|&to| to != at) else {
            return outcome(true);
        };
        let target = rows.key(to);
        self.last = Some(target.clone());
        Outcome {
            handled: true,
            effects: vec![Effect::Focus {
                target,
                visible: true,
            }],
            caret: Some(match step {
                Step::Next | Step::Last => TextEnd::End,
                _ => TextEnd::Start,
            }),
        }
    }

    fn rule(&self) -> Disabled {
        match self.disabled {
            DisabledItems::Focusable => Disabled::Focus,
            DisabledItems::Skipped => Disabled::Skip,
        }
    }

    fn policy(&self) -> Policy {
        Policy {
            disabled: self.rule(),
            edge: self.edge,
            page_with_no_row: PageWithNoRow::ByDirection,
        }
    }
}

fn outcome<K>(handled: bool) -> Outcome<K> {
    Outcome {
        handled,
        effects: Vec::new(),
        caret: None,
    }
}

fn keymap(
    press: &KeyPress<'_>,
    orientation: Orientation,
    dir: LayoutDirection,
    field: Option<&Field>,
) -> Keyed {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if shift || primary || alt || secondary {
        return Keyed::Pass;
    }
    if field.is_some_and(|field| field.keeps(press.key, dir)) {
        return Keyed::Pass;
    }
    if let Some(step) = Step::from_key(press.key, orientation, dir) {
        return Keyed::Move(step);
    }
    match press.key {
        KeyName::Enter
        | KeyName::Space
        | KeyName::Up
        | KeyName::Down
        | KeyName::Left
        | KeyName::Right => Keyed::Use,
        _ => Keyed::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Item, RowKind};
    use KeyName::*;
    use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};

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
                let kind = match word.as_bytes()[0] {
                    b'#' => RowKind::GroupHeader,
                    b'|' => RowKind::Separator,
                    _ => RowKind::Choice,
                };
                match word.strip_suffix('-') {
                    Some(key) => Row {
                        key,
                        enabled: false,
                        kind,
                    },
                    None => Row {
                        key: word,
                        enabled: true,
                        kind,
                    },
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

    fn moved(to: &'static str, caret: TextEnd) -> Outcome<&'static str> {
        Outcome {
            handled: true,
            effects: vec![Effect::Focus {
                target: to,
                visible: true,
            }],
            caret: Some(caret),
        }
    }

    fn consumed() -> Outcome<&'static str> {
        outcome(true)
    }

    fn passed() -> Outcome<&'static str> {
        outcome(false)
    }

    fn stop(toolbar: &Toolbar<&'static str>, rows: &[Row]) -> Option<&'static str> {
        toolbar.stop(rows).map(|i| rows[i].key)
    }

    fn caret(at: usize, len: usize) -> Field {
        Field {
            selection: Some(at..at),
            len,
            uses_up_down: false,
        }
    }

    #[test]
    fn tab_enters_on_the_first_enabled_item_before_focus_has_been_inside() {
        let toolbar = Toolbar::new();
        assert_eq!(stop(&toolbar, &rows("A B C")), Some("A"));
        assert_eq!(stop(&toolbar, &rows("A- B C")), Some("B"));
        assert_eq!(stop(&toolbar, &rows("#Edit |x A- B")), Some("B"));
        assert_eq!(
            stop(&toolbar, &rows("#Edit A- B-")),
            Some("A"),
            "no item is enabled: the first that takes focus"
        );
        assert_eq!(stop(&toolbar, &rows("#Edit |x")), None);
        assert_eq!(stop(&toolbar, &[]), None);
    }

    #[test]
    fn with_skipped_disabled_items_no_disabled_item_holds_the_stop() {
        let toolbar = Toolbar::new().with_disabled_items(DisabledItems::Skipped);
        assert_eq!(stop(&toolbar, &rows("A- B")), Some("B"));
        assert_eq!(stop(&toolbar, &rows("A- B-")), None);
    }

    #[test]
    fn tab_comes_back_to_the_item_focused_last_while_it_takes_focus() {
        let mut toolbar = Toolbar::new();
        toolbar.focused(&rows("A B C"), &"C");
        let cases = [
            ("A B C", Some("C"), "focused last"),
            ("A B C-", Some("C"), "disabled, and still focusable"),
            ("A B", Some("A"), "removed: the first enabled item"),
            (
                "A B C",
                Some("C"),
                "listed again before focus went elsewhere",
            ),
        ];
        for (spec, expected, why) in cases {
            assert_eq!(stop(&toolbar, &rows(spec)), expected, "{spec}: {why}");
        }
        let skipping = toolbar.with_disabled_items(DisabledItems::Skipped);
        assert_eq!(
            stop(&skipping, &rows("A B C-")),
            Some("A"),
            "disabled and skipped: the first enabled item"
        );
    }

    #[test]
    fn focus_on_a_row_that_takes_none_moves_no_stop() {
        let rows = rows("#Edit A |x B C-");
        let mut toolbar = Toolbar::new().with_disabled_items(DisabledItems::Skipped);
        toolbar.focused(&rows, &"B");
        for key in ["#Edit", "|x", "C", "Z"] {
            toolbar.focused(&rows, &key);
            assert_eq!(stop(&toolbar, &rows), Some("B"), "{key}");
        }
    }

    #[test]
    fn arrows_along_the_axis_move_focus_and_the_stop_with_it() {
        let rows = rows("A B- C");
        let mut toolbar = Toolbar::new();
        assert_eq!(
            toolbar.on_key(&rows, &"A", &press(Right), Ltr),
            moved("B", TextEnd::End),
            "a disabled item takes focus"
        );
        assert_eq!(stop(&toolbar, &rows), Some("B"));
        assert_eq!(
            toolbar.on_key(&rows, &"B", &press(Right), Ltr),
            moved("C", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"C", &press(Left), Ltr),
            moved("B", TextEnd::Start)
        );
        assert_eq!(stop(&toolbar, &rows), Some("B"));
    }

    #[test]
    fn arrows_pass_over_group_headers_and_separators() {
        let rows = rows("#Edit Cut Copy |x #History Undo");
        let mut toolbar = Toolbar::new();
        assert_eq!(
            toolbar.on_key(&rows, &"Copy", &press(Right), Ltr),
            moved("Undo", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"Undo", &press(Left), Ltr),
            moved("Copy", TextEnd::Start)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"Undo", &press(Right), Ltr),
            moved("Cut", TextEnd::End),
            "wraps past the header to the first item"
        );
    }

    #[test]
    fn skipped_disabled_items_are_passed_over() {
        let rows = rows("A B- C D-");
        let mut toolbar = Toolbar::new().with_disabled_items(DisabledItems::Skipped);
        assert_eq!(
            toolbar.on_key(&rows, &"A", &press(Right), Ltr),
            moved("C", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"C", &press(Right), Ltr),
            moved("A", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"C", &press(End), Ltr),
            consumed(),
            "the last item that takes focus is C itself"
        );
    }

    #[test]
    fn the_arrows_wrap_by_default_and_stop_when_clamped() {
        let rows = rows("A B C");
        let mut wrapping = Toolbar::new();
        assert_eq!(
            wrapping.on_key(&rows, &"C", &press(Right), Ltr),
            moved("A", TextEnd::End)
        );
        assert_eq!(
            wrapping.on_key(&rows, &"A", &press(Left), Ltr),
            moved("C", TextEnd::Start)
        );
        let mut clamped = Toolbar::new().with_edge(Edge::Clamp);
        assert_eq!(clamped.on_key(&rows, &"C", &press(Right), Ltr), consumed());
        assert_eq!(clamped.on_key(&rows, &"A", &press(Left), Ltr), consumed());
        assert_eq!(
            clamped.on_key(&rows, &"A", &press(End), Ltr),
            moved("C", TextEnd::End)
        );
    }

    #[test]
    fn home_and_end_go_to_the_first_and_last_item() {
        let rows = rows("#Edit A- B C |x");
        let mut toolbar = Toolbar::new();
        assert_eq!(
            toolbar.on_key(&rows, &"B", &press(Home), Ltr),
            moved("A", TextEnd::Start)
        );
        assert_eq!(
            toolbar.on_key(&rows, &"A", &press(End), Ltr),
            moved("C", TextEnd::End)
        );
    }

    #[test]
    fn the_orientation_picks_the_arrows_and_right_to_left_swaps_only_left_and_right() {
        use TextEnd::{End as AtEnd, Start as AtStart};
        let cases = [
            (Orientation::Horizontal, Ltr, Right, Some(("C", AtEnd))),
            (Orientation::Horizontal, Ltr, Left, Some(("A", AtStart))),
            (Orientation::Horizontal, Rtl, Left, Some(("C", AtEnd))),
            (Orientation::Horizontal, Rtl, Right, Some(("A", AtStart))),
            (Orientation::Horizontal, Ltr, Down, None),
            (Orientation::Horizontal, Rtl, Up, None),
            (Orientation::Vertical, Ltr, Down, Some(("C", AtEnd))),
            (Orientation::Vertical, Rtl, Down, Some(("C", AtEnd))),
            (Orientation::Vertical, Rtl, Up, Some(("A", AtStart))),
            (Orientation::Vertical, Ltr, Right, None),
            (Orientation::Vertical, Rtl, Left, None),
        ];
        let rows = rows("A B C");
        for (orientation, dir, key, to) in cases {
            let mut toolbar = Toolbar::new().with_orientation(orientation);
            let expected = match to {
                Some((to, caret)) => moved(to, caret),
                None => passed(),
            };
            assert_eq!(
                toolbar.on_key(&rows, &"B", &press(key), dir),
                expected,
                "{orientation:?} {dir:?} {key:?}"
            );
        }
    }

    #[test]
    fn enter_space_and_the_arrows_across_pass_to_an_enabled_item() {
        let rows = rows("A B");
        let mut toolbar = Toolbar::new();
        for key in [Enter, Space, Up, Down] {
            assert_eq!(
                toolbar.on_key(&rows, &"A", &press(key), Ltr),
                passed(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_disabled_item_consumes_enter_space_and_the_arrows_across() {
        let rows = rows("A B-");
        let mut toolbar = Toolbar::new();
        for key in [Enter, Space, Up, Down] {
            assert_eq!(
                toolbar.on_key(&rows, &"B", &press(key), Ltr),
                consumed(),
                "{key:?}"
            );
        }
        let mut vertical = Toolbar::new().with_orientation(Orientation::Vertical);
        for key in [Left, Right] {
            assert_eq!(
                vertical.on_key(&rows, &"B", &press(key), Ltr),
                consumed(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn keys_with_a_modifier_pass_on_every_item() {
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
        let rows = rows("A B-");
        let mut toolbar = Toolbar::new();
        for on in ["A", "B"] {
            for mods in [shift, primary, alt, secondary] {
                for key in [Right, Left, Down, Home, End, Enter, Space, Text("b")] {
                    assert_eq!(
                        toolbar.on_key(&rows, &on, &with(mods, key), Ltr),
                        passed(),
                        "{on} {mods:?} {key:?}"
                    );
                }
            }
        }
        assert_eq!(stop(&toolbar, &rows), Some("A"));
    }

    #[test]
    fn tab_escape_the_page_keys_and_typed_text_pass() {
        let rows = rows("A B-");
        let mut toolbar = Toolbar::new();
        for on in ["A", "B"] {
            for key in [Tab, Escape, PageUp, PageDown, Text("b"), Backspace] {
                assert_eq!(
                    toolbar.on_key(&rows, &on, &press(key), Ltr),
                    passed(),
                    "{on} {key:?}"
                );
            }
        }
    }

    #[test]
    fn a_key_on_an_item_no_longer_listed_moves_from_the_stop() {
        let rows = rows("A B C");
        let mut toolbar = Toolbar::new();
        toolbar.focused(&rows, &"B");
        assert_eq!(
            toolbar.on_key(&rows, &"Z", &press(Right), Ltr),
            moved("C", TextEnd::End)
        );
        assert_eq!(toolbar.on_key(&rows, &"Z", &press(Enter), Ltr), passed());
        let mut empty = Toolbar::new();
        assert_eq!(
            empty.on_key(&rows_none(), &"Z", &press(Right), Ltr),
            consumed(),
            "with no item to move from, the arrow is still the toolbar's"
        );
    }

    fn rows_none() -> Vec<Row> {
        Vec::new()
    }

    #[test]
    fn a_field_keeps_home_and_end_and_the_arrows_that_move_its_caret() {
        let rows = rows("A Find B");
        let mut toolbar = Toolbar::new();
        let cases = [
            (caret(2, 4), Home, passed(), "Home stays"),
            (caret(2, 4), End, passed(), "End stays"),
            (caret(2, 4), Right, passed(), "the caret can move right"),
            (caret(2, 4), Left, passed(), "the caret can move left"),
            (
                caret(4, 4),
                Right,
                moved("B", TextEnd::End),
                "Right leaves from the end",
            ),
            (
                caret(0, 4),
                Left,
                moved("A", TextEnd::Start),
                "Left leaves from the start",
            ),
            (caret(0, 4), Right, passed(), "Right stays at the start"),
            (caret(4, 4), Left, passed(), "Left stays at the end"),
            (
                caret(0, 0),
                Right,
                moved("B", TextEnd::End),
                "empty: Right leaves",
            ),
            (
                caret(0, 0),
                Left,
                moved("A", TextEnd::Start),
                "empty: Left leaves",
            ),
        ];
        for (field, key, expected, why) in cases {
            assert_eq!(
                toolbar.on_field_key(&rows, &"Find", &field, &press(key), Ltr),
                expected,
                "{why}"
            );
        }
    }

    #[test]
    fn a_field_with_text_selected_keeps_both_arrows() {
        let rows = rows("A Find B");
        let mut toolbar = Toolbar::new();
        let all = Field {
            selection: Some(0..4),
            len: 4,
            uses_up_down: false,
        };
        for key in [Left, Right] {
            assert_eq!(
                toolbar.on_field_key(&rows, &"Find", &all, &press(key), Ltr),
                passed(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn right_to_left_a_field_leaves_by_left_from_its_end() {
        let rows = rows("A Find B");
        let mut toolbar = Toolbar::new();
        assert_eq!(
            toolbar.on_field_key(&rows, &"Find", &caret(4, 4), &press(Left), Rtl),
            moved("B", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_field_key(&rows, &"Find", &caret(4, 4), &press(Right), Rtl),
            passed()
        );
        assert_eq!(
            toolbar.on_field_key(&rows, &"Find", &caret(0, 4), &press(Right), Rtl),
            moved("A", TextEnd::Start)
        );
    }

    #[test]
    fn a_field_keeps_up_and_down_only_when_it_uses_them() {
        let rows = rows("A Size B");
        let mut toolbar = Toolbar::new().with_orientation(Orientation::Vertical);
        let number = Field {
            uses_up_down: true,
            ..caret(2, 2)
        };
        assert_eq!(
            toolbar.on_field_key(&rows, &"Size", &number, &press(Down), Ltr),
            passed()
        );
        assert_eq!(
            toolbar.on_field_key(&rows, &"Size", &caret(2, 2), &press(Down), Ltr),
            moved("B", TextEnd::End)
        );
        assert_eq!(
            toolbar.on_field_key(&rows, &"Size", &caret(0, 2), &press(Up), Ltr),
            moved("A", TextEnd::Start)
        );
    }

    #[test]
    fn a_disabled_field_moves_its_caret_and_consumes_the_rest() {
        let rows = rows("A Find- B");
        let mut toolbar = Toolbar::new();
        assert_eq!(
            toolbar.on_field_key(&rows, &"Find", &caret(2, 4), &press(Left), Ltr),
            passed(),
            "the caret moves in a read-only field"
        );
        assert_eq!(
            toolbar.on_field_key(&rows, &"Find", &caret(4, 4), &press(Right), Ltr),
            moved("B", TextEnd::End)
        );
        for key in [Enter, Space, Up] {
            assert_eq!(
                toolbar.on_field_key(&rows, &"Find", &caret(2, 4), &press(key), Ltr),
                consumed(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_number_field_keeps_home_end_up_and_down_and_leaves_by_left_and_right() {
        let rows = rows("A Size B");
        let number = Field {
            selection: None,
            len: 3,
            uses_up_down: true,
        };
        let mut horizontal = Toolbar::new();
        let cases = [
            (Left, moved("A", TextEnd::Start)),
            (Right, moved("B", TextEnd::End)),
            (Home, passed()),
            (End, passed()),
            (Up, passed()),
            (Down, passed()),
        ];
        for (key, expected) in cases {
            assert_eq!(
                horizontal.on_field_key(&rows, &"Size", &number, &press(key), Ltr),
                expected,
                "horizontal {key:?}"
            );
        }
        let mut vertical = Toolbar::new().with_orientation(Orientation::Vertical);
        for key in [Up, Down, Home, End, Left, Right] {
            assert_eq!(
                vertical.on_field_key(&rows, &"Size", &number, &press(key), Ltr),
                passed(),
                "vertical {key:?}"
            );
        }
    }
}
