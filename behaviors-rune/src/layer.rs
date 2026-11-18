use std::fmt;
use std::rc::Rc;

use behaviors::overlay::{Escaped, Overlays, PopupId, Within};
use rune::{El, Key, KeyEvent, Tx, el};

use crate::keys;
use crate::popup;

/// Where the app keeps its window's [`Overlays`]: two paths into the root state, as a
/// [`Lens`](crate::Lens) is. Build it with [`window!`](crate::window!), once per app, and hand
/// it to [`Layer::new`] and to each popup widget.
pub struct Window<S> {
    pub(crate) read: for<'a> fn(&'a S) -> &'a Overlays,
    pub(crate) write: for<'a> fn(&'a mut S) -> &'a mut Overlays,
}

impl<S> Clone for Window<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Window<S> {}

/// `window!(App => overlays)`: a [`Window`] over the field `overlays` of `App`.
#[macro_export]
macro_rules! window {
    ($S:ty => $($field:ident).+) => {
        $crate::Window::<$S>::new(|s: &$S| &s.$($field).+, |s: &mut $S| &mut s.$($field).+)
    };
}

impl<S: 'static> Window<S> {
    /// Prefer [`window!`](crate::window!).
    pub const fn new(
        read: for<'a> fn(&'a S) -> &'a Overlays,
        write: for<'a> fn(&'a mut S) -> &'a mut Overlays,
    ) -> Self {
        Window { read, write }
    }

    /// Call from the app's one `poll` (Rune allows one), every frame. It closes non-modal
    /// popups that focus left, runs a flow popover's Tab edges and the tooltips' focus rule
    /// and timers, and re-arms `wake_at` for the next timer. Returns whether state changed.
    ///
    /// An app with another library poll must run both every frame:
    /// `let a = list.poll(s, now, tx); let b = WINDOW.poll(s, now, tx); a | b`, never `a || b`,
    /// which skips this one whenever the first reports a change.
    ///
    /// A frame that skips it is caught. Any popup or tooltip input arriving in that frame
    /// marks the window, and the next [`Layer::mount`] returns [`LayerError::PollMissing`]
    /// (debug builds panic there).
    pub fn poll(self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let ring = tx.focus_visible();
        let polled = (self.write)(s).poll(now, keys::focus_at(tx.focused()), ring);
        popup::carry_polled(tx, polled)
    }

    /// For the app's `rt.on_key`, the only key handler Rune runs when nothing is focused:
    /// Escape closes the topmost page-level tooltip or non-modal popup. Returns whether it
    /// took the key.
    pub fn on_key(self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        escape_at(self, Within::PAGE, s, ev, tx) == EscapeAt::ClosedAbove
    }
}

/// What a key did at a level before the level's own popup saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EscapeAt {
    /// Escape closed a tooltip or a popup open above the level: the key is taken.
    ClosedAbove,
    /// Not Escape, or the level's own popup is on top: the key is the level's.
    LeftToLevel,
}

pub(crate) fn escape_at<S: 'static>(
    window: Window<S>,
    from: Within,
    s: &mut S,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> EscapeAt {
    if ev.key != Key::Escape {
        return EscapeAt::LeftToLevel;
    }
    match (window.write)(s).escape(from, tx.clock()) {
        Escaped::Closed(closed) => {
            popup::carry_closed(tx, &closed);
            EscapeAt::ClosedAbove
        }
        Escaped::Own | Escaped::Nothing => EscapeAt::LeftToLevel,
    }
}

/// One modal opened from a level, then everything that modal's own level mounts.
struct ModalChain(Vec<El>);

impl ModalChain {
    fn level<S>(modal: El, inner: Layer<S>) -> (Self, Vec<LayerError>) {
        let mut chain = vec![modal];
        chain.extend(inner.nonmodal);
        chain.extend(inner.modal.into_iter().flat_map(|inner| inner.0));
        (ModalChain(chain), inner.errors)
    }
}

type OnWindowFocus<S> = Rc<dyn Fn(&mut S, bool, &mut Tx)>;
type OnKey<S> = Rc<dyn Fn(&mut S, &KeyEvent, &mut Tx) -> bool>;

