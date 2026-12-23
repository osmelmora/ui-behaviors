//! `check_pattern`: checks a rendered widget against its WAI-ARIA pattern through what
//! assistive technology and the keyboard see. It drives keys and reads `accessibility_json()`
//! and `elements()`; it never reads the app's state. Expected values come from the fixture
//! and the pattern's rules, never from `ui-behaviors`.
//!
//! A pattern can need semantics the adapters don't expose. The checker still runs every
//! behavioral check first, then fails with [`PatternError::UnsupportedSemantics`] carrying the
//! report: how many assertions passed, and each missing property. A caller pins that list, so
//! an adapter that gains one shows up as a test diff.

mod accordion;
mod area;
mod calendar;
mod carousel;
mod combobox;
mod command;
mod connect;
mod date_picker;
mod drawer;
mod edge_scroll;
mod field;
mod grid;
mod hover_card;
mod inline_edit;
mod lasso;
mod listbox;
mod menubar;
mod menus;
mod moving;
mod navigation_menu;
mod number_input;
mod otp_input;
mod overlay;
mod pagination;
mod password_input;
mod popup;
mod radio;
mod reorder;
mod resize;
mod segments_input;
mod slider;
mod spans;
mod spatial_focus;
mod splitter;
mod stick_to_bottom;
mod tabs;
mod toaster;
mod toolbar;
mod transfer;
mod tree;
mod tree_reorder;
mod trigger_menu;
mod viewport;

pub use accordion::{AccordionPattern, ExpectedExpansion, ExpectedSection};
pub use area::{AreaPattern, ExpectedAreaAxis};
pub use calendar::{CalendarDate, CalendarPattern, ExpectedCalendarMode};
pub use carousel::{CarouselPattern, RotatingCarouselPattern};
pub use combobox::{
    AsyncComboboxPattern, ComboboxDialog, ComboboxFixture, ComboboxPattern, FilterCase,
    FreeTextCase, InlineCase, MultipleCombobox,
};
pub use command::{CommandPattern, ExpectedCommand, ExpectedPage, ExpectedPalette};
pub use connect::{ConnectPattern, ExpectedConnectWords, ExpectedConnection};
pub use date_picker::DatePickerPattern;
pub use drawer::{DrawerEdge, DrawerPattern};
pub use edge_scroll::EdgeScrollPattern;
pub use field::{ExpectedField, ExpectedLaterMistake, ExpectedMistake, FieldPattern};
pub use grid::{
    ExpectedCell, ExpectedCellEditing, ExpectedGridSelection, ExpectedRefusal, ExpectedWrites,
    GridPattern,
};
pub use hover_card::HoverCardPattern;
pub use inline_edit::{ExpectedInlineValue, InlineEditPattern};
pub use lasso::{ExpectedLassoItem, LassoPattern};
pub use listbox::{FocusModel, ListboxPattern, TypeaheadStep};
pub use menubar::{ExpectedBarItem, MenubarPattern};
pub use menus::{ContextMenuPattern, SubmenuPattern};
pub use moving::{ExpectedMoveItem, MovePattern};
pub use navigation_menu::{
    ExpectedNavItem, ExpectedNavLink, ExpectedNavTrigger, NavigationMenuPattern,
};
pub use number_input::NumberInputPattern;
pub use otp_input::OtpInputPattern;
pub use overlay::{
    DialogPattern, OverlayFixture, PopoverPattern, SelectInDialogPattern, TooltipPattern,
};
pub use pagination::{ExpectedPageList, PaginationPattern};
pub use password_input::PasswordInputPattern;
pub use popup::{
    ExpectedMenuItem, ExpectedMenuKind, MenuButtonPattern, PopupFixture, SelectPattern,
};
pub use radio::{AppCheck, RadioGroupPattern};
pub use reorder::{ExpectedReorderItem, ReorderPattern};
pub use resize::{ExpectedResizeBox, ExpectedResizeHandle, ResizePattern};
pub use segments_input::{ExpectedSegment, ExpectedSegmentKind, SegmentsInputPattern};
pub use slider::{ExpectedThumb, SliderPattern};
pub use spans::{ExpectedSpan, ExpectedSpanTrack, SpansPattern};
pub use spatial_focus::{ExpectedNeighbors, ExpectedSpatialItem, SpatialFocusPattern};
pub use splitter::{ExpectedHandle, ExpectedPane, SplitterPattern};
pub use stick_to_bottom::StickToBottomPattern;
pub use tabs::{
    AppSelect, ExpectedActivation, ExpectedOrientation, ExpectedPanel, ExpectedTab, TabsPattern,
};
pub use toaster::{ExpectedToast, ExpectedToastButton, ToasterPattern};
pub use toolbar::{ExpectedDisabledItems, ExpectedToolbarItem, ToolbarPattern};
pub use transfer::{ExpectedList, ExpectedTransferItem, TransferPattern};
pub use tree::{
    AppCollapse, CheckboxMarks, CheckboxTreePattern, ExpectedTreeItem, ExpectedTreeSelection,
    LazyBranch, TreePattern,
};
pub use tree_reorder::{ExpectedTreeReorderRow, TreeReorderPattern};
pub use trigger_menu::{
    AppEdit, Composition, ExpectedAfter, ExpectedArgument, ExpectedArguments, ExpectedLoader,
    ExpectedSubmit, ExpectedSuggestion, ExpectedTokens, ExpectedTrigger, LateLoads,
    TriggerMenuPattern, TypedCase,
};
pub use viewport::ViewportPattern;

use rune::Runtime;
use rune::rune_json::Value;

/// What the arrows do at the first and last item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedEdge {
    /// Past either end they go on from the other end.
    Wrap,
    /// At either end they stay put.
    Clamp,
}

/// One option as the user should meet it. Names must be unique in a fixture.
#[derive(Clone, Debug)]
pub struct ExpectedOption {
    /// The option's accessible name.
    pub name: String,
    /// `false` for an option that reads as disabled and can't be chosen.
    pub enabled: bool,
    /// The label of the group header the option sits under, `None` for an option in no group.
    /// The check holds an option to its group's label, so two groups may share a label. A
    /// separator is never read, so the fixture doesn't state one, and its absence from what
    /// assistive technology reads is checked by what may read under the list: only options,
    /// and the groups or headings of their headers.
    pub group: Option<String>,
}

