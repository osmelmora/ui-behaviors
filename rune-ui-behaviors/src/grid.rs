use std::borrow::Cow;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{Cx, El, KeyEvent, LiveRegion, Tx, col, row};
use ui_behaviors::grid::{Bounds, Outcome};
use ui_behaviors::{Collection, Grid as State, LayoutDirection, Rectangular, Selection};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

const DEFAULT_PAGE_ROWS: NonZeroUsize = NonZeroUsize::new(10).unwrap();

/// One cell, for the kit's cell renderer. The kit returns the cell's visuals. The adapter puts
/// them inside the accessible cell, hidden from assistive technology and inert, and the cell
/// carries key, role, name, row and column index, selected and disabled state, so the kit sets
/// none of those.
#[non_exhaustive]
pub struct CellView<'a, K> {
    /// The cell's row, from 0.
    pub row: usize,
    /// The cell's column, from 0.
    pub column: usize,
    /// The cell's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the cell's accessible name.
    pub label: Cow<'a, str>,
    /// The active descendant: paint it as focused. Rune paints no ring on a cell.
    pub active: bool,
    /// The cell is selected. Never true for a disabled cell.
    pub selected: bool,
    /// The cells' collection disables it: it takes no focus and no press.
    pub disabled: bool,
}

type CellRender<S, K> = Rc<dyn for<'a> Fn(&S, &CellView<'a, K>) -> El>;

/// A data grid over the cells `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Grid`] the app stores. A cheap descriptor: build it where needed, in `view`
/// and in a handler.
///
/// `C` lists the cells in row-major order, and the `columns` function given to [`Grid::new`]
/// reads how many cells a row has from them. Every cell is mounted. The grid is one Tab stop
/// with `active_descendant`: `ui-behaviors` owns every key, and no cell takes focus. Each row
/// reads its row index and each cell its row and column index, both from 1, and the grid
/// reads both counts. In multiple selection each cell reads selected or unselected, and the
/// grid says `multiselectable`. A key that changes the selection says its size, such as "2
/// rows by 3 columns selected".
///
/// A pointer press on a cell, and assistive technology's Click on one, make it active and
/// focus the grid. Shift+press selects from the anchor to the cell. A pointer press on a
/// disabled cell changes no cell state, and the grid takes focus, since Rune focuses the
/// ancestor with a key handler on pointer down.
///
/// On macOS, Control works as ⌘ does with every key, as vercel reads `ctrlKey || metaKey`.
/// Elsewhere Meta works as Ctrl does, except with A: Rune sends Meta+A as text, which the
/// grid leaves to the app and the desktop.
pub struct Grid<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: CellRender<S, C::Key>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
    columns: fn(&C) -> NonZeroUsize,
    page: NonZeroUsize,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, C: Collection + ?Sized> Copy for Wiring<S, C> {}

