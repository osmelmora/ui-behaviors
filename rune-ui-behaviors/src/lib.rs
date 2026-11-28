//! - [`NativeListbox`]: every row mounted; Rune core's `listbox` focus group owns the keys,
//!   with its fixed rules (wrap, one-second type-select). None or single selection.
//! - [`VirtualListbox`]: one focus stop over `virtual_rows`; `ui-behaviors` owns every key and the
//!   active row shows as `active_descendant`. For any length, and the only mode with
//!   multi-selection.
//!
//! - [`Select`] and [`MenuButton`]: a trigger and, while open, a modal popup mounted through a
//!   [`Layer`]. `ui-behaviors` owns every key, on the trigger and in the popup. A menu's submenus
//!   open inside its modal, to any depth.
//! - [`ContextMenu`]: the same menu, opened from an area of the app's by a right-click, the
//!   Menu key or Shift+F10, at the pointer.
//! - [`Dialog`] (and its alert form) and [`Popover`]: popups that build their content with
//!   their own [`Layer`] level. Popups built in that content nest in it, mount in the order
//!   Rune needs, and close before it does.
//! - [`Combobox`]: a text field and, while open, a non-modal list beside it. Focus stays in the
//!   field, typing filters the list, and `ui-behaviors` owns every key but the editor's own. The
//!   app also runs [`Combobox::poll`] from its `poll`.
//! - [`Tooltip`]: a hint beside a trigger, on hover and keyboard focus. It goes on any
//!   element, and on a library widget's trigger through the widget's `.tooltip(..)`.
//! - [`Tabs`]: a strip of tabs and the selected tab's panel. Every tab is mounted and takes
//!   real focus; `ui-behaviors` owns every key, through a handler on each tab, in both activation
//!   modes. A page-level widget: it needs no [`Layer`], only the window's layout direction.
//! - [`Slider`]: a track and one or more thumbs, each thumb a Tab stop with real focus.
//!   `ui-behaviors` owns every key through a handler on each thumb; Rune's step handler carries
//!   only assistive technology's adjustments. A press on the track or a thumb drags. A
//!   page-level widget, like [`Tabs`].
//! - [`Tree`]: an outline of rows that expand and collapse, over `virtual_rows` for any size.
//!   One Tab stop with `active_descendant`, as in [`VirtualListbox`]; `ui-behaviors` owns every
//!   key, and a branch whose children load asks the app through [`Tree::on_load`]. A
//!   page-level widget, like [`Tabs`]; the app also runs [`Tree::poll`] from its `poll`.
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
//! Rune runs `poll` before a frame's input, and draws no frame after one unless asked. So what
//! the polls watch asks for the next frame when focus reaches or leaves it. Every library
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

#![warn(missing_docs)]

mod combobox;
mod context_menu;
mod dialog;
mod keys;
mod layer;
mod lens;
mod menu;
mod native;
mod popover;
mod popup;
mod row;
mod select;
mod slider;
mod tabs;
pub mod testing;
mod tooltip;
mod tree;
mod r#virtual;

pub use combobox::{Combobox, ComboboxParts, ComboboxState};
pub use context_menu::ContextMenu;
pub use dialog::Dialog;
pub use layer::{Layer, LayerError, PartKey, Poll, Window};
pub use lens::Lens;
pub use menu::{MenuButton, MenuItemView};
pub use native::{NativeListbox, NativeState};
pub use popover::Popover;
pub use popup::{Placement, TriggerView};
pub use row::RowView;
pub use select::Select;
pub use slider::{InvalidThumbSize, Slider, SliderState, ThumbSize, ThumbView};
pub use tabs::{Panel, TabView, Tabs, TabsParts};
pub use tooltip::Tooltip;
pub use tree::{Tree, TreeRowView, TreeState};
pub use r#virtual::{InvalidRowHeight, RowHeight, VirtualListbox, VirtualState};
