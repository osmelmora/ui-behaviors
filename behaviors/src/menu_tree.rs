use crate::collection::Collection;
use crate::menu::Anchor;
use crate::safe_area::{Point, Rect, SafeArea, Verdict};
use crate::typeahead::Typeahead;

#[derive(Clone, Debug)]
pub(crate) struct Tree<K> {
    pub(crate) root: LevelState<K>,
    pub(crate) anchor: Option<Anchor>,
    pub(crate) pointer: PointerAt<K>,
}

impl<K> Default for Tree<K> {
    fn default() -> Self {
        Tree {
            root: LevelState::default(),
            anchor: None,
            pointer: PointerAt {
                at: None,
                over: None,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LevelState<K> {
    pub(crate) highlight: Highlight<K>,
    pub(crate) typeahead: Typeahead,
}

impl<K> Default for LevelState<K> {
    fn default() -> Self {
        LevelState {
            highlight: Highlight::NoRowYet,
            typeahead: Typeahead::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Highlight<K> {
    NoRowYet,
    Row(Row<K>),
    Open(Box<Opened<K>>),
}

#[derive(Clone, Debug)]
pub(crate) struct Row<K> {
    pub(crate) cursor: Cursor<K>,
    pub(crate) opens_at: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Opened<K> {
    pub(crate) cursor: Cursor<K>,
    pub(crate) child: LevelState<K>,
    pub(crate) crossing: Option<SafeArea>,
}

#[derive(Clone, Debug)]
pub(crate) struct Cursor<K> {
    pub(crate) key: K,
    pub(crate) last_index: usize,
}

impl<K: Clone + Eq> Cursor<K> {
    pub(crate) fn index_in<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        let last = rows.len().checked_sub(1)?;
        if self.last_index <= last && rows.key(self.last_index) == self.key {
            return Some(self.last_index);
        }
        Some(
            rows.index_of(&self.key)
                .unwrap_or(self.last_index.min(last)),
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PointerAt<K> {
    pub(crate) at: Option<Point>,
    pub(crate) over: Option<OverRow<K>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OverRow<K> {
    pub(crate) row: K,
    pub(crate) at: Point,
}

impl<K> Opened<K> {
    pub(crate) fn try_start_crossing(
        &mut self,
        at: Option<Point>,
        submenu: Option<Rect>,
        now: f64,
        rest: f64,
    ) {
        let (Some(at), Some(submenu), None) = (at, submenu, self.crossing) else {
            return;
        };
        let mut crossing = SafeArea::start(at);
        if crossing.track(at, submenu, now, rest) == Verdict::Holds {
            self.crossing = Some(crossing);
        }
    }

    pub(crate) fn judge_crossing_over_a_sibling(
        &mut self,
        at: Point,
        submenu: Option<Rect>,
        now: f64,
        rest: f64,
    ) {
        if let (Some(crossing), Some(submenu)) = (&mut self.crossing, submenu)
            && crossing.track(at, submenu, now, rest) != Verdict::Holds
        {
            self.crossing = None;
        }
    }
}

impl<K: Clone + Eq> LevelState<K> {
    pub(crate) fn cursor(&self) -> Option<&Cursor<K>> {
        match &self.highlight {
            Highlight::NoRowYet => None,
            Highlight::Row(row) => Some(&row.cursor),
            Highlight::Open(opened) => Some(&opened.cursor),
        }
    }

    pub(crate) fn opened(&self) -> Option<&Opened<K>> {
        match &self.highlight {
            Highlight::Open(opened) => Some(opened),
            Highlight::NoRowYet | Highlight::Row(_) => None,
        }
    }

    pub(crate) fn opened_mut(&mut self) -> Option<&mut Opened<K>> {
        match &mut self.highlight {
            Highlight::Open(opened) => Some(opened),
            Highlight::NoRowYet | Highlight::Row(_) => None,
        }
    }

    pub(crate) fn highlight(&mut self, cursor: Cursor<K>) {
        match &mut self.highlight {
            Highlight::Open(opened) if opened.cursor.key == cursor.key => opened.cursor = cursor,
            Highlight::Row(row) if row.cursor.key == cursor.key => row.cursor = cursor,
            highlight => {
                *highlight = Highlight::Row(Row {
                    cursor,
                    opens_at: None,
                });
            }
        }
    }

    pub(crate) fn open_at_unless_pending(&mut self, due: f64) {
        if let Highlight::Row(row) = &mut self.highlight {
            row.opens_at.get_or_insert(due);
        }
    }

    pub(crate) fn open_child(&mut self, cursor: Cursor<K>) {
        match &mut self.highlight {
            Highlight::Open(opened) if opened.cursor.key == cursor.key => opened.cursor = cursor,
            highlight => {
                *highlight = Highlight::Open(Box::new(Opened {
                    cursor,
                    child: LevelState::default(),
                    crossing: None,
                }));
            }
        }
    }

    pub(crate) fn close_child(&mut self) {
        if let Highlight::Open(opened) = std::mem::replace(&mut self.highlight, Highlight::NoRowYet)
        {
            self.highlight = Highlight::Row(Row {
                cursor: opened.cursor,
                opens_at: None,
            });
        }
    }

    fn descend(&mut self, depth: usize) -> Option<&mut LevelState<K>> {
        match depth {
            0 => Some(self),
            _ => self.opened_mut()?.child.descend(depth - 1),
        }
    }

    fn next_wake(&self) -> Option<f64> {
        let wakes = match &self.highlight {
            Highlight::NoRowYet => [None, None],
            Highlight::Row(row) => [row.opens_at, None],
            Highlight::Open(opened) => [
                opened.crossing.and_then(SafeArea::rests_at),
                opened.child.next_wake(),
            ],
        };
        wakes.into_iter().flatten().min_by(f64::total_cmp)
    }
}

impl<K: Clone + Eq> Tree<K> {
    pub(crate) fn levels(&self) -> impl Iterator<Item = &LevelState<K>> {
        std::iter::successors(Some(&self.root), |level| {
            level.opened().map(|opened| &opened.child)
        })
    }

    pub(crate) fn level_mut(&mut self, depth: usize) -> Option<&mut LevelState<K>> {
        self.root.descend(depth)
    }

    pub(crate) fn submenu_depth(&self, trigger: &K) -> Option<usize> {
        self.levels()
            .position(|level| {
                level
                    .opened()
                    .is_some_and(|opened| opened.cursor.key == *trigger)
            })
            .map(|parent| parent + 1)
    }

    pub(crate) fn next_wake(&self) -> Option<f64> {
        self.root.next_wake()
    }

    pub(crate) fn record_pointer(&mut self, at: Point, submenu_of: impl Fn(&K) -> Option<Rect>) {
        self.pointer.at = Some(at);
        let mut level = Some(&mut self.root);
        while let Some(opened) = level.and_then(LevelState::opened_mut) {
            let arrived = submenu_of(&opened.cursor.key).is_some_and(|rect| rect.contains(at));
            if arrived {
                opened.crossing = None;
            }
            level = Some(&mut opened.child);
        }
    }
}
