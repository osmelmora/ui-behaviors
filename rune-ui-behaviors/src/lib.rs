//! - [`NativeListbox`]: every row mounted; Rune core's `listbox` focus group owns the keys,
//!   with its fixed rules (wrap, one-second type-select). None or single selection.
//! - [`VirtualListbox`]: one focus stop over `virtual_rows`; `ui-behaviors` owns every key and the
//!   active row shows as `active_descendant`. For any length, and the only mode with
//!   multi-selection. The rows share one height: a plain list whose rows have their own
//!   heights uses Rune's `El::virtual_rows` with `virtual_row_heights`.
//!
//! - [`Select`] and [`MenuButton`]: a trigger and, while open, a modal popup mounted through a
//!   [`Layer`]. `ui-behaviors` owns every key, on the trigger and in the popup. A menu's submenus
//!   open inside its modal, to any depth.
//! - [`ContextMenu`]: the same menu, opened from an area of the app's by a right-click, the
//!   Menu key or Shift+F10, at the pointer.
//! - [`Menubar`]: a row of items with one Tab stop, each opening the same menu below it.
//! - [`Dialog`] (and its alert form), [`AppDialog`] and [`Popover`]: popups that build their content with
//!   their own [`Layer`] level. Popups built in that content nest in it, mount in the order
//!   Rune needs, and close before it does.
//! - [`Drawer`]: a dialog against an edge of the window that rests on snap points and follows
//!   a drag, which can dismiss it. Its handle moves it between snap points by key and press.
//! - [`Combobox`]: a text field and, while open, a non-modal list beside it. Focus stays in the
//!   field, typing filters the list, and `ui-behaviors` owns every key but the editor's own. The
//!   app also runs [`Combobox::poll`] from its `poll`.
//! - [`Command`] and [`CommandPalette`]: a search field over an always-open list of commands, on
//!   the page or in a dialog that a window-level shortcut opens.
//! - [`TriggerMenu`]: suggestions at the caret of a text field after a trigger such as `@` or
//!   `/`, in a non-modal list. Focus stays in the field, and each write is one undo step. The
//!   app also runs [`TriggerMenu::poll`] from its `poll`.
//! - [`Tooltip`]: a hint beside a trigger, on hover and keyboard focus. It goes on any
//!   element, and on a library widget's trigger through the widget's `.tooltip(..)`.
//! - [`HoverCard`]: a preview beside a trigger, such as a link, that the pointer or keyboard
//!   focus resting on the trigger opens. Tab reaches its content, and several triggers can
//!   share one card.
//! - [`NavigationMenu`]: a site's navigation, a bar of links and triggers whose panels of links
//!   the pointer or a press opens, one at a time.
//! - [`Tabs`]: a strip of tabs and the selected tab's panel. Every tab is mounted and takes
//!   real focus; `ui-behaviors` owns every key, through a handler on each tab, in both activation
//!   modes. A page-level widget: it needs no [`Layer`], only the window's layout direction.
//! - [`Pagination`]: a list of page numbers with gaps, and First, Previous, Next and Last, as
//!   buttons or links. It keeps no state: the app holds its page number. A page-level widget.
//! - [`Slider`]: a track and one or more thumbs, each thumb a Tab stop with real focus.
//!   `ui-behaviors` owns every key through a handler on each thumb; Rune's step handler carries
//!   only assistive technology's adjustments. A press on the track or a thumb drags. A
//!   page-level widget, like [`Tabs`].
//! - [`Splitter`]: the app's panels in a row or a column, with a handle between each two that a
//!   drag, the keys or assistive technology moves. Each handle is a Tab stop with real focus,
//!   and Enter collapses and restores a collapsible panel. A page-level widget, like [`Tabs`].
//! - [`Tree`]: an outline of rows that expand and collapse, over `virtual_rows` for any size.
//!   One Tab stop with `active_descendant`, as in [`VirtualListbox`]; `ui-behaviors` owns every
//!   key, and a branch whose children load asks the app through [`Tree::on_load`]. A
//!   page-level widget, like [`Tabs`]; the app also runs [`Tree::poll`] from its `poll`.
//! - [`Accordion`]: headers that expand and collapse their panels. One section is a collapsible.
//! - [`Toolbar`]: controls with one Tab stop, each taking real focus. A page-level widget.
//! - [`SpatialFocus`]: the app's own controls, placed anywhere, behind one Tab stop, where an
//!   arrow goes to the nearest one on screen. A page-level widget.
//! - [`RadioGroup`]: radios behind one Tab stop, each taking real focus, and a segmented control
//!   drawn as segments. `ui-behaviors` owns the arrows and Space. A page-level widget.
//! - [`Calendar`]: a grid of days per month shown, each day taking real focus behind one Tab
//!   stop. `ui-behaviors` owns every key through a handler on each day, and the months turn
//!   by keys, Previous and Next, and presses. One date, several, or a range. A page-level
//!   widget, like [`Tabs`].
//! - [`Carousel`]: slides a page at a time, scrolled and snapped by Rune. A swipe, a wheel,
//!   Previous and Next, one indicator per page and the arrows turn the page, and a screen reader
//!   finds only the slides of the page shown. It can also turn by itself, and pauses for whoever
//!   is reading it. A page-level widget.
//! - [`DatePicker`]: a text field, or two for a range, where a user types a date, and a trigger
//!   that opens a [`Calendar`] in a [`Popover`]. Enter and focus leaving a field commit its
//!   text, Alt+Down opens the calendar, and focus opens on its selected day. A page-level widget.
//! - [`OtpInput`]: a one-time code drawn as slots, over one invisible text field that a screen
//!   reader hears as one field. `ui-behaviors` reads every edit and paste whole, and owns the
//!   arrows, Home and End. A page-level widget.
//! - [`PasswordInput`]: a password field and a button that shows the password with the caret kept,
//!   a warning while Caps Lock is on, and the hint that tells a password manager a current
//!   password from a new one. A screen reader never reads a shown password. A page-level widget.
//! - [`DateInput`], [`TimeInput`] and [`DateTimeInput`]: a date, a time or both, typed in segments
//!   that a screen reader hears as spin buttons. Each segment is a text field and a Tab stop, and
//!   `ui-behaviors` reads every edit and paste and owns the keys. They are one
//!   [`SegmentsInput`]. A page-level widget.
//! - [`Form`] and [`Field`]: a label, a hint and an error for any control, errors that wait for a
//!   submit, and focus on the first field in error after a refused one.
//! - [`InlineEdit`]: a value edited where it's shown, on any element of the app's. Enter, F2, a
//!   typed character or a double click puts a text field in its place, and Enter, Tab or leaving
//!   the field saves. A page-level widget.
//! - [`Grid`]: a data grid of cells in rows, every cell mounted. One Tab stop with
//!   `active_descendant`, as in [`Tree`]; `ui-behaviors` owns every key. A pointer drag selects
//!   a rectangle of cells. Copy, cut, paste and Delete work on the cells once the app turns them
//!   on, as tab-separated text, and Enter, F2 or a typed character edits a cell in place through
//!   an [`InlineEdit`]. A page-level widget, like [`Tabs`].
//! - [`Reorder`]: a list whose items a handle moves, by the keys and by a pointer drag.
//! - [`TreeReorder`]: a tree whose items a handle moves before, after or into other items, by
//!   the keys and by a pointer drag.
//! - [`StickToBottom`]: a log that follows its content's end until the reader scrolls up.
//! - [`Transfer`]: lists a handle moves items between, alone or in a group, by the keys and by a
//!   pointer drag.
//! - [`Move`]: items on a board that a pointer drag and Alt with the arrows move in two dimensions.
//! - [`Resize`]: boxes whose edges and corners a pointer drag and the arrows on a handle resize.
//! - [`Area`]: a value in two dimensions that a press, a drag or the keys pick on a surface.
//! - [`Lasso`]: a surface where a pointer draws a rectangle that selects the items it touches.
//! - [`Spans`]: ranges on tracks that a pointer drag draws, moves and resizes, and the arrows move.
//! - [`Connect`]: ports on a board that a drag, a press on each, or a press and the arrows join
//!   with a line.
//! - [`Viewport`]: a pane onto a larger canvas that the user pans and zooms, and that brings an
//!   item into view when keyboard focus reaches it.
//!
//! # A color picker
//!
//! There is no color picker widget. An app builds one from [`Area`], [`Slider`] and
//! [`NumberInput`] over [`ui_behaviors::ColorPicker`], with Rune's own text field and radios.
//! [`ui_behaviors::color_picker`] says which part takes what, and how to keep them on one color.
//!
//! # Group headers and separators
//!
//! A row whose [`Collection::row_kind`](ui_behaviors::Collection::row_kind) is a group header
//! names the options after it, up to the next header or separator. [`NativeListbox`],
//! [`VirtualListbox`], [`Select`] and [`Combobox`] read them alike:
//!
//! - A list that mounts every row puts a header's options in a `group` named by the header's
//!   label, as vercel's lists and the APG's grouped listbox do. A header with no option after
//!   it opens no group, since an APG group holds its options: it is drawn and never read. A
//!   list that builds only the rows near its view, a [`VirtualListbox`] or a
//!   [`Combobox::virtual_rows`], reads the header as a `heading` before its options instead.
//!   The kit draws the `group` box with [`NativeListbox::group`], [`Select::group`] and
//!   [`Combobox::group`]. A gap on the list's own box doesn't reach inside a group.
//! - A separator is drawn and never read.
//! - Neither takes focus or the highlight, typeahead and the arrows pass over both, neither is
//!   ever selected, and a press on one is a press on the list's padding.
//! - Each option reads its place among the options and their count, as in "3 of 8", across
//!   groups. A header or a separator takes no place.
//! - A [`Combobox`] that filters lists a header while an option of its group is listed. A
//!   fuzzy filter ranks the options within their groups, and the groups by their best option,
//!   as vercel's `rankData` does ([`Filter::Fuzzy`]).
//!
//! Where this differs from vercel:
//!
//! - Vercel names a group by its label element, which stays in the page as text too. Here the
//!   header's words are the group's name and nothing else, so a reader says them once.
//! - Vercel's virtualized lists nest a group's options in the group. A row of `virtual_rows`
//!   can't hold other rows, so here the header is a `heading`, as in Rune's own virtual lists,
//!   and an option in no group after a group reads under that group's heading. A virtual
//!   [`Combobox`] reads its highlighted option from a copy after the rows, so in reading order
//!   that option leaves its group's heading too.
//! - Vercel gives an option its place only in a virtualized list and leaves a mounted one to
//!   the browser. Here every option carries it, counted as vercel's `positionAttrs` counts.
//! - A combobox's filter follows vercel's rule for data rows ([`Filter`]): vercel also hides a
//!   separator written as markup whenever the list filters, and a [`Collection`] has no markup.
//! - Once a fuzzy filter's ranking moves anything, the options in no group list before every
//!   group. Vercel ranks them among the groups. A list here ends a group only at a separator or
//!   the next header, and the ranking drops the separators, so an option listed after a group
//!   would read as one of its options.
//!
//! [`Filter`]: ui_behaviors::combobox::Filter
//! [`Filter::Fuzzy`]: ui_behaviors::combobox::Filter::Fuzzy
//! [`Collection`]: ui_behaviors::Collection
//!
//! Every popup's open phase lives in the app's [`ui_behaviors::Overlays`], one per window, reached
//! through a [`Window`]. The app returns [`Layer::mount`] as its view root and calls
//! [`Window::poll`] from its one `poll`, or [`Window::poll_with`] when it has other polls to
//! run. Forgetting the second is reported by the first.
//!
//! Every handler is registered for the app's root state `S`, which Rune requires; the adapter
//! reaches its own state through a [`Lens`]. `view` takes the view's `Cx<S>`, which pins `S` to
//! the root at compile time.
//!
//! Rune runs `poll` before a frame's input, and again after its handlers, before the focus they
//! asked for lands. The library's polls judge each frame once, at its start, and Rune draws no
//! frame after one unless asked. So what the polls watch asks for the next frame when focus
//! reaches or leaves it. Every library
//! trigger, a popover's surface and edge stops, and a combobox's field take the adapter's
//! focus-within callback, and a virtual listbox's and a tree's host take their focus callback.
//! One the app set on them is replaced.
//!
//! Every trigger says what kind of popup it opens and, while it shows, which element. A menu
//! row that opens a submenu owns it, a selected tab controls its panel, a tab list and a slider
//! thumb say their orientation, and a listbox or tree in multiple selection says it is
//! multiselectable. A combobox's field is the `combobox`, and says it completes from the list,
//! and inline too when it does. An open menu or listbox modal keeps its trigger in the
//! accessibility tree, readable but inert, and the dialog around it. An open dialog leaves only itself, so a
//! dialog's trigger and its state read only while the dialog is closed.
//!
//! # Scrolling while dragging
//!
//! A pointer drag held near the edge of a scroll area can scroll it, to reach what is out of
//! view. Rune does the scrolling, and the app turns it on for each area with
//! [`El::scroll_drag_auto_scroll`](rune::El::scroll_drag_auto_scroll). [`Reorder`],
//! [`TreeReorder`], [`Transfer`], [`Move`], [`Resize`], [`Area`], [`Lasso`], [`Spans`] and
//! [`Grid`] follow the content that scrolls under a still pointer, and a release lands where the
//! pointer is.
//!
//! Turn it on while the widget's own model has a pointer drag, as the example does, and not for
//! good. Rune counts every held press, so an area that always has it on also scrolls under a
//! click that shakes near its edge and under a slider's drag. For [`Reorder`], [`TreeReorder`]
//! and [`Transfer`] that is `moving(..)` with
//! [`Moving::pointer`](ui_behaviors::reorder::Moving::pointer) set. For [`Move`], [`Resize`],
//! [`Lasso`] and [`Spans`] it is `draft(..)`, for [`Area`]
//! [`drag_id()`](ui_behaviors::Area::drag_id), and for [`Grid`]
//! [`dragging()`](ui_behaviors::Grid::dragging).
//!
//! ```
//! use rune_ui_behaviors::rune::{
//!     Cx, DragAutoScroll, El, Env, Runtime, ScrollSpec, Tx, col, row, text,
//! };
//! use rune_ui_behaviors::ui_behaviors::{self, Item, LayoutDirection, reorder::Layout};
//! use rune_ui_behaviors::{Reorder, ReorderState, lens};
//!
//! struct Track(usize, String);
//!
//! impl Item for Track {
//!     type Key = usize;
//!     fn key(&self) -> usize {
//!         self.0
//!     }
//!     fn label(&self) -> &str {
//!         &self.1
//!     }
//! }
//!
//! struct App {
//!     tracks: Vec<Track>,
//!     order: ReorderState<usize>,
//! }
//!
//! fn view(s: &App, cx: &mut Cx<App>) -> El {
//!     let list = Reorder::new("tracks", lens!(App => tracks, order))
//!         .item(|_, item, handle| {
//!             row().h(40.0).gap(8.0).child(handle).child(text(item.label.to_string()))
//!         })
//!         .on_reorder(|s: &mut App, order, _, _: &mut Tx| {
//!             s.tracks.sort_by_key(|t| order.iter().position(|key| *key == t.0));
//!             true
//!         })
//!         .view(s, cx, "Playlist", LayoutDirection::LeftToRight);
//!     let dragging = s.order.model().moving(&s.tracks).is_some_and(|m| m.pointer);
//!     col()
//!         .h(200.0)
//!         .scroll(ScrollSpec::default())
//!         .scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(dragging))
//!         .child(list)
//! }
//!
//! let app = App {
//!     tracks: (0..20).map(|n| Track(n, format!("Track {n}"))).collect(),
//!     order: ReorderState::new(ui_behaviors::Reorder::new(Layout::Vertical)),
//! };
//! let mut rt = Runtime::new(app, view, (300.0, 200.0), Env::default());
//! rt.frame(0.0);
//! let handle = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("tracks/handle/0"));
//! let [x, y, ..] = handle.unwrap().rect;
//! rt.pointer_down(x + 5.0, y + 5.0);
//! for y in [100.0, 190.0, 191.0] {
//!     rt.pointer_move(x + 5.0, y);
//!     rt.frame(1.0 / 60.0);
//! }
//! for _ in 0..180 {
//!     rt.frame(1.0 / 60.0); // the pointer holds still near the bottom
//! }
//! rt.pointer_up(x + 5.0, 191.0);
//! rt.frame(1.0 / 60.0);
//! assert_eq!(rt.state.tracks.last().unwrap().0, 0);
//! ```
//!
//! - [`DragAutoScroll`](rune::DragAutoScroll) sets how deep the zone along each edge is and how
//!   fast the area scrolls. By default the zone is 48 points, or a third of a shorter area, and
//!   the speed grows with the square of how deep the pointer is in it, up to 900 points a second.
//! - The scroll area is an element around the widget, or the list, tree, row of lists, board or
//!   boxes' area the widget's view gives. Each list of a [`Transfer`] can be one too, in
//!   [`Transfer::list`], and a [`Grid`]'s `host`. An [`Area`]'s surface, a [`Lasso`]'s and all of
//!   a [`Spans`]'s tracks go inside one scroll area instead, since they read the pointer from the
//!   element pressed, which its own scroll doesn't move.
//! - The scrolling stops when the pointer leaves the zone or the area, at the content's end, on
//!   the release and on Escape. Outside the area the drag goes on, and back at its edge the area
//!   scrolls again.
//! - A drag picked up inside the zone scrolls from the pointer's next move, since the view turns
//!   the area on after the move that picked the item up.
//! - A wheel during a drag also scrolls the area, and a [`Move`] or a [`Resize`] is back under the
//!   pointer at the pointer's next move. A release with no move between leaves it where the wheel
//!   took it.
//! - While the area scrolls, what an [`Area`], a [`Lasso`], a [`Spans`] or a [`Grid`] draws is up
//!   to a frame behind the pointer, 15 points at full speed and 60 frames a second. It catches up
//!   when the scrolling stops.
//! - The area draws at its own size. Under a scale other than 1, Rune gives how far it scrolled
//!   unscaled, so a [`Move`] or a [`Resize`] leaves the pointer as the content scrolls. A scaled
//!   board inside the area is followed.
//!
//! Where this differs from vercel's `createAutoScroll`:
//!
//! - It is off until the app turns it on, for each area. Vercel's cell range scrolls in every
//!   drag. Its transfer and spans do too, and its reorder and tree reorder in a drag with a
//!   `preview`, unless the app opts out. They scroll the nearest area under the pointer that can,
//!   else the page. Its move, resize, area and lasso scroll nothing.
//! - Vercel keeps scrolling an area at full speed while the pointer is past its edge. Rune stops.
//! - Vercel's speed grows evenly to 18 points a frame.
//! - Vercel's `inset` starts the zone past what covers the area's edge, such as a sticky header.
//!   Rune has no such option. Make the zone deeper by the header's height with
//!   [`DragAutoScroll::edge_zone`](rune::DragAutoScroll::edge_zone), which deepens it at the
//!   other edge too.
//!
//! # Example
//!
//! Tabs over the app's sections, driven headless as an app's own test drives them. Tab focuses
//! the first tab, and Right moves to the next and selects it, since tabs follow focus unless
//! told otherwise.
//!
//! ```
//! use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col, text};
//! use rune_ui_behaviors::ui_behaviors::{self, Item, LayoutDirection};
//! use rune_ui_behaviors::{Panel, Tabs, lens};
//!
//! struct Section(&'static str);
//!
//! impl Item for Section {
//!     type Key = &'static str;
//!     fn key(&self) -> &'static str {
//!         self.0
//!     }
//!     fn label(&self) -> &str {
//!         self.0
//!     }
//! }
//!
//! struct App {
//!     sections: Vec<Section>,
//!     tabs: ui_behaviors::Tabs<&'static str>,
//! }
//!
//! fn tabs() -> Tabs<App, Vec<Section>> {
//!     Tabs::new("sections", lens!(App => sections, tabs))
//!         .tab(|_, tab| text(tab.label.to_string()))
//! }
//!
//! fn view(s: &App, cx: &mut Cx<App>) -> El {
//!     let parts = tabs().view(s, cx, "Settings", LayoutDirection::LeftToRight, |section| {
//!         Panel::Static(text(format!("{section} settings")))
//!     });
//!     col().child(parts.list).children(parts.panel)
//! }
//!
//! let app = App {
//!     sections: vec![Section("General"), Section("Privacy")],
//!     tabs: ui_behaviors::Tabs::new(None),
//! };
//! let mut rt = Runtime::new(app, view, (480.0, 320.0), Env::default());
//! rt.frame(0.0);
//! for key in [Key::Tab, Key::Right] {
//!     rt.key(KeyEvent { key, mods: Mods::default() });
//!     rt.frame(1.0 / 60.0);
//! }
//! assert_eq!(rt.state.tabs.selected(&rt.state.sections), Some(1));
//! ```

