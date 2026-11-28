use std::rc::Rc;

use rune::{Cx, El, HasPopup, Key, KeyEvent, Transition, Tx};
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{Change, CloseReason, Input, Opener, OpeningKey, PopupKind, PopupPolicy};

use crate::keys::Keys;
use crate::layer::{self, EscapeAt, Layer, LayerError, OnKey, PartKey, Window};
use crate::popup::{self, RenderTrigger, ReturnTo, Spot, TriggerView};
use crate::tooltip::{self, Tooltip};

type Dismissible<S> = Rc<dyn Fn(&S) -> bool>;
type OnRefused<S> = Rc<dyn Fn(&mut S, CloseReason, &mut Tx)>;

/// A modal dialog, or an alert dialog ([`Dialog::alert`]), with a trigger button. A cheap
/// descriptor: build it where needed.
///
/// While open the dialog is a modal `dialog` (`alertdialog`) centered in the window. Its
/// content is built with the dialog's own [`Layer`] level, which marks the parts:
/// [`Layer::title`] names it (required), [`Layer::description`] describes it, and
/// [`Layer::field`] wraps each text field. Focus opens on an `autofocus` element, else the
/// first Tab stop, else the dialog itself. Tab is trapped. Escape closes it unless the app
/// says it isn't [`dismissible`](Dialog::dismissible) now, and focus returns to the trigger.
/// The trigger opens it on a press, Space or Return.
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
    transition: Option<Transition>,
    tooltip: Option<Tooltip<S>>,
    dismissible: Option<Dismissible<S>>,
    refused: Option<OnRefused<S>>,
}

#[derive(Clone, Copy)]
enum Kind {
    Dialog,
    Alert { cancel: PartKey },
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
        let within = layer.within();
        let open = layer.overlays(s).is_open(self.keys.id());
        let trigger =
            popup::button_trigger(&self.trigger, s, self.keys, name, open, HasPopup::Dialog);
        let tooltip = self.tooltip.as_ref();
        let trigger = tooltip::place_trigger(trigger, s, layer, self.keys, tooltip);
        if open {
            let on_key = self.wiring(within).on_key();
            let mut inner = layer.nest(self.keys.id(), on_key.clone());
            let body = content(s, cx, &mut inner);
            self.fail_mount_on_missing_parts(&mut inner);
            let modal = self.modal(s, body, &inner, on_key, within);
            layer.push_modal(popup::centered(modal), inner);
        }
        let (on_press, on_return) = (self.wiring(within), self.wiring(within));
        trigger
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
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

    /// For a Rune handler of the app's: `Input::Close(CloseReason::Programmatic)` from a Close
    /// button in the content, `Input::Open(Opener::Programmatic)` from a menu item. An open
    /// nests where the trigger was last laid out, else at the page.
    pub fn dispatch(&self, s: &mut S, input: Input, tx: &mut Tx) {
        let within = (self.window.read)(s)
            .site(self.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.dispatch_within(s, within, input, tx)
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
            transition: None,
            tooltip: None,
            dismissible: None,
            refused: None,
        }
    }

    fn policy(&self) -> PopupPolicy {
        PopupPolicy::preset(match self.kind {
            Kind::Dialog => PopupKind::Dialog,
            Kind::Alert { .. } => PopupKind::AlertDialog,
        })
    }

    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: self.policy(),
            within,
        }
    }

    fn wiring(&self, within: Within) -> Rc<Wiring<S>> {
        Rc::new(Wiring {
            keys: self.keys,
            spot: self.spot(within),
            cancel: match self.kind {
                Kind::Dialog => None,
                Kind::Alert { cancel } => Some(cancel),
            },
            dismissible: self.dismissible.clone(),
            refused: self.refused.clone(),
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

    fn modal(&self, s: &S, body: El, inner: &Layer<S>, on_key: OnKey<S>, within: Within) -> El {
        let role = match self.kind {
            Kind::Dialog => "dialog",
            Kind::Alert { .. } => "alertdialog",
        };
        let surface = (self.surface)(s)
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
        let surface =
            surface.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx));
        let on_dismiss = self.wiring(within);
        popup::modal(
            surface,
            on_dismiss.spot,
            move |s: &mut S, reason, tx: &mut Tx| on_dismiss.dismiss(s, reason, tx),
        )
    }
}

struct Wiring<S> {
    keys: Keys,
    spot: Spot<S>,
    cancel: Option<PartKey>,
    dismissible: Option<Dismissible<S>>,
    refused: Option<OnRefused<S>>,
}

impl<S: 'static> Wiring<S> {
    /// What the dialog does with a key, heard by its surface or by a field in its content.
    /// Escape goes to a tooltip or popover open inside the dialog first, then to the dialog,
    /// and is consumed either way: left to Rune's dismissal it would clear focus before the
    /// app could refuse it.
    fn on_key(self: Rc<Self>) -> OnKey<S> {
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
            Some(Change::Opened { visible, .. }) => {
                // Asked for here, focus lands on the cancel part even when the content marks
                // something before it `autofocus`, which Rune's modal would open on.
                if let Some(PartKey(cancel)) = self.cancel {
                    tx.focus_when_shown(self.keys.part(cancel), visible);
                }
            }
            change => {
                let to = ReturnTo::Trigger(self.keys.owner());
                popup::carry_return(tx, to, self.spot.policy, change)
            }
        }
    }

    /// The user asks to close it. The app may refuse, which keeps it open and is reported.
    fn dismiss(&self, s: &mut S, reason: CloseReason, tx: &mut Tx) {
        let dismissible = self.dismissible.as_ref().is_none_or(|allowed| allowed(s));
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
