use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::iter;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, col, row};
use ui_behaviors::drag::THRESHOLD;
use ui_behaviors::grid::{Bounds, Changes, Landing, Outcome, Way, takes_part};
use ui_behaviors::inline_edit::{EndReason, Start, StartReason};
use ui_behaviors::{Collection, Grid as State, LayoutDirection, Rectangular, Selection};
use ui_behaviors::{Direction, KeyName, KeyPress, Mods, tsv};

use crate::InlineEdit;
use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

const DEFAULT_PAGE_ROWS: NonZeroUsize = NonZeroUsize::new(10).unwrap();

/// How far along either axis a press on a cell travels and is still a click. Rune runs the
/// cell's press within it and the drag selects past it, so a press does one or the other.
const CLICK_SLOP: f32 = THRESHOLD as f32;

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

/// The cells a paste, a cut or Delete changes, for the app to apply in one go. See
/// [`Grid::on_write`].
#[derive(Debug)]
#[non_exhaustive]
pub struct CellWrite<'a, K> {
    /// Which key asked for it.
    pub reason: WriteReason,
    /// Each cell with its new text, row by row, at least one. An empty text clears its cell. Each
    /// [`takes_part`], and [`Grid::editable`] lets it change.
    pub cells: &'a [(K, String)],
}

/// Which key asked for a [`CellWrite`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteReason {
    /// Delete or Backspace.
    Clear,
    /// ⌘X, or Ctrl+X off macOS. The clipboard already has the texts.
    Cut,
    /// ⌘V, or Ctrl+V off macOS.
    Paste,
}

