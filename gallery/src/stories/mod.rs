//! One story per widget family, in the order the playground lists them.

mod select;
mod tabs;

use crate::story::Entry;

/// Every story, in the playground's order.
pub fn all() -> Vec<&'static dyn Entry> {
    vec![&tabs::DEF, &select::DEF]
}
