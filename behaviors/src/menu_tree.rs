//! The open menu as one tree, for one session of its popup: each level's highlight and
//! typeahead, the submenu open from it, and the pointer's intent. [`crate::Menu`] keeps it in
//! a [`Scoped`](crate::popup::Scoped) stamped with the menu popup's session. So however the
//! menu closes (its own close, a parent's cascade, a takeover, window blur, the host's modal
//! dismiss), the whole tree reads as fresh at the next open, submenus included.
//!
//! The shape holds the tree's rules, so nothing re-checks them:
//! - A level has at most one open child, and only through [`Highlight::Open`], whose row is
//!   the child's trigger. So two sibling submenus can't both be open, a submenu can't be open
//!   under a closed level, and while a submenu is open its parent highlights its trigger.
//! - A pending hover-open lives on the highlighted row ([`Row::opens_at`]), and a row with a
//!   pending open has no child. So the row that will open is the one that shows, at the
//!   deepest open level.
//! - A safe area lives on an open level ([`Opened::safe`]): there is no crossing without a
//!   submenu to cross to.
//!
//! Rows are named by their keys, unique across the whole tree. A row is resolved to its index
//! in its level's rows at each read, so rows may change between calls.

use crate::safe_area::{Point, Rect, SafeArea, Verdict};
use crate::typeahead::Typeahead;

#[derive(Clone, Debug)]
pub(crate) struct Tree<K> {
    pub(crate) root: Branch<K>,
    /// Where a context menu opened. `None` for a menu anchored to its trigger.
    pub(crate) point: Option<Point>,
    pub(crate) pointer: PointerAt<K>,
}

impl<K> Default for Tree<K> {
    fn default() -> Self {
        Tree {
            root: Branch::default(),
            point: None,
            pointer: PointerAt {
                at: None,
                over: None,
            },
        }
    }
}

/// One open level.
#[derive(Clone, Debug)]
pub(crate) struct Branch<K> {
    pub(crate) highlight: Highlight<K>,
    pub(crate) typeahead: Typeahead,
    /// Where the host last laid this level's surface out.
    pub(crate) rect: Option<Rect>,
}