/// A widget's WAI-ARIA pattern, with the fixture that describes it, for [`check_pattern`]. Each
/// variant says what it checks.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Pattern {
    /// A listbox of one selected option at most: roles and names, option positions, set size,
    /// disabled and explicit selected states, not `multiselectable`, one Tab stop in both
    /// directions, entered on the selected option, else the first enabled one, from either side
    /// and after focus moved off it, arrows at both edges, Home/End, PageDown, the fixture's
    /// typeahead script, Space and Enter, and after every step the active option exactly once
    /// under the listbox and showing in its view.
    SingleListbox(ListboxPattern),
    /// A listbox of any number of selected options, by the tree's rules. It is
    /// `multiselectable`, every single-selection check above but Space and Enter runs, and
    /// then: Space, Enter and a press toggle an option, Shift with a move, Space, Enter or a
    /// press adds the range from the anchor to what was selected when the range began, ⌘ with a
    /// move moves without selecting, ⌘A (and Control+A on macOS) selects every enabled option and
    /// again none, a held key acts once, each change says the new count, and focus comes back on
    /// the first selected option, else the first enabled one, and stays there through a ⌘A.
    MultiListbox(ListboxPattern),
    /// A select-only combobox, with vercel's (native) choices where they differ from the APG:
    /// typing on the closed trigger selects without opening, Up opens on the value, Tab closes
    /// and moves on, and the trigger's `hasPopup` and, while open, its `expanded` and
    /// `controls`, inert under the list's modal. While open the trigger keeps its role and its
    /// value, no option reads a checked state, and PageDown and PageUp move as
    /// [`SelectPattern::page_down_from_first`] says. A multiple select's list is
    /// `multiselectable`, and Enter, Space and a press toggle an option while the list stays
    /// open, as [`SelectPattern::multiple`] says.
    Select(SelectPattern),
    /// A menu button with action, checkbox and radio items, and the trigger's `hasPopup` and,
    /// while open, its `expanded` and `controls`, inert under the menu's modal.
    MenuButton(MenuButtonPattern),
    /// A non-modal popover: toggle, flow Tab order, Escape, focus-out with the press going
    /// through, a press that moves no focus closing it too, what counts as inside, and the
    /// trigger's `hasPopup` and, while open, its `controls`.
    Popover(PopoverPattern),
    /// A modal dialog hiding the page, its trigger included, while open, and its trigger's
    /// `hasPopup` and collapsed state once closed.
    Dialog(DialogPattern),
    /// An alert dialog: a dialog that no outside press closes and that opens on its cancel
    /// action. It ends as `Dialog` does.
    AlertDialog(DialogPattern),
    /// A modal drawer, by vercel's drawer specs: every `Dialog` check, then its own steps.
    /// Enter opens it at its first snap point. The handle's arrows along the axis step out and
    /// back without wrapping, Home and End go to the ends, and Space and Enter go to the next
    /// larger snap point and wrap. A short drag snaps back, a slow drag settles on the nearest
    /// snap point, a drag across the axis moves nothing even while the pointer is down, and a
    /// swipe the app refuses comes back. Closed at its largest snap point, it opens again at
    /// its first. A short fast flick, a flick whose projection falls short of the edge, and a
    /// slow drag past half its smallest snap point dismiss it. It runs the `Dialog` checks
    /// waiting for the drawer's spring, so a fixture whose Tab stops its first snap point
    /// leaves unshown passes too. After every step: one modal `dialog` named by its title and
    /// described by its description, how much of it shows from its edge, the handle a `button`
    /// with its name controlling the drawer, the snap point changes and refused dismissals the
    /// app heard, and focus with its ring, or once closed the trigger and focus on it.
    Drawer(Box<DrawerPattern>),
    /// A tooltip on hover and keyboard focus, with the warm group and a second trigger. It
    /// ends in `UnsupportedSemantics` listing `TooltipReadOnce`, which no headless run can
    /// verify.
    Tooltip(TooltipPattern),
    /// A hover card shared by two links, by vercel's hover card specs: the pointer and keyboard
    /// focus opening it after its delay and a press not, the pointer crossing the gap to it,
    /// its close delay, the open card moving to the other link at once for the pointer and for
    /// keyboard focus, Tab into it, through it and on past its link, Shift-Tab back, Escape on
    /// the link and inside it, keyboard focus keeping a card the pointer opened and focus in it
    /// keeping it, a press outside going through and closing it, and the window losing focus.
    /// After every step, key release and pointer release: each link's role and name and no
    /// `hasPopup`, `controls`, description or expanded state, which card content is in the tree
    /// and that it sits below the link it shows from, and focus with its ring.
    HoverCard(HoverCardPattern),
    /// A navigation menu's bar of triggers and links, by vercel's navigation menu specs and the
    /// WAI-ARIA disclosure navigation menu: the pointer opening a panel after its delay, the
    /// pointer moving to another trigger switching at once, along the bar too, a crossing on
    /// the way to the open panel switching only once the pointer rests, the close delay, the
    /// pointer in the panel and focus in it keeping it, focus moving to another control outside
    /// closing a panel it was never in, a press toggling and keeping a panel the pointer opened,
    /// a press outside going through and closing it, Escape, and the window losing focus leaving
    /// it. Tab through the bar, into an open panel, past it to the next item and back in with
    /// Shift-Tab, out of the bar closing it, Enter and Space, Escape on another item giving focus
    /// back to the open trigger, the arrows along the bar and in a panel, and following a link.
    /// After every step, key release and pointer release: the landmark and its list of items,
    /// each trigger's role, name, expanded state, Tab stop and what it controls, each link's
    /// role, name and Tab stop, the open panel's links, that it sits in its trigger's list item
    /// after the trigger, and where it is laid out, that only the current page's link reads as
    /// the current page, no menu roles, and focus with its ring. The current page stays the one
    /// the fixture starts on when a link is followed.
    NavigationMenu(Box<NavigationMenuPattern>),
    /// A navigation menu, checked as [`Pattern::NavigationMenu`] checks one, whose app shows the
    /// page of each link it follows, as a router does, so that link is the current page from
    /// then on.
    RoutedNavigationMenu(Box<NavigationMenuPattern>),
    /// A select inside a dialog: two modals, one level of Escape each, Tab moving on inside
    /// the dialog, both closing in one commit, the dialog staying in the tree under the open
    /// list, and the select's `hasPopup` and, while open, its `expanded` and `controls`.
    SelectInDialog(SelectInDialogPattern),
    /// A menu button whose menu has submenus: the keys of each level, hover with its delay,
    /// a pointer crossing a sibling on its way to the open submenu, the sibling switch, and
    /// every way the whole menu closes, with the trigger's and the submenu item's `hasPopup`,
    /// the trigger's `expanded` and `controls` while open, and the item owning its open
    /// submenu. Left to right or right to left.
    Submenu(SubmenuPattern),
    /// A menubar of items that open menus, by the APG menubar pattern and vercel's menubar
    /// specs, horizontal or vertical, left to right or right to left, wrapping or not: one Tab
    /// stop on the item used last, the arrows along the bar, Home, End and typed text, disabled
    /// items focused and opening nothing, each item's menu checked as `MenuButton` checks one,
    /// the arrows in an open menu moving to the next or previous item's menu, a submenu inside
    /// one, the pointer switching menus and a crossing toward the open menu. Every item's role,
    /// name, place, disabled and expanded state, the open menus, and focus with its ring are read
    /// after every step, and the Tab stop after every step that leaves the bar closed.
    Menubar(Box<MenubarPattern>),
    /// A context menu over an area: a right-click and the keyboard open it, hiding what's
    /// outside it, Escape gives focus back, a right-click over it does nothing, and one
    /// elsewhere follows Rune's rule for the platform: it closes the menu, and on Windows
    /// reopens it at the new point.
    ContextMenu(ContextMenuPattern),
    /// An editable combobox: what opens it, filtering and its announcements, the highlight,
    /// commits by Enter, by a press and by label, every close settling the text, a press that
    /// moves no focus closing the list, a press on the text opening it, composition, and,
    /// where the fixture has them, inline completion, a virtual list and a dialog around it,
    /// and the field as the combobox, with its `hasPopup`, its `autoComplete` (`list`, or
    /// `both` with inline completion) and, while open, its `controls`. A multiple combobox
    /// toggles instead of committing, and its chips are checked as [`MultipleCombobox`] says.
    /// A free-text combobox keeps every text it is left with, and its submits are checked as
    /// [`ComboboxPattern::free_text`] says.
    Combobox(Box<ComboboxPattern>),
    /// An editable combobox whose options the app loads for the typed text: every check of
    /// `Combobox`, each read waiting for the loads to land, with the list's status and empty
    /// messages read as polite `status` regions in it.
    AsyncCombobox(Box<AsyncComboboxPattern>),
    /// A command list, by vercel's command specs and the APG's combobox whose list stays open,
    /// and the palette that holds it. After every step: the field an expanded editable
    /// `combobox` with its name, `autoComplete` `list`, controlling the list, and the highlighted
    /// command as its active descendant; the list a `listbox` named as the field; the commands
    /// listed in order, each in its group, reading disabled and reading selected exactly while
    /// highlighted; the groups shown, and no heading drawn for a group whose commands are all
    /// hidden; the empty message while nothing is listed; and focus in the field with its ring.
    /// The steps: the first command highlighted from the start, the arrows skipping disabled
    /// commands and wrapping, Home, End, Left and Right leaving the highlight, Enter running the
    /// highlighted command, each search listing and ranking its commands with the first match
    /// highlighted and its count said once typing pauses, Enter running nothing when nothing is
    /// highlighted, Escape clearing the text, each shortcut read and run while the text hides
    /// its command and a disabled command's running nothing, the pointer highlighting and
    /// running a command and a disabled one running nothing, a page opened by Enter and left by
    /// Backspace and by Escape with the text typed below put back, and the palette opening with
    /// focus in its field, closing with focus back where it was, leaving a page before it
    /// closes, and closing once a command runs.
    Command(Box<CommandPattern>),
    /// A tab strip and its panel, automatic or manual, horizontal or vertical, left to right
    /// or right to left, wrapping or not: the arrows along the axis only, disabled tabs
    /// focused and never selected, no typeahead, keys with a modifier left to the app, Enter
    /// and Space selecting once and never pressing the default button, the selected tab as the
    /// one Tab stop, Tab into and out of the panel, the panel's name, the pointer, an app-made
    /// selection, the selected tab controlling its panel, and the list's orientation.
    Tabs(Box<TabsPattern>),
    /// A toolbar of buttons: one Tab stop, the arrows, Home and End, disabled items and presses.
    Toolbar(Box<ToolbarPattern>),
    /// A group of items placed anywhere: its role and name, each item with the role, name and
    /// disabled state of the app's own control, one Tab stop, each arrow going to the neighbor the
    /// fixture lists and scrolling it into view or else doing nothing, Home and End, Shift with an
    /// arrow as the arrow alone, keys with Alt, ⌘ or Control and every other key left to the app,
    /// presses by Enter, Space and the pointer, and disabled items focused or skipped.
    SpatialFocus(Box<SpatialFocusPattern>),
    /// A slider of one or more thumbs, horizontal or vertical, left to right or right to left:
    /// every arrow stepping by one (right to left reversing Left and Right only when
    /// horizontal), Shift with an arrow and the Page keys taking the large step, Home and End
    /// to the thumb's own bounds, assistive technology's Increment, Decrement and set value
    /// (halfway between two steps, the greater) moving no focus, a track press, a drag past the
    /// track and the window, Escape and a window blur cancelling it, thumbs that never cross,
    /// disabled, each thumb a Tab stop, and each thumb's role, name, own range, step and value
    /// text and orientation, with the callback counts after every step.
    Slider(Box<SliderPattern>),
    /// A window splitter of two or more panels, horizontal or vertical, left to right or right
    /// to left: each handle a focusable splitter with its name, running across the group and
    /// controlling the panel before it, also while that panel is collapsed, whose drawn size is
    /// its value, with its range (after every step, the reach the fixture's bounds give from the
    /// current sizes), step and value text; each handle a Tab stop; the arrows along the group
    /// by the step and Shift with them by the large step, while the arrows across it, the Page
    /// keys and keys with Alt, ⌘ or Control change nothing; a held key committing once on
    /// release and a blur committing; Enter collapsing and restoring; Home and End to the
    /// advertised range; assistive technology's Increment, Decrement and set value moving no
    /// focus; a drag by the pointer's travel that takes no focus, Escape and a window blur
    /// cancelling it; a double-click on every handle collapsing and restoring; disabled; with
    /// the callback counts after every step.
    Splitter(Box<SplitterPattern>),
    /// A tree view in none, single (manual or automatic) or multiple selection, left to right or
    /// right to left: rows as the tree's direct children with their level, `expanded` on branches
    /// only and selected state, one Tab stop entering on the first selected row, Up and Down
    /// clamped over visible rows, Right and Left into and out of branches, Alt deeply, `*`
    /// consumed, typeahead over visible rows only, disabled rows focused and never selected,
    /// expanded or activated, selection by key (⌘A, and Control+A on macOS) and by pointer, the
    /// indicator, assistive technology's Expand, Collapse and Click, focus recovery when the app
    /// collapses around the active row, a lazy branch busy, failing then loading, a load that lands
    /// while focus is elsewhere taking none, and the keys it passes on. Each row reads its position
    /// and set size among its siblings, its own set size else its container's, and the tree
    /// says `multiselectable` exactly in multiple mode. No row reads a checked state.
    Tree(Box<TreePattern>),
    /// A tree view whose rows carry tri-state checkboxes, in none selection: every check of
    /// [`Pattern::Tree`], with each row reading `checked`, `unchecked` or `mixed` after every
    /// step, and its checkbox drawing that state's mark and hidden from assistive technology.
    /// Then Space and a press on the checkbox check a collapsed branch and its hidden
    /// leaves, a leaf inside it, and a branch whose disabled leaf keeps it mixed, then uncheck
    /// them. A disabled row checks nothing and a checkbox press selects and runs nothing. A
    /// lazy branch checked before it loads stands for its children once they show. Rows are
    /// checked after each key's press and release and each pointer's press and release.
    CheckboxTree(Box<CheckboxTreePattern>),
    /// An accordion, or with one section and no heading level a collapsible's disclosure
    /// button: every header a named `button` with its `expanded` state, in a heading of the
    /// fixture's level, reading as disabled when it is or when it is the expanded section single
    /// mode can't collapse, controlling its panel while expanded, and that panel a `region` named
    /// by its header, mounted only while expanded. Every header is a Tab stop, disabled ones
    /// included, and Tab reaches an expanded panel's first control after its header. Enter,
    /// Space, a pointer press, and assistive technology's Click, Expand and Collapse turn a
    /// section by the fixture's mode, a held key acting once and a release or a pointer down
    /// changing nothing, and never press the default button. The arrows, Home, End, typed text
    /// and Enter or Space with a modifier reach the app. Every section is checked after every
    /// step, with the change callbacks and, where the fixture says so, "Expanded" or
    /// "Collapsed" said.
    Accordion(Box<AccordionPattern>),
    /// A radio group or a segmented control, left to right or right to left, wrapping or not:
    /// the group's role, name, set size, `required` and orientation, and each radio's name,
    /// position, disabled and checked state and whether it takes focus and a Click, after every
    /// key press and release and every pointer press and release. One Tab stop entered on the
    /// checked radio, else the first enabled one, from either side, and left from the focused
    /// radio. Every arrow moving to the next or previous enabled radio and checking it, Space
    /// checking the focused radio once, Enter checking nothing and pressing the default button,
    /// Home, End, the page keys, typed text and keys with a modifier moving and checking
    /// nothing, a press checking and focusing, an assistive Click checking without focusing,
    /// disabled radios never focused or checked, and an app-made check calling no callback.
    RadioGroup(Box<RadioGroupPattern>),
    /// A number input: a `spinbutton` text field and two stepper buttons. The field is the one
    /// Tab stop, Up and Down step by one, Shift with them and the Page keys by the large step,
    /// Home and End go to the ends, and Up or Down with Command or Control, Left and Right step
    /// nothing. Typed text changes the value while it reads as a number in range and reads
    /// invalid while it doesn't, a letter can't be typed, Enter and a blur commit, and Escape
    /// puts back an uncommitted edit. A stepper press steps, repeats from 400 ms only while the
    /// pointer is on it, stops at its end and puts focus in the field without the ring. Escape
    /// while a stepper is held puts back the value from before the press and commits nothing.
    /// Assistive technology's Increment, Decrement, set value and Click on a stepper move no
    /// focus. After every step it reads the field's role, name, text, range, step, invalid and
    /// disabled states, each stepper's role, name, `controls` and disabled state at its end (one
    /// held there, from the release on), the callback counts and the value of the last commit.
    NumberInput(Box<NumberInputPattern>),
    /// A one-time code input, by vercel's OTP input: one text field drawn as slots that add no
    /// nodes, the one Tab stop, named the same whatever the code, with the code as its value.
    /// Focus selects the last character of a full code, else puts the caret after the code.
    /// Typing fills the slots in order and refuses what the charset doesn't take, Backspace
    /// deletes and leaves the caret where it was, even in the middle, Left (Right, right to
    /// left) and Home select a slot that typing then replaces, and End goes after the code. A
    /// paste of the code with a dash fills it over another full code as one step undo takes
    /// back, selection and all; a paste of the code that's there, or of words around it, changes
    /// nothing. A press selects its slot and focuses the field without the ring. Disabled, it is
    /// no Tab stop and a press focuses nothing; read-only, it takes focus and the arrows and
    /// nothing else. After every step it reads the field's role, name, code, disabled and
    /// read-only states, its selection while it has focus, and how often the change and complete
    /// callbacks ran.
    OtpInput(Box<OtpInputPattern>),
    /// A password field and the button that shows its password, by vercel's password input: the
    /// field stays a password field without a value and nothing in the tree reads the password,
    /// hidden or shown, where vercel's turns into a text box. The button keeps its name, controls
    /// the field and reads pressed while the password is shown. A pointer's press on it leaves the
    /// field's focus and selection, or brings focus back to the field's caret; Space, Enter and
    /// assistive technology's Click leave focus where it is. Enter in the field submits and hides
    /// the password. A polite status warns of Caps Lock only while the field has focus, also when
    /// Caps Lock is pressed alone. Read-only, the password can be shown and not changed; disabled,
    /// the field and the button are no Tab stops and take no press. After every step it reads both
    /// parts, the warning, and how often the change callback ran and the field submitted.
    PasswordInput(Box<PasswordInputPattern>),
    /// A date or a time typed in segments, by vercel's date input: a named group of text fields
    /// with the `spinbutton` role and no other node, each a Tab stop, drawn in the layout's
    /// direction. Left and Right move between them in that direction and stop at the ends. Up from
    /// the largest number goes to the smallest and Down goes back, and Home and End go to the two.
    /// The same digit typed twice gives both. Focus moves on once no other digit could follow, the
    /// separator typed next skips nothing, and one more moves on. Backspace empties a segment, then
    /// goes back. A paste of no date and no time changes nothing. Disabled, no segment takes focus;
    /// read-only, they take focus and the arrows and nothing else. After every step it reads the
    /// group's role and name, each segment's role, name, text, number, range, description while
    /// empty, disabled and read-only states, and that there is a value exactly when every segment
    /// is filled.
    SegmentsInput(Box<SegmentsInputPattern>),
    /// Values edited where they're shown, by vercel's inline edit: each one a Tab stop with the
    /// role and name the app gives it, that says how to edit it and offers an action that does.
    /// Enter, F2, a double click and the action put a text field in its place with the text
    /// selected, and typed characters start over, none lost. Space and keys with Control, Alt or
    /// Command reach the app. Enter, Tab and a press elsewhere save once, unchanged text saves
    /// nothing, and Escape puts the old text back, with focus on the value again after a key and
    /// where it went after a press. Shift+Enter is a new line in a field of several lines.
    /// Refused text keeps the field open, with focus in it unless a press left it, and a held
    /// Enter asks the app once. A value that can't be edited says so by saying nothing, and a double click
    /// on it starts nothing. After every step it reads every shown value, the field's role, name,
    /// text and selection, and how often the app was asked to save and heard a key, and the
    /// default button was pressed.
    InlineEdit(Box<InlineEditPattern>),
    /// A data grid with no selection or a rectangle selection, left to right or right to left:
    /// rows as the grid's children and cells as theirs, laid out in the layout direction, each
    /// cell one node with its row and column index and the grid with both counts, one Tab stop
    /// that comes back to the cell it left, the arrows over enabled cells and stopping at the
    /// edges, Home and End, ⌘ with them (and Control on macOS), the Page keys, each key
    /// scrolling the cell it lands on into the grid's view, disabled cells skipped, read
    /// disabled and never selected, a press, Shift with the keys, Space, ⌘+Space, ⌘A (and
    /// Control+A on macOS) and a press selecting a rectangle while focus stays, a drag selecting
    /// to the cell it reaches and nothing back on the one it pressed, a slide within a cell that
    /// presses it, Escape, the size each key's change says, and the keys it passes on, with every
    /// cell read after every press, drag and release. In a grid that has them, also ⌘C putting
    /// the cells on the clipboard as tab-separated text, ⌘V writing a block from the top left
    /// selected cell on, as far as the grid goes, and selecting it, Delete and Backspace clearing
    /// cells, ⌘X copying and clearing them, disabled and read-only cells staying as they are,
    /// and a paste the app refuses changing nothing. In a grid that edits cells in place, Enter,
    /// F2, a double click and a character opening a text field in the active cell, Escape
    /// putting the text back, Enter and Tab with and without Shift saving and moving on, a press
    /// on another cell saving, a text the app refuses keeping the field, and read-only cells
    /// leaving those keys to the app.
    Grid(Box<GridPattern>),
    /// A toaster's region and its toasts, after every frame: the region a `region` landmark
    /// named and advertising F6 while it holds toasts, and nothing while empty, at most the
    /// most toasts that show, each a focusable `list-item` named by its title and described by
    /// its description, with its buttons named. What a reader hears and how: each toast once
    /// as it shows, title then description with one sentence stop, assertive for an error, two
    /// shown together read once newest first, and one shown again after a newer closed not read
    /// again. When each closes on its own, and its time held by the pointer, after a press on it
    /// too, by focus F6 moves in, by a hidden window and by an inactive window, going on with the
    /// time left. The action and close buttons, Escape on a dismissible toast and on one that
    /// isn't, F6 into the toasts, and where focus goes when a focused toast closes.
    Toaster(Box<ToasterPattern>),
    /// A reorderable list, by vercel's reorder specs, horizontal or vertical, left to right or
    /// right to left: each handle a Tab stop, Space or Enter picking its item up, the arrow
    /// across the list and ⌘ with an arrow moving nothing, the arrows along it, Home and End
    /// moving it and no arrow past either end, Space or Enter dropping it, Escape putting it
    /// back, Tab putting a moved item back and moving on, a drop the app refuses putting it
    /// back, an assistive Click on a handle doing what Space does, a disabled item never picked
    /// up and passed by another, a pointer drag only past 3 points, past an item's middle and
    /// dropped on release, with a copy following the pointer out of the accessibility tree,
    /// Escape and a window blur putting it back, and a click or a release within 3 points
    /// moving nothing. After every step: the list, each item's role, name and place, each
    /// handle's role and name inside its item, disabled for a disabled item and taking a click
    /// otherwise, the order the app holds, focus and its ring, and what a reader heard, in
    /// vercel's words.
    Reorder(Box<ReorderPattern>),
    /// A tree whose items a handle moves, by vercel's tree reorder specs and its
    /// `createTreeReorder` rules, left to right or right to left: each handle of a row that
    /// shows a Tab stop, Space or Enter picking the row up with the rows under it, Up and Down
    /// moving it among the rows that show at the depth it aims for, into a branch below it and
    /// past it, the arrow in a level and out one, Home and End, nothing past either end, the
    /// arrow in a level at the top and ⌘ with an arrow moving nothing, Space or Enter dropping
    /// it, Escape putting it back, Tab putting it back and moving on, a move into a collapsed row
    /// going after its hidden rows, the maximum depth stopping a move in, a drop the app refuses
    /// putting it back, an assistive Click on a handle doing what Space does, a disabled row never
    /// picked up and passed by another, a pointer drag only past 3 points, past a row's middle
    /// and a level in for an indent sideways, then back beside the row, dropped on release, with a
    /// copy following the pointer out of the accessibility tree, Escape and a window blur putting
    /// it back, and a click or a release within 3 points moving nothing. After every step: the
    /// tree, each row that shows as a tree item with its name, level, place among its siblings,
    /// their count and its expanded state, each handle's role and name inside its row, disabled
    /// for a disabled row and taking a click otherwise, the rows the app holds, focus and its
    /// ring, and what a reader heard, in vercel's words.
    TreeReorder(Box<TreeReorderPattern>),
    /// A log that stays scrolled to its end, by vercel's stick-to-bottom behavior and its build
    /// log and chat examples. Lines that arrive while the log follows take it to the new end.
    /// Up, Page Up and Home on the log, and a scroll up that no handler hears, as a touch pan,
    /// let go where they land away from the end and follow where they land within the
    /// threshold, and lines then arrive below without moving a log that let go. Older lines
    /// added above, at the log's very top too, and lines removed above, once a line is gone,
    /// keep the first line in view where it is, and End follows again. The jump button is the Tab stop after the log,
    /// and Enter and Space on it glide to the end, follow, and give focus back to the log. A
    /// wheel turned up over the log lets go before its scroll lands, so a line that arrives in
    /// the same frame stays below. After every step: the log a `log` with its name, read
    /// politely and a Tab stop, how far it is scrolled from its end, the jump button a named
    /// `button` and a Tab stop exactly while the log neither follows nor shows its end, and
    /// focus with its ring.
    StickToBottom(Box<StickToBottomPattern>),
    /// Lists whose items a handle moves within and between them, by vercel's transfer specs and
    /// its board example, left to right or right to left: Space or Enter picking an item up, Up,
    /// Down, Home and End moving it in its list and no move past either end, Left and Right
    /// moving it to the next list that takes it at the same place and passing over a full one,
    /// into an empty list too, Alt, ⌘ or Control with Left or Right moving nothing, Space or
    /// Enter dropping it, Escape putting it back, Tab putting it back and moving on, a drop the
    /// app refuses putting it back, an assistive Click on a handle doing what Space does, a
    /// disabled item never picked up, a pointer drag only past 3 points, into the list under the
    /// pointer after the middles it passed and dropped on release, over the gap between two lists
    /// into the nearer one, over a full list leaving the item where it was, with a copy following
    /// the pointer out of the accessibility tree, Escape and a window blur putting it back, and a
    /// click or a release within 3 points moving nothing. After every step: each list's role and
    /// name in order, each item's role, name and place in its list, each handle's role and name
    /// inside its item, disabled for a disabled item and taking a click otherwise, the lists the
    /// app holds, focus and its ring, and what a reader heard, in vercel's words with the list's
    /// name.
    Transfer(Box<TransferPattern>),
    /// A board of items that move in two dimensions, by vercel's `createMove`, its move, move
    /// group and move zoom specs and its key step test: each item a Tab stop, Alt with each
    /// arrow nudging it a step, Alt with Shift the large step, a key without Alt and Alt with
    /// another key moving nothing, nudges into the bounds stopping there, a disabled item that
    /// no key or drag moves, a nudge moving the whole group but its disabled items, an
    /// assistive Click that each item refuses, a pointer drag only past 3 points, drawn with
    /// the pointer and dropped on the step's grid inside the bounds, a click and a release
    /// within 3 points moving nothing, Escape and a window blur putting a drag back, a group
    /// drag, a drag on the board drawn zoomed following the pointer, and a nudge and a drop the
    /// app refuses staying put. After every step: the board a `group` with its name, each item
    /// a `group` with its name, disabled state and no click, drawn where the app holds it and
    /// moved by a drag, the positions the app holds, focus and its ring, and what a reader
    /// heard, said assertively in vercel's words.
    Move(Box<MovePattern>),
    /// Boxes resized by handles on their edges and corners, by vercel's `createResize` and
    /// `resizeBox` and its resize, resize ratio and resize windows specs: each handle a `button`
    /// named for its place and a Tab stop, the arrows on every handle moving its edges by a step,
    /// an edge passing on the arrows across it, Shift with an arrow moving the large step, Alt,
    /// ⌘ or Control with an arrow changing nothing, Shift and an arrow stopping at the greatest
    /// width, the bounds and the least width and height, a fixed aspect kept by keys and drags, a
    /// disabled box that no key or drag changes, an assistive Click that each handle refuses, a
    /// pointer drag of corners and edges only past 3 points, drawn with the pointer and dropped
    /// on the step's grid, a click and a release within 3 points changing nothing, Escape and a
    /// window blur putting a drag back, Shift held during a drag keeping the box's ratio, a press
    /// on a box dragging it whole, a drag on the area drawn zoomed following the pointer, and a
    /// key and a drop the app refuses staying put. After every step: the area a `group` with its
    /// name, each box a `group` with its name and disabled state, drawn where the app holds it or
    /// where a drag shows it, each handle in its box with its role, name, disabled state, Tab
    /// stop and no click, sitting on its edge or corner, the boxes the app holds, focus and its
    /// ring, and what a reader heard, said assertively in vercel's words.
    Resize(Box<ResizePattern>),
    /// A value in two dimensions picked on a surface, by vercel's `createArea` and its area
    /// docs specs. It drives the arrows, Shift with them, the Page keys, Home and End, keys with
    /// Alt, ⌘, Control or the logo key changing nothing, assistive technology's Increment and
    /// Decrement, a press on the surface and on the thumb, a drag past each edge, Escape and a
    /// window blur during a drag, a disabled area, an area disabled during a drag and a change
    /// the app refuses. After every step it checks the thumb's role, role description, name,
    /// number with x's bounds, value text, actions, disabled state and place on the surface, the
    /// Tab stop, the value the app holds, each commit with its reason, and focus with its ring.
    /// After every key on the thumb it checks whether the key reached the app. Its keys reach each
    /// bound in a number of keys that doesn't grow with the axes' steps.
    Area(Box<AreaPattern>),
    /// A surface whose items a drawn rectangle selects, by vercel's `createLasso` and `touches`,
    /// its lasso spec and its shapes and photos examples: each selectable item a Tab stop that
    /// Space and a reader's Click toggle, a drag from the surface's own space drawing a rectangle
    /// only past 3 points and selecting at its release every selectable item it overlaps, each
    /// edge strictly past the other's opposite edge, a rectangle that only meets an item's edge
    /// selecting nothing, a click and a release
    /// within 3 points selecting nothing, a drag that starts on an item drawing nothing, Shift
    /// at the press adding to the selection, an item the app won't let a rectangle select staying
    /// out, Escape and a window blur letting go, a selection the app refuses saying nothing, two
    /// items the app swaps between a press and its release selected by the rects the press read,
    /// and a press, a move and a release in one frame selecting what the move touched. After every
    /// step:
    /// the surface a `group` with its name, every keyed node in it an item, a `checkbox` with its
    /// name, checked state, disabled state and whether the rectangle touches it, drawn where the
    /// fixture puts it, the rectangle drawn from the press to the pointer while it selects and
    /// never in the accessibility tree, the selection the app holds, focus and its ring, and what
    /// a reader heard, said politely in vercel's words.
    Lasso(Box<LassoPattern>),
    /// Ports on a board joined by a line, by vercel's `createConnect` and its docs, with the press
    /// that starts and ends a line this crate adds: each port a `button` with its name; Enter and
    /// Space starting a line, the arrows pointing it at a port and Enter connecting once, with
    /// focus on the port; Escape and focus leaving the board letting go; a port nothing takes a
    /// line from starting nothing; a port the line can't end on connecting nothing; a press and
    /// then a press connecting; and a pointer drag connecting on its release and nothing on
    /// Escape. After every step it reads each port, the connections the app made, and what a
    /// reader heard, said assertively in the app's words.
    Connect(Box<ConnectPattern>),
    /// Spans on tracks, by vercel's `createSpans` and its spans examples. It drives the arrows
    /// along and across the tracks on either axis and in either direction, Shift with them,
    /// Delete and Backspace, keys with Alt, ⌘ or Control, a disabled span, a pointer drag that
    /// draws and a click that draws, drags that move a span along its track and to another,
    /// drags of each edge, drags past min, max and the least and greatest sizes, a drag onto
    /// another span, Escape and a window blur during a drag, a change the app refuses, and a
    /// press, move and release in one frame. After every step it checks each track's role,
    /// name, place and spans, each span's role, name, disabled state, Tab stop, place and lane
    /// and its edges' places, the spans the app holds, focus with its ring, and what a reader
    /// heard, said politely in vercel's words.
    Spans(Box<SpansPattern>),
    /// A pane onto a canvas larger than itself, by vercel's `createViewport` and its viewport
    /// examples: `+`, `-` and `0` on the pane zooming to 125%, 80% and back to 100% about its
    /// center, each said politely in the app's words, and keyboard focus on an item out of sight
    /// bringing the whole item into the pane, with nothing said. After every step: the pane a
    /// `group` with its name and a Tab stop, and focus with its ring.
    Viewport(Box<ViewportPattern>),
    /// A text field with suggestions after a trigger, by vercel's trigger menu specs and the APG's
    /// combobox. After every step it reads the field's role (`combobox` when single-line, else its
    /// own), name, expanded state, `hasPopup`, `autoComplete` `list`, what it controls while open,
    /// and its active descendant, set only once an arrow moved the highlight. It reads the list, a
    /// `listbox` named as the field that reads busy while it loads, its items in order, each
    /// selected exactly while highlighted, disabled and in its group, the groups shown, and nothing
    /// else but the polite empty message while nothing is listed and nothing loads. It reads the
    /// field's text and caret, the ghost text at the caret that readers skip, the polite status in
    /// vercel's words, the open change and the selection the app heard, what it submitted, and
    /// focus with its ring. The steps type text that opens its trigger's list or nothing, at each
    /// boundary, with a query that narrows, with spaces, with a `char` outside the pattern, past
    /// the longest and with a full-width trigger, and list at most as many items as it shows. The
    /// arrows, PageDown and PageUp wrap or stop, a disabled item among them, and the next edit
    /// takes the highlight from readers. End closes the list. Enter and Tab insert the highlighted
    /// item, its trigger and a space, and then ask for its arguments or do what it does once
    /// chosen. ⌘Enter, or Ctrl+Enter off Apple platforms, chooses and submits nothing while the
    /// list is open. Undo takes the insertion back in one step. Nothing chooses a disabled item.
    /// The pointer highlights unheard, scrolls nothing and chooses with focus kept in the field.
    /// Escape dismisses the match through typing and through text typed before it, and the shortcut
    /// reopens it. The caret moving out closes the list, and moving back in opens nothing. A press
    /// outside, focus leaving and the window's blur close it with their reasons. A load lands after
    /// its pause with its status, and a newer query's replaced load lists nothing. An item
    /// continues on the same trigger, and one submits on Enter and not on Tab. A command asks for
    /// its arguments, Tab moves to the next, Backspace goes back past an argument's start and past
    /// the first, Enter finishes once only optional ones are left, and a required one takes no
    /// Enter. Enter takes text no suggestion matches only where the argument takes custom values. A
    /// choice goes in as one token that a reader hears, one Undo takes it and its space back, an
    /// arrow crosses it and Backspace takes it out whole. Its label opens nothing, and a trigger
    /// typed right after it opens the list. The app refuses an opening, its own edit opens nothing,
    /// and an input method's composition changes nothing until it commits.
    TriggerMenu(Box<TriggerMenuPattern>),
    /// A calendar's grids of days, by the APG date picker dialog's grid and vercel's calendar
    /// specs, in single, multiple or range selection, left to right or right to left. One Tab
    /// stop on the day focused last, else the first selected date shown that can be picked,
    /// else today, else the first day shown that can be picked, entered and left from either
    /// side. Each arrow, Home, End, Page Up and Page Down with and without Shift landing where
    /// the checker's own calendar says, swapped right to left, also one frame apart; the months
    /// turning just far enough, or by pages, and the heading said; every key stopping at min,
    /// max, 0001-01-01 and 9999-12-31 when focus starts within about a year of it; keys with
    /// Alt, ⌘ or Control and keys the grid doesn't use reaching the app. Enter, Space and presses picking by the mode: a single date, one
    /// cleared when deselectable, dates toggled, or a range previewed as focus and the pointer
    /// move, dropped by Escape, kept through an end the rules refuse and ended on either side
    /// of its start, up to the last day shown. Unavailable days focused and never picked, a
    /// read-only calendar picking nothing, a disabled one with no stop, and presses on a day
    /// past min or max keeping focus, on another month's day turning to it, and on Previous
    /// and Next, which Enter and Space also press. A range's preview follows the pointer as it
    /// moves and goes back to the focused day as it leaves. After every step: each grid's name,
    /// disabled, read-only and multiselectable states, its column headers' names, each week's
    /// days with their names, disabled, selected and current-date states and whether they take
    /// focus, nothing inside a day that takes focus, Previous and Next and
    /// their disabled states, the heading, the change callbacks, and focus with its ring.
    Calendar(Box<CalendarPattern>),
    /// A carousel, by the APG's carousel pattern with a tab list of indicators, horizontal or
    /// vertical, left to right or right to left, wrapping or not, one slide to a page or several.
    /// Assistive technology's Click on Next shows each page in turn and then wraps or stops, and
    /// on Previous the same way back. The arrows along the carousel, Home and End turn the page
    /// from one of its buttons and leave focus there. On an indicator they move focus with the
    /// page, the indicators are one Tab stop on the selected one, and a press on one goes to its
    /// page. After every step: the region's name and description, exactly the slides of the page
    /// in the tree, each a group with its name and description, the page's first slide where the
    /// first page's was, each button's name and, at an end a carousel stops at, that it reads
    /// disabled and still takes focus, one tab per page with only the page's selected, and the
    /// page said once, but for a step on an indicator, where focus says it.
    Carousel(Box<CarouselPattern>),
    /// A carousel that also turns by itself, by the APG's auto-rotating carousel and vercel's. Each
    /// page shows for the interval, through every page and from the last to the first, and nothing
    /// is said, the first page's time counted from the opening. The pointer over Next and over a
    /// slide holds the page, which keeps the time it had left. Tab into the carousel lands on its
    /// button with the ring and stops the rotation, as keyboard focus on Next does. Space and
    /// assistive technology's Click on the button start and stop it, and Next or Previous stops
    /// it. The button is named by what a press on it does. Then all that [`Pattern::Carousel`] checks, with the rotation stopped. What it
    /// can't check: that a hidden window and scrolling out of view hold the page, and that it
    /// opens stopped for a user who asked for less motion.
    RotatingCarousel(Box<RotatingCarouselPattern>),
    /// A date picker's fields, trigger, dialog and Clear, by the APG date picker dialog and
    /// vercel's date picker specs, for one date or a range. Tab through the fields, the trigger
    /// and Clear. A press or Enter on the trigger, and Alt+Down in a field, open a dialog named
    /// on its own with focus on the selected day, else today, with the ring by keys; Escape and a
    /// press outside close it, Escape back to the trigger. Enter on a day picks it, closes, fills
    /// the field and returns to the trigger; a range's first pick fills the start field only. A
    /// date typed in the app's format commits on Enter and on blur; a lone start changes
    /// nothing; an end before its start, unreadable text and a date that can't be picked keep
    /// their text and read invalid, as a value holding that date does; a press on that date picks
    /// nothing. Clear empties the value and focuses the field. After every step: each field's role,
    /// name, value, description and invalid state, the trigger's name from the value's dates, and
    /// the change callbacks.
    DatePicker(Box<DatePickerPattern>),
    /// A drag in a scroll area whose content overflows, by vercel's `createAutoScroll`: held
    /// still near the area's end it scrolls on toward the content's end and no further, near its
    /// start it scrolls back, and in its middle the content holds still. What the widget draws
    /// under the pointer stays there while the content scrolls, at most a frame behind. The item
    /// it moves lands at the pointer, Escape stops the scroll and puts the item back where it
    /// was in the content, and a press near the edge that shakes a point scrolls nothing. It
    /// runs on any widget that drags, beside that widget's own pattern.
    EdgeScroll(EdgeScrollPattern),
    /// A form's fields, by vercel's field: each control named, with a description that ends in
    /// its hint and then its error, required where its field is, and invalid only while its
    /// error shows. An error waits for a refused submit unless the app shows it at once. A
    /// refused submit shows every error, focuses the first field in error with the ring, and
    /// announces nothing, or that field's error when focus lands inside a group; a value put
    /// right takes its own error away; a later mistake is announced politely; the form takes a
    /// submit once every field is right. A press on a label focuses its control without the
    /// ring. After every step it reads every control, every error and the count of submits the
    /// form took.
    Field(Box<FieldPattern>),
    /// A list of pages with steps around it, by vercel's pagination: a named `navigation` landmark
    /// with one list, each item one button, one of them and nothing else the current page, and
    /// nothing read for a gap. A list of other pages never moves the steps. Every button is a Tab
    /// stop, a step at the end it goes to too, which reads disabled. On each page the fixture
    /// describes, Enter, Space, a pointer press and assistive technology's Click on the focused
    /// button go to its page, tell the app once and leave focus on it, and on the current page and
    /// a disabled step do nothing. After every step it reads every button, where the list and the
    /// steps lie, how often the app was told of a page, and that the default button was never
    /// pressed.
    Pagination(Box<PaginationPattern>),
}

