//! Grid: cells in rows and columns with one Tab stop, focus that moves in two dimensions, and
//! a rectangle selection, as the WAI-ARIA grid pattern (data grid) describes, with the keys of
//! vercel's `createGridFocus` and `createCellRange`.
//!
//! The app owns the cells, in row-major order, and hands them over as a [`Rectangular`] on
//! every call. The grid stores keys only: the active cell and the range's two corners. The
//! active cell has the one Tab stop. Before the first input it is the first enabled cell, row
//! by row. It stays where it was when focus leaves the grid, so Tab
//! comes back to it.
//!
//! | Key | Does |
//! |---|---|
//! | Up, Down, Left, Right | Move to the next enabled cell that way in the row or column, and stop at its end. Left and Right swap right to left. |
//! | Home, End | The first or last enabled cell of the row. |
//! | ⌘ or Ctrl+Home, ⌘ or Ctrl+End | The first or last enabled cell of the grid, row by row. |
//! | Page Up, Page Down | The same column `page` rows up or down, by the list rule: the farthest enabled cell within the page, else the next one past it. |
//! | Shift+Up, Down, Left, Right | Multiple: move the range's far corner one cell, with ⌘ or Ctrl to the grid's edge. Focus stays. |
//! | Shift+Home, Shift+End | Multiple: the far corner to the start or end of its row, with ⌘ or Ctrl to the grid's first or last cell. |
//! | Shift+Space | Multiple: select the rows the range covers. |
//! | ⌘ or Ctrl+Space | Multiple: select the columns the range covers. |
//! | ⌘ or Ctrl+A | Multiple: select every cell. |
//! | Escape | Multiple, with a range: select nothing. Otherwise it passes. |
//!
//! A move drops the range. A key with Alt passes, and so does every key not named above. ⌘ and
//! Ctrl both count as the modifier, [`Mods::primary`] or [`Mods::secondary`], as vercel reads
//! `ctrlKey || metaKey`.
//!
//! A range runs from its anchor, the active cell when it began, to its far corner. It selects
//! the enabled cells of the rectangle between them. [`Grid::range`] is the smallest rectangle
//! that holds every selected cell. After a key changes the range, [`Outcome::announce`] carries
//! that rectangle, or the active cell alone when nothing is selected, for the host to say as
//! vercel does: "1 cell selected", "2 rows by 3 columns selected". A Shift move back onto the
//! anchor selects nothing.
//!
//! When the app reorders the cells, disables some or changes the column count, the range covers
//! the rectangle between where its two corners are now, and [`Grid::selection`] and
//! [`Grid::range`] read that rectangle. When the app removes either corner, the grid selects
//! nothing.
//!
//! A press makes its cell active and drops the range. Shift+press in multiple selection, after
//! a key the grid handles or a press, selects the range from the anchor to the pressed cell and
//! leaves the active cell where it was.
//!
//! In multiple selection a pointer drag selects from the cell it pressed to each cell it
//! reaches, and nothing while it is back on the pressed cell. The host calls
//! [`Grid::start_drag`] once the pointer has moved too far for a click, [`Grid::select`] for
//! each cell the pointer reaches, and [`Grid::end_drag`] when the drag ends in any way. The
//! range stays then. Outside the grid the pointer reaches no cell, so the range stays as it
//! was. A drag says nothing.
//!
//! Copy, cut, paste and Delete act on [`Grid::target`]. The app owns the cells' texts, so the host
//! binds those keys, and reads and writes the clipboard's text with [`tsv`](crate::tsv).
//! [`Landing::at`] says which cell takes which pasted text, and [`Grid::select`] then selects the
//! cells the paste covers.
//!
//! Disabled cells take no focus. The keys pass over them, as vercel's do. With no enabled cell,
//! every key passes.
//!
//! Where this differs from vercel:
//!
//! - The active cell is a key, not a place. A cell that a sort moves keeps focus at its new
//!   place. When the app removes or disables it, focus goes to the next enabled cell in
//!   row-major order, else the one before. Vercel keeps the row and column, so focus stays on
//!   whatever cell now sits there. This is how [`Cursor`] treats a row in every widget here.
//! - Page Up and Page Down take the list rule above. Vercel goes to the cell in the target row,
//!   else the next enabled one past it, else the one a row short of it.
//! - ⌘ or Ctrl with Page Up or Page Down passes. Vercel moves by a page.
//! - A range never selects a disabled cell, since [`Selection`] never selects a disabled row.
//!   So the size the grid says, and the rows Shift+Space and the columns ⌘+Space take, are
//!   those of the selected cells. Vercel marks every cell of the rectangle selected and reads
//!   the whole rectangle.
//! - Before the first move or press, vercel has no active cell. Its range keys then start at
//!   row 0, column 0, even when that cell is disabled or when every cell is, and Escape or a
//!   Shift move that drops a range says nothing. Here the first enabled cell is active from the
//!   start, since it shows focus, so a range starts there and a dropped range says "1 cell
//!   selected" as it does after a move.
//! - Shift+press selects a range after any key the grid handles or a press. Vercel's
//!   Shift+press needs a move or a press first, so after Shift keys alone it moves focus and
//!   drops the range.
//! - A press on a disabled cell changes no cell state, and a drag from one selects nothing.
//!   Vercel drops the range at the press and selects from that cell.
//! - A press and a drag act once the pointer is known to click or to drag. Vercel makes the
//!   cell active and drops the range on pointer down, and drags from the first move.
//! - Every press focuses the grid, Shift+press included. Vercel's Shift+press leaves focus where
//!   it was.
//! - [`Grid::target`] leaves out a range's outer rows and columns that hold no selected cell, and
//!   [`Landing::at`] every disabled cell. Vercel copies and writes the whole rectangle.
//!
//! The host edits a cell's text in place, as the APG pattern's Enter and F2 do, and moves on
//! with [`Grid::step`] once a save by Enter or Tab ends it. The grid stores nothing about it.
//!
//! Sorting, column resizing and reordering, and merged cells are not here.