impl<K> Default for Branch<K> {
    fn default() -> Self {
        Branch {
            highlight: Highlight::None,
            typeahead: Typeahead::default(),
            rect: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Highlight<K> {
    /// After a press opened the level, until a key or the pointer picks a row.
    None,
    Row(Row<K>),
    /// The row's submenu is open: the row stays highlighted while it is.
    Open(Box<Opened<K>>),
}

#[derive(Clone, Debug)]
pub(crate) struct Row<K> {
    pub(crate) cursor: Cursor<K>,
    /// The pointer rests on this submenu row: its submenu opens at this time.
    pub(crate) opens_at: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Opened<K> {
    pub(crate) cursor: Cursor<K>,
    pub(crate) child: Branch<K>,
    /// The pointer left this row and may be heading for the child.
    pub(crate) safe: Option<SafeArea>,
}

/// A row by key, with the index it had when last written, so a row that is gone leaves the
/// highlight on the row now at that place.
#[derive(Clone, Debug)]
pub(crate) struct Cursor<K> {
    pub(crate) key: K,
    pub(crate) at: usize,
}

/// The pointer, as the host last reported it.
#[derive(Clone, Debug)]
pub(crate) struct PointerAt<K> {
    /// The last point reported, by a row or for the whole window.
    pub(crate) at: Option<Point>,
    /// The row under the pointer, which it moved over last and hasn't left, and where that
    /// row last reported it.
    pub(crate) over: Option<(K, Point)>,
}

impl<K> Opened<K> {
    /// The pointer left this row at `at`, perhaps for the submenu. A crossing starts when
    /// the submenu is laid out, the pointer isn't in it already, and the point itself holds.
    /// That first check arms the rest timer. One that is under way goes on.
    pub(crate) fn start_crossing(&mut self, at: Option<Point>, now: f64, rest: f64) {
        let (Some(at), Some(submenu), None) = (at, self.child.rect, self.safe) else {
            return;
        };
        let mut safe = SafeArea::start(at);
        if !submenu.contains(at) && safe.track(at, submenu, now, rest) == Verdict::Holds {
            self.safe = Some(safe);
        }
    }
}

impl<K: Clone + Eq> Branch<K> {
    /// The highlighted row, open or not.
    pub(crate) fn cursor(&self) -> Option<&Cursor<K>> {
        match &self.highlight {
            Highlight::None => None,
            Highlight::Row(row) => Some(&row.cursor),
            Highlight::Open(opened) => Some(&opened.cursor),
        }
    }

    pub(crate) fn opened(&self) -> Option<&Opened<K>> {
        match &self.highlight {
            Highlight::Open(opened) => Some(opened),
            Highlight::None | Highlight::Row(_) => None,
        }
    }

    pub(crate) fn opened_mut(&mut self) -> Option<&mut Opened<K>> {
        match &mut self.highlight {
            Highlight::Open(opened) => Some(opened),
            Highlight::None | Highlight::Row(_) => None,
        }
    }

    /// Highlights `cursor`'s row, closing a submenu open from another row. A row that is
    /// already highlighted keeps its open submenu, and keeps a pending open it already has,
    /// which is otherwise `opens_at`. Repeatable.
    pub(crate) fn highlight(&mut self, cursor: Cursor<K>, opens_at: Option<f64>) {
        match &mut self.highlight {
            Highlight::Open(opened) if opened.cursor.key == cursor.key => opened.cursor = cursor,
            Highlight::Row(row) if row.cursor.key == cursor.key => {
                row.cursor = cursor;
                row.opens_at = row.opens_at.or(opens_at);
            }
            highlight => *highlight = Highlight::Row(Row { cursor, opens_at }),
        }
    }

    /// Opens the submenu of `cursor`'s row, which takes the highlight. One that is already
    /// open stays as it is, with whatever is open under it.
    pub(crate) fn open_child(&mut self, cursor: Cursor<K>) {
        match &mut self.highlight {
            Highlight::Open(opened) if opened.cursor.key == cursor.key => opened.cursor = cursor,
            highlight => {
                *highlight = Highlight::Open(Box::new(Opened {
                    cursor,
                    child: Branch::default(),
                    safe: None,
                }));
            }
        }
    }

    /// Closes the open child and everything under it. Its trigger row stays highlighted.
    pub(crate) fn close_child(&mut self) {
        if let Highlight::Open(opened) = std::mem::replace(&mut self.highlight, Highlight::None) {
            self.highlight = Highlight::Row(Row {
                cursor: opened.cursor,
                opens_at: None,
            });
        }
    }

    fn descend(&mut self, depth: usize) -> Option<&mut Branch<K>> {
        match depth {
            0 => Some(self),
            _ => self.opened_mut()?.child.descend(depth - 1),
        }
    }

    fn next_wake(&self) -> Option<f64> {
        let wakes = match &self.highlight {
            Highlight::None => [None, None],
            Highlight::Row(row) => [row.opens_at, None],
            Highlight::Open(opened) => [
                opened.safe.and_then(SafeArea::rests_at),
                opened.child.next_wake(),
            ],
        };
        wakes.into_iter().flatten().min_by(f64::total_cmp)
    }
}

impl<K: Clone + Eq> Tree<K> {
    /// The open levels from the root down.
    pub(crate) fn path(&self) -> impl Iterator<Item = &Branch<K>> {
        std::iter::successors(Some(&self.root), |branch| {
            branch.opened().map(|opened| &opened.child)
        })
    }

    /// The level `depth` levels below the root, if that many are open.
    pub(crate) fn branch_mut(&mut self, depth: usize) -> Option<&mut Branch<K>> {
        self.root.descend(depth)
    }

    /// How deep the submenu that the row keyed `trigger` opens is, if it is open.
    pub(crate) fn depth_of(&self, trigger: &K) -> Option<usize> {
        self.path()
            .position(|branch| {
                branch
                    .opened()
                    .is_some_and(|opened| opened.cursor.key == *trigger)
            })
            .map(|parent| parent + 1)
    }

    /// The earliest timer anywhere in the tree: a pending open, a crossing's rest.
    pub(crate) fn next_wake(&self) -> Option<f64> {
        self.root.next_wake()
    }

    /// The pointer moved to `at`: every crossing under way is judged there, and one whose
    /// area the pointer left ends. The submenu itself lies past the area's far edge, so
    /// reaching it ends the crossing too. A move to where the pointer already is judges
    /// nothing.
    pub(crate) fn moved(&mut self, at: Point, now: f64, rest: f64) {
        if self.pointer.at.replace(at) == Some(at) {
            return;
        }
        let mut level = Some(&mut self.root);
        while let Some(opened) = level.and_then(Branch::opened_mut) {
            if let (Some(safe), Some(submenu)) = (&mut opened.safe, opened.child.rect)
                && safe.track(at, submenu, now, rest) == Verdict::Gone
            {
                opened.safe = None;
            }
            level = Some(&mut opened.child);
        }
    }
}
