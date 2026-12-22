use std::rc::Rc;

use rune::{Cx, El, HasPopup, Key, KeyEvent, Transition, Tx};
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{
    Change, CloseReason, InitialFocus, Input, Opener, OpeningKey, Popup, PopupKind, PopupPolicy,
};

use crate::keys::Keys;
use crate::layer::{self, EscapeAt, Layer, LayerError, OnKey, PartKey, Window};
use crate::popup::{self, RenderTrigger, ReturnTo, Spot, TriggerView};
use crate::tooltip::{self, Tooltip};

type Dismissible<S> = Rc<dyn Fn(&S) -> bool>;
type OnRefused<S> = Rc<dyn Fn(&mut S, CloseReason, &mut Tx)>;
type OnOpened<S> = Rc<dyn Fn(&mut S, &Popup, &mut Tx)>;

/// A modal dialog, or an alert dialog ([`Dialog::alert`]). Build it where needed. For a
/// shortcut or an app event with no trigger button, use [`Dialog::without_trigger`].
///
/// While open the dialog is a modal `dialog` (`alertdialog`) centered in the window unless
/// [`Dialog::align_top`] places it at the top. The dialog's own [`Layer`] marks its parts:
/// [`Layer::title`] names it (required), [`Layer::description`] describes it, and
/// [`Layer::field`] wraps each text field. Focus opens on an `autofocus` element, else the
/// first Tab stop, else the dialog itself. Tab is trapped. Escape closes it unless the app
/// says it isn't [`dismissible`](Dialog::dismissible) now, and focus returns to the trigger
/// by default. The trigger opens it on a press, Space or Return.
///
/// An outside press closes a dialog on press down, which is when Rune's modal sees it. A
/// press that starts inside and ends outside, as a text selection can, never closes it. An
/// outside press never closes an alert dialog.
///
/// Popups built in its content nest in it: a Select, another Dialog. Closing it closes them
/// first.
///
/// A text field placed in the content without [`Layer::field`] still works, with one
/// difference. Its Escape reaches the dialog through Rune's own dismissal, which clears focus
/// first. So a refused Escape leaves focus on the dialog's initial focus, not in the field.
/// While a popover or a tooltip is open inside the dialog, that Escape closes it and leaves
/// the dialog open, as an Escape the dialog hears does.
pub struct Dialog<S> {
    keys: Keys,
    window: Window<S>,
    kind: Kind,
    trigger: RenderTrigger<S>,
    surface: Rc<dyn Fn(&S) -> El>,
    top: Option<f32>,
    transition: Option<Transition>,
    tooltip: Option<Tooltip<S>>,
    dismissible: Option<Dismissible<S>>,
    refused: Option<OnRefused<S>>,
    opened: Option<OnOpened<S>>,
    restores_focus: bool,
}

#[derive(Clone, Copy)]
enum Kind {
    Dialog,
    Alert { cancel: PartKey },
    Drawer { modal: bool },
}

pub(crate) struct Surface<S> {
    pub(crate) el: El,
    pub(crate) level: Layer<S>,
}