/// Semantics a pattern requires that the adapters don't expose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MissingSemantics {
    /// Unverified, not known to be missing: whether a screen reader reads a tooltip's words
    /// once. The tooltip is in the tree as an element and again as its trigger's description.
    TooltipReadOnce,
    /// That a link is the current page (`aria-current="page"`).
    #[deprecated(note = "no pattern reports it since Rune beb1ab7: the navigation menu sets it")]
    CurrentPage,
    /// A role description (`aria-roledescription`), such as vercel's "2D slider" on an area's
    /// thumb.
    #[deprecated(note = "no pattern reports it since Rune beb1ab7: the area sets it")]
    RoleDescription,
}

/// One property a pattern requires and the tree doesn't have.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnsupportedProperty {
    /// The element that should carry it, `None` when no one element should.
    pub node_key: Option<String>,
    /// Which semantics are missing.
    pub semantics: MissingSemantics,
    /// What the pattern expected there, in a word or two, such as `unverified`.
    pub expected: String,
}

/// Why a pattern check ended without a clean pass.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PatternError {
    /// An assertion failed, the fixture's own rules included, and the run stopped there.
    Assertion {
        /// The step and what it asserted, in words.
        step: String,
        /// What the pattern called for, mostly as `Debug` text.
        expected: String,
        /// What the run found instead, in the same form.
        observed: String,
    },
    /// Every behavioral check passed; `unsupported` lists what the tree can't say.
    UnsupportedSemantics(PatternReport),
    /// The accessibility tree kept changing for 12 frames after `step`.
    DidNotSettle {
        /// The step after which it kept changing.
        step: String,
    },
}