impl<S: 'static, C> Grid<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the grid element and prefixes its rows' and cells' keys; unique in the
    /// window. `columns` reads how many cells each row of `C` has. When the cells don't fill
    /// whole rows of that many, the grid shows no rows and takes no key, and a debug build
    /// panics.
    pub fn new(
        scope: &'static str,
        lens: Lens<S, C, State<C::Key>>,
        columns: fn(&C) -> NonZeroUsize,
    ) -> Self {
        Grid {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                columns,
                page: DEFAULT_PAGE_ROWS,
            },
            render: Rc::new(|_, cell| rune::text(cell.label.to_string())),
        }
    }

    /// The kit's visuals for one cell. Default: the label as text. They are inert, as HTML's
    /// `inert` is: nothing in them takes focus, so the grid stays one Tab stop, and a press on
    /// them is a press on the cell.
    pub fn cell(mut self, render: impl Fn(&S, &CellView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// How many rows Page Up and Page Down move: the rows that show. Default 10.
    pub fn page_rows(mut self, rows: NonZeroUsize) -> Self {
        self.wiring.page = rows;
        self
    }

    /// The grid element: `host`, the kit's container, with the grid's role, name, counts,
    /// focus, keys, rows and cells. Make `host` scroll when the grid can be taller or wider
    /// than it: a key reveals the cell it lands on inside it. `dir` is the window's layout
    /// direction: rows are laid out in it and Left and Right read by it. `cx` pins `S` to the
    /// view's root. O(cells).
    pub fn view(&self, s: &S, _cx: &Cx<S>, host: El, name: &str, dir: LayoutDirection) -> El {
        let wiring = self.wiring;
        let (cells, state) = (wiring.lens.read)(s);
        let host = host
            .key(wiring.keys.owner())
            .role("grid")
            .label(name)
            .multiselectable(state.selects())
            .dir(rune_dir(dir))
            .focusable(true)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.key(s, ev, tx, dir));
        let Some(grid) = wiring.shape(cells) else {
            return host;
        };
        let columns = grid.columns().get();
        let active = state.active(&grid);
        let selection = state.selection(&grid);
        let rows = (0..grid.rows()).map(|r| {
            let first = r * columns;
            let members = (first..cells.len().min(first + columns))
                .map(|i| self.cell_element(s, &grid, &selection, i, active));
            let line = row()
                .key(wiring.keys.row(&grid.key(first)))
                .role("row")
                .row_index(r + 1)
                .children(members);
            // A focus group only so Rune reads each cell selected or unselected, and the row
            // neither. The grid is the focused node, so Rune core moves nothing in it.
            if state.selects() {
                line.focus_group()
            } else {
                line
            }
        });
        let host = host
            .row_count(grid.rows())
            .column_count(columns)
            .child(col().children(rows));
        match active {
            Some(i) => host.active_descendant(wiring.cell(&grid.key(i))),
            None => host,
        }
    }

    fn cell_element(
        &self,
        s: &S,
        grid: &Rectangular<'_, C>,
        selection: &Selection<C::Key>,
        index: usize,
        active: Option<usize>,
    ) -> El {
        let key = grid.key(index);
        let columns = grid.columns().get();
        let view = CellView {
            row: index / columns,
            column: index % columns,
            key: &key,
            label: grid.label(index),
            active: active == Some(index),
            selected: selection.is_selected(grid, index),
            disabled: grid.disabled(index),
        };
        let look = (self.render)(s, &view).a11y_hidden().inert();
        let mut cell = row()
            .key(self.wiring.cell(&key))
            .role("gridcell")
            .label(view.label.to_string())
            .row_index(view.row + 1)
            .column_index(view.column + 1)
            .child(look);
        if selection.selects() {
            cell = cell.focus_selected(view.selected);
        }
        if view.disabled {
            return cell.disabled(true);
        }
        let wiring = self.wiring;
        cell.on_press_tx(move |s: &mut S, tx: &mut Tx| wiring.press(s, &key, tx))
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn shape<'c>(&self, cells: &'c C) -> Option<Rectangular<'c, C>> {
        let shaped = Rectangular::new(cells, (self.columns)(cells));
        debug_assert!(
            shaped.is_ok(),
            "grid {:?}: {:?}",
            self.keys.owner(),
            shaped.as_ref().err()
        );
        shaped.ok()
    }

    fn cell(&self, key: &C::Key) -> String {
        self.keys.part(&format!("cell/{key}"))
    }

    fn key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx, dir: LayoutDirection) -> bool {
        let Some(press) = keys::press_with_control(ev, tx).or_else(|| keys::press(ev, tx)) else {
            return false;
        };
        let (cells, state) = (self.lens.split)(s);
        let Some(grid) = self.shape(cells) else {
            return false;
        };
        let out = state.on_key(&grid, &press, self.page, dir);
        self.carry_out(tx, out)
    }

    fn press(&self, s: &mut S, key: &C::Key, tx: &mut Tx) {
        let mods = keys::mods(tx.mods());
        let (cells, state) = (self.lens.split)(s);
        if let Some(grid) = self.shape(cells) {
            let out = state.press(&grid, key, mods);
            self.carry_out(tx, out);
        }
    }

    fn carry_out(&self, tx: &mut Tx, out: Outcome<C::Key>) -> bool {
        if out.focus {
            tx.focus(self.keys.owner(), false);
        }
        if let Some(key) = &out.reveal {
            tx.scroll_into_view_in(self.keys.owner(), self.cell(key));
        }
        if let Some(bounds) = out.announce {
            tx.announce(words(bounds), LiveRegion::Polite);
        }
        out.handled
    }
}

fn words(bounds: Bounds) -> String {
    let plural = |n: usize, one: &str, many: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    };
    match (bounds.rows(), bounds.columns()) {
        (1, 1) => "1 cell selected".to_owned(),
        (rows, columns) => format!(
            "{} by {} selected",
            plural(rows, "row", "rows"),
            plural(columns, "column", "columns")
        ),
    }
}