impl<S: 'static> Dialog<S> {
    /// `scope` keys the trigger and prefixes the dialog's keys; unique in the window.
    pub fn new(scope: &'static str, window: Window<S>) -> Self {
        Dialog::of(scope, window, Kind::Dialog)
    }

    /// An alert dialog: role `alertdialog`, never closed by an outside press, opening on its
    /// least destructive action. That is the part named `cancel`, which the content marks
    /// with [`Layer::cancel`]. Focus opens there whatever else the content marks `autofocus`.
    pub fn alert(scope: &'static str, window: Window<S>, cancel: PartKey) -> Self {
        Dialog::of(scope, window, Kind::Alert { cancel })
    }

    /// The kit's trigger. Default: the name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's dialog box (fill, padding, width); the content goes inside it.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// Place the dialog at the top of the window, horizontally centered, with `inset`
    /// points above it. Without this the dialog is centered on both axes.
    pub fn align_top(mut self, inset: f32) -> Self {
        self.top = Some(inset.max(0.0));
        self
    }

    /// Let Rune return focus to the control that held it before the dialog opened.
    /// Useful when a shortcut can open the same dialog as a trigger button.
    pub fn returns_focus_where_it_was(mut self) -> Self {
        self.restores_focus = true;
        self
    }

    /// Let the app open and close this dialog without rendering a trigger button.
    /// Closing it restores the previous focus, as in [`Dialog::returns_focus_where_it_was`].
    pub fn without_trigger(self) -> AppDialog<S> {
        AppDialog(self.returns_focus_where_it_was())
    }

    /// The dialog's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Whether the user may dismiss it now (Escape, an outside press), read from the app's
    /// state at each attempt. Default: always.
    pub fn dismissible(mut self, dismissible: impl Fn(&S) -> bool + 'static) -> Self {
        self.dismissible = Some(Rc::new(dismissible));
        self
    }

    /// Called with each dismissal the app refused, to say why (a "discard changes?" prompt).
    pub fn on_dismiss_refused(
        mut self,
        refused: impl Fn(&mut S, CloseReason, &mut Tx) + 'static,
    ) -> Self {
        self.refused = Some(Rc::new(refused));
        self
    }

    /// The trigger, to place in the page or in another popup's content. While open, the
    /// dialog goes into `layer`, its content built by `content` with the dialog's own level.
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        name: &str,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> El {
        let open = layer.overlays(s).is_open(self.keys.id());
        let trigger = self.trigger_view(s, name, layer, open);
        self.mount(s, cx, layer, content);
        trigger
    }

    fn mount(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) {
        if let Some(Surface { el, level }) = self.surface_view(s, cx, layer, content) {
            let modal = self.modal(el, layer.within());
            let placed = match self.top {
                None => popup::centered(modal),
                Some(top) => rune::col()
                    .pin(Some(0.0), Some(top), Some(0.0), Some(0.0))
                    .items_center()
                    .child(modal),
            };
            layer.push_modal(placed, level);
        }
    }

    pub(crate) fn trigger_view(&self, s: &S, name: &str, layer: &mut Layer<S>, open: bool) -> El {
        let within = layer.within();
        let trigger =
            popup::button_trigger(&self.trigger, s, self.keys, name, open, HasPopup::Dialog);
        let tooltip = self.tooltip.as_ref();
        let trigger = tooltip::place_trigger(trigger, s, layer, self.keys, tooltip);
        let (on_press, on_return) = (self.wiring(within), self.wiring(within));
        trigger
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let by = if tx.by_keys() {
                    Opener::Keyboard(OpeningKey::Space)
                } else {
                    Opener::Press
                };
                on_press.open(s, by, tx);
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let opens = popup::is_return(ev, tx);
                if opens {
                    on_return.open(s, Opener::Keyboard(OpeningKey::Enter), tx);
                }
                opens
            })
    }

    pub(crate) fn surface_view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> Option<Surface<S>> {
        if !layer.overlays(s).is_open(self.keys.id()) {
            return None;
        }
        let on_key = self.wiring(layer.within()).on_key();
        let on_key = match self.kind {
            Kind::Drawer { .. } => polls_after_each_key(on_key),
            Kind::Dialog | Kind::Alert { .. } => on_key,
        };
        let mut level = layer.nest(self.keys.id(), on_key.clone());
        let body = content(s, cx, &mut level);
        self.fail_mount_on_missing_parts(&mut level);
        let el = self.around(s, body, &level, on_key);
        Some(Surface { el, level })
    }

    /// For a Rune handler of the app's: `Input::Close(CloseReason::Programmatic)` from a Close
    /// button in the content, `Input::Open(Opener::Programmatic)` from a menu item. An open
    /// nests where the trigger was last laid out, else at the page.
    pub fn dispatch(&self, s: &mut S, input: Input, tx: &mut Tx) {
        self.dispatch_within(s, self.trigger_level(s), input, tx)
    }

    /// [`Dialog::dispatch`] nesting under `within`, for a dialog whose trigger isn't on
    /// screen: pass [`Layer::within`] of the content that holds the handler.
    pub fn dispatch_within(&self, s: &mut S, within: Within, input: Input, tx: &mut Tx) {
        self.wiring(within).apply(s, input, tx);
    }

    fn of(scope: &'static str, window: Window<S>, kind: Kind) -> Self {
        Dialog {
            keys: Keys::new(scope),
            window,
            kind,
            trigger: Rc::new(|_, t| rune::text(t.name.to_owned())),
            surface: Rc::new(|_| rune::col()),
            top: None,
            transition: None,
            tooltip: None,
            dismissible: None,
            refused: None,
            opened: None,
            restores_focus: false,
        }
    }

    pub(crate) fn drawer(scope: &'static str, window: Window<S>, modal: bool) -> Self {
        Dialog::of(scope, window, Kind::Drawer { modal })
    }

    pub(crate) fn drawer_modal(mut self, modal: bool) -> Self {
        self.kind = Kind::Drawer { modal };
        self
    }

    pub(crate) fn on_opened(mut self, opened: impl Fn(&mut S, &Popup, &mut Tx) + 'static) -> Self {
        self.opened = Some(Rc::new(opened));
        self
    }

    pub(crate) fn keys(&self) -> Keys {
        self.keys
    }

    pub(crate) fn trigger_level(&self, s: &S) -> Within {
        (self.window.read)(s)
            .site(self.keys.owner())
            .map_or(Within::PAGE, |site| site.within)
    }

    fn policy(&self) -> PopupPolicy {
        match self.kind {
            Kind::Dialog => PopupPolicy::preset(PopupKind::Dialog),
            Kind::Alert { .. } => PopupPolicy::preset(PopupKind::AlertDialog),
            Kind::Drawer { modal } => ui_behaviors::drawer::policy(modal),
        }
    }

    pub(crate) fn is_modal(&self) -> bool {
        self.policy().is_modal()
    }

    pub(crate) fn popup(&self, s: &S) -> Popup {
        (self.window.read)(s).popup(self.keys.id(), self.policy())
    }

    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: self.policy(),
            within,
        }
    }

    pub(crate) fn wiring(&self, within: Within) -> Rc<Wiring<S>> {
        Rc::new(Wiring {
            keys: self.keys,
            spot: self.spot(within),
            cancel: match self.kind {
                Kind::Dialog | Kind::Drawer { .. } => None,
                Kind::Alert { cancel } => Some(cancel),
            },
            dismissible: self.dismissible.clone(),
            refused: self.refused.clone(),
            opened: self.opened.clone(),
            return_to: match self.restores_focus {
                true => ReturnTo::ModalRestores,
                false => ReturnTo::Trigger(self.keys.owner()),
            },
        })
    }

    fn fail_mount_on_missing_parts(&self, inner: &mut Layer<S>) {
        let dialog = self.keys.owner();
        if !inner.parts().title {
            inner.fail(LayerError::Untitled { dialog });
        }
        if let Kind::Alert { cancel } = self.kind {
            let marked = inner
                .parts()
                .cancels
                .iter()
                .filter(|part| **part == cancel)
                .count();
            if marked != 1 {
                inner.fail(LayerError::CancelPart {
                    dialog,
                    cancel: cancel.0,
                    marked,
                });
            }
        }
    }

    fn around(&self, s: &S, body: El, inner: &Layer<S>, on_key: OnKey<S>) -> El {
        let role = match self.kind {
            Kind::Dialog | Kind::Drawer { .. } => "dialog",
            Kind::Alert { .. } => "alertdialog",
        };
        let surface = layer::unraised((self.surface)(s))
            .key(self.keys.popup())
            .role(role)
            .labelled_by(self.keys.title())
            .focusable(true)
            .tab_index(-1)
            .child(body);
        let surface = if inner.parts().description {
            surface.described_by(self.keys.description())
        } else {
            surface
        };
        let surface = match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        };
        surface.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx))
    }

    pub(crate) fn modal(&self, surface: El, within: Within) -> El {
        let on_dismiss = self.wiring(within);
        popup::modal(
            surface,
            on_dismiss.spot,
            move |s: &mut S, reason, tx: &mut Tx| on_dismiss.dismiss(s, reason, tx),
        )
    }
}