/// A run's tally: how many assertions passed, and what the tree couldn't say.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatternReport {
    /// How many assertions passed.
    pub assertions: usize,
    /// Required properties found absent, each once, in the order first met. Empty in an `Ok`.
    pub unsupported: Vec<UnsupportedProperty>,
}

impl PatternReport {
    fn result(self) -> Result<PatternReport, PatternError> {
        if self.unsupported.is_empty() {
            Ok(self)
        } else {
            Err(PatternError::UnsupportedSemantics(self))
        }
    }
}

/// Runs `pattern` against the app in `rt`: what each [`Pattern`] variant says it checks.
pub fn check_pattern<S: 'static>(
    rt: &mut Runtime<S>,
    pattern: Pattern,
) -> Result<PatternReport, PatternError> {
    match pattern {
        Pattern::SingleListbox(p) => listbox::check(rt, &p, false),
        Pattern::MultiListbox(p) => listbox::check(rt, &p, true),
        Pattern::Select(p) => popup::check_select(rt, &p),
        Pattern::MenuButton(p) => popup::check_menu(rt, &p),
        Pattern::Popover(p) => overlay::check_popover(rt, &p),
        Pattern::Dialog(p) => overlay::check_dialog(rt, &p, false),
        Pattern::AlertDialog(p) => overlay::check_dialog(rt, &p, true),
        Pattern::Drawer(p) => drawer::check(rt, &p),
        Pattern::EdgeScroll(p) => edge_scroll::check(rt, &p),
        Pattern::Tooltip(p) => overlay::check_tooltip(rt, &p),
        Pattern::HoverCard(p) => hover_card::check(rt, &p),
        Pattern::NavigationMenu(p) => navigation_menu::check(rt, &p, false),
        Pattern::RoutedNavigationMenu(p) => navigation_menu::check(rt, &p, true),
        Pattern::SelectInDialog(p) => overlay::check_select_in_dialog(rt, &p),
        Pattern::Submenu(p) => menus::check_submenu(rt, &p),
        Pattern::Menubar(p) => menubar::check(rt, &p),
        Pattern::ContextMenu(p) => menus::check_context_menu(rt, &p),
        Pattern::Combobox(p) => combobox::check(rt, &p),
        Pattern::AsyncCombobox(p) => combobox::check_loads(rt, &p),
        Pattern::Command(p) => command::check(rt, &p),
        Pattern::Tabs(p) => tabs::check(rt, &p),
        Pattern::Toolbar(p) => toolbar::check(rt, &p),
        Pattern::SpatialFocus(p) => spatial_focus::check(rt, &p),
        Pattern::Slider(p) => slider::check(rt, &p),
        Pattern::Splitter(p) => splitter::check(rt, &p),
        Pattern::Tree(p) => tree::check(rt, &p),
        Pattern::CheckboxTree(p) => tree::check_checkboxes(rt, &p),
        Pattern::Accordion(p) => accordion::check(rt, &p),
        Pattern::RadioGroup(p) => radio::check(rt, &p),
        Pattern::NumberInput(p) => number_input::check(rt, &p),
        Pattern::OtpInput(p) => otp_input::check(rt, &p),
        Pattern::PasswordInput(p) => password_input::check(rt, &p),
        Pattern::SegmentsInput(p) => segments_input::check(rt, &p),
        Pattern::InlineEdit(p) => inline_edit::check(rt, &p),
        Pattern::Grid(p) => grid::check(rt, &p),
        Pattern::Toaster(p) => toaster::check(rt, &p),
        Pattern::Reorder(p) => reorder::check(rt, &p),
        Pattern::TreeReorder(p) => tree_reorder::check(rt, &p),
        Pattern::StickToBottom(p) => stick_to_bottom::check(rt, &p),
        Pattern::Transfer(p) => transfer::check(rt, &p),
        Pattern::Move(p) => moving::check(rt, &p),
        Pattern::Resize(p) => resize::check(rt, &p),
        Pattern::Area(p) => area::check(rt, &p),
        Pattern::Lasso(p) => lasso::check(rt, &p),
        Pattern::Connect(p) => connect::check(rt, &p),
        Pattern::Spans(p) => spans::check(rt, &p),
        Pattern::Viewport(p) => viewport::check(rt, &p),
        Pattern::TriggerMenu(p) => trigger_menu::check(rt, &p),
        Pattern::Calendar(p) => calendar::check(rt, &p),
        Pattern::Carousel(p) => carousel::check(rt, &p),
        Pattern::RotatingCarousel(p) => carousel::check_rotation(rt, &p),
        Pattern::DatePicker(p) => date_picker::check(rt, &p),
        Pattern::Field(p) => field::check(rt, &p),
        Pattern::Pagination(p) => pagination::check(rt, &p),
    }
}

