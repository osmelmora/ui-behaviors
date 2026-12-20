use std::rc::Rc;

use rune::{
    Autofill, Cx, El, LiveRegion, PhysicalInput, PhysicalInputHandler, SecretInput, TextStyle, Tx,
    TxHandler, secret_input, text,
};

use crate::keys::Keys;
use crate::lens::Lens;

/// A password input's state for the app to store: the password in Rune's [`SecretInput`], and
/// whether Caps Lock is on, the field is disabled and it is read-only. Its `Debug` never
/// prints the password.
#[derive(Debug, Default)]
pub struct PasswordInputState {
    secret: SecretInput,
    /// Caps Lock is on while the field has focus.
    caps_lock: bool,
    disabled: bool,
    read_only: bool,
}

impl PasswordInputState {
    /// An empty, hidden password.
    pub fn new() -> Self {
        Self::default()
    }

    /// The password, to read it with [`SecretInput::expose_secret`] or to compare it with
    /// another field's through [`SecretInput::ct_eq`]. It also says whether it is
    /// [shown](SecretInput::is_revealed).
    pub fn secret(&self) -> &SecretInput {
        &self.secret
    }

    /// The password, for the app to change. [`SecretInput::take_secret`] hands it over and
    /// leaves the field empty and hidden, as after a sign-in. No change made here calls
    /// [`PasswordInput::on_change`].
    pub fn secret_mut(&mut self) -> &mut SecretInput {
        &mut self.secret
    }

    /// Reads Caps Lock as `tx` has it, and returns whether it changed.
    fn read_caps_lock(&mut self, tx: &Tx) -> bool {
        let on = tx.key_modifier_state().caps_lock();
        std::mem::replace(&mut self.caps_lock, on) != on
    }
}

/// Which password the field asks for, so that a password manager fills in a saved one or
/// offers a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordKind {
    /// The password the account has, to sign in with.
    #[default]
    Current,
    /// A password to create, to sign up or to change the old one.
    New,
}

/// The password input's parts, each already wired, for the kit to lay out. A part the kit
/// leaves out is not mounted.
#[non_exhaustive]
pub struct PasswordInputParts {
    /// The password field, already keyed, named and wired.
    pub field: El,
    /// The button that shows and hides the password.
    pub toggle: El,
    /// The warning, only while the field has focus and Caps Lock is on.
    pub caps_lock: Option<El>,
}

type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderToggle<S> = Rc<dyn Fn(&S, bool) -> El>;
type RenderWarning<S> = Rc<dyn Fn(&S) -> El>;
type Callback<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// A password input over the app's [`PasswordInputState`] in its root state `S`, by vercel's
/// password input. A cheap descriptor. Build it where needed, in `view` and in a handler that
/// hides the password.
///
/// The field is Rune's masked field, which takes no undo, copy, cut or input method, whether
/// its password is hidden or shown. The app's [`PasswordInput::kind`] tells a password manager
/// which password it asks for. `on_submit` stays the app's, set in [`PasswordInput::field`].
///
/// The toggle is a button that controls the field and reads pressed while the password is
/// shown. Its name never changes. A pointer's press on it keeps the field's focus, caret and
/// selection, and from elsewhere puts focus back in the field, without the ring, where the
/// caret was. Space, Enter and assistive technology's Click leave focus where it is. A
/// read-only password can still be shown.
///
/// The Caps Lock warning is there while the field has focus and Caps Lock is on, and is read
/// politely as it appears. Caps Lock pressed alone changes it at once.
///
/// **A shown password is shown to the eye only.** The field stays a password field without a
/// value, so a screen reader never reads the password, and the password never reaches
/// the accessibility tree, an announcement or `Debug` output.
///
/// The field's focus, physical input and input change handlers are chained after those that
/// [`PasswordInput::field`] sets. An app handler that takes a physical input hides it from the
/// warning. The warning takes two inputs itself, since Rune draws what they change only when
/// taken: the change of modifiers that turns Caps Lock on or off, and
/// [`PhysicalInput::FocusLost`] while the warning shows. The toggle's `on_press` is the
/// adapter's.
///
/// Where this differs from vercel:
///
/// - vercel's shown password is a plain text box that a screen reader reads.
/// - vercel hides the password as its form submits or resets and as its page goes away. Rune
///   has no forms or pages, so the app calls [`PasswordInput::hide`] before a submit and when
///   its window goes inactive.
/// - The toggle doesn't ask before it shows or hides, and the app hears no reason for it.
/// - A press on the field's surroundings doesn't focus it. The kit lays them out.
/// - `kind` is a current or a new password, not any `autocomplete` value.
///
/// Limitations:
///
/// - The warning goes as the window goes inactive, and comes back at the next key, modifier or
///   press in it.
/// - Enter in a read-only field submits nothing, where HTML submits the form: Rune drops it.
/// - On macOS with Full Keyboard Access off, Tab skips the toggle as it does any button. Call
///   `.tab_always(true)` on its look to keep it a Tab stop.
pub struct PasswordInput<S> {
    keys: Keys,
    lens: Lens<S, (), PasswordInputState>,
    kind: PasswordKind,
    style: TextStyle,
    field: Decorate<S>,
    toggle: (String, RenderToggle<S>),
    caps_lock: (String, RenderWarning<S>),
    change: Option<Callback<S>>,
}