/// A [`Dialog`] the app controls without a trigger. Build one with [`Dialog::without_trigger`].
/// Its open state lives in the window's overlays. Call [`Self::view`] on every build, even
/// while closed, and [`Self::open`] from a shortcut or other app handler.
///
/// ```
/// use rune_ui_behaviors::{AppDialog, Dialog, Layer, Window, window};
/// use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Runtime, col, text};
/// use rune_ui_behaviors::ui_behaviors::Overlays;
///
/// struct App { overlays: Overlays }
/// const WINDOW: Window<App> = window!(App => overlays);
///
/// fn shortcuts() -> AppDialog<App> {
///     Dialog::new("shortcuts", WINDOW).align_top(24.0).without_trigger()
/// }
///
/// fn view(s: &App, cx: &mut Cx<App>) -> El {
///     let mut layer = Layer::new(WINDOW, s);
///     shortcuts().view(s, cx, &mut layer, |_, _, inner| {
///         col().child(inner.title(text("Shortcuts"))).child(text("Esc closes this sheet"))
///     });
///     layer.mount(col().child(text("Press F1 for shortcuts"))).unwrap()
/// }
///
/// let app = App { overlays: Overlays::new() };
/// let mut rt = Runtime::new(app, view, (480.0, 320.0), Env::default());
/// rt.poll = Some(|s, now, tx| WINDOW.poll(s, now, tx));
/// rt.on_key = Some(|s, ev, tx| {
///     if ev.key == Key::Function(1) && !tx.key_repeat() {
///         shortcuts().open(s, tx);
///         return true;
///     }
///     WINDOW.on_key(s, ev, tx)
/// });
/// rt.frame(0.0);
/// for (key, open) in [(Key::Function(1), true), (Key::Escape, false)] {
///     rt.key(KeyEvent { key, mods: Default::default() });
///     rt.frame(1.0 / 60.0);
///     assert_eq!(shortcuts().is_open(&rt.state), open);
/// }
/// ```
pub struct AppDialog<S>(Dialog<S>);