use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::nav::{self, Disabled, PageWithNoRow, Policy};
use crate::{
    Collection, Cursor, Direction, Edge, KeyName, KeyPress, LayoutDirection, Mods, Navigation,
    RangeMode, Rectangular, RowKind, Selection,
};

const MOVES: Policy = Policy {
    disabled: Disabled::Skip,
    edge: Edge::Clamp,
    page_with_no_row: PageWithNoRow::ByDirection,
};

/// A rectangle of cells by row and column, from 0, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The first row.
    pub top: usize,
    /// The first column.
    pub left: usize,
    /// The last row.
    pub bottom: usize,
    /// The last column.
    pub right: usize,
}

impl Bounds {
    fn around((r1, c1): (usize, usize), (r2, c2): (usize, usize)) -> Self {
        Bounds {
            top: r1.min(r2),
            left: c1.min(c2),
            bottom: r1.max(r2),
            right: c1.max(c2),
        }
    }

    /// How many rows it spans.
    pub fn rows(&self) -> usize {
        self.bottom - self.top + 1
    }

    /// How many columns it spans.
    pub fn columns(&self) -> usize {
        self.right - self.left + 1
    }

    /// Whether the cell at `row` and `column` is inside it.
    pub fn contains(&self, row: usize, column: usize) -> bool {
        (self.top..=self.bottom).contains(&row) && (self.left..=self.right).contains(&column)
    }
}

/// Which parts of the grid an input changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The active cell changed.
    pub active: bool,
    /// The range changed: its anchor, its far corner, or whether there is one.
    pub selection: bool,
}

/// What one input did. Carry out `focus`, `reveal` and `announce`, then return `handled` to the
/// renderer.
#[must_use = "carry out the outcome and return `handled` to the renderer"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The input was the grid's: consume it. `false` lets the renderer pass a key on.
    pub handled: bool,
    /// What the input changed.
    pub changes: Changes,
    /// Move real focus to the grid, without the ring: a press.
    pub focus: bool,
    /// Scroll this cell into view: the active cell after a move or a press, or the far corner
    /// after a Shift move.
    pub reveal: Option<K>,
    /// Say how many rows and columns are selected now: a key or [`Grid::select`] changed the
    /// range. It is the active cell alone when nothing is selected.
    pub announce: Option<Bounds>,
}