/// One level of the window's overlays while the view builds it: the page, or the content of
/// one open popup. Rune has no portals, so tree order is the only lever. An overlay is
/// positioned only after its anchor, the last modal in tree order is the active one, and
/// everything after it joins its trap. [`Layer::mount`] emits
///
/// ```text
/// root ─┬─ page
///       ├─ page-level non-modal popups, each followed by its own non-modal children
///       ├─ modal 0 (a Dialog)
///       ├─ its non-modal popups (a Popover, a Tooltip)
///       ├─ modal 1 (a Select opened in the Dialog)
///       └─ …
/// ```
///
/// A popup widget's `view` takes the level its trigger is built in and pushes its popup there,
/// only while open. A container popup builds its content with a child level, handed to the
/// content closure. The outer level is borrowed for that call, so a widget built inside can
/// only reach the inner one: nesting follows the code that builds it.
pub struct Layer<S> {
    window: Window<S>,
    within: Within,
    nonmodal: Vec<El>,
    modal: Option<ModalChain>,
    errors: Vec<LayerError>,
    window_focus: Option<OnWindowFocus<S>>,
    on_key: Option<OnKey<S>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerError {
    /// A popup or tooltip input arrived in a frame whose [`Window::poll`] never ran: the app's
    /// `poll` doesn't call it, so popovers never close on focus-out and tooltips never open.
    PollMissing,
    /// Two modals were opened from one level in one view. The window's `Overlays` never keeps
    /// both open, so a view that builds both read state from somewhere else.
    TwoModals { level: Option<&'static str> },
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayerError::PollMissing => write!(f, "the app's poll doesn't call Window::poll"),
            LayerError::TwoModals { level } => {
                write!(f, "two modals opened from {}", level.unwrap_or("the page"))
            }
        }
    }
}

impl std::error::Error for LayerError {}

impl LayerError {
    fn is_miswiring(&self) -> bool {
        match self {
            LayerError::PollMissing => true,
            LayerError::TwoModals { .. } => false,
        }
    }
}

impl<S: 'static> Layer<S> {
    /// The page level, for the view's root. `s` is the view's state.
    pub fn new(window: Window<S>, s: &S) -> Self {
        let mut layer = Layer::at(window, Within::PAGE);
        if (window.read)(s).poll_missing() {
            layer.errors.push(LayerError::PollMissing);
        }
        layer
    }

    /// This level, for a programmatic open from a handler the content builds.
    pub fn within(&self) -> Within {
        self.within
    }

    /// The window's overlays, for reading in the view.
    pub fn overlays<'s>(&self, s: &'s S) -> &'s Overlays {
        (self.window.read)(s)
    }

    /// A non-modal overlay the kit builds itself (a toast), at this level.
    pub fn overlay(&mut self, overlay: El) {
        self.nonmodal.push(overlay);
    }

    /// The app's own window-focus handler. Rune delivers window focus to the view's root only,
    /// which the layer owns. It runs after the layer's.
    pub fn on_window_focus(mut self, f: impl Fn(&mut S, bool, &mut Tx) + 'static) -> Self {
        self.window_focus = Some(Rc::new(f));
        self
    }

    /// The app's own root key handler. It runs when the layer leaves a key alone.
    pub fn on_key(mut self, f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static) -> Self {
        self.on_key = Some(Rc::new(f));
        self
    }

    /// The window's root, to return from the view: `page` filling the window, then every
    /// level's popups in the order above. The root closes the popups whose policy says so when
    /// the window loses focus, and takes Escape for page-level popups while focus is elsewhere
    /// on the page.
    pub fn mount(self, page: El) -> Result<El, LayerError> {
        if let Some(error) = self.errors.into_iter().next() {
            debug_assert!(!error.is_miswiring(), "{error}");
            return Err(error);
        }
        let window = self.window;
        let (app_focus, app_key) = (self.window_focus, self.on_key);
        Ok(el()
            .key("behaviors/root")
            .w_full()
            .h_full()
            .child(page.w_full().h_full())
            .children(self.nonmodal)
            .children(self.modal.map(|chain| chain.0).unwrap_or_default())
            .on_window_focus(move |s: &mut S, focused: bool, tx: &mut Tx| {
                if !focused {
                    let closed = (window.write)(s).window_blur(tx.clock());
                    popup::carry_closed(tx, &closed);
                }
                if let Some(f) = &app_focus {
                    f(s, focused, tx);
                }
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                escape_at(window, Within::PAGE, s, ev, tx) == EscapeAt::ClosedAbove
                    || app_key.as_ref().is_some_and(|f| f(s, ev, tx))
            }))
    }

    pub(crate) fn nest(&self, id: PopupId) -> Layer<S> {
        Layer::at(self.window, Within::popup(id))
    }

    pub(crate) fn push_modal(&mut self, modal: El, inner: Layer<S>) {
        let (chain, errors) = ModalChain::level(modal, inner);
        self.errors.extend(errors);
        if self.modal.is_some() {
            self.errors.push(LayerError::TwoModals {
                level: self.within.parent().map(|PopupId(scope)| scope),
            });
        }
        self.modal = Some(chain);
    }

    fn at(window: Window<S>, within: Within) -> Self {
        Layer {
            window,
            within,
            nonmodal: Vec::new(),
            modal: None,
            errors: Vec::new(),
            window_focus: None,
            on_key: None,
        }
    }
}
