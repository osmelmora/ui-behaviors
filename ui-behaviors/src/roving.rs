use crate::{Direction, Edge, KeyName, LayoutDirection};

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
    /// Back one item. Before the first it wraps or stays put, by the [`Edge`].
    Previous,
    /// On one item. Past the last it wraps or stays put, by the [`Edge`].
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

    /// The item this step lands on from item `at` of `len` items that all take focus. `Next`
    /// past the last item and `Previous` before the first wrap or stay put, by `edge`; `First`
    /// and `Last` ignore it. An `at` past the end counts as the last item. `None` only when
    /// `len` is 0. Landing where it started (`Some(at)`) is a move that changes nothing.
    pub fn land(self, at: usize, len: usize, edge: Edge) -> Option<usize> {
        let last = len.checked_sub(1)?;
        let at = at.min(last);
        Some(match (self, edge) {
            (Step::First, _) => 0,
            (Step::Last, _) => last,
            (Step::Next, Edge::Wrap) => (at + 1) % len,
            (Step::Next, Edge::Clamp) => (at + 1).min(last),
            (Step::Previous, Edge::Wrap) => (at + last) % len,
            (Step::Previous, Edge::Clamp) => at.saturating_sub(1),
        })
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

    #[test]
    fn next_and_previous_wrap_at_the_ends() {
        assert_eq!(Step::Next.land(3, 4, Edge::Wrap), Some(0));
        assert_eq!(Step::Previous.land(0, 4, Edge::Wrap), Some(3));
        assert_eq!(Step::Next.land(1, 4, Edge::Wrap), Some(2));
        assert_eq!(Step::Previous.land(2, 4, Edge::Wrap), Some(1));
        assert_eq!(Step::Next.land(0, 1, Edge::Wrap), Some(0));
        assert_eq!(Step::Previous.land(0, 1, Edge::Wrap), Some(0));
    }

    #[test]
    fn next_and_previous_stop_at_the_ends_when_clamped() {
        assert_eq!(Step::Next.land(3, 4, Edge::Clamp), Some(3));
        assert_eq!(Step::Previous.land(0, 4, Edge::Clamp), Some(0));
        assert_eq!(Step::Next.land(1, 4, Edge::Clamp), Some(2));
        assert_eq!(Step::Previous.land(2, 4, Edge::Clamp), Some(1));
    }

    #[test]
    fn first_and_last_ignore_the_edge() {
        for edge in [Edge::Wrap, Edge::Clamp] {
            assert_eq!(Step::First.land(2, 4, edge), Some(0));
            assert_eq!(Step::Last.land(1, 4, edge), Some(3));
        }
    }

    #[test]
    fn no_items_is_no_landing_and_past_the_end_counts_as_last() {
        for step in [Step::Previous, Step::Next, Step::First, Step::Last] {
            assert_eq!(step.land(0, 0, Edge::Wrap), None);
        }
        assert_eq!(Step::Next.land(9, 4, Edge::Clamp), Some(3));
        assert_eq!(Step::Next.land(9, 4, Edge::Wrap), Some(0));
        assert_eq!(Step::Previous.land(9, 4, Edge::Wrap), Some(2));
    }
}
