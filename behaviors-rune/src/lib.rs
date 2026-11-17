//! Binds `behaviors` to Rune core `El`, in two modes.
//!
//! - [`VirtualListbox`]: one focus stop over `virtual_rows`; `behaviors` owns every key and the
//!   active row shows as `active_descendant`. For any length, and the only mode with
//!   multi-selection.
//! - Every handler is registered for the app's root state `S`, which Rune requires; the
//!   adapter reaches its own state through a [`Lens`]. `view` takes the view's `Cx<S>`, which
//!   pins `S` to the root at compile time.
//!
//! Rune has no setters for `controls`, `haspopup`, `orientation`, `multiselectable`,
//! `required` or `owns`, so this adapter emits none of them.

mod keys;
mod lens;
mod row;
mod r#virtual;

pub use lens::Lens;
pub use row::RowView;
pub use r#virtual::{InvalidRowHeight, RowHeight, VirtualListbox};