impl<K> Outcome<K> {
    fn unhandled() -> Self {
        Outcome {
            handled: false,
            changes: Changes::default(),
            focus: false,
            reveal: None,
            announce: None,
        }
    }
}

/// A grid's behavior state. It stores keys, never cells or places: every method takes the
/// cells as they are now.
#[derive(Clone, Debug)]
pub struct Grid<K> {
    active: Option<Cursor<K>>,
    selects: bool,
    range: Option<Corners<K>>,
    dragging: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Corners<K> {
    anchor: K,
    far_corner: K,
}

/// Which way [`Grid::step`] moves: by row, or by column order, which is not a side of the
/// screen. The next column is to the left in a grid laid out right to left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The row above.
    Up,
    /// The row below.
    Down,
    /// The column before.
    PreviousColumn,
    /// The column after.
    NextColumn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    One(Way),
    Far(Way),
    RowStart,
    RowEnd,
    First,
    Last,
    Page(Direction),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    Move(Goal),
    Extend(Goal),
    Rows,
    Columns,
    All,
    Collapse,
    Pass,
}

impl<K: Clone + Eq + Hash + Debug> Grid<K> {
    fn new(selects: bool) -> Self {
        Grid {
            active: None,
            selects,
            range: None,
            dragging: false,
        }
    }

    /// No selection: Shift with a key moves as the key alone does, and cells read neither
    /// selected nor unselected.
    pub fn none() -> Self {
        Grid::new(false)
    }

    /// A rectangle selection by Shift with the keys and a press, and by dragging.
    pub fn multiple() -> Self {
        Grid::new(true)
    }

    /// Whether cells read as selected or unselected: `true` for [`Grid::multiple`].
    pub fn selects(&self) -> bool {
        self.selects
    }

    /// The selected cells in `cells` now: the enabled cells of the rectangle between the
    /// range's corners, whatever the corner cells themselves are now. None without a range or
    /// after the app removed a corner. Read them with [`Selection::is_selected`] and
    /// [`Selection::selected_keys`], passing the same cells. [`Selection::none`] for
    /// [`Grid::none`]. Two [`Collection::index_of`] for the corners, plus O(cells the rectangle
    /// covers).
    pub fn selection<C: Collection<Key = K> + ?Sized>(
        &self,
        cells: &Rectangular<'_, C>,
    ) -> Selection<K> {
        if !self.selects {
            return Selection::none();
        }
        let mut selection = Selection::multi(false);
        if let Some((anchor, far_corner)) = self.corners(cells) {
            selection.extend_between(cells, anchor, far_corner, RangeMode::Replace);
        }
        selection
    }

    /// The active cell in `cells` now: the one stored, followed to where it moved, or the next
    /// enabled cell when the app removed or disabled it. Before the first input, the first
    /// enabled cell. `None` when no cell is enabled. O(1) while the cell stays where it was,
    /// one [`Collection::index_of`] when it moved, and a scan to the nearest enabled cell
    /// otherwise.
    pub fn active<C: Collection<Key = K> + ?Sized>(
        &self,
        cells: &Rectangular<'_, C>,
    ) -> Option<usize> {
        match &self.active {
            Some(cursor) => cursor.index_in(cells, Disabled::Skip),
            None => (0..cells.len()).find(|&i| nav::pickable(cells, i)),
        }
    }

    /// The smallest rectangle that holds every selected cell. `None` without a range, after the
    /// app removed a corner, and when the rectangle between the corners holds no enabled cell.
    /// Two [`Collection::index_of`] for the corners, plus O(cells that rectangle covers) at
    /// most.
    pub fn range<C: Collection<Key = K> + ?Sized>(
        &self,
        cells: &Rectangular<'_, C>,
    ) -> Option<Bounds> {
        selected_bounds(cells, self.corners(cells)?)
    }

