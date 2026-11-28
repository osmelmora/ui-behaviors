//! The app owns its rows ([`Collection`]); a widget stores only keys and re-reads the rows on
//! every call, so data can change between calls with no notification. The one label a widget
//! keeps is a combobox's chosen option's. Time comes in with each input as seconds on the
//! renderer's clock.

#![warn(missing_docs)]

mod collection;
pub mod combobox;
mod effects;
mod input;
mod listbox;
pub mod menu;
mod menu_tree;
pub mod overlay;
pub mod popup;
mod roving;
pub mod safe_area;
pub mod select;
mod selection;
pub mod slider;
pub mod tabs;
pub mod tooltip;
pub mod tree;
mod typeahead;

pub use collection::{Collection, CollectionError, Item, audit};
pub use combobox::Combobox;
pub use effects::{Announcement, Effect, ListTarget};
pub use input::{Direction, KeyName, KeyPress, LayoutDirection, Mods, Navigation};
pub use listbox::{Changes, Edge, Input, Listbox, Outcome};
pub use menu::{Menu, MenuCollection, MenuItem};
pub use overlay::{Overlays, PopupId, Within};
pub use roving::{Orientation, Step};
pub use select::Select;
pub use selection::{ActivationSelection, NavigationSelection, RangeMode};
pub use slider::Slider;
pub use tabs::Tabs;
pub use tree::{Outline, Tree};
pub use typeahead::{TypeaheadPolicy, search};