impl<S: 'static> PasswordInput<S> {
    /// `scope` keys the field and prefixes the keys of the other parts, `scope/toggle` and
    /// `scope/caps-lock`; unique in the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), PasswordInputState>) -> Self {
        let words = "Caps Lock is on";
        PasswordInput {
            keys: Keys::new(scope),
            lens,
            kind: PasswordKind::Current,
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            toggle: ("Show password".to_owned(), Rc::new(|_, _| text("Show"))),
            caps_lock: (words.to_owned(), Rc::new(move |_| text(words))),
            change: None,
        }
    }

    /// Which password the field asks for. Default: [`PasswordKind::Current`].
    pub fn kind(mut self, kind: PasswordKind) -> Self {
        self.kind = kind;
        self
    }

    /// The kit's field, which sizes and paints the input it is handed and can give it an
    /// `on_submit`. The adapter builds that input and adds its key, name, autofill hint, states
    /// and handlers afterwards, so the kit sets none of those.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The field's text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The name assistive technology reads for [`PasswordInputParts::toggle`], and the kit's
    /// look for it, given whether the password is shown. The name is the same either way, since
    /// the button reads pressed while it is shown. Draw that with an icon or a fill, not with
    /// another word: a person who says "press Hide" to voice control needs the word in the name.
    /// Default: "Show password", drawn as "Show".
    pub fn toggle(
        mut self,
        name: impl Into<String>,
        render: impl Fn(&S, bool) -> El + 'static,
    ) -> Self {
        self.toggle = (name.into(), Rc::new(render));
        self
    }

    /// The words assistive technology reads for [`PasswordInputParts::caps_lock`], and the
    /// kit's look for it. Default: "Caps Lock is on", drawn as text.
    pub fn caps_lock(
        mut self,
        words: impl Into<String>,
        render: impl Fn(&S) -> El + 'static,
    ) -> Self {
        self.caps_lock = (words.into(), Rc::new(render));
        self
    }

    /// Called after every change a user makes to the password, which the app reads from its
    /// [`PasswordInputState::secret`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.change = Some(Rc::new(callback));
        self
    }

    /// The password input named `name`, as parts to lay out.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str) -> PasswordInputParts {
        let (keys, lens) = (self.keys, self.lens);
        let (_, state) = (lens.read)(s);
        let autofill = match self.kind {
            PasswordKind::Current => Autofill::CurrentPassword,
            PasswordKind::New => Autofill::NewPassword,
        };
        let mut field = (self.field)(s, secret_input(&state.secret, self.style))
            .key(keys.owner())
            .label(name)
            .autofill(autofill)
            .disabled(state.disabled)
            .read_only(state.read_only)
            .on_secret_edit(move |s: &mut S| &mut (lens.split)(s).1.secret)
            .chain_on_physical_input_handler(PhysicalInputHandler::new(
                move |s: &mut S, input, tx| hear((lens.split)(s).1, input, tx),
            ))
            .chain_on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                let state = (lens.split)(s).1;
                match focused {
                    true => _ = state.read_caps_lock(tx),
                    false => state.caps_lock = false,
                }
            });
        if let Some(change) = self.change.clone() {
            let changed = TxHandler::new(move |s: &mut S, tx| change(s, tx));
            field = field.chain_on_input_change_handler(changed);
        }
        let caps_lock = state.caps_lock.then(|| {
            let (words, render) = &self.caps_lock;
            // Named by the words alone: a status with no name of its own reads out an icon too.
            render(s)
                .key(keys.part("caps-lock"))
                .role("status")
                .label(words.clone())
                .live_region(LiveRegion::Polite)
        });
        PasswordInputParts {
            field,
            toggle: self.toggle_part(s, state),
            caps_lock,
        }
    }

    /// Hides the password. Call it before a submit, so the password isn't left on screen, and
    /// when the window goes inactive, which Rune's [`El::on_window_focus`] on the app's root
    /// says. Call it too when the window is hidden, which [`Tx::window_visible`] read in a poll
    /// says: a browser's Back can hide the page and leave the window active, and Forward brings
    /// the page back as it was.
    pub fn hide(&self, s: &mut S) {
        self.state(s).secret.set_revealed(false);
    }

    /// Disables or enables the field and the toggle: disabled, neither takes focus or a press.
    /// A shown password stays shown, so call [`PasswordInput::hide`] too to take it off screen.
    pub fn set_disabled(&self, s: &mut S, disabled: bool) {
        self.state(s).disabled = disabled;
    }

    /// Makes the field read-only, or editable again: read-only, it takes focus and the toggle
    /// still shows and hides it, and the password doesn't change. Enter then doesn't submit.
    pub fn set_read_only(&self, s: &mut S, read_only: bool) {
        self.state(s).read_only = read_only;
    }

    fn state<'s>(&self, s: &'s mut S) -> &'s mut PasswordInputState {
        (self.lens.split)(s).1
    }

    fn toggle_part(&self, s: &S, state: &PasswordInputState) -> El {
        let (owner, lens) = (self.keys.owner(), self.lens);
        let (name, render) = &self.toggle;
        let shown = state.secret.is_revealed();
        let toggle = render(s, shown)
            .key(self.keys.part("toggle"))
            .role("button")
            .label(name.clone())
            .checked(shown)
            .controls(owner)
            .focusable(true)
            .press_on_return()
            .preserve_focus_on_press(true)
            .disabled(state.disabled);
        // Rune still runs a disabled element's press handler.
        if state.disabled {
            return toggle;
        }
        toggle.on_press(move |s: &mut S, tx: &mut Tx| {
            (lens.split)(s).1.secret.toggle_visibility();
            // Only a pointer's press has a point. Keys and assistive technology keep focus on
            // the toggle, which says whether the password is shown.
            if tx.press_point().is_some() && tx.focused() != Some(owner) {
                tx.focus(owner, false);
            }
        })
    }
}

/// Reads Caps Lock from a physical input to the focused field, and returns whether to take it.
/// Rune draws a change of modifiers only when a handler takes it. A key goes on to the editor.
fn hear(state: &mut PasswordInputState, input: &PhysicalInput, tx: &Tx) -> bool {
    match input {
        PhysicalInput::Modifiers(_) => state.read_caps_lock(tx),
        PhysicalInput::Key { .. } => {
            state.read_caps_lock(tx);
            false
        }
        // In a browser the modifiers are gone with the window's focus, and nothing else says so.
        PhysicalInput::FocusLost => std::mem::take(&mut state.caps_lock),
    }
}
