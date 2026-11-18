use std::fmt;

use rune::{El, el};

/// The window's overlays, collected while the view builds the page, then mounted with it.
///
/// Rune has no portals, so an overlay must be a child of the root, after its anchor in tree
/// order (an earlier one isn't positioned), and a modal must come after every other overlay
/// (a later sibling escapes its trap). [`Layer::mount`] produces that order:
///
/// ```text
/// root ─┬─ page          every trigger (anchor) lives here
///       ├─ overlays…     in the order added
///       └─ modal         the one open popup
/// ```
///
/// A popup widget adds itself in its `view`, only while open, in the same call that builds its
/// trigger: a popup is never mounted without its anchor.
#[derive(Default)]
pub struct Layer {
    overlays: Vec<El>,
    modals: Vec<El>,
}

/// More than one popup widget was open in one view. Only the last modal in the tree would take
/// input, leaving the others open and inert, so the mount is refused: close one popup in the
/// change that opens another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultipleModals {
    pub count: usize,
}

impl fmt::Display for MultipleModals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} popups are open at once", self.count)
    }
}

impl std::error::Error for MultipleModals {}

impl Layer {
    pub fn new() -> Self {
        Layer::default()
    }

    /// A non-modal overlay the kit builds itself (a toast, say), anchored or not.
    pub fn overlay(&mut self, overlay: El) {
        self.overlays.push(overlay);
    }

    pub(crate) fn modal(&mut self, modal: El) {
        self.modals.push(modal);
    }

    /// The window's root: `page` filling the window, then the overlays, then the open popup.
    pub fn mount(self, page: El) -> Result<El, MultipleModals> {
        if self.modals.len() > 1 {
            return Err(MultipleModals {
                count: self.modals.len(),
            });
        }
        Ok(el()
            .key("behaviors/root")
            .w_full()
            .h_full()
            .child(page.w_full().h_full())
            .children(self.overlays)
            .children(self.modals))
    }
}
