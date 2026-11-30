//! One story per widget family, in the order the playground lists them.

mod combobox;
mod listbox;
mod menus;
mod overlays;
mod radio;
mod select;
mod slider;
mod splitter;
mod tabs;
mod tree;

use crate::story::Entry;

/// Every story, in the playground's order.
pub fn all() -> Vec<&'static dyn Entry> {
    vec![
        &tabs::DEF,
        &slider::DEF,
        &combobox::DEF,
        &select::DEF,
        &radio::RADIO_GROUP,
        &radio::SEGMENTED_CONTROL,
        &listbox::NATIVE,
        &listbox::VIRTUAL,
        &tree::DEF,
        &menus::MENU_BUTTON,
        &menus::CONTEXT_MENU,
        &overlays::DIALOG,
        &overlays::POPOVER,
        &overlays::TOOLTIP,
        &splitter::DEF,
    ]
}
