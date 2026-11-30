/// Whether a widget says "Expanded" and "Collapsed" when the user turns a section, unless the
/// app says otherwise: on macOS only, whose AccessKit adapter exposes no expanded state.
/// Elsewhere the state itself is read.
pub(crate) const SAID_BY_DEFAULT: bool = cfg!(target_os = "macos");

pub(crate) fn words(expanded: bool) -> &'static str {
    if expanded { "Expanded" } else { "Collapsed" }
}