const FRAME: f64 = 1.0 / 60.0;
const SETTLE_FRAMES: usize = 12;
/// Longer than the one-second pause after which Rune core and `ui-behaviors` start a new query.
const PAUSE: f64 = 1.5;
/// A crossing's triangle runs this far past the ends of the menu it heads for, as
/// `ui_behaviors::safe_area::EDGE_PAD`.
const EDGE_PAD: f32 = 8.0;

const LISTBOX: &str = "list-box";
const OPTION: &str = "list-box-option";
const GROUP: &str = "group";
const HEADING: &str = "heading";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Headers {
    Groups,
    Headings,
}

type Broken = (String, String, String);

fn rows_at(step: &str, held: Result<usize, Broken>) -> Result<usize, PatternError> {
    held.map_err(|(what, expected, observed)| PatternError::Assertion {
        step: format!("{step}: {what}"),
        expected,
        observed,
    })
}

#[derive(Default)]
struct Held(usize);

impl Held {
    fn hold(&mut self, what: String, expected: String, read: String) -> Result<(), Broken> {
        self.0 += 1;
        match expected == read {
            true => Ok(()),
            false => Err((what, expected, read)),
        }
    }
}

struct Fixture<'o>(&'o [ExpectedOption]);

impl Fixture<'_> {
    fn option(&self, name: &str) -> Option<&ExpectedOption> {
        self.0.iter().find(|o| o.name == name)
    }

    fn group_of(&self, name: &str) -> Option<&str> {
        self.option(name).and_then(|o| o.group.as_deref())
    }

    fn names_a_group(&self, label: &str) -> bool {
        self.0.iter().any(|o| o.group.as_deref() == Some(label))
    }
}