    /// What copy, cut, paste and Delete act on: [`Grid::range`], else the active cell alone. It can
    /// hold disabled cells between enabled ones. `None` when no cell is enabled. Finds the active
    /// cell as [`Grid::active`] does, and costs what [`Grid::range`] does.
    pub fn target<C: Collection<Key = K> + ?Sized>(
        &self,
        cells: &Rectangular<'_, C>,
    ) -> Option<Bounds> {
        let active = self.active(cells)?;
        Some(selected_or_active(cells, self.corners(cells), active))
    }

    /// One key press on the grid, which has focus, in a window laid out in `dir`. `page` is how
    /// many rows Page Up and Page Down move: the rows that show. See the module docs for the
    /// keys.
    ///
    /// A key the grid handles finds the active cell as [`Grid::active`] does, and the range's
    /// two corners with one [`Collection::index_of`] each while there is a range. A move then
    /// costs O(columns) along a row and O(rows) along a column, ⌘ or Ctrl with Home or End
    /// O(cells). A key that changes the range costs O(cells the new rectangle covers) to find
    /// the size it says, and Shift+Space and ⌘+Space as much again for the old one.
    pub fn on_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
        dir: LayoutDirection,
    ) -> Outcome<K> {
        let keyed = keymap(press, dir, self.selects);
        if keyed == Keyed::Pass {
            return Outcome::unhandled();
        }
        let corners = self.store_resolved_range(cells);
        if keyed == Keyed::Collapse && corners.is_none() {
            return Outcome::unhandled();
        }
        let Some(at) = self.store_resolved_active(cells) else {
            return Outcome::unhandled();
        };
        let before = self.stamp();
        let shape = Shape::of(cells);
        let corner = |row: usize, column: usize| shape.at(row, column).min(cells.len() - 1);
        let mut reveal = None;
        let next = match keyed {
            Keyed::Move(goal) => {
                let to = land(cells, shape, at, goal, page).unwrap_or(at);
                self.active = Some(Cursor::from_trusted_index(cells, to));
                reveal = Some(cells.key(to));
                None
            }
            Keyed::Extend(goal) => {
                let (anchor, from) = corners.unwrap_or((at, at));
                let to = by_place_including_disabled(shape, cells.len(), from, goal);
                reveal = Some(cells.key(to));
                (to != anchor).then_some((anchor, to))
            }
            Keyed::Rows | Keyed::Columns => {
                let b = selected_or_active(cells, corners, at);
                Some(match keyed {
                    Keyed::Rows => (corner(b.top, 0), corner(b.bottom, shape.columns - 1)),
                    _ => (corner(0, b.left), corner(shape.rows - 1, b.right)),
                })
            }
            Keyed::All => Some((0, cells.len() - 1)),
            Keyed::Collapse => None,
            Keyed::Pass => unreachable!("passed above"),
        };
        self.range = next.map(|(anchor, far_corner)| Corners {
            anchor: cells.key(anchor),
            far_corner: cells.key(far_corner),
        });
        let changes = self.changes(&before);
        let moved = matches!(keyed, Keyed::Move(_));
        Outcome {
            handled: true,
            changes,
            focus: false,
            reveal,
            announce: (changes.selection && !moved).then(|| selected_or_active(cells, next, at)),
        }
    }

    /// A press on the cell holding `key`, a pointer's or assistive technology's, with the
    /// modifiers held. It focuses the grid. In multiple selection, after a key the grid handles
    /// or a press, Shift selects the range from the anchor to the cell, and the active cell
    /// stays.
    /// Otherwise the cell becomes active and the range drops. A disabled cell, or a key no cell
    /// holds, changes no cell state and is unhandled.
    ///
    /// One [`Collection::index_of`] finds the cell. A handled press then finds the active cell
    /// as [`Grid::active`] does, and the range's two corners with one [`Collection::index_of`]
    /// each while there is a range.
    pub fn press<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
        key: &K,
        mods: Mods,
    ) -> Outcome<K> {
        let Some(to) = cells.index_of(key).filter(|&i| nav::pickable(cells, i)) else {
            return Outcome::unhandled();
        };
        let entered = self.active.is_some();
        let corners = self.store_resolved_range(cells);
        let at = self.store_resolved_active(cells);
        let before = self.stamp();
        let reveal = match at {
            Some(at) if mods.shift && entered && self.selects => {
                let anchor = corners.map_or(at, |(anchor, _)| anchor);
                self.range = Some(Corners {
                    anchor: cells.key(anchor),
                    far_corner: key.clone(),
                });
                None
            }
            _ => {
                self.active = Some(Cursor::from_trusted_index(cells, to));
                self.range = None;
                Some(key.clone())
            }
        };
        Outcome {
            handled: true,
            changes: self.changes(&before),
            focus: true,
            reveal,
            announce: None,
        }
    }

    /// The pointer that pressed the cell holding `pressed` has moved too far for a click, with
    /// `mods` held since the press. It does what [`Grid::press`] does, with nothing to reveal.
    /// In multiple selection a drag then goes on from that cell until [`Grid::end_drag`],
    /// unless Shift selected to it.
    pub fn start_drag<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
        pressed: &K,
        mods: Mods,
    ) -> Outcome<K> {
        let out = self.press(cells, pressed, mods);
        self.dragging = out.handled && self.selects && self.range.is_none();
        Outcome {
            reveal: None,
            ..out
        }
    }

    /// The drag ended, by a release or by anything that takes the pointer away. The range stays.
    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    /// Whether a pointer drag is selecting: the time to scroll the grid at its edges.
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// Makes `from` active and selects the range from it to `to`, or nothing when they are one
    /// cell: what a drag over the cells selects, or the app's own row or column header.
    /// [`Grid::none`] selects nothing and makes `from` active.
    ///
    /// A disabled `from` leaves the active cell where it was and still starts the range, and
    /// `to` can be disabled too, as a Shift key's far corner can. A key no cell holds changes
    /// nothing and is unhandled, and so is every call while no cell is enabled. It moves no
    /// focus and reveals nothing.
    ///
    /// One [`Collection::index_of`] finds each cell. The range before and the size
    /// [`Outcome::announce`] carries cost what they do in [`Grid::on_key`].
    pub fn select<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
        from: &K,
        to: &K,
    ) -> Outcome<K> {
        let (Some(anchor), Some(far_corner)) = (cells.index_of(from), cells.index_of(to)) else {
            return Outcome::unhandled();
        };
        self.store_resolved_range(cells);
        let Some(at) = self.store_resolved_active(cells) else {
            return Outcome::unhandled();
        };
        let before = self.stamp();
        let active = match nav::pickable(cells, anchor) {
            true => anchor,
            false => at,
        };
        self.active = Some(Cursor::from_trusted_index(cells, active));
        let corners = (self.selects && anchor != far_corner).then_some((anchor, far_corner));
        self.range = corners.map(|_| Corners {
            anchor: from.clone(),
            far_corner: to.clone(),
        });
        let changes = self.changes(&before);
        Outcome {
            handled: true,
            changes,
            focus: false,
            reveal: None,
            announce: changes
                .selection
                .then(|| selected_or_active(cells, corners, active)),
        }
    }

    /// Makes active the cell one move `way` from the cell holding `from`, as an arrow key moves
    /// from the active cell: past disabled cells, and at the grid's edge `from` itself. It drops
    /// the range and reveals the cell. A spreadsheet's Enter and Tab move this way once they save
    /// a cell's text: Enter down, Shift+Enter up, Tab to the next column and Shift+Tab to the one
    /// before.
    ///
    /// A key no cell holds changes nothing and is unhandled, and so is every call while no cell is
    /// enabled. When `from` is disabled now and no enabled cell lies that way, the active cell
    /// stays where it was. It moves no focus and says nothing.
    ///
    /// One [`Collection::index_of`] finds the cell, and the move costs what an arrow's does in
    /// [`Grid::on_key`].
    pub fn step<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
        from: &K,
        way: Way,
    ) -> Outcome<K> {
        let Some(from) = cells.index_of(from) else {
            return Outcome::unhandled();
        };
        self.store_resolved_range(cells);
        let Some(at) = self.store_resolved_active(cells) else {
            return Outcome::unhandled();
        };
        let before = self.stamp();
        let one = NonZeroUsize::MIN;
        let to = land(cells, Shape::of(cells), from, Goal::One(way), one)
            .filter(|&to| nav::pickable(cells, to))
            .unwrap_or(at);
        self.active = Some(Cursor::from_trusted_index(cells, to));
        self.range = None;
        Outcome {
            handled: true,
            changes: self.changes(&before),
            focus: false,
            reveal: Some(cells.key(to)),
            announce: None,
        }
    }

    fn store_resolved_active<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
    ) -> Option<usize> {
        let at = self.active(cells);
        self.active = at.map(|i| Cursor::from_trusted_index(cells, i));
        at
    }

    fn store_resolved_range<C: Collection<Key = K> + ?Sized>(
        &mut self,
        cells: &Rectangular<'_, C>,
    ) -> Option<(usize, usize)> {
        let corners = self.corners(cells);
        if corners.is_none() {
            self.range = None;
        }
        corners
    }

    fn corners<C: Collection<Key = K> + ?Sized>(
        &self,
        cells: &Rectangular<'_, C>,
    ) -> Option<(usize, usize)> {
        let range = self.range.as_ref()?;
        Some((
            cells.index_of(&range.anchor)?,
            cells.index_of(&range.far_corner)?,
        ))
    }

    fn stamp(&self) -> Stamp<K> {
        Stamp {
            active: self.active.as_ref().map(|cursor| cursor.key().clone()),
            range: self.range.clone(),
        }
    }

    fn changes(&self, before: &Stamp<K>) -> Changes {
        let after = self.stamp();
        Changes {
            active: before.active != after.active,
            selection: before.range != after.range,
        }
    }
}