#![warn(missing_docs)]

/// The Rune this crate builds on, at the revision it pins. Its types are the ones this crate's
/// signatures use.
pub use rune;
/// The renderer-neutral state machines this crate binds to Rune, whose types its signatures use.
pub use ui_behaviors;

mod accordion;
mod area;
mod calendar;
mod carousel;
mod combobox;
mod command;
mod connect;
mod context_menu;
mod date_picker;
mod dialog;
mod disclosure;
mod drawer;
mod field;
mod grid;
mod hover_card;
mod inline_edit;
mod js;
mod keys;
mod lasso;
mod layer;
mod lens;
mod menu;
mod menubar;
mod messages;
mod moving;
mod native;
mod navigation_menu;
mod number_input;
mod otp_input;
mod pagination;
mod password_input;
mod placed;
mod popover;
mod popup;
mod radio;
mod reorder;
mod resize;
mod row;
mod segments_input;
mod select;
mod slider;
mod spans;
mod spatial_focus;
mod splitter;
mod stick_to_bottom;
mod tabs;
pub mod testing;
mod toast;
mod toolbar;
mod tooltip;
mod transfer;
mod tree;
mod tree_reorder;
mod trigger_menu;
mod viewport;
mod r#virtual;

pub use accordion::{Accordion, SectionParts, SectionView};
pub use area::{Area, AreaState, AreaThumbView};
pub use calendar::{Calendar, CalendarParts, CalendarState, CalendarWords, StepButtonView};
pub use carousel::{
    Carousel, CarouselParts, CarouselState, CarouselWords, IndicatorView, PlayButtonView,
    RotationWords, SlideAlign, SlideView,
};
pub use combobox::{ChipView, Combobox, ComboboxParts, ComboboxState};
pub use command::{Command, CommandPalette, CommandParts, CommandRow, CommandState, Ran};
pub use connect::Connect;
pub use context_menu::ContextMenu;
pub use date_picker::{
    DatePicker, DatePickerParts, DatePickerPopup, DatePickerState, DatePickerWords, PresetView,
};
pub use dialog::{AppDialog, Dialog};
pub use drawer::{Drawer, DrawerState};
pub use field::{Field, Form};
pub use grid::{CellView, CellWrite, Grid, WriteReason};
pub use hover_card::HoverCard;
pub use inline_edit::{InlineEdit, InlineEditState};
pub use lasso::{Lasso, LassoItemView, LassoState};
pub use layer::{Layer, LayerError, PartKey, Poll, Window};
pub use lens::Lens;
pub use menu::{MenuButton, MenuItemView};
pub use menubar::{Menubar, MenubarItemView};
pub use moving::{Move, MoveItemView};
pub use native::{NativeListbox, NativeState};
pub use navigation_menu::{NavItem, NavItemView, NavLink, NavPanel, NavTrigger, NavigationMenu};
pub use number_input::{NumberInput, NumberInputParts, NumberInputState};
pub use otp_input::{OtpInput, OtpInputState, OtpSlotView};
pub use pagination::{PageStepView, PageView, Pagination};
pub use password_input::{PasswordInput, PasswordInputParts, PasswordInputState, PasswordKind};
pub use popover::Popover;
pub use popup::{Placement, TriggerView};
pub use radio::{RadioGroup, RadioView};
pub use reorder::{Reorder, ReorderItemView, ReorderState};
pub use resize::{Resize, ResizeBoxView, ResizeHandleView, ResizeState};
pub use row::RowView;
pub use segments_input::{
    DateInput, DateTimeInput, SegmentView, SegmentWords, SegmentsInput, SegmentsInputState,
    TimeInput,
};
pub use select::Select;
pub use slider::{InvalidThumbSize, Slider, SliderState, ThumbAlignment, ThumbSize, ThumbView};
pub use spans::{SpanEdgeView, SpanTrackView, SpanView, Spans};
pub use spatial_focus::SpatialFocus;
pub use splitter::{HandleView, Splitter, SplitterState};
pub use stick_to_bottom::{JumpView, StickToBottom, StickToBottomParts, StickToBottomState};
pub use tabs::{Panel, TabView, Tabs, TabsParts};
pub use toast::{RegionView, ToastButton, ToastParts, ToastView, Toaster, ToasterState};
pub use toolbar::{Toolbar, ToolbarRowView};
pub use tooltip::Tooltip;
pub use transfer::{Transfer, TransferItemView, TransferListView, TransferState};
pub use tree::{Tree, TreeRowView, TreeState};
pub use tree_reorder::{TreeReorder, TreeReorderRowView, TreeReorderState};
pub use trigger_menu::{TokenChange, TriggerMenu, TriggerMenuParts, TriggerMenuState};
pub use viewport::Viewport;
pub use r#virtual::{InvalidRowHeight, RowHeight, VirtualListbox, VirtualState};