struct Read<'t> {
    node: &'t Value,
    role: &'t str,
    name: &'t str,
    in_group: Option<&'t str>,
}

impl Read<'_> {
    fn is_header(&self) -> bool {
        (self.role == GROUP && !self.name.is_empty()) || self.role == HEADING
    }
}

fn read_under(list: &Value) -> Vec<Read<'_>> {
    fn walk<'t>(n: &'t Value, in_group: Option<&'t str>, out: &mut Vec<Read<'t>>) {
        for node in n["children"].as_array().into_iter().flatten() {
            let role = node["role"].as_str().unwrap_or_default();
            let name = node["name"].as_str().unwrap_or_default();
            out.push(Read {
                node,
                role,
                name,
                in_group,
            });
            if role != OPTION {
                let named = (role == GROUP && !name.is_empty()).then_some(name);
                walk(node, named.or(in_group), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(list, None, &mut out);
    out
}

fn group_rows(list: &Value, options: &[ExpectedOption], headers: Headers) -> Result<usize, Broken> {
    let fixture = Fixture(options);
    let mut held = Held::default();
    let read = read_under(list);
    for row in &read {
        only_options_and_their_headers_read(&mut held, &fixture, row, headers)?;
    }
    for header in read.iter().filter(|row| row.is_header()) {
        a_header_is_no_option(&mut held, header)?;
    }
    match headers {
        Headers::Groups => {
            for row in &read {
                a_group_holds_options_and_no_group(&mut held, row)?;
                an_option_reads_in_its_group(&mut held, &fixture, row)?;
            }
        }
        Headers::Headings => {
            let options: Vec<&str> = read
                .iter()
                .filter(|r| r.role == OPTION)
                .map(|r| r.name)
                .collect();
            for siblings in all(list, |n| n["children"].is_array()) {
                a_heading_heads_an_option_of_its_group(&mut held, &fixture, &options, siblings)?;
                an_option_reads_under_its_groups_heading(&mut held, &fixture, siblings)?;
            }
        }
    }
    Ok(held.0)
}

fn only_options_and_their_headers_read(
    held: &mut Held,
    fixture: &Fixture,
    row: &Read,
    headers: Headers,
) -> Result<(), Broken> {
    let Read { role, name, .. } = *row;
    match role {
        GROUP if name.is_empty() => Ok(()),
        OPTION => held.hold(
            format!("{name} is an option of the fixture"),
            "true".into(),
            fixture.option(name).is_some().to_string(),
        ),
        GROUP | HEADING => {
            let kind = match headers {
                Headers::Groups => GROUP,
                Headers::Headings => HEADING,
            };
            held.hold(
                format!("the header {name:?} reads as"),
                kind.into(),
                role.into(),
            )?;
            held.hold(
                format!("{role} {name:?} names a group of the fixture"),
                "true".into(),
                fixture.names_a_group(name).to_string(),
            )
        }
        _ => held.hold(
            format!("what reads under the list: {role} {name:?}"),
            "an option, a group or a heading".into(),
            role.into(),
        ),
    }
}

fn a_header_is_no_option(held: &mut Held, header: &Read) -> Result<(), Broken> {
    let Read { node, name, .. } = *header;
    let acts = actions(node);
    let acts_as_option = acts.contains(&"focus") || acts.contains(&"click");
    held.hold(
        format!("the header {name:?} can be focused or pressed"),
        "false".into(),
        acts_as_option.to_string(),
    )?;
    held.hold(
        format!("the header {name:?} reads selected"),
        "false".into(),
        states(node).contains(&"selected").to_string(),
    )?;
    held.hold(
        format!("the header {name:?} has a place among the options"),
        "false".into(),
        node.get("position").is_some().to_string(),
    )
}

fn a_group_holds_options_and_no_group(held: &mut Held, row: &Read) -> Result<(), Broken> {
    let Read {
        node,
        role,
        name,
        in_group,
    } = *row;
    if role != GROUP || name.is_empty() {
        return Ok(());
    }
    held.hold(
        format!("the group {name:?} holds an option"),
        "true".into(),
        (!all(node, |n| n["role"] == OPTION).is_empty()).to_string(),
    )?;
    held.hold(
        format!("the group {name:?} reads inside a group"),
        format!("{:?}", None::<&str>),
        format!("{in_group:?}"),
    )
}

fn an_option_reads_in_its_group(
    held: &mut Held,
    fixture: &Fixture,
    row: &Read,
) -> Result<(), Broken> {
    if row.role != OPTION {
        return Ok(());
    }
    let name = row.name;
    held.hold(
        format!("{name}: the group it reads in"),
        format!("{:?}", fixture.group_of(name)),
        format!("{:?}", row.in_group),
    )
}

fn a_heading_heads_an_option_of_its_group(
    held: &mut Held,
    fixture: &Fixture,
    options: &[&str],
    siblings: &Value,
) -> Result<(), Broken> {
    let children: Vec<&Value> = siblings["children"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let here: Vec<&str> = children
        .iter()
        .filter(|c| c["role"] == OPTION)
        .filter_map(|c| c["name"].as_str())
        .collect();
    // A virtual combobox reads its highlighted option from a copy outside the rows.
    let read_elsewhere = |group: &str| {
        options
            .iter()
            .any(|o| fixture.group_of(o) == Some(group) && !here.contains(o))
    };
    for (at, heading) in children.iter().enumerate() {
        if heading["role"] != HEADING {
            continue;
        }
        let name = heading["name"].as_str().unwrap_or_default();
        let after = children[at + 1..].iter();
        let headed = after.filter(|c| c["role"] == OPTION || c["role"] == HEADING);
        match headed
            .map(|c| (c["role"].as_str(), c["name"].as_str()))
            .next()
        {
            Some((Some(OPTION), Some(option))) => {
                let headed = match fixture.group_of(option) {
                    None if read_elsewhere(name) => Some(name),
                    group => group,
                };
                held.hold(
                    format!("the heading {name:?} heads {option}: its group"),
                    format!("{:?}", Some(name)),
                    format!("{headed:?}"),
                )?
            }
            Some((_, next)) => held.hold(
                format!("the heading {name:?} heads an option"),
                "an option".into(),
                format!("the heading {next:?}"),
            )?,
            None => {}
        }
    }
    Ok(())
}

fn an_option_reads_under_its_groups_heading(
    held: &mut Held,
    fixture: &Fixture,
    siblings: &Value,
) -> Result<(), Broken> {
    let children = siblings["children"].as_array().into_iter().flatten();
    let read = children.filter(|c| c["role"] == OPTION || c["role"] == HEADING);
    let read: Vec<(bool, &str)> = read
        .map(|c| (c["role"] == HEADING, c["name"].as_str().unwrap_or_default()))
        .collect();
    let above_the_rows_built = match read.first() {
        Some(&(false, first_option)) => fixture.group_of(first_option),
        _ => None,
    };
    let (mut heading_above, mut group_above) = (above_the_rows_built, above_the_rows_built);
    for (is_heading, name) in read {
        if is_heading {
            (heading_above, group_above) = (Some(name), Some(name));
            continue;
        }
        let group = fixture.group_of(name);
        let expected = group.or(group_above);
        held.hold(
            format!("{name}: the heading it reads under"),
            format!("{expected:?}"),
            format!("{heading_above:?}"),
        )?;
        group_above = group.or(group_above);
    }
    Ok(())
}

/// What the announcer says: the text of Rune's own status node, which has no key. Of what a frame
/// says, the node holds the reading Rune reads first.
fn said(tree: &Value) -> String {
    all(tree, |n| n["role"] == "status" && n.get("key").is_none())
        .first()
        .and_then(|n| n["name"].as_str())
        .unwrap_or("")
        .to_owned()
}

/// What was said since the announcer read `before`, without Rune's repeat marker.
fn new_words(now: String, before: &str) -> Option<String> {
    (now != before).then(|| now.trim_end_matches('\u{200B}').to_owned())
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The actions a node offers. What an open modal makes inert offers none, though Rune keeps an
/// anchored popup's trigger readable.
fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// A node's bounds, `[x, y, width, height]` in window points: zeros for what it doesn't give.
fn bounds(node: &Value) -> [f32; 4] {
    let mut bounds = [0.0; 4];
    let reported = node["bounds"].as_array().into_iter().flatten();
    for (side, value) in bounds.iter_mut().zip(reported) {
        *side = value.as_f64().unwrap_or_default() as f32;
    }
    bounds
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

/// The keys a node's `controls` or `owns` names. Rune leaves out a key whose element isn't
/// there.
fn named(node: &Value, relation: &str) -> Vec<String> {
    node[relation]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_str().map(str::to_owned))
        .collect()
}

fn all(root: &Value, pred: impl Fn(&Value) -> bool + Copy) -> Vec<&Value> {
    with_parents(root, pred)
        .into_iter()
        .map(|(n, _)| n)
        .collect()
}

fn with_parents(
    root: &Value,
    pred: impl Fn(&Value) -> bool + Copy,
) -> Vec<(&Value, Option<&Value>)> {
    fn walk<'t>(
        n: &'t Value,
        parent: Option<&'t Value>,
        pred: impl Fn(&Value) -> bool + Copy,
        out: &mut Vec<(&'t Value, Option<&'t Value>)>,
    ) {
        if pred(n) {
            out.push((n, parent));
        }
        for child in n["children"].as_array().into_iter().flatten() {
            walk(child, Some(n), pred, out);
        }
    }
    let mut out = Vec::new();
    walk(root, None, pred, &mut out);
    out
}

/// Each node `pred` takes, with the set size a reader resolves for it: its own, else that of its
/// nearest ancestor that has one, as AccessKit's Windows and Linux bridges resolve it.
fn with_set_sizes(
    root: &Value,
    pred: impl Fn(&Value) -> bool + Copy,
) -> Vec<(&Value, Option<u64>)> {
    fn walk<'t>(
        n: &'t Value,
        inherited: Option<u64>,
        pred: impl Fn(&Value) -> bool + Copy,
        out: &mut Vec<(&'t Value, Option<u64>)>,
    ) {
        let size = n["setSize"].as_u64().or(inherited);
        if pred(n) {
            out.push((n, size));
        }
        for child in n["children"].as_array().into_iter().flatten() {
            walk(child, size, pred, out);
        }
    }
    let mut out = Vec::new();
    walk(root, None, pred, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::rune_json::json;

    #[test]
    fn an_options_set_size_is_its_own_else_its_nearest_sized_ancestors() {
        let list = json!({"role": "list-box", "setSize": 16, "children": [
            {"role": GROUP, "children": [{"role": OPTION, "name": "Inherited"}]},
            {"role": GROUP, "setSize": 2, "children": [{"role": OPTION, "name": "Grouped"}]},
            {"role": GROUP, "setSize": 2, "children": [
                {"role": OPTION, "name": "Own", "setSize": 3},
            ]},
        ]});
        let sizes: Vec<_> = (with_set_sizes(&list, |n| n["role"] == OPTION).into_iter())
            .map(|(option, size)| (option["name"].as_str().unwrap_or_default(), size))
            .collect();
        assert_eq!(
            sizes,
            [
                ("Inherited", Some(16)),
                ("Grouped", Some(2)),
                ("Own", Some(3))
            ]
        );
    }

    fn town(name: &str, group: Option<&str>) -> ExpectedOption {
        ExpectedOption {
            name: name.into(),
            enabled: true,
            group: group.map(str::to_owned),
        }
    }

    fn virtual_rows_and(pinned: Option<Value>) -> Value {
        let rows = json!({
            "role": GROUP,
            "name": "",
            "children": [
                {"role": HEADING, "name": "Block 0"},
                {"role": OPTION, "name": "Town 001"},
                {"role": OPTION, "name": "Town 002"},
            ],
        });
        let children: Vec<Value> = [rows].into_iter().chain(pinned).collect();
        json!({"role": "list-box", "children": children})
    }

    #[test]
    fn a_heading_whose_only_option_reads_as_the_pinned_highlight_heads_the_ungrouped_rows() {
        let options = [
            town("Town 000", Some("Block 0")),
            town("Town 001", None),
            town("Town 002", None),
        ];
        let pinned = json!({"role": OPTION, "name": "Town 000"});
        let list = virtual_rows_and(Some(pinned));
        assert!(group_rows(&list, &options, Headers::Headings).is_ok());
        let list = virtual_rows_and(None);
        assert_eq!(
            group_rows(&list, &options, Headers::Headings).map_err(|broken| broken.0),
            Err("the heading \"Block 0\" heads Town 001: its group".into()),
            "with Town 000 read nowhere, Block 0 heads no option of its group"
        );
    }
}