/// Where a cell was drawn, on its element: the pressed cell hears the whole drag, and finds the
/// cell under the pointer by this. The app may have moved the cells since, so `key`, the
/// element's, says which cell it was.
#[derive(Clone)]
struct CellAt {
    index: usize,
    key: String,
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
/// In multiple selection a drag from an enabled cell selects to the cell under the pointer,
/// once the pointer is more than 3 points from its press along either axis. Back on the
/// pressed cell it selects nothing. Outside the grid the range stays as it was. With Shift held
/// since the press it selects from the anchor to the pressed cell and follows the pointer no
/// further. The range stays when the drag ends, by a release, by Escape, or because the pressed
/// cell was disabled or left the view. A drag says nothing.
///
/// A drag near the grid's edge scrolls it once the app turns that on for `host`, while
/// [`Grid::dragging`](ui_behaviors::Grid::dragging):
/// `.scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(s.cells.dragging()))`.
/// See [Scrolling while dragging](crate#scrolling-while-dragging).
///
/// A finger on a cell selects when it first moves sideways, and scrolls when it first moves up
/// or down. So in multiple selection a sideways swipe on an enabled cell scrolls nothing, and a
/// finger held on one opens no [`ContextMenu`](crate::ContextMenu) around the grid, since Rune
/// keeps that press for the drag. A right click still opens it. A drag from an enabled cell
/// also never turns a [`Carousel`](crate::Carousel) or another pager around the grid.
///
/// The adapter sets `on_press` on each enabled cell. In multiple selection it also sets
/// `on_drag`, `click_slop` and `touch_drag_axis` there, and `data` on every cell. With
/// [`Grid::on_write`] or [`Grid::editing`] it sets `read_only` on each enabled cell that
/// [`Grid::editable`] keeps. With [`Grid::editing`] it sets `on_double_press` on each cell that
/// can be edited, and no press handler on the one being edited.
///
/// On macOS, Control works as ⌘ does with every key that moves or selects, as vercel reads
/// `ctrlKey || metaKey`.
/// Elsewhere Meta works as Ctrl does, except with A: Rune sends Meta+A as text, which the
/// grid leaves to the app and the desktop.
///
/// Where it differs from vercel's `createCellRange`, besides what [`ui_behaviors::grid`] lists:
///
/// - Escape ends a drag and keeps its range, and the next Escape drops it. Vercel's Escape drops
///   the range and the drag goes on.
/// - A drag near the grid's edge scrolls nothing until the app turns that on. Vercel's always
///   scrolls.
/// - Vercel leaves touch to the app, whose `touch-action` says whether a finger selects or
///   scrolls. Its examples set `none`, so a finger selects whichever way it moves.
///
/// # Copy, cut, paste and clear
///
/// The grid leaves these keys to the app until the app turns them on. They act on the selected
/// cells, or on the active cell when none is.
///
/// | Key | Turned on by | Does |
/// |---|---|---|
/// | ⌘C | [`copy_text`](Grid::copy_text) | Copies the cells as tab-separated text, which a spreadsheet pastes as cells. |
/// | ⌘V | [`on_write`](Grid::on_write) | Writes the clipboard's rows of texts from the top left cell on, as far as the grid goes. Then it selects the cells they cover and says how many. |
/// | Delete, Backspace | [`on_write`](Grid::on_write) | Clears the cells. |
/// | ⌘X | both | Copies the cells, then clears them. |
///
/// Off macOS, Ctrl takes the place of ⌘. On macOS, Control with C, X or V stays the app's. With
/// another modifier beside ⌘ the key passes, and so does Delete with ⌘, Control or Alt. A key
/// held down works once.
///
/// A disabled cell, a group header and a separator copy as empty ones and never change, and a
/// paste passes over them, so no other text changes column. They are the cells a selection
/// leaves out too: those [`takes_part`] says no to. [`Grid::editable`] names cells that stay as
/// they are too, and those read as read-only.
/// One pasted text goes to one cell, however many are selected. Copy, cut and Delete say nothing.
///
/// A cut clears the cells once the clipboard holds their text, a frame later, and leaves them as
/// they are when the clipboard refuses it or an edit started or saved meanwhile. The clipboard
/// answers a paste later too. The texts go to the cell that was the top left one at the key
/// press, or nowhere once the app has removed it. When `on_write` moves any cell the paste
/// covers, as a sort does, the paste selects nothing and makes its first cell active, wherever
/// that went. The app selects what it likes then. On the web the browser may ask the user first,
/// or refuse.
///
/// Where this differs from vercel's spreadsheet example:
///
/// - Vercel copies, writes and clears every cell of the rectangle, and has no read-only cells.
/// - After a paste the active cell is the block's top left one, where a range here starts, and the
///   grid says the size. Vercel leaves the active cell where it was and says nothing.
/// - A paste the app refuses selects nothing. Vercel selects the block all the same.
/// - The texts arrive as the clipboard has them. Vercel's example trims each.
/// - Alt+Delete passes, and a held Delete clears once. Vercel clears at Alt+Delete, and again at
///   each repeat.
/// - Ctrl+Insert and Shift+Insert copy and paste nothing. Vercel takes the browser's copy, cut and
///   paste events, whatever key or menu they come from.
/// - One empty cell copies as a line break, as in a spreadsheet, so that pasting it clears a cell.
///   Vercel copies no text. See [`tsv`].
///
/// # Editing
///
/// [`Grid::editing`] edits a cell's text in place with an [`InlineEdit`] the app builds over its
/// own [`InlineEditState`](crate::InlineEditState). The grid keeps focus while no cell is being
/// edited, so it asks the editor about the active cell's keys, and draws the editor's text field
/// in the cell being edited, in place of the kit's look.
///
/// | Key | Does |
/// |---|---|
/// | Enter, F2, a double click | Edits the active cell, its text selected. |
/// | A printable character | Edits the active cell, starting over with that character. |
/// | Enter, Shift+Enter in the field | Saves, and makes the cell below or above active. |
/// | Tab, Shift+Tab in the field | Saves, and makes the next or previous column's cell active. |
/// | Escape in the field | Puts the text back. The active cell and the range stay. |
///
/// Enter and Tab move from the cell that was edited as an arrow does: past disabled cells, and
/// nowhere at the grid's edge. They drop the range, and focus comes back to the grid. Leaving the
/// field another way, such as by a press on another cell, saves too and moves nothing, and the
/// press then makes its cell active. Space and keys with ⌘, Control or Alt stay the grid's or the
/// app's, and Delete and the clipboard keys act on the cells as they do without editing.
///
/// A cell can be edited where [`Grid::editable`] and the editor's own
/// [`editable`](InlineEdit::editable) both keep it. On any other, Enter, F2 and characters reach
/// the app, and a double click starts nothing. Those cells read as read-only, except that with
/// [`Grid::on_write`] only [`Grid::editable`] counts, since a paste can still change a cell the
/// editor refuses.
///
/// The app's commit may refuse the text. The field then stays open, with focus after Enter or Tab
/// and without it after a press elsewhere, and the grid passes every key on until editing ends.
/// Tab goes back to the field then, as a press on it does. Say why in the commit, with
/// `tx.announce`.
///
/// The grid holds an edit to its rules for as long as it lasts. A cell the app removes, disables
/// or makes read-only while it is edited loses its field, and the grid refuses its save without
/// asking the app's commit: nothing is written. An edit the app starts on such a cell from its
/// own code shows no field either. Such an edit ends at the grid's next key, with
/// [`EndReason::Cancelled`]: its text is dropped, and the key then does what it does on the grid.
///
/// The cell being edited keeps its role, key, name and indexes, and takes no press, drag or
/// double click. The field reads as a node of its own inside the cell, named by the editor's
/// [`label`](InlineEdit::label), such as the cell's column. A press on the cell beside the field
/// leaves the field, as a press anywhere else does, so the kit makes the field fill the cell with
/// the editor's [`field`](InlineEdit::field).
///
/// The grid sets the editor's [`focus_return`](InlineEdit::focus_return) to itself, and adds an
/// [`on_end`](InlineEdit::on_end) listener, after the app's own, that moves on. An edit the app
/// starts from its own code, with an editor built without them, still moves on at Enter and Tab,
/// and focus goes back to where it started unless that editor's `focus_return` names the grid's
/// key, its `scope`.
///
/// A paste reads the clipboard after its key press, a frame later at the soonest. A paste whose
/// text arrives after an edit started or saved is dropped, so it never writes over that edit.
///
/// The first character typed on a cell arrives as a plain key, since no field has focus yet, so
/// an input method composes only once the field is open: press Enter or F2 first.
///
/// Where this differs from vercel's spreadsheet example:
///
/// - Enter and Tab pass over disabled cells. Vercel's stay put when the next cell is disabled.
/// - Enter and Tab move from the cell that was edited. Vercel's move from the active cell, which a
///   press on another cell changes while the app refuses the text.
/// - Read-only cells. Vercel's example has none.
pub struct Grid<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: CellRender<S, C::Key>,
    texts: Texts<S, C::Key>,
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

type CopyText<S, K> = Rc<dyn Fn(&S, &K) -> String>;
type Write<S, K> = Rc<dyn Fn(&mut S, &CellWrite<'_, K>, &mut Tx) -> bool>;
type Editable<S, K> = Rc<dyn Fn(&S, &K) -> bool>;

/// How the app reads and writes its cells' texts. A key works once the app gave what it needs.
struct Texts<S, K> {
    copy: Option<CopyText<S, K>>,
    write: Option<Write<S, K>>,
    editable: Editable<S, K>,
    edit: Option<InlineEdit<S, K>>,
}

impl<S, K> Clone for Texts<S, K> {
    fn clone(&self) -> Self {
        Texts {
            copy: self.copy.clone(),
            write: self.write.clone(),
            editable: self.editable.clone(),
            edit: self.edit.clone(),
        }
    }
}

/// The cells a [`TextKey`] acts on.
struct Target<K> {
    /// The top left one, which can be disabled.
    first: K,
    /// Row by row, `None` for one that takes no part.
    rows: Vec<Vec<Option<K>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextKey {
    Copy,
    Cut,
    Paste,
    Clear,
}

impl TextKey {
    /// Reads `press` from [`keys::press`], which leaves macOS's Control to the app.
    fn of(press: &KeyPress<'_>) -> Option<Self> {
        let mods = press.mods;
        let primary_alone = mods
            == Mods {
                primary: true,
                ..Mods::NONE
            };
        match press.key {
            KeyName::Shortcut('c') if primary_alone => Some(TextKey::Copy),
            KeyName::Shortcut('x') if primary_alone => Some(TextKey::Cut),
            KeyName::Shortcut('v') if primary_alone => Some(TextKey::Paste),
            KeyName::Delete | KeyName::Backspace
                if !(mods.primary || mods.secondary || mods.alt) =>
            {
                Some(TextKey::Clear)
            }
            _ => None,
        }
    }
}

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
            texts: Texts {
                copy: None,
                write: None,
                editable: Rc::new(|_, _| true),
                edit: None,
            },
        }
    }

