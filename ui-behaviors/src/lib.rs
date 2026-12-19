//! The app owns its rows ([`Collection`]); a widget stores only keys and re-reads the rows on
//! every call, so data can change between calls with no notification. The labels a widget
//! keeps are a combobox's chosen option's and the values' of a multiple select or combobox. Time
//! comes in with each input as seconds on the renderer's clock.
//!
//! # Example
//!
//! A listbox over the app's rows. The host turns its toolkit's key events into a [`KeyPress`],
//! hands them over with the rows as they are now, and draws the active and selected rows the
//! listbox then reports.
//!
//! ```
//! use std::num::NonZeroUsize;
//! use ui_behaviors::{Item, KeyName, KeyPress, Listbox, Mods};
//!
//! struct Fruit {
//!     name: &'static str,
//!     sold_out: bool,
//! }
//!
//! impl Item for Fruit {
//!     type Key = &'static str;
//!     fn key(&self) -> &'static str {
//!         self.name
//!     }
//!     fn label(&self) -> &str {
//!         self.name
//!     }
//!     fn disabled(&self) -> bool {
//!         self.sold_out
//!     }
//! }
//!
//! let rows = vec![
//!     Fruit { name: "Apple", sold_out: false },
//!     Fruit { name: "Apricot", sold_out: true },
//!     Fruit { name: "Banana", sold_out: false },
//! ];
//! // One selected row, which follows the active one.
//! let mut listbox = Listbox::single(true);
//! // How many rows Page Down moves by: what fits in the view.
//! let page = NonZeroUsize::new(10).unwrap();
//!
//! let down = KeyPress { key: KeyName::Down, mods: Mods::default(), repeat: false, now: 0.0 };
//! let outcome = listbox.on_key(&rows, &down, page);
//!
//! // The key was the listbox's, so the host stops it there.
//! assert!(outcome.handled);
//! // Down went from Apple past the sold-out Apricot.
//! assert_eq!(listbox.active(&rows), Some(2));
//! assert_eq!(listbox.selected(&rows), vec![2]);
//! ```

#![warn(missing_docs)]

pub mod accordion;
pub mod area;
pub mod async_options;
pub mod calendar;
pub mod carousel;
pub mod checkbox_group;
mod collection;
pub mod color;
pub mod color_picker;
pub mod combobox;
pub mod command;
pub mod connect;
pub mod crop;
mod cursor;
pub mod date;
pub mod date_picker;
pub mod drag;
pub mod drawer;
mod effects;
pub mod form;
pub mod fuzzy;
pub mod geometry;
pub mod grid;
mod hover;
pub mod hover_card;
pub mod inline_edit;
mod input;
pub mod input_history;
pub mod lasso;
pub mod listbox;
mod many;
pub mod menu;
mod menu_tree;
pub mod menubar;
pub mod moving;
mod nav;
pub mod navigation_menu;
pub mod number;
pub mod number_input;
pub mod otp;
pub mod overlay;
pub mod pagination;
pub mod popup;
pub mod radio;
pub mod reorder;
pub mod resize;
mod roving;
pub mod safe_area;
pub mod segments;
pub mod select;
mod selection;
pub mod slider;
pub mod spans;
pub mod spatial;
pub mod splitter;
pub mod stick_to_bottom;
pub mod tabs;
pub mod time;
pub mod time_axis;
pub mod toast;
mod token;
pub mod toolbar;
pub mod tooltip;
pub mod transfer;
pub mod tree;
pub mod tree_reorder;
pub mod trigger_menu;
pub mod tsv;
mod typeahead;
pub mod undo;
pub mod viewport;

pub use accordion::Accordion;
pub use area::Area;
pub use calendar::Calendar;
pub use carousel::Carousel;
pub use checkbox_group::CheckboxGroup;
pub use collection::{Collection, CollectionError, Item, RowKind, audit};
pub use color_picker::ColorPicker;
pub use combobox::Combobox;
pub use command::Command;
pub use connect::Connect;
pub use cursor::Cursor;
pub use date_picker::DatePicker;
pub use drag::{DragEnd, DragId, DragSession};
pub use effects::{Announcement, Effect, ListTarget};
pub use form::Form;
pub use geometry::{Point, Rect};
pub use grid::Grid;
pub use inline_edit::InlineEdit;
pub use input::{Direction, KeyName, KeyPress, KeyRelease, LayoutDirection, Mods, Navigation};
pub use lasso::Lasso;
pub use listbox::{Edge, Listbox};
pub use menu::{Menu, MenuCollection, MenuItem};
pub use menubar::Menubar;
pub use moving::Move;
pub use nav::Disabled;
pub use number_input::NumberInput;
pub use otp::Otp;
pub use overlay::{Overlays, PopupId, Within};
pub use pagination::PageRange;
pub use radio::RadioGroup;
pub use reorder::Reorder;
pub use resize::Resize;
pub use roving::{Orientation, Step};
pub use segments::Segments;
pub use select::Select;
pub use selection::{ActivationSelection, Coverage, NavigationSelection, RangeMode, Selection};
pub use selection::{Ordered, OutlineOrder, RangeOrder, RectangleError, Rectangular, StoredKeys};
pub use slider::Slider;
pub use spans::Spans;
pub use spatial::SpatialFocus;
pub use splitter::Splitter;
pub use stick_to_bottom::StickToBottom;
pub use tabs::Tabs;
pub use toast::Toaster;
pub use toolbar::Toolbar;
pub use transfer::Transfer;
pub use tree::{Outline, Tree};
pub use tree_reorder::TreeReorder;
pub use trigger_menu::TriggerMenu;
pub use typeahead::{TypeaheadPolicy, search};
pub use undo::UndoStack;
pub use viewport::Viewport;
