//! - [`NativeListbox`]: every row mounted; Rune core's `listbox` focus group owns the keys,
//!   with its fixed rules (wrap, one-second type-select). None or single selection.
//! - [`VirtualListbox`]: one focus stop over `virtual_rows`; `behaviors` owns every key and the
//!   active row shows as `active_descendant`. For any length, and the only mode with
//!   multi-selection.
//!
//! Every handler is registered for the app's root state `S`, which Rune requires; the adapter
//! reaches its own state through a [`Lens`]. `view` takes the view's `Cx<S>`, which pins `S` to
//! the root at compile time.
//!
//! Rune has no setters for `controls`, `haspopup`, `orientation`, `multiselectable`,
//! `required` or `owns`, so this adapter emits none of them.

mod keys;
mod lens;
mod native;
mod row;
pub mod testing;
mod r#virtual;

pub use lens::Lens;
pub use native::{NativeListbox, NativeState};
pub use row::RowView;
pub use r#virtual::{InvalidRowHeight, RowHeight, VirtualListbox, VirtualState};
