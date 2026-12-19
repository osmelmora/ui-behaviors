//! One story per widget family, in the order the playground lists them.

mod accordion;
mod area;
mod async_combobox;
mod autocomplete;
mod calendar;
mod carousel;
mod color_picker;
mod combobox;
mod command;
mod connect;
mod date_picker;
mod drawer;
mod field;
mod grid;
mod hover_card;
mod image_cropper;
mod inline_edit;
mod lasso;
mod listbox;
mod menubar;
mod menus;
mod moving;
mod navigation_menu;
mod number_input;
mod otp_input;
mod overlays;
mod pagination;
mod password_input;
mod radio;
mod reorder;
mod resize;
mod segments_input;
mod select;
mod slider;
mod spans;
mod spatial_focus;
mod splitter;
mod stick_to_bottom;
mod tabs;
mod toast;
mod toolbar;
mod transfer;
mod tree;
mod tree_reorder;
mod trigger_menu;
mod viewport;
mod waterfall;

use crate::story::Entry;

/// Every story, in the playground's order.
pub fn all() -> Vec<&'static dyn Entry> {
    vec![
        &tabs::DEF,
        &toolbar::DEF,
        &spatial_focus::DEF,
        &navigation_menu::DEF,
        &pagination::DEF,
        &slider::DEF,
        &number_input::DEF,
        &otp_input::DEF,
        &password_input::DEF,
        &segments_input::DATE,
        &segments_input::DATE_TIME,
        &segments_input::TIME,
        &field::DEF,
        &inline_edit::DEF,
        &combobox::DEF,
        &autocomplete::DEF,
        &async_combobox::DEF,
        &command::DEF,
        &trigger_menu::DEF,
        &select::DEF,
        &radio::RADIO_GROUP,
        &radio::SEGMENTED_CONTROL,
        &calendar::DEF,
        &date_picker::DEF,
        &color_picker::DEF,
        &listbox::NATIVE,
        &listbox::VIRTUAL,
        &tree::DEF,
        &waterfall::DEF,
        &grid::DEF,
        &reorder::DEF,
        &tree_reorder::DEF,
        &stick_to_bottom::DEF,
        &transfer::DEF,
        &menus::MENU_BUTTON,
        &menus::CONTEXT_MENU,
        &menubar::DEF,
        &overlays::DIALOG,
        &drawer::DEF,
        &overlays::POPOVER,
        &overlays::TOOLTIP,
        &hover_card::DEF,
        &toast::DEF,
        &splitter::DEF,
        &carousel::DEF,
        &moving::DEF,
        &resize::DEF,
        &image_cropper::DEF,
        &area::DEF,
        &lasso::DEF,
        &connect::DEF,
        &spans::DEF,
        &viewport::DEF,
        &accordion::ACCORDION,
        &accordion::COLLAPSIBLE,
    ]
}