    /// The kit's visuals for one cell. Default: the label as text. They are inert, as HTML's
    /// `inert` is: nothing in them takes focus, so the grid stays one Tab stop, and a press on
    /// them is a press on the cell.
    pub fn cell(mut self, render: impl Fn(&S, &CellView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Turns on copy. `text` is what an enabled cell copies, usually the value it shows. It can
    /// hold tabs and line breaks, which [`tsv`] quotes.
    pub fn copy_text(mut self, text: impl Fn(&S, &C::Key) -> String + 'static) -> Self {
        self.texts.copy = Some(Rc::new(text));
        self
    }

    /// Turns on paste, Delete and Backspace, and cut when [`Grid::copy_text`] is there too.
    /// `write` applies every cell of the [`CellWrite`] in one change, one step for an app's undo,
    /// and returns `true`. Or it changes none and returns `false`, when a text doesn't fit its
    /// cell, and says why in its own words. It isn't called when there is no cell to change.
    ///
    /// A paste and a cut write once the clipboard answers, a frame or more after their key,
    /// through the `write` of the view the key was pressed in. They do so even when the app has
    /// dropped `on_write` since, which the answer can't see. So `write` checks the app's own
    /// rules, such as whether the sheet is locked now, and returns `false` to refuse.
    pub fn on_write(
        mut self,
        write: impl Fn(&mut S, &CellWrite<'_, C::Key>, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.texts.write = Some(Rc::new(write));
        self
    }

    /// Which enabled cells an edit, a paste, a cut and Delete can change. Default: all. With
    /// [`Grid::on_write`] or [`Grid::editing`], the others read as read-only. They take focus, and
    /// copy, as any cell does.
    pub fn editable(mut self, editable: impl Fn(&S, &C::Key) -> bool + 'static) -> Self {
        self.texts.editable = Rc::new(editable);
        self
    }

    /// Turns on editing a cell's text in place with `editor`, which keeps its own state, look,
    /// name and commit. See [Editing](#editing).
    pub fn editing(mut self, editor: InlineEdit<S, C::Key>) -> Self {
        let wiring = self.wiring;
        let owner = wiring.keys.owner();
        let editor = editor.focus_return(move |_| owner.to_owned()).on_end(
            move |s: &mut S, edited: &C::Key, reason, tx: &mut Tx| {
                wiring.edited(s, edited, reason, tx);
            },
        );
        self.texts.edit = Some(editor);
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
    pub fn view(&self, s: &S, cx: &Cx<S>, host: El, name: &str, dir: LayoutDirection) -> El {
        let wiring = self.wiring;
        // The grid as it draws this frame, with an editor held to the grid's rules.
        let this = Grid {
            wiring,
            render: self.render.clone(),
            texts: self.texts.hosted(wiring),
        };
        let on_key = this.texts.clone();
        let (cells, state) = (wiring.lens.read)(s);
        let host = host
            .key(wiring.keys.owner())
            .role("grid")
            .label(name)
            .multiselectable(state.selects())
            .dir(rune_dir(dir))
            .focusable(true)
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.drop_lost_edit(wiring, s, tx);
                    // A focused field's keys never reach here. A field left open without focus keeps
                    // every key from the grid until editing ends.
                    !on_key.editing(s)
                        && (on_key.key(wiring, s, ev, tx)
                            || on_key.start(wiring, s, ev, tx)
                            || wiring.key(s, ev, tx, dir))
                },
            ));
        let Some(grid) = wiring.shape(cells) else {
            return host;
        };
        let columns = grid.columns().get();
        let active = state.active(&grid);
        let selection = state.selection(&grid);
        let rows = (0..grid.rows()).map(|r| {
            let first = r * columns;
            let members = (first..cells.len().min(first + columns))
                .map(|i| this.cell_element(s, cx, &grid, &selection, i, active));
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
        cx: &Cx<S>,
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
        let texts = &self.texts;
        let edits = texts.edits(self.wiring, s, &key);
        let field = (texts.edit.as_ref())
            .filter(|_| edits)
            .and_then(|edit| edit.input(s, cx, &key));
        let edited = field.is_some();
        let look = field.unwrap_or_else(|| (self.render)(s, &view).a11y_hidden().inert());
        let element = self.wiring.cell(&key);
        let mut cell = row()
            .key(element.clone())
            .role("gridcell")
            .label(view.label.to_string())
            .row_index(view.row + 1)
            .column_index(view.column + 1)
            .child(look);
        if selection.selects() {
            cell = cell.focus_selected(view.selected).data(CellAt {
                index,
                key: element,
            });
        }
        if view.disabled {
            return cell.disabled(true);
        }
        let read_only = texts.read_only(s, &key);
        if read_only {
            cell = cell.read_only(true);
        }
        if edited {
            return cell;
        }
        let wiring = self.wiring;
        let pressed = key.clone();
        let mut cell = cell.on_press(move |s: &mut S, tx: &mut Tx| wiring.press(s, &pressed, tx));
        if let Some(edit) = texts.edit.clone().filter(|_| edits) {
            let pressed = key.clone();
            cell = cell.on_double_press(move |s: &mut S, tx: &mut Tx| {
                edit.start(s, &pressed, Start::new(StartReason::DoubleClick), tx);
            });
        }
        if !selection.selects() {
            return cell;
        }
        cell.click_slop(CLICK_SLOP)
            .touch_drag_axis(true)
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| wiring.drag(s, &key, d, tx))
    }
}

impl<S: 'static, K> Texts<S, K>
where
    K: Clone + Eq + Hash + Debug + Display + 'static,
{
    /// A cell no write can change. With [`Grid::on_write`], a paste can change any cell
    /// [`Grid::editable`] keeps, whatever the editor's own rule says.
    fn read_only(&self, s: &S, key: &K) -> bool {
        let kept = (self.editable)(s, key);
        match (&self.write, &self.edit) {
            (Some(_), _) => !kept,
            (None, Some(edit)) => !kept || !edit.can_edit(s, key),
            (None, None) => false,
        }
    }

    /// The same, with an editor that saves only into a cell [`Texts::edits`] keeps.
    fn hosted<C>(&self, wiring: Wiring<S, C>) -> Self
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let rules = self.clone();
        let mut texts = self.clone();
        texts.edit = (self.edit.clone())
            .map(|edit| edit.refusing_unless(move |s, key| rules.edits(wiring, s, key)));
        texts
    }

    /// Whether an edit may change the cell holding `key`: there is an editor, and the cell takes
    /// part, [`Grid::editable`] keeps it and so does the editor's own rule.
    fn edits<C>(&self, wiring: Wiring<S, C>, s: &S, key: &K) -> bool
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let Some(edit) = &self.edit else {
            return false;
        };
        wiring.takes_part(s, key) && (self.editable)(s, key) && edit.can_edit(s, key)
    }