impl<S: 'static> AppDialog<S> {
    /// Register the dialog at this level and build its content only while open. As with
    /// [`Dialog::view`], mark its title with [`Layer::title`] and an alert's Cancel action
    /// with [`Layer::cancel`]. Removing it from the view closes it on the next layout report.
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) {
        layer.site(self.0.keys.owner(), false);
        self.0.mount(s, cx, layer, content);
    }

    /// Open at the level where [`Self::view`] was last laid out, or at the page before that.
    pub fn open(&self, s: &mut S, tx: &mut Tx) {
        self.0.dispatch(s, Input::Open(Opener::Programmatic), tx);
    }

    /// Close this dialog and its descendants and restore the previous focus.
    pub fn close(&self, s: &mut S, tx: &mut Tx) {
        self.0
            .dispatch(s, Input::Close(CloseReason::Programmatic), tx);
    }

    /// Whether this dialog is open.
    pub fn is_open(&self, s: &S) -> bool {
        (self.0.window.read)(s).is_open(self.0.keys.id())
    }
}

/// Asks for the next frame on every key the drawer hears. Rune runs the window's poll before a
/// frame's input and asks for no other frame after a key moves focus, so the poll that finds
/// focus moved inside the drawer ([`Overlays::tick_on_focus_moves`]) would wait for the next
/// input.
///
/// [`Overlays::tick_on_focus_moves`]: ui_behaviors::Overlays::tick_on_focus_moves
fn polls_after_each_key<S: 'static>(on_key: OnKey<S>) -> OnKey<S> {
    Rc::new(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        tx.wake_at(tx.clock());
        on_key(s, ev, tx)
    })
}

pub(crate) struct Wiring<S> {
    keys: Keys,
    spot: Spot<S>,
    cancel: Option<PartKey>,
    dismissible: Option<Dismissible<S>>,
    refused: Option<OnRefused<S>>,
    opened: Option<OnOpened<S>>,
    return_to: ReturnTo<'static>,
}

impl<S: 'static> Wiring<S> {
    /// What the dialog does with a key, heard by its surface or by a field in its content.
    /// Escape goes to a tooltip or popover open inside the dialog first, then to the dialog,
    /// and is consumed either way: left to Rune's dismissal it would clear focus before the
    /// app could refuse it.
    pub(crate) fn on_key(self: Rc<Self>) -> OnKey<S> {
        Rc::new(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Escape {
                return false;
            }
            let level = Within::popup(self.spot.id);
            if layer::escape_at(self.spot.window, level, s, ev, tx) == EscapeAt::LeftToLevel {
                self.dismiss(s, CloseReason::Escape, tx);
            }
            true
        })
    }

    pub(crate) fn popup(&self, s: &S) -> Popup {
        (self.spot.window.read)(s).popup(self.spot.id, self.spot.policy)
    }

    pub(crate) fn dismissible_now(&self, s: &S) -> bool {
        self.dismissible.as_ref().is_none_or(|allowed| allowed(s))
    }

    fn open(&self, s: &mut S, by: Opener, tx: &mut Tx) {
        tooltip::hide_and_hold_hover_off(self.spot.window, self.keys.owner(), s, tx);
        self.apply(s, Input::Open(by), tx);
    }

    fn apply(&self, s: &mut S, input: Input, tx: &mut Tx) {
        let change = popup::transact(s, tx.clock(), self.spot, |_, popup| popup.apply(input));
        match change {
            Some(Change::Refused { reason }) => {
                if let Some(refused) = &self.refused {
                    refused(s, reason, tx);
                }
            }
            Some(Change::Opened { by, focus, visible }) => {
                // Asked for here, focus lands on the cancel part even when the content marks
                // something before it `autofocus`, which Rune's modal would open on.
                if let Some(PartKey(cancel)) = self.cancel {
                    let ring = visible || (by == Opener::Programmatic && tx.by_keys());
                    tx.focus_when_shown(self.keys.part(cancel), ring);
                } else if focus == InitialFocus::Surface {
                    tx.focus_when_shown(self.keys.popup(), visible);
                }
                if let Some(opened) = &self.opened {
                    let popup = self.popup(s);
                    opened(s, &popup, tx);
                }
            }
            change => popup::carry_return(tx, self.return_to, self.spot.policy, change),
        }
    }

    /// The user asks to close it. The app may refuse, which keeps it open and is reported.
    pub(crate) fn dismiss(&self, s: &mut S, reason: CloseReason, tx: &mut Tx) {
        self.dismiss_as(s, reason, self.dismissible_now(s), tx);
    }

    pub(crate) fn dismiss_as(
        &self,
        s: &mut S,
        reason: CloseReason,
        dismissible: bool,
        tx: &mut Tx,
    ) {
        self.apply(
            s,
            Input::Dismiss {
                reason,
                dismissible,
            },
            tx,
        );
    }
}