/// Whether the cell at `index` of `cells` takes part in a selection, a paste, a copy, a cut and
/// Delete: an enabled cell of [`RowKind::Choice`]. Any other, a group header or a separator
/// included, copies as an empty cell, takes no pasted text and never changes. `false` past the
/// last cell. O(1).
pub fn takes_part<C: Collection + ?Sized>(cells: &C, index: usize) -> bool {
    index < cells.len() && nav::pickable(cells, index)
}

/// Where a paste lands: the texts with the cells that take them, and the corners of the rectangle
/// they cover, for [`Grid::select`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing<K> {
    /// Each cell a text lands on that [`takes_part`], with that text, row by row. Empty when every
    /// text lands on a cell that takes no part.
    pub cells: Vec<(K, String)>,
    /// The cell the first text lands on, which can be disabled.
    pub from: K,
    /// The rectangle's opposite corner, in the last row that fits and as many columns along as
    /// the longest of the rows that fit reaches. It can be disabled too.
    pub to: K,
}

impl<K: Clone + Eq + Hash + Debug> Landing<K> {
    /// Lays `rows`, such as [`from_text`](crate::tsv::from_text) reads, over `cells` with the first
    /// text on the cell holding `key`. It drops a text past the last row or column, and one on a
    /// disabled cell, which shifts no other. A row shorter than the rest leaves the cells after
    /// its end out.
    ///
    /// `None` when no cell holds `key` or the rows that fit hold no text. One
    /// [`Collection::index_of`], plus O(texts).
    pub fn at<C: Collection<Key = K> + ?Sized>(
        cells: &Rectangular<'_, C>,
        key: &K,
        rows: Vec<Vec<String>>,
    ) -> Option<Self> {
        let from = cells.index_of(key)?;
        let shape = Shape::of(cells);
        let (top, left) = shape.place(from);
        let fit = rows.iter().take(shape.rows - top);
        let widest = fit.map(Vec::len).max().filter(|&widest| widest > 0)?;
        let bottom = (top + rows.len()).min(shape.rows) - 1;
        let right = (left + widest).min(shape.columns) - 1;
        let mut landed = Vec::new();
        for (row, texts) in (top..=bottom).zip(rows) {
            for (column, text) in (left..=right).zip(texts) {
                let i = shape.at(row, column);
                if takes_part(cells, i) {
                    landed.push((cells.key(i), text));
                }
            }
        }
        Some(Landing {
            cells: landed,
            from: key.clone(),
            to: cells.key(shape.at(bottom, right).min(cells.len() - 1)),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp<K> {
    active: Option<K>,
    range: Option<Corners<K>>,
}

fn selected_bounds<C: Collection + ?Sized>(
    cells: &Rectangular<'_, C>,
    (anchor, far_corner): (usize, usize),
) -> Option<Bounds> {
    let shape = Shape::of(cells);
    let enabled = |row: usize, column: usize| takes_part(cells, shape.at(row, column));
    let mut b = Bounds::around(shape.place(anchor), shape.place(far_corner));
    let row_holds = |b: &Bounds, row: usize| (b.left..=b.right).any(|c| enabled(row, c));
    let column_holds = |b: &Bounds, column: usize| (b.top..=b.bottom).any(|r| enabled(r, column));
    while !row_holds(&b, b.top) {
        if b.top == b.bottom {
            return None;
        }
        b.top += 1;
    }
    while !row_holds(&b, b.bottom) {
        b.bottom -= 1;
    }
    while !column_holds(&b, b.left) {
        b.left += 1;
    }
    while !column_holds(&b, b.right) {
        b.right -= 1;
    }
    Some(b)
}

fn selected_or_active<C: Collection + ?Sized>(
    cells: &Rectangular<'_, C>,
    corners: Option<(usize, usize)>,
    active: usize,
) -> Bounds {
    corners
        .and_then(|corners| selected_bounds(cells, corners))
        .unwrap_or_else(|| {
            let place = Shape::of(cells).place(active);
            Bounds::around(place, place)
        })
}

#[derive(Clone, Copy, Debug)]
struct Shape {
    rows: usize,
    columns: usize,
}

impl Shape {
    fn of<C: Collection + ?Sized>(cells: &Rectangular<'_, C>) -> Self {
        Shape {
            rows: cells.rows(),
            columns: cells.columns().get(),
        }
    }

    fn at(self, row: usize, column: usize) -> usize {
        row * self.columns + column
    }

    fn place(self, index: usize) -> (usize, usize) {
        (index / self.columns, index % self.columns)
    }
}

struct Line<'a, C: ?Sized> {
    cells: &'a C,
    start: usize,
    step: usize,
    len: usize,
}

impl<'a, C: Collection + ?Sized> Line<'a, C> {
    fn row(cells: &'a C, shape: Shape, row: usize) -> Self {
        let start = shape.at(row, 0);
        Line {
            cells,
            start,
            step: 1,
            len: shape.columns.min(cells.len() - start),
        }
    }

    fn column(cells: &'a C, shape: Shape, column: usize) -> Self {
        Line {
            cells,
            start: column,
            step: shape.columns,
            len: (cells.len() - column).div_ceil(shape.columns),
        }
    }
}

impl<C: Collection + ?Sized> Collection for Line<'_, C> {
    type Key = C::Key;

    fn len(&self) -> usize {
        self.len
    }

    fn key(&self, index: usize) -> C::Key {
        self.cells.key(self.start + index * self.step)
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.cells.label(self.start + index * self.step)
    }

    fn disabled(&self, index: usize) -> bool {
        self.cells.disabled(self.start + index * self.step)
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.cells.row_kind(self.start + index * self.step)
    }
}

fn land<C: Collection + ?Sized>(
    cells: &Rectangular<'_, C>,
    shape: Shape,
    at: usize,
    goal: Goal,
    page: NonZeroUsize,
) -> Option<usize> {
    let (row, column) = shape.place(at);
    let along_row = |to: Navigation<C::Key>| {
        let line = Line::row(cells, shape, row);
        let landed = MOVES.land(&line, Some(column), &to)?;
        Some(line.start + landed)
    };
    let along_column = |to: Navigation<C::Key>| {
        let line = Line::column(cells, shape, column);
        let landed = MOVES.land(&line, Some(row), &to)?;
        Some(line.start + landed * line.step)
    };
    match goal {
        Goal::One(Way::Up) | Goal::Far(Way::Up) => along_column(Navigation::Previous),
        Goal::One(Way::Down) | Goal::Far(Way::Down) => along_column(Navigation::Next),
        Goal::One(Way::PreviousColumn) | Goal::Far(Way::PreviousColumn) => {
            along_row(Navigation::Previous)
        }
        Goal::One(Way::NextColumn) | Goal::Far(Way::NextColumn) => along_row(Navigation::Next),
        Goal::RowStart => along_row(Navigation::First),
        Goal::RowEnd => along_row(Navigation::Last),
        Goal::First => MOVES.land(cells, Some(at), &Navigation::First),
        Goal::Last => MOVES.land(cells, Some(at), &Navigation::Last),
        Goal::Page(direction) => along_column(Navigation::Page {
            direction,
            stride: page,
        }),
    }
}

fn by_place_including_disabled(shape: Shape, len: usize, from: usize, goal: Goal) -> usize {
    let (row, column) = shape.place(from);
    let (last_row, last_column) = (shape.rows - 1, shape.columns - 1);
    let (row, column) = match goal {
        Goal::One(Way::Up) => (row.saturating_sub(1), column),
        Goal::One(Way::Down) => ((row + 1).min(last_row), column),
        Goal::One(Way::PreviousColumn) => (row, column.saturating_sub(1)),
        Goal::One(Way::NextColumn) => (row, (column + 1).min(last_column)),
        Goal::Far(Way::Up) => (0, column),
        Goal::Far(Way::Down) => (last_row, column),
        Goal::Far(Way::PreviousColumn) | Goal::RowStart => (row, 0),
        Goal::Far(Way::NextColumn) | Goal::RowEnd => (row, last_column),
        Goal::First => (0, 0),
        Goal::Last => (last_row, last_column),
        Goal::Page(_) => (row, column),
    };
    shape.at(row, column).min(len - 1)
}

fn keymap(press: &KeyPress<'_>, dir: LayoutDirection, selects: bool) -> Keyed {
    let Mods {
        shift,
        primary,
        alt,
        secondary,
    } = press.mods;
    if alt {
        return Keyed::Pass;
    }
    let modifier = primary || secondary;
    let way = match (press.key, dir) {
        (KeyName::Up, _) => Some(Way::Up),
        (KeyName::Down, _) => Some(Way::Down),
        (KeyName::Left, LayoutDirection::LeftToRight)
        | (KeyName::Right, LayoutDirection::RightToLeft) => Some(Way::PreviousColumn),
        (KeyName::Right, LayoutDirection::LeftToRight)
        | (KeyName::Left, LayoutDirection::RightToLeft) => Some(Way::NextColumn),
        _ => None,
    };
    let extends = shift && selects;
    let to = |goal| {
        if extends {
            Keyed::Extend(goal)
        } else {
            Keyed::Move(goal)
        }
    };
    if let Some(way) = way {
        return match (extends, modifier) {
            (true, true) => Keyed::Extend(Goal::Far(way)),
            (_, true) => Keyed::Pass,
            _ => to(Goal::One(way)),
        };
    }
    match press.key {
        KeyName::Home if modifier => to(Goal::First),
        KeyName::Home => to(Goal::RowStart),
        KeyName::End if modifier => to(Goal::Last),
        KeyName::End => to(Goal::RowEnd),
        KeyName::PageUp if !modifier => Keyed::Move(Goal::Page(Direction::Backward)),
        KeyName::PageDown if !modifier => Keyed::Move(Goal::Page(Direction::Forward)),
        KeyName::Space if selects && shift && !modifier => Keyed::Rows,
        KeyName::Space if selects && modifier && !shift => Keyed::Columns,
        KeyName::Shortcut('a') if selects && modifier && !shift => Keyed::All,
        KeyName::Escape if selects => Keyed::Collapse,
        _ => Keyed::Pass,
    }
}