    /// Cancels an edit of a cell [`Texts::edits`] no longer keeps, removed, disabled or made
    /// read-only since, or one the app started there. It shows no field, and it would keep every
    /// key from the grid.
    fn drop_lost_edit<C>(&self, wiring: Wiring<S, C>, s: &mut S, tx: &mut Tx)
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let Some(edit) = &self.edit else {
            return;
        };
        let lost = (edit.editing(s)).is_some_and(|key| !self.edits(wiring, s, key));
        if lost {
            edit.end(s, EndReason::Cancelled, tx);
        }
    }

    /// A count that grows whenever an edit starts or saves.
    fn edit_changes(&self, s: &S) -> u64 {
        (self.edit.as_ref()).map_or(0, |edit| edit.changes(s))
    }

    /// Whether a cell is being edited.
    fn editing(&self, s: &S) -> bool {
        (self.edit.as_ref()).is_some_and(|edit| edit.editing(s).is_some())
    }

    /// Whether `ev` started editing the active cell, which takes the key.
    fn start<C>(&self, wiring: Wiring<S, C>, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let Some(edit) = &self.edit else {
            return false;
        };
        let active = wiring.active(s);
        active.is_some_and(|key| self.edits(wiring, s, &key) && edit.on_shown_key(s, &key, ev, tx))
    }

    fn key<C>(&self, wiring: Wiring<S, C>, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let Some(key) = TextKey::of(&press) else {
            return false;
        };
        let turned_on = match key {
            TextKey::Copy => self.copy.is_some(),
            TextKey::Cut => self.copy.is_some() && self.write.is_some(),
            TextKey::Paste | TextKey::Clear => self.write.is_some(),
        };
        let Some(target) = turned_on.then(|| wiring.target(s)).flatten() else {
            return false;
        };
        if press.repeat {
            return true;
        }
        let copied = (self.copy.as_ref()).map(|text| {
            let of = |cell: &Option<K>| cell.as_ref().map_or_else(String::new, |key| text(s, key));
            let rows: Vec<Vec<String>> = (target.rows.iter())
                .map(|row| row.iter().map(of).collect())
                .collect();
            tsv::to_text(&rows)
        });
        let taking_part = target.rows.iter().flatten().flatten();
        let cleared: Vec<(K, String)> = taking_part
            .map(|key| (key.clone(), String::new()))
            .collect();
        match (key, copied) {
            (TextKey::Copy, Some(copied)) => tx.copy(copied),
            (TextKey::Paste, _) => self.paste(wiring, s, target.first, tx),
            (TextKey::Clear, _) => {
                self.write(wiring, s, WriteReason::Clear, cleared, tx);
            }
            (TextKey::Cut, Some(copied)) => {
                // The cells clear only once the clipboard holds their text, and not over an edit
                // that started or saved meanwhile.
                let texts = self.clone();
                let edits = self.edit_changes(s);
                tx.copy_then(copied, move |s: &mut S, result, tx| {
                    if result.is_ok() && texts.edit_changes(s) == edits {
                        texts.write(wiring, s, WriteReason::Cut, cleared, tx);
                    }
                });
            }
            (TextKey::Copy | TextKey::Cut, None) => {}
        }
        true
    }

    fn paste<C>(&self, wiring: Wiring<S, C>, s: &S, first: K, tx: &mut Tx)
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        let texts = self.clone();
        let edits = self.edit_changes(s);
        tx.read_clipboard(move |s: &mut S, content, tx| {
            // The clipboard answers a frame later at the soonest. An edit that started or saved
            // meanwhile came after the paste, and the paste would write over it.
            if texts.edit_changes(s) != edits {
                return;
            }
            let rows = tsv::from_text(content.text());
            let (cells, _) = (wiring.lens.read)(s);
            let landing = (wiring.shape(cells)).and_then(|grid| Landing::at(&grid, &first, rows));
            let Some(Landing { cells, from, to }) = landing else {
                return;
            };
            let keys: Vec<K> = (cells.iter().map(|(key, _)| key.clone()))
                .chain([from.clone(), to.clone()])
                .collect();
            let places = wiring.places(s, &keys);
            if !texts.write(wiring, s, WriteReason::Paste, cells, tx) {
                return;
            }
            match wiring.places(s, &keys) == places {
                true => wiring.select_pasted(s, &from, &to, tx),
                false => wiring.select_pasted_and_moved(s, &from, tx),
            }
        });
    }

    /// Whether the app took the new texts of the cells it lets change. A cell the app removed, or
    /// that stopped taking part, since the key press, is left out.
    fn write<C>(
        &self,
        wiring: Wiring<S, C>,
        s: &mut S,
        reason: WriteReason,
        mut cells: Vec<(K, String)>,
        tx: &mut Tx,
    ) -> bool
    where
        C: Collection<Key = K> + ?Sized + 'static,
    {
        cells.retain(|(key, _)| wiring.takes_part(s, key) && (self.editable)(s, key));
        let cells = cells.as_slice();
        (self.write.as_ref())
            .is_some_and(|write| !cells.is_empty() && write(s, &CellWrite { reason, cells }, tx))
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

    fn active(&self, s: &S) -> Option<C::Key> {
        let (cells, state) = (self.lens.read)(s);
        let grid = self.shape(cells)?;
        state.active(&grid).map(|i| grid.key(i))
    }

    /// An edit of the cell holding `edited` ended. Enter and Tab move on from it.
    fn edited(&self, s: &mut S, edited: &C::Key, reason: EndReason, tx: &mut Tx) {
        let way = match reason {
            EndReason::Enter(Direction::Forward) => Way::Down,
            EndReason::Enter(Direction::Backward) => Way::Up,
            EndReason::Tab(Direction::Forward) => Way::NextColumn,
            EndReason::Tab(Direction::Backward) => Way::PreviousColumn,
            _ => return,
        };
        let (cells, state) = (self.lens.split)(s);
        if let Some(grid) = self.shape(cells) {
            let out = state.step(&grid, edited, way);
            self.carry_out(tx, out);
        }
    }

    /// Whether the cell holding `key` is still there, and [`takes_part`].
    fn takes_part(&self, s: &S, key: &C::Key) -> bool {
        let (cells, _) = (self.lens.read)(s);
        let grid = self.shape(cells);
        grid.is_some_and(|grid| grid.index_of(key).is_some_and(|i| takes_part(&grid, i)))
    }

    fn target(&self, s: &S) -> Option<Target<C::Key>> {
        let (cells, state) = (self.lens.read)(s);
        let grid = self.shape(cells)?;
        let bounds = state.target(&grid)?;
        let at = |row: usize, column: usize| row * grid.columns().get() + column;
        let taking_part = |i: usize| takes_part(&grid, i).then(|| grid.key(i));
        let row = |row: usize| {
            (bounds.left..=bounds.right)
                .map(|column| taking_part(at(row, column)))
                .collect()
        };
        Some(Target {
            first: grid.key(at(bounds.top, bounds.left)),
            rows: (bounds.top..=bounds.bottom).map(row).collect(),
        })
    }

    /// Where each of `keys` is in the cells, `None` for one no cell holds.
    fn places(&self, s: &S, keys: &[C::Key]) -> Vec<Option<usize>> {
        let (cells, _) = (self.lens.read)(s);
        keys.iter().map(|key| cells.index_of(key)).collect()
    }

    /// After a write that moved the pasted cells, which cover no rectangle then: selects nothing,
    /// makes `from` active, and says nothing.
    fn select_pasted_and_moved(&self, s: &mut S, from: &C::Key, tx: &mut Tx) {
        let (cells, state) = (self.lens.split)(s);
        let Some(grid) = self.shape(cells) else {
            return;
        };
        let out = state.select(&grid, from, from);
        self.carry_out(
            tx,
            Outcome {
                announce: None,
                ..out
            },
        );
    }

    /// Says the size even when those cells were selected already.
    fn select_pasted(&self, s: &mut S, from: &C::Key, to: &C::Key, tx: &mut Tx) {
        let (cells, state) = (self.lens.split)(s);
        let Some(grid) = self.shape(cells) else {
            return;
        };
        let out = state.select(&grid, from, to);
        let says = out.handled && state.selects();
        let announce = says.then(|| state.target(&grid)).flatten();
        self.carry_out(tx, Outcome { announce, ..out });
    }

    fn press(&self, s: &mut S, key: &C::Key, tx: &mut Tx) {
        let mods = keys::mods(tx.mods(), tx);
        let (cells, state) = (self.lens.split)(s);
        if let Some(grid) = self.shape(cells) {
            let out = state.press(&grid, key, mods);
            self.carry_out(tx, out);
        }
    }

    fn drag(&self, s: &mut S, pressed: &C::Key, d: &Drag, tx: &mut Tx) {
        let (cells, state) = (self.lens.split)(s);
        match d.phase {
            // At a press, the app put back a state it saved during an earlier drag.
            Phase::Down | Phase::Up if state.dragging() => return state.end_drag(),
            Phase::Move if state.dragging() => tx.live_only(),
            Phase::Move if d.dx.abs().max(d.dy.abs()) > CLICK_SLOP => {
                let Some(grid) = self.shape(cells) else {
                    return;
                };
                let out = state.start_drag(&grid, pressed, keys::mods(d.press_mods(), tx));
                self.carry_out(tx, out);
            }
            _ => tx.live_only(),
        }
        if state.dragging() {
            let wiring = *self;
            let pressed = pressed.clone();
            let [x, y] = d.window_point();
            tx.element_at_in(self.keys.owner(), x, y, move |s: &mut S, under, tx| {
                let under = under.and_then(|under| under.data::<CellAt>().cloned());
                wiring.drag_reaches(s, &pressed, under, tx);
            });
        }
    }

    fn drag_reaches(&self, s: &mut S, pressed: &C::Key, under: Option<CellAt>, tx: &mut Tx) {
        let (cells, state) = (self.lens.split)(s);
        let reached = under.and_then(|at| {
            let holds = |&i: &usize| i < cells.len() && self.cell(&cells.key(i)) == at.key;
            iter::once(at.index).chain(0..cells.len()).find(holds)
        });
        let selected = (reached.zip(self.shape(cells)))
            .map(|(to, grid)| state.select(&grid, pressed, &grid.key(to)).changes);
        if selected.unwrap_or_default() == Changes::default() {
            tx.live_only();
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
