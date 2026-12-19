use std::fmt::Debug;
use std::hash::Hash;

use crate::nav::{self, Disabled};
use crate::toolbar::DisabledItems;
use crate::{Collection, Direction, KeyName, LayoutDirection, Navigation};

/// The one Tab stop of a group whose items each take real focus, on the item focused last. It
/// stores a key, never rows.
#[derive(Clone, Debug)]
pub(crate) struct TabStop<K> {
    last: Option<K>,
    pub(crate) disabled: DisabledItems,
}

impl<K> Default for TabStop<K> {
    fn default() -> Self {
        TabStop {
            last: None,
            disabled: DisabledItems::default(),
        }
    }
}

impl<K: Clone + Eq + Hash + Debug> TabStop<K> {
    pub(crate) fn rule(&self) -> Disabled {
        match self.disabled {
            DisabledItems::Focusable => Disabled::Focus,
            DisabledItems::Skipped => Disabled::Skip,
        }
    }

    pub(crate) fn takes_focus<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        index: usize,
    ) -> bool {
        nav::takes(self.rule(), rows, index)
    }

    /// The item focused last, while it is listed and takes focus, else the first enabled item,
    /// else the first item that takes focus.
    pub(crate) fn index<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        let last = self.last.as_ref().and_then(|key| rows.index_of(key));
        last.filter(|&i| self.takes_focus(rows, i))
            .or_else(|| (0..rows.len()).find(|&i| nav::pickable(rows, i)))
            .or_else(|| (0..rows.len()).find(|&i| self.takes_focus(rows, i)))
    }

    pub(crate) fn focused<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) {
        if rows
            .index_of(key)
            .is_some_and(|i| self.takes_focus(rows, i))
        {
            self.last = Some(key.clone());
        }
    }

    pub(crate) fn moved_to(&mut self, key: K) {
        self.last = Some(key);
    }
}

/// The axis a group's items run along. Only the arrows along it move; a widget decides what
/// the other two do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Items run side by side: Left and Right move, swapped in a right-to-left layout.
    #[default]
    Horizontal,
    /// Items run top to bottom: Up and Down move.
    Vertical,
}

/// One move of a roving focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Step {
    /// Back one item. Before the first it wraps or stays put, by the [`Edge`](crate::Edge).
    Previous,
    /// On one item. Past the last it wraps or stays put, by the [`Edge`](crate::Edge).
    Next,
    /// To the first item.
    First,
    /// To the last item.
    Last,
}

impl Step {
    /// What `key` means in a group laid out along `orientation`, in a window laid out in `dir`:
    ///
    /// | Key | Horizontal | Vertical |
    /// |---|---|---|
    /// | Right | `Next`, `Previous` right to left | `None` |
    /// | Left | `Previous`, `Next` right to left | `None` |
    /// | Down | `None` | `Next` |
    /// | Up | `None` | `Previous` |
    /// | Home / End | `First` / `Last` | `First` / `Last` |
    ///
    /// `None` for every other key, the cross-axis arrows included. Modifiers are the caller's:
    /// this reads the key alone.
    pub fn from_key(
        key: KeyName<'_>,
        orientation: Orientation,
        dir: LayoutDirection,
    ) -> Option<Step> {
        match (key, orientation) {
            (KeyName::Home, _) => Some(Step::First),
            (KeyName::End, _) => Some(Step::Last),
            (KeyName::Up, Orientation::Vertical) => Some(Step::Previous),
            (KeyName::Down, Orientation::Vertical) => Some(Step::Next),
            (_, Orientation::Horizontal) => match left_right_direction(dir, key)? {
                Direction::Forward => Some(Step::Next),
                Direction::Backward => Some(Step::Previous),
            },
            _ => None,
        }
    }

    pub(crate) fn navigation<K>(self) -> Navigation<K> {
        match self {
            Step::Previous => Navigation::Previous,
            Step::Next => Navigation::Next,
            Step::First => Navigation::First,
            Step::Last => Navigation::Last,
        }
    }
}

fn left_right_direction(dir: LayoutDirection, key: KeyName<'_>) -> Option<Direction> {
    match (key, dir) {
        (KeyName::Right, LayoutDirection::LeftToRight)
        | (KeyName::Left, LayoutDirection::RightToLeft) => Some(Direction::Forward),
        (KeyName::Left, LayoutDirection::LeftToRight)
        | (KeyName::Right, LayoutDirection::RightToLeft) => Some(Direction::Backward),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyName::*;
    use LayoutDirection::{LeftToRight as Ltr, RightToLeft as Rtl};
    use Orientation::{Horizontal, Vertical};

    const ARROWS_AND_ENDS: [KeyName<'static>; 6] = [Left, Right, Up, Down, Home, End];

    fn steps(orientation: Orientation, dir: LayoutDirection) -> Vec<Option<Step>> {
        ARROWS_AND_ENDS
            .iter()
            .map(|&key| Step::from_key(key, orientation, dir))
            .collect()
    }

    #[test]
    fn horizontal_steps_on_left_and_right_swapped_right_to_left() {
        use Step::*;
        assert_eq!(
            steps(Horizontal, Ltr),
            [
                Some(Previous),
                Some(Next),
                None,
                None,
                Some(First),
                Some(Last)
            ]
        );
        assert_eq!(
            steps(Horizontal, Rtl),
            [
                Some(Next),
                Some(Previous),
                None,
                None,
                Some(First),
                Some(Last)
            ]
        );
    }

    #[test]
    fn vertical_steps_on_up_and_down_in_either_direction() {
        use Step::*;
        let expected = [
            None,
            None,
            Some(Previous),
            Some(Next),
            Some(First),
            Some(Last),
        ];
        assert_eq!(steps(Vertical, Ltr), expected);
        assert_eq!(steps(Vertical, Rtl), expected);
    }

    #[test]
    fn other_keys_are_no_step() {
        for key in [
            Enter,
            Space,
            Tab,
            Escape,
            PageUp,
            PageDown,
            Text("a"),
            Shortcut('a'),
        ] {
            for orientation in [Horizontal, Vertical] {
                for dir in [Ltr, Rtl] {
                    assert_eq!(Step::from_key(key, orientation, dir), None, "{key:?}");
                }
            }
        }
    }
}
