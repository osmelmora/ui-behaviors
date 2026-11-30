//! One story per widget family, in the order the playground lists them.

mod accordion;
mod combobox;
mod listbox;
mod menus;
mod overlays;
mod select;
mod slider;
mod splitter;
mod tabs;
mod toolbar;
mod tree;

use crate::story::Entry;

/// Every story, in the playground's order.
pub fn all() -> Vec<&'static dyn Entry> {
    vec![
        &tabs::DEF,
        &toolbar::DEF,
        &slider::DEF,
        &combobox::DEF,
        &select::DEF,
        &listbox::NATIVE,
        &listbox::VIRTUAL,
        &tree::DEF,
        &menus::MENU_BUTTON,
        &menus::CONTEXT_MENU,
        &overlays::DIALOG,
        &overlays::POPOVER,
        &overlays::TOOLTIP,
        &splitter::DEF,
        &accordion::ACCORDION,
        &accordion::COLLAPSIBLE,
    ]
}
