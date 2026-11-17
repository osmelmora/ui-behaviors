use behaviors::popup::{PopupKind, PopupPolicy, TabMode};

#[test]
fn presets_take_vercel_tab_modes() {
    let cases = [
        (PopupKind::Menu, TabMode::Close),
        (PopupKind::Select, TabMode::Close),
        (PopupKind::Combobox, TabMode::Native),
        (PopupKind::Popover, TabMode::Flow),
        (PopupKind::Dialog, TabMode::Trap),
        (PopupKind::Tooltip, TabMode::Native),
    ];
    for (kind, tab) in cases {
        assert_eq!(PopupPolicy::preset(kind).tab_mode(), tab, "{kind:?}");
    }
}
