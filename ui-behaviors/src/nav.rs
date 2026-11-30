use crate::{Collection, Direction, Edge, Navigation, RowKind};

pub(crate) fn pickable<C: Collection + ?Sized>(rows: &C, index: usize) -> bool {
    takes(Disabled::Skip, rows, index)
}

pub(crate) fn takes<C: Collection + ?Sized>(rule: Disabled, rows: &C, index: usize) -> bool {
    takes_row(rule, rows.row_kind(index), || rows.disabled(index))
}

pub(crate) fn takes_row(rule: Disabled, kind: RowKind, disabled: impl FnOnce() -> bool) -> bool {
    kind == RowKind::Choice && (rule == Disabled::Focus || !disabled())
}

pub(crate) fn recover<C: Collection + ?Sized>(
    rule: Disabled,
    rows: &C,
    key: &C::Key,
    at: usize,
) -> Option<usize> {
    let n = rows.len();
    let found = if at < n && rows.key(at) == *key {
        Some(at)
    } else {
        rows.index_of(key)
    };
    let i = found.unwrap_or(at).min(n.checked_sub(1)?);
    (i..n)
        .find(|&j| takes(rule, rows, j))
        .or_else(|| (0..i).rev().find(|&j| takes(rule, rows, j)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disabled {
    Skip,
    Focus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageWithNoRow {
    First,
    ByDirection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Policy {
    pub(crate) disabled: Disabled,
    pub(crate) edge: Edge,
    pub(crate) page_with_no_row: PageWithNoRow,
}

impl Policy {
    pub(crate) const fn listbox(edge: Edge) -> Policy {
        Policy {
            disabled: Disabled::Skip,
            edge,
            page_with_no_row: PageWithNoRow::First,
        }
    }

    pub(crate) const COMBOBOX: Policy = Policy {
        disabled: Disabled::Skip,
        edge: Edge::Wrap,
        page_with_no_row: PageWithNoRow::ByDirection,
    };

    pub(crate) const MENU: Policy = Policy {
        disabled: Disabled::Focus,
        edge: Edge::Wrap,
        page_with_no_row: PageWithNoRow::ByDirection,
    };

    pub(crate) const fn roving(edge: Edge) -> Policy {
        Policy {
            disabled: Disabled::Focus,
            edge,
            page_with_no_row: PageWithNoRow::ByDirection,
        }
    }

    pub(crate) fn land<C: Collection + ?Sized>(
        self,
        rows: &C,
        from: Option<usize>,
        to: &Navigation<C::Key>,
    ) -> Option<usize> {
        let n = rows.len();
        let takes = |i: &usize| takes(self.disabled, rows, *i);
        let first = || (0..n).find(takes);
        let last = || (0..n).rev().find(takes);
        let Some(i) = from else {
            return match to {
                Navigation::Last | Navigation::Previous => last(),
                Navigation::Page {
                    direction: Direction::Backward,
                    ..
                } if self.page_with_no_row == PageWithNoRow::ByDirection => last(),
                Navigation::To(key) => rows.index_of(key).filter(takes),
                _ => first(),
            };
        };
        let i = i.min(n.checked_sub(1)?);
        let at_an_end = |wrap_to: &dyn Fn() -> Option<usize>| match self.edge {
            Edge::Wrap => wrap_to(),
            Edge::Clamp => Some(i),
        };
        match to {
            Navigation::First => first(),
            Navigation::Last => last(),
            Navigation::Next => (i + 1..n).find(takes).or_else(|| at_an_end(&first)),
            Navigation::Previous => (0..i).rev().find(takes).or_else(|| at_an_end(&last)),
            Navigation::Page {
                direction: Direction::Forward,
                stride,
            } => {
                let t = i.saturating_add(stride.get()).min(n - 1);
                (i + 1..=t)
                    .rev()
                    .find(takes)
                    .or_else(|| (t + 1..n).find(takes))
                    .or(Some(i))
            }
            Navigation::Page {
                direction: Direction::Backward,
                stride,
            } => {
                let t = i.saturating_sub(stride.get());
                (t..i)
                    .find(takes)
                    .or_else(|| (0..t).rev().find(takes))
                    .or(Some(i))
            }
            Navigation::To(key) => rows.index_of(key).filter(takes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;

    struct Tab;

    impl Item for Tab {
        type Key = ();
        fn key(&self) {}
        fn label(&self) -> &str {
            ""
        }
    }

    fn tabs(len: usize) -> Vec<Tab> {
        (0..len).map(|_| Tab).collect()
    }

    fn land(to: Navigation<()>, at: usize, len: usize, edge: Edge) -> Option<usize> {
        Policy::roving(edge).land(&tabs(len), Some(at), &to)
    }

    #[test]
    fn next_and_previous_wrap_at_the_ends() {
        use Navigation::{Next, Previous};
        assert_eq!(land(Next, 3, 4, Edge::Wrap), Some(0));
        assert_eq!(land(Previous, 0, 4, Edge::Wrap), Some(3));
        assert_eq!(land(Next, 1, 4, Edge::Wrap), Some(2));
        assert_eq!(land(Previous, 2, 4, Edge::Wrap), Some(1));
        assert_eq!(land(Next, 0, 1, Edge::Wrap), Some(0));
        assert_eq!(land(Previous, 0, 1, Edge::Wrap), Some(0));
    }

    #[test]
    fn next_and_previous_stop_at_the_ends_when_clamped() {
        use Navigation::{Next, Previous};
        assert_eq!(land(Next, 3, 4, Edge::Clamp), Some(3));
        assert_eq!(land(Previous, 0, 4, Edge::Clamp), Some(0));
        assert_eq!(land(Next, 1, 4, Edge::Clamp), Some(2));
        assert_eq!(land(Previous, 2, 4, Edge::Clamp), Some(1));
    }

    #[test]
    fn first_and_last_ignore_the_edge() {
        for edge in [Edge::Wrap, Edge::Clamp] {
            assert_eq!(land(Navigation::First, 2, 4, edge), Some(0));
            assert_eq!(land(Navigation::Last, 1, 4, edge), Some(3));
        }
    }

    #[test]
    fn no_items_is_no_landing_and_past_the_end_counts_as_last() {
        use Navigation::{First, Last, Next, Previous};
        for to in [Previous, Next, First, Last] {
            assert_eq!(land(to, 0, 0, Edge::Wrap), None);
        }
        assert_eq!(land(Next, 9, 4, Edge::Clamp), Some(3));
        assert_eq!(land(Next, 9, 4, Edge::Wrap), Some(0));
        assert_eq!(land(Previous, 9, 4, Edge::Wrap), Some(2));
    }
}
